use super::*;
use exact_plan::Opcode;

#[test]
fn commands_and_shortcuts_are_found_in_small_and_large_pools() {
    // A pool with more strings than bytes of code is not searched for a command.
    for large in [false, true] {
        let plan = |command: &str, keys: &str| {
            let mut plan = contract::compile(&format!(
                r#"component App:
  state keys = "Mod+H"
  action go:
    {command}
  view:
    column:
      text "openURL"
      button aria-keyshortcuts={keys} press=go:
        text "GamepadA"
"#
            ))
            .unwrap();
            while large && plan.strings.len() <= plan.code_len() {
                plan.strings.push("Label");
            }
            assert_eq!(plan.strings.len() > plan.code_len(), large);
            plan
        };
        let open = plan(r#"openURL("https://example.com")"#, "keys");
        let text = plan(r#"keys = "Mod+J""#, r#""Mod+H""#);
        assert!(calls_command(&open, "openURL") && open_url_required(&open));
        assert!(!calls_command(&text, "openURL"), "a label is no command");
        // A computed shortcut can hold any string of the plan.
        assert!(names_shortcut(&open, |keys| keys == "GamepadA"));
        assert!(!names_shortcut(&open, |keys| keys == "GamepadB"));
        assert!(!names_shortcut(&text, |keys| keys == "GamepadA"));
        assert!(names_shortcut(&text, |keys| keys.ends_with(['H', 'h'])));
    }
}

#[test]
fn restart_session_requires_a_terminal_local_route_and_a_window_owner() {
    let source = r#"routes nav:
  home "/"
  login "/login"
component App:
  action leave:
    restartSession(path("login"))
  view:
    button "Leave" press=leave
"#;
    for (before, after) in [
        ("path(\"login\")", "\"https://example.com\""),
        ("path(\"login\")", "\"/login\""),
        ("path(\"login\"))", "path(\"login\"))\n    blur()"),
    ] {
        let error = contract::compile(&source.replace(before, after))
            .err()
            .unwrap();
        assert_eq!(error.id, "type-restart-session", "{error:?}");
    }
    assert!(contract::compile(&source.replace("path(\"login\")", "path(\"missing\")")).is_err());
    let plan = contract::compile(source).unwrap();
    for host in [
        AdmissionHost::UIKit,
        AdmissionHost::AppKit,
        AdmissionHost::Portable,
        AdmissionHost::AndroidCanvas,
    ] {
        let mut links = DYNAMIC;
        let accepts = |links: Links| {
            !links
                .admit_on(host, &plan, |_, _| {})
                .unwrap()
                .missing
                .contains_key("command.restartSession")
        };
        links.property_mask |= HOST_COMMANDS;
        assert!(!accepts(links));
        links.native = Some(&const { native_tables::NativeTables::DYNAMIC.with_session_restart() });
        assert_eq!(
            accepts(links),
            matches!(host, AdmissionHost::UIKit | AdmissionHost::AppKit)
        );
        links.property_mask &= !HOST_COMMANDS;
        assert!(!accepts(links));
    }
}

#[test]
fn the_command_scan_skips_operands_and_keeps_order() {
    let name = exact_plan::StrId(42);
    let mut asm = Asm::default();
    asm.command(name, 1).command(name, 2);
    let commands = asm.finish();
    for op in Opcode::ALL {
        if op == Opcode::Command {
            continue;
        }
        let mut prefix = [Opcode::Command as u8; 25];
        prefix[0] = op as u8;
        let mut reader = exact_plan::bytes::Reader::new(&prefix);
        Opcode::read_raw(&mut reader).unwrap();
        let body = [&prefix[..reader.position()], &commands].concat();
        let mut seen = Vec::new();
        let hit = crate::queries::body_command(&body, |word, n| {
            seen.push(n);
            word == name && n == 2
        });
        assert_eq!((hit, seen), (Some(true), vec![1, 2]), "{op:?}");
    }
    assert_eq!(
        crate::queries::body_command(&commands[..2], |_, _| true),
        None
    );
}
