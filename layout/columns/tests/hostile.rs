//! Hostile trees and records: none panics, overflows the stack, or leaves
//! the session holding what it no longer needs.
use exact_layout::*;
use std::num::NonZeroU16;

fn block(height: Option<f32>) -> BoxStyle {
    BoxStyle {
        display: Display::Block,
        size: [
            LengthValue::Auto,
            height.map_or(LengthValue::Auto, LengthValue::Px),
        ],
        ..BoxStyle::default()
    }
}

fn container(count: u16, height: Option<f32>, fill: ColumnFill) -> BoxStyle {
    let mut style = BoxStyle {
        display: Display::Block,
        size: [
            LengthValue::Px(600.),
            height.map_or(LengthValue::Auto, LengthValue::Px),
        ],
        ..BoxStyle::default()
    };
    let columns = style.column_style_mut();
    columns.count = NonZeroU16::new(count);
    columns.fill = fill;
    columns.gap = LengthValue::Px(0.);
    style
}

fn registry() -> SolverRegistry {
    let mut registry = SolverRegistry::new(exact_layout_block::block_factory);
    exact_layout_block::register_block(&mut registry);
    exact_layout_columns::register_columns(&mut registry);
    registry
}

/// Lays out to completion: the root or the refusal, and the column cuts.
fn run(job: &mut LayoutJob, root: NodeKey) -> (Result<FragmentId, LayoutRefusal>, u32) {
    let space = ConstraintSpace::root(
        [
            Available::Definite(LayoutUnit::from_raw(600 * 64)),
            Available::MaxContent,
        ],
        EnvRevision(0),
    );
    job.start(root, space, Solver::Block).unwrap();
    let mut cuts = 0;
    loop {
        let mut budget = Budget::new(64);
        let poll = job.step(&mut budget);
        #[cfg(debug_assertions)]
        {
            cuts += budget.layout_work.column_answers;
        }
        match poll {
            Poll::Done(layout) => return (Ok(layout.root), cuts),
            Poll::Refused(reason) => return (Err(reason), cuts),
            Poll::Yielded => (),
            Poll::NeedsShaping(_) => panic!("no text here"),
        }
    }
}

const STACK: usize = 256 << 10;

/// A chain 1,000 boxes deep in one column, laid out on a 256 KiB stack:
/// the cut refuses past its depth by name instead of recursing.
#[test]
fn a_deep_chain_is_refused_by_name_on_a_small_stack() {
    deep_chain(1_000);
}

/// The same chain 100,000 boxes deep (block flow alone needs no more
/// stack).
#[test]
#[ignore = "hourly: a chain 100,000 boxes deep"]
fn a_chain_100_000_deep_is_refused_by_name_on_a_small_stack() {
    deep_chain(100_000);
}

fn deep_chain(depth: usize) {
    let outcome = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(2, Some(100.), ColumnFill::Auto));
            let mut parent = root;
            for _ in 0..depth {
                parent = tree.insert(Some(parent), block(None));
            }
            tree.insert(Some(parent), block(Some(10.)));
            let releases = LayoutReleases::default();
            let mut job = releases.job(1, 1, tree, registry());
            run(&mut job, root).0.map(|_| ())
        })
        .unwrap()
        .join()
        .expect("no stack overflow or panic");
    assert_eq!(
        outcome,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "boxes nested deeper than a cut visits"
        ))
    );
}

fn sequential(children: usize) -> (SimpleTree, NodeKey, Vec<NodeKey>) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
    let kids = (0..children)
        .map(|_| tree.insert(Some(root), block(Some(20.))))
        .collect();
    (tree, root, kids)
}

/// A record from another arena, one naming another node's content, one
/// for another container, and one whose continuations are truncated: each
/// is refused whole or ignored, and the layout equals a fresh one.
#[test]
fn foreign_stale_and_truncated_records_change_nothing() {
    let (tree, root, _) = sequential(8);
    let releases = LayoutReleases::default();
    let mut first = releases.job(1, 1, tree, registry());
    run(&mut first, root).0.unwrap();
    let record = (*first.arena().column_record(root).expect("a record")).clone();

    let (tree, root2, kids) = sequential(8);
    let releases = LayoutReleases::default();
    let mut second = releases.job(1, 1, tree, registry());
    // Another arena's ids: this arena holds none of them yet.
    assert!(!second
        .arena()
        .set_column_record(root2, Some(record.clone())));
    let fresh = run(&mut second, root2).0.unwrap();
    let fresh = canonicalize_fragment_tree(second.arena(), fresh);
    // Now the ids exist in this arena, but name other nodes' fragments.
    let mut wrong = (*second.arena().column_record(root2).unwrap()).clone();
    wrong.content = wrong.columns[0].pieces[0].fragment;
    assert!(!second.arena().set_column_record(root2, Some(wrong)));
    let mut elsewhere = (*second.arena().column_record(root2).unwrap()).clone();
    elsewhere.node = kids[0];
    assert!(!second.arena().set_column_record(root2, Some(elsewhere)));
    // Truncated continuations: installed, then never trusted.
    let mut truncated = (*second.arena().column_record(root2).unwrap()).clone();
    for column in &mut truncated.columns {
        if let Some(bytes) = &mut column.next {
            bytes.truncate(bytes.len() - 3);
        }
    }
    assert!(second.arena().set_column_record(root2, Some(truncated)));
    assert_eq!(
        second.write(move |t| {
            let mut style = t.style(kids[7]).clone();
            style.size[1] = LengthValue::Px(20.);
            t.set_style(kids[7], style);
        }),
        WriteDisposition::Applied
    );
    let (again, cuts) = run(&mut second, root2);
    let again = canonicalize_fragment_tree(second.arena(), again.unwrap());
    assert_eq!(again.fragments.len(), fresh.fragments.len());
    if cfg!(debug_assertions) {
        assert_eq!(cuts, 8, "every column is cut again");
    }
}

/// A container mounted, laid out and removed 100 times: its record goes
/// with it, so what the session retains does not grow.
#[test]
fn a_removed_container_leaves_no_record_behind() {
    mount_and_remove(100);
}

/// The same over 10,000 rounds.
#[test]
#[ignore = "hourly: 10,000 mount and remove rounds"]
fn a_container_removed_10_000_times_leaves_no_record_behind() {
    mount_and_remove(10_000);
}

/// Samples what the session retains at five evenly spaced rounds.
fn mount_and_remove(rounds: usize) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, block(None));
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let mut retained = Vec::new();
    for round in 0..rounds {
        let (tx, rx) = std::sync::mpsc::channel();
        assert_eq!(
            job.write(move |t| {
                let node = t.insert(Some(root), container(3, Some(20.), ColumnFill::Auto));
                for _ in 0..6 {
                    t.insert(Some(node), block(Some(20.)));
                }
                tx.send(node).unwrap();
            }),
            WriteDisposition::Applied
        );
        let node = rx.recv().unwrap();
        run(&mut job, root).0.unwrap();
        assert!(job.arena().column_record(node).is_some());
        assert_eq!(
            job.write(move |t| t.remove(node)),
            WriteDisposition::Applied
        );
        assert!(job.arena().column_record(node).is_none(), "round {round}");
        run(&mut job, root).0.unwrap();
        while job.drain_releases(1 << 20) > 0 {}
        if round % (rounds / 4) == 0 || round == rounds - 1 {
            retained.push((round, job.arena().fragment_count()));
        }
    }
    println!("fragments retained (round, count): {retained:?}");
    assert_eq!(retained.len(), 5, "{retained:?}");
    assert!(
        retained.windows(2).all(|w| w[1].1 <= w[0].1),
        "{retained:?}"
    );
}

/// A container that stops establishing columns drops its record.
#[test]
fn a_container_that_stops_establishing_columns_drops_its_record() {
    let (tree, root, _) = sequential(8);
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    run(&mut job, root).0.unwrap();
    assert!(job.arena().column_record(root).is_some());
    assert_eq!(
        job.write(move |t| {
            let mut style = t.style(root).clone();
            style.block = None;
            t.set_style(root, style);
        }),
        WriteDisposition::Applied
    );
    assert!(job.arena().column_record(root).is_none());
}

/// Balancing many columns: every probe cut is a charged step, counted, and
/// the search ends with a fit or a refusal by name.
#[test]
fn a_balance_of_many_columns_is_charged_cut_by_cut() {
    balance([16, 128]);
}

/// The same over thousands of columns.
#[test]
#[ignore = "hourly: balancing 256 and 2,048 columns"]
fn a_balance_of_thousands_of_columns_is_charged_cut_by_cut() {
    balance([256, 2048]);
}

fn balance(counts: [u16; 2]) {
    for count in counts {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        for _ in 0..count {
            tree.insert(Some(root), block(Some(9.)));
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let (outcome, cuts) = run(&mut job, root);
        println!(
            "{count} columns: {:?}, {cuts} cuts",
            outcome.as_ref().map(|_| ())
        );
        let height = outcome.map(|id| job.arena().get(id).size.height);
        assert_eq!(height, Ok(LayoutUnit::from_raw(9 * 64)));
        if cfg!(debug_assertions) {
            // One run cut, one probe of `count` columns, `count` published.
            assert!(cuts <= 2 * u32::from(count) + 2, "{cuts}");
        }
    }
}

/// A multi-column container whose only content is its own text is refused
/// by name, not published empty.
#[test]
fn a_container_with_only_its_own_text_is_refused() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.set_text(root, "hello world".into());
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let space = ConstraintSpace::root(
        [
            Available::Definite(LayoutUnit::from_raw(600 * 64)),
            Available::MaxContent,
        ],
        EnvRevision(0),
    );
    job.start(root, space, Solver::Block).unwrap();
    let outcome = loop {
        match job.step(&mut Budget::new(64)) {
            Poll::Yielded => (),
            Poll::NeedsShaping(batch) => {
                for (ticket, input) in batch.requests {
                    let shaped = DeterministicShaper::default().shape(&input.request());
                    job.deliver_shaping(ticket, Ok(shaped)).unwrap();
                }
            }
            Poll::Done(_) => break Ok(()),
            Poll::Refused(reason) => break Err(reason),
        }
    };
    assert_eq!(
        outcome,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "the multi-column container's own text"
        ))
    );
}

/// B7: a tall first child, a second lifted by a negative margin to end
/// before the first does, and a third: the column that starts inside the
/// first child still holds its piece. Pieces of the first child: 2.
#[test]
fn an_earlier_sibling_that_reaches_a_column_keeps_its_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(50.), ColumnFill::Auto));
    let a = tree.insert(Some(root), block(Some(100.)));
    let mut b = block(Some(10.));
    b.margin[0] = LengthValue::Px(-80.);
    tree.insert(Some(root), b);
    let mut c = block(Some(10.));
    c.margin[0] = LengthValue::Px(50.);
    tree.insert(Some(root), c);
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let pieces = job
        .arena()
        .get(id)
        .children
        .iter()
        .filter(|p| job.arena().get(p.fragment).node == a)
        .count();
    assert_eq!(pieces, 2);
}

/// Automatic insets use the cut that contains the static position. Definite
/// insets are relative to the container and read no column starts.
/// The first break cuts the first box, and the second box, which does not divide, starts 20px above
/// that break. The cuts would place it in the first column and again in the third. Chromium places it
/// once, in the second, and Firefox in the third.
#[test]
fn a_box_that_starts_beside_the_rest_of_a_cut_one_is_refused() {
    let lay = |margin| {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(45.), ColumnFill::Auto));
        let mut first = block(Some(60.));
        first.margin[2] = LengthValue::Px(margin);
        tree.insert(Some(root), first);
        let mut second = block(Some(80.));
        second.overflow = [Overflow::Hidden; 2];
        tree.insert(Some(root), second);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        run(&mut job, root).0
    };
    assert!(lay(0.).is_ok());
    assert_eq!(
        lay(-35.),
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn a_static_position_uses_the_cut_that_contains_it() {
    for count in [16u16, 128] {
        for automatic in [true, false] {
            let mut tree = SimpleTree::default();
            let mut style = container(count, Some(40.), ColumnFill::Auto);
            style.position = Position::Relative;
            let root = tree.insert(None, style);
            let height = f32::from(count) * 40. - 20.;
            tree.insert(Some(root), block(Some(height)));
            let mut absolute = block(Some(10.));
            absolute.position = Position::Absolute;
            if !automatic {
                absolute.inset[0] = LengthValue::Px(5.);
                absolute.inset[3] = LengthValue::Px(5.);
            }
            let child = tree.insert(Some(root), absolute);
            let releases = LayoutReleases::default();
            let mut job = releases.job(1, 1, tree, registry());
            job.start(root, ConstraintSpace::default(), Solver::Block)
                .unwrap();
            let start = std::time::Instant::now();
            #[cfg(debug_assertions)]
            let mut probes = 0;
            let frame = loop {
                let mut budget = Budget::new(64);
                let result = job.step(&mut budget);
                #[cfg(debug_assertions)]
                {
                    probes += budget.layout_work.column_static_probes;
                }
                match result {
                    Poll::Done(accepted) => break job.arena().get(accepted.root),
                    Poll::Yielded => (),
                    other => panic!("{other:?}"),
                }
            };
            let pos = frame
                .children
                .iter()
                .find(|c| job.arena().get(c.fragment).node == child)
                .unwrap()
                .offset;
            let (x, y) = if automatic {
                (600. - 600. / f64::from(count), 20.)
            } else {
                (5., 5.)
            };
            assert_eq!((pos.x.to_f64(), pos.y.to_f64()), (x, y));
            #[cfg(debug_assertions)]
            {
                let bound = if automatic { count.ilog2() + 1 } else { 0 };
                println!(
                    "{count} columns, automatic {automatic}, {probes} probes, {:?}",
                    start.elapsed()
                );
                assert!(probes <= bound);
                if automatic {
                    let record = job.arena().column_record(root).unwrap();
                    let mut linear = 0;
                    let at = record
                        .columns
                        .iter()
                        .take_while(|r| {
                            linear += 1;
                            r.start.to_f64() < f64::from(height)
                        })
                        .count()
                        - 1;
                    assert_eq!(at + 1, usize::from(count));
                    assert!(linear > bound);
                }
            }
            let _ = start;
        }
    }
}

/// A8: two 25 px blocks in four balanced columns, the second
/// `break-before: avoid`: balancing grows past the avoided break to keep
/// them together, as the pinned browser does (50 px, not 25 px).
#[test]
fn balancing_grows_past_a_broken_avoid_rule() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(25.)));
    let mut second = block(Some(25.));
    second.column_style_mut().breaks[0] = ColumnBreak::Avoid;
    tree.insert(Some(root), second);
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(
        job.arena().get(id).size.height,
        LayoutUnit::from_raw(50 * 64)
    );
}

#[test]
fn size_containment_keeps_a_block_whole_in_columns() {
    for (height, fill, initial) in [
        (None, ColumnFill::Balance, 12),
        (Some(15.), ColumnFill::Auto, 15),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, height, fill));
        let child = tree.insert(Some(root), block(Some(36.)));
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), initial * 64);
        assert_eq!(job.arena().get(id).children.len(), 3);
        assert_eq!(
            job.write(move |tree| {
                let mut style = tree.style(child).clone();
                style.size_containment_mut();
                tree.set_style(child, style);
            }),
            WriteDisposition::Applied
        );
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(
            columns.size.height.to_f64(),
            f64::from(height.unwrap_or(36.))
        );
        assert_eq!(columns.children.len(), 1);
        let piece = job.arena().get(columns.children.get(0).unwrap().fragment);
        assert_eq!(piece.size.height.to_f64(), 36.);
    }
}

#[test]
fn size_containment_stops_break_propagation_at_the_box() {
    for force_on_box in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(60.), ColumnFill::Auto));
        tree.insert(Some(root), block(Some(10.)));
        let mut outer = block(Some(36.));
        outer.size_containment_mut();
        let mut inner = block(Some(16.));
        let forced = if force_on_box { &mut outer } else { &mut inner };
        forced.column_style_mut().breaks[0] = ColumnBreak::Force;
        let child = tree.insert(Some(root), outer);
        tree.insert(Some(child), inner);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        let at = columns.children.get(1).unwrap().offset;
        let expected = if force_on_box { (150., 0.) } else { (0., 10.) };
        assert_eq!((at.x.to_f64(), at.y.to_f64()), expected);
    }
}

#[test]
fn size_containment_keeps_positioned_content_in_one_column() {
    for (parent_contained, child_contained, width, height, expected) in [
        (
            true,
            false,
            LengthValue::Percent(0.5),
            18.,
            &[(0., 20., 100., 18.)][..],
        ),
        (
            false,
            true,
            LengthValue::Px(40.),
            18.,
            &[(200., 5., 40., 18.)],
        ),
        (
            false,
            true,
            LengthValue::Px(40.),
            33_554_420.,
            &[(200., 5., 40., 33_554_420.)],
        ),
        (
            false,
            false,
            LengthValue::Px(40.),
            18.,
            &[(200., 5., 40., 10.), (400., 0., 40., 8.)],
        ),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
        let mut relative = block(Some(36.));
        relative.position = Position::Relative;
        if parent_contained {
            relative.size_containment_mut();
        }
        let parent = tree.insert(Some(root), relative);
        let mut absolute = block(Some(height));
        absolute.position = Position::Absolute;
        absolute.inset[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        absolute.size[0] = width;
        if child_contained {
            absolute.size_containment_mut();
        }
        let child = tree.insert(Some(parent), absolute);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let mut pieces = Vec::new();
        for p in job.arena().get(id).children.iter() {
            let f = job.arena().get(p.fragment);
            assert_eq!(f.node, parent);
            for c in f.children.iter() {
                let item = job.arena().get(c.fragment);
                assert_eq!(item.node, child);
                pieces.push((
                    (p.offset.x + c.offset.x).to_f64(),
                    (p.offset.y + c.offset.y).to_f64(),
                    item.size.width.to_f64(),
                    item.size.height.to_f64(),
                ));
            }
        }
        assert_eq!(pieces, expected);
    }
}

#[test]
fn size_containment_balances_with_the_edges_that_cannot_break_away() {
    for (display, count, margin, start, end, heights, expected) in [
        (Display::Block, 3, 0., 9., 13., &[36.][..], 58),
        (Display::FlowRoot, 3, 0., 9., 13., &[36.], 58),
        (Display::InlineBlock, 3, 0., 9., 13., &[36., 15.], 45),
        (Display::Block, 3, 0., 9., 13., &[36., 15.], 45),
        (Display::Block, 3, 0., 9., 13., &[15., 36.], 49),
        (Display::Block, 4, 16., 0., 0., &[36., 15.], 52),
        (Display::Block, 2, 0., 9., 13., &[20., 20., 20.], 49),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(count, None, ColumnFill::Balance);
        columns.display = display;
        let root = tree.insert(None, columns);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[0] = LengthValue::Px(start);
        wrapper.padding[2] = LengthValue::Px(end);
        let parent = tree.insert(Some(root), wrapper);
        for &height in heights {
            let mut child = block(Some(height));
            child.size_containment_mut();
            tree.insert(Some(parent), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            expected * 64,
            "{display:?} {heights:?}"
        );
    }
}

#[test]
fn size_containment_keeps_only_the_outer_edges_on_each_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut parent = root;
    for (start, end) in [(5., 12.), (2., 3.)] {
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(start);
        wrapper.padding[2] = LengthValue::Px(end);
        parent = tree.insert(Some(parent), wrapper);
    }
    for height in [20., 22.] {
        let mut child = block(Some(height));
        child.size_containment_mut();
        tree.insert(Some(parent), child);
    }
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    assert_eq!(row.size.height.raw(), 37 * 64);
    assert_eq!(row.children.len(), 2);
}

#[test]
fn size_containment_measures_from_the_row_after_a_spanner() {
    for (margin, heights, expected) in [
        (20., &[36.][..], 88),
        (20., &[36., 15.], 75),
        (-9., &[36.], 59),
        (-9., &[15., 36.], 59),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut spanner = block(Some(10.));
        spanner.column_style_mut().spans_all = true;
        tree.insert(Some(root), spanner);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[0] = LengthValue::Px(9.);
        wrapper.padding[2] = LengthValue::Px(13.);
        let parent = tree.insert(Some(root), wrapper);
        for &height in heights {
            let mut child = block(Some(height));
            child.size_containment_mut();
            tree.insert(Some(parent), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(columns.size.height.raw(), expected * 64);
        let piece = columns.children.get(1).unwrap();
        assert_eq!(job.arena().get(piece.fragment).node, parent);
        assert_eq!(piece.offset.y.to_f64(), 10. + f64::from(margin));
    }
}

#[test]
fn a_negative_margin_can_lift_a_whole_block_above_the_row_after_a_spanner() {
    for (fill, height, nested, expected) in [
        (ColumnFill::Auto, Some(60.), false, 60.),
        (ColumnFill::Balance, None, false, 15.),
        (ColumnFill::Auto, Some(60.), true, 60.),
        (ColumnFill::Balance, None, true, 15.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, height, fill));
        let mut spanner = block(Some(10.));
        spanner.column_style_mut().spans_all = true;
        spanner.margin[2] = LengthValue::Px(5.);
        tree.insert(Some(root), spanner);
        let mut child = block(Some(5.));
        child.size_containment_mut();
        child.margin[0] = LengthValue::Px(-7.);
        let parent = if nested {
            tree.insert(Some(root), block(None))
        } else {
            root
        };
        let node = tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(columns.size.height.to_f64(), expected);
        assert_eq!(columns.children.len(), 2);
        let piece = columns.children.get(1).unwrap();
        let fragment = job.arena().get(piece.fragment);
        assert_eq!(fragment.node, if nested { parent } else { node });
        assert_eq!(piece.offset.y.to_f64(), 8.);
        assert_eq!(fragment.size.height.to_f64(), 5.);
    }
}

#[test]
fn size_containment_keeps_the_margin_after_a_forced_break_with_the_end_padding() {
    for (before, margin, nested, expected) in [
        (0., 20., false, 69.),
        (0., 20., true, 77.),
        (0., -9., false, 40.),
        (0., -9., true, 48.),
        (20., -9., false, 40.),
        (20., -30., false, 19.5),
        (5., -30., false, 19.),
        (-20., 25., false, 74.),
        (-30., -9., false, 40.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(9.);
        wrapper.padding[2] = LengthValue::Px(13.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.margin[2] = LengthValue::Px(before);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut next = block(None);
        next.margin[0] = LengthValue::Px(margin);
        if nested {
            next.padding[0] = LengthValue::Px(3.);
            next.padding[2] = LengthValue::Px(5.);
            let inner = tree.insert(Some(parent), next);
            let mut child = block(Some(36.));
            child.size_containment_mut();
            tree.insert(Some(inner), child);
        } else {
            next.size[1] = LengthValue::Px(36.);
            next.size_containment_mut();
            tree.insert(Some(parent), next);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(
            row.size.height.to_f64(),
            expected,
            "{before} {margin} {nested}"
        );
        assert_eq!(row.children.len(), 2);
        let continuation = row.children.get(1).unwrap();
        assert_eq!(continuation.offset.y, LayoutUnit::ZERO);
        let second = job.arena().get(continuation.fragment);
        assert_eq!(
            second.children.get(0).unwrap().offset.y.to_f64(),
            f64::from(margin)
        );
    }
}

#[test]
fn forced_breaks_advance_even_when_the_next_column_starts_earlier() {
    for (end, start) in [(-20., 0.), (0., -20.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        for (i, height) in [10., 15., 20.].into_iter().enumerate() {
            let mut child = block(Some(height));
            child.size_containment_mut();
            if i < 2 {
                child.column_style_mut().breaks[1] = ColumnBreak::Force;
            }
            if i == 1 {
                child.margin[0] = LengthValue::Px(start);
                child.margin[2] = LengthValue::Px(end);
            }
            tree.insert(Some(root), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), 20.);
        let offsets: Vec<_> = row
            .children
            .iter()
            .map(|c| (c.offset.x.to_f64(), c.offset.y.to_f64()))
            .collect();
        assert_eq!(offsets, [(0., 0.), (200., f64::from(start)), (400., 0.)]);
    }
}

#[test]
fn the_last_margin_contributes_to_the_balancing_estimate() {
    for (force, expected) in [(false, 25.), (true, 40.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut first = block(Some(10.));
        first.size_containment_mut();
        if force {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(root), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[2] = LengthValue::Px(20.);
        tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), expected);
    }
}

#[test]
fn a_nested_break_keeps_the_children_on_each_side_in_tree_order() {
    for (margin, end_padding) in [(-15., 0.), (0., 10.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(end_padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        let start = tree.insert(Some(parent), first);
        let mut next = block(Some(15.));
        next.size_containment_mut();
        next.margin[0] = LengthValue::Px(margin);
        if end_padding > 0. {
            next.margin[2] = LengthValue::Px(-30.);
        }
        let lifted = tree.insert(Some(parent), next);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.column_style_mut().breaks[0] = ColumnBreak::Force;
        let end = tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), 20.);
        assert_eq!(row.children.len(), 3);
        for (i, node, y) in [(0, start, 0.), (1, lifted, margin)] {
            let c = row.children.get(i).unwrap();
            assert_eq!(c.offset.x.to_f64(), 200. * i as f64);
            let part = job.arena().get(c.fragment);
            assert_eq!(part.node, parent);
            assert_eq!(part.children.len(), 1);
            let piece = part.children.get(0).unwrap();
            assert_eq!(job.arena().get(piece.fragment).node, node);
            assert_eq!(piece.offset.y.to_f64(), f64::from(y));
            if i == 1 {
                assert_eq!(part.size.height.to_f64(), f64::from(end_padding));
            }
        }
        let c = row.children.get(2).unwrap();
        assert_eq!(job.arena().get(c.fragment).node, end);
        assert_eq!(c.offset.x.to_f64(), 400.);
    }
}

#[test]
fn balancing_measures_the_run_before_a_negative_margin_at_a_forced_break() {
    for (prefix, padding, expected) in [(false, 5., 15.), (true, 0., 30.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        if prefix {
            let mut first = block(Some(10.));
            first.size_containment_mut();
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(root), first);
        }
        let mut sibling = block(Some(if prefix { 20. } else { 10. }));
        sibling.size_containment_mut();
        tree.insert(Some(root), sibling);
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.margin[2] = LengthValue::Px(-30.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut last = block(Some(15.));
        last.size_containment_mut();
        tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), expected);
    }
}

#[test]
fn lifted_siblings_keep_the_break_before_a_size_contained_block() {
    for (force, before, after, expected, offset) in [
        (false, 0., 25., 40., 0.),
        (true, 0., 25., 65., 25.),
        (true, -30., -9., 31., -9.),
        (true, -30., 0., 40., 0.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.margin[0] = LengthValue::Px(-20.);
        first.margin[2] = LengthValue::Px(before);
        if force {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), first);
        let mut last = block(Some(30.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(after);
        let node = tree.insert(Some(parent), last);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), expected);
        assert_eq!(row.children.len(), 2);
        let second = job.arena().get(row.children.get(1).unwrap().fragment);
        let piece = second.children.get(0).unwrap();
        assert_eq!(job.arena().get(piece.fragment).node, node);
        assert_eq!(piece.offset.y.to_f64(), offset);
    }
}

#[test]
fn size_containment_counts_the_part_below_the_column_start() {
    for (padding, margin, height, child_margin, expected) in [
        ([0., 22.], 10., 17., [-12., 11.], 48),
        ([0., 22.], 10., 17., [-32., 11.], 28),
        ([0., 22.], 10., 17., [-42., 11.], 22),
        ([7., 20.], 1., 40., [-10., 12.], 70),
        ([0., 0.], 2., 19., [-8., 0.], 13),
        ([5., 0.], 3., 15., [-30., 0.], 8),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(padding[0]);
        wrapper.padding[2] = LengthValue::Px(padding[1]);
        wrapper.margin[0] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), wrapper);
        let mut child = block(Some(height));
        child.size_containment_mut();
        child.margin[0] = LengthValue::Px(child_margin[0]);
        child.margin[2] = LengthValue::Px(child_margin[1]);
        tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
    }
}

#[test]
fn lifted_contents_leave_their_enclosing_decoration_in_the_column() {
    for (nested, scroll) in [(true, false), (false, true)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(22.);
        wrapper.margin[0] = LengthValue::Px(-32.);
        let parent = tree.insert(Some(root), wrapper);
        let parent = if nested {
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        let mut child = block(Some(17.));
        if scroll {
            child.overflow = [Overflow::Hidden; 2];
        } else {
            child.size_containment_mut();
        }
        tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            22 * 64,
            "{nested} {scroll}"
        );
    }
}

#[test]
fn a_fully_lifted_block_still_needs_room_for_each_decoration() {
    for (depth, start, end, expected) in [
        (1, 14., 11., Some(14)),
        (8, 0., 22., Some(22)),
        (1, 0., 0., Some(0)),
        (72, 0., 22., None),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(-70.);
        let mut parent = tree.insert(Some(root), wrapper);
        for _ in 1..depth {
            parent = tree.insert(Some(parent), block(None));
        }
        let mut inner = block(None);
        inner.padding[0] = LengthValue::Px(start);
        inner.padding[2] = LengthValue::Px(end);
        let inner = tree.insert(Some(parent), inner);
        let mut child = block(Some(17.));
        child.size_containment_mut();
        tree.insert(Some(inner), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if let Some(height) = expected {
            assert_eq!(
                job.arena().get(result.unwrap()).size.height.raw(),
                height * 64
            );
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "boxes nested deeper than a cut visits"
                ))
            );
        }
    }
}

#[test]
fn size_containment_overflow_can_share_space_with_an_outer_edge() {
    for (height, maximum, padding, expected) in [
        (None, LengthValue::Px(50.), 20., 80),
        (None, LengthValue::Px(50.), 40., 90),
        (Some(50.), LengthValue::Auto, 40., 90),
        (Some(0.), LengthValue::Auto, 40., 80),
        (Some(81.), LengthValue::Auto, 40., 80),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), outer);
        let mut inner = block(height);
        inner.max_size[1] = maximum;
        let inner = tree.insert(Some(parent), inner);
        let mut child = block(Some(80.));
        child.size_containment_mut();
        tree.insert(Some(inner), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            expected * 64,
            "{height:?} {maximum:?} {padding}"
        );
    }
}

fn balance_with_end_margin(mut wrapper: BoxStyle, first: Option<f32>, margin: f32) -> LayoutUnit {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    wrapper.margin[0] = LengthValue::Px(14.);
    wrapper.padding[0] = LengthValue::Px(4.);
    wrapper.padding[2] = LengthValue::Px(7.);
    let parent = tree.insert(Some(root), wrapper);
    if let Some(height) = first {
        let mut sibling = block(Some(height));
        sibling.size_containment_mut();
        tree.insert(Some(parent), sibling);
    }
    let mut child = block(Some(29.));
    child.size_containment_mut();
    child.margin[0] = LengthValue::Px(margin);
    child.margin[2] = LengthValue::Px(12.);
    tree.insert(Some(parent), child);
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    job.arena().get(id).size.height
}

#[test]
fn size_containment_can_drop_an_adjoining_margin_at_a_sibling_break() {
    for (height, minimum, margin, expected) in [
        (None, LengthValue::Px(41.), 4., 29),
        (Some(31.), LengthValue::Auto, 0., 29),
        (None, LengthValue::Px(17.), 4., 48),
    ] {
        let mut wrapper = block(height);
        wrapper.min_size[1] = minimum;
        let balanced = balance_with_end_margin(wrapper, Some(8.), margin);
        assert_eq!(balanced.raw(), expected * 64, "{height:?} {minimum:?}");
    }
}

#[test]
fn size_containment_keeps_in_flow_margins_but_not_the_wrappers_free_space() {
    use BoxSizing::{BorderBox, ContentBox};
    use LengthValue::{Auto, Px};
    for (sizing, height, minimum, expected) in [
        (ContentBox, None, Auto, 70),
        (ContentBox, None, Px(0.), 70),
        (ContentBox, None, Px(17.), 70),
        (ContentBox, None, Px(33.), 70),
        (ContentBox, None, Px(34.), 51),
        (BorderBox, None, Px(44.), 70),
        (BorderBox, None, Px(45.), 51),
        (ContentBox, Some(4.), Auto, 29),
        (ContentBox, Some(5.), Auto, 51),
        (ContentBox, Some(90.), Auto, 51),
        (ContentBox, None, Px(90.), 51),
    ] {
        let mut wrapper = block(height);
        wrapper.box_sizing = sizing;
        wrapper.min_size[1] = minimum;
        let balanced = balance_with_end_margin(wrapper, None, 4.);
        assert_eq!(
            balanced.raw(),
            expected * 64,
            "{sizing:?} {height:?} {minimum:?}"
        );
    }
}

#[test]
fn each_positioned_column_piece_searches_once() {
    for count in [16u16, 128] {
        for positioned in [false, true] {
            let mut t = SimpleTree::default();
            let root = t.insert(None, container(count, Some(40.), ColumnFill::Auto));
            t.insert(Some(root), block(Some((f32::from(count) - 1.) * 40.)));
            let mut container = block(Some(40.));
            container.position = Position::Relative;
            let p = t.insert(Some(root), container);
            let mut child = block(Some(6.));
            if positioned {
                child.position = Position::Absolute;
                child.inset[0] = LengthValue::Px(38.);
                child.inset[3] = LengthValue::Px(2.);
            }
            let c = t.insert(Some(p), child);
            let releases = LayoutReleases::default();
            let mut job = releases.job(1, 1, t, registry());
            let space = ConstraintSpace::root(
                [
                    Available::Definite(LayoutUnit::from_raw(600 * 64)),
                    Available::MaxContent,
                ],
                EnvRevision(0),
            );
            job.start(root, space.clone(), Solver::Block).unwrap();
            let start = std::time::Instant::now();
            #[cfg(debug_assertions)]
            let (mut probes, mut parts) = (0, 0);
            let accepted = loop {
                let mut b = Budget::new(64);
                let poll = job.step(&mut b);
                #[cfg(debug_assertions)]
                {
                    probes += b.layout_work.column_position_probes;
                    parts += b.layout_work.column_position_pieces;
                }
                match poll {
                    Poll::Done(a) => break a.root,
                    Poll::Yielded => (),
                    e => panic!("{e:?}"),
                }
            };
            let root_fragment = job.arena().get(accepted);
            let parent = root_fragment
                .children
                .iter()
                .map(|p| job.arena().get(p.fragment))
                .find(|f| f.node == p)
                .unwrap();
            let sizes = parent
                .children
                .iter()
                .map(|p| job.arena().get(p.fragment))
                .filter(|f| f.node == c)
                .map(|f| f.size.height.to_f64())
                .collect::<Vec<_>>();
            assert_eq!(sizes, if positioned { vec![2., 4.] } else { vec![6.] });
            #[cfg(debug_assertions)]
            {
                let pieces = if positioned { 2 } else { 0 };
                let bound = pieces * (count.ilog2() + 1);
                println!("{count} columns, positioned {positioned}, {parts} pieces, {probes} probes, {:?}",start.elapsed());
                assert!(parts == pieces && probes <= bound);
                if positioned {
                    // A scan through the row for each output reads every prior
                    // cut even though only two positioned pieces changed.
                    let record = job.arena().column_record(root).unwrap();
                    let scanned = record
                        .columns
                        .iter()
                        .filter(|r| r.start.to_f64() <= f64::from(count) * 40.)
                        .count();
                    assert_eq!(scanned, usize::from(count));
                    assert!(scanned as u32 > bound);
                }
            }
            let _ = start;
        }
    }
}

#[test]
fn positioned_continuations_survive_restart_and_refusal() {
    let scene = |align| {
        let mut tree = SimpleTree::default();
        let mut outer = container(3, Some(60.), ColumnFill::Balance);
        outer.align_content = align;
        let root = tree.insert(None, outer);
        tree.insert(Some(root), block(Some(20.)));
        let mut relative = block(Some(82.));
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut abs = block(Some(79.));
        abs.position = Position::Absolute;
        abs.inset[0] = LengthValue::Px(11.);
        abs.inset[3] = LengthValue::Px(3.);
        abs.size[0] = LengthValue::Px(5.);
        let child = tree.insert(Some(parent), abs);
        tree.insert(Some(root), block(Some(15.)));
        (
            LayoutReleases::default().into_job(1, 1, tree, registry()),
            root,
            child,
        )
    };
    let geometry = |job: &LayoutJob, id, node| {
        let mut pending = vec![(id, LayoutPoint::default())];
        let mut pieces = Vec::new();
        while let Some((id, at)) = pending.pop() {
            let f = job.arena().get(id);
            if f.node == node {
                pieces.push((
                    f.index,
                    at.x.raw(),
                    at.y.raw(),
                    f.size.width.raw(),
                    f.size.height.raw(),
                ));
            }
            for p in f.children.iter() {
                pending.push((
                    p.fragment,
                    LayoutPoint {
                        x: at.x + p.offset.x,
                        y: at.y + p.offset.y,
                    },
                ));
            }
        }
        pieces.sort();
        pieces
    };
    let (mut live, root, child) = scene(AlignContent::Start);
    let first = run(&mut live, root).0.unwrap();
    let start = geometry(&live, first, child);
    assert_eq!(
        live.write(move |tree| {
            let mut s = tree.style(root).clone();
            s.align_content = AlignContent::End;
            tree.set_style(root, s);
        }),
        WriteDisposition::Applied
    );
    live.start(root, ConstraintSpace::default(), Solver::Block)
        .unwrap();
    assert!(matches!(live.step(&mut Budget::new(1)), Poll::Yielded));
    live.cancel();
    assert_eq!(live.accepted_root(), Some(first));
    let settled = run(&mut live, root).0.unwrap();
    let (mut fresh, r, c) = scene(AlignContent::End);
    let cold = run(&mut fresh, r).0.unwrap();
    let end = geometry(&live, settled, child);
    assert_eq!(end.len(), 3);
    assert_ne!(start, end);
    assert_eq!(end, geometry(&fresh, cold, c));
    assert_eq!(
        live.write(move |tree| {
            let mut s = tree.style(child).clone();
            s.padding[3] = LengthValue::Px(2.);
            tree.set_style(child, s);
        }),
        WriteDisposition::Applied
    );
    assert_eq!(
        run(&mut live, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "positioned contents across a column boundary"
        ))
    );
    assert_eq!(live.accepted_root(), Some(settled));
    assert_eq!(geometry(&live, settled, child), end);
}

/// An empty block supplies its placed origin once, regardless of how many
/// retained column starts precede it.
#[test]
#[ignore = "hourly: static anchors with and without retained columns"]
fn a_static_anchor_uses_its_published_parent() {
    for count in [16u16, 128] {
        for positioned in [false, true] {
            let mut t = SimpleTree::default();
            let mut style = container(count, Some(40.), ColumnFill::Auto);
            style.position = Position::Relative;
            let root = t.insert(None, style);
            t.insert(Some(root), block(Some(f32::from(count - 1) * 40. + 15.)));
            let parent = t.insert(Some(root), block(Some(0.)));
            let mut child = block(Some(0.));
            if positioned {
                child.position = Position::Absolute;
            }
            let child = t.insert(Some(parent), child);
            let releases = LayoutReleases::default();
            let mut job = releases.job(1, 1, t, registry());
            job.start(root, ConstraintSpace::default(), Solver::Block)
                .unwrap();
            let now = std::time::Instant::now();
            let mut charges = 0;
            let id = loop {
                let mut b = Budget::new(64);
                let p = job.step(&mut b);
                #[cfg(debug_assertions)]
                {
                    charges += b.layout_work.column_static_anchors;
                }
                match p {
                    Poll::Done(a) => break a.root,
                    Poll::Yielded => (),
                    e => panic!("{e:?}"),
                }
            };
            let root = job.arena().get(id);
            let p = root
                .children
                .iter()
                .find(|c| job.arena().get(c.fragment).node == parent)
                .unwrap();
            if positioned {
                let abs = root
                    .children
                    .iter()
                    .find(|c| job.arena().get(c.fragment).node == child)
                    .unwrap();
                assert_eq!(abs.offset, p.offset);
            }
            let bound = 2 * u32::from(positioned);
            if cfg!(debug_assertions) {
                assert_eq!(charges, bound);
                if positioned {
                    let scan = root
                        .children
                        .iter()
                        .take_while(|c| job.arena().get(c.fragment).node != parent)
                        .count();
                    assert!(scan as u32 > bound);
                }
            }
            println!(
                "{count} tracks, positioned {positioned}: {charges} anchor operations, {:?}",
                now.elapsed()
            );
        }
    }
}

#[test]
#[ignore = "hourly: leading margin balancing and retained answers"]
fn a_leading_margin_does_not_probe_each_missing_pixel() {
    for distance in [128, 1024] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut style = block(Some(1.));
        style.margin[0] = LengthValue::Px(distance as f32);
        tree.insert(Some(root), style);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let now = std::time::Instant::now();
        let (frame, cuts) = run(&mut job, root);
        let frame = job.arena().get(frame.unwrap());
        assert!(frame.size.height.to_f64() > f64::from(distance));
        if cfg!(debug_assertions) {
            // One run, at most three trial cuts and three published cuts, plus the initial height.
            let bound = 8;
            assert!(cuts <= bound, "{cuts}");
            let mut height = (distance + 1) / 3;
            let mut probes = 0;
            while height <= distance {
                height += 1;
                probes += 1;
            }
            assert!(probes > bound);
        }
        println!("{distance}px margin: {cuts} cuts, {:?}", now.elapsed());
    }
}
