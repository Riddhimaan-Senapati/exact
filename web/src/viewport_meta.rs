//! The viewport policy a document states before it has layout.
use crate::active::{reads_resource, walk};
use crate::bindings::constant_value;
use crate::expr::{lower, Scope};
use crate::plan::Plan;
use crate::viewport_pointer::literal;
use exact_kernel_style::PropId;
use exact_plan::{bytecode::instructions, BindingKind, Code, Opcode, TypeKind, Value};

/// Write each `viewport-fit` as a constant where the app declares `document_fit`. A fit that
/// reads state or a resource takes that value on the root and stays as it is elsewhere, for
/// `viewport_meta` to refuse. The page then has no fit to compute or to watch. `test_hooks`
/// show every derive, so they keep those that only the fit reads.
pub(crate) fn settle_fits(compiled: &mut exact_plan::Plan, document_fit: &str, test_hooks: bool) {
    let plan = Plan::new(compiled);
    let mut settled = Vec::new();
    for node in plan.nodes.iter() {
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            if binding.kind != BindingKind::Prop
                || binding.id != PropId::ViewportFit as u16
                || crate::plan::literal_string(&plan, binding.expr).is_some()
            {
                continue;
            }
            let value = known(&plan, binding.expr).or_else(|| {
                (node.parent.is_none() && node.arm.is_none() && live(&plan, binding.expr))
                    .then(|| Value::str(document_fit))
            });
            settled.extend(value.filter(|v| v.as_str().is_some()).map(|v| (id, v)));
        }
    }
    let empty = |ty| match plan.type_(ty).kind {
        TypeKind::Bool => Some(Value::Bool(false)),
        TypeKind::Number => Some(Value::Number(0.0)),
        TypeKind::String => Some(Value::str("")),
        _ => None,
    };
    let empty: Vec<_> = plan.derives.iter().map(|derive| empty(derive.ty)).collect();
    let mut unread = Vec::new();
    let mut replaced = Vec::new();
    for (id, value) in settled {
        let expr = literal(compiled, &value);
        let row = &mut compiled.bindings.to_mut()[id.0 as usize];
        let old = std::mem::replace(&mut row.expr, expr);
        if !test_hooks {
            collect_derives(compiled, old, &mut unread);
        }
        replaced.push(old);
    }
    let mut reads = remaining_reads(compiled, &unread);
    while let Some(at) = unread.iter().position(|&id| reads[id] == 0) {
        let id = unread.swap_remove(at);
        if let Some(value) = &empty[id] {
            let body = literal(compiled, value);
            let old = std::mem::replace(&mut compiled.derives[id].body, body);
            // A repeated input loses one read per occurrence.
            for input in derives_in(compiled, old) {
                reads[input] -= 1;
            }
            replaced.push(old);
        }
    }
    for old in replaced {
        let mut shared = false;
        compiled.each_code(&mut |code| shared |= code == old);
        if !shared {
            // Later passes look for resource reads in all the code of a plan.
            let body = old.offset as usize..(old.offset + old.len) as usize;
            compiled.code_mut()[body].fill(Opcode::Return as u8);
        }
    }
}

// Count after replacing the fits. Start other derives at one so only a
// candidate can reach zero. Once all candidates have a reader, none can
// be removed and the rest of the bodies need no inspection.
fn remaining_reads(plan: &exact_plan::Plan, candidates: &[usize]) -> Vec<usize> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let mut reads = vec![1usize; plan.derives.len()];
    for &id in candidates {
        reads[id] = 0;
    }
    let mut missing = candidates.len();
    plan.each_code(&mut |code| {
        if missing == 0 {
            return;
        }
        for id in derives_in(plan, code) {
            if reads[id] == 0 {
                missing -= 1;
            }
            reads[id] += 1;
        }
    });
    reads
}

fn derives_in(plan: &exact_plan::Plan, code: Code) -> impl Iterator<Item = usize> + '_ {
    instructions(plan.code(code))
        .flatten()
        .filter(|op| op.op == Opcode::LoadDerive)
        .map(|op| op.args[0] as usize)
}

fn collect_derives(plan: &exact_plan::Plan, code: Code, found: &mut Vec<usize>) {
    for id in derives_in(plan, code) {
        if !found.contains(&id) {
            found.push(id);
            collect_derives(plan, plan.derives[id].body, found);
        }
    }
}

fn known(plan: &Plan, code: Code) -> Option<Value> {
    // Lowering reads through a `let` of the view, which the evaluator cannot run.
    let printed = lower(plan, code, &Scope::default()).ok();
    printed
        .and_then(|text| serde_json::from_str::<String>(&text).ok())
        .map(|value| Value::str(&value))
        .or_else(|| constant_value(plan, code))
}

fn live(plan: &Plan, code: Code) -> bool {
    walk(plan, vec![code])
        .iter()
        .any(|op| op.op == Opcode::LoadSlot || reads_resource(op.op))
}

/// The viewport tag's values after the width and scale. Every fit must agree with
/// `document_fit`, the app's own choice for its standalone documents.
pub(crate) fn viewport_meta(
    plan: &Plan,
    fragment: bool,
    document_fit: Option<&str>,
) -> Result<String, (usize, String)> {
    let root = plan.nodes.iter().position(|node| node.parent.is_none());
    let mut content = String::new();
    for (prop, name, choices) in [
        (
            PropId::ViewportFit,
            "viewport-fit",
            ["auto", "contain", "cover"],
        ),
        (
            PropId::InteractiveWidget,
            "interactive-widget",
            ["resizes-content", "resizes-visual", "overlays-content"],
        ),
    ] {
        if fragment && prop == PropId::ViewportFit {
            continue;
        }
        let mut selected = document_fit
            .filter(|_| prop == PropId::ViewportFit)
            .map(str::to_owned);
        for (site, node) in plan.nodes.iter().enumerate() {
            for binding in crate::plan::bindings(plan, &node)
                .filter(|binding| binding.kind == BindingKind::Prop && binding.id == prop as u16)
            {
                if prop == PropId::InteractiveWidget && (fragment || root != Some(site)) {
                    return Err((
                        site,
                        format!("{name} belongs on the first root of a standalone document"),
                    ));
                }
                let value: String = lower(plan, binding.expr, &Scope::default())
                    .ok()
                    .and_then(|value| serde_json::from_str(&value).ok())
                    .ok_or_else(|| (site, format!("{name} needs constant document metadata")))?;
                if !choices.contains(&value.as_str())
                    || selected.as_ref().is_some_and(|old| old != &value)
                {
                    return Err((
                        site,
                        format!(
                            "{name} conflicts or has an invalid value {value:?}; choose one of {}",
                            choices.join(", ")
                        ),
                    ));
                }
                selected = Some(value);
            }
        }
        if let Some(value) = selected {
            content.push_str(&format!(",{name}={value}"));
        }
    }
    Ok(content)
}

#[test]
fn settling_a_fit_releases_each_read_and_keeps_shared_values() {
    let source = r#"component App:
  state selected = "page"
  derive page = selected == "page"
  derive full = selected == "full"
  derive fit = (page || full || full) ? "cover" : "auto"
  view:
    main viewport-fit=fit:
      text (page ? "Page" : "Details")
"#;
    let mut plan = contract::compile(source).unwrap();
    assert_eq!(plan.derives.len(), 3);
    let before: Vec<_> = plan.derives.iter().map(|d| d.body).collect();
    settle_fits(&mut plan, "contain", false);
    assert_eq!(before[0], plan.derives[0].body);
    assert_ne!(before[1], plan.derives[1].body);
    assert_ne!(before[2], plan.derives[2].body);
}
