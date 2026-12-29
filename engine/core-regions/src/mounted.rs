//! Mounted static sites and their event targets.
#[cfg(exact_core_no_std)]
pub(crate) use alloc::collections::BTreeMap as FastMap;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::{string::String, vec::Vec};
use core::cell::RefCell;
use exact_core::{slot::PagedColumn, SlotId};
use exact_core_eval::{Scope, Step, Trap};
use exact_plan::{ActionsId, ArgsRange, Code, EventKind, NodesId, Plan, StrId, Value};
#[cfg(not(exact_core_no_std))]
pub(crate) use std::collections::HashMap as FastMap;

const BODY_CACHE_LIMIT: usize = 1 << u8::BITS;
const BODY_CACHE_STEP_LIMIT: usize = 4096;
type Lower = fn(&[u8]) -> Result<Vec<Step>, String>;

#[derive(Default)]
struct BodyCache {
    by_hash: FastMap<u64, u8>,
    order: VecDeque<(Code, u64, Rc<[Step]>)>,
    first: u8,
    slots: Vec<[u8; 2]>,
    steps: usize,
}

impl BodyCache {
    // Only the distance from the oldest entry matters. All live positions
    // are distinct because the queue holds at most 256 programs.
    fn at(&self, pos: u8) -> Option<&(Code, u64, Rc<[Step]>)> {
        self.order.get(pos.wrapping_sub(self.first) as usize)
    }
}

#[derive(Default)]
pub struct Bodies {
    lower: Option<Lower>,
    cache: RefCell<BodyCache>,
}

impl Bodies {
    pub fn new(lower: Lower) -> Self {
        Self {
            lower: Some(lower),
            cache: RefCell::default(),
        }
    }

    pub fn resolve(&self, plan: &Plan, code: Code) -> Result<Rc<[Step]>, String> {
        let cache = self.cache.borrow();
        let slot = (code.offset ^ (code.offset >> 8)) as u8 as usize;
        // A slot can collide or outlive a full turn of the queue.
        if let Some(hints) = cache.slots.get(slot) {
            for &pos in hints {
                if let Some((span, _, steps)) = cache.at(pos) {
                    if *span == code {
                        return Ok(steps.clone());
                    }
                }
            }
        }

        let bytes = plan.code_at(code);
        let hash = bytes.digest();
        if let Some((span, _, steps)) = cache.by_hash.get(&hash).and_then(|&pos| cache.at(pos)) {
            if *span == code || (span.len == code.len && plan.code_at(*span) == bytes) {
                return Ok(steps.clone());
            }
        }
        drop(cache);
        let steps: Rc<[Step]> = Rc::from((self.lower.ok_or("missing body lowerer")?)(&bytes)?);
        if steps.len() > BODY_CACHE_STEP_LIMIT {
            return Ok(steps);
        }
        let mut cache = self.cache.borrow_mut();
        // Keep the existing entry on a digest collision or a reentrant load.
        if let Some((span, _, held)) = cache.by_hash.get(&hash).and_then(|&pos| cache.at(pos)) {
            return Ok(if *span == code { held.clone() } else { steps });
        }
        while cache.order.len() >= BODY_CACHE_LIMIT
            || cache.steps + steps.len() > BODY_CACHE_STEP_LIMIT
        {
            let (_, digest, held) = cache.order.pop_front().unwrap();
            cache.steps -= held.len();
            cache.first = cache.first.wrapping_add(1);
            cache.by_hash.remove(&digest);
        }
        if cache.order.capacity() > 64 && cache.order.len() * 4 < cache.order.capacity() {
            cache.order.shrink_to_fit();
            #[cfg(not(exact_core_no_std))]
            cache.by_hash.shrink_to_fit();
        }
        if cache.slots.is_empty() {
            cache.slots.resize(BODY_CACHE_LIMIT, [0; 2]);
        }
        let pos = cache.first.wrapping_add(cache.order.len() as u8);
        cache.slots[slot] = [pos, cache.slots[slot][0]];
        cache.by_hash.insert(hash, pos);
        cache.order.push_back((code, hash, steps.clone()));
        cache.steps += steps.len();
        Ok(steps)
    }
}

#[derive(Default)]
pub struct Sites {
    pub names: exact_core::scene_names::Names,
    nodes: PagedColumn<(NodesId, Option<StrId>)>,
    arguments: Bodies,
}

#[derive(Debug, PartialEq)]
pub enum EventError {
    UnknownTarget(SlotId),
    MissingHandler(EventKind),
    ControlPayload(String),
    ViewPayload(String),
    Argument(Trap),
}

impl Sites {
    pub fn new(_p: &Plan, lower: fn(&[u8]) -> Result<Vec<Step>, String>) -> Result<Self, String> {
        Ok(Self {
            arguments: Bodies::new(lower),
            ..Self::default()
        })
    }
    pub fn mount(
        &mut self,
        plan: &Plan,
        id: SlotId,
        row: NodesId,
        control: Option<StrId>,
    ) -> Result<(), exact_core::CoreFault> {
        self.names.show(id, false)?;
        let control = control.filter(|id| {
            "checkbox radio file date time datetime-local"
                .split_ascii_whitespace()
                .any(|t| plan.str(*id).eq_ignore_ascii_case(t))
        });
        self.nodes.insert(id, (row, control))
    }

    pub fn node(&self, id: SlotId) -> Option<NodesId> {
        self.nodes.get(id).map(|(row, _)| *row)
    }
    pub fn handler(
        &self,
        p: &Plan,
        target: SlotId,
        occurrence: Option<NodesId>,
        kind: EventKind,
    ) -> Result<exact_plan::HandlersRow, EventError> {
        let row = occurrence
            .or_else(|| self.node(target))
            .ok_or(EventError::UnknownTarget(target))?;
        // A virtual list inserts layout wrappers between a link and its
        // navigation handler. These slots have no declaration in the plan.
        p.nodes
            .get(row.0 as usize)
            .ok_or(EventError::UnknownTarget(target))?
            .handlers
            .iter()
            .map(|id| p.handler(id))
            .find(|h| h.event == kind)
            .cloned()
            .ok_or(EventError::MissingHandler(kind))
    }
    pub fn invocation(
        &self,
        p: &Plan,
        target: SlotId,
        occurrence: Option<NodesId>,
        kind: EventKind,
        payload: Option<Value>,
        scope: &mut dyn Scope,
        run: Option<fn(&[Step], &Plan, &mut dyn Scope) -> Result<Value, Trap>>,
    ) -> Result<(ActionsId, Vec<Value>), EventError> {
        let handler = self.handler(p, target, occurrence, kind)?;
        if let Some(control) = self
            .nodes
            .get(target)
            .and_then(|n| n.1)
            .filter(|_| payload.is_some())
        {
            return Err(EventError::ControlPayload(p.str(control).into()));
        }
        let mut evaluate = |bound: ArgsRange| {
            let run = run.ok_or(EventError::Argument(Trap::Malformed { pc: 0 }))?;
            bound
                .iter()
                .map(|id| {
                    let steps = self
                        .arguments
                        .resolve(p, p.arg(id).expr)
                        .map_err(|_| Trap::Malformed { pc: 0 })?;
                    run(&steps, p, scope)
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(EventError::Argument)
        };
        #[cfg(all(feature = "app-modules", not(exact_core_no_std)))]
        if kind == EventKind::Message {
            let row = occurrence
                .or_else(|| self.node(target))
                .ok_or(EventError::UnknownTarget(target))?;
            let typed = p.view_event_name(&handler).is_some();
            if typed
                || p.node(row)
                    .handlers
                    .iter()
                    .any(|id| p.view_event_name(p.handler(id)).is_some())
            {
                // A raw listener can precede the declared events on the same mount.
                let event = payload
                    .as_ref()
                    .and_then(Value::as_str)
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok());
                if typed
                    || event
                        .as_ref()
                        .is_some_and(|v| v.get("exact:event").is_some())
                {
                    return named_event(p, row, event.as_ref(), evaluate);
                }
            }
        }
        let mut params = evaluate(handler.args)?;
        // Only append optional host values when the action takes another argument.
        let takes = p
            .actions
            .get(handler.action.0 as usize)
            .map_or(0, |a| a.params.len);
        if !matches!(
            kind,
            EventKind::Navigate
                | EventKind::Toggle
                | EventKind::Keyboardgeometrychange
                | EventKind::Dragenter
                | EventKind::Dragover
                | EventKind::Dragleave
                | EventKind::Dragend
                | EventKind::Drop
                | EventKind::Paste
                | EventKind::Playing
                | EventKind::Ratechange
                | EventKind::Load
        ) || params.len() < takes as usize
        {
            params.extend(payload);
        }
        Ok((handler.action, params))
    }
}

/// Decode only the handler declared on this mount. The marker occupies an
/// argument row in the plan but is never a parameter of the authored action.
#[cfg(all(feature = "app-modules", not(exact_core_no_std)))]
fn named_event(
    p: &Plan,
    site: NodesId,
    event: Option<&serde_json::Value>,
    evaluate: impl FnOnce(ArgsRange) -> Result<Vec<Value>, EventError>,
) -> Result<(ActionsId, Vec<Value>), EventError> {
    use exact_js_value::{from_json, PlanShapes};
    let name = event.map_or("?", |e| e["exact:event"].as_str().unwrap_or("?"));
    let bad = || EventError::ViewPayload(format!("event {name} does not match its declaration"));
    let args = event.ok_or_else(bad)?["args"].as_array();
    let args = args.ok_or_else(bad)?;
    let (action, bound) = p
        .node(site)
        .handlers
        .iter()
        .find_map(|id| {
            let h = p.handler(id);
            let (event, bound) = p.view_event(h)?;
            (event == name).then_some((h.action, bound))
        })
        .ok_or(EventError::MissingHandler(EventKind::Message))?;
    let params = p.action(action).params;
    if params.len as usize != bound.len as usize + args.len() {
        return Err(bad());
    }
    let mut values = evaluate(bound)?;
    let mut shapes = PlanShapes::new(p);
    for (id, json) in params.iter().skip(bound.len as usize).zip(args) {
        let ty = shapes.shape(p.param(id).ty).map_err(|_| bad())?;
        values.push(from_json(json, &ty).map_err(|_| bad())?);
    }
    Ok((action, values))
}

#[cfg(test)]
#[path = "mounted_tests.rs"]
mod tests;
