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
    let mut fields = String::new();
    let mut labels = String::new();
    for i in 0..count {
        fields.push_str(&format!("  state value{i} = {i}\n"));
        labels.push_str(&format!("      text value{i}.toString()\n"));
    }
    let source = source
        .replace("component App:\n", &format!("component App:\n{fields}"))
        .replacen("    column:\n", &format!("    column:\n{labels}"), 1);
    crate::expr_tests::build(&source).unwrap()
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
    let local = wide.split_once("function routeLocal(").unwrap().1;
    let local = local.split_once("function routeWrite(").unwrap().0;
    let checks = r#"
const first = '[[5,"a:0"]]', other = '[[5,"a:1"]]', nested = '[[5,"a:0"],[6,"b:0"]]';
const routeDepth=[1],routeLocals=new Map(),routeSeen=new Set();
let parses=0;
const JSON={stringify:globalThis.JSON.stringify,parse(text){parses++;return globalThis.JSON.parse(text)}};
const tricky = JSON.stringify([[5, '"x],[y":0']]);
const owner=routeLocal(0,first,()=>7);
owner.value=8;
if(routeLocal(0,first)!==owner||parses)throw Error('owner redecoded');
if(routeLocal(0,nested)!==owner||routeLocal(0,other,()=>7).value!==7)throw Error('wrong owner');
routeLocal(0,tricky,()=>9);
if(routeLocals.get('[0,'+tricky+']')?.value!==9||routeLocals.size!==3)throw Error('truncated key');
"#;
    crate::tests::run_js(&format!("function routeLocal({local}{checks}"));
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

#[test]
fn a_wide_view_with_only_a_conditional_mutation_needs_no_initializer() {
    let html = publish_with_fields(
        512,
        r#"source keep(id: number) -> number:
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
"#,
    );
    assert!(html.contains("function routeLocal(slot,key){"));
}
