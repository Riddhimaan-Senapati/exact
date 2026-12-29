//! Inputs available to style choices at mount and during row replay.
use alloc::{boxed::Box, collections::BTreeSet, vec, vec::Vec};
use core::cell::Cell;
use exact_core::{demand::bindings::DependencyOrder, vm::KeyTable};
use exact_core_regions::template::component_scopes;
use exact_plan::{ArmsId, BindingsRow, Opcode, Plan, RegionKind, SlotsId, TypeKind, TypesId};

fn group<T>(lists: &mut KeyTable<Vec<T>>, key: u32) -> &mut Vec<T> {
    let (index, _) = lists.get_or_insert_with(key.into(), Vec::new);
    lists.by_index_mut(index)
}

#[derive(Default)]
struct FillCallers {
    lists: KeyTable<Vec<Option<ArmsId>>>,
    bodies: Vec<bool>,
    regions: Vec<bool>,
}

impl FillCallers {
    fn caller(&self, id: ArmsId) -> Option<(bool, Option<ArmsId>, &[Option<ArmsId>])> {
        let (&first, others) = self.lists.get(id.0.into())?.split_first()?;
        Some((self.bodies[id.0 as usize], first, others))
    }

    fn add(&mut self, p: &Plan, fill: ArmsId, caller: Option<ArmsId>) {
        if self.lists.values().is_empty() {
            self.bodies = p.component_bodies();
        }
        group(&mut self.lists, fill.0).push(caller);
    }
}

// A shared fill can re-enter itself even when its guard reads only root state.
// Resolve the caller paths once, including branches nested under each fill.
fn blocked_by_fill_cycle(p: &Plan, fills: &FillCallers) -> Vec<bool> {
    if fills.lists.values().is_empty() {
        return Vec::new();
    }
    let mut paths = DependencyOrder::new(p.arms.len());
    for (i, arm) in p.arms.iter().enumerate() {
        if let Some(parent) = p.region(arm.region).arm {
            paths.reads(i, parent.0 as usize);
        }
        if let Some(callers) = fills.lists.get(i as u128) {
            for caller in callers.iter().flatten() {
                paths.reads(i, caller.0 as usize);
            }
        }
    }
    let mut blocked = vec![true; p.arms.len()];
    for i in paths.resolvable() {
        blocked[i] = false;
    }
    blocked
}

// A fill enters its caller without adding a frame, as in core-regions' CallerScope.
// Sibling calls share no nesting budget. Coalesce paths with the same frame
// depth and remaining budget, and bound cycles along each path.
fn guard_frames<const COMPONENTS: bool, const SHARED: bool>(
    p: &Plan,
    fills: Option<&FillCallers>,
    mut arm: Option<ArmsId>,
    target: impl Fn(ArmsId, usize) -> bool,
    mut accepts: impl FnMut(ArmsId, bool) -> bool,
) -> bool {
    let mut local = None;
    let mut pending = Vec::new();
    let mut queued = BTreeSet::new();
    let mut depth = 0;
    let mut steps = 0;
    let mut across_fill = false;
    while steps <= exact_plan::MAX_SITE_DEPTH {
        let Some(id) = arm else { return false };
        steps += 1;
        let region = p.region(p.arm(id).region);
        // A scalar check outside a mounted pass needs a caller index only at a fill root.
        let callers = if COMPONENTS && !SHARED && fills.is_none() && region.arm.is_none() {
            let index = local.get_or_insert_with(|| {
                let mut index = FillCallers::default();
                for (caller, fill) in exact_core_regions::template::component_fills(p) {
                    index.add(p, fill, caller.arm);
                }
                index
            });
            index.caller(id)
        } else {
            fills.and_then(|f| f.caller(id))
        };
        if let Some((body, first, others)) = callers {
            if body || !SHARED && !others.is_empty() {
                return false;
            }
            for &other in others {
                if other != first && queued.insert((other, depth, steps)) {
                    pending.push((other, depth, steps));
                }
            }
            arm = first;
            across_fill = true;
            continue;
        }
        if !target(id, depth) {
            arm = region.arm;
            depth += 1;
            continue;
        }
        if !accepts(id, across_fill) {
            return false;
        }
        let Some(next) = pending.pop() else {
            return true;
        };
        (arm, depth, steps) = next;
    }
    false
}

pub(super) fn guard_in_scope(p: &Plan, arm: Option<ArmsId>, owner: ArmsId) -> bool {
    let mut fills = FillCallers::default();
    for (caller, scope) in p.component_uses.iter().zip(component_scopes(p)) {
        if p.component_def(caller.def).arm == owner && !scope.captured {
            return false;
        }
        if let Some(fill) = scope.slot_arm {
            fills.add(p, fill, caller.arm);
        }
    }
    guard_frames::<true, false>(p, Some(&fills), arm, |id, _| id == owner, |_, _| true)
}

/// Root slots finish late initialization after the first derive pass and before mount.
pub(super) fn guard_slot<const COMPONENTS: bool>(
    p: &Plan,
    arm: Option<ArmsId>,
    id: SlotsId,
    mounted: bool,
) -> Option<TypesId> {
    let slot = p.slot(id);
    ((!slot.late || mounted && slot.owner.is_none())
        && p.route_hold_slot() != Some(id)
        && slot
            .owner
            .is_none_or(|owner| crate::grid_guard_in_scope::<COMPONENTS>(p, arm, owner)))
    .then_some(slot.ty)
}

// Mount installs a direct alias without reading its slot. Like a view-local
// derive, it reads the value only when the caller uses it.
pub(super) fn reads_at_use(p: &Plan, row: &exact_plan::DerivesRow) -> bool {
    row.unsettled || crate::direct(&p.code_at(row.body), Opcode::LoadSlot).is_some()
}

pub(super) fn input_type<const COMPONENTS: bool>(
    p: &Plan,
    arm: Option<ArmsId>,
    op: Opcode,
    id: u32,
    rotation: bool,
    mounted: bool,
) -> Option<TypesId> {
    match op {
        Opcode::LoadSlot => guard_slot::<COMPONENTS>(p, arm, SlotsId(id), mounted),
        Opcode::LoadDerive => {
            let row = p.derives.get(id as usize)?;
            if !row.unsettled {
                return row.owner.is_none().then_some(row.ty);
            }
            // Mounted inputs have a frame check. An inlined rotation can
            // also evaluate a Boolean derive in its own row.
            (mounted
                || rotation
                    && p.type_(row.ty).kind == TypeKind::Bool
                    && p.component_prop(id).is_none()
                    && crate::grid_guard_in_scope::<COMPONENTS>(p, arm, row.owner?))
            .then_some(row.ty)
        }
        _ => None,
    }
}

/// The subject supplying a value to a style binding in a list or match arm.
pub fn guard_source<const COMPONENTS: bool>(
    p: &Plan,
    arm: Option<ArmsId>,
    depth: u64,
    op: Opcode,
) -> Option<&exact_plan::RegionsRow> {
    guard_payload::<COMPONENTS, false>(p, None, arm, depth as usize, op)
}

// A scalar comparison needs one unambiguous subject. A display guard can use
// a shared fill when every path carries the requested kind of payload.
pub(super) fn guard_payload<'p, const COMPONENTS: bool, const SHARED: bool>(
    p: &'p Plan,
    callers: Option<&Callers>,
    arm: Option<ArmsId>,
    depth: usize,
    op: Opcode,
) -> Option<&'p exact_plan::RegionsRow> {
    let fills = callers.map(|c| &c.fills);
    let mut source = None;
    let inspect = |id, _| {
        let region = p.arm(id).region;
        let row = p.region(region);
        if COMPONENTS
            && row.arm.is_none()
            && row.parent.is_none()
            && fills.map_or_else(
                || p.is_component_region(region),
                |f| f.regions.get(region.0 as usize) == Some(&true),
            )
        {
            return false;
        }
        source = Some(row);
        if op == Opcode::LoadBound {
            row.kind == RegionKind::Match && row.arms.start == id.0
        } else {
            row.kind == RegionKind::Each
        }
    };
    let target = |_, level| level == depth;
    guard_frames::<COMPONENTS, SHARED>(p, fills, arm, target, inspect).then_some(())?;
    source
}

/// Bit 0 = late slot read, bit 1 = caller-only (no captured frame), bit 2 = unavailable.
type Readiness = u8;

const LATE: u8 = 1;
const CALLER_ONLY: u8 = 2;
const UNAVAILABLE: u8 = 4;

/// Per-admission answers for derives and local initializers shared by style guards.
pub struct DisplayScope<'p> {
    pub(super) plan: &'p Plan,
    order: &'p [usize],
    ready: Option<Inputs>,
    // Only the component reader links the caller tables and their destructor.
    callers: Option<Box<dyn core::borrow::Borrow<Callers>>>,
}

#[derive(Default)]
pub(super) struct Callers {
    calls: Vec<BodyCalls>,
    pub(super) arguments: KeyTable<Vec<Argument>>,
    blocked_arms: Vec<bool>,
    fills: FillCallers,
}

impl Callers {
    fn unframed(&self, owner: ArmsId) -> bool {
        self.calls.get(owner.0 as usize).is_some_and(|c| c.unframed)
    }
}

#[derive(Clone, Copy, Default)]
struct BodyCalls {
    count: usize,
    unframed: bool,
}

type Argument = (Option<ArmsId>, exact_plan::Code, bool);

// The ordinary derive order sees prop placeholders. Here the caller's
// arguments and local initializers can also supply a display input.
fn caller_inputs(p: &Plan) -> Callers {
    let mut inputs = Callers::default();
    inputs.fills.regions = p.component_regions();
    inputs.calls.resize(p.arms.len(), BodyCalls::default());
    for def in &p.component_defs {
        for prop in def.props.iter() {
            group(&mut inputs.arguments, prop.0);
        }
    }
    for (caller, scope) in p.component_uses.iter().zip(component_scopes(p)) {
        if let Some(fill) = scope.slot_arm {
            inputs.fills.add(p, fill, caller.arm);
        }
        let def = p.component_def(caller.def);
        let body = &mut inputs.calls[def.arm.0 as usize];
        body.count += 1;
        body.unframed |= !scope.captured;
        for (prop, arg) in def.props.iter().zip(caller.args.iter()) {
            let args = group(&mut inputs.arguments, prop.0);
            args.push((caller.arm, p.arg(arg).expr, scope.captured));
        }
    }
    inputs.blocked_arms = blocked_by_fill_cycle(p, &inputs.fills);
    inputs
}

const UNSEEN: u8 = 8;
const CHECKING: u8 = 16;

struct Inputs {
    state: Vec<Cell<Readiness>>,
    previous: Vec<Option<usize>>,
}

impl Inputs {
    fn new(p: &Plan, components: bool) -> Self {
        let mut previous = Vec::new();
        // A local captures its initializer after the preceding slots of its frame.
        if p.slots.iter().any(|s| s.owner.is_some()) {
            let mut last = vec![None; p.arms.len()];
            for (i, slot) in p.slots.iter().enumerate() {
                previous.push(
                    slot.owner
                        .and_then(|arm| last[arm.0 as usize].replace(p.derives.len() + i)),
                );
            }
        }
        let initial = if components || !previous.is_empty() {
            UNSEEN
        } else {
            UNAVAILABLE
        };
        Self {
            state: vec![Cell::new(initial); p.derives.len() + previous.len()],
            previous,
        }
    }

    // Suspend a check until all the inputs it encountered have answers.
    // A read of an ancestor closes a cycle. Use a work list so even long
    // chains of forwarded arguments do not consume the native stack.
    fn resolve(
        &self,
        start: usize,
        mut check: impl FnMut(usize, &mut dyn FnMut(usize) -> Readiness) -> Readiness,
    ) -> Readiness {
        if self.state[start].get() != UNSEEN {
            return self.state[start].get();
        }
        let mut pending = vec![start];
        while let Some(&i) = pending.last() {
            if !matches!(self.state[i].get(), UNSEEN | CHECKING) {
                pending.pop();
                continue;
            }
            self.state[i].set(CHECKING);
            let depth = pending.len();
            // An unseen input schedules a retry. Discard this pass’s result.
            let value = check(i, &mut |source| match self.state[source].get() {
                UNSEEN => {
                    pending.push(source);
                    0
                }
                CHECKING => UNAVAILABLE,
                answer => answer,
            });
            if pending.len() == depth {
                self.state[i].set(value);
                pending.pop();
            }
        }
        self.state[start].get()
    }
}

/// Select the smallest reader that checks every filter in every frame.
/// A component argument or a local initializer may be the only read of a row.
#[cfg(not(exact_core_no_std))]
pub fn filter_row_reader(plan: &Plan, filters: &BTreeSet<exact_plan::BindingsId>) -> u8 {
    let Ok(order) = crate::derive_evaluation_order(plan) else {
        return 2;
    };
    let mut scope = DisplayScope::new(plan, &order);
    let mut seen = BTreeSet::new();
    let mut rows = 0;
    for node in plan.nodes.iter() {
        for id in node.bindings.iter() {
            if !filters.contains(&id) || !seen.insert((node.arm, id)) {
                continue;
            }
            let binding = plan.binding(id);
            if rows == 0 && style_in_scope::<true, false, 0>(&mut scope, &node, &binding) {
                continue;
            }
            if !style_in_scope::<true, false, 1>(&mut scope, &node, &binding) {
                return 2;
            }
            rows = 1;
        }
    }
    rows
}

/// ROWS selects no row reads (0), items, payloads and direct list indices (1),
/// or computed lists and constructed component inputs as well (2).
pub fn style_in_scope<const COMPONENTS: bool, const DISPLAY: bool, const ROWS: u8>(
    scope: &mut DisplayScope<'_>,
    node: &exact_plan::NodesRow,
    binding: &BindingsRow,
) -> bool {
    use crate::{vocab::StyleId, BindingKey};
    if binding.is_style(StyleId::Filter) {
        inputs_in_scope::<COMPONENTS>(scope, node, binding)
            && crate::code::filter_choice::<COMPONENTS, ROWS>(scope, node.arm, binding)
    } else {
        DISPLAY && display_in_scope::<COMPONENTS>(scope, node, binding)
    }
}

/// A display-only product has no filter condition reader.
pub fn display_in_scope<const COMPONENTS: bool>(
    scope: &mut DisplayScope<'_>,
    node: &exact_plan::NodesRow,
    binding: &BindingsRow,
) -> bool {
    binding.id == crate::vocab::StyleId::Display as u16
        && inputs_in_scope::<COMPONENTS>(scope, node, binding)
}

/// A binding reads in its node's frame. A derive reads in its own frame, even
/// when the node that uses it is deeper in the tree.
pub fn inputs_in_scope<const COMPONENTS: bool>(
    scope: &mut DisplayScope<'_>,
    node: &exact_plan::NodesRow,
    binding: &BindingsRow,
) -> bool {
    if !COMPONENTS && !scope.plan.component_defs.is_empty() {
        return false;
    }
    if scope.ready.is_none() {
        if COMPONENTS && !scope.plan.component_defs.is_empty() {
            scope.callers = Some(Box::new(caller_inputs(scope.plan)));
        }
        let inputs = Inputs::new(scope.plan, scope.callers.is_some());
        // With no local initializers or arguments the settlement order already
        // covers every derive. A cycle leaves the order empty.
        if scope.callers.is_none() && inputs.previous.is_empty() {
            for &i in scope.order {
                if i < scope.plan.derives.len() {
                    let get = |id: usize| inputs.state[id].get();
                    inputs.state[i].set(scope.input::<COMPONENTS>(i, get, None, &inputs));
                }
            }
        }
        scope.ready = Some(inputs);
    }
    scope.available::<COMPONENTS>(node.arm, binding.expr)
}

impl<'p> DisplayScope<'p> {
    pub(super) fn new(plan: &'p Plan, order: &'p [usize]) -> Self {
        Self {
            plan,
            order,
            ready: None,
            callers: None,
        }
    }

    pub(super) fn callers<const COMPONENTS: bool>(&self) -> Option<&Callers> {
        self.callers
            .as_deref()
            .filter(|_| COMPONENTS)
            .map(|c| c.borrow())
    }

    pub(super) fn available<const COMPONENTS: bool>(
        &self,
        arm: Option<ArmsId>,
        expr: exact_plan::Code,
    ) -> bool {
        let callers = self.callers::<COMPONENTS>();
        let blocked = arm
            .zip(callers)
            .is_some_and(|(a, c)| c.blocked_arms.get(a.0 as usize) == Some(&true));
        let inputs = self.ready.as_ref().unwrap();
        let resolve = |id| {
            inputs.resolve(id, |i, get| {
                self.input::<COMPONENTS>(i, get, callers, inputs)
            })
        };
        !blocked && self.reads::<COMPONENTS>(arm, expr, resolve, callers) & UNAVAILABLE == 0
    }

    fn reads<const COMPONENTS: bool>(
        &self,
        arm: Option<ArmsId>,
        expr: exact_plan::Code,
        mut get: impl FnMut(usize) -> Readiness,
        callers: Option<&Callers>,
    ) -> Readiness {
        use Opcode as Op;
        let p = self.plan;
        let mut ready = 0u8;
        let payload = guard_payload::<COMPONENTS, true>;
        let available = |op, index: usize| {
            let mut derive = None;
            let owner = match op {
                Op::LoadSlot => {
                    let slot = &p.slots[index];
                    if slot.owner.is_some() {
                        ready |= get(p.derives.len() + index);
                    }
                    ready |= u8::from(slot.late) * LATE;
                    slot.owner
                }
                Op::LoadDerive => {
                    let value = get(index);
                    derive = Some(value);
                    ready |= value;
                    p.derives[index].owner
                }
                Op::LoadItem | Op::LoadIndex | Op::LoadBound => {
                    return payload(p, callers, arm, index, op).is_some();
                }
                _ => return false,
            };
            if ready & UNAVAILABLE != 0 {
                return false;
            }
            let Some(owner) = owner else { return true };
            if let Some(c) = callers {
                let accessible =
                    |_, across: bool| !across || derive.is_none_or(|d| d & CALLER_ONLY == 0);
                let owns = |id, _| id == owner;
                (derive.is_some() || !c.unframed(owner))
                    && guard_frames::<true, true>(p, Some(&c.fills), arm, owns, accessible)
            } else {
                p.frame_cut(arm, Some(owner)).is_some()
            }
        };
        if exact_plan::bytecode::stack::inputs_in_scope(&p.code_at(expr), available) {
            ready
        } else {
            UNAVAILABLE
        }
    }

    fn input<const COMPONENTS: bool>(
        &self,
        i: usize,
        mut get: impl FnMut(usize) -> Readiness,
        callers: Option<&Callers>,
        inputs: &Inputs,
    ) -> Readiness {
        let p = self.plan;
        let Some(row) = p.derives.get(i) else {
            let index = i - p.derives.len();
            let slot = &p.slots[index];
            let prior = inputs.previous[index].map_or(0, &mut get);
            return (prior | self.reads::<COMPONENTS>(slot.owner, slot.init, get, callers))
                & UNAVAILABLE;
        };
        if let Some((c, args)) = callers.and_then(|c| Some((c, c.arguments.get(i as u128)?))) {
            // A shared body needs an argument from every caller.
            let Some(owner) = row.owner else {
                return UNAVAILABLE;
            };
            if args.is_empty() || args.len() != c.calls[owner.0 as usize].count {
                return UNAVAILABLE;
            }
            let mut input = args.iter().fold(0, |bits, &(arm, expr, _)| {
                bits | self.reads::<COMPONENTS>(arm, expr, &mut get, callers)
            });
            // A fill reads the argument's value without entering its caller's frame.
            if input & CALLER_ONLY != 0 {
                input = (input | LATE) & !CALLER_ONLY;
            }
            return input;
        }
        let mut input = self.reads::<COMPONENTS>(row.owner, row.body, get, callers);
        if input != 0 && !reads_at_use(self.plan, row) {
            return UNAVAILABLE;
        }
        if callers.zip(row.owner).is_some_and(|(c, id)| c.unframed(id)) {
            input |= CALLER_ONLY;
        }
        input
    }
}

#[test]
fn guard_inputs_follow_only_the_requested_chain_and_refuse_cycles() {
    let inputs = Inputs {
        state: vec![Cell::new(UNSEEN); 6],
        previous: Vec::new(),
    };
    // Two guards share a late input. An unrelated cycle must not affect them.
    let check = |i, read: &mut dyn FnMut(usize) -> Readiness| match i {
        0 => LATE,
        1 => read(0),
        2 => read(1) | read(0),
        3 => read(4),
        4 => read(3),
        _ => read(3) | read(0),
    };
    assert_eq!(inputs.resolve(2, check), LATE);
    assert_eq!(inputs.state[3].get(), UNSEEN);
    assert_eq!(
        inputs.resolve(1, |_, _| panic!("rechecked shared input")),
        LATE
    );
    assert_ne!(inputs.resolve(5, check) & UNAVAILABLE, 0);
}
