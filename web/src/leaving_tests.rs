#[test]
fn only_a_page_with_state_in_an_element_that_leaves_holds_it() {
    let holds = |source: &str| {
        let html = crate::expr_tests::build(source).unwrap();
        html.contains("let gone;")
    };
    let build = |inside: &str, after: &str| {
        let source = format!(
            "component App:\n  state open = true\n  state draft = \"\"\n  action edit(v: string):\n    draft = v\n  action close:\n    open = false\n  view:\n    column:\n      button \"Close\" press=close\n      if open:\n        {inside}\n      text draft\n{after}"
        );
        holds(&source)
    };
    let field = "input value=draft input=edit aria-label=\"Draft\"";
    assert!(build(field, ""));
    assert!(build(
        "column height=40 overflow-y=\"scroll\":\n          text \"Long\"",
        &format!("      {field}\n")
    ));
    assert!(!build("text \"Open\"", ""));
    assert!(!build("text \"Open\"", &format!("      {field}\n")));
    assert!(build(
        "column popover=\"manual\":\n          text \"Tip\"",
        ""
    ));
    assert!(build(
        "select value=draft change=edit aria-label=\"Draft\":\n          option \"One\" value=\"one\"",
        ""
    ));
    // These rows never change.
    let fixed = format!("      for name in [\"a\", \"b\"] key=name:\n        {field}\n");
    assert!(!build("text \"Open\"", &fixed));
    let window = |row: &str, after: &str| {
        let html = crate::expr_tests::build(&format!(
            "component App:\n  state size = 90\n  state draft = \"\"\n  action edit(v: string):\n    draft = v\n  action close:\n    size = 2\n  view:\n    column:\n      button \"Close\" press=close\n      list virtualized=true estimated-item-height=40 display=\"block\" height=120 overflow-y=\"auto\":\n        for i in range(size) key=i:\n          column height=40:\n            {row}\n{after}"
        ))
        .unwrap();
        (
            html.contains("let gone;"),
            html.contains("function patchSlots("),
        )
    };
    let after = format!("      if size > 2:\n        {field}\n");
    assert_eq!(window("text \"Row\"", ""), (false, false));
    assert_eq!(window("text \"Row\"", &after), (true, false));
    assert_eq!(window(field, ""), (true, true));
}

#[test]
fn an_option_that_leaves_a_viewport_page_retires_first() {
    let source = include_str!("../tests/commit-windows/leaving-viewport/app.contract");
    let html = crate::expr_tests::build(source).unwrap();
    assert!(html.contains("localName==='select'){viewportRetire(node);node.remove();}else "));
}

#[test]
fn a_button_in_a_fixed_arm_can_move_with_its_parent() {
    let guarded = |outer: &str| {
        let raw = contract::compile(&format!(
            "component App:\n  state open = true\n  state fixed = true\n  action close:\n    open = false\n  view:\n    column:\n      if {outer}:\n        if fixed:\n          button \"Close\" press=close\n"
        ))
        .unwrap();
        crate::press_keys::held(&crate::plan::Plan::new(&raw), false).is_some()
    };
    assert!(!guarded("fixed"));
    assert!(guarded("open"));
}

/// A leaf update patches one element through a parent that lists only it.
#[test]
fn a_held_patch_claims_only_the_children_its_parent_lists() {
    let html = crate::expr_tests::build(
        "component App:\n  state open = true\n  state draft = \"\"\n  action edit(v: string):\n    draft = v\n  action close:\n    open = false\n  view:\n    column:\n      button \"Close\" press=close\n      if open:\n        input value=draft input=edit aria-label=\"Draft\"\n      text draft\n",
    )
    .unwrap();
    let start = html.find("const old=new Map;").unwrap();
    let claim = &html[start..start + html[start..].find("let cursor=").unwrap()];
    crate::tests::run_js(&format!(
        "const gone=new Map,claim=(parent,rows)=>{{{claim}return old}};
        const child=k=>({{dataset:{{k}}}}),a=child('a'),b=child('b'),again=child('a');
        a.nextElementSibling=b;b.nextElementSibling=again;
        const rows=[{{key:'a'}}];
        if(claim({{children:[a],firstElementChild:a}},rows).get('a')!==a||gone.size)throw Error('left the listed child');
        if(claim({{children:[a,b,again],firstElementChild:a}},rows).get('a')!==a)throw Error('lost the first of two');
        const [first,second]=gone.keys();
        if(first!==b||second!==again||gone.size!==2)throw Error('kept an element without a row');"
    ));
}
