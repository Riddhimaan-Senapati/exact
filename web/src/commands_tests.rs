use super::*;
#[test]
fn seeded_module_commands_need_one_turn_and_keep_the_retry_argument() {
    let turn = "function turn(body,retry){return retry;}";
    assert_eq!(
        module_turn(turn).unwrap(),
        "function commitBrowserTurn(body,retry){return retry;}"
    );
    assert!(module_turn("").is_err());
    assert!(module_turn(&turn.repeat(2)).is_err());
}

#[test]
fn seeded_dialog_command_hooks_refuse_missing_and_duplicate_anchors() {
    let plan=contract::compile("component App\n  action reveal\n    showModal(\"confirm\")\n  view\n    button press=reveal\n      text \"Reveal\"\n").unwrap();
    let plan = crate::plan::Plan::new(&plan);
    let runtime = include_str!("mutation.js");
    let template = turn_template(&plan, runtime, true).unwrap();
    let wired = wire(&plan, template, false, true, false, false).unwrap();
    assert!(wired.contains("queueMicrotask(()=>complete(capability,reply))"));
    assert!(wired.contains("queueMicrotask(()=>deliver(capability,reply))"));
    assert!(wired.contains("queueMicrotask(land)"));
    let turn_body = &wired[wired.find("function turn(body)").expect("turn body")..];
    let close_pos = turn_body
        .find("closeDialogs(_d)")
        .expect("closeDialogs hook");
    let put_back_pos = turn_body.find("putBack(saved)").expect("putBack call");
    let restore_pos = turn_body
        .find("restoreDialogs(_df,_po)")
        .expect("restoreDialogs hook");
    let busy_clear_pos = turn_body[restore_pos..]
        .find("dialogBusy=0")
        .map(|o| restore_pos + o)
        .expect("dialogBusy clear after restoreDialogs");
    assert!(
        close_pos < put_back_pos && put_back_pos < restore_pos && restore_pos < busy_clear_pos,
        "closeDialogs must run before DOM rollback and restoreDialogs after DOM rollback before clearing dialogBusy"
    );
    for (from, _) in TRANSACTION {
        for changed in [
            runtime.replace(from, ""),
            runtime.replace(from, &from.repeat(2)),
        ] {
            assert!(turn_template(&plan, &changed, true)
                .unwrap_err()
                .contains(from));
        }
    }
}
#[test]
fn dialog_command_helper_stays_under_its_byte_row() {
    fn compressed(source: &str) -> usize {
        let mut output = Vec::new();
        {
            let mut w = brotli::CompressorWriter::new(&mut output, 4096, 11, 22);
            std::io::Write::write_all(&mut w, source.as_bytes()).unwrap();
        }
        output.len()
    }
    let limits: toml::Value = crate::recorded::ratchets();
    let accepts = |source: &str| {
        source.len() <= limits["browser_commands"]["raw"].as_integer().unwrap() as usize
            && compressed(source)
                <= limits["browser_commands"]["brotli"].as_integer().unwrap() as usize
    };
    // The helper with its popover stack is the largest a page ships.
    let helper = stack(&HELPER, true);
    println!(
        "browser command helper: raw={} Brotli={}",
        helper.len(),
        compressed(&helper)
    );
    assert!(accepts(&helper));
    let seed = format!(
        "{helper}{}",
        "x".repeat(
            limits["browser_commands"]["raw"].as_integer().unwrap() as usize + 1 - helper.len()
        )
    );
    assert!(!accepts(&seed));
}
mod acceptance {
    use crate as exact_static_web;
    include!("../tests/dialog_commands.rs");
    include!("../tests/modal_derive.rs");
}

#[test]
fn a_key_miss_skips_the_turn_only_when_nothing_else_runs() {
    let source = r#"component App:
  state count = 0
  action dismiss(key: string, event: KeyboardEvent):
    if event.code == "Escape" && !event.isComposing && !event.repeat:
      preventDefault()
      count = count + 1
  action confirm(key: string):
    if key == "Enter":
      count = count + 10
  action step(key: string):
    if key == "ArrowUp":
      count = count + 1
    else:
      count = count - 1
  action reset(key: string):
    if key == "Home" || key == "End":
      count = 0
  view:
    column keycapture=dismiss:
      input keydown=confirm aria-label="Find"
      input keydown=step aria-label="Step"
      input keydown=reset aria-label="Reset"
      text `${count}`
"#;
    let (app, result) =
        crate::tests::build_app(include_str!("../../apps/hello/app.json"), source, false);
    assert_eq!(result.exit_code, 0, "{:?}", result.findings);
    let page = std::fs::read_to_string(app.path().join("out/index.html")).unwrap();
    assert!(page.contains(r#"if(e.code!=="Escape")return;turn("#));
    assert!(page.contains(r#"e.stopPropagation();if(e.key!=="Enter")return;turn("#));
    assert_eq!(page.matches("if(e.key!==").count(), 1);
}
