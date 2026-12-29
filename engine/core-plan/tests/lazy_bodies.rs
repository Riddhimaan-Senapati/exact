//! Boot checks unused bodies. Each press evaluates the cached code against the current state.
use exact_plan::{EventKind, Plan, SlotsId, Value};

const SOURCE: &str = r#"component App
  state count = 0
  action add(n: number)
    count = count + n
  action never()
    count = 100
  view
    column
      button press=add(count + 2) testId="go"
        text "go"
"#;

fn boot(p: &Plan) -> Result<exact_core_plan::Session, String> {
    exact_core_link::boot(p, 1, Default::default(), exact_core_plan::StyleColumn::Web)
}

/// Replace one body with a backward jump that format admission must reject.
fn malformed(mut p: Plan, code: impl FnOnce(&mut Plan) -> &mut exact_plan::Code) -> Plan {
    let offset = p.code.len() as u32;
    use exact_plan::Opcode::{Jump, Return, Unit};
    p.code
        .to_mut()
        .extend([Unit as u8, Jump as u8, 0, 0, 0, 0, Return as u8]);
    *code(&mut p) = exact_plan::Code { offset, len: 7 };
    p
}

#[test]
fn a_malformed_action_or_argument_that_never_runs_still_refuses_boot() {
    let plan = contract::compile(SOURCE).unwrap();
    assert!(boot(&plan).is_ok());
    let never = plan
        .actions
        .iter()
        .position(|a| plan.str(a.name) == "never")
        .unwrap();
    let p = malformed(plan.clone(), |p| &mut p.actions[never].body);
    assert!(boot(&p).err().unwrap().contains("BadJump"));
    let p = malformed(plan, |p| &mut p.args[0].expr);
    assert!(boot(&p).err().unwrap().contains("BadJump"));
}

#[test]
fn a_cached_argument_reads_the_current_slot_on_every_press() {
    let plan = contract::compile(SOURCE).unwrap();
    let mut s = boot(&plan).unwrap();
    let go = s.target("go").unwrap();
    for expected in [2., 6., 14.] {
        s.dispatch(go, EventKind::Press, None).unwrap();
        assert_eq!(s.slot(SlotsId(0)), Some(&Value::Number(expected)));
    }
}

#[test]
fn alternating_large_actions_lower_once_and_read_the_current_state() {
    use exact_plan::{ActionsId, Opcode};
    use std::cell::Cell;

    let mut plan = contract::compile(SOURCE).unwrap();
    const PADDING: u32 = 64 * 1024;
    for action in &mut plan.actions {
        let code = plan.code.to_mut();
        let start = action.body.offset as usize;
        let offset = code.len();
        for _ in 0..PADDING / 2 {
            code.extend([Opcode::Unit as u8, Opcode::Pop as u8]);
        }
        code.extend_from_within(start..start + action.body.len as usize);
        action.body.offset = offset as u32;
        action.body.len += PADDING;
    }
    thread_local!(static LOWERS: Cell<usize> = const { Cell::new(0) });
    let mut links = exact_core_link::dynamic(exact_core_plan::StyleColumn::Web);
    links.body.lower = |wire| {
        if wire.len() > 4096 {
            LOWERS.set(LOWERS.get() + 1);
        }
        exact_core_eval::lower(wire)
    };
    let mut session =
        exact_core_plan::boot_selected(&plan, 1, Default::default(), "/", 0., links).unwrap();
    let go = session.target("go").unwrap();
    LOWERS.set(0);
    for expected in [2., 202., 202.] {
        session.dispatch(go, EventKind::Press, None).unwrap();
        assert_eq!(session.slot(SlotsId(0)), Some(&Value::Number(expected)));
        session.action(ActionsId(1), &[]).unwrap();
        assert_eq!(session.slot(SlotsId(0)), Some(&Value::Number(100.)));
    }
    assert_eq!(LOWERS.get(), 2);
}
