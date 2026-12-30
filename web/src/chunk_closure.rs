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

/// Share large routed actions across state slots. Move only literal addresses
/// and diagnostic labels to the caller. The values and writes stay in order.
pub(crate) fn action_call<T>(
    body: &str,
    required: &[&str],
    emit: impl FnOnce(&str, &str, &str, &oxc_semantic::Semantic) -> T,
) -> Result<T, String> {
    use oxc_ast::ast::Argument;
    module(body, |semantic| {
        let mut params = missing(semantic, required);
        if body.len() < super::HOIST_THRESHOLD_BYTES {
            let params = params.join(",");
            return Ok(emit(&params, &params, body, semantic));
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
                sites.push((span.start as usize, span.end as usize));
            }
        }

        if sites.is_empty() {
            let params = params.join(",");
            return Ok(emit(&params, &params, body, semantic));
        }

        // Values saved for deferred writes are also named $0, $1 and so on. A parameter
        // takes a name that no scope of the action declares and that the action does not
        // read from outside, so nothing can replace or hide an address.
        let taken = |name: &str| {
            scope.symbol_names().any(|declared| declared == name)
                || scope.root_unresolved_references().contains_key(name)
        };
        // Use first occurrence order so the same pattern shares one body. A name this
        // short rarely costs a handler without a twin any bytes.
        sites.sort_unstable();
        let mut args = params.clone();
        let mut slots = BTreeMap::new();
        let mut out = String::with_capacity(body.len());
        let mut from = 0;
        for (start, end) in sites {
            let value = &body[start..end];
            if slots.len() >= 8 && !slots.contains_key(value) {
                continue;
            }
            let at = slots.len();
            let name = slots.entry(value).or_insert_with(|| {
                let mut name = format!("${at}");
                while taken(&name) {
                    name.insert(0, '$');
                }
                params.push(name.clone());
                args.push(value.to_owned());
                name
            });
            out.push_str(&body[from..start]);
            out.push_str(name);
            from = end;
        }
        out.push_str(&body[from..]);
        let (params, args) = (params.join(","), args.join(","));
        // Only moving an address or label can invalidate the original branch spans.
        if out.contains(OPEN) {
            module(&out, |s| emit(&params, &args, &out, s))
        } else {
            Ok(emit(&params, &args, &out, semantic))
        }
    })?
}

/// One use of an isolated statement branch, inside a hoisted action.
struct Branch {
    action: usize,
    range: std::ops::Range<usize>,
    arguments: String,
}

#[derive(Default)]
pub(crate) struct Branches(BTreeMap<String, Vec<Branch>>);

const OPEN: &str = "const $arm=function(){";

impl Branches {
    pub fn collect(
        &mut self,
        action: usize,
        offset: usize,
        source: &str,
        params: &str,
        semantic: &oxc_semantic::Semantic,
    ) {
        const CLOSE: &str = "};$arm();";
        if !source.contains(OPEN) || source.contains('\0') {
            return;
        }
        let scope = semantic.scoping();
        let mut nodes = semantic.nodes().iter();
        'arms: while let Some(node) = nodes.next() {
            let AstKind::VariableDeclaration(decl) = node.kind() else {
                continue;
            };
            let start = decl.span.start as usize;
            let Some(body) = decl
                .span
                .source_text(source)
                .strip_prefix(OPEN)
                .and_then(|text| text.strip_suffix("};"))
            else {
                continue;
            };
            let end = start + OPEN.len() + body.len();
            if !source[end..].starts_with(CLOSE) {
                continue;
            }
            let mut args = Vec::new();
            let mut locals = BTreeMap::new();
            let mut changes = vec![];
            for child in nodes.by_ref() {
                let span = child.kind().span();
                if span.start as usize >= end {
                    break;
                }
                if (span.start as usize) < start + OPEN.len() {
                    continue;
                }
                let symbol = match child.kind() {
                    AstKind::IdentifierReference(id) => {
                        if matches!(id.name.as_str(), "$arm" | "arguments" | "eval") {
                            continue 'arms;
                        }
                        let r = scope.get_reference(id.reference_id());
                        match r.symbol_id() {
                            Some(symbol)
                                if decl.span.contains_inclusive(scope.symbol_span(symbol)) =>
                            {
                                symbol
                            }
                            None if !params.split(',').any(|name| name == id.name.as_str()) => {
                                if id.name.starts_with("$input") || id.name.starts_with("$v") {
                                    continue 'arms;
                                }
                                continue;
                            }
                            _ => {
                                // A queued store may read the capture after the branch returns.
                                if r.is_write() {
                                    continue 'arms;
                                }
                                let name = id.name.as_str();
                                let index =
                                    args.iter().position(|n| *n == name).unwrap_or_else(|| {
                                        args.push(name);
                                        args.len() - 1
                                    });
                                if index >= 32 {
                                    continue 'arms;
                                }
                                changes.push((span, format!("$input{index}()")));
                                continue;
                            }
                        }
                    }
                    AstKind::BindingIdentifier(id) => id.symbol_id(),
                    AstKind::ObjectProperty(p) if p.shorthand => continue 'arms,
                    AstKind::AssignmentTargetPropertyIdentifier(_) | AstKind::NewExpression(_) => {
                        continue 'arms
                    }
                    _ => continue,
                };
                // Number temporaries by first use. The original names include
                // the instruction offset, which differs between actions.
                let next = locals.len();
                let index = *locals.entry(symbol).or_insert(next);
                changes.push((span, format!("$v{index}")));
            }
            let params = (0..args.len())
                .map(|i| format!("$input{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let mut def = format!("({params}){{");
            let mut at = start + OPEN.len();
            changes.sort_unstable_by_key(|(span, _)| span.start);
            for (span, name) in changes {
                def.push_str(&source[at..span.start as usize]);
                def.push_str(&name);
                at = span.end as usize;
            }
            def.push_str(&source[at..=end]);
            let arguments = args
                .iter()
                .map(|name| format!("()=>{name}"))
                .collect::<Vec<_>>()
                .join(",");
            self.0.entry(def).or_default().push(Branch {
                action,
                range: offset + start..offset + end + CLOSE.len(),
                arguments,
            });
        }
    }

    pub fn share(self, bodies: &mut Vec<String>) {
        let mut edits = Vec::new();
        for (definition, sites) in self.0 {
            if sites.len() < 2 {
                continue;
            }
            let name = format!("j{}", bodies.len());
            let bytes: usize = sites.iter().map(|site| site.range.len()).sum();
            let calls: usize = sites
                .iter()
                .map(|site| name.len() + site.arguments.len() + "();".len())
                .sum();
            if "function ".len() + name.len() + definition.len() + calls >= bytes {
                continue;
            }
            bodies.push(format!("function {name}{definition}"));
            for site in sites {
                edits.push((
                    site.action,
                    site.range,
                    format!("{name}({});", site.arguments),
                ));
            }
        }
        edits.sort_unstable_by_key(|(index, range, _)| (*index, range.start));
        for (index, range, call) in edits.into_iter().rev() {
            bodies[index].replace_range(range, &call);
        }
    }
}
