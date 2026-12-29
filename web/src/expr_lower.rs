//! The ways into the lowering: one value, every refusal of a value, or its finite leaves.
use super::*;
use std::collections::BTreeSet;

/// Code `code` as a script expression, or the statements of an action.
pub(crate) fn expr(plan: &Plan, code: Code) -> Checked<String> {
    lower(plan, code, &Scope::default())
}

/// Code `code` as script inside `scope`.
pub(crate) fn lower(plan: &Plan, code: Code, scope: &Scope) -> Checked<String> {
    lower_checked(plan, code, scope, None, &mut false, None).map(|v| v.js)
}

pub(crate) fn lower_with_literal_length_arms(
    plan: &Plan,
    code: Code,
    scope: &Scope,
) -> Checked<(String, bool)> {
    fn has_non_number(value: &Entry) -> Option<bool> {
        if let Some((_, yes, no)) = value.choice.as_deref() {
            return Some(has_non_number(yes)? | has_non_number(no)?);
        }
        let text = value.value.as_ref()?.as_str()?;
        let mut input = cssparser::ParserInput::new(text);
        let mut parser = cssparser::Parser::new(&mut input);
        Some(parser.expect_number().is_err() || !parser.is_exhausted())
    }

    let value = lower_checked(plan, code, scope, None, &mut false, None)?;
    // Bare numeric text already takes pixels through the numeric style writer.
    let literal_length_arms = value.choice.is_some() && has_non_number(&value) == Some(true);
    Ok((value.js, literal_length_arms))
}

/// Continue past refused values while retaining the compiled result shape.
#[derive(Debug)]
pub(crate) struct CollectedError {
    pub message: String,
    pub command_pc: Option<usize>,
}

pub(crate) fn collect(plan: &Plan, code: Code, scope: &Scope) -> (String, Vec<String>) {
    let (value, errors) = collect_with_sites(plan, code, scope);
    (
        value,
        errors.into_iter().map(|error| error.message).collect(),
    )
}

pub(crate) fn collect_with_sites(
    plan: &Plan,
    code: Code,
    scope: &Scope,
) -> (String, Vec<CollectedError>) {
    let mut errors = vec![];
    let lowered = with_row_reads(plan, code, scope, |scope| {
        let value = lower_checked(plan, code, scope, Some(&mut errors), &mut false, None)?;
        Ok((value.js, false))
    });
    let value = match lowered {
        Ok((js, _)) => js,
        Err(why) => {
            errors.push(CollectedError {
                message: why,
                command_pc: None,
            });
            "undefined".into()
        }
    };
    (value, errors)
}

/// Map only the result's finite leaves, leaving its conditions in their original scopes.
/// The flag records whether lowering emitted a potentially throwing helper.
pub(crate) fn finite(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    map: &mut impl FnMut(&Value) -> Checked<String>,
) -> Checked<(String, bool)> {
    with_row_reads(plan, code, scope, |scope| {
        finite_eval::finite_lower(plan, code, scope, map)
    })
}

// A binding can test the same row several times. Read its derive on the
// first taken branch, and discard the value when this expression finishes.
fn with_row_reads(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    emit: impl FnOnce(&Scope) -> Checked<(String, bool)>,
) -> Checked<(String, bool)> {
    if !scope.flat
        || !plan.facts.derive_cache.get()
        || plan.facts.development
        || scope.page
        || !scope.uses_route_frames(plan)
        || plan.is_action_body(code)
    {
        return emit(scope);
    }
    let mut seen = BTreeSet::new();
    let mut shared = BTreeSet::new();
    for op in exact_plan::bytecode::instructions(plan.code(code)).flatten() {
        if op.op == Opcode::LoadDerive {
            let id = op.args[0] as u32;
            let derive = &plan.derives[id as usize];
            if derive.owner.is_some() && !seen.insert(id) && !capture_thunk(plan, derive) {
                shared.insert(id);
            }
        }
    }
    if shared.is_empty() {
        return emit(scope);
    }
    let mut local = scope.clone();
    let names = shared
        .iter()
        .map(|id| format!("$row{id}"))
        .collect::<Vec<_>>()
        .join(",");
    local.row_reads = Some(std::rc::Rc::new(shared));
    let (js, traps) = emit(&local)?;
    Ok((format!("(()=>{{let {names};return {js};}})()"), traps))
}

impl Scope {
    pub(super) fn row_read(&self, plan: &Plan, id: u32) -> Checked<String> {
        let call = crate::derive::call(plan, id, self)?;
        if self
            .row_reads
            .as_ref()
            .is_some_and(|rows| rows.contains(&id))
        {
            return Ok(format!("($row{id}??={call})"));
        }
        Ok(call)
    }
}
