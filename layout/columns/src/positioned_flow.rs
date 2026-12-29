//! Place positioned descendants from their containing block's first
//! column and the physical height of each track.
use super::*;

pub(super) fn can_place(style: &BoxStyle, outer: &BoxStyle) -> bool {
    style.position == Position::Relative
        && style.size_containment().is_none()
        && (style.display == Display::Block
            || matches!(style.display, Display::Flex | Display::Grid)
                && !outer.is_scroll_container()
                && outer.column_style().fill == ColumnFill::Auto
                && matches!(outer.size[1], LengthValue::Px(_)))
        && !style.is_scroll_container()
        && !style.establishes_columns()
        && style.float == FloatSide::None
}

/// A direct block at the same block-start as its positioned parent has
/// the parent's cut ordinals until its own border box ends.
pub(super) fn aligned_leaf(ctx: &StepContext<'_>, parent: &Fragment) -> Option<PlacedChild> {
    let child = *parent.children.get(0)?;
    let f = ctx.arena.get(child.fragment);
    let plain = |f: &Fragment| {
        let s = ctx.tree.style(f.node);
        s.display == Display::Block
            && !s.establishes_columns()
            && !s.is_scroll_container()
            && !s.column_style().avoid_inside
            && !s.column_style().clone_decorations
            && s.column_style().breaks == [ColumnBreak::Auto; 2]
            && f.lines.is_none()
            && f.padding == LayoutSides::default()
            && f.border == LayoutSides::default()
    };
    (parent.children.len() == 1
        && child.offset.y == ZERO
        && f.size.height <= parent.size.height
        && plain(parent)
        && plain(&f)
        && f.children.is_empty()
        && !cut::monolithic(ctx.tree, f.node)
        && ctx.tree.style(f.node).position == Position::Static
        && ctx.tree.style(f.node).float == FloatSide::None)
        .then_some(child)
}

pub(super) type StaticStarts = std::collections::HashMap<NodeKey, StaticStart>;

#[derive(Clone, Copy)]
pub(super) enum StaticStart {
    In(u32),
    After(u32),
}

impl StaticStart {
    pub fn resolve(self, columns: &[RecordedColumn], y: U) -> (u32, U) {
        self.resolve_with(y, |k| columns[k].start)
    }

    fn resolve_with(self, y: U, origin: impl FnOnce(usize) -> U) -> (u32, U) {
        match self {
            Self::In(k) => (k, y - origin(k as usize)),
            Self::After(k) => (k + 1, ZERO),
        }
    }
}

pub(super) type FlowContainers = std::collections::HashMap<NodeKey, PlacedChild>;

/// A forced break can reverse the order of offsets. Record the first
/// piece of each parent and the last piece of its in-flow children in
/// tree order, both for unbounded runs and for the final columns.
#[derive(Default)]
struct Anchors {
    first: std::collections::HashMap<NodeKey, Option<u32>>,
    last: StaticStarts,
    stack: Vec<(PlacedChild, bool)>,
}

fn automatic(style: &BoxStyle) -> bool {
    style.inset[0].is_auto() && style.inset[2].is_auto()
}

impl Anchors {
    fn path(&mut self, ctx: &StepContext<'_>, node: NodeKey) {
        let mut parent = ctx.tree.parent(node);
        while let Some(p) = parent {
            if p == ctx.node || self.first.contains_key(&p) {
                break;
            }
            if ctx.tree.style(p).display != Display::Contents {
                self.first.insert(p, None);
            }
            parent = ctx.tree.parent(p);
        }
    }

    fn containers(ctx: &StepContext<'_>, containers: &FlowContainers, measuring: bool) -> Self {
        let mut anchors = Self::default();
        for container in containers.values() {
            let f = ctx.arena.borrow(container.fragment);
            for c in f.children.iter() {
                let node = ctx.arena.borrow(c.fragment).node;
                let style = ctx.tree.style(node);
                if exact_layout_block::positioned(style) && (measuring || automatic(style)) {
                    anchors.path(ctx, node);
                }
            }
        }
        anchors
    }

    fn visit(&mut self, ctx: &StepContext<'_>, column: u32, piece: PlacedChild) {
        self.stack.push((piece, false));
        while let Some((c, inside_whole)) = self.stack.pop() {
            let f = ctx.arena.borrow(c.fragment);
            let style = ctx.tree.style(f.node);
            if style.float == FloatSide::None && !exact_layout_block::positioned(style) {
                let start =
                    if !inside_whole && cut::edge_break(ctx, c.fragment, 1) == ColumnBreak::Force {
                        StaticStart::After(column)
                    } else {
                        StaticStart::In(column)
                    };
                self.last.insert(f.node, start);
            }
            if let Some(first) = self.first.get_mut(&f.node) {
                first.get_or_insert(column);
                // The box can force a break on its own edge. Its contents
                // have no breaks in the outer fragmentation context.
                let whole = inside_whole || cut::monolithic(ctx.tree, f.node);
                self.stack
                    .extend(f.children.iter().map(|&child| (child, whole)));
            }
        }
    }

    fn starts(&self, ctx: &StepContext<'_>) -> StaticStarts {
        let mut starts = StaticStarts::new();
        for (&parent, &first) in &self.first {
            let Some(first) = first else { continue };
            // In flex and grid layout the container aligns the static
            // position independently of sibling breaks (CSS Position 3).
            let aligned = ctx.tree.style(parent).display.is_flex_or_grid();
            let mut previous = None;
            let mut children = BoxChildren::measured(parent);
            for node in std::iter::from_fn(|| children.step(ctx.tree)).flatten() {
                if let Some(&entry) = self.last.get(&node) {
                    previous = Some(entry);
                } else if exact_layout_block::positioned(ctx.tree.style(node)) {
                    starts.insert(
                        node,
                        previous
                            .filter(|_| !aligned)
                            .unwrap_or(StaticStart::In(first)),
                    );
                }
            }
        }
        starts
    }
}

/// A split containing block has no positioned children on its measured
/// pieces. Each child contributes to the run of its static position, even
/// if an explicit inset later places it in a different column.
pub(super) struct PositionedRuns {
    anchors: Anchors,
    origins: Vec<U>,
}

impl PositionedRuns {
    pub(super) fn new(ctx: &StepContext<'_>, containers: &FlowContainers) -> Self {
        Self {
            anchors: Anchors::containers(ctx, containers, true),
            origins: Vec::new(),
        }
    }

    pub(super) fn record(&mut self, ctx: &StepContext<'_>, start: U, children: &[PlacedChild]) {
        let index = self.origins.len() as u32;
        self.origins.push(start);
        for &c in children {
            if self
                .anchors
                .first
                .contains_key(&ctx.arena.borrow(c.fragment).node)
            {
                self.anchors.visit(ctx, index, c);
            }
        }
    }

    pub(super) fn include(
        self,
        ctx: &StepContext<'_>,
        containers: &FlowContainers,
        runs: &mut [(i64, i64)],
    ) {
        let starts = self.anchors.starts(ctx);
        for (&node, c) in containers {
            let Some(&Some(first)) = self.anchors.first.get(&node) else {
                continue;
            };
            let Some(&last) = self.anchors.last.get(&node) else {
                continue;
            };
            let (StaticStart::In(end) | StaticStart::After(end)) = last;
            if first == end {
                continue;
            }
            let parent = ctx.arena.borrow(c.fragment);
            for child in parent.children.iter() {
                let f = ctx.arena.borrow(child.fragment);
                let Some(&start) = starts.get(&f.node) else {
                    continue;
                };
                let (run, local) =
                    start.resolve_with(c.offset.y + child.offset.y, |k| self.origins[k]);
                let Some(height) = runs.get_mut(run as usize) else {
                    continue;
                };
                let top = if automatic(ctx.tree.style(f.node)) {
                    local
                } else if first == run {
                    c.offset.y - self.origins[run as usize] + child.offset.y
                } else {
                    child.offset.y
                };
                height.0 = height.0.max(i64::from((top + f.size.height).raw()));
            }
        }
    }
}

impl Columns {
    pub(super) fn static_starts(&self, ctx: &StepContext<'_>) -> StaticStarts {
        if self.segments.len() != 1 {
            return StaticStarts::new();
        }
        let content = ctx.arena.borrow(self.content.unwrap());
        let exported = self.forced && !content.out_of_flow.is_empty();
        if !exported && self.placed_containers.is_empty() {
            return StaticStarts::new();
        }

        // A positioned child is stored on its containing block. Its
        // static position still follows siblings under its own parent.
        let mut anchors = Anchors::containers(ctx, &self.flow_containers, false);
        if exported {
            for e in content.out_of_flow.iter() {
                anchors.path(ctx, e.node);
            }
            anchors.first.insert(ctx.node, Some(0));
            for (k, r) in self.record.iter().enumerate() {
                for &piece in &r.pieces {
                    anchors.visit(ctx, k as u32, piece);
                }
            }
        } else if !anchors.first.is_empty() {
            for &(index, column) in &self.placed_containers {
                anchors.visit(ctx, column, self.children[index]);
            }
        }
        anchors.starts(ctx)
    }

    fn track_x(&self, column: u32, direction: Direction) -> U {
        let tracks = self.tracks.as_ref().unwrap();
        let advance = tracks.offset(column);
        self.metrics.start.x
            + match direction {
                Direction::Ltr => advance,
                Direction::Rtl => self.metrics.inner(0).unwrap() - tracks.width - advance,
            }
    }

    /// Count whole tracks from the anchor even when a forced break
    /// leaves a track half empty. A negative offset can reach an earlier track.
    fn flow_band(&self, original: u32, top: U) -> (u32, U, U) {
        let pitch = self.available_block;
        let advance = i64::from(top.raw().div_euclid(pitch.raw())).max(-i64::from(original));
        let column = (i64::from(original) + advance).min(i64::from(u32::MAX)) as u32;
        let start = unit(advance * i64::from(pitch.raw()));
        (column, start, start + pitch)
    }

    pub(super) fn positioned_in_flow(
        &mut self,
        ctx: &StepContext<'_>,
        shift: U,
        used: U,
        starts: &StaticStarts,
        _budget: &mut Budget,
    ) -> Result<(), LayoutRefusal> {
        let style = ctx.tree.style(ctx.node);
        let direction = style.writing.direction;
        let tracks = self.tracks.as_ref().unwrap();
        // A forced run can use several balanced tracks for positioned
        // overflow even when in-flow content occupies only the first.
        let balanced = if self.forced && style.column_style().fill == ColumnFill::Balance {
            tracks.count
        } else {
            0
        };
        let inner_shift = if self.available_block > used {
            ZERO
        } else {
            shift
        };
        for (at, original) in std::mem::take(&mut self.placed_containers) {
            let parent = self.children[at];
            let frag = ctx.arena.get(parent.fragment);
            let py = parent.offset.y - self.metrics.start.y - self.row;
            let original_parent = self.flow_containers[&frag.node];
            let unbroken = ctx.arena.get(original_parent.fragment);
            let positioned = |p: &PlacedChild| {
                exact_layout_block::positioned(ctx.tree.style(ctx.arena.get(p.fragment).node))
            };
            let mut children: Vec<_> = frag
                .children
                .iter()
                .copied()
                .filter(|p| !positioned(p))
                .collect();
            for &child in unbroken
                .children
                .iter()
                .take(if frag.index == 0 {
                    unbroken.children.len()
                } else {
                    0
                })
                .filter(|p| positioned(p))
            {
                let f = ctx.arena.get(child.fragment);
                if self.available_block == ZERO {
                    children.push(child);
                    continue;
                }
                let auto = automatic(ctx.tree.style(f.node));
                let (anchor, local) = match starts.get(&f.node).filter(|_| auto) {
                    Some(start) => {
                        #[cfg(debug_assertions)]
                        if matches!(start, StaticStart::In(_)) {
                            _budget.layout_work.column_position_probes += 1;
                        }
                        start.resolve(&self.record, original_parent.offset.y + child.offset.y)
                    }
                    None => (original, py + child.offset.y),
                };
                let top = local + shift;
                let mut start = top;
                let bottom = top + f.size.height;
                let whole = ctx.tree.style(f.node).size_containment().is_some();
                let mut ordinal = 0;
                loop {
                    let (k, band, end) = self.flow_band(anchor, start);
                    #[cfg(debug_assertions)]
                    {
                        _budget.layout_work.column_position_pieces += 1;
                    }
                    let offset = LayoutPoint {
                        x: child.offset.x
                            + (self.track_x(k, direction) - self.track_x(original, direction)),
                        y: start - band - py + inner_shift - shift,
                    };
                    let height = (bottom.min(end) - start).max(ZERO);
                    let fragment = if whole || height == f.size.height {
                        child.fragment
                    } else {
                        // Decorations and independent inner breaks need a separate continuation.
                        if (!f.children.is_empty() && aligned_leaf(ctx, &f).is_none())
                            || f.lines.is_some()
                            || f.padding != LayoutSides::default()
                            || f.border != LayoutSides::default()
                            || f.scroll.is_some()
                            || (ordinal > self.column
                                && end < bottom
                                && i64::from(k) + 1 >= balanced)
                        {
                            return Err(LayoutRefusal::UnsupportedFragmentation(
                                "positioned contents across a column boundary",
                            ));
                        }
                        let mut contents = Vec::new();
                        if let Some(p) = aligned_leaf(ctx, &f) {
                            let leaf = ctx.arena.get(p.fragment);
                            let consumed = start - top;
                            if ordinal == 0 || consumed < leaf.size.height {
                                let kept = height.min(leaf.size.height - consumed);
                                let mut p = p;
                                if kept != leaf.size.height {
                                    p.fragment = ctx.arena.insert(Fragment {
                                        index: leaf.index + ordinal,
                                        size: LayoutSize {
                                            height: kept,
                                            ..leaf.size
                                        },
                                        overflow: LayoutRect {
                                            height: kept,
                                            ..leaf.overflow
                                        },
                                        ..(*leaf).clone()
                                    });
                                    self.refs.push(p.fragment);
                                }
                                contents.push(p);
                            }
                        }
                        let id = ctx.arena.insert(Fragment {
                            children: contents.into(),
                            index: f.index + ordinal,
                            size: LayoutSize { height, ..f.size },
                            overflow: LayoutRect {
                                height,
                                ..f.overflow
                            },
                            ..(*f).clone()
                        });
                        self.refs.push(id);
                        id
                    };
                    children.push(PlacedChild { fragment, offset });
                    if k > self.column {
                        let place = LayoutPoint {
                            x: self.track_x(k, direction),
                            y: self.metrics.start.y + self.row + inner_shift - shift,
                        };
                        self.scroll.include(
                            LayoutRect {
                                width: tracks.width,
                                height: self.available_block,
                                ..Default::default()
                            },
                            place,
                        );
                    }
                    if whole || end >= bottom {
                        break;
                    }
                    if end <= start {
                        return Err(LayoutRefusal::UnsupportedFragmentation(
                            "a positioned box beyond the representable column extent",
                        ));
                    }
                    ordinal += 1;
                    start = end;
                }
            }
            let mut bounds = LayoutRect {
                width: frag.size.width,
                height: frag.size.height,
                ..Default::default()
            };
            if let Some(id) = frag.lines {
                for line in ctx.arena.lines(id).iter() {
                    bounds = cut::union(bounds, line.bounds());
                }
            }
            for p in &children {
                let f = ctx.arena.get(p.fragment);
                let child_style = ctx.tree.style(f.node);
                let rect = f.overflow_for_parent(child_style);
                if exact_layout_block::positioned(child_style) {
                    // Positioned overflow belongs to the row, even where
                    // the piece lies beyond its in-flow containing block.
                    let at = LayoutPoint {
                        x: parent.offset.x + p.offset.x,
                        y: parent.offset.y + p.offset.y,
                    };
                    if style.is_scroll_container() {
                        self.scrolled.push((rect, at));
                    } else {
                        self.scroll.include(rect, at);
                    }
                } else {
                    bounds = cut::union(
                        bounds,
                        LayoutRect {
                            x: rect.x + p.offset.x,
                            y: rect.y + p.offset.y,
                            ..rect
                        },
                    );
                }
            }
            if children.iter().ne(frag.children.iter()) || bounds != frag.overflow {
                let id = ctx.arena.insert(Fragment {
                    children: children.into(),
                    overflow: bounds,
                    ..(*frag).clone()
                });
                self.refs.push(id);
                self.children[at].fragment = id;
            }
            let rect = bounds;
            if style.is_scroll_container() {
                self.scrolled.push((rect, parent.offset));
            } else {
                self.scroll.include(rect, parent.offset);
            }
        }
        Ok(())
    }
}
