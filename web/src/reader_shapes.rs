//! Share the bodies of release view readers across node keys and session references.
use oxc_ast::AstKind;
use oxc_span::{GetSpan, Span};
use std::collections::BTreeMap;

fn slots(source: &str) -> Result<Vec<Span>, String> {
    crate::chunk_api::module(source, |semantic| {
        let nodes = semantic.nodes();
        let scope = semantic.scoping();
        let mut out = Vec::new();
        let numbered = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        for node in nodes.iter() {
            match node.kind() {
                AstKind::ArrowFunctionExpression(_) | AstKind::ThisExpression(_) => {
                    return Vec::new()
                }
                AstKind::Function(f) if f.span.start != 0 => return Vec::new(),
                AstKind::StringLiteral(lit) => {
                    let Some(name) = lit.value.as_str() else {
                        continue;
                    };
                    if name
                        .strip_prefix("binding:")
                        .or_else(|| name.strip_prefix('n'))
                        .is_some_and(numbered)
                        && matches!(
                            nodes.parent_kind(node.id()),
                            AstKind::BinaryExpression(_) | AstKind::CallExpression(_)
                        )
                    {
                        out.push(lit.span);
                    }
                }
                _ => {}
            }
        }
        for (name, refs) in scope.root_unresolved_references() {
            let name = name.as_str();
            if !name.strip_prefix(['d', 'j']).is_some_and(numbered) {
                continue;
            }
            for &id in refs {
                let r = scope.get_reference(id);
                let node = r.node_id();
                if r.is_write() {
                    return Vec::new();
                }
                match nodes.parent_kind(node) {
                    AstKind::CallExpression(_) | AstKind::ArrayExpression(_) => {}
                    AstKind::ObjectProperty(p) if !p.shorthand => {}
                    _ => continue,
                }
                out.push(nodes.kind(node).span());
            }
        }
        out.sort_unstable_by_key(|span| span.start);
        out
    })
}

pub(super) fn share(bodies: &mut Vec<String>) {
    // Flat readers have simple parameters and can bind frame slots. Outlining
    // keeps each call under its original guard by passing the function itself.
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (index, source) in bodies.iter().enumerate() {
        if !(80..4096).contains(&source.len())
            || source.contains("$Q")
            || source.contains("arguments")
            || !source.starts_with("function j")
        {
            continue;
        }
        let Some((prefix, expr)) = source.split_once("){") else {
            continue;
        };
        let Some((name, args)) = prefix.split_once('(') else {
            continue;
        };
        if !matches!(args, "items,k" | "k,items" | "_,k" | "_,k,env" | "k")
            || !(expr.starts_with("return ") || args == "_,k,env" && expr.starts_with("const "))
        {
            continue;
        }
        // Session constants are initialized before the first view. The
        // unresolved d and j names are immutable in this scope.
        let mut params = Vec::new();
        let mut template = String::new();
        let mut at = source.len() - expr.len();
        // A declaration can still contain marks for a later emission pass.
        // Only a complete expression is eligible for sharing.
        let Ok(spans) = slots(source) else {
            continue;
        };
        for span in spans {
            let value = &source[span.start as usize..span.end as usize];
            let n = params.iter().position(|s| *s == value).unwrap_or_else(|| {
                params.push(value);
                params.len() - 1
            });
            template.push_str(&source[at..span.start as usize]);
            template.push_str(&format!("$Q{n}"));
            at = span.end as usize;
        }
        if params.is_empty() || params.len() > 32 {
            continue;
        }
        template.push_str(&source[at..]);
        groups
            .entry((args.to_owned(), template, params.len()))
            .or_default()
            .push((index, name.to_owned(), params.join(",")));
    }
    for ((args, template, count), sites) in groups {
        if sites.len() < 2 {
            continue;
        }
        let name = format!("j{}", bodies.len());
        let params = (0..count)
            .map(|i| format!("$Q{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let shared = format!("function {name}({args},{params}){{{template}");
        let mut printed = shared.len();
        let mut original = 0;
        let mut calls = Vec::new();
        for (index, prefix, values) in sites {
            let call = format!("{prefix}({args}){{return {name}({args},{values})}}");
            printed += call.len();
            original += bodies[index].len();
            calls.push((index, call));
        }
        if printed < original {
            for (index, call) in calls {
                bodies[index] = call;
            }
            bodies.push(shared);
        }
    }
}
