//! Per-instance arm-local and framed-component state lowering for the static web route runtime.
use crate::events::Template;
use crate::plan::Plan;
use crate::resource::sources;
use exact_plan::RegionKind;
use serde_json::json;

use super::{commit_body, enabled, kept, select_template, InstanceSlots};

/// A row or a repeated fill can extend the key of the component that owns the state.
fn extends_state_key(plan: &Plan) -> bool {
    let owners: std::collections::BTreeSet<_> = plan
        .component_def_frames
        .iter()
        .filter(|df| df.slots.len > 0)
        .map(|df| plan.component_def(df.def).arm)
        .collect();
    let lists = plan
        .regions
        .iter()
        .filter(|r| r.kind == RegionKind::Each)
        .flat_map(|r| plan.lexical_arms(r.arm))
        .map(|(arm, _)| arm);
    lists
        .chain(plan.keyed_fill_arms())
        .any(|arm| owners.contains(&arm))
}

pub(crate) struct InstancePaths {
    depths: Vec<isize>,
    pub(crate) cache: bool,
}

impl InstanceSlots<'_> {
    pub(crate) fn paths(&self, plan: &Plan, development: bool) -> InstancePaths {
        let framed = |owner| {
            plan.component_def_frames
                .iter()
                .any(|df| plan.component_def(df.def).arm == owner)
        };
        let reached = crate::resource::slots(plan);
        let mut depths = Vec::with_capacity(reached.len());
        for (i, &id) in reached.iter().enumerate() {
            let arm = plan.slots[id as usize].owner;
            let depth = if let Some(depth) = self.kept_depth(i) {
                depth as isize
            } else if arm.is_some_and(framed) {
                -1
            } else {
                plan.repeat_regions(arm).count() as isize
            };
            depths.push(depth);
        }
        // Four root calls save more bytes than the turn-local path table.
        let cache = !development
            && plan.router.is_none()
            && depths.contains(&-1)
            && plan.keyed_fills().is_empty()
            && plan
                .component_uses
                .iter()
                .filter(|u| plan.caller_arm(u).is_none())
                .nth(3)
                .is_some();
        InstancePaths { depths, cache }
    }
}

pub(crate) fn instances(
    plan: &Plan,
    (head, tail): (&mut String, &mut String),
    view: String,
    development: bool,
    startup: bool,
    routed: bool,
    (slots, paths): (&InstanceSlots<'_>, InstancePaths),
) -> Result<String, String> {
    let reached = crate::resource::slots(plan);
    if plan.facts.cold_region.is_some() {
        return Ok(view);
    }
    let mut local_slots = plan.slots.iter().filter(|s| s.owner.is_some());
    let delayed = local_slots.clone().any(|s| sources::delayed(plan, s));
    let snapshot = slots.snapshot(plan);
    let mut runtime = kept::instances(plan, development, delayed, startup, slots);
    let own = slots.keeps();
    let graph = plan.facts.binding_graph.get();
    let observers = !plan.conditional_mutations().is_empty();
    if graph {
        runtime = crate::bindings::scope_runtime(plan, &runtime, snapshot.then_some(reached.len()));
        if observers {
            runtime.patch("routeLocals.delete(k);", "detachMutation(k);")?;
        }
    }
    let depths = &paths.depths;
    let framed_slots = depths.contains(&-1);
    let uniform = !development
        && plan.router.is_none()
        && framed_slots
        && !own
        && reached
            .iter()
            .zip(depths)
            .all(|(&id, &depth)| depth < 0 || plan.slots[id as usize].owner.is_none());
    if framed_slots {
        let path = if paths.cache {
            head.push_str("let paths;");
            "(paths||{})[key]??=JSON.parse(key||'[]')"
        } else {
            "JSON.parse(key||'[]')"
        };
        // Slice a fresh prefix for each owner. Rows and shown children
        // extend the path after the last component step.
        let prefix = match (extends_state_key(plan), uniform) {
            (false, true) => path.to_owned(),
            (true, true) => format!("(p=>p.slice(0,p.findLastIndex(s=>s[0]==='u')+1))({path})"),
            (true, false) => format!("(p=>p.slice(0,routeDepth[slot]<0?p.findLastIndex(s=>s[0]==='u')+1:routeDepth[slot]))({path})"),
            (false, false) if !paths.cache => format!("(routeDepth[slot]<0?{path}:{path}.slice(0,routeDepth[slot]))"),
            (false, false) => format!("(p=>routeDepth[slot]<0?p:p.slice(0,routeDepth[slot]))({path})"),
        };
        runtime.patch("JSON.parse(key||'[]').slice(0,routeDepth[slot])", &prefix)?;
    }
    if delayed {
        if own {
            runtime.patch("keptValue(slot,key)", "keptValue(slot,key,init)")?;
        }
        // Kept visits and early input replay refer to init by name. With only
        // delayed locals, the fallback is always null (sources::initial).
        let shared = own || plan.facts.adoption.get().is_some_and(|a| a.locals);
        let (signature, value) = if shared || local_slots.any(|s| sources::constant(plan, s)) {
            (
                "function routeLocal(slot,key,init){",
                "{value:init?init():read()[slot]}",
            )
        } else {
            ("function routeLocal(slot,key,f){", "{value:f?f():null}")
        };
        runtime.patch("function routeLocal(slot,key){", signature)?;
        runtime.patch("{value:read()[slot]}", value)?;
    }
    if !plan.component_def_timers.is_empty() {
        tail.patch(
            "routeLocals=saved.instances;",
            "routeLocals=saved.instances;clockDraft=new Map(clockRows);",
        )?;
        runtime.patch(
            "routeLocals.set(identity,{value:",
            "routeLocals.set(identity,{identity,value:",
        )?;
    }
    // Computed initializers can build a distinct value tree for every row.
    // Share the map until a write, insertion or retirement. Owners, timers,
    // adoption and sign-out can edit a cell or the map outside these paths.
    let shared = delayed
        && graph
        && routed
        && !development
        && slots.ordinary
        && !observers
        && plan.component_def_timers.is_empty()
        && !plan.facts.adoption.get().is_some_and(|a| a.locals)
        && !crate::admission::auth::declared(plan);
    if shared {
        runtime.push_str("function writableLocals(){if(routeLocals.shared)routeLocals=new Map(routeLocals);return routeLocals}");
        runtime.patch_all(&[
            (
                "routeLocals.set(identity,{value:",
                "writableLocals().set(identity,{identity,value:",
            ),
            (
                "local.value=value;",
                "writableLocals().set(local.identity,{identity:local.identity,value});",
            ),
            ("routeLocals.delete(k);", "writableLocals().delete(k);"),
        ])?;
    }
    let locals = !enabled(plan) || own || slots.ordinary;
    if snapshot && locals && !uniform {
        head.push_str(&format!("const routeDepth={};", json!(depths)));
    }
    let runtime = select_template(&runtime, "ordinary-local", !own || slots.ordinary);
    head.push_str(&select_template(&runtime, "route-locals", locals));
    head.push_str(&crate::visit_inputs::runtime(
        plan,
        own,
        !own || slots.ordinary,
    )?);
    let commit = commit_body(plan, routed);
    if snapshot {
        *tail = kept::wire(std::mem::take(tail), commit, own)?;
    }
    let scope = if graph {
        *tail = crate::bindings::scope_wire(plan, tail, commit, snapshot)?;
        if shared {
            tail.patch(
                "instances:structuredClone(routeLocals)",
                "instances:(routeLocals.shared=true,routeLocals)",
            )?;
        }
        "scopeNew()"
    } else {
        if observers {
            tail.patch(
                "if(!routeSeen.has(key))routeLocals.delete(key);",
                "if(!routeSeen.has(key))detachMutation(key);",
            )?;
        }
        "new Set()"
    };
    Ok(format!("{{routeSeen={scope};return {view}}}"))
}

#[test]
fn local_snapshots_share_until_a_write_and_restore_nested_turns() {
    let source = include_str!("../tests/fixtures/covered-owned-version.contract")
        .replace("state enabled = true", "state enabled = id != \"\"");
    let compiled = contract::compile(&source).unwrap();
    let plan = Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    let mut slots = InstanceSlots::default();
    slots.ordinary = true;
    let mut head = String::new();
    let mut tail = String::from(
        "function snapshot(){return {instances:structuredClone(routeLocals)}}
         function putBack(saved){routeLocals=saved.instances;}
         function commit(){patch(r,prepared);routeCommit();}",
    );
    let paths = InstancePaths {
        depths: vec![1],
        cache: false,
    };
    instances(
        &plan,
        (&mut head, &mut tail),
        String::new(),
        false,
        false,
        true,
        (&slots, paths),
    )
    .unwrap();
    let test = r#"
const read=()=>[0],cacheEqual=Object.is,key='[[3,"a"]]',other='[[3,"b"]]';
routeLocal(0,key,()=>2);
const first=snapshot();
if(first.instances!==routeLocals)throw Error('copied a read-only checkpoint');
routeWrite(0,key,3);
const nested=snapshot();
routeWrite(0,key,4);
routeWrite(0,other,5);
putBack(nested);
if(routeLocals.size!==1||routeLocal(0,key).value!==3)throw Error('lost nested edit');
scopeRetire(null,routeSeen);
scopeRetire(routeSeen,null);
if(routeLocals.size)throw Error('leaked retired row');
putBack(nested);
if(routeLocal(0,key).value!==3)throw Error('lost retired row');
putBack(first);
if(routeLocal(0,key).value!==2)throw Error('lost outer edit');
"#;
    crate::tests::run_js(&format!("{head}{tail}{test}"));
}
