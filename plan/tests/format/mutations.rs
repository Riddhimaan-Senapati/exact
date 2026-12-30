use super::*;
use exact_plan::{ArgsRange, ComponentUsesRow, DerivesRange};

#[test]
fn mutations_require_status_slots_for_repeated_owners_and_an_option_of_their_result_type() {
    let mut b = PlanBuilder::new(0xdead_beef, 0x1234);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let optional_number = b.option(number);
    let none = b.constant(&Value::NONE);
    let slot = b.slot("result", optional_number, none);
    let unit = b.constant(&Value::Unit);
    let (_, each) = b.region(RegionKind::Each, None, None, 0, unit, unit, 1);
    let (_, optional) = b.region(RegionKind::Match, None, None, 0, unit, unit, 2);
    let (_, condition) = b.region(RegionKind::When, None, None, 0, unit, unit, 2);
    let (inner, nested) = b.region(RegionKind::When, None, Some(condition[0]), 0, unit, unit, 2);
    let (_, body) = b.region(RegionKind::When, None, None, 0, unit, unit, 2);
    let (_, fill) = b.region(RegionKind::When, None, None, 0, unit, unit, 2);
    let def = b.component_def("Editor", body[0], DerivesRange { start: 0, len: 0 });
    let caller = b.component_use(
        ComponentUsesRow {
            def,
            parent: None,
            arm: Some(each[0]),
            order: 0,
            args: ArgsRange { start: 0, len: 0 },
        },
        &[],
    );
    b.component_use_frame(caller, &[], Some(fill[0]));
    b.mutation("save", slot, number);
    let valid = b.finish().unwrap();

    let assert_refused = |plan: Plan, error: PlanError| {
        assert_eq!(plan.validate(), Err(error.clone()));
        assert_eq!(
            PlanBuilder::from_plan(plan.clone()).finish(),
            Err(error.clone()),
            "the builder gate must enforce the semantic relation"
        );
        assert_eq!(
            Plan::decode(&plan.encode()),
            Err(error),
            "the decoder gate must enforce the semantic relation"
        );
    };

    let mut wrong_inner = valid.clone();
    wrong_inner.mutations[0].ty = string;
    assert_refused(
        wrong_inner,
        PlanError::MutationSlotType {
            mutation: 0,
            slot: 0,
        },
    );

    let mut non_option = valid.clone();
    non_option.slots[0].ty = number;
    assert_refused(
        non_option,
        PlanError::MutationSlotType {
            mutation: 0,
            slot: 0,
        },
    );

    let mut plan = valid;
    plan.slots[0].owner = Some(nested[0]);
    assert_eq!(Plan::decode(&plan.encode()).unwrap(), plan);
    let owned = PlanError::MutationSlotOwned {
        mutation: 0,
        slot: 0,
    };
    plan.regions[inner.0 as usize].arm = Some(optional[0]);
    assert_eq!(Plan::decode(&plan.encode()).unwrap(), plan);
    for owner in [each[0], nested[0], body[0], fill[0]] {
        plan.regions[inner.0 as usize].arm = Some(owner);
        assert_refused(plan.clone(), owned.clone());
        plan.slots[0].owner = Some(owner);
        assert_refused(plan.clone(), owned.clone());
        plan.slots[0].owner = Some(nested[0]);
    }
}

#[cfg(exact_send_keys)]
#[test]
fn a_key_and_its_send_are_one_jump_target() {
    use exact_plan::MutationMode;
    use Opcode::{Jump, Return, Send, SendKey};

    let mut b = PlanBuilder::new(0, 1);
    let number = b.primitive(TypeKind::Number);
    let reply = b.option(number);
    let none = b.constant(&Value::NONE);
    let slot = b.slot("reply", reply, none);
    let save = b.mutation("save", slot, number);
    b.set_mutation_mode(save, MutationMode::Parallel);
    b.send_key(save, number);
    let mut plan = b.finish().unwrap();

    let mut code = [0; 22];
    code[0] = Jump as u8;
    code[1] = 5;
    code[5] = SendKey as u8;
    code[10] = Send as u8;
    code[21] = Return as u8;
    let mut check = |bytes: &[u8]| {
        let offset = plan.code.len() as u32;
        plan.code.to_mut().extend_from_slice(bytes);
        plan.check_code(Code {
            offset,
            len: bytes.len() as u32,
        })
    };
    assert_eq!(check(&code), Ok(()));
    code[1] = 10;
    assert_eq!(check(&code), Err(CodeError::BadJump { pc: 0, target: 10 }));
    assert_eq!(check(&code[..10]), Err(CodeError::NoReturn));
    assert_eq!(check(&code[..16]), Err(CodeError::Truncated { pc: 10 }));
}
