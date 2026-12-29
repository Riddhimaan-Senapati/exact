/// Seed: an address or a count written any other way than the formatter writes it
/// names another frame.
#[test]
fn an_address_is_written_as_the_formatter_writes_it() {
    for (path, key) in [
        ("", ""),
        ("/0", "n:1"),
        ("/0:3:n:7/1", "s:a key of more than nine bytes"),
    ] {
        let formatted = format!("{path}:{}:{key}", key.len());
        assert_eq!(super::address(path, key), formatted);
    }
    for n in [0, 9, 10, 99, 100, 12_345, usize::MAX] {
        let mut written = String::new();
        super::push_decimal(&mut written, n);
        assert_eq!(written, n.to_string());
    }
}

#[test]
fn frame_positions_and_delimiters_inside_keys_stay_distinct() {
    let key = "x".repeat(100);
    let path = format!("/12/0:0::4:é/::10:0123456789/7:100:{key}");
    assert!(super::occurrences(&path).eq(["", "é/:", "0123456789", &key]));
    for invalid in [
        "/:1:a",
        "/2x:1:a",
        ":1:é",
        ":10:short",
        ":99999999999999999999:x",
    ] {
        assert_eq!(super::occurrences(invalid).next(), None);
    }
}
