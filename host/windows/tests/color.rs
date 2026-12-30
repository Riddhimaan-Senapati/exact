//! Hostless colour-input coverage for the Windows presenter (LLP 1271.002 D5).

#[cfg(feature = "color-picker")]
#[test]
fn seeded_colour_press_uses_the_host_chooser_and_commits_its_value() {
    let plan = contract::compile(
        r##"component App:
  view:
    column:
      input id="accent" type="color" value="#123456" aria-label="Accent"
"##,
    )
    .unwrap();
    let mut host: display::Host = display::Host::boot(plan, "/", (), (), (320, 160)).unwrap();
    let node = host.find("accent").unwrap();
    let called = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = called.clone();
    host.on_color_picker(move |_, value| {
        if value == "#123456" || value == "#abcdef" {
            seen.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        Some("#abcdef".into())
    });
    let frame = host.stage();
    host.present(frame).unwrap();
    host.press(node).unwrap();
    assert_eq!(called.load(std::sync::atomic::Ordering::Acquire), 1);
    assert_eq!(host.field_text(node), "#abcdef");
    host.set_focus(Some(node));
    host.stroke(" ", display::Held::default(), false).unwrap();
    host.stroke("Enter", display::Held::default(), false)
        .unwrap();
    assert_eq!(called.load(std::sync::atomic::Ordering::Acquire), 3);
}
