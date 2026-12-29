use super::*;
#[test]
fn seeded_interval_hook_refuses_missing_and_duplicate_firing() {
    let source = include_str!("clock.js");
    let anchor = "t.at=Infinity;turn(t.f);";
    assert!(interval(source).is_ok());
    for replacement in [String::new(), anchor.repeat(2)] {
        assert!(interval(&source.replace(anchor, &replacement)).is_err());
    }
}
#[test]
fn seeded_clock_hooks_refuse_missing_and_duplicate_anchors() {
    let plan = contract::compile_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .find(|p| p.join("apps/web-fixture/clock/app.contract").is_file())
            .expect("the repository's clock fixture")
            .join("apps/web-fixture/clock/app.contract")
            .as_path(),
    )
    .unwrap();
    let plan = crate::plan::Plan::new(&plan);
    let runtime = include_str!("mutation.js");
    assert!(wire(&plan, runtime.into(), true, false, false).is_ok());
    for &anchor in if plan.facts.cold_region.is_some() {
        &HOOKS[1..]
    } else {
        &HOOKS[..]
    } {
        for changed in [
            runtime.replace(anchor, ""),
            runtime.replace(anchor, &anchor.repeat(2)),
        ] {
            let error = wire(&plan, changed, true, false, false).unwrap_err();
            assert!(error.contains(anchor), "{error}");
            assert!(error.contains("exactly one"), "{error}");
        }
    }
}

#[test]
fn repeated_tasks_share_an_action_but_keep_their_clock_and_deadline() {
    let compiled = contract::compile(
        r#"component App:
  state at = 0
  action stamp:
    at = performanceNow()
  task soon mount:
    after(50, stamp)
  task late mount:
    after(150, stamp)
  task animate mount:
    every(frame, stamp)
  view:
    text at.toString()
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let hooks =
        "function arm(){/*clock.prepare*//*clock.release*/}function close(){/*clock.retire*/}";
    let runtime = wire(&plan, hooks.into(), false, false, false).unwrap();
    crate::tests::run_js(&format!(
        r#"
const document={{addEventListener(){{}}}},r={{isConnected:true}},hidden=false;
let now=10;
globalThis.exactClock={{now:()=>now,set(){{}},clear(){{}}}};
function requestAnimationFrame(){{return 1}}
{runtime}
arm();
if(T[0].f!==T[1].f)throw Error("duplicate action");
if(T[0].at!==60 || T[1].at!==160)throw Error("deadline");
const stamps=[],write=(_,v)=>stamps.push(v),finite=v=>v;
now=60;
T[0].f();
frameNow=80;
now=160;
T[1].f();
T[2].f();
if(stamps.join()!=='50,150,70')throw Error(stamps.join());
"#
    ));
}
