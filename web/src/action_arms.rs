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
pub(crate) struct Arms(BTreeMap<(bool, String, String), Vec<Call>>);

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
        // Look for whole arms first, then smaller choices inside unmatched arms.
        // Within each pass candidates are disjoint, even on a deep tree.
        for choice in [false, true] {
            let mut nodes = tree.iter().copied().peekable();
            while let Some(node) = nodes.next() {
                let (span, last) = match (choice, node.kind()) {
                    (false, AstKind::BlockStatement(block))
                        if (crate::chunk_api::HOIST_THRESHOLD_BYTES..=128 * 1024)
                            .contains(&(block.span.size() as usize))
                            && matches!(tree.parent_kind(node.id()), AstKind::IfStatement(_)) =>
                    {
                        (block.span, block.body.last())
                    }
                    (true, AstKind::IfStatement(branch)) => {
                        let Some(next) = following(branch.span, tree.parent_kind(node.id())) else {
                            continue;
                        };
                        let pair = Span::new(branch.span.start, next.span().end);
                        if !(256..crate::chunk_api::HOIST_THRESHOLD_BYTES)
                            .contains(&(pair.size() as usize))
                        {
                            continue;
                        }
                        (pair, Some(next))
                    }
                    _ => continue,
                };
                if tree.ancestor_kinds(node.id()).any(|x| {
                    !matches!(
                        x,
                        AstKind::Program(_) | AstKind::IfStatement(_) | AstKind::BlockStatement(_)
                    )
                }) {
                    continue;
                }
                let mut inside =
                    std::iter::from_fn(|| nodes.next_if(|n| span.contains_inclusive(n.span())));
                let result = match last {
                    Some(Statement::VariableDeclaration(v))
                        if v.declarations.len() == 1 && v.declarations[0].init.is_some() =>
                    {
                        Some(v.declarations[0].id.span())
                    }
                    _ if choice => continue,
                    _ => None,
                };
                let mut call = Call {
                    index,
                    range: offset + span.start as usize..offset + span.end as usize,
                    assign: String::new(),
                    args: String::new(),
                };
                if let Some((params, body)) =
                    close(semantic, text, params, span, result, &mut inside, &mut call)
                {
                    let body = if choice { format!("{{{body}}}") } else { body };
                    self.0.entry((choice, params, body)).or_default().push(call);
                }
                inside.for_each(drop);
            }
        }
    }

    pub fn emit(self, bodies: &mut Vec<String>) {
        let mut edits: BTreeMap<_, (usize, String)> = BTreeMap::new();
        // Whole arms sort first. A smaller choice must still have two
        // copies after excluding the ranges replaced by a shared arm.
        for ((choice, params, body), mut sites) in self.0 {
            if choice {
                sites.retain(|s| {
                    edits
                        .range(..(s.index, s.range.end))
                        .next_back()
                        .is_none_or(|(&(i, _), (end, _))| i != s.index || *end <= s.range.start)
                });
            }
            if sites.len() < 2 {
                continue;
            }
            let name = format!("j{}", bodies.len());
            let helper = format!("function {name}({params}){body}");
            let original: usize = sites.iter().map(|s| s.range.len()).sum();
            let mut calls = Vec::with_capacity(sites.len());
            let mut bytes = helper.len();
            for site in sites {
                let call = format!("{{{}{name}({});}}", site.assign, site.args);
                bytes += call.len();
                calls.push(((site.index, site.range.start), (site.range.end, call)));
            }
            if bytes < original {
                edits.extend(calls);
                bodies.push(helper);
            }
        }
        for ((index, start), (end, call)) in edits.into_iter().rev() {
            bodies[index].replace_range(start..end, &call);
        }
    }
}

// Ordered expressions often choose a temporary in two arms, then bind
// a local from it. The declaration gives the pair one result to return.
fn following<'a>(span: Span, parent: AstKind<'a>) -> Option<&'a Statement<'a>> {
    let siblings = match parent {
        AstKind::Program(p) => &p.body,
        AstKind::BlockStatement(block) => &block.body,
        _ => return None,
    };
    siblings.get(siblings.partition_point(|s| s.span().start < span.end))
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

#[cfg(test)]
fn shared_handlers(handler: impl Fn(usize) -> String) -> String {
    let mut bodies = Vec::new();
    let mut arms = Arms::default();
    for i in 0..2 {
        let body = handler(i);
        let prefix = format!("function j{i}(p){{");
        crate::chunk_api::action_helpers(&body, &["p"], |tree, params| {
            arms.record(i, prefix.len(), &body, tree, &params);
        })
        .unwrap();
        bodies.push(format!("{prefix}{body}}}"));
    }
    arms.emit(&mut bodies);
    bodies.concat()
}

#[test]
fn shared_arms_return_the_join_and_keep_each_capture() {
    let work = "value++;".repeat(512);
    let code = shared_handlers(|i| {
        format!("var l{i}=p+{i};if(p){{var value=l{i};{work}var b{i}=value;}}else{{var b{i}=0;}}out.push(b{i});")
    });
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

#[test]
fn a_shared_choice_keeps_its_result_and_skips_an_already_shared_arm() {
    let work = "log.push(p);".repeat(32);
    let code = shared_handlers(|i| {
        let choice = |n| {
            format!(
                "if(p){{{work}var b{n}=a{i};}}else{{var b{n}=10;}}var c{n}=b{n}+1;out.push(c{n});"
            )
        };
        format!(
            "var a{i}=p+{i};{}if(p){{{}{}}}",
            choice(i),
            choice(i + 2),
            "log.push(0);".repeat(350)
        )
    });
    assert_eq!(code.matches("log.push(p);").count(), 64);
    assert_eq!(
        crate::tests::run_js(&format!(
            "let log=[],out=[];{code}j0(3);j1(4);j1(0);console.log(out.join(','),log.filter(Boolean).length);"
        )),
        b"4,4,6,6,11 128\n"
    );
}
