use super::*;

#[test]
fn a_jump_reaches_the_final_row_after_the_native_range_shrinks() {
    use exact_scene::Phase::Changed;
    let source = VIRTUAL_LIST.replace("height=40\n", "height=(i == 73 ? 20 : 40)\n");
    let (mut engine, list) = boot_report(&source);
    for at in ["0/3000", "2990/3000"] {
        assert_eq!(report(&mut engine, list, at, Changed), Verdict::Accepted);
    }
    let window = engine.probe_window_position(list.node).unwrap();
    assert_eq!((window.offset, window.maximum), (2980., 2980.));
}

#[test]
fn an_absolute_scroll_keeps_the_clip_when_new_rows_are_shorter() {
    let source = VIRTUAL_LIST.replace("height=40\n", "height=(i == 73 ? 20 : 40)\n");
    let (mut engine, node) = boot(&source);
    scroll_and_take(&mut engine, node, ScrollMotion::Offset(2990.));
    let window = engine.probe_window_position(node).unwrap();
    assert_eq!((window.offset, window.maximum), (2980., 2980.));
}
