use super::*;

fn force_after(mut style: BoxStyle, margin: f32) -> BoxStyle {
    style.column_style_mut().breaks[1] = ColumnBreak::Force;
    style.margin[2] = LengthValue::Px(margin);
    style
}

fn capped_block(maximum: f32, padding: f32, positioned: bool) -> BoxStyle {
    let mut style = block(None);
    style.max_size[1] = LengthValue::Px(maximum);
    style.padding[2] = LengthValue::Px(padding);
    if positioned {
        style.position = Position::Relative;
    }
    style
}

fn bottom_inset() -> BoxStyle {
    let mut absolute = block(Some(2.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(10.);
    absolute.inset[2] = LengthValue::Px(-2.);
    absolute
}

#[test]
fn a_first_break_inside_a_child_spends_the_outer_maximum() {
    for positioned in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), capped_block(6., 5., positioned));
        let inner = tree.insert(Some(outer), block(None));
        tree.insert(Some(inner), force_after(block(Some(8.)), -6.));
        let last = tree.insert(Some(inner), block(Some(6.)));
        let absolute = positioned.then(|| tree.insert(Some(outer), bottom_inset()));

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 8 * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 3 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 6 * 64)]);
        if let Some(absolute) = absolute {
            assert_eq!(
                geometry(&job, id, absolute),
                [(0, w, 3 * 64, 10 * 64, 2 * 64)]
            );
        }
    }
}

#[test]
fn a_break_lifted_above_the_row_keeps_the_unbroken_estimate() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(4., 6., false));
    let mut wrapper = block(None);
    wrapper.margin[2] = LengthValue::Px(4.);
    let inner = tree.insert(Some(outer), wrapper);
    tree.insert(Some(inner), force_after(block(Some(8.)), -10.));
    let mut leaf = block(Some(6.));
    leaf.margin[2] = LengthValue::Px(-4.);
    let last = tree.insert(Some(inner), leaf);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 0, w, 6 * 64),
            (1, w, 0, w, 4 * 64),
            (2, 2 * w, 0, w, 0)
        ]
    );
    assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 6 * 64)]);
}

#[test]
fn the_final_sibling_can_fit_beside_a_resumed_child() {
    for (margin, strut, positioned, row, remaining) in [
        (-6., 0., false, 8, 7),
        (-6., 0., true, 9, 6),
        (0., -6., true, 9, 6),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), capped_block(15., 5., positioned));
        tree.insert(Some(outer), force_after(block(Some(8.)), -6.));
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(margin);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), force_after(block(Some(8.)), 0.));
        let mut leaf = block(Some(4.));
        leaf.margin[2] = LengthValue::Px(strut);
        tree.insert(Some(inner), leaf);
        let sibling = tree.insert(Some(outer), block(Some(10.)));
        let absolute = positioned.then(|| tree.insert(Some(outer), bottom_inset()));

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, 0, 0, w, 5 * 64),
                (1, w, 0, w, row * 64),
                (2, 2 * w, 0, w, remaining * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, w, 0, w, row * 64), (1, 2 * w, 0, w, 4 * 64)]
        );
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, 2 * w, -2 * 64, w, 10 * 64)]
        );
        if let Some(absolute) = absolute {
            assert_eq!(
                geometry(&job, id, absolute),
                [(0, 2 * w, 6 * 64, 10 * 64, 2 * 64)]
            );
        }
    }
}

#[test]
fn a_sibling_past_the_column_end_cannot_share_the_resumed_cut() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(0., 8., false));
    tree.insert(Some(outer), force_after(block(Some(5.)), -6.));
    let inner = tree.insert(Some(outer), block(None));
    tree.insert(Some(inner), force_after(block(Some(4.)), 0.));
    let mut leaf = contained(10.);
    leaf.margin[2] = LengthValue::Px(5.);
    tree.insert(Some(inner), leaf);
    tree.insert(Some(outer), block(Some(6.)));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

#[test]
fn a_gap_at_a_nested_break_leaves_the_final_padding_with_the_child() {
    for leaf in [block(Some(6.)), contained(6.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), capped_block(14., 5., false));
        let inner = tree.insert(Some(outer), block(None));
        tree.insert(Some(inner), force_after(block(Some(8.)), 3.));
        let last = tree.insert(Some(inner), leaf);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 11 * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [(0, 0, 0, w, 11 * 64), (1, w, 0, w, 8 * 64)]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, 0, 0, w, 11 * 64), (1, w, 0, w, 6 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 6 * 64)]);
    }
}

#[test]
fn the_inner_end_margin_can_lift_the_last_piece_to_its_padding_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(12.));
    let outer = tree.insert(Some(root), capped_block(13., 10., true));
    let mut inner = block(None);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(5.)));
    tree.insert(Some(inner), force_after(contained(5.), 8.));
    let last = tree.insert(Some(inner), block(Some(1.)));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 22 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 12 * 64, w, 10 * 64), (1, w, 0, w, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 64)]);
}

#[test]
fn a_spent_maximum_leaves_the_full_child_for_balancing() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(0., 1., false));
    let mut inner = block(None);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), force_after(block(Some(4.)), -3.));
    let mut leaf = block(Some(12.));
    leaf.margin[2] = LengthValue::Px(-4.);
    let last = tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 64), (1, w, 0, w, 0), (2, 2 * w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, w, 0, w, 6 * 64), (1, 2 * w, 0, w, 6 * 64)]
    );
}

#[test]
fn a_forced_break_keeps_the_last_margin_with_the_padding() {
    for maximum in [LengthValue::Auto, LengthValue::Px(22.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.max_size[1] = maximum;
        outer.padding[2] = LengthValue::Px(1.);
        let outer = tree.insert(Some(root), outer);
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(4.);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), force_after(block(Some(4.)), 6.));
        let last = tree.insert(Some(inner), block(Some(3.)));

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 8 * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 8 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 3 * 64)]);
    }
}

#[test]
fn a_soft_cut_in_the_final_margin_only_needs_room_for_the_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(22., 1., false));
    let inner = tree.insert(Some(outer), block(None));
    tree.insert(Some(inner), force_after(block(Some(4.)), 3.));
    let mut leaf = block(Some(6.));
    leaf.margin[2] = LengthValue::Px(3.);
    let last = tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 5 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 0, w, 5 * 64),
            (1, w, 0, w, 5 * 64),
            (2, 2 * w, 0, w, 5 * 64)
        ]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, w, 0, w, 5 * 64), (1, 2 * w, 0, w, 64)]
    );
}

#[test]
fn a_negative_margin_can_lift_the_padding_to_the_start_of_a_run() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(8., 3., false));
    let mut inner = block(None);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(outer), inner);
    let first = tree.insert(Some(inner), force_after(block(Some(4.)), 3.));
    let last = tree.insert(Some(inner), block(Some(3.)));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 3 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 0, w, 3 * 64),
            (1, w, 0, w, 3 * 64),
            (2, 2 * w, 0, w, 3 * 64)
        ]
    );
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 0, w, 3 * 64), (1, w, 0, w, 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 3 * 64)]);
}

#[test]
fn a_forced_break_before_a_float_does_not_trap_the_split_margin() {
    for maximum in [LengthValue::Auto, LengthValue::Px(13.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.position = Position::Relative;
        outer.max_size[1] = maximum;
        let outer = tree.insert(Some(root), outer);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(4.);
        inner.margin[2] = LengthValue::Px(-3.);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), force_after(block(Some(20.)), 8.));
        let mut float = block(Some(4.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(22.);
        tree.insert(Some(outer), float);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a float after a split end margin"
            ))
        );
    }
}

#[test]
fn a_forced_overlap_can_spend_the_outer_padding_before_the_whole_child() {
    for depth in [0, 1, 2] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), capped_block(17., 3., false));
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(4.);
        let mut parent = outer;
        for _ in 0..depth {
            let mut group = block(None);
            group.display = Display::Contents;
            parent = tree.insert(Some(parent), group);
        }
        let inner = tree.insert(Some(parent), inner);
        let first = tree.insert(Some(inner), force_after(block(Some(13.)), -10.));
        let mut leaf = contained(6.);
        leaf.margin[2] = LengthValue::Px(3.);
        let last = tree.insert(Some(inner), leaf);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 7 * 64);
        let pieces = [
            (0, 0, 0, w, 7 * 64),
            (1, w, 0, w, 7 * 64),
            (2, 2 * w, 0, w, 6 * 64),
        ];
        assert_eq!(geometry(&job, id, outer), pieces);
        assert_eq!(geometry(&job, id, inner), pieces);
        assert_eq!(
            geometry(&job, id, first),
            [(0, 0, 0, w, 7 * 64), (1, w, 0, w, 6 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 6 * 64)]);
    }
}

#[test]
fn a_break_lifted_to_the_row_start_still_needs_the_outer_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(0., 9., false));
    let mut inner = block(None);
    inner.margin[2] = LengthValue::Px(7.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), force_after(block(Some(2.)), -2.));
    let last = tree.insert(Some(inner), contained(4.));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 9 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 9 * 64), (1, w, 0, w, 0)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn a_forced_break_inside_start_padding_keeps_the_unbroken_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut outer = capped_block(0., 1., false);
    outer.padding[0] = LengthValue::Px(4.);
    let outer = tree.insert(Some(root), outer);
    let inner = tree.insert(Some(outer), block(None));
    tree.insert(Some(inner), force_after(block(Some(2.)), -4.));
    let mut leaf = contained(4.);
    leaf.margin[2] = LengthValue::Px(4.);
    let last = tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 5 * 64), (1, w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, inner),
        [(0, 0, 4 * 64, w, 2 * 64), (1, w, 0, w, 4 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn an_inner_end_edge_cannot_share_the_outer_break_origin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(7., 1., false));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(5.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), force_after(block(Some(10.)), -5.));
    let mut leaf = contained(3.);
    leaf.margin[2] = LengthValue::Px(-6.);
    tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn the_final_margin_can_carry_the_outer_padding_after_a_decorated_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut outer = block(None);
    outer.padding[0] = LengthValue::Px(2.);
    outer.padding[2] = LengthValue::Px(1.);
    let outer = tree.insert(Some(root), outer);
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(5.);
    inner.margin[2] = LengthValue::Px(7.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), force_after(block(Some(5.)), -5.));
    let mut leaf = contained(4.);
    leaf.margin[2] = LengthValue::Px(-6.);
    let last = tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 13 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 13 * 64)]
    );
    assert_eq!(
        geometry(&job, id, inner),
        [(0, 0, 2 * 64, w, 6 * 64), (1, w, 0, w, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn an_outer_edge_taller_than_the_trapped_margin_can_leave_unplaceable_overflow() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(29., 9., false));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(5.);
    inner.margin[2] = LengthValue::Px(7.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), force_after(block(Some(5.)), -4.));
    let mut leaf = contained(10.);
    leaf.margin[2] = LengthValue::Px(-6.);
    tree.insert(Some(inner), leaf);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

fn break_before_static_position(
    tree: &mut SimpleTree,
    parent: NodeKey,
    height: f32,
    margin: f32,
) -> NodeKey {
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), force_after(block(Some(height)), margin));
    let mut absolute = block(Some(2.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(10.);
    tree.insert(Some(inner), absolute)
}

fn through_contents(tree: &mut SimpleTree, mut parent: NodeKey, layers: usize) -> NodeKey {
    for _ in 0..layers {
        let mut contents = block(None);
        contents.display = Display::Contents;
        parent = tree.insert(Some(parent), contents);
    }
    parent
}

#[test]
fn a_static_position_does_not_pull_a_later_negative_margin_across_the_break() {
    for layers in 0..=2 {
        for (height, first, cap, margin, strut, last) in [
            (10, -10., Some(11.), 0., -10., 1),
            (12, 0., None, 0., -10., 1),
            (12, 0., None, -10., 0., 1),
            (12, 0., Some(11.), 0., -10., 0),
        ] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(2, Some(height as f32), ColumnFill::Auto));
            let mut outer = relative_block(None, 1.);
            outer.max_size[1] = cap.map_or(LengthValue::Auto, LengthValue::Px);
            let parent = through_contents(&mut tree, root, layers);
            let outer = tree.insert(Some(parent), outer);
            let mut middle = block(None);
            middle.margin[2] = LengthValue::Px(margin);
            let middle = tree.insert(Some(outer), middle);
            let absolute = break_before_static_position(&mut tree, middle, 10., first);
            let mut after = block(Some(10.));
            after.margin[2] = LengthValue::Px(strut);
            let after = tree.insert(Some(middle), after);

            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let w = 300 * 64;
            assert_eq!(
                geometry(&job, id, outer),
                [(0, 0, 0, w, height * 64), (1, w, 0, w, last * 64)]
            );
            assert_eq!(
                geometry(&job, id, middle),
                [(0, 0, 0, w, height * 64), (1, w, 0, w, 10 * 64)]
            );
            assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 10 * 64, 2 * 64)]);
            assert_eq!(geometry(&job, id, after), [(0, w, 0, w, 10 * 64)]);
        }
    }
}

#[test]
fn a_break_after_a_static_position_leaves_the_margin_in_the_final_run() {
    for (columns, height, margin, strut, tail) in [
        (3, 20, 0., 50., 2),
        (3, 20, 50., 0., 2),
        (4, 10, 9., 0., 10),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(columns, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), relative_block(Some(height as f32), 0.));
        let absolute = break_before_static_position(&mut tree, outer, 6., 0.);
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(margin);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), force_after(block(Some(8.)), 0.));
        let mut last = block(Some(tail as f32));
        last.margin[2] = LengthValue::Px(strut);
        let last = tree.insert(Some(inner), last);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(columns);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, inner),
            [(0, w, 0, w, height * 64), (1, 2 * w, 0, w, tail * 64)]
        );
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 10 * 64, 2 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, tail * 64)]);
    }
}

#[test]
fn a_continuing_block_keeps_the_full_height_of_an_oversized_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(8.));
    let outer = tree.insert(Some(root), relative_block(None, 0.));
    let middle = tree.insert(Some(outer), block(None));
    let inner = tree.insert(Some(middle), block(None));
    tree.insert(Some(inner), block(Some(5.)));
    tree.insert(Some(inner), force_after(contained(30.), -1.));
    let absolute = tree.insert(Some(inner), at_static_position(5., 0.));
    let mut next = contained(5.);
    next.margin[0] = LengthValue::Px(-3.);
    let next = tree.insert(Some(middle), next);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 8 * 64, w, 12 * 64),
            (1, w, 0, w, 30 * 64),
            (2, 2 * w, 0, w, 2 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, -3 * 64, w, 5 * 64)]);
    assert_eq!(
        geometry(&job, id, absolute),
        [(0, 2 * w, 0, 20 * 64, 5 * 64)]
    );
}

#[test]
fn plain_enclosing_blocks_preserve_the_remaining_maximum_at_a_forced_break() {
    for (outside, inside, whole, margin) in [
        (1, 0, false, 0.),
        (0, 1, true, 0.),
        (2, 2, true, 0.),
        (1, 0, true, 3.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut parent = root;
        for _ in 0..outside {
            let mut enclosing = block(None);
            if parent == root {
                enclosing.margin[2] = LengthValue::Px(margin);
            }
            parent = tree.insert(Some(parent), enclosing);
        }
        let outer = tree.insert(Some(parent), capped_block(6., 5., false));
        let mut inner = tree.insert(Some(outer), block(None));
        for _ in 0..inside {
            inner = tree.insert(Some(inner), block(None));
        }
        tree.insert(Some(inner), force_after(block(Some(8.)), -6.));
        let last = tree.insert(
            Some(inner),
            if whole {
                contained(6.)
            } else {
                block(Some(6.))
            },
        );

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 8 * 64);
        let pieces = [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 3 * 64)];
        assert_eq!(geometry(&job, id, outer), pieces);
        if parent != root {
            assert_eq!(geometry(&job, id, parent), pieces);
        }
        assert_eq!(
            geometry(&job, id, inner),
            [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 6 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 6 * 64)]);
    }
}

#[test]
fn empty_children_keep_their_own_margins_at_a_forced_break() {
    for first in [false, true] {
        for (sibling, preceding, margins, start, height, offset) in [
            (7., 15., &[(0, 0., 2.)][..], 0., 10, -2),
            (7., 15., &[(0, 0., 0.), (0, 2., 0.)], 0., 10, -2),
            (7., 15., &[(0, 0., 0.), (1, 2., 0.)], 0., 10, -2),
            (7., 15., &[(0, 0., 0.), (1, 0., 2.)], 0., 10, -2),
            (7., 15., &[(0, 0., 0.)], 2., 8, -4),
            (9., 10., &[(0, 0., 0.)], 2., 10, -2),
        ] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(7, None, ColumnFill::Balance));
            if first {
                tree.insert(Some(root), force_after(contained(sibling), 0.));
            }
            tree.insert(Some(root), force_after(block(Some(preceding)), 0.));
            let mut parent = block(None);
            parent.margin[0] = LengthValue::Px(-4.);
            parent.padding[2] = LengthValue::Px(6.);
            if !first {
                parent = force_after(parent, 0.);
            }
            let wrapper = tree.insert(Some(root), parent);
            let mut boxes = vec![(wrapper, 12)];
            for &(parent, top, bottom) in margins {
                let mut empty = block(None);
                empty.margin[0] = LengthValue::Px(top);
                empty.margin[2] = LengthValue::Px(bottom);
                boxes.push((tree.insert(Some(boxes[parent].0), empty), 0));
            }
            let mut whole = contained(6.);
            whole.margin[0] = LengthValue::Px(start);
            let last = tree.insert(Some(wrapper), whole);
            if !first {
                tree.insert(Some(root), contained(sibling));
            }
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
            boxes.push((last, 6));
            for (node, h) in boxes {
                let pieces = geometry(&job, id, node);
                assert_eq!(pieces.len(), 1);
                assert_eq!((pieces[0].2, pieces[0].4), (offset * 64, h * 64));
            }
        }
    }
}

#[test]
fn whole_siblings_and_their_end_padding_set_separate_balancing_limits() {
    for first in [true, false] {
        let mut scroller = block(Some(9.));
        scroller.overflow = [Overflow::Hidden; 2];
        let mut avoid = block(Some(9.));
        avoid.column_style_mut().avoid_inside = true;
        for (count, leaf, edges, before, [size, edge, lift, margin], height, offset) in [
            (7, scroller, &[][..], 10., [6., 6., -4., 2.], 10, -2),
            (7, avoid, &[], 10., [6., 6., -4., 2.], 10, -2),
            (7, contained(9.), &[0., 0.], 10., [6., 6., -4., 2.], 10, -2),
            (7, contained(5.), &[0., 3.], 10., [6., 6., -4., 2.], 8, -4),
            (7, contained(7.), &[1.], 10., [6., 6., -4., 2.], 10, -2),
            (7, contained(5.), &[3.], 10., [6., 6., -4., 2.], 8, -4),
            (7, contained(7.), &[0.], 16., [6., 6., -4., 2.], 9, -4),
            (7, contained(7.), &[1.], 16., [6., 6., -4., 2.], 8, -4),
            (7, contained(7.), &[1.], 17., [6., 6., -4., 2.], 9, -4),
            (7, contained(6.), &[0.], 20., [6., 6., -4., 2.], 10, -2),
            (9, contained(1.), &[7.], 27., [11., 4., -13., 8.], 8, -13),
        ] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(count, None, ColumnFill::Balance));
            let sibling = |tree: &mut SimpleTree| {
                let mut parent = root;
                for &edge in edges {
                    let mut group = block(None);
                    group.padding[2] = LengthValue::Px(edge);
                    if first && parent == root {
                        group = force_after(group, 0.);
                    }
                    parent = tree.insert(Some(parent), group);
                }
                let mut child = leaf.clone();
                if first && parent == root {
                    child = force_after(child, 0.);
                }
                tree.insert(Some(parent), child);
            };
            if first {
                sibling(&mut tree);
            }
            let run_before = tree.insert(Some(root), force_after(block(Some(before)), 0.));
            let mut group = block(None);
            group.margin[0] = LengthValue::Px(lift);
            group.padding[2] = LengthValue::Px(edge);
            if !first {
                group = force_after(group, 0.);
            }
            let group = tree.insert(Some(root), group);
            tree.insert(Some(group), block(None));
            let mut whole = contained(size);
            whole.margin[0] = LengthValue::Px(margin);
            let whole = tree.insert(Some(group), whole);
            if !first {
                sibling(&mut tree);
            }

            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
            let slices = geometry(&job, id, run_before);
            assert_eq!(slices[0].4, height * 64);
            let pieces = geometry(&job, id, whole);
            assert_eq!(pieces.len(), 1);
            assert_eq!((pieces[0].2, pieces[0].4), (offset * 64, size as i32 * 64));
        }
    }
}

#[test]
fn a_forced_overlap_can_spend_the_maximum_before_another_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    let outer = tree.insert(Some(root), capped_block(24., 3., false));
    let mut middle = block(None);
    middle.padding[2] = LengthValue::Px(1.);
    let middle = tree.insert(Some(outer), middle);
    let inner = tree.insert(Some(middle), block(None));
    tree.insert(Some(inner), force_after(block(Some(13.)), -10.));
    let whole = tree.insert(Some(inner), contained(6.));
    let sibling = tree.insert(Some(root), contained(6.));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 9 * 64);
    for (node, tail) in [(outer, 9), (middle, 7), (inner, 6)] {
        assert_eq!(
            geometry(&job, id, node),
            [
                (0, 0, 0, w, 9 * 64),
                (1, w, 0, w, 9 * 64),
                (2, 2 * w, 0, w, tail * 64)
            ]
        );
    }
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 6 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 0, w, 6 * 64)]);
}

#[test]
fn a_nested_empty_block_does_not_keep_the_preceding_runs_margin() {
    for (start, end, offset) in [(0., 0., -10), (2., 0., -8), (0., 2., -8), (-2., 3., -7)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), force_after(block(Some(20.)), 30.));
        let mut group = block(None);
        group.margin[0] = LengthValue::Px(-10.);
        group.padding[2] = LengthValue::Px(10.);
        let group = tree.insert(Some(root), group);
        let empty = tree.insert(Some(group), block(None));
        let mut inner = block(None);
        inner.margin[0] = LengthValue::Px(start);
        inner.margin[2] = LengthValue::Px(end);
        let inner = tree.insert(Some(empty), inner);
        let whole = tree.insert(Some(group), contained(20.));

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), 25 * 64);
        for (node, height) in [(group, 30), (empty, 0), (inner, 0), (whole, 20)] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 200 * 64, offset * 64, 200 * 64, height * 64)]
            );
        }
    }
}

#[test]
fn a_forced_break_keeps_the_edges_between_a_maximum_and_an_end_margin() {
    for (count, cap, height, padding, margin, column, enclosing, capped) in [
        (2, 6., Some(15.), 0., 20., 20, [15, 0], [11, 0]),
        (2, 6., None, 10., 20., 33, [21, 0], [11, 0]),
        (2, 6., None, 10., 0., 13, [11, 10], [11, 0]),
        (2, 6., None, 0., 20., 23, [11, 0], [11, 0]),
        (2, 6., None, 2., 3., 8, [8, 5], [8, 3]),
        (3, 9., None, 10., 10., 13, [13, 11], [13, 1]),
        (2, 1000., Some(15.), 0., 20., 20, [15, 0], [20, 11]),
        (2, 1000., None, 10., 20., 41, [41, 21], [41, 11]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.margin[2] = LengthValue::Px(margin);
        let outer = tree.insert(Some(root), outer);
        let mut middle = block(height);
        middle.padding[2] = LengthValue::Px(padding);
        let middle = tree.insert(Some(outer), middle);
        let limited = tree.insert(Some(middle), capped_block(cap, 5., false));
        let inner = tree.insert(Some(limited), block(None));
        tree.insert(Some(inner), force_after(block(Some(8.)), -6.));
        let last = tree.insert(Some(inner), contained(6.));

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = (600 / i32::from(count)) * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), column * 64);
        for (node, [first, second]) in [
            (outer, enclosing),
            (middle, enclosing),
            (limited, capped),
            (inner, [column, 6]),
        ] {
            assert_eq!(
                geometry(&job, id, node),
                [
                    (0, 0, 0, width, first * 64),
                    (1, width, 0, width, second * 64)
                ]
            );
        }
        assert_eq!(geometry(&job, id, last), [(0, width, 0, width, 6 * 64)]);
    }
}

#[test]
fn a_nested_maximum_leaves_the_margin_before_outer_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(12.));
    let mut outer = block(None);
    outer.padding[2] = LengthValue::Px(3.);
    let outer = tree.insert(Some(root), outer);
    let mut child = capped_block(30., 1., false);
    child.margin[2] = LengthValue::Px(-3.);
    let child = tree.insert(Some(outer), child);
    tree.insert(Some(child), force_after(contained(5.), 8.));
    tree.insert(Some(child), block(Some(8.)));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    for node in [outer, child] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, 0, 12 * 64, w, 8 * 64), (1, w, 0, w, 9 * 64)]
        );
    }
}

#[test]
fn a_cut_inside_the_margin_after_a_static_position_leaves_only_the_end_edge() {
    for layers in 0..=2 {
        for (margin, strut) in [(5., 0.), (0., 9.), (-2., 5.)] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(2, Some(12.), ColumnFill::Auto));
            let parent = through_contents(&mut tree, root, layers);
            let outer = tree.insert(Some(parent), relative_block(None, 1.));
            let mut middle = block(None);
            middle.margin[2] = LengthValue::Px(margin);
            let middle = tree.insert(Some(outer), middle);
            let absolute = break_before_static_position(&mut tree, middle, 10., 0.);
            let mut after = block(Some(10.));
            after.margin[2] = LengthValue::Px(strut);
            let after = tree.insert(Some(middle), after);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let w = 300 * 64;
            assert_eq!(
                geometry(&job, id, outer),
                [
                    (0, 0, 0, w, 12 * 64),
                    (1, w, 0, w, 12 * 64),
                    (2, 2 * w, 0, w, 64),
                ]
            );
            assert_eq!(
                geometry(&job, id, middle),
                [(0, 0, 0, w, 12 * 64), (1, w, 0, w, 10 * 64)]
            );
            assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 10 * 64, 2 * 64)]);
            assert_eq!(geometry(&job, id, after), [(0, w, 0, w, 10 * 64)]);
        }
    }
}

#[test]
fn a_lifted_sibling_needs_a_separate_resume_position_in_a_padded_block() {
    let refusal =
        LayoutRefusal::UnsupportedFragmentation("a box that starts beside the rest of a cut one");
    for (after, before) in [(false, false), (true, false), (false, true)] {
        for (wrapped, whole) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!(
                "break after {after}, before {before}, wrapped {wrapped}, contained {whole}"
            );
            let check = |end: f32, start: f32| {
                let (mut tree, root, parent) = padded_row(3, [2., 10.]);
                let holder = if wrapped {
                    tree.insert(Some(parent), block(None))
                } else {
                    parent
                };
                let mut first = block(Some(5.));
                first.margin[2] = LengthValue::Px(end);
                if after {
                    first.column_style_mut().breaks[1] = ColumnBreak::Force;
                }
                let first = tree.insert(Some(holder), first);
                let mut last = if whole {
                    contained(4.)
                } else {
                    block(Some(4.))
                };
                last.margin[0] = LengthValue::Px(start);
                if before {
                    last.column_style_mut().breaks[0] = ColumnBreak::Force;
                }
                let last = tree.insert(Some(parent), last);
                let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
                run(&mut job, root).0.map(|id| {
                    (
                        job.arena().get(id).size.height.raw(),
                        [parent, first, last].map(|node| geometry(&job, id, node)),
                    )
                })
            };
            let w = 200 * 64;
            let fits = |height, first, offset| {
                Ok((
                    height * 64,
                    [
                        vec![(0, 0, 0, w, first * 64), (1, w, 0, w, height * 64)],
                        vec![(0, 0, 2 * 64, w, 5 * 64)],
                        vec![(0, w, offset * 64, w, 4 * 64)],
                    ],
                ))
            };
            assert_eq!(check(0., 0.), fits(14, 14, 0), "{case}");
            if after || before {
                assert_eq!(check(-12., 2.), fits(16, 12, 2), "{case}");
                assert_eq!(check(-12., 0.), Err(refusal), "{case}");
                assert_eq!(check(-12., -2.), Err(refusal), "{case}");
            } else {
                assert_eq!(check(-2., 0.), Err(refusal), "{case}");
                assert_eq!(check(0., -2.), Err(refusal), "{case}");
            }
        }
    }
}

fn padded_row(count: u16, padding: [f32; 2]) -> (SimpleTree, NodeKey, NodeKey) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(count, None, ColumnFill::Balance));
    let mut parent = block(None);
    parent.padding[0] = LengthValue::Px(padding[0]);
    parent.padding[2] = LengthValue::Px(padding[1]);
    let parent = tree.insert(Some(root), parent);
    (tree, root, parent)
}

#[test]
fn an_inactive_maximum_does_not_resolve_an_overlap_between_divisible_boxes() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(100.);
    tree.set_style(parent, style);
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-2.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn a_positive_margin_can_leave_a_soft_break_inside_the_overlap() {
    for (padding, height, end, mut next, start) in [
        ([9., 15.], 19., -14., block(Some(12.)), 4.),
        ([4., 9.], 14., -24., contained(16.), 8.),
    ] {
        let (mut tree, root, parent) = padded_row(4, padding);
        let mut first = block(Some(height));
        first.margin[2] = LengthValue::Px(end);
        tree.insert(Some(parent), first);
        next.margin[0] = LengthValue::Px(start);
        tree.insert(Some(parent), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "adjoining margins {end} and {start}"
        );
    }
}

#[test]
fn avoiding_a_cut_inside_the_next_box_leaves_the_overlap_before_it() {
    for (count, padding, mut first, margin, mut next, start) in [
        (6, [5., 16.], block(Some(8.)), -4., contained(12.), 0.),
        (3, [6., 11.], contained(23.), -20., block(Some(19.)), 0.),
        (3, [8., 9.], block(Some(15.)), -7., block(Some(21.)), -3.),
        (3, [1., 6.], block(Some(2.)), -7., contained(0.), 0.),
    ] {
        let (mut tree, root, parent) = padded_row(count, padding);
        first.margin[2] = LengthValue::Px(margin);
        tree.insert(Some(parent), first);
        next.margin[0] = LengthValue::Px(start);
        next.column_style_mut().avoid_inside = true;
        tree.insert(Some(parent), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "padding {padding:?}, margins {margin} and {start}"
        );
    }
}

#[test]
fn the_following_start_margin_can_account_for_the_entire_overlap() {
    let (mut tree, root, parent) = padded_row(5, [8., 18.]);
    let mut first = block(Some(12.));
    first.column_style_mut().avoid_inside = true;
    first.margin[2] = LengthValue::Px(-3.);
    tree.insert(Some(parent), first);
    let mut next = contained(8.);
    next.column_style_mut().avoid_inside = true;
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    next.margin[0] = LengthValue::Px(-8.);
    let last = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 18 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, -8 * 64, w, 8 * 64)]);
}

#[test]
fn a_divisible_sibling_can_start_before_the_first_cut_and_continue_after_it() {
    let (mut tree, root, parent) = padded_row(3, [2., 13.]);
    let mut first = block(Some(15.));
    first.margin[2] = LengthValue::Px(-10.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(10.));
    next.margin[0] = LengthValue::Px(4.);
    let last = tree.insert(Some(parent), next);
    tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 17 * 64);
    assert_eq!(
        geometry(&job, id, last),
        [(0, 0, 11 * 64, w, 6 * 64), (1, w, 0, w, 4 * 64)]
    );
}

#[test]
fn the_end_decoration_can_belong_to_an_enclosing_block() {
    for (forced, margin, whole) in [(false, -2., false), (false, -2., true), (true, -12., false)] {
        let check = |end| {
            let (mut tree, root, outer) = padded_row(3, [2., 10.]);
            let inner = tree.insert(Some(outer), block(None));
            let mut first = block(Some(5.));
            first.margin[2] = LengthValue::Px(end);
            if forced {
                first.column_style_mut().breaks[1] = ColumnBreak::Force;
            }
            tree.insert(Some(inner), first);
            let next = if whole {
                contained(4.)
            } else {
                block(Some(4.))
            };
            let last = tree.insert(Some(inner), next);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            run(&mut job, root).0.map(|id| {
                (
                    job.arena().get(id).size.height.raw(),
                    geometry(&job, id, outer),
                    geometry(&job, id, last),
                )
            })
        };
        let w = 200 * 64;
        let h = 14 * 64;
        assert_eq!(
            check(0.),
            Ok((
                h,
                vec![(0, 0, 0, w, h), (1, w, 0, w, h)],
                vec![(0, w, 0, w, 4 * 64)],
            ))
        );
        assert_eq!(
            check(margin),
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "forced {forced}, contained {whole}"
        );
    }
}

#[test]
fn a_forced_break_can_leave_only_the_edges_of_the_unbroken_block() {
    for (count, padding, height, margin, mut next, after) in [
        (6, [0., 11.], 4., -25., contained(9.), false),
        (3, [5., 6.], 8., -19., block(Some(4.)), true),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let outer = if after {
            root
        } else {
            tree.insert(Some(root), block(None))
        };
        let mut style = block(None);
        style.padding[0] = LengthValue::Px(padding[0]);
        style.padding[2] = LengthValue::Px(padding[1]);
        let parent = tree.insert(Some(outer), style);
        tree.insert(Some(parent), force_after(block(Some(height)), margin));
        next.margin[0] = LengthValue::Px(4.);
        tree.insert(Some(parent), next);
        if after {
            tree.insert(Some(root), block(Some(12.)));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "block followed by a sibling {after}"
        );
    }
}

#[test]
fn a_maximum_can_leave_a_forced_overlap_unresolved_before_a_sibling() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(12.);
    tree.set_style(parent, style);
    tree.insert(Some(parent), force_after(block(Some(5.)), -12.));
    tree.insert(Some(parent), block(Some(4.)));
    tree.insert(Some(root), block(Some(0.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn a_child_avoiding_a_break_can_cover_the_entire_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(28.)));
    let outer = tree.insert(Some(root), block(None));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(3.);
    padded.padding[2] = LengthValue::Px(3.);
    let parent = tree.insert(Some(outer), padded);
    let mut first = block(Some(2.));
    first.margin[2] = LengthValue::Px(-13.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(24.));
    next.column_style_mut().avoid_inside = true;
    let last = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 24 * 64);
    assert_eq!(geometry(&job, id, parent), [(0, w, 4 * 64, w, 19 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, -4 * 64, w, 24 * 64)]);
}

#[test]
fn an_avoided_sibling_at_the_column_start_leaves_the_cut_to_the_next_child() {
    for (count, top, end, height, next_height, tail) in [(4, 6, 12, 3, 19, 1), (2, 5, 11, 8, 14, 0)]
    {
        let (mut tree, root, parent) = padded_row(count, [top as f32, end as f32]);
        let mut first = contained(height as f32);
        first.margin[2] = LengthValue::Px(-((top + height) as f32));
        let first = tree.insert(Some(parent), first);
        let mut next = block(Some(next_height as f32));
        next.column_style_mut().avoid_inside = true;
        let next = tree.insert(Some(parent), next);
        let last = tree.insert(Some(parent), block(Some(tail as f32)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let h = next_height * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), h);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, h), (1, w, 0, w, (tail + end) * 64)]
        );
        assert_eq!(
            geometry(&job, id, first),
            [(0, 0, top * 64, w, height * 64)]
        );
        assert_eq!(geometry(&job, id, next), [(0, 0, 0, w, h)]);
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, tail * 64)]);
    }
}

#[test]
fn an_avoided_sibling_can_cross_the_start_when_the_first_box_sets_the_height() {
    let (mut tree, root, parent) = padded_row(2, [4., 14.]);
    let mut first = contained(16.);
    first.margin[2] = LengthValue::Px(-30.);
    let first = tree.insert(Some(parent), first);
    let mut next = block(Some(20.));
    next.column_style_mut().avoid_inside = true;
    next.margin[0] = LengthValue::Px(-2.);
    let next = tree.insert(Some(parent), next);
    let last = tree.insert(Some(parent), block(Some(12.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    let h = 20 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), h);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, h), (1, w, 0, w, 16 * 64)]
    );
    assert_eq!(geometry(&job, id, first), [(0, 0, 4 * 64, w, 16 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 0, -10 * 64, w, h)]);
    assert_eq!(
        geometry(&job, id, last),
        [(0, 0, 10 * 64, w, 10 * 64), (1, w, 0, w, 2 * 64)]
    );
}

#[test]
fn a_later_leaf_cannot_resolve_an_overlap_that_outgrows_the_avoided_box() {
    let (mut tree, root, parent) = padded_row(3, [1., 11.]);
    let mut first = contained(13.);
    first.margin[2] = LengthValue::Px(-18.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(11.));
    next.margin[0] = LengthValue::Px(4.);
    next.column_style_mut().avoid_inside = true;
    tree.insert(Some(parent), next);
    tree.insert(Some(parent), block(Some(1.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}
