//! Repeated branches inside otherwise different handlers (LLP 1191 D1.3).
use oxc_ast::{ast::Statement, AstKind};
use oxc_semantic::{AstNode, Semantic};
use oxc_span::{GetSpan, Span};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

struct Call {
    index: usize,
    range: Range<usize>,
    assign: String,
    args: String,
}

#[derive(Default)]
pub(crate) struct Arms(BTreeMap<(String, String), Vec<Call>>);

impl Arms {
    pub fn record(
        &mut self,
        index: usize,
        offset: usize,
        text: &str,
        semantic: &Semantic,
        params: &[String],
    ) {
        if text.len() < crate::chunk_api::HOIST_THRESHOLD_BYTES
            || text.contains("$J")
            || text.contains('\0')
            || semantic
                .scoping()
                .root_unresolved_references()
                .iter()
                .any(|(name, refs)| {
                    params.iter().any(|p| p == name.as_str())
                        && refs
                            .iter()
                            .any(|&r| semantic.scoping().get_reference(r).is_write())
                })
        {
            return;
        }
        let tree = semantic.nodes();
        let mut nodes = tree.iter().copied().peekable();
        while let Some(node) = nodes.next() {
            let AstKind::BlockStatement(block) = node.kind() else {
                continue;
            };
            let span = block.span;
            // Visit disjoint arms. Descend through very large dispatchers so
            // a different outer guard does not hide their common work.
            if !(crate::chunk_api::HOIST_THRESHOLD_BYTES..=128 * 1024)
                .contains(&(span.size() as usize))
                || !matches!(tree.parent_kind(node.id()), AstKind::IfStatement(_))
                || tree.ancestor_kinds(node.id()).any(|x| {
                    !matches!(
                        x,
                        AstKind::Program(_) | AstKind::IfStatement(_) | AstKind::BlockStatement(_)
                    )
                })
            {
                continue;
            }
            let mut inside =
                std::iter::from_fn(|| nodes.next_if(|n| span.contains_inclusive(n.span())));
            let result = match block.body.last() {
                Some(Statement::VariableDeclaration(v))
                    if v.declarations.len() == 1 && v.declarations[0].init.is_some() =>
                {
                    Some(v.declarations[0].id.span())
                }
                _ => None,
            };
            let mut call = Call {
                index,
                range: offset + span.start as usize..offset + span.end as usize,
                assign: String::new(),
                args: String::new(),
            };
            if let Some(key) = close(semantic, text, params, span, result, &mut inside, &mut call) {
                self.0.entry(key).or_default().push(call);
            }
            inside.for_each(drop);
        }
    }

    pub fn emit(self, bodies: &mut Vec<String>) {
        let mut edits = Vec::new();
        for ((params, body), sites) in self.0 {
            if sites.len() < 2 {
                continue;
            }
            let name = format!("j{}", bodies.len());
            let helper = format!("function {name}({params}){body}");
            let original: usize = sites.iter().map(|s| s.range.len()).sum();
            let before = edits.len();
            let mut bytes = helper.len();
            for site in sites {
                let call = format!("{{{}{name}({});}}", site.assign, site.args);
                bytes += call.len();
                edits.push((site.index, site.range, call));
            }
            if bytes < original {
                bodies.push(helper);
            } else {
                edits.truncate(before);
            }
        }
        edits.sort_unstable_by_key(|(i, r, _)| (*i, r.start));
        for (i, r, call) in edits.into_iter().rev() {
            bodies[i].replace_range(r, &call);
        }
    }
}

// Normalize bindings by first appearance, leaving session reads at their original
// evaluation points. Only stable locals can cross the call as arguments.
fn close<'a>(
    semantic: &Semantic,
    text: &str,
    outer: &[String],
    block: Span,
    result: Option<Span>,
    nodes: impl Iterator<Item = AstNode<'a>>,
    call: &mut Call,
) -> Option<(String, String)> {
    let scope = semantic.scoping();
    let tree = semantic.nodes();
    let mut names = HashMap::new();
    let (mut params, mut args) = (Vec::new(), Vec::new());
    let mut out = String::new();
    let mut at = block.start as usize;
    for node in nodes {
        let id = match node.kind() {
            AstKind::BindingIdentifier(x) => x.symbol_id.get()?,
            AstKind::IdentifierReference(x) => {
                let r = scope.get_reference(x.reference_id.get()?);
                let Some(id) = r.symbol_id() else {
                    let name = x.name.as_str();
                    if matches!(name, "eval" | "arguments") {
                        return None;
                    }
                    if outer.iter().any(|s| s == name) && !args.contains(&name) {
                        args.push(name);
                        params.push(name.to_owned());
                    }
                    continue;
                };
                id
            }
            AstKind::ObjectProperty(p) if p.shorthand => return None,
            AstKind::ReturnStatement(_)
                if !tree
                    .ancestor_kinds(node.id())
                    .take_while(|x| x.span() != block)
                    .any(|x| matches!(x, AstKind::ArrowFunctionExpression(_))) =>
            {
                return None
            }
            AstKind::BreakStatement(_)
            | AstKind::ContinueStatement(_)
            | AstKind::Function(_)
            | AstKind::ThisExpression(_)
            | AstKind::AssignmentTargetPropertyIdentifier(_)
            | AstKind::ObjectPattern(_) => return None,
            _ => continue,
        };
        let span = node.span();
        let start = span.start as usize;
        let end = span.end as usize;
        // A staged choice ends each arm with `var bN = value`. Leave
        // that declaration with its readers and return only the value.
        if result == Some(span) {
            if !text.get(at..start)?.ends_with("var ")
                || !text[end..].starts_with('=')
                || names.contains_key(&id)
                || scope
                    .get_resolved_references(id)
                    .any(|r| block.contains_inclusive(tree.kind(r.node_id()).span()))
            {
                return None;
            }
            out.push_str(&text[at..start - 4]);
            out.push_str("return ");
            call.assign = text[start - 4..=end].to_owned();
            at = end + 1;
            continue;
        }
        let index = names.len();
        if let std::collections::hash_map::Entry::Vacant(entry) = names.entry(id) {
            let decl = scope.symbol_span(id);
            let others = scope.symbol_redeclarations(id);
            let mut refs = scope.get_resolved_references(id);
            if block.contains_inclusive(decl) {
                if others.iter().any(|d| !block.contains_inclusive(d.span))
                    || refs.any(|r| !block.contains_inclusive(tree.kind(r.node_id()).span()))
                {
                    return None;
                }
            } else {
                if decl.start >= block.start
                    || others.iter().any(|d| d.span.start >= block.start)
                    || refs.any(|r| r.is_write())
                {
                    return None;
                }
                args.push(scope.symbol_name(id));
                params.push(format!("$J{index}"));
            }
            entry.insert(format!("$J{index}"));
        }
        out.push_str(text.get(at..start)?);
        out.push_str(&names[&id]);
        at = end;
    }
    out.push_str(text.get(at..block.end as usize)?);
    call.args = args.join(",");
    (args.len() <= 32).then(|| (params.join(","), out))
}

#[test]
fn shared_arms_return_the_join_and_keep_each_capture() {
    let mut bodies = Vec::new();
    let mut arms = Arms::default();
    let work = "value++;".repeat(512);
    for i in 0..2 {
        let body = format!("var l{i}=p+{i};if(p){{var value=l{i};{work}var b{i}=value;}}else{{var b{i}=0;}}out.push(b{i});");
        let prefix = format!("function j{i}(p){{");
        crate::chunk_api::action_helpers(&body, &["p"], |tree, params| {
            arms.record(i, prefix.len(), &body, tree, &params);
        })
        .unwrap();
        bodies.push(format!("{prefix}{body}}}"));
    }
    arms.emit(&mut bodies);
    let code = bodies.concat();
    assert_eq!(code.matches("++;").count(), 512);
    assert_eq!(
        crate::tests::run_js(&format!(
            "let out=[];{code}j0(4);j1(5);j1(0);console.log(out.join(','));"
        )),
        b"516,518,0\n"
    );
}

#[test]
fn arms_with_a_shared_write_or_an_escaping_local_stay_inline() {
    for branch in [
        "capture++;",
        "var escaped=1;",
        "var hidden={capture};",
        "var local;({local}=data);",
        "s=2;",
    ] {
        let body = format!(
            "var capture=0;if(s){{{branch}{}}}use(escaped);",
            "read(capture);".repeat(320)
        );
        let mut arms = Arms::default();
        crate::chunk_api::action_helpers(&body, &["s"], |tree, params| {
            arms.record(0, 0, &body, tree, &params)
        })
        .unwrap();
        assert!(arms.0.is_empty(), "{branch}");
    }
}
