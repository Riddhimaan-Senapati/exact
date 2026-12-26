//! A routed picker returns a value to the visit that opened it (LLP 1212 D2).
//!
//! The page keeps each receiver in memory under the ids of its two visits, so a reload and a
//! second tab have none. The history entry holds only the ids.
use crate::{
    census::Census, events::Template, expr::Scope, plan::Plan, visit_writes::finite_writes,
};
use exact_plan::{ActionsId, Code, RouteResultsRow};

fn row<'p>(plan: &'p Plan, action: ActionsId) -> Option<&'p RouteResultsRow> {
    let rows = &plan.route_results;
    let at = rows.binary_search_by_key(&action.0, |row| row.action.0);
    at.ok().map(|at| &rows[at])
}

/// The code that an action body runs for its result: the returned value, or the receiver.
pub(crate) fn codes(plan: &Plan, body: Code, out: &mut Vec<Code>) {
    for row in &plan.route_results {
        if plan.action(row.action).body == body {
            out.extend(row.args.iter().map(|id| plan.arg(id).expr));
            out.extend(row.receiver.map(|id| plan.action(id).body));
        }
    }
}

/// Note the receiver of a push, or the value of a back, before the action moves the router.
pub(crate) fn note(
    plan: &Plan,
    census: &mut Census,
    action: ActionsId,
    scope: &Scope,
    site: &str,
) -> String {
    let Some(row) = row(plan, action) else {
        return String::new();
    };
    let Some(receiver) = row.receiver else {
        let values = row.args.iter().map(|id| plan.arg(id).expr);
        let values: String = values
            .map(|code| census.expression(plan, code, scope, site))
            .collect();
        return format!("routeResult={{value:{values}}};");
    };
    let own = scope.for_another_action();
    let mut body = String::new();
    for param in plan.action(receiver).params.iter() {
        let place = finite_writes::Site::Result(receiver.0);
        if let Some(check) = finite_writes::argument_check(plan, receiver, param, place) {
            let name = crate::resource::quote(plan.str(plan.param(param).name));
            body.push_str(&format!("{check}(p0,{name});"));
        }
    }
    body.push_str(&census.action_expression(plan, receiver, &own, site));
    format!("routeResult={{receive:p0=>{{{body}}}}};")
}

/// Deliver after the guards settle the router, inside the turn, and undo it with the turn. A receiver
/// lasts while its picker stands directly above its editor.
pub(crate) fn wire(plan: &Plan, runtime: &mut String) -> Result<(), String> {
    if plan.route_results.is_empty() {
        return Ok(());
    }
    runtime.after(
        "/*guard.enforce*/",
        "if(routeResult||routeReceivers.length)routeResults(saved.navigation);",
    )?;
    runtime.before(
        "/*guard.save*/",
        "receivers:(routeResult=null,routeReceivers),",
    )?;
    runtime.before("/*guard.restore*/", "routeReceivers=saved.receivers;")?;
    runtime.push_script(include_str!("route-results.js"));
    Ok(())
}
