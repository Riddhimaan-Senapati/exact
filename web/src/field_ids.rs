//! The published ids of the fields in a generated form.
//!
//! A form exposes each of its fields as a property named by the field's id,
//! and that property hides the form's own
//! (<https://html.spec.whatwg.org/multipage/forms.html#htmlformelement>).
//! With a field `children`, `form.children` is the field. So an id takes a
//! suffix when it names a property that the emitted scripts use on a form.
use super::{binding, quote, IdText, Plan, PropId};
use crate::expr::Scope;
use exact_plan::{ArmsId, Code, NodesId, Opcode, Value};
use std::collections::{BTreeMap, BTreeSet};

const SUFFIX: &str = "@field";

/// The DOM properties and methods that an emitted script may use on an element
/// that can be a form. A form has no `disabled`, but scripts ask any target of
/// an event or of the focus whether it is. No script uses a form's `name`, `title`, `action`,
/// `method`, `target`, `length` or `role`, so fields keep these ids.
const USED: &str = "addEventListener animate append appendChild blur checkVisibility \
    childElementCount childNodes children click clientHeight clientLeft \
    clientTop clientWidth cloneNode closest contains currentCSSZoom dataset \
    disabled dispatchEvent firstChild firstElementChild focus getAnimations \
    getAttribute getAttributeNames getBoundingClientRect getClientRects \
    getRootNode hasAttribute hasPointerCapture hidden id inert innerHTML \
    insertBefore isConnected isContentEditable lastElementChild localName \
    matches namespaceURI nextElementSibling nextSibling nodeType \
    offsetHeight offsetWidth onclick ownerDocument parentElement parentNode \
    popover previousElementSibling previousSibling querySelector \
    querySelectorAll releasePointerCapture remove removeAttribute removeEventListener \
    replaceChildren replaceWith requestSubmit scroll scrollBy scrollHeight \
    scrollIntoView scrollLeft scrollTo scrollTop scrollWidth setAttribute \
    setPointerCapture shadowRoot style tabIndex tagName textContent \
    toggleAttribute";

fn properties() -> impl Iterator<Item = &'static str> {
    USED.split_ascii_whitespace().chain(["end"])
}

/// The properties that each field in a form might hide.
pub(super) type Names = BTreeMap<usize, Vec<&'static str>>;

pub(super) fn find(plan: &Plan) -> Names {
    // Form fields and keyboard navigation share the view's constant guards.
    let visible = |arm| shown(plan, arm);
    // Helpers that a proof selects must stay out of the page's script.
    let plan = &plan.unselected();
    // The end of a range in a viewport list; the script looks for it on every parent.
    let range = std::cell::LazyCell::new(|| crate::viewport_list::enabled(plan));
    let fields = (0..plan.nodes.len()).filter(|site| crate::control::submit::owns(plan, *site));
    fields
        .filter_map(|site| {
            let id = binding(plan, site, PropId::Id)?;
            let arm = plan.node(NodesId(site as u32)).arm;
            let mut texts = Vec::new();
            let mut props = BTreeSet::new();
            collect(plan, &visible, arm, id.expr, &mut props, &mut texts);
            let names = properties()
                .filter(|name| texts.iter().any(|text| text.could_be(name)))
                .filter(|name| *name != "end" || *range);
            Some((site, names.collect::<Vec<_>>()))
                .filter(|(_, names)| !names.is_empty() && visible(arm))
        })
        .collect()
}

/// Some arms are in no document.
fn shown(plan: &Plan, arm: Option<ArmsId>) -> bool {
    let guards = crate::expr::constant_guards(plan);
    let taken = |arm, region: exact_plan::RegionsId| {
        let guard = guards.iter().find(|(id, _)| *id == region.0);
        guard.is_none_or(|(_, taken)| plan.region(region).arms.iter().nth(*taken) == Some(arm))
    };
    plan.baked_path(arm) && plan.arm_path(arm).all(|(arm, region)| taken(arm, region))
}

fn hiding<'a>(plan: &'a Plan, site: usize) -> &'a [&'static str] {
    // A constant id in a repeated row is scoped to its row.
    if super::repeated_id(plan, site).is_some() {
        return &[];
    }
    let names = super::declarations(plan).field_names(plan);
    names.get(&site).map(Vec::as_slice).unwrap_or_default()
}

// If neither literal hides a property, the condition cannot change the answer.
// Following its derives can require checking every write to a number on the page.
fn harmless_choice(plan: &Plan, code: Code) -> bool {
    use Opcode::{Jump, JumpIfFalse, Return, Str};
    let Ok(ops) = crate::plan::decode(plan, code) else {
        return false;
    };
    let [condition @ .., test, yes, jump, no, end] = ops.as_slice() else {
        return false;
    };
    test.op == JumpIfFalse
        && test.args[0] == no.pc as u64
        && jump.op == Jump
        && jump.args[0] == end.pc as u64
        && end.op == Return
        && condition
            .iter()
            .all(|i| i.op != Return && !crate::expr::fns::target(i.op))
        && yes.op == Str
        && no.op == Str
        && [yes, no].iter().all(|i| {
            let id = plan.str(exact_plan::StrId(i.args[0] as u32));
            !properties().any(|name| name == id)
        })
}

/// Every text that this code can give an id. Text that only the page knows
/// counts with its literal start and end.
fn collect(
    plan: &Plan,
    visible: &impl Fn(Option<ArmsId>) -> bool,
    arm: Option<ArmsId>,
    code: Code,
    props: &mut BTreeSet<u32>,
    texts: &mut Vec<IdText>,
) {
    let derive = crate::plan::direct(plan, code)
        .filter(|op| op.op == Opcode::LoadDerive)
        .map(|op| op.args[0] as u32);
    let passed = derive.and_then(|id| plan.component_prop(id));
    if let (Some(prop), Some((def, index))) = (derive, passed) {
        // Each call of the component passes its own text, and a prop that is
        // passed on to the same component adds none.
        if props.insert(prop) {
            for call in plan.component_uses.iter().filter(|call| call.def == def) {
                let caller = plan.caller_arm(call);
                if !visible(caller) {
                    continue;
                }
                if let Some(arg) = call.args.iter().nth(index as usize) {
                    collect(plan, visible, caller, plan.arg(arg).expr, props, texts);
                }
            }
        }
        return;
    }
    let body = derive.map_or(code, |id| plan.derives[id as usize].body);
    if harmless_choice(plan, body) {
        return;
    }
    let mut scope = Scope::in_body(plan, arm);
    scope.finite_items = true;
    scope.validate_only = true;
    let known = texts.len();
    let finite = crate::expr::finite(plan, code, &scope, &mut |value| {
        let text = match value {
            Value::Option(None) => return Ok(String::new()),
            Value::Option(Some(text)) => text.as_str(),
            text => text.as_str(),
        };
        let text = text.ok_or("id needs text")?;
        texts.push(IdText::Constant(text.to_owned()));
        Ok(String::new())
    });
    if finite.is_err() {
        texts.truncate(known);
        texts.push(
            crate::expr::id_text(plan, code, &scope).unwrap_or(IdText::Edges {
                prefix: String::new(),
                suffix: String::new(),
            }),
        );
    }
}

/// The id attribute for an authored id whose value is known.
pub(crate) fn published(plan: &Plan, site: usize, id: &str) -> String {
    let suffix = if hiding(plan, site).contains(&id) {
        SUFFIX
    } else {
        ""
    };
    format!("{id}{suffix}")
}

/// The id attribute for an expression in the page's script.
pub(crate) fn live(plan: &Plan, site: usize, id: String) -> String {
    if let Ok(id) = serde_json::from_str::<String>(&id) {
        return quote(&published(plan, site, &id));
    }
    let names = hiding(plan, site).join("|");
    if names.is_empty() {
        return id;
    }
    format!("(id=>/^(?:{names})$/.test(id)?id+'{SUFFIX}':id)({id})")
}

/// The names that some field of the page can take, as alternatives of a pattern.
pub(crate) fn names(plan: &Plan) -> Option<String> {
    let fields = super::declarations(plan).field_names(plan).iter();
    // With mounted references, the only row of a list gets its ids without their scope.
    let bare = |site| plan.facts.mounted_refs || super::repeated_id(plan, site).is_none();
    let names: BTreeSet<_> = fields
        .filter(|(site, _)| bare(**site))
        .flat_map(|(_, names)| names)
        .collect();
    (!names.is_empty()).then(|| Vec::from_iter(names.into_iter().copied()).join("|"))
}

/// A method call that turns the published id of a field into the authored one. The ids of an
/// embedded page have a prefix.
pub(crate) fn authored_field(plan: &Plan) -> Option<String> {
    let names = names(plan)?;
    Some(format!(".replace(/^(ex\\d+-)?({names}){SUFFIX}$/,'$1$2')"))
}

/// The same for any id. A fixed id in a repeated region is published with its site and keys.
pub(crate) fn authored(plan: &Plan) -> Option<String> {
    let rows = (0..plan.nodes.len()).any(|site| super::repeated_id(plan, site).is_some());
    let rows = rows.then(|| r".replace(/@\d+:%5B\S*%5D$/,'')".to_owned());
    let calls = Vec::from_iter([authored_field(plan), rows].into_iter().flatten());
    (!calls.is_empty()).then(|| calls.concat())
}

/// The app gets authored ids from the page, and commands compare with them.
pub(crate) fn read_authored(authored: Option<String>, script: &str) -> String {
    let mut script = script.to_owned();
    if let Some(authored) = authored {
        for id in ["node.id", "button.id", "e.target.id", "e.relatedTarget?.id"] {
            script = script.replace(id, &format!("{id}?{authored}"));
        }
    }
    script
}

#[cfg(test)]
#[path = "field_ids_tests.rs"]
mod tests;
