//! Name the expression that reads a state which the page does not publish.
use crate::plan::Plan;
use exact_diag::Range;
use exact_plan::{Code, ComponentUsesId, Opcode};
use std::path::Path;

enum Reader {
    Binding(usize, exact_plan::BindingsRow),
    Region(usize),
    Call(ComponentUsesId),
}

impl Reader {
    fn place<'a>(&self, map: &'a contract::SourceMap, app: &Path) -> Option<(&'a str, Range)> {
        use crate::provenance::{binding, first_line};
        match self {
            Self::Binding(site, row) => {
                binding(map, *site, row, app).or_else(|| first_line(map, map.node(*site)?, app))
            }
            Self::Region(id) => first_line(map, map.region(*id)?, app),
            Self::Call(id) => first_line(map, map.component_use(*id)?, app),
        }
    }
}

fn readers<'a>(plan: &'a Plan<'_>) -> impl Iterator<Item = (Code, Reader)> + 'a {
    let bindings = plan.nodes.iter().enumerate().flat_map(move |(site, node)| {
        crate::plan::bindings(plan, &node).map(move |row| (row.expr, Reader::Binding(site, row)))
    });
    let regions = plan
        .regions
        .iter()
        .enumerate()
        .flat_map(|(id, row)| [row.subject, row.key].map(|code| (code, Reader::Region(id))));
    let calls = plan
        .component_uses
        .iter()
        .enumerate()
        .flat_map(move |(id, row)| {
            row.args
                .iter()
                .map(move |a| (plan.arg(a).expr, Reader::Call(ComponentUsesId(id as u32))))
        });
    bindings.chain(regions).chain(calls)
}

const MISSING: &str = ", which is missing from the page's dependencies";

fn message(plan: &Plan, slot: u32, place: Option<&(&str, Range)>) -> String {
    let name = plan.str(plan.slots[slot as usize].name);
    let reader = place.map_or_else(
        || "The view".into(),
        |(text, at)| format!("`{text}` at {}:{}:{}", at.file, at.line, at.column),
    );
    format!("{reader} reads the state `{name}`{MISSING}")
}

/// Why the page cannot print or follow a read of this slot in `code`.
pub(crate) fn why(plan: &Plan, slot: u32, code: Code) -> String {
    // A read in a derive belongs to the first expression that takes the derive.
    let place = plan.places.and_then(|(map, app)| {
        let (_, reader) = readers(plan)
            .find(|&(root, _)| root == code || crate::active::walks_through(plan, root, code))?;
        reader.place(map, app)
    });
    message(plan, slot, place.as_ref())
}

/// The range that a message of [`why`] names.
pub(crate) fn range(
    plan: &Plan,
    map: &contract::SourceMap,
    app: &Path,
    why: &str,
) -> Option<Range> {
    // The census also asks about unrelated plan and region diagnostics.
    let prefix = why.strip_suffix(MISSING)?.strip_suffix('`')?;
    readers(plan).find_map(|(code, reader)| {
        crate::active::access(plan, code, Opcode::LoadSlot)
            .into_iter()
            .filter(|&slot| prefix.ends_with(plan.str(plan.slots[slot as usize].name)))
            .find_map(|slot| {
                let place = reader.place(map, app)?;
                (message(plan, slot, Some(&place)) == why).then_some(place.1)
            })
    })
}

#[cfg(test)]
#[path = "binding_missing_tests.rs"]
mod tests;
