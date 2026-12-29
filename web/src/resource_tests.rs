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
fn a_nested_branch_returns_its_rows_without_copying_them() {
    let source = r#"component App:
  state visible = true
  action toggle:
    visible = !visible
  view:
    column:
      if visible:
        if visible:
          text "One"
          text "Two"
      button "Toggle" press=toggle
"#;
    let compiled = contract::compile(source).unwrap();
    let plan = super::Plan::new(&compiled);
    plan.facts.flat_view.set(true);
    let mut census = super::Census::default();
    let view = super::children(&plan, None, None, &mut census).unwrap();
    let arms = census.view_functions.take();
    assert!(!arms.contains("return [..."), "{arms}");
    crate::tests::run_js(&format!(
        r#"{arms}
let s0;
function rows(visible) {{
    const k='';
    s0=visible;
    return ({view})[0].children.map(row=>row.text??row.children[0].text).join('/');
}}
if(rows(true)!=='One/Two/Toggle'||rows(false)!=='Toggle') throw Error('order');"#
    ));
}
