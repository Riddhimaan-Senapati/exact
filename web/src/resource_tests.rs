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

#[test]
fn a_wide_view_initializes_a_row_without_reading_the_whole_session() {
    let mut fields = String::new();
    let mut labels = String::new();
    for i in 0..512 {
        fields.push_str(&format!("  state value{i} = {i}\n"));
        labels.push_str(&format!("      text value{i}.toString()\n"));
    }
    let source = format!(
        r#"component App:
{fields}  view:
    column:
{labels}      for item in [1, 2] key=item:
        Counter()
component Counter:
  state count = 7
  action increment:
    count = count + 1
  view:
    button count.toString() press=increment
"#,
    );
    let manifest = r#"{"name":"Rows","app":{"id":"test.rows","name":"Rows"}}"#;
    let (dir, built) = crate::tests::build_app(manifest, &source, false);
    assert_eq!(built.exit_code, 0, "{:?}", built.findings);
    let html = std::fs::read_to_string(dir.path().join("out/index.html")).unwrap();
    assert!(html.contains("routeLocal(512,k,()=>s512)"));
    assert!(html.contains("init?init():read()[slot]"));
}
