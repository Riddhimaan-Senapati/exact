use super::{
    last_prop, node_scope, single_constant_word, uses_any_prop, BTreeSet, NodesId, Plan, PropId,
};

/// Lowering checks the literal pair. Match its branch and row here too, so a hint
/// elsewhere with the same id cannot exempt an unrelated popover from admission.
pub(super) fn targets(plan: &Plan) -> BTreeSet<NodesId> {
    use PropId::*;
    if !uses_any_prop(plan, &[Interestfor]) {
        return BTreeSet::new();
    }
    let word =
        |node: &super::NodesRow, prop| single_constant_word(plan, &last_prop(plan, node, prop)?);
    let scoped = |index: usize, node: &super::NodesRow, prop| {
        word(node, prop).zip(node_scope(plan, NodesId(index as u32)))
    };
    let targets: BTreeSet<_> = plan
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| scoped(index, &node, Interestfor))
        .collect();
    plan.nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let mode = word(&node, Popover)?;
            if mode == "hint"
                || mode == "manual" && word(&node, AccessibilityRole).as_deref() == Some("tooltip")
            {
                targets
                    .contains(&scoped(index, &node, Id)?)
                    .then_some(NodesId(index as u32))
            } else {
                None
            }
        })
        .collect()
}
