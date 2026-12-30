use super::*;

fn from_bottom(height: f32, inset: f32) -> BoxStyle {
    let mut style = block(Some(height));
    style.position = Position::Absolute;
    style.size[0] = LengthValue::Px(20.);
    style.inset[2] = LengthValue::Px(inset);
    style
}

fn contained(height: f32) -> BoxStyle {
    let mut style = block(Some(height));
    style.size_containment_mut();
    style
}

fn inset_parent(tree: &mut SimpleTree, root: NodeKey, height: f32) -> NodeKey {
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    tree.insert(Some(parent), contained(height));
    parent
}

fn first_block() -> BoxStyle {
    let mut style = contained(10.);
    style.column_style_mut().breaks[1] = ColumnBreak::Force;
    style
}

fn from_top(height: f32, top: f32, left: f32) -> BoxStyle {
    let mut style = block(Some(height));
    style.position = Position::Absolute;
    style.size[0] = LengthValue::Px(20.);
    style.inset[0] = LengthValue::Px(top);
    style.inset[3] = LengthValue::Px(left);
    style
}

#[test]
fn a_top_inset_counts_unused_space_before_deferred_padding() {
    for (height, padding) in [(Some(15.), 6.), (None, 12.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(height);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), relative);
        tree.insert(Some(parent), first_block());
        let child = tree.insert(Some(parent), from_top(25., 14., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let pieces = geometry(&job, id, child);
        if height.is_some() {
            assert_eq!(
                pieces,
                [
                    (0, 0, 19 * 64, 20 * 64, 64),
                    (1, w, 0, 20 * 64, 20 * 64),
                    (2, 2 * w, 0, 20 * 64, 4 * 64),
                ]
            );
        } else {
            assert_eq!(
                pieces,
                [
                    (0, w, 4 * 64, 20 * 64, 16 * 64),
                    (1, 2 * w, 0, 20 * 64, 9 * 64),
                ]
            );
        }
    }
}

#[test]
fn positioned_siblings_share_the_origin_of_the_first_positioned_child() {
    for earlier in [true, false] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(Some(15.));
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(12.);
        let parent = tree.insert(Some(root), relative);
        if earlier {
            tree.insert(Some(parent), from_top(4., 3., 0.));
        }
        let inner = tree.insert(Some(parent), block(None));
        tree.insert(Some(inner), first_block());
        let a = tree.insert(Some(inner), from_top(5., 0., 20.));
        let b = tree.insert(Some(inner), from_top(10., 7., 40.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let y = if earlier { 0 } else { 5 * 64 };
        assert_eq!(geometry(&job, id, a), [(0, 20 * 64, y, 20 * 64, 5 * 64)]);
        if earlier {
            assert_eq!(
                geometry(&job, id, b),
                [(0, 40 * 64, 7 * 64, 20 * 64, 10 * 64)]
            );
        } else {
            assert_eq!(
                geometry(&job, id, b),
                [
                    (0, 40 * 64, 12 * 64, 20 * 64, 8 * 64),
                    (1, 240 * 64, 0, 20 * 64, 2 * 64),
                ]
            );
        }
    }
}

#[test]
fn a_bottom_inset_uses_only_the_remaining_definite_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(Some(20.));
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(parent), block(Some(15.)));
    tree.insert(Some(inner), first_block());
    let child = tree.insert(Some(parent), from_bottom(6., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, child), [(0, w, 4 * 64, 20 * 64, 6 * 64)]);
}

#[test]
fn positioned_overflow_can_use_empty_balanced_columns() {
    for (count, before) in [(3, true), (3, false), (4, true), (4, false)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let positioned = from_bottom(15., -12.);
        let child = if before {
            let child = tree.insert(Some(parent), positioned);
            tree.insert(Some(parent), contained(10.));
            child
        } else {
            tree.insert(Some(parent), contained(10.));
            tree.insert(Some(parent), positioned)
        };
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, 0, 7 * 64, 20 * 64, 3 * 64),
                (1, width, 0, 20 * 64, 10 * 64),
                (2, 2 * width, 0, 20 * 64, 2 * 64),
            ]
        );
    }
}

#[test]
fn a_block_moved_whole_must_still_fit_its_bottom_inset() {
    for (inset, height, parent_x, parent_y, y) in [(-2., 12, 300, 0, 7), (-8., 15, 0, 5, 3)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(5.)));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(parent), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, parent_x * 64, parent_y * 64, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, y * 64, 20 * 64, 5 * 64)]);
    }
}

#[test]
fn a_bottom_inset_can_outgrow_the_columns_after_a_finished_block() {
    for (count, inset, height, y) in [
        (3, -12., 11 * 64 + 21, 5 * 64 + 43),
        (3, -13., 12 * 64, 6 * 64),
        (4, -24., 12 * 64, 5 * 64),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(10.));
        let parent = inset_parent(&mut tree, root, 10.);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height);
        assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 600 * 64 - w, y, 20 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_child_past_the_last_column_leaves_the_next_break_to_in_flow_boxes() {
    for (count, inset, height, parent_x, parent_y, x, y) in [
        (3, -19., 19, 200, 0, 400, 10),
        (3, -20., 25, 0, 10, 200, 15),
        (3, -24., 25, 0, 10, 200, 19),
        (4, -35., 25, 0, 10, 300, 5),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(10.));
        let parent = inset_parent(&mut tree, root, 15.);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, parent_x * 64, parent_y * 64, w, 15 * 64)]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_shorter_bottom_overflow_can_set_the_next_balanced_height() {
    for (count, inset, second_height, height, x, y, second_y) in
        [(3, -16., 4, 19, 400, 9, 12), (4, -35., 12, 20, 450, 7, 3)]
    {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(8.));
        let parent = inset_parent(&mut tree, root, 15.);
        let first = tree.insert(Some(parent), from_bottom(3., inset));
        let mut other = from_bottom(second_height as f32, -20.);
        other.inset[3] = LengthValue::Px(20.);
        let second = tree.insert(Some(parent), other);
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, first),
            [(0, x * 64, y * 64, 20 * 64, 3 * 64)]
        );
        assert_eq!(
            geometry(&job, id, second),
            [(
                0,
                2 * w + 20 * 64,
                second_y * 64,
                20 * 64,
                second_height * 64
            )]
        );
    }
}

#[test]
fn an_earlier_block_can_supply_the_smallest_shortage() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let a = inset_parent(&mut tree, root, 10.);
    let first = tree.insert(Some(a), from_bottom(12., -8.));
    let b = inset_parent(&mut tree, root, 15.);
    let second = tree.insert(Some(b), from_bottom(5., -20.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 18 * 64);
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 6 * 64, 20 * 64, 12 * 64)]
    );
    assert_eq!(
        geometry(&job, id, second),
        [(0, 400 * 64, 12 * 64, 20 * 64, 5 * 64)]
    );
}

#[test]
fn a_negative_bottom_inset_can_extend_the_last_column() {
    for (count, inset, expected) in [(2, -12., 22), (3, -12., 15), (4, -15., 15)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        if count > 2 {
            tree.insert(Some(root), block(Some(5.)));
        }
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = if count == 2 {
            tree.insert(Some(parent), first_block());
            tree.insert(Some(parent), from_bottom(15., inset))
        } else {
            let child = tree.insert(Some(parent), from_bottom(15., inset));
            tree.insert(Some(parent), first_block());
            child
        };
        tree.insert(Some(parent), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        let pieces = geometry(&job, id, child);
        match count {
            2 => assert_eq!(pieces, [(0, 300 * 64, 7 * 64, 20 * 64, 15 * 64)]),
            3 => assert_eq!(
                pieces,
                [
                    (0, 200 * 64, 7 * 64, 20 * 64, 8 * 64),
                    (1, 400 * 64, 0, 20 * 64, 7 * 64)
                ]
            ),
            _ => assert_eq!(
                pieces,
                [
                    (0, 150 * 64, 10 * 64, 20 * 64, 5 * 64),
                    (1, 300 * 64, 0, 20 * 64, 10 * 64)
                ]
            ),
        }
    }
}

#[test]
fn a_bottom_inset_measures_the_piece_holding_its_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let child = tree.insert(Some(parent), from_bottom(15., 0.));
    tree.insert(Some(parent), first_block());
    tree.insert(Some(parent), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 0, 5 * 64, 20 * 64, 5 * 64),
            (1, 300 * 64, 0, 20 * 64, 10 * 64)
        ]
    );
}
