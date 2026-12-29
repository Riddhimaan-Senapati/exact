use contract_lower::icons::current_color_symbol;
use exact_android_symbols::encode_symbol;

#[test]
fn a_tinted_template_keeps_its_hole_on_the_canvas() {
    let svg = r#"<svg viewBox="0 0 8 8" fill="currentColor" fill-rule="evenodd">
        <path d="M0 0H8V8H0Z"/><path d="M2 2H6V6H2Z"/>
    </svg>"#;
    let symbol = current_color_symbol(svg).unwrap();
    assert_eq!(
        encode_symbol(&symbol).as_deref(),
        Some("exact-vec:0,0,8,8,3:M0,0;L8,0;L8,8;L0,8;Z;M2,2;L6,2;L6,6;L2,6;Z;")
    );
    assert!(current_color_symbol(&svg.replace("currentColor", "#123456")).is_err());
}

#[test]
fn templates_observe_the_icon_size_limit() {
    let svg = r#"<svg viewBox="0 0 8 8" fill="currentColor"><path d="M0 0H8V8Z"/></svg>"#;
    let mut text = format!("{svg}{}", " ".repeat(64 * 1024 - svg.len()));
    assert!(current_color_symbol(&text).is_ok());
    text.push(' ');
    assert!(current_color_symbol(&text).is_err());
}

#[cfg(feature = "cli")]
#[test]
fn the_command_prints_templates_in_order_and_reports_the_bad_file() {
    use std::{env, fs, process};
    let root = env::temp_dir().join(format!("template-{}", process::id()));
    fs::create_dir(&root).unwrap();
    let svg = r#"<svg viewBox="0 0 8 8" fill="currentColor"><path d="M0 0H8V8Z"/></svg>"#;
    let wide = svg.replace("H8", "H7");
    fs::write(root.join("a.svg"), svg).unwrap();
    fs::write(root.join("b.svg"), &wide).unwrap();
    let run = || {
        process::Command::new(env!("CARGO_BIN_EXE_exact-android-symbols"))
            .current_dir(&root)
            .args(["b.svg", "a.svg"])
            .output()
            .unwrap()
    };
    let valid = run();
    assert!(valid.status.success());
    let encode = |text| encode_symbol(&current_color_symbol(text).unwrap()).unwrap();
    assert_eq!(
        String::from_utf8(valid.stdout).unwrap(),
        format!("{}\n{}\n", encode(&wide), encode(svg))
    );
    fs::write(root.join("a.svg"), svg.replace("currentColor", "red")).unwrap();
    let invalid = run();
    fs::remove_dir_all(root).unwrap();
    assert!(!invalid.status.success());
    assert!(String::from_utf8(invalid.stderr)
        .unwrap()
        .contains("a.svg:"));
}
