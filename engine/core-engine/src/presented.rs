//! Pane allocation belongs to the last scene the host accepted (LLP 1212.000 D2).
use super::*;
use exact_core_plan::host_facts::RouteAllocation;
use exact_scene::{Snapshot, Table};

#[derive(Default)]
pub(super) struct Presented {
    roots: Option<Vec<(u32, u64)>>,
    viewport: [f32; 2],
    pending: Vec<RouteAllocation>,
}

impl Presented {
    pub fn observe(&mut self, revision: &Revision, viewport: [f32; 2]) {
        self.viewport = viewport;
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
            if e.visit & exact_route::PLACEHOLDER_VISIT_BIT != 0 || (tabbed && e.stack().is_none())
            {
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

    // Freeze the sample with the revision. A resize or input turn can arrive before its receipt.
    pub fn measure(
        &mut self,
        scene: &Snapshot,
        hidden: impl Fn(u32) -> bool,
        travel: impl Fn(u32) -> [f64; 2],
    ) {
        let roots = self.roots.get_or_insert_with(|| Self::visible_roots(scene));
        self.pending.clear();
        self.pending
            .extend(roots.iter().filter_map(|&(node, visit)| {
                let width = visible_width(scene, node, self.viewport, &travel)?;
                (!hidden(node)).then(|| RouteAllocation {
                    visit,
                    interactive: !scene.inert(node),
                    width,
                })
            }));
    }
}

/// Clip in each parent's coordinates. Even a sliver counts, and reports the whole pane width.
fn visible_width(
    scene: &Snapshot,
    node: u32,
    [width, height]: [f32; 2],
    travel: impl Fn(u32) -> [f64; 2],
) -> Option<f32> {
    if width <= 0. || height <= 0. {
        return None;
    }
    let mut at = &scene.item(node)?.node;
    let full = at.width;
    let (mut left, mut top, mut right, mut bottom) =
        (0., 0., f64::from(full), f64::from(at.height));
    loop {
        if scene.display_none(at.node) || left >= right || top >= bottom {
            return None;
        }
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        left += x;
        right += x;
        top += y;
        bottom += y;
        let Some(parent) = scene.parent(at.node) else {
            return (left < width.into() && top < height.into() && right > 0. && bottom > 0.)
                .then_some(full);
        };
        at = &scene.item(parent)?.node;
        if at.flags & exact_scene::flag::SCROLLS != 0 {
            let [dx, dy] = travel(parent);
            left -= dx;
            right -= dx;
            top -= dy;
            bottom -= dy;
        }
        if let Some((clip, _)) = scene.row::<exact_scene::ClipRect>(parent) {
            left = left.max(clip.x.into());
            top = top.max(clip.y.into());
            right = right.min((clip.x + clip.width).into());
            bottom = bottom.min((clip.y + clip.height).into());
        }
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn measure_route_allocations(&mut self, revision: Option<&Revision>) {
        let Some(sample) = self
            .view
            .measured
            .as_mut()
            .and_then(|m| m.presented.as_mut())
        else {
            return;
        };
        let Some(session) = &self.session else { return };
        if let Some(revision) = revision {
            sample.observe(revision, self.window.layout_env().viewport);
        }
        let scene = self.view.scene.snapshot();
        let numbers = &self.view.numbers;
        sample.measure(
            &scene,
            |node| {
                self.view.sites.projects_visibility()
                    && numbers
                        .id(node)
                        .is_some_and(|id| publication::visibility::hidden(&session.reader(), id))
            },
            |node| {
                numbers
                    .id(node)
                    .map_or([0.; 2], |id| Self::travel(session, numbers, id))
            },
        );
    }

    pub(super) fn publish_route_allocations(&mut self) {
        let Some(sample) = self
            .view
            .measured
            .as_ref()
            .and_then(|m| m.presented.as_ref())
        else {
            return;
        };
        let Some(session) = &mut self.session else {
            return;
        };
        if let Ok(true) = session.set_presented_visits(sample.pending.iter().cloned()) {
            self.publish_turn(false);
        }
    }
}
