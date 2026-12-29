//! Give repeated readers one implementation and close over each site's constants.
use super::ViewFunctions;
use crate::{chunk_api::HOIST_THRESHOLD_BYTES, css_sheet::Sheet, plan::Plan};
use oxc_ast::AstKind;
use oxc_span::GetSpan;
use std::collections::HashMap;

impl ViewFunctions {
    pub fn share_readers(&mut self, plan: &Plan, sheet: &Sheet) {
        if self.bodies.iter().map(String::len).sum::<usize>() < HOIST_THRESHOLD_BYTES {
            return;
        }
        let mut groups = HashMap::<_, Vec<_>>::new();
        for (i, body) in self.bodies.iter().enumerate() {
            // Leave larger functions at the top level (LLP 1191).
            if !body.starts_with("function j")
                || body.contains("$J")
                || body.len() >= HOIST_THRESHOLD_BYTES
            {
                continue;
            }
            if let Some((parts, values)) = split(body, &self.bodies[..i], plan, sheet) {
                groups.entry(parts).or_default().push((i, values));
            }
        }
        let mut edits = Vec::new();
        for (parts, rows) in groups {
            let before: usize = rows.iter().map(|(i, _)| self.bodies[*i].len()).sum();
            if rows.len() < 3 || before < HOIST_THRESHOLD_BYTES {
                continue;
            }
            let (first, values) = &rows[0];
            // Leave every common value in place, including long style and text literals.
            let fields: Vec<_> = (0..values.len())
                .filter(|&i| rows.iter().any(|(_, row)| row[i] != values[i]))
                .collect();
            if fields.is_empty() || fields.len() > 64 {
                continue;
            }
            let args = fields
                .iter()
                .map(|i| format!("$J{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let mut factory = format!("function $Jf{first}({args}){{return function");
            for (i, value) in values.iter().enumerate() {
                factory.push_str(parts[i]);
                if fields.binary_search(&i).is_ok() {
                    factory.push_str(&format!("($J{i})"));
                } else {
                    factory.push_str(value);
                }
            }
            factory.push_str(parts.last().unwrap());
            factory.push('}');
            let from = edits.len();
            let mut after = factory.len();
            for (i, row) in &rows {
                let args = fields.iter().map(|&j| row[j]).collect::<Vec<_>>().join(",");
                let declaration = format!("const j{i}=$Jf{first}({args});");
                after += declaration.len();
                edits.push((*i, declaration));
            }
            if after < before && factory.len() < HOIST_THRESHOLD_BYTES {
                edits[from].1.push_str(&factory);
            } else {
                edits.truncate(from);
            }
        }
        for (i, body) in edits {
            self.bodies[i] = body;
        }
    }
}

// Keep keys and bindings in the source. Only primitive values and stable functions
// already available when the factory runs can be passed as arguments.
fn split<'a>(
    body: &'a str,
    earlier: &[String],
    plan: &Plan,
    sheet: &Sheet,
) -> Option<(Vec<&'a str>, Vec<&'a str>)> {
    let source = sheet.parseable(body);
    let alloc = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&alloc, &source, oxc_span::SourceType::mjs()).parse();
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let semantic = oxc_semantic::SemanticBuilder::new()
        .with_build_nodes(true)
        .build(&parsed.program)
        .semantic;
    let nodes = semantic.nodes();
    let mut parts = Vec::new();
    let mut values = Vec::new();
    let mut start = body.find('(')?;
    for node in nodes.iter() {
        let span = node.kind().span();
        match node.kind() {
            AstKind::StringLiteral(_) | AstKind::NumericLiteral(_) => {
                if matches!(nodes.parent_kind(node.id()), AstKind::ObjectProperty(p) if p.key.span()==span)
                {
                    continue;
                }
            }
            AstKind::IdentifierReference(id) => {
                let name = id.name.as_str();
                let child = name
                    .strip_prefix('j')
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|n| earlier.get(n))
                    .is_some_and(|s| s.starts_with("function j"));
                let derive = name
                    .strip_prefix('d')
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|n| plan.facts.derive_functions.borrow().contains_key(&n));
                let reference = semantic.scoping().get_reference(id.reference_id.get()?);
                if !(child || derive)
                    || reference.is_write()
                    || reference.symbol_id().is_some()
                    || matches!(nodes.parent_kind(node.id()), AstKind::ObjectProperty(p) if p.shorthand)
                {
                    continue;
                }
            }
            _ => continue,
        }
        parts.push(body.get(start..span.start as usize)?);
        values.push(span.source_text(body));
        start = span.end as usize;
    }
    parts.push(&body[start..]);
    Some((parts, values))
}
