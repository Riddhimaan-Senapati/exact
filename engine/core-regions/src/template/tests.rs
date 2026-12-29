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
fn a_use_and_its_slot_extend_one_address_buffer() {
    let mut path = String::with_capacity(48);
    path.push_str("/0:4:s:λ/1");
    let buffer = path.as_ptr();
    let mut call = super::address_tag(path, b'u', u32::MAX);
    call.push_str("/2");
    let slot = super::address_tag(call, b's', 0);
    assert_eq!(slot, "/0:4:s:λ/1:11:u4294967295/2:2:s0");
    assert_eq!(slot.as_ptr(), buffer);
}
