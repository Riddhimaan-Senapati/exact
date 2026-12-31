//! Pane allocation belongs to the last scene the host accepted (LLP 1212.000 D2).
use super::*;
use exact_core_plan::host_facts::{RouteAllocation, NAVIGATION_SURFACE};
use exact_scene::{Snapshot, Table};

#[derive(Default)]
pub(super) struct Presented {
    roots: Option<Vec<(u32, u64)>>,
}

impl Presented {
    pub fn for_plan(plan: &Plan) -> Option<Box<Self>> {
        (plan.router.is_some()
            && exact_core_plan::host_facts::plan_reads_surface(plan, NAVIGATION_SURFACE))
        .then(Box::default)
    }

    pub fn observe(&mut self, revision: &Revision) {
        if revision.header.whole != 0
            || !revision.entries.is_empty()
            || revision
                .removals
                .iter()
                .any(|r| r.table == Table::Entry as u32)
        {
            self.roots = None;
        }
    }

    fn visible_roots(scene: &Snapshot) -> Vec<(u32, u64)> {
        let entries = scene.entries();
        let tabbed = entries.iter().any(|(e, _)| e.stack().is_some());
        let mut layers = BTreeMap::<_, Vec<_>>::new();
        let mut first = 0;
        for &(e, _) in entries {
            if tabbed && e.stack().is_none() {
                continue;
            }
            if e.presentation == Presentation::FullScreen as u32 {
                first = first.max(e.modal_group);
            }
            layers.entry(e.modal_group).or_default().push(e);
        }
        let mut result = Vec::new();
        // A sheet blocks the backdrop's input, but leaves its panes visible.
        for (_, layer) in layers.range(first..) {
            let hidden = Snapshot::covered_entry_roots(layer.iter().copied());
            for e in layer.iter().filter(|e| !hidden.contains(&e.node)) {
                result.push((e.node, e.visit));
            }
        }
        result
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn publish_route_allocations(&mut self) {
        let (Some(presented), Some(session)) = (&mut self.view.presented, &mut self.session) else {
            return;
        };
        let scene = self.view.scene.snapshot();
        let roots = presented
            .roots
            .get_or_insert_with(|| Presented::visible_roots(scene));
        // An ancestor may become inert without changing the visit or the pane's size.
        let entries = roots.iter().filter_map(|&(node, visit)| {
            Some(RouteAllocation {
                visit,
                interactive: !scene.inert(node),
                width: scene.item(node)?.node.width,
            })
        });
        if let Ok(true) = session.set_presented_visits(entries) {
            self.publish_turn(false);
        }
    }
}
