//! Semantic analysis and closure of route templates over the chunk context.
use super::CONTEXT;
use oxc_ast::AstKind;
use oxc_span::GetSpan;
use std::collections::{BTreeMap, BTreeSet};

/// Parses a chunk as a module, as the browser will, and reads its semantics.
fn module<T>(source: &str, read: impl FnOnce(&oxc_semantic::Semantic) -> T) -> Result<T, String> {
    let allocator = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&allocator, source, oxc_span::SourceType::mjs()).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("A chunk does not parse as a module: {error:?}"));
    }
    let built = oxc_semantic::SemanticBuilder::new()
        .with_build_nodes(true)
        .build(&parsed.program);
    Ok(read(&built.semantic))
}

/// The names the first function of a session module binds in its own scope, and
/// the subset it writes.
pub fn session_names(session: &str) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    module(session, |semantic| {
        let scoping = semantic.scoping();
        let (mut bound, mut written) = (BTreeSet::new(), BTreeSet::new());
        let scope = semantic.nodes().iter().find_map(|node| match node.kind() {
            AstKind::Function(f) => f.scope_id.get(),
            _ => None,
        });
        for (name, &symbol) in
            scoping.get_bindings(scope.ok_or("A session module needs a function")?)
        {
            let refs = scoping.get_resolved_reference_ids(symbol);
            if refs.iter().any(|&r| scoping.get_reference(r).is_write()) {
                written.insert(name.as_str().to_owned());
            }
            bound.insert(name.as_str().to_owned());
        }
        Ok((bound, written))
    })?
}

/// The free names of `chunk` that the session binds, each with whether the chunk writes it
/// and where each reference starts, marked when it is an object shorthand.
pub(super) type Free = BTreeMap<String, (bool, Vec<(usize, bool)>)>;

/// Reads a chunk's free session names once.
pub(super) fn analyse(chunk: &str, bound: &BTreeSet<String>) -> Result<Free, String> {
    module(chunk, |semantic| {
        let scoping = semantic.scoping();
        if scoping.symbol_names().any(|name| name == CONTEXT) {
            return Err(format!("A chunk declares the context name {CONTEXT}"));
        }
        let mut free = Free::new();
        for (name, refs) in scoping.root_unresolved_references() {
            let name = name.as_str();
            if !bound.contains(name) {
                continue;
            }
            let (mut written, mut points) = (false, vec![]);
            for &id in refs {
                let reference = scoping.get_reference(id);
                written |= reference.is_write();
                let node = reference.node_id();
                let start = semantic.nodes().kind(node).span().start as usize;
                points.push(match semantic.nodes().parent_kind(node) {
                    AstKind::ObjectProperty(p) if p.shorthand => (start, true),
                    AstKind::AssignmentTargetPropertyIdentifier(_) => {
                        return Err(format!("A chunk destructures into the session name {name}"))
                    }
                    _ => (start, false),
                });
            }
            free.insert(name.to_owned(), (written, points));
        }
        Ok(free)
    })?
}

/// Rewrites each free name of `chunk` that is live (written by the session or by any chunk)
/// or written here to `$c.<name>`. Returns the text, the stable names the chunk reads, and
/// the names it rewrote.
fn close(
    chunk: &str,
    free: Free,
    live: &BTreeSet<String>,
) -> (String, BTreeSet<String>, BTreeSet<String>) {
    let (mut stable, mut rewritten, mut points) = (BTreeSet::new(), BTreeSet::new(), vec![]);
    for (name, (written, refs)) in free {
        if !live.contains(&name) && !written {
            stable.insert(name);
            continue;
        }
        for (start, shorthand) in refs {
            points.push((
                start,
                if shorthand {
                    format!("{name}:{CONTEXT}.")
                } else {
                    format!("{CONTEXT}.")
                },
            ));
        }
        rewritten.insert(name);
    }
    points.sort();
    let (mut text, mut at) = (String::with_capacity(chunk.len() + points.len() * 3), 0);
    for (start, prefix) in points {
        text.push_str(&chunk[at..start]);
        text.push_str(&prefix);
        at = start;
    }
    text.push_str(&chunk[at..]);
    (text, stable, rewritten)
}

/// Closes each route template over the names the session module binds: every template
/// becomes `export default $c=>...`, binding its stable names once. Returns the modules and
/// the context the session hands them: each stable name, and a getter and setter for each
/// live one. Each template is analysed once; it is emitted after every template's writes
/// are known.
pub fn close_templates(
    templates: &BTreeMap<String, String>,
    session: &str,
) -> Result<(BTreeMap<String, String>, String), String> {
    close_with(templates, session, analyse)
}

pub(super) fn close_with(
    templates: &BTreeMap<String, String>,
    session: &str,
    mut analyse: impl FnMut(&str, &BTreeSet<String>) -> Result<Free, String>,
) -> Result<(BTreeMap<String, String>, String), String> {
    let (bound, mut live) = session_names(session)?;
    let mut analysed = Vec::with_capacity(templates.len());
    for (name, template) in templates {
        let free = analyse(template, &bound)?;
        live.extend(free.iter().filter(|(_, (w, _))| *w).map(|(n, _)| n.clone()));
        analysed.push((name, template, free));
    }
    let (mut fields, mut modules) = (BTreeSet::new(), BTreeMap::new());
    for (name, template, free) in analysed {
        let (text, stable, rewritten) = close(template, free, &live);
        let names: Vec<_> = stable.iter().map(String::as_str).collect();
        modules.insert(
            name.clone(),
            match names.is_empty() {
                true => format!("export default {CONTEXT}=>{text}"),
                false => format!(
                    "export default {CONTEXT}=>{{const{{{}}}={CONTEXT};return {text}}}",
                    names.join(",")
                ),
            },
        );
        fields.extend(stable);
        fields.extend(
            rewritten
                .iter()
                .map(|n| format!("get {n}(){{return {n}}},set {n}($v){{{n}=$v}}")),
        );
    }
    Ok((
        modules,
        format!("{{{}}}", fields.into_iter().collect::<Vec<_>>().join(",")),
    ))
}

/// Returns any identifier from `required` that remains unresolved in a closed ES module.
pub fn missing_session_helpers(
    module_source: &str,
    required: &[&str],
) -> Result<Vec<String>, String> {
    module(module_source, |semantic| missing(semantic, required))
}

fn missing(semantic: &oxc_semantic::Semantic, required: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    for (name, _) in semantic.scoping().root_unresolved_references() {
        if required.contains(&name.as_str()) {
            missing.push(name.as_str().to_owned());
        }
    }
    missing.sort();
    missing
}

type Site = (usize, usize, Option<String>);

/// The action printer already gave each large, independent branch a function
/// scope. Use that boundary to share branches whose temporary numbers differ.
/// The caller keeps the action's store queue and iteration budget.
fn isolated(
    source: &str,
    semantic: &oxc_semantic::Semantic,
    required: &[&str],
    sites: &mut Vec<Site>,
    declare: &mut impl FnMut(&str, &str) -> String,
) {
    const HEAD: &str = "const $arm=function(){";
    const END: &str = "};$arm();";
    if !source.contains(HEAD)
        || source
            .as_bytes()
            .windows(2)
            .any(|p| p[0] == b'z' && p[1].is_ascii_digit())
    {
        return;
    }
    let literals = sites.len();
    sites.sort_unstable();
    let scope = semantic.scoping();
    let nodes = semantic.nodes();
    'arms: for (index, node) in nodes.iter().enumerate() {
        let AstKind::Function(f) = node.kind() else {
            continue;
        };
        let Some(block) = &f.body else { continue };
        let start = block.span.start as usize + 1;
        let end = block.span.end as usize - 1;
        if !source[..start].ends_with(HEAD) || !source[end..].starts_with(END) {
            continue;
        }
        // Keep existing sharing across route addresses and diagnostic labels.
        let at = sites[..literals].partition_point(|site| site.0 < start);
        if at < literals && sites[at].0 < end {
            continue;
        }
        let mut names = BTreeMap::new();
        let mut params = Vec::new();
        let mut args = Vec::new();
        let mut text = String::with_capacity(end - start);
        let mut at = start;
        for child in nodes.iter().skip(index + 1) {
            let kind = child.kind();
            let span = kind.span();
            if span.start as usize >= end {
                break;
            }
            let mut lazy = false;
            let (name, capture) = match kind {
                AstKind::BindingIdentifier(id) => (id.name.as_str(), false),
                AstKind::IdentifierReference(id) => {
                    let reference = scope.get_reference(id.reference_id.get().unwrap());
                    let name = id.name.as_str();
                    let capture = match reference.symbol_id() {
                        None if !required.contains(&name) => continue,
                        None => true,
                        Some(id) if block.span.contains_inclusive(scope.symbol_span(id)) => false,
                        Some(id) => {
                            // A queued write can observe a later assignment.
                            lazy = scope.symbol_span(id).start >= block.span.start
                                || scope.symbol_is_mutated(id)
                                || !scope.symbol_redeclarations(id).is_empty();
                            true
                        }
                    };
                    if capture && reference.is_write() {
                        continue 'arms;
                    }
                    (name, capture)
                }
                _ => continue,
            };
            let numbered = ["l", "m", "a", "callback"].iter().any(|prefix| {
                name.strip_prefix(prefix)
                    .is_some_and(|n| n.parse::<usize>().is_ok())
            });
            let param = if numbered || lazy {
                if (span.start as usize) < at
                    || matches!(nodes.parent_kind(child.id()), AstKind::ObjectProperty(p) if p.shorthand)
                {
                    continue 'arms;
                }
                let next = names.len();
                let alias = names.entry(name).or_insert_with(|| format!("z{next}"));
                text.push_str(&source[at..span.start as usize]);
                text.push_str(alias);
                if lazy {
                    text.push_str("()");
                }
                at = span.end as usize;
                alias.as_str()
            } else {
                name
            };
            if capture && !params.iter().any(|p| p == param) {
                params.push(param.to_owned());
                args.push(if lazy {
                    format!("()=>{name}")
                } else {
                    name.to_owned()
                });
            }
        }
        text.push_str(&source[at..end]);
        let function = declare(&params.join(","), &text);
        let call = format!("{function}({});", args.join(","));
        sites.push((start - HEAD.len(), end + END.len(), Some(call)));
    }
}

/// Share large routed actions across state slots. Move only literal addresses
/// and diagnostic labels to the caller. The values and writes stay in order.
pub(crate) fn action_call(
    body: &str,
    required: &[&str],
    mut declare: impl FnMut(&str, &str) -> String,
) -> Result<(String, String, String), String> {
    use oxc_ast::ast::Argument;
    module(body, |semantic| {
        let mut params = missing(semantic, required);
        let unchanged = || {
            let params = params.join(",");
            (params.clone(), params, body.to_owned())
        };
        if body.len() < super::HOIST_THRESHOLD_BYTES {
            return unchanged();
        }
        let scope = semantic.scoping();
        let nodes = semantic.nodes();
        let mut sites = Vec::new();
        for (name, refs) in scope.root_unresolved_references() {
            let position = match name.as_str() {
                "routeLocal" | "routeWrite" => 0,
                "finite" => 1,
                _ => continue,
            };
            for &id in refs {
                let node = scope.get_reference(id).node_id();
                let AstKind::CallExpression(call) = nodes.parent_kind(node) else {
                    continue;
                };
                if call.callee.span() != nodes.kind(node).span() {
                    continue;
                }
                let span = match (position, call.arguments.get(position)) {
                    (0, Some(Argument::NumericLiteral(n))) => n.span,
                    // Shared state has one label. Lifted locals have names such as count#2.
                    (1, Some(Argument::StringLiteral(s))) if s.value.contains('#') => s.span,
                    _ => continue,
                };
                sites.push((span.start as usize, span.end as usize, None));
            }
        }

        isolated(body, semantic, required, &mut sites, &mut declare);

        // Use first occurrence order so the same pattern shares one body. No other
        // generated name is a dollar and a digit, and a name this short rarely
        // costs a handler without a twin any bytes.
        sites.sort_unstable();
        let mut args = params.clone();
        let mut slots = BTreeMap::new();
        let mut out = String::with_capacity(body.len());
        let mut from = 0;
        for (start, end, call) in sites {
            if let Some(call) = call {
                out.push_str(&body[from..start]);
                out.push_str(&call);
                from = end;
                continue;
            }
            let value = &body[start..end];
            if slots.len() >= 8 && !slots.contains_key(value) {
                continue;
            }
            let at = slots.len();
            let name = slots.entry(value).or_insert_with(|| {
                let name = format!("${at}");
                params.push(name.clone());
                args.push(value.to_owned());
                name
            });
            out.push_str(&body[from..start]);
            out.push_str(name);
            from = end;
        }
        out.push_str(&body[from..]);
        (params.join(","), args.join(","), out)
    })
}
