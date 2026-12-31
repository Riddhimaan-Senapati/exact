use super::*;

#[test]
fn a_divided_leaf_spends_the_gap_before_the_final_whole_child() {
    for (count, lead, limit, height, size, row, rest) in [
        (3, 13, 18., 9, 12, 13 * 64 + 22, 8 * 64 + 20),
        (4, 11, 21., 15, 7, 15 * 64 + 32, 5 * 64),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead as f32));
        let (parent, leaf, whole) = capped_block_with_a_divisible_leaf(
            &mut tree,
            root,
            limit,
            [0., 4.],
            height as f32,
            size as f32,
        );
        let next = tree.insert(Some(root), block(Some(if count == 3 { 5. } else { 18. })));
        let last = (count == 4).then(|| tree.insert(Some(root), contained(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let first = row - lead * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, lead * 64, w, first),
                (1, w, 0, w, row),
                (2, 2 * w, 0, w, rest),
            ]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [
                (0, 0, lead * 64, w, first),
                (1, w, 0, w, height * 64 - first),
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, size * 64)]);
        if let Some(last) = last {
            let tail = 7 * 64 + 32;
            assert_eq!(
                geometry(&job, id, next),
                [(0, 2 * w, rest, w, 10 * 64 + 32), (1, 3 * w, 0, w, tail),]
            );
            assert_eq!(geometry(&job, id, last), [(0, 3 * w, tail, w, 8 * 64)]);
        } else {
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, rest, w, 5 * 64)]);
        }
    }
}

#[test]
fn a_divided_leaf_can_leave_less_than_the_end_padding_under_the_maximum() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(13.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 27., [0., 4.], 15., 12.);
    let mut next = contained(8.);
    next.margin[0] = LengthValue::Px(3.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let row = 13 * 64 + 48;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 13 * 64, w, 48),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, row),
            (3, 3 * w, 0, w, 2 * 64 + 48),
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [
            (0, 0, 13 * 64, w, 48),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, 32),
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, 3 * w, 5 * 64 + 48, w, 8 * 64)]
    );
}

#[test]
fn a_divided_leaf_in_a_new_column_keeps_the_next_blocks_shortage() {
    for (count, lead, padding, limit, height, size, following, margin, row, y) in [
        (4, 11., [5., 6.], 29., 20., 14, 5., 0., 17 * 64, 2),
        (4, 18., [5., 6.], 43., 30., 14, 17., 0., 26 * 64 + 32, 0),
        (4, 18., [5., 4.], 43., 30., 14, 12., 1., 23 * 64 + 32, 6),
        (4, 20., [3., 4.], 43., 30., 12, 20., 0., 24 * 64 + 32, 4),
        (4, 13., [5., 4.], 30., 25., 5, 11., 1., 19 * 64, 5),
        (4, 8., [3., 6.], 13., 8., 4, 7., 0., 11 * 64, 0),
        (6, 6., [4., 3.], 13., 4., 6, 8., -1., 9 * 64, 0),
    ] {
        let w = 600 * 64 / i32::from(count);
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead));
        let (_, _, whole) = capped_block_with_a_divisible_leaf(
            &mut tree,
            root,
            limit,
            padding,
            height,
            size as f32,
        );
        let mut next = block(Some(following));
        next.margin[0] = LengthValue::Px(margin);
        tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row)]);
        assert_eq!(
            geometry(&job, id, whole),
            [(0, 2 * w, y * 64, w, size * 64)]
        );
    }
}

#[test]
fn a_divided_leaf_can_start_beside_the_lead_after_a_shorter_trial_moved_it() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(18.));
    let (_, _, whole) = capped_block_with_a_divisible_leaf(&mut tree, root, 16., [3., 4.], 9., 12.);
    let mut next = block(Some(5.));
    next.margin[0] = LengthValue::Px(1.);
    let next = tree.insert(Some(root), next);
    let last = tree.insert(Some(root), contained(12.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 21 * 64 + 21)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 8 * 64 + 43, w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 20 * 64 + 43, w, 42), (1, 2 * w, 0, w, 4 * 64 + 22),]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, 2 * w, 4 * 64 + 22, w, 12 * 64)]
    );
}

#[test]
fn a_divided_leaf_cannot_set_the_gap_in_a_stretched_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(11.));
    capped_block_with_a_divisible_leaf(&mut tree, root, 29., [3., 6.], 15., 14.);
    tree.insert(Some(root), contained(11.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a stretched column with a gap before a whole child"
        ))
    );
}

#[test]
fn a_gap_before_the_whole_child_can_reach_the_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(7.));
    let (parent, _, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 9., [2., 7.], 10., 7.);
    let mut child = contained(7.);
    child.margin[2] = LengthValue::Px(-3.);
    tree.set_style(whole, child);
    let mut sibling = block(Some(7.));
    sibling.margin[0] = LengthValue::Px(1.);
    let next = tree.insert(Some(root), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let h = 9 * 64 + 32;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, h)]);
    assert_eq!(geometry(&job, id, parent)[2], (2, 2 * w, 0, w, 6 * 64));
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 7 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [
            (0, 2 * w, 7 * 64, w, 2 * 64 + 32),
            (1, 3 * w, 0, w, 4 * 64 + 32)
        ]
    );
}
