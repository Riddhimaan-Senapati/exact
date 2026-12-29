//! Pane allocation belongs to the last scene the host accepted (LLP 1212.000 D2).
use super::*;
use exact_core_plan::host_facts::{RouteAllocation, NAVIGATION_SURFACE};
use exact_scene::{Snapshot, Table};

#[derive(Default)]
pub(super) struct Presented {
    widths: BTreeMap<u32, f32>,
    changed: bool,
}

impl Presented {
    pub fn for_plan(plan: &Plan) -> Option<Box<Self>> {
        (plan.router.is_some()
            && exact_core_plan::host_facts::plan_reads_surface(plan, NAVIGATION_SURFACE))
        .then(Box::default)
    }

    pub fn observe(&mut self, revision: &Revision) {
        self.changed |= revision.header.whole != 0
            || !revision.entries.is_empty()
            || !revision.covered.is_empty()
            || revision.removals.iter().any(|r| {
                r.table == Table::Entry as u32
                    || r.table == Table::Covered as u32
                    || (r.table == Table::Node as u32 && self.widths.contains_key(&(r.key as u32)))
            })
            || revision
                .nodes
                .iter()
                .any(|n| self.widths.get(&n.node).is_some_and(|&w| w != n.width));
    }

    fn sample(&mut self, scene: &Snapshot) -> Vec<RouteAllocation> {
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
        self.widths.clear();
        let mut result = Vec::new();
        // A sheet blocks the backdrop's input, but leaves its panes visible.
        for (_, layer) in layers.range(first..) {
            let hidden = Snapshot::covered_entry_roots(layer.iter().copied());
            for e in layer.iter().filter(|e| !hidden.contains(&e.node)) {
                if let Some(item) = scene.item(e.node) {
                    self.widths.insert(e.node, item.node.width);
                    result.push(RouteAllocation {
                        visit: e.visit,
                        interactive: !scene.navigation_covered(e.node),
                        width: item.node.width,
                    });
                }
            }
        }
        result
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn publish_route_allocations(&mut self) {
        let Some(sample) = self.view.presented.as_mut().filter(|p| p.changed) else {
            return;
        };
        let entries = sample.sample(&self.view.scene.snapshot());
        sample.changed = false;
        if let Some(session) = &mut self.session {
            match session.set_presented_visits(entries) {
                Ok(true) => self.publish_turn(false),
                Ok(false) => {}
                Err(_) => sample.changed = true,
            }
        }
    }
}
