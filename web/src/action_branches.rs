//! Repeated action calls appear inline inside larger handlers. Give a large
//! conditional arm its own function when it can take its lexical inputs by value.
use super::ViewFunctions;
use oxc_ast::AstKind;
use oxc_semantic::Semantic;
use oxc_span::GetSpan;
use std::{borrow::Cow, collections::HashMap};

pub(super) fn share<'a>(
    view: &mut ViewFunctions,
    source: &'a str,
    params: &[String],
    semantic: &Semantic,
) -> Cow<'a, str> {
    let threshold = crate::chunk_api::HOIST_THRESHOLD_BYTES;
    if source.len() <= threshold || source.contains("$$") {
        return Cow::Borrowed(source);
    }

    let nodes = semantic.nodes();
    let scope = semantic.scoping();
    let mut arms = Vec::new();
    let mut uses = Vec::new();
    let mut bounds = HashMap::new();

    for node in nodes.iter() {
        let span = node.kind().span();
        // Lexical order only establishes the last write in straight-line code.
        let deferred_or_repeated = || {
            nodes.ancestor_kinds(node.id()).any(|a| {
                matches!(
                    a,
                    AstKind::Function(_)
                        | AstKind::ArrowFunctionExpression(_)
                        | AstKind::ForStatement(_)
                        | AstKind::ForInStatement(_)
                        | AstKind::ForOfStatement(_)
                        | AstKind::WhileStatement(_)
                        | AstKind::DoWhileStatement(_)
                )
            })
        };
        let (symbol, write) = match node.kind() {
            AstKind::BlockStatement(_)
                if span.size() as usize > threshold
                    && matches!(nodes.parent_kind(node.id()), AstKind::IfStatement(_)) =>
            {
                if !deferred_or_repeated() {
                    arms.push(span);
                }
                continue;
            }
            AstKind::AwaitExpression(_) => return Cow::Borrowed(source),
            AstKind::IdentifierReference(i) => {
                if i.name == "arguments" {
                    return Cow::Borrowed(source);
                }
                let reference = scope.get_reference(i.reference_id.get().unwrap());
                let id = reference.symbol_id();
                if id.is_none() && !params.iter().any(|p| p == i.name.as_str()) {
                    continue;
                }
                ((i.name.as_str(), id), reference.is_write())
            }
            AstKind::BindingIdentifier(i) => ((i.name.as_str(), i.symbol_id.get()), true),
            // Renaming shorthand would also change the object's property.
            AstKind::BindingProperty(p) if p.shorthand => return Cow::Borrowed(source),
            AstKind::ObjectProperty(p) if p.shorthand => return Cow::Borrowed(source),
            AstKind::AssignmentTargetPropertyIdentifier(_) | AstKind::ThisExpression(_) => {
                return Cow::Borrowed(source)
            }
            _ => continue,
        };
        let (extent, assigned) = bounds.entry(symbol).or_insert((span, 0));
        *extent = extent.merge(span);
        if write {
            *assigned = if matches!(node.kind(), AstKind::IdentifierReference(_))
                && deferred_or_repeated()
            {
                u32::MAX
            } else {
                (*assigned).max(span.end)
            };
        }
        uses.push((span, symbol));
    }

    // Prefer the innermost large arm. Leave the smaller decisions around it
    // in the handler and keep the original order of all effects.
    uses.sort_unstable_by_key(|(s, _)| s.start);
    let mut edits = Vec::new();
    let mut last = source.len() as u32;
    'arm: for arm in arms.into_iter().rev() {
        if arm.end > last {
            continue;
        }
        let mut names = HashMap::new();
        let mut inputs = Vec::new();
        let mut args = Vec::new();
        let mut body = String::new();
        let mut at = arm.start as usize + 1;
        let index = uses.partition_point(|(s, _)| s.start < arm.start);
        for &(site, id) in uses[index..].iter().take_while(|(s, _)| s.start < arm.end) {
            let (extent, assigned) = bounds[&id];
            let captured = id.1.is_none() || extent.start < arm.start;
            // A local declared here must not escape. A captured value must
            // already be final, even when a queued write reads it later.
            if (captured && assigned > arm.start) || (!captured && extent.end > arm.end) {
                continue 'arm;
            }
            let next = names.len();
            let alias = names.entry(id).or_insert_with(|| {
                let alias = format!("$${next}");
                if captured {
                    inputs.push(alias.clone());
                    args.push(id.0);
                }
                alias
            });
            body.push_str(&source[at..site.start as usize]);
            body.push_str(alias);
            at = site.end as usize;
        }
        body.push_str(&source[at..arm.end as usize - 1]);
        // Do not turn a long sequence of reads into an oversized argument list.
        if args.len() > 128 {
            continue;
        }
        let name = view.declare(&inputs.join(","), &body);
        edits.push((arm, format!("{{{name}({});}}", args.join(","))));
        last = arm.start;
    }
    if edits.is_empty() {
        return Cow::Borrowed(source);
    }
    let mut out = String::new();
    let mut at = 0;
    for (s, call) in edits.into_iter().rev() {
        out.push_str(&source[at..s.start as usize]);
        out.push_str(&call);
        at = s.end as usize;
    }
    out.push_str(&source[at..]);
    Cow::Owned(out)
}
