//! One column of a multi-column flow, cut from the unbroken column content
//! (CSS Fragmentation 3 §§3–4). The content is laid out once at the column
//! width; a column is the band of it from the previous break to the break
//! this module chooses. A box the band cuts is a piece: it keeps the part of
//! its border box inside the band, fills to the column's end when it
//! continues, and its block-start and block-end decorations stay with its
//! first and last pieces (`box-decoration-break: slice`).
mod constrained;
mod edges;
use constrained::Band;
pub(super) use constrained::ConstrainedBlock;
mod resume;
mod scope;
pub(super) use edges::edge_break;
use edges::following_margin;
pub(super) mod leading;
use exact_layout::*;
use exact_layout_block::{is_inline, lines as line_output, positioned, sides};

type U = LayoutUnit;
const Z: U = U::ZERO;

fn point(x: U, y: U) -> LayoutPoint {
    LayoutPoint { x, y }
}

/// Break appeal, best last: a column breaks at the latest possible point of
/// the best appeal whose content before it fits.
const LAST_RESORT: u8 = 0;
const VIOLATES_AVOID: u8 = 1;
const VIOLATES_LINES: u8 = 2;
const PERFECT: u8 = 3;

/// Where a column resumes: its ordinal, the block offset in the unbroken
/// content where it starts, and the next ordinal of each box the previous
/// break cut. The default is the first column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resume {
    column: u32,
    /// Block size consumed by earlier pieces of a constrained block.
    used: U,
    start: U,
    after: Option<Break>,
    open: Vec<(NodeKey, u32)>,
}

/// A break's identity, which its position alone does not give when boxes
/// have no block size: the box it is inside, the index of the child (or
/// line) after it, `u32::MAX` for a division of the box's own block size,
/// and whether it is the forced break that keeps the next margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Break {
    pub owner: NodeKey,
    pub ordinal: u32,
    pub forced: bool,
}

/// The in-flow children on either side of a break follow tree order.
/// Negative margins can put their border edges in the opposite order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundary {
    Before(usize),
    Inside(usize),
}

impl Boundary {
    fn start(self) -> usize {
        match self {
            Self::Before(i) | Self::Inside(i) => i,
        }
    }
    fn end(self) -> usize {
        match self {
            Self::Before(i) => i,
            Self::Inside(i) => i + 1,
        }
    }
}

impl Break {
    fn boundary(self, ctx: &StepContext<'_>, frag: &Fragment) -> Option<Boundary> {
        if self.owner == frag.node {
            return (self.ordinal != u32::MAX).then_some(Boundary::Before(self.ordinal as usize));
        }
        let mut node = self.owner;
        while node != ctx.node {
            let parent = ctx.tree.parent(node)?;
            if parent == frag.node {
                return frag
                    .children
                    .iter()
                    .position(|c| ctx.arena.borrow(c.fragment).node == node)
                    .map(Boundary::Inside);
            }
            node = parent;
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    /// Where the next column starts.
    pos: U,
    /// Where the content before the break ends.
    fit: U,
    appeal: u8,
    forced: bool,
    at: Break,
}

/// One column cut from unbroken content: its pieces at offsets from the
/// column's top, its used block size and where the next column resumes.
pub struct Column {
    pub children: Vec<PlacedChild>,
    pub next: Option<Resume>,
    /// The growth needed for the next break of equal or better appeal,
    /// or for a trailing edge that must stay with its contents.
    pub shortage: Option<U>,
    /// Balancing grows past an avoid violation or an edge that does
    /// not fit the column, even when the row has enough columns.
    pub violates: bool,
    /// The farthest point of the unbroken content the cut read: the column
    /// end or the last break point it weighed.
    pub reach: U,
    /// Pieces this column inserted, released by `release` once the caller
    /// holds what it placed.
    inserted: Vec<FragmentId>,
}

impl Column {
    pub fn release(self, arena: &FragmentArena) {
        for id in self.inserted {
            arena.release(id);
        }
    }
}

/// The deepest box nesting a cut visits; deeper content is refused by
/// name, so no tree, however deep, exhausts the native stack.
pub const MAX_DEPTH: u32 = 64;

struct Cutter<'a, 'b> {
    ctx: &'a StepContext<'b>,
    depth: u32,
    start: U,
    end: U,
    candidates: Vec<Candidate>,
    band: Option<Band>,
    done: bool,
    tallest: U,
    /// Whether the content holds a nested multi-column container.
    nested: bool,
    /// The break this column starts after, and whether the scan has passed
    /// it: a later break at the column's start is one only when a box lies
    /// between the two.
    after: Option<Break>,
    started: bool,
    /// The content's top-level children this cut may take: the run between
    /// two column spanners.
    segment: std::ops::Range<usize>,
}

fn refuse(reason: &'static str) -> LayoutRefusal {
    LayoutRefusal::UnsupportedFragmentation(reason)
}

fn inner_flow(tree: &dyn LayoutTree, node: NodeKey) -> bool {
    tree.style(node).establishes_columns()
        && (!tree.children(node).is_empty() || !tree.text(node).is_empty())
}

/// A box no break enters: it moves whole to the next column, and overflows
/// one it is taller than.
pub(crate) fn monolithic(tree: &dyn LayoutTree, node: NodeKey) -> bool {
    let style = tree.style(node);
    style.leaf_sizing == LeafSizing::Button
        || style.size_containment().is_some()
        || style.is_scroll_container()
        || style.leaf_sizing.is_replaced()
        || tree.has_measured_leaf(node)
        || !matches!(
            style.display,
            Display::Block | Display::Flex | Display::Grid
        )
        || inner_flow(tree, node)
}

/// Whether a flex or grid container's items stand in rows one below the
/// other, each starting at or below the previous one's end: its breaks are
/// between rows and inside items, as in block flow. A container with items side by side
/// moves whole, as the captured browser documents show.
fn stacked(arena: &FragmentArena, frag: &Fragment) -> bool {
    let mut previous: Option<(U, U)> = None;
    frag.children.iter().all(|c| {
        let child = arena.borrow(c.fragment);
        let (top, end) = (c.offset.y, c.offset.y + child.size.height);
        // An item at the top of an empty one before it stands beside it.
        let below = previous.is_none_or(|(t, e)| top >= e && (top > t || e > t));
        previous = Some((top, end));
        below
    })
}

fn bottom(frag: &Fragment, top: U) -> U {
    top + frag.size.height
}

/// The index to start visiting a box's children from for a band starting
/// at `y`. A forced break keeps the following margin, which can lift the
/// entire next child above `y`. Its ordinal still belongs to this band.
fn first_reaching(
    ctx: &StepContext<'_>,
    frag: &Fragment,
    top: U,
    y: U,
    after: Option<Boundary>,
) -> usize {
    let limit = after.map_or(frag.children.len(), Boundary::start);
    frag.children
        .iter()
        .take(limit)
        .position(|c| bottom(&ctx.arena.borrow(c.fragment), top + c.offset.y) >= y)
        .unwrap_or(limit)
}

impl<'a, 'b> Cutter<'a, 'b> {
    fn new(
        ctx: &'a StepContext<'b>,
        segment: std::ops::Range<usize>,
        (start, end): (U, U),
        after: Option<Break>,
        cap: usize,
    ) -> Self {
        Self {
            depth: 0,
            candidates: Vec::with_capacity(cap),
            band: None,
            segment,
            ctx,
            start,
            end,
            done: false,
            tallest: Z,
            nested: false,
            after,
            started: after.is_none(),
        }
    }

    fn push(&mut self, candidate: Candidate, holds_content: bool) {
        if self.done {
            return;
        }
        if Some(candidate.at) == self.after && candidate.pos == self.start {
            self.started = true;
            return;
        }
        // A block can divide again before the scan leaves it. Earlier
        // siblings cannot supply another break, even if their edges are lower.
        if !self.started && self.after != Some(candidate.at) {
            return;
        }
        // The boundary the column resumes after is spent: its other break
        // point, past a forced break's kept margin, is a last resort, taken
        // only when the box after the margin does not fit.
        let mut candidate = candidate;
        if self.after.is_some_and(|after| {
            (after.owner, after.ordinal) == (candidate.at.owner, candidate.at.ordinal)
                && after.ordinal != u32::MAX
        }) {
            candidate.appeal = LAST_RESORT;
        }
        // A forced break can resume above the previous origin. Its ordinal
        // must still advance past at least one box.
        let advances =
            self.started && holds_content && (candidate.forced || candidate.pos == self.start);
        if candidate.pos <= self.start && !advances {
            return;
        }
        // The scan ends at the first perfect point whose content does not
        // fit: no later point can be chosen, and balancing reads how much
        // more room it needed.
        if candidate.fit > self.end && candidate.appeal == PERFECT {
            self.done = true;
        }
        self.candidates.push(candidate);
    }

    /// Refuses what the cutter cannot place; `Ok(false)` for a box outside
    /// the flow (an absolute box the columns solver places, at the top level
    /// only).
    fn check(&self, node: NodeKey, parent: &Fragment) -> Result<bool, LayoutRefusal> {
        let style = self.ctx.tree.style(node);
        let top_level = parent.node == self.ctx.node;
        super::scope::fragment_child(self.ctx.tree, self.ctx.node, node, parent.node)?;
        if positioned(style) {
            if !top_level {
                let tree = self.ctx.tree;
                let direct = tree.parent(parent.node) == Some(self.ctx.node)
                    && super::positioned_flow::can_place(
                        tree.style(parent.node),
                        tree.style(self.ctx.node),
                    );
                let indefinite_item = tree.style(parent.node).display != Display::Block
                    && !(matches!(style.inset[0], LengthValue::Px(_))
                        && matches!(style.inset[3], LengthValue::Px(_)));
                if !direct
                    || indefinite_item
                    || ((!tree.text(node).is_empty() || !tree.children(node).is_empty())
                        && !(parent.overflow.y + parent.overflow.height <= parent.size.height
                            && style.position == Position::Absolute
                            && matches!(style.inset[0], LengthValue::Px(_))
                            && matches!(style.inset[3], LengthValue::Px(_))
                            && style.size.iter().all(|s| matches!(s, LengthValue::Px(_)))))
                    || style.size.iter().any(|s| s.is_percentage())
                    || (style.inset[0] == LengthValue::Auto
                        && style.inset[2] == LengthValue::Auto
                        && !matches!(style.margin[0], LengthValue::Auto | LengthValue::Px(0.)))
                {
                    return Err(refuse("positioned subtree in fragmented flow"));
                }
            }
            return Ok(false);
        }
        if style.position == Position::Relative
            && style.inset.iter().any(|inset| *inset != LengthValue::Auto)
        {
            return Err(refuse("relative positioning across columns"));
        }
        if style.column_style().spans_all && !top_level {
            return Err(refuse("column spanner inside a child"));
        }
        Ok(true)
    }

    fn push_division(&mut self, node: NodeKey, pos: U, avoid: bool) {
        let avoid = avoid || self.ctx.tree.style(node).column_style().avoid_inside;
        self.push(
            Candidate {
                pos,
                fit: pos,
                appeal: if avoid { VIOLATES_AVOID } else { PERFECT },
                forced: false,
                at: Break {
                    owner: node,
                    ordinal: u32::MAX,
                    forced: false,
                },
            },
            false,
        );
    }

    /// A grid container with items side by side divides at the column end
    /// when every item the end crosses is an empty box that divides there
    /// too; otherwise it moves whole, as a flex row does.
    fn slice_parallel(&mut self, frag: &Fragment, top: U, avoid: bool) {
        let ctx = self.ctx;
        let floor = (top + frag.border.top + frag.padding.top).max(self.start);
        let ceiling = bottom(frag, top) - frag.border.bottom - frag.padding.bottom;
        if !(floor < self.end && self.end < ceiling) {
            return;
        }
        let divides = frag.children.iter().all(|c| {
            let item = ctx.arena.borrow(c.fragment);
            let item_top = top + c.offset.y;
            let crossed = item_top < self.end && self.end < bottom(&item, item_top);
            !crossed
                || (positioned(ctx.tree.style(item.node))
                    && super::positioned_flow::aligned_leaf(ctx, &item).is_some())
                || (item.children.is_empty()
                    && item.lines.is_none()
                    && !monolithic(ctx.tree, item.node)
                    && !ctx.tree.style(item.node).column_style().avoid_inside)
        });
        if divides {
            self.push_division(frag.node, self.end, avoid);
        }
    }

    /// Gathers the break points of a box at `top` in document order, until
    /// the first whose content does not fit. During balancing, `attached`
    /// carries the enclosing block's start and end lengths that stay with
    /// this box. `None` disables that accounting.
    fn scan(
        &mut self,
        frag: &Fragment,
        top: U,
        avoid: bool,
        attached: Option<[U; 2]>,
    ) -> Result<(), LayoutRefusal> {
        if self.depth >= MAX_DEPTH {
            return Err(refuse("boxes nested deeper than a cut visits"));
        }
        self.depth += 1;
        let result = self.scan_box(frag, top, avoid, attached);
        self.depth -= 1;
        result
    }

    fn block_end(&mut self, frag: &Fragment, top: U, content_end: U, avoid: bool) {
        if let Some(band) = self.band.filter(|b| b.node == frag.node) {
            if let Some(pos) = band.split {
                self.push_division(frag.node, pos, avoid);
            }
            return;
        }
        // The column's end inside the box's own block size and past its
        // last child: the box divides there.
        let floor = (top + frag.border.top + frag.padding.top).max(self.start);
        let ceiling = bottom(frag, top) - frag.border.bottom - frag.padding.bottom;
        if self.end >= content_end
            && floor < self.end
            && self.end < ceiling
            && frag.node != self.ctx.node
        {
            self.push_division(frag.node, self.end, avoid);
        }
    }

    fn scan_box(
        &mut self,
        frag: &Fragment,
        top: U,
        avoid: bool,
        attached: Option<[U; 2]>,
    ) -> Result<(), LayoutRefusal> {
        let ctx = self.ctx;
        if let Some(lines) = frag.lines {
            // Inline pieces and atomic inlines go with the line their top is
            // on; a block beside lines is not cut.
            if frag.children.iter().any(|c| {
                let node = ctx.arena.borrow(c.fragment).node;
                !is_inline(ctx.tree.style(node))
            }) {
                return Err(refuse("lines beside a block across columns"));
            }
            let text = ctx.tree.text_style(frag.node);
            let [orphans, widows] = [text.orphans, text.widows].map(|n| usize::from(n.0.get()));
            let boxes = line_output::line_boxes(&ctx.arena.lines(lines));
            self.tallest = boxes.iter().fold(self.tallest, |t, &(_, h)| t.max(h));
            if let Some(&(first_top, first_height)) = boxes.first() {
                self.tallest = self.tallest.max(first_top + first_height);
            }
            // A paragraph too short to keep `orphans` lines before a break
            // and `widows` after it keeps `orphans`: a break with as many
            // before it is no violation, as the pinned browser balances.
            let unsatisfiable = boxes.len() < orphans + widows;
            let first = boxes.partition_point(|&(y, _)| top + y < self.start);
            let content_top = top + frag.border.top + frag.padding.top;
            for j in first..boxes.len() {
                let (before, after) = (j - first, boxes.len() - j);
                // Before the first line the content before the break is the
                // box's own block-start edge.
                let fit = match j.checked_sub(1) {
                    Some(previous) => top + boxes[previous].0 + boxes[previous].1,
                    None => content_top,
                };
                let appeal = if j == 0 {
                    LAST_RESORT
                } else if avoid {
                    VIOLATES_AVOID
                } else if before < orphans || (after < widows && !unsatisfiable) {
                    VIOLATES_LINES
                } else {
                    PERFECT
                };
                let at = Break {
                    owner: frag.node,
                    ordinal: j as u32,
                    forced: false,
                };
                self.push(
                    Candidate {
                        pos: top + boxes[j].0,
                        fit,
                        appeal,
                        forced: false,
                        at,
                    },
                    false,
                );
                if self.done {
                    return Ok(());
                }
            }
            let last = boxes.last().map_or(content_top, |&(y, h)| top + y + h);
            self.block_end(frag, top, last, avoid);
            return Ok(());
        }
        if frag.children.is_empty() {
            // An empty content box has no break between its two decorated edges.
            let edges =
                frag.border.top + frag.padding.top + frag.padding.bottom + frag.border.bottom;
            if frag.size.height == edges {
                self.tallest = self.tallest.max(edges);
            }
        }
        let boundary = self.after.and_then(|at| at.boundary(ctx, frag));
        let reaching = first_reaching(ctx, frag, top, self.start, boundary);
        let start = if self.started { 0 } else { reaching };
        let mut content_end = U::MIN;
        let mut previous: Option<(FragmentId, U, bool)> = None;
        let attached = attached.filter(|_| {
            frag.node == ctx.node || ctx.tree.style(frag.node).display == Display::Block
        });
        let last = if attached.is_some() && frag.node != ctx.node {
            edges::attached_end(ctx, frag)?
        } else {
            None
        };
        // If all the content ends above the column, the remaining piece
        // includes the end decoration but none of the lifted boxes.
        if let Some([lead, trail]) = attached {
            if last.is_some_and(|(index, _)| index < reaching) {
                self.tallest = self
                    .tallest
                    .max(frag.padding.bottom + frag.border.bottom)
                    .max(lead + frag.size.height + trail);
            }
        }
        for (index, c) in frag.children.iter().enumerate().skip(start) {
            if frag.node == ctx.node && !self.segment.contains(&index) {
                continue;
            }
            let child = ctx.arena.borrow(c.fragment);
            if !self.check(child.node, frag)? {
                continue;
            }
            let resumes = boundary == Some(Boundary::Before(index));
            self.started |= resumes;
            let style = ctx.tree.style(child.node);
            let child_top = top + c.offset.y;
            let child_bottom = bottom(&child, child_top);
            // A float is beside the flow: the only break point between it
            // and the sibling before it is a forced one.
            let float = style.float != FloatSide::None;
            if previous.is_none()
                && frag.node == ctx.node
                && !float
                && child_top > top
                && self.after.is_none()
                && child.lines.is_none()
                && monolithic(ctx.tree, child.node)
                && ((index == 0 && child.children.is_empty() && child.out_of_flow.is_empty())
                    || (self.segment.start == 0
                        && child.size.height == Z
                        && ctx.tree.style(ctx.node).column_style().fill == ColumnFill::Balance))
            {
                // A first monolithic box and its leading margin set a
                // balancing floor. Under a smaller cap the margin ends the
                // first column and the box moves whole to the next.
                self.tallest = self.tallest.max(child_bottom - top);
                if child_bottom > self.end {
                    self.push(
                        Candidate {
                            pos: child_top,
                            fit: top,
                            appeal: PERFECT,
                            forced: false,
                            at: Break {
                                owner: frag.node,
                                ordinal: index as u32,
                                forced: false,
                            },
                        },
                        false,
                    );
                }
            }
            let enclosing = attached.filter(|_| !float);
            let keeps_edges = enclosing.is_some() && style.size_containment().is_some();
            let mut leading = child_top.min(Z);
            let at = Break {
                owner: frag.node,
                ordinal: index as u32,
                forced: false,
            };
            if resumes && !float && self.after.is_some_and(|b| b.forced) {
                // The preceding box can end above the resumed scan. The
                // remaining margin may still take a column of its own.
                self.push(
                    Candidate {
                        pos: child_top,
                        fit: self.start,
                        appeal: LAST_RESORT,
                        forced: false,
                        at,
                    },
                    false,
                );
            } else if let Some((id, fit, holds_content)) = previous {
                let before = edge_break(ctx, id, 1);
                let after = if float {
                    ColumnBreak::Auto
                } else {
                    edge_break(ctx, c.fragment, 0)
                };
                let forced = before == ColumnBreak::Force || after == ColumnBreak::Force;
                let margin = sides(
                    style.margin,
                    Some(frag.size.width - frag.padding.left - frag.padding.right),
                    ctx.tree.calc_table(),
                )
                .map_err(|_| refuse("margin across a break"))?;
                let avoided = avoid || before == ColumnBreak::Avoid || after == ColumnBreak::Avoid;
                if forced {
                    // A forced break keeps the following margin. The next
                    // box can still move past it, truncating it.
                    let kept = following_margin(ctx, c.fragment, margin.top)?;
                    let pos = child_top - kept;
                    leading = kept;
                    if !keeps_edges && monolithic(ctx.tree, child.node) {
                        self.tallest = self.tallest.max(kept + child.size.height);
                    }
                    let candidate = Candidate {
                        pos,
                        fit,
                        appeal: PERFECT,
                        forced,
                        at: Break { forced, ..at },
                    };
                    self.push(candidate, holds_content);
                }
                if !float && (!forced || leading > Z) {
                    // A negative margin lifts the box above the content
                    // before it: the next column starts where that ends.
                    self.push(
                        Candidate {
                            pos: if forced {
                                child_top
                            } else {
                                child_top.max(fit)
                            },
                            fit,
                            appeal: if avoided && !forced {
                                VIOLATES_AVOID
                            } else {
                                PERFECT
                            },
                            forced: false,
                            at,
                        },
                        holds_content,
                    );
                }
            }
            if self.done {
                return Ok(());
            }
            content_end = content_end.max(child_bottom);
            let parallel = style.display != Display::Block && !stacked(&ctx.arena, &child);
            self.check_fragmentation(frag, &child, child_top, parallel, avoid)?;
            if self.done {
                return Ok(());
            }
            if style.establishes_columns() {
                self.check_nested_column(frag, &child, child_top, previous)?;
            }
            // Slicing keeps the enclosing block's edges with its first and last
            // pieces (CSS Fragmentation 3 §5.4).
            let kept = enclosing.map(|[before, after]| {
                let lead = if previous.is_none() {
                    before + c.offset.y
                } else {
                    leading
                };
                let trail = last
                    .filter(|(last, _)| *last == index)
                    .map_or(Z, |(_, space)| space + after);
                [lead, trail]
            });
            if parallel || monolithic(ctx.tree, child.node) {
                let [lead, trail] = kept.filter(|_| keeps_edges).unwrap_or([Z; 2]);
                if keeps_edges && last.is_some_and(|(last, _)| last == index) {
                    self.tallest = self.tallest.max(frag.padding.bottom + frag.border.bottom);
                }
                // When the enclosing block fits in the child's height, the
                // child can overflow it. A negative margin still lifts the
                // child above the column start.
                let lead = if lead > Z && lead + trail <= Z {
                    Z
                } else {
                    lead
                };
                if index >= reaching || keeps_edges {
                    self.tallest = self.tallest.max(lead + child.size.height + trail.max(Z));
                }
            } else if child_bottom > self.start
                || (self.started && !child.children.is_empty())
                || boundary == Some(Boundary::Inside(index))
                || (kept.is_some()
                    && child_top + child.overflow.y + child.overflow.height > self.start)
            {
                // Balancing takes a box that avoids breaks inside for one
                // that has none.
                if style.column_style().avoid_inside {
                    self.tallest = self.tallest.max(child.size.height);
                }
                let avoid = avoid || style.column_style().avoid_inside;
                self.scan(&child, child_top, avoid, kept)?;
                if self.done {
                    return Ok(());
                }
            }
            if !float {
                self.started |= self
                    .after
                    .is_some_and(|at| at.owner == child.node && at.ordinal == u32::MAX);
                previous = Some((c.fragment, child_bottom, self.started));
            } else if let Some(p) = &mut previous {
                // A forced break before the float is offered once; the next
                // boundary is after the float.
                if edge_break(ctx, p.0, 1) == ColumnBreak::Force {
                    *p = (c.fragment, p.1, self.started);
                }
            }
        }
        self.block_end(frag, top, content_end, avoid);
        Ok(())
    }
}

/// The tallest piece of the content no break enters: a monolithic box or a
/// line box. Balancing never chooses a column shorter. Refused for content
/// holding a nested multi-column container, which the browser balances
/// through and this cutter does not divide.
pub fn tallest_unbreakable(
    ctx: &StepContext<'_>,
    content: &Fragment,
    segment: std::ops::Range<usize>,
    row_start: U,
) -> Result<U, LayoutRefusal> {
    let mut cutter = Cutter::new(ctx, segment, (Z, U::MAX), None, 0);
    cutter.scan(content, Z, false, Some([Z - row_start, Z]))?;
    if cutter.nested {
        return Err(refuse("a nested multi-column container in a balanced row"));
    }
    Ok(cutter.tallest)
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum CutPurpose {
    Balance,
    Place { balanced_tracks: bool },
    PlaceNaturalSequential,
    PlaceDefiniteSequential,
}

struct Pieces<'a, 'b> {
    single_row: bool,
    ctx: &'a StepContext<'b>,
    start: U,
    end: U,
    stop: Option<U>,
    stop_at: Option<Break>,
    after: Option<Break>,
    open: &'a [(NodeKey, u32)],
    next: Vec<(NodeKey, u32)>,
    inserted: Vec<FragmentId>,
    depth: u32,
    purpose: CutPurpose,
    band: Option<Band>,
    /// The unbounded cut that measures a run between forced breaks.
    measuring: bool,
    stop_forced: bool,
    stop_perfect: bool,
    /// The first column, which also holds what a negative margin lifts
    /// above the content's top.
    first: bool,
    /// Inside a box starting in this column. A negative margin can lift
    /// any of its children above the column's start.
    lifted: bool,
}

impl Drop for Pieces<'_, '_> {
    fn drop(&mut self) {
        for id in self.inserted.drain(..) {
            self.ctx.arena.release(id);
        }
    }
}

impl Pieces<'_, '_> {
    /// A float or positioned box, whose place is not in flow order.
    fn beside(&self, c: &PlacedChild) -> bool {
        let style = self.ctx.tree.style(self.ctx.arena.borrow(c.fragment).node);
        style.float != FloatSide::None || positioned(style)
    }

    fn children(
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
        Ok(children)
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
                || self.purpose == CutPurpose::Balance
                || self.single_row
                    && self.ctx.tree.parent(parent) == Some(self.ctx.node)
                    && super::positioned_flow::can_place(
                        self.ctx.tree.style(parent),
                        self.ctx.tree.style(self.ctx.node),
                    ))
        {
            return Ok(None);
        }
        let float = style.float != FloatSide::None;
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
                && super::positioned_flow::aligned_leaf(self.ctx, &frag).is_none())
                || frag.lines.is_some()
                || monolithic(self.ctx.tree, frag.node)
                || style.column_style().clone_decorations
            {
                return Err(refuse("positioned contents across a column boundary"));
            }
        }
        let holds_break = stop == Some(Boundary::Inside(index as usize));
        let holds_start = start == Some(Boundary::Inside(index as usize));
        let in_flow = !absolute && !float;
        let later = !absolute
            && match stop {
                Some(bound) if in_flow => index as usize >= bound.end(),
                _ => self.stop.is_some_and(|end| top >= end && !holds_break),
            };
        let earlier = !absolute
            && match start {
                Some(bound) if in_flow => (index as usize) < bound.start(),
                _ => {
                    !holds_start
                        && bottom <= self.start
                        && top < self.start
                        && !self.first
                        && !self.lifted
                }
            };
        let after_break = in_flow && start.is_some_and(|bound| index as usize >= bound.end());
        // What follows a cut box goes into the next column with the rest of it (CSS Fragmentation
        // 3 §3), though a negative margin starts it above the break. Columns are filled by
        // position, so an earlier one holds it, and the column after this break would again.
        if self.purpose != CutPurpose::Balance
            && later
            && !earlier
            && top < self.start
            && !(after_break && self.after.is_some_and(|at| at.ordinal != u32::MAX)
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
        if self.purpose != CutPurpose::Balance
            && pushed
            && bottom > self.end
            && !(style.establishes_columns() && style.column_style().avoid_inside)
        {
            self.refuse_crossing(&frag, style, false)?;
        }
        if self.purpose != CutPurpose::Balance && !earlier && !absolute {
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
            || (!(in_flow && stop.is_some() && self.stop_forced)
                && self.stop.is_some_and(|end| bottom > end));
        let open = self
            .open
            .iter()
            .find(|(node, _)| *node == frag.node)
            .map(|&(_, index)| index);
        // A box no break enters is placed whole in the column it starts in,
        // even where a float beside it divides at the column end.
        let whole = monolithic(self.ctx.tree, frag.node);
        let lifted = self.first || self.lifted || after_break;
        let before_start = top < self.start && !lifted;
        if whole && before_start {
            return Ok(None);
        }
        if self.purpose != CutPurpose::Balance && bottom > self.end && top < self.end {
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
            if self.purpose != CutPurpose::Balance
                && parent == self.ctx.node
                && self.displaced_positioned_overflow(&frag)
            {
                return Err(refuse(
                    "positioned inline overflow in a later scrolling column",
                ));
            }
            let mut fragment = c.fragment;
            if self.purpose != CutPurpose::Balance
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
        if self.purpose != CutPurpose::Balance
            && !(self.single_row
                && parent == self.ctx.node
                && super::positioned_flow::can_place(style, self.ctx.tree.style(self.ctx.node)))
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
        if self.purpose != CutPurpose::Balance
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
        let piece_bottom = if continues {
            self.end.max(piece_top)
        } else {
            bottom.max(piece_top)
        };
        if self.purpose != CutPurpose::Balance
            && style.column_style().clone_decorations
            && (continues || open.is_some())
        {
            return Err(refuse("a cloned box decoration across a column boundary"));
        }
        if self.purpose != CutPurpose::Balance && continues && !self.stop_forced {
            if style.display == Display::Flex
                && !self.ctx.tree.text(frag.node).is_empty()
                && !self.empty_flex_tail(&frag, parent)
                && !self.shares_line_cut(&frag, style)
            {
                return Err(refuse("anonymous flex paragraph across a column break"));
            }
            if !absolute
                && style.size[1].is_percentage_in(self.ctx.tree.calc_table())
                && !self.supported_percentage(&frag, parent)
            {
                return Err(refuse("percentage block size across a column break"));
            }
            if frag.lines.is_some()
                && self.ctx.tree.text_style(frag.node).white_space == WhiteSpace::Normal
                && self.stop_at.is_some_and(|at| {
                    at.owner == frag.node && at.ordinal > 0 && at.ordinal != u32::MAX
                })
            {
                if style.size[1] != LengthValue::Auto {
                    return Err(refuse(
                        "line break within a paragraph of independent block size",
                    ));
                }
                if bottom <= self.end {
                    return Err(refuse(
                        "interior line break in a paragraph that fits the column",
                    ));
                }
            }
            if frag.lines.is_some()
                && (self.stop == Some(top)
                    && top > self.start
                    && self.ctx.tree.text_style(frag.node).white_space == WhiteSpace::Normal
                    || self.stop.is_some_and(|stop| stop >= self.end)
                    || style.size[1] != LengthValue::Auto)
                && self
                    .stop_at
                    .is_some_and(|at| at.owner == frag.node && at.ordinal == 0)
            {
                return Err(refuse("column break before the first paragraph line"));
            }
        }
        // Recursive cuts insert fragments, so release the arena borrow first.
        let piece = (*frag).clone();
        drop(frag);
        let frag = piece;
        let index = match open {
            Some(index) => index,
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
        let band = self.band.filter(|b| b.node == frag.node);
        let piece_bottom = if let Some(b) = band {
            if continues {
                b.split
                    .unwrap_or(self.start + b.extent)
                    .min(b.border_end)
                    .max(piece_top)
            } else {
                b.border_end.max(piece_top)
            }
        } else if continues && self.measuring {
            let start_edge = if index == 0 {
                frag.border.top + frag.padding.top
            } else {
                Z
            };
            let end_edge = frag.border.bottom + frag.padding.bottom;
            let keeps = end_edge > Z && self.stop_at.is_some_and(|at| at.owner == frag.node);
            let height = edges::run_height(self.ctx, &frag, &children, keeps, None)?;
            piece_top + (start_edge + end_edge).max(height)
        } else if !continues && open.is_some() && style.display == Display::Block {
            let decoration = frag.border.bottom + frag.padding.bottom;
            let edges = decoration + frag.border.top + frag.padding.top;
            if frag.size.height == edges
                && style.size[1].is_auto()
                && style.max_size[1].is_auto()
                && !children.is_empty()
            {
                let c = children.last().unwrap();
                let child = self.ctx.arena.borrow(c.fragment);
                let margin = if decoration > Z {
                    edges::end_margin(self.ctx, &frag, child.node)?
                } else {
                    Z
                };
                piece_top + (c.offset.y + child.size.height + margin).max(Z) + decoration
            } else {
                piece_bottom.max(piece_top + decoration)
            }
        } else {
            piece_bottom
        };
        let mut baselines = Baselines::default();
        let lines = frag.lines.map(|lines| {
            let (records, kept) = line_output::cut_lines_with_baselines(
                &self.ctx.arena.lines(lines),
                self.start - top,
                self.stop.map_or(U::MAX, |stop| stop - top),
                top - piece_top,
            );
            baselines = kept;
            // Cutting is outside the bound on a run: a piece's lines are interned whole.
            let (mut lookup, arena) = (LineIntern::of(records), &self.ctx.arena);
            loop {
                if let Some(id) = arena.poll_lines(&mut lookup, &mut Budget::new(u32::MAX)) {
                    break id;
                }
            }
        });
        let cut = lines.map(|id| self.ctx.arena.lines(id));
        // A continuing piece extends to the bottom of any indivisible
        // child it holds. A fixed-height block can finish before its child.
        let piece_bottom = if continues && !self.measuring && band.is_none() {
            let lines = cut.iter().flat_map(|lines| lines.iter());
            let held = children
                .iter()
                .map(|p| p.offset.y + self.ctx.arena.borrow(p.fragment).size.height)
                .chain(lines.map(|line| line.origin.y + line.height))
                .max()
                .map_or(piece_top, |end| piece_top + end);
            piece_bottom.max(held)
        } else {
            piece_bottom
        };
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
            super::include_baselines(&mut baselines, &child, style, placed.offset.y);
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
        if band.map_or(continues, |b| {
            b.exhausted || (continues && piece_bottom < b.border_end)
        }) {
            (border.bottom, padding.bottom) = (Z, Z);
        }
        if continues {
            self.next.push((frag.node, index + 1));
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

pub(super) fn union(a: LayoutRect, b: LayoutRect) -> LayoutRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    LayoutRect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// Cuts a column from the top-level children in `segment` only.
///
/// Balancing probes search for the height. Publication judges unsupported
/// divisions at the height actually used.
pub fn column_in(
    ctx: &StepContext<'_>,
    content: &Fragment,
    resume: &Resume,
    limit: U,
    segment: std::ops::Range<usize>,
    block: Option<&ConstrainedBlock>,
    purpose: CutPurpose,
) -> Result<Column, LayoutRefusal> {
    if segment == (0..1) {
        if let Some(column) = leading::split(ctx, content, resume, limit) {
            return Ok(column);
        }
    }
    let start = resume.start;
    let end = start + limit;
    let mut cutter = Cutter::new(
        ctx,
        segment.clone(),
        (start, end),
        resume.after,
        segment.len().min(128),
    );
    let band = block.map(|b| b.band(ctx, resume, limit));
    cutter.band = band;
    cutter.scan(content, Z, false, None)?;
    // A negative margin can put the whole column above the row's origin.
    // Earlier in-flow siblings have finished, but a float can continue.
    let first = resume.first_child(ctx, content).unwrap_or(0);
    let content_end = content
        .children
        .iter()
        .enumerate()
        .filter(|(i, _)| segment.contains(i))
        .filter_map(|(i, c)| {
            let child = ctx.arena.borrow(c.fragment);
            let style = ctx.tree.style(child.node);
            (!positioned(style) && (i >= first || style.float != FloatSide::None))
                .then(|| bottom(&child, c.offset.y))
        })
        .max()
        .unwrap_or(start)
        .max(content.lines.map_or(start, |lines| {
            line_output::line_boxes(&ctx.arena.lines(lines))
                .last()
                .map_or(start, |&(y, h)| y + h)
        }));
    let content_end = band.map_or(content_end, |b| b.content_end);
    let fitting = || {
        cutter
            .candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.fit <= end)
    };
    let chosen = if let Some((i, forced)) = fitting().find(|(_, c)| c.forced) {
        Some((i, *forced))
    } else if content_end <= end {
        None
    } else {
        fitting()
            .max_by_key(|(i, c)| (c.appeal, c.pos, *i))
            .map(|(i, c)| (i, *c))
            .or_else(|| {
                cutter.candidates.first().map(|c| {
                    let c = Candidate {
                        appeal: LAST_RESORT,
                        ..*c
                    };
                    (0, c)
                })
            })
    };
    // Balancing stretches past a broken break-avoidance rule, not past a
    // line rule, as the pinned browser does.
    let mut violates = chosen.is_some_and(|(_, c)| !c.forced && c.appeal == VIOLATES_AVOID);
    // How much taller the column had to be to reach the next point no worse
    // than the chosen one (or the next perfect point when avoiding a break
    // rule violation), or the content's end.
    let mut shortage = chosen.filter(|(_, c)| !c.forced).map(|(i, c)| {
        let min_appeal = if violates { PERFECT } else { c.appeal };
        let next = cutter.candidates[i + 1..]
            .iter()
            .find(|n| n.appeal >= min_appeal && n.fit > end)
            .map_or(content_end, |n| n.fit);
        (next - end).max(U::from_raw(1))
    });
    if let Some((block, band)) = block.zip(band) {
        if let Some((needed, grow)) = block.shortage(resume, limit, chosen.map(|(_, c)| c.at), band)
        {
            violates |= grow;
            shortage = Some(needed);
        }
    }
    let reach = cutter
        .candidates
        .iter()
        .map(|c| c.pos.max(c.fit))
        .fold(end, U::max);
    let chosen = chosen.map(|(_, c)| c);
    let stop = chosen.map(|c| c.pos.max(c.fit));
    let mut pieces = Pieces {
        single_row: segment.start == 0 && segment.end == content.children.len(),
        ctx,
        band,
        start,
        end,
        stop,
        stop_at: chosen.map(|c| c.at),
        measuring: purpose == CutPurpose::Balance && limit == U::MAX,
        stop_forced: chosen.is_some_and(|c| c.forced),
        stop_perfect: chosen.is_some_and(|c| c.appeal == PERFECT),
        after: resume.after,
        open: &resume.open,
        next: Vec::new(),
        inserted: Vec::new(),
        depth: 0,
        purpose,
        first: resume.after.is_none() && resume.open.is_empty() && start == Z,
        lifted: false,
    };
    let children = pieces.children(content, Z, start, segment)?;
    Ok(Column {
        children,
        next: chosen.map(|chosen| Resume {
            column: resume.column + 1,
            used: band.map_or(Z, |b| resume.used + b.extent),
            start: chosen.pos,
            after: Some(chosen.at),
            open: std::mem::take(&mut pieces.next),
        }),
        inserted: std::mem::take(&mut pieces.inserted),
        shortage,
        violates,
        reach,
    })
}
