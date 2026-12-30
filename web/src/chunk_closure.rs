//! Semantic analysis and closure of route templates over the chunk context.
use super::CONTEXT;
use oxc_ast::{
    ast::{
        Argument, ArrowFunctionExpression, BindingPattern, Expression, IdentifierReference, Program,
    },
    AstKind,
};
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;
use std::collections::{BTreeMap, BTreeSet};

/// Parses a chunk as a module, as the browser will, and reads its semantics.
fn module<T>(source: &str, read: impl FnOnce(&oxc_semantic::Semantic) -> T) -> Result<T, String> {
    parse(source, |program| {
        let built = oxc_semantic::SemanticBuilder::new()
            .with_build_nodes(true)
            .build(program);
        read(&built.semantic)
    })
}

fn parse<T>(source: &str, read: impl for<'a> FnOnce(&'a Program<'a>) -> T) -> Result<T, String> {
    let allocator = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&allocator, source, oxc_span::SourceType::mjs()).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("A chunk does not parse as a module: {error:?}"));
    }
    Ok(read(&parsed.program))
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

// Without a binding anywhere in the handler, a reference is necessarily free.
// Record literal call sites on the same walk so a large handler does not need
// a parent index for every node.
#[derive(Default)]
struct Action<'a, 'r> {
    required: &'r [&'r str],
    large: bool,
    shadowed: bool,
    local: Vec<&'a str>,
    params: BTreeSet<&'a str>,
    dollars: BTreeSet<&'a str>,
    sites: Vec<(&'a IdentifierReference<'a>, oxc_span::Span)>,
}

impl Action<'_, '_> {
    fn tracked(&self, name: &str) -> bool {
        self.required.contains(&name)
            || self.large && matches!(name, "routeWrite" | "routeLocal" | "finite")
    }
}

impl<'a> Visit<'a> for Action<'a, '_> {
    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'a>) {
        // A parameter hides the outer name throughout the arrow, including defaults.
        let base = self.local.len();
        for param in &arrow.params.items {
            if let BindingPattern::BindingIdentifier(id) = &param.pattern {
                let name = id.name.as_str();
                if self.tracked(name) {
                    self.local.push(name);
                }
            }
        }
        oxc_ast_visit::walk::walk_arrow_function_expression(self, arrow);
        self.local.truncate(base);
    }

    fn enter_node(&mut self, node: AstKind<'a>) {
        let name = match node {
            AstKind::BindingIdentifier(id) => {
                let name = id.name.as_str();
                self.shadowed |= self.tracked(name) && !self.local.contains(&name);
                name
            }
            AstKind::IdentifierReference(id) => {
                let name = id.name.as_str();
                if self.required.contains(&name) && !self.local.contains(&name) {
                    self.params.insert(name);
                }
                name
            }
            AstKind::CallExpression(call) if self.large => {
                let Expression::Identifier(id) = &call.callee else {
                    return;
                };
                let span = match (id.name.as_str(), call.arguments.as_slice()) {
                    ("routeLocal" | "routeWrite", [Argument::NumericLiteral(n), ..]) => n.span,
                    ("finite", [_, Argument::StringLiteral(s), ..]) if s.value.contains('#') => {
                        s.span
                    }
                    _ => return,
                };
                if !self.local.contains(&id.name.as_str()) {
                    self.sites.push((id, span));
                }
                return;
            }
            _ => return,
        };
        // Address parameters must not hide deferred values or be hidden by local bindings.
        if self.large && name.starts_with('$') {
            self.dollars.insert(name);
        }
    }
}

/// Share large routed actions across state slots. Move only literal addresses
/// and diagnostic labels to the caller. The values and writes stay in order.
pub(crate) fn action_call(
    body: &str,
    required: &[&str],
    large: bool,
) -> Result<(String, String, String), String> {
    parse(body, |program| {
        let mut action = Action {
            required,
            large,
            ..Default::default()
        };
        action.visit_program(program);
        let mut params = if action.shadowed {
            let built = oxc_semantic::SemanticBuilder::new().build(program);
            let scope = built.semantic.scoping();
            action
                .sites
                .retain(|(id, _)| scope.get_reference(id.reference_id()).symbol_id().is_none());
            missing(&built.semantic, required)
        } else {
            action.params.into_iter().map(str::to_owned).collect()
        };
        if action.sites.is_empty() {
            let params = params.join(",");
            return (params.clone(), params, body.to_owned());
        }
        // Use first occurrence order so the same pattern shares one body. A name this
        // short rarely costs a handler without a twin any bytes.
        action.sites.sort_unstable_by_key(|(_, span)| span.start);
        let mut args = params.clone();
        let mut slots = BTreeMap::new();
        let mut out = String::with_capacity(body.len());
        let mut from = 0;
        for (_, span) in action.sites {
            let (start, end) = (span.start as usize, span.end as usize);
            let value = &body[start..end];
            if slots.len() >= 8 && !slots.contains_key(value) {
                continue;
            }
            let at = slots.len();
            let name = slots.entry(value).or_insert_with(|| {
                let mut name = format!("${at}");
                while action.dollars.contains(name.as_str()) {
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
        (params.join(","), args.join(","), out)
    })
}
