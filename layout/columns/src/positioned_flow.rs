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
        match self {
            Self::In(k) => (k, y - columns[k as usize].start),
            Self::After(k) => (k + 1, ZERO),
        }
    }
}

impl Columns {
    // A forced break can reverse the order of column offsets. Even an
    // unforced break can leave a static position in the unused space
    // after its preceding sibling.
    pub(super) fn static_starts(&self, ctx: &StepContext<'_>) -> StaticStarts {
        let mut starts = StaticStarts::new();
        if self.segments.len() != 1 {
            return starts;
        }
        let content = ctx.arena.borrow(self.content.unwrap());
        let exported = self.forced && !content.out_of_flow.is_empty();
        if !exported && self.placed_containers.is_empty() {
            return starts;
        }

        // A positioned child is stored on its containing block. Its
        // static position still follows siblings under its own parent.
        let mut parents = std::collections::HashMap::new();
        let mut path = |node| {
            let mut parent = ctx.tree.parent(node);
            while let Some(p) = parent {
                if p == ctx.node || parents.contains_key(&p) {
                    break;
                }
                if ctx.tree.style(p).display != Display::Contents {
                    parents.insert(p, None);
                }
                parent = ctx.tree.parent(p);
            }
        };
        if exported {
            for e in content.out_of_flow.iter() {
                path(e.node);
            }
        }
        for container in self.flow_containers.values() {
            let f = ctx.arena.borrow(container.fragment);
            for c in f.children.iter() {
                let node = ctx.arena.borrow(c.fragment).node;
                let style = ctx.tree.style(node);
                if exact_layout_block::positioned(style)
                    && style.inset[0].is_auto()
                    && style.inset[2].is_auto()
                {
                    path(node);
                }
            }
        }
        if exported {
            parents.insert(ctx.node, Some(0));
        } else if parents.is_empty() {
            return starts;
        }

        let mut last = std::collections::HashMap::new();
        let mut stack = Vec::new();
        let mut visit = |column, piece: PlacedChild| {
            stack.push(piece);
            while let Some(c) = stack.pop() {
                let f = ctx.arena.borrow(c.fragment);
                let style = ctx.tree.style(f.node);
                if style.float == FloatSide::None && !exact_layout_block::positioned(style) {
                    last.insert(f.node, (column, c.fragment));
                }
                if let Some(first) = parents.get_mut(&f.node) {
                    first.get_or_insert(column);
                    stack.extend(f.children.iter().copied());
                }
            }
        };
        if exported {
            for (k, r) in self.record.iter().enumerate() {
                for &piece in &r.pieces {
                    visit(k as u32, piece);
                }
            }
        } else {
            for &(index, column) in &self.placed_containers {
                visit(column, self.children[index]);
            }
        }
        for (parent, first) in parents {
            let Some(first) = first else { continue };
            // In flex and grid layout the container aligns the static
            // position independently of sibling breaks (CSS Position 3).
            let aligned = ctx.tree.style(parent).display.is_flex_or_grid();
            let mut previous = None;
            let mut children = BoxChildren::measured(parent);
            for node in std::iter::from_fn(|| children.step(ctx.tree)).flatten() {
                if let Some(&entry) = last.get(&node) {
                    previous = Some(entry);
                } else if exact_layout_block::positioned(ctx.tree.style(node)) {
                    if let Some((k, id)) = previous.filter(|_| !aligned) {
                        let start = if cut::edge_break(ctx, id, 1) == ColumnBreak::Force {
                            StaticStart::After(k)
                        } else {
                            StaticStart::In(k)
                        };
                        starts.insert(node, start);
                    } else {
                        starts.insert(node, StaticStart::In(first));
                    }
                }
            }
        }
        starts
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
        let track_width = self.tracks.as_ref().unwrap().width;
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
                let inset = ctx.tree.style(f.node).inset;
                let auto = inset[0].is_auto() && inset[2].is_auto();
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
                            || (ordinal > self.column && end < bottom)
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
                                width: track_width,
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
