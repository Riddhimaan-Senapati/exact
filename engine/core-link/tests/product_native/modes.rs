use super::number_tokens::compile;
use exact_plan::code_links::THEME_MODES;

const DESIGN: &str = "axes
  dark-style = black | dim  under scheme=dark
  brand = blue | green

theme
  surface.page = light-dark(#ffffff, #000000)
    when dark-style=dim: light-dark(#ffffff, #15202b)
  surface.bar = light-dark(#ffffff, #000000)
    when dark-style=dim: light-dark(#ffffff, #1e2732)
  surface.plain = light-dark(#ffffff, #000000)
";

const PAIR: &str = "PaintOp::background([4294967295, 255])";

/// The generated arm that reads `value`.
fn arm<'a>(links: &'a str, value: &str) -> &'a str {
    let read = format!("Some({value:?})");
    links.lines().find(|line| line.contains(&read)).unwrap()
}

#[test]
fn a_sliced_colour_has_one_operand_for_each_distinct_value() {
    let source = r#"component App:
  view:
    column background-color="surface.page":
      column background-color="surface.bar" height=1
      column background-color="surface.plain" height=1
      column background-color="light-dark(#ffffff, #000000)" height=1
"#;
    let plan = compile(source, DESIGN);
    for links in [
        exact_core_link::emit(&plan).unwrap(),
        exact_core_link::emit_uikit(&plan, false, false, true, false).unwrap(),
        exact_core_link::emit_appkit(&plan, false, false, true, false).unwrap(),
        exact_core_link::emit_android(&plan).unwrap(),
    ] {
        assert!(links.contains(THEME_MODES));
        for (token, dim) in [
            ("surface.page", 0x15202bff_u32),
            ("surface.bar", 0x1e2732ff),
        ] {
            let arm = arm(&links, token);
            assert_eq!(arm.matches("PaintOp::background").count(), 2, "{arm}");
            assert!(arm.contains(PAIR), "{arm}");
            assert!(arm.contains(&format!("[4294967295, {dim}]")), "{arm}");
        }
        for value in ["surface.plain", "light-dark(#ffffffff, #000000ff)"] {
            let arm = arm(&links, value);
            assert!(arm.contains(PAIR) && !arm.contains("modes::"), "{arm}");
        }
    }
    let fixed = compile(
        &source.replace("surface.page", "surface.plain"),
        "theme\n  surface.plain = light-dark(#ffffff, #000000)\n  surface.bar = #112233\n",
    );
    let links = exact_core_link::emit(&fixed).unwrap();
    assert!(!links.contains(THEME_MODES) && !links.contains("modes::"));
}

#[test]
fn an_android_caret_has_the_colour_of_each_mode() {
    let source =
        "component App:\n  view:\n    input aria-label=\"Name\" caret-color=\"surface.bar\"\n";
    let links = exact_core_link::emit_android(&compile(source, DESIGN)).unwrap();
    let arm = arm(&links, "surface.bar");
    for dark in [0x000000ff_u32, 0x1e2732ff] {
        let caret = format!("caret_color(Some([4294967295, {dark}]))");
        assert!(arm.contains(&caret), "{arm}");
    }
}

/// An editor compiles these colours into a table that has one pair for each.
#[test]
fn a_decoration_refuses_a_colour_that_a_mode_changes() {
    let source = r#"decoration mention color="surface.bar"
component App:
  state note = ""
  action edit(value: string):
    note = value
  view:
    textarea aria-label="Note" value=note input=edit decorations=TextDecorations(value=note, spans=[TextDecorationSpan(name="mention", start=0, end=1)])
"#;
    let check = |source: &str| exact_core_link::check_uikit_decorations(&compile(source, DESIGN));
    let error = check(source).unwrap_err();
    assert!(error.contains("`surface.bar`"), "{error}");
    check(&source.replace("surface.bar", "surface.plain")).unwrap();
}
