use exact_kernel_style::generated::NodeType;
use exact_plan::Plan;
use serde_json::Value;
use std::path::Path;

/// Shared by Android check and APK staging. Only the standalone hybrid Activity
/// opens URLs and the share sheet. A selected plan can have zero additional grants.
pub fn android_open_url(
    plan: &Plan,
    app: &Path,
    origin: bool,
) -> Result<Option<Vec<String>>, (&'static str, String)> {
    if exact_core_plan::any_command(plan, |name, n| name == "openURL" && n == 2) {
        let reason = "Android cannot report whether openURL(url, id) opened. Call openURL(url).";
        return Err(("command.openURL.reply", reason.into()));
    }
    let opens = exact_core_plan::open_url_required(plan);
    if !opens && !exact_core_plan::share_required(plan) {
        return Ok(None);
    }
    let key = ["command.share", "command.openURL"][usize::from(opens)];
    let refuse = |reason: &str| (key, reason.to_owned());
    let manifest = super::native::app_manifest(&app.join("app.json")).map_err(|e| (key, e))?;
    let canvas = NodeType::Canvas as u8;
    let worlds = manifest["worlds"]
        .as_object()
        .is_some_and(|w| !w.is_empty());
    if origin || worlds || plan.nodes.iter().any(|node| node.node_type == canvas) {
        let reason = "openURL and share require the standalone Android hybrid host.";
        return Err(refuse(reason));
    }
    let schemes = manifest.pointer("/open_url/schemes").filter(|_| opens);
    let Some(schemes) = schemes else {
        return Ok(Some(Vec::new()));
    };
    let grant = |value: &Value| {
        let scheme = value.as_str()?;
        let mut bytes = scheme.bytes();
        let valid = bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
            && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        valid.then(|| scheme.to_ascii_lowercase())
    };
    let invalid = || refuse("Declare open_url.schemes as an array of URL schemes in app.json.");
    let schemes = schemes.as_array().ok_or_else(invalid)?;
    let grants = schemes.iter().map(grant).collect::<Option<Vec<_>>>();
    Ok(Some(grants.ok_or_else(invalid)?))
}

/// Lowering supplies None for an omitted fourth argument. With HTML, the
/// fifth argument can be a whole expression, so inspect the call's stack.
pub fn android_share_pictures(plan: &Plan) -> bool {
    use exact_plan::bytecode::{
        instructions_of,
        stack::{Input, StackTypes},
    };
    use exact_plan::{Opcode as Op, StrId, TypeKind};

    if !exact_core_plan::share_required(plan) {
        return false;
    }
    plan.actions.iter().any(|action| {
        let code = plan.code_at(action.body);
        let share = |op: exact_plan::bytecode::Instruction| {
            op.op == Op::Command && plan.str(StrId(op.args[0] as u32)) == "share"
        };
        let mut last = None;
        let mut html = 0;
        for op in instructions_of(plan.code_at(action.body)).flatten() {
            if share(op) {
                if op.args[1] == 5 {
                    html += 1;
                } else if last != Some(Op::None) {
                    return true;
                }
            }
            last = Some(op.op);
        }
        if html == 0 {
            return false;
        }
        let mut omitted = 0;
        StackTypes::<0>::default().trace(
            plan,
            &code,
            |op| {
                let id = op.args[0] as usize;
                Some(Input::Declared(match op.op {
                    Op::LoadSlot => plan.slots.get(id)?.ty,
                    Op::LoadDerive => plan.derives.get(id)?.ty,
                    Op::LoadResource => plan.resources.get(id)?.ty,
                    Op::LoadParam => plan.param(action.params.iter().nth(id)?).ty,
                    _ => return None,
                }))
            },
            |op, stack| {
                if share(op) && op.args[1] == 5 && matches!(stack, [.., (TypeKind::Option, _), _]) {
                    omitted += 1;
                }
            },
        );
        omitted != html
    })
}
