use super::*;
use exact_core_engine::CoreEngine;
use exact_scene::Label;

pub(super) fn open(source: &str) -> (CoreEngine, Snapshot, u32) {
    let plan = contract::compile(source).unwrap();
    let mut engine = CoreEngine::new(plan, 1, host(VIEWPORT)).unwrap();
    engine.set_native_button_sizing(true);
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    let select = scene.item(scene.tables().roots[0]).unwrap().children[0];
    (engine, scene, select)
}

fn options(scene: &Snapshot, id: u32) -> Vec<(&str, &str)> {
    scene
        .item(id)
        .unwrap()
        .children
        .iter()
        .map(|&child| {
            (
                scene.row::<Text>(child).unwrap().1.as_str(),
                scene.row::<Label>(child).unwrap().1.as_str(),
            )
        })
        .collect()
}

fn press(engine: &mut CoreEngine, scene: &mut Snapshot) {
    let node = scene.item(scene.tables().roots[0]).unwrap().children[1];
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    present(engine, scene);
}

#[test]
fn keyed_options_follow_values_and_order() {
    let (mut engine, mut scene, select) = open(
        r#"type Plan = { id: string, name: string }
component App:
  state plan = "team"
  state plans = [Plan(id="free", name="Free"), Plan(id="team", name="Team"), Plan(id="old", name="Old")]
  action replace:
    plans = [Plan(id="team", name="New team"), Plan(id="free", name="Free"), Plan(id="pro", name="Pro")]
  action pick(v: string):
    plan = v
  view:
    column:
      select value=plan change=pick aria-label="Plan":
        for p in plans key=p.id:
          option p.name value=p.id
      button "Replace" press=replace
"#,
    );
    assert_eq!(
        options(&scene, select),
        [("Free", "free"), ("Team", "team"), ("Old", "old")]
    );
    let first = scene.item(select).unwrap().children.clone();
    press(&mut engine, &mut scene);
    assert_eq!(
        options(&scene, select),
        [("New team", "team"), ("Free", "free"), ("Pro", "pro")]
    );
    assert_eq!(
        scene.item(select).unwrap().children[..2],
        [first[1], first[0]]
    );
    assert_eq!(
        engine.post(Event::Text {
            node: select,
            text: "pro".into()
        }),
        Verdict::Queued
    );
    assert_eq!(engine.run(), Verdict::Accepted);
    present(&mut engine, &mut scene);
    assert_eq!(scene.row::<Text>(select).unwrap().1, "pro");
}

#[test]
fn resource_options_arrive_after_the_bound_value() {
    let (mut engine, mut scene, select) = open(
        r#"type Plan = { id: string, name: string }
source load() -> Plan[]?:
  url "https://example.org/plans"
component App:
  state plan = "long-unmatched-plan-id"
  resource plans = load() as shape Plan[]?
  view:
    column:
      select bind=plan align-self="flex-start" aria-label="Plan":
        match plans:
          some(rows):
            for p in rows key=p.id:
              option p.name value=p.id
          none:
            option "Loading" value=""
"#,
    );
    assert_eq!(options(&scene, select), [("Loading", "")]);
    #[cfg(all(exact_select_control, not(exact_host_appkit)))]
    assert_eq!(scene.item(select).unwrap().node.width, 7. * 8. + MENU_PAD);
    let work = engine.take_work();
    let reply = exact_engine_api::Reply::Response {
        status: 200,
        headers: vec![],
        body: br#"[{"id":"long-unmatched-plan-id","name":"Team"}]"#.to_vec(),
    };
    assert_eq!(
        engine.deliver(&work[0].capability, reply),
        Verdict::Accepted
    );
    present(&mut engine, &mut scene);
    assert_eq!(
        options(&scene, select),
        [("Team", "long-unmatched-plan-id")]
    );
    assert_eq!(
        scene.row::<Text>(select).unwrap().1,
        "long-unmatched-plan-id"
    );
    #[cfg(all(exact_select_control, not(exact_host_appkit)))]
    assert_eq!(scene.item(select).unwrap().node.width, 4. * 8. + MENU_PAD);
}

#[test]
fn conditional_option_between_fixed_choices() {
    let (mut engine, mut scene, select) = open(
        r#"component App:
  state plan = ""
  state showBusiness = false
  action toggle:
    showBusiness = !showBusiness
  view:
    column:
      select bind=plan aria-label="Plan":
        option "Free" value="free"
        if showBusiness:
          option "Business" value="business"
        option "Team" value="team"
      button "Toggle" press=toggle
"#,
    );
    assert_eq!(scene.row::<Text>(select).unwrap().1, "");
    let fixed = [("Free", "free"), ("Team", "team")];
    assert_eq!(options(&scene, select), fixed);
    press(&mut engine, &mut scene);
    assert_eq!(
        options(&scene, select),
        [fixed[0], ("Business", "business"), fixed[1]]
    );
    press(&mut engine, &mut scene);
    assert_eq!(options(&scene, select), fixed);
}

#[test]
fn an_accessible_name_leaves_the_value_of_an_option() {
    let (_, scene, select) = open(
        r#"component App:
  view:
    column:
      select value="ca" aria-label="State":
        option "CA" value="ca" aria-label="California"
        option "NY" aria-label="New York"
"#,
    );
    let expected = [("CA", "ca\0California"), ("NY", "NY\0New York")];
    assert_eq!(options(&scene, select), expected);
}

/// The control is as wide as its widest title. UIKit shows the value of an option without a text.
#[cfg(exact_select_control)]
#[test]
fn a_select_measures_the_titles_in_its_groups() {
    let (_, scene, select) = open(
        r#"component App:
  state name = ""
  view:
    column:
      select value="basic" align-self="flex-start" aria-label="Type":
        optgroup label="Installed":
          option value="basic":
            text "Basic"
            text "A line that only the menu shows"
          option name value="unnamed"
"#,
    );
    let shown = if cfg!(exact_host_appkit) {
        "Basic"
    } else {
        "unnamed"
    };
    let width = shown.len() as f32 * 8. + MENU_PAD;
    assert_eq!(scene.item(select).unwrap().node.width, width);
}

#[test]
fn matched_options_in_a_component_slot() {
    let (mut engine, mut scene, select) = open(
        r#"component App:
  state paid = some("Team")
  action reset:
    paid = none
  view:
    column:
      Picker():
        match paid:
          some(name):
            Choice(name=name)
          none:
            option "Free" value="free"
      button "Reset" press=reset
component Picker:
  slot
  view:
    select aria-label="Plan":
      children
component Choice:
  props:
    name: string
  view:
    option name value="team"
"#,
    );
    assert_eq!(options(&scene, select), [("Team", "team")]);
    press(&mut engine, &mut scene);
    assert_eq!(options(&scene, select), [("Free", "free")]);
}

#[cfg(exact_select_control)]
#[test]
fn native_popup_keeps_room_for_the_indicator_when_text_grows() {
    let (mut engine, mut scene, _) = open(
        r#"component App:
  view:
    column:
      select font-size="1rem" align-self="flex-start" min-height=44 aria-label="Size":
        option "Alpha" value="a"
      select font-size=17 align-self="flex-start" aria-label="Caption":
        option "Alpha" value="a"
      select font-size=64 align-self="flex-start" aria-label="Large":
        option "عربي" value="a"
      select font-size="1rem" width=164 height=40 aria-label="Fixed":
        option "Tall" value="t"
"#,
    );
    let initial = [80., 44., 82.5, 168.];
    for (step, (font, expected)) in [
        (16., initial),
        (52., [186., 52., 88.5 + 22. / 64., 188.]),
        (53., [189.5, 53., 89.5, 188. + 42. / 64.]),
        (16., initial),
    ]
    .into_iter()
    .enumerate()
    {
        if step != 0 {
            assert_eq!(
                engine.resize(Viewport { font, ..VIEWPORT }),
                Verdict::Accepted
            );
            present(&mut engine, &mut scene);
        }
        let ids = &scene.item(scene.tables().roots[0]).unwrap().children;
        let [auto, small, large, fixed] = [0, 1, 2, 3].map(|i| scene.item(ids[i]).unwrap().node);
        let mac = [88., 44., 88., 80.];
        assert_eq!(
            [auto.width, auto.height, small.width, large.width],
            if cfg!(exact_host_appkit) {
                mac
            } else {
                expected
            }
        );
        assert_eq!((fixed.width, fixed.height), (164., 40.));
    }
}
