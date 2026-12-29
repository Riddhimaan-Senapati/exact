use exact_sort::SmallSort;

/// Every length around the change of method, over few enough keys that many are equal.
#[test]
fn it_agrees_with_the_standard_stable_sort() {
    let mut seed = 1u32;
    for len in (0..70).chain([255, 256, 257, 1_000]) {
        for keys in [1, 3, 40, 100_000] {
            let rows: Vec<(u32, usize)> = (0..len)
                .map(|place| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ((seed >> 8) % keys, place)
                })
                .collect();
            let mut expected = rows.clone();
            expected.sort_by_key(|row| row.0);
            let mut by_key = rows.clone();
            by_key.small_sort_by_key(|row| row.0);
            assert_eq!(by_key, expected, "{len} rows of {keys} keys");
            let mut by = rows.clone();
            by.small_sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(by, expected);
            expected.reverse();
            expected.small_sort();
            let mut whole = rows;
            whole.sort();
            assert_eq!(expected, whole);
        }
    }
}

/// A comparison can count its calls or be slow, so a pair the search has seen is not asked again.
#[test]
fn ordered_and_nearly_ordered_rows_avoid_repeated_comparisons() {
    let calls = |rows: &mut [u32]| {
        let mut calls = 0;
        rows.small_sort_by(|a, b| {
            calls += 1;
            a.cmp(b)
        });
        assert!(rows.is_sorted());
        calls
    };
    assert_eq!(calls(&mut [2, 1]), 1);
    assert_eq!(calls(&mut [1, 2, 3]), 2);
    assert_eq!(calls(&mut [3, 2, 1]), 3);
    let mut rows: Vec<_> = (0..100).collect();
    assert_eq!(calls(&mut rows), 99);
    rows.swap(49, 50);
    assert_eq!(calls(&mut rows), 100);
    rows.reverse();
    assert_eq!(calls(&mut rows), 99);
}
