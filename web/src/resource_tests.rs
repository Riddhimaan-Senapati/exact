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

#[test]
fn wide_rows_share_owner_paths_but_not_cells() {
    let source = r#"component App:
  view:
    column:
      for item in [1, 2] key=item:
        Counter()
component Counter:
  state count = 7
  state step = 1
  action increment:
    count = count + step
    step = step + 1
  view:
    button count.toString() press=increment
"#;
    let page = publish_with_fields(510, source);
    let start = page.find("function ownerPath(").unwrap();
    let end = start + page[start..].find("const routeDepth=").unwrap();
    let helper = &page[start..end];
    let start = page.find("function routeLocal(").unwrap();
    let end = start + page[start..].find("function routeWrite(").unwrap();
    let local = &page[start..end];
    assert!(page.contains("finally{paths=p}"));
    crate::tests::run_js(&format!(
        r#"
        let paths={{}},calls=0;
        const parse=JSON.parse;
        JSON.parse=s=>{{calls++;return parse(s)}};
        const routeDepth=[1,2],routeSeen={{}},routeLocals=new Map();
        {helper}
        {local}
        for(const name of ['a', 'b],[', 'a']) {{
          const key=JSON.stringify([[0,name],[1,"child"]]);
          for(const slot of [0,1,0,1]) {{
            const id=JSON.stringify([slot,parse(key).slice(0,routeDepth[slot])]);
            const cell=routeLocal(slot,key,()=>0);
            if(routeLocals.get(id)!==cell||!routeSeen.locals.has(id))throw Error(id);
            cell.value++;
          }}
        }}
        if(calls!==3||routeLocals.size!==4)throw Error(calls);
        routeLocals.clear();
        if(routeLocal(0,'[[0,"a"]]',()=>7).value!==7)throw Error("stale");
        "#
    ));
}
