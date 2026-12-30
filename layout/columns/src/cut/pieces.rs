//! Build the fragments on the chosen side of each column break.
use super::*;

impl Pieces<'_, '_> {
    /// A float or positioned box, whose place is not in flow order.
    fn beside(&self, c: &PlacedChild) -> bool {
        let style = self.ctx.tree.style(self.ctx.arena.borrow(c.fragment).node);
        style.float != FloatSide::None || positioned(style)
    }

    pub(super) fn children(
        &mut self,
        frag: &Fragment,
        top: U,
        piece_top: U,
        segment: std::ops::Range<usize>,
    ) -> Result<Vec<PlacedChild>, LayoutRefusal> {
        let start = self.after.and_then(|at| at.boundary(self.ctx, frag));
        let stop = self.stop_at.and_then(|at| {
            // A break in a following sibling leaves all of this block's
            // children in the current column, including overflow.
            at.boundary(self.ctx, frag).or_else(|| {
                (at.ordinal != u32::MAX).then_some(Boundary::Before(frag.children.len()))
            })
        });
        let first = if self.first || self.lifted {
            0
        } else {
            first_reaching(self.ctx, frag, top, self.start, start)
        };
        let mut children = Vec::new();
        for (i, c) in frag
            .children
            .iter()
            .enumerate()
            .take(segment.end)
            .skip(first.max(segment.start))
        {
            let y = top + c.offset.y;
            if self.stop.is_some_and(|end| y > end)
                && start.is_none_or(|bound| i >= bound.start())
                && stop.is_none_or(|bound| i >= bound.end())
                && !self.beside(c)
            {
                break;
            }
            if let Some(placed) =
                self.child(c, (frag.node, i as u32), y, piece_top, [start, stop])?
            {
                children.push(placed);
            }
        }
        if self.static_end && frag.node != self.ctx.node {
            if let Some(Boundary::Inside(i)) = stop {
                self.static_end = !frag
                    .children
                    .iter()
                    .skip(i + 1)
                    .any(|c| edges::in_flow(self.ctx, c.fragment));
            }
        }
        Ok(children)
    }

    fn piece_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        lines: &[LineRecord],
        piece: std::ops::Range<U>,
        open: Option<OpenBox>,
        continues: bool,
    ) -> Result<U, LayoutRefusal> {
        if let Some(band) = self.band.filter(|b| b.node == frag.node) {
            let end = if continues {
                band.piece_end
            } else {
                band.border_end
            };
            return Ok(end.max(piece.start));
        }
        if !continues {
            if let Some(open) =
                open.filter(|_| self.ctx.tree.style(frag.node).display == Display::Block)
            {
                // A negative margin can put the new origin above the end
                // of the previous piece. Only a pending end edge adds height.
                if self.after.is_some_and(Break::leaves_static_position)
                    && !open.pending_end
                    && children.iter().all(|c| {
                        let child = self.ctx.arena.borrow(c.fragment);
                        child.index > 0 && child.size.height == Z
                    })
                {
                    return Ok(piece.start);
                }
                return edges::last_piece_end(self.ctx, frag, children, piece);
            }
            return Ok(piece.end);
        }
        if self.purpose == CutPurpose::Measure {
            let start_edge = if open.is_none() {
                frag.border.top + frag.padding.top
            } else {
                Z
            };
            let end_edge = frag.border.bottom + frag.padding.bottom;
            let keeps = end_edge > Z && self.stop_at.is_some_and(|at| at.owner == frag.node);
            let height = edges::run_height(self.ctx, frag, children, keeps, None)?;
            return Ok(piece.start + (start_edge + end_edge).max(height));
        }
        // A continuing piece extends to the bottom of any indivisible
        // child it holds. A fixed-height block can finish before its child.
        let held = children
            .iter()
            .map(|p| p.offset.y + self.ctx.arena.borrow(p.fragment).size.height)
            .chain(lines.iter().map(|line| line.origin.y + line.height))
            .max()
            .map_or(piece.start, |end| piece.start + end);
        Ok(piece.end.max(held))
    }

    fn child(
        &mut self,
        c: &PlacedChild,
        (parent, index): (NodeKey, u32),
        top: U,
        parent_top: U,
        [start, stop]: [Option<Boundary>; 2],
    ) -> Result<Option<PlacedChild>, LayoutRefusal> {
        let frag = self.ctx.arena.borrow(c.fragment);
        let style = self.ctx.tree.style(frag.node);
        let absolute = positioned(style);
        if absolute
            && (parent == self.ctx.node
                || !self.purpose.placing()
                || self.single_row
                    && self.ctx.tree.parent(parent) == Some(self.ctx.node)
                    && crate::positioned_flow::can_place(
                        self.ctx.tree.style(parent),
                        self.ctx.tree.style(self.ctx.node),
                    ))
        {
            return Ok(None);
        }
        let bottom = bottom(&frag, top);
        // The unbroken containing block has already resolved the child's
        // insets. A fragment of that block carries the part of the child in
        // its own band. An independently laid out subtree can move whole.
        if absolute {
            let stop = self.stop.unwrap_or(U::MAX);
            if top >= stop || (top < self.start && bottom <= self.start) {
                return Ok(None);
            }
            if (top >= self.start || self.first) && bottom <= stop {
                return Ok(Some(PlacedChild {
                    fragment: c.fragment,
                    offset: point(c.offset.x, top - parent_top),
                }));
            }
            if (!frag.children.is_empty()
                && crate::positioned_flow::aligned_leaf(self.ctx, &frag).is_none())
                || frag.lines.is_some()
                || monolithic(self.ctx.tree, frag.node)
                || style.column_style().clone_decorations
            {
                return Err(refuse("positioned contents across a column boundary"));
            }
        }
        let holds_break = stop == Some(Boundary::Inside(index as usize));
        let holds_start = start == Some(Boundary::Inside(index as usize));
        let later = !absolute
            && match stop {
                Some(bound) => index as usize >= bound.end(),
                None => self.stop.is_some_and(|end| top >= end),
            };
        let earlier = !absolute
            && match start {
                Some(bound) => (index as usize) < bound.start(),
                None => bottom <= self.start && top < self.start && !self.first && !self.lifted,
            };
        let after_break = !absolute && start.is_some_and(|bound| index as usize >= bound.end());
        // A forced break after the last piece keeps a lifted sibling
        // in the following column. An unforced cut through the block
        // can leave that sibling beside its continuation.
        if self.purpose.placing()
            && later
            && !earlier
            && top < self.start
            && !(after_break
                && (self.stop_forced || self.after.is_some_and(|at| at.ordinal != u32::MAX))
                || self.first
                || self.lifted)
            && self.stop_at.is_some_and(|at| at.owner == parent)
        {
            return Err(refuse("a box that starts beside the rest of a cut one"));
        }
        // A box of a class the cutter cannot divide, moved whole to the
        // next column only because it crosses this one's end, is divided
        // there by the browser: refused by name.
        let pushed = later && !self.stop_forced && top >= self.start && top < self.end;
        if self.purpose.placing()
            && pushed
            && bottom > self.end
            && !(style.establishes_columns() && style.column_style().avoid_inside)
        {
            self.refuse_crossing(&frag, style, false)?;
        }
        if self.purpose.placing() && !earlier && !absolute {
            if !later && self.overlapping_forced_flex_items(&frag, style) {
                return Err(refuse("forced break between overlapping column flex items"));
            }
            if parent == self.ctx.node
                && !later
                && !holds_break
                && !holds_start
                && top > self.start
                && top >= self.end
                && bottom > top
            {
                return Err(refuse("leading margin beyond an unbroken column"));
            }
            if later
                && !self.stop_forced
                && self.stop == Some(top)
                && top > self.end
                && matches!(style.display, Display::Flex | Display::Grid)
                && self.ctx.tree.text(frag.node).is_empty()
                && frag
                    .children
                    .iter()
                    .all(|c| monolithic(self.ctx.tree, self.ctx.arena.borrow(c.fragment).node))
                && self
                    .stop_at
                    .is_some_and(|b| b.owner == parent && b.ordinal == index)
            {
                return Err(refuse("flex or grid box after a discarded column margin"));
            }
            if self.stop_forced
                && holds_break
                && style.display == Display::Block
                && self.purpose == CutPurpose::PlaceNaturalSequential
                && self.ctx.tree.parent(self.ctx.node).is_some_and(|n| {
                    matches!(
                        self.ctx.tree.style(n).display,
                        Display::Flex | Display::Grid
                    )
                })
            {
                return Err(refuse(
                    "forced break within an intrinsically sized sequential column item",
                ));
            }
            if self.stop_forced && holds_break && style.display == Display::Flex {
                return Err(refuse(
                    "forced break inside a fragmented flex item container",
                ));
            }
            if self.stop_forced
                && later
                && top < self.end
                && self.end < bottom
                && matches!(style.display, Display::Grid | Display::Flex)
                && !stacked(&self.ctx.arena, &frag)
                && frag.children.iter().any(|p| {
                    let item = self.ctx.arena.borrow(p.fragment);
                    self.ctx.tree.style(item.node).column_style().breaks[0] == ColumnBreak::Force
                        && item.scroll.as_deref().is_some_and(|s| {
                            top + p.offset.y + s.overflow.y + s.overflow.height > self.end
                        })
                })
            {
                return Err(refuse(
                    "forced scrolling flex or grid item across a column boundary",
                ));
            }
        }
        if later || earlier {
            return Ok(None);
        }
        // A box the chosen break is inside has content after it, whatever
        // its own block size.
        let continues = holds_break
            || ((stop.is_none() || absolute) && self.stop.is_some_and(|end| bottom > end));
        let open = self.open.iter().copied().find(|b| b.node == frag.node);
        // A box no break enters is placed whole in the column it starts in,
        // even where a float beside it divides at the column end.
        let whole = monolithic(self.ctx.tree, frag.node);
        let lifted = self.first || self.lifted || after_break;
        let before_start = top < self.start && !lifted;
        if whole && before_start {
            return Ok(None);
        }
        if self.purpose.placing() && bottom > self.end && top < self.end {
            if whole
                && parent == self.ctx.node
                && index == 0
                && self.first
                && top > self.start
                && (!frag.children.is_empty() || frag.lines.is_some())
            {
                return Err(refuse(
                    "leading margin and populated monolithic box across a column end",
                ));
            }
            if !continues
                && self.band.is_none_or(|b| b.node != frag.node)
                && !(top == self.start && edges::indivisible_contents(self.ctx, &frag))
                && !whole
                && style.display == Display::Block
                && frag.children.iter().enumerate().any(|(i, c)| {
                    let child = self.ctx.arena.borrow(c.fragment);
                    let y = top + c.offset.y;
                    !self.after.is_some_and(|at| {
                        at.owner == frag.node && at.ordinal != u32::MAX && i < (at.ordinal as usize)
                    }) && !positioned(self.ctx.tree.style(child.node))
                        && y < self.end
                        && y + child.size.height > self.end
                        && monolithic(self.ctx.tree, child.node)
                })
            {
                return Err(refuse(
                    "uncut block containing an indivisible box across the column end",
                ));
            }
            self.refuse_crossing(&frag, style, continues)?;
        }
        if !before_start && (whole || !continues) && open.is_none() {
            if self.purpose.placing()
                && parent == self.ctx.node
                && self.displaced_positioned_overflow(&frag)
            {
                return Err(refuse(
                    "positioned inline overflow in a later scrolling column",
                ));
            }
            let mut fragment = c.fragment;
            if self.purpose.placing()
                && parent == self.ctx.node
                && style.establishes_columns()
                && style.column_style().fill == ColumnFill::Auto
                && style.size[1] == LengthValue::Auto
                && !style.is_scroll_container()
            {
                // The empty inner track consumes the rest of this outer
                // fragmentainer for overflow only. Its border box stays natural.
                let extent = (self.end.max(self.start + U::from_raw(64)) - top).max(Z);
                if inner_flow(self.ctx.tree, frag.node) {
                    if frag.overflow.y + frag.overflow.height < extent {
                        return Err(refuse(
                            "unfilled sequential track inside a populated column",
                        ));
                    }
                } else if extent <= frag.size.height
                    && extent > frag.size.height - frag.border.bottom
                {
                    return Err(refuse(
                        "an inner column track ending in its block-end border",
                    ));
                }
                if frag.overflow.y + frag.overflow.height < extent {
                    let mut piece = (*frag).clone();
                    drop(frag);
                    piece.overflow.height = extent - piece.overflow.y;
                    fragment = self.ctx.arena.insert(piece);
                    self.inserted.push(fragment);
                }
            }
            return Ok(Some(PlacedChild {
                offset: point(c.offset.x, top - parent_top),
                fragment,
            }));
        }
        if self.purpose.placing()
            && !(self.single_row
                && parent == self.ctx.node
                && crate::positioned_flow::can_place(style, self.ctx.tree.style(self.ctx.node)))
            && frag.children.iter().any(|p| {
                let child = self.ctx.arena.borrow(p.fragment);
                positioned(self.ctx.tree.style(child.node))
                    && (p.offset.y < Z || p.offset.y + child.size.height > frag.size.height)
            })
        {
            return Err(refuse(
                "positioned box outside its fragmented containing block",
            ));
        }
        if self.purpose.placing()
            && continues
            && style.display == Display::Block
            && self.early_inline_overflow(&frag, top)
        {
            return Err(refuse("zero-height inline overflow in a divided block"));
        }
        let piece_top = if lifted {
            top
        } else if open.is_some() {
            self.start
        } else {
            top.max(self.start)
        };
        if self.purpose.placing()
            && style.column_style().clone_decorations
            && (continues || open.is_some())
        {
            return Err(refuse("a cloned box decoration across a column boundary"));
        }
        if self.purpose.placing() && continues && !self.stop_forced {
            self.check_unforced_cut(&frag, style, parent, top..bottom)?;
        }
        // Recursive cuts insert fragments, so release the arena borrow first.
        let piece = (*frag).clone();
        drop(frag);
        let frag = piece;
        let index = match open {
            Some(b) => b.index,
            None if before_start => return Err(refuse("stale block continuation")),
            None => 0,
        };
        if self.depth >= MAX_DEPTH {
            return Err(refuse("boxes nested deeper than a cut visits"));
        }
        self.depth += 1;
        let outer = std::mem::replace(&mut self.lifted, lifted);
        let children = self.children(&frag, top, piece_top, 0..frag.children.len());
        self.depth -= 1;
        self.lifted = outer;
        let children = children?;
        let static_break = holds_break && self.static_end;
        // A negative margin can put the outer block's cut above the
        // bottom of a descendant that fits in this column.
        let ends_here =
            static_break && (bottom <= self.end || self.stop.is_some_and(|end| end >= bottom));
        let mut baselines = Baselines::default();
        let records = frag.lines.map(|lines| {
            let (records, kept) = line_output::cut_lines_with_baselines(
                &self.ctx.arena.lines(lines),
                self.start - top,
                self.stop.map_or(U::MAX, |stop| stop - top),
                top - piece_top,
            );
            baselines = kept;
            records
        });
        let edge = frag.padding.bottom + frag.border.bottom;
        let pending_end = static_break
            && bottom > self.end
            && edge > Z
            && (style.size[1].is_auto() || edges::can_defer_end(self.ctx, &frag));
        let piece_bottom = if pending_end {
            (bottom - edge).min(self.end).max(piece_top)
        } else if ends_here {
            // Earlier columns can consume part of a definite height's
            // end padding. The unbounded estimate still needs the full edge.
            let edge = if self.purpose == CutPurpose::Measure || style.size[1].is_auto() {
                edge
            } else {
                Z
            };
            bottom.max(piece_top + edge)
        } else {
            let end = if continues { self.end } else { bottom };
            self.piece_end(
                &frag,
                &children,
                records.as_deref().unwrap_or_default(),
                piece_top..end.max(piece_top),
                open,
                continues,
            )?
        };
        let lines = records.map(|records| {
            // Cutting is outside the bound on a run: a piece's lines are interned whole.
            let (mut lookup, arena) = (LineIntern::of(records), &self.ctx.arena);
            loop {
                if let Some(id) = arena.poll_lines(&mut lookup, &mut Budget::new(u32::MAX)) {
                    break id;
                }
            }
        });
        let cut = lines.map(|id| self.ctx.arena.lines(id));
        let band = self.band.filter(|b| b.node == frag.node);
        let size = LayoutSize {
            width: frag.size.width,
            height: piece_bottom - piece_top,
        };
        // The piece's overflow is its own border box, the lines it holds
        // and its pieces' overflow: not the whole box's.
        let mut overflow = LayoutRect {
            width: size.width,
            height: size.height,
            ..LayoutRect::default()
        };
        if let Some(lines) = &cut {
            for line in lines.iter() {
                overflow = union(overflow, line.bounds());
            }
        }
        for placed in &children {
            let child = self.ctx.arena.borrow(placed.fragment);
            let style = self.ctx.tree.style(child.node);
            crate::include_baselines(&mut baselines, &child, style, placed.offset.y);
            let rect = child.overflow_for_parent(style);
            overflow = union(
                overflow,
                LayoutRect {
                    x: rect.x + placed.offset.x,
                    y: rect.y + placed.offset.y,
                    ..rect
                },
            );
        }
        let mut border = frag.border;
        let mut padding = frag.padding;
        if index > 0 {
            (border.top, padding.top) = (Z, Z);
        }
        let empty_tail =
            index > 0 && size.height == Z && self.after.is_some_and(Break::leaves_static_position);
        if empty_tail
            || band.map_or(continues && !ends_here, |b| {
                b.exhausted || (continues && piece_bottom < b.border_end)
            })
        {
            (border.bottom, padding.bottom) = (Z, Z);
        }
        if continues {
            self.next.push(OpenBox {
                node: frag.node,
                index: index + 1,
                pending_end,
            });
        }
        let id = self.ctx.arena.insert(Fragment {
            index,
            size,
            children: children.into(),
            lines,
            overflow,
            border,
            padding,
            baselines,
            break_token: None,
            scroll: None,
            ..frag
        });
        if let Some(lines) = lines {
            self.ctx.arena.release_lines(lines);
        }
        self.inserted.push(id);
        Ok(Some(PlacedChild {
            offset: point(c.offset.x, piece_top - parent_top),
            fragment: id,
        }))
    }
}
