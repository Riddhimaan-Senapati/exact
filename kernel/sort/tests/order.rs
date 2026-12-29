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

/// These orders take the paths that move rows before any merge. Keys repeat, so a
/// reversal that ignored equal keys would swap them.
#[test]
fn nearly_ordered_and_descending_rows_keep_equal_keys_in_order() {
    for len in [16, 17, 40, 400] {
        let up: Vec<usize> = (0..len).map(|at| at / 2).collect();
        let down: Vec<usize> = up.iter().rev().copied().collect();
        let (mut last_first, mut first_last) = (up.clone(), up.clone());
        last_first.rotate_right(1);
        first_last.rotate_left(1);
        let swapped: Vec<usize> = (0..len).map(|at| (at ^ 1) / 3).collect();
        for keys in [up, down, last_first, first_last, swapped] {
            let mut rows: Vec<_> = keys.into_iter().zip(0..).collect();
            let mut expected: Vec<(usize, i32)> = rows.clone();
            expected.sort_by_key(|row| row.0);
            rows.small_sort_by_key(|row| row.0);
            assert_eq!(rows, expected);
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
    // One rise in a descent leaves many long insertions, which must become merges.
    rows.reverse();
    rows.swap(98, 99);
    assert!(calls(&mut rows) < 1_000);
}
