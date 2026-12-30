mod sources_tests {
    use crate as exact_static_web;
    include!("../tests/sources.rs");
}

mod requests_tests {
    use crate as exact_static_web;
    include!("../tests/sources-requests.rs");
}

mod status_tests {
    use crate as exact_static_web;
    include!("../tests/sources-status.rs");
}

mod item_tests {
    use crate as exact_static_web;
    include!("../tests/source_state.rs");
}

#[test]
fn empty_dynamic_binding_skips_cache_and_work_counter() {
    let compiled =
        contract::compile("component App:\n  state label = \"a\"\n  view:\n    text label\n")
            .unwrap();
    let plan = super::Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    let mut census = crate::census::Census::default();
    census.development = true;
    let value = crate::bindings::value(
        &plan,
        plan.bindings.iter().next().unwrap().expr,
        &super::Scope::default(),
        exact_plan::BindingsId(0),
        String::new(),
        &mut census,
    )
    .unwrap();
    assert_eq!(value, "");
}

#[test]
fn empty_conditional_arms_leave_no_rows() {
    use super::*;
    let compiled = contract::compile("component App:\n  view:\n    text \"a\"\n").unwrap();
    let plan = Plan::new(&compiled);
    let scope = Scope::default();
    let mut census = Census::default();
    census.development = true;
    for kind in [exact_plan::RegionKind::When, exact_plan::RegionKind::Match] {
        let row = view_arms::emit(
            &plan,
            &mut census,
            &scope,
            0,
            kind,
            "subject",
            |_| unreachable!(),
            "v",
            None,
            &[(Some("[]".into()), scope.clone()), (None, scope.clone())],
            None,
        )
        .unwrap();
        let view = View {
            plan: &plan,
            parent: None,
            arm: None,
            scope: &scope,
            split: false,
        };
        assert_eq!(
            finish(view, &mut census, vec![(0, row)], false).unwrap(),
            "[]"
        );
    }
}

fn publish_with_fields(count: usize, source: &str) -> String {
    publish_in("App", count, source)
}

fn publish_in(component: &str, count: usize, source: &str) -> String {
    let mut fields = String::new();
    let mut labels = String::new();
    for i in 0..count {
        fields.push_str(&format!("  state value{i} = {i}\n"));
        labels.push_str(&format!("      text value{i}.toString()\n"));
    }
    let header = format!("component {component}:\n");
    let (before, body) = source.split_once(&header).unwrap();
    let body = body.replacen("    column:\n", &format!("    column:\n{labels}"), 1);
    crate::expr_tests::build(&format!("{before}{header}{fields}{body}")).unwrap()
}

#[test]
fn a_wide_view_initializes_a_row_without_reading_the_whole_session() {
    let source = r#"component App:
  view:
    column:
      for item in [1, 2] key=item:
        Counter()
component Counter:
  state count = 7
  action increment:
    count = count + 1
  view:
    button count.toString() press=increment
"#;
    // The row's own field counts towards the 512 reached slots.
    let wide = publish_with_fields(511, source);
    assert!(wide.contains("routeLocal(511,k,()=>s511)"));
    assert!(wide.contains("init?init():read()[slot]"));
    let narrow = publish_with_fields(510, source);
    assert!(narrow.contains("function routeLocal(slot,key){"));
}

#[test]
fn a_wide_view_with_only_root_fields_needs_no_local_runtime() {
    let html = publish_with_fields(
        512,
        r#"component App:
  action increment:
    value0 = value0 + 1
  view:
    column:
      for item in [1, 2] key=item:
        button `${item}:${value0}` press=increment
"#,
    );
    assert!(html.contains("scopeNew()"));
    assert!(!html.contains("function routeLocal("));
}

const EDITOR: &str = r#"source keep(id: number) -> number:
  method "POST"
  url "https://example.test/keep/{id}"
component App:
  state open = false
  action toggle:
    open = !open
  view:
    column:
      button "Show" press=toggle
      if open:
        Editor()
component Editor:
  mutation saved as shape number
  action save:
    send saved = keep(1)
  view:
    column:
      button "Send" press=save
      text `${pending(saved)}`
"#;

#[test]
fn a_wide_view_with_only_a_conditional_mutation_needs_no_initializer() {
    let html = publish_with_fields(512, EDITOR);
    assert!(html.contains("function routeLocal(slot,key){"));
}

#[test]
fn a_wide_restore_keeps_the_root_and_the_reply_among_row_defaults() {
    let html = publish_in("Editor", 512, EDITOR);
    let (_, readers) = html.split_once("const read=()=>[").unwrap();
    let (names, rest) = readers.split_once("],restore=v=>{").unwrap();
    let (restore, _) = rest.split_once(",writes=[").unwrap();
    assert_eq!(names.split(',').count(), 514);
    crate::tests::run_js(&format!(
        "let {names};
         const read=()=>[{names}],restore=v=>{{{restore};
         s0=true;
         s513=17;
         const saved=read();
         for(let i=1;i<513;i++)
             Object.defineProperty(saved,i,{{get(){{throw Error('restoring a row default')}}}});
         s0=false;
         s513=null;
         restore(saved);
         if(!s0||s513!==17)throw Error('lost state on refusal');"
    ));
}
