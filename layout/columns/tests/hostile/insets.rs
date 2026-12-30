use super::*;

fn from_bottom(height: f32, inset: f32) -> BoxStyle {
    let mut style = block(Some(height));
    style.position = Position::Absolute;
    style.size[0] = LengthValue::Px(20.);
    style.inset[2] = LengthValue::Px(inset);
    style
}

fn first_block() -> BoxStyle {
    let mut style = block(Some(10.));
    style.size_containment_mut();
    style.column_style_mut().breaks[1] = ColumnBreak::Force;
    style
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
fn a_negative_bottom_inset_can_extend_the_last_column() {
    for (count, expected) in [(2, 22), (3, 15)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        if count == 3 {
            tree.insert(Some(root), block(Some(5.)));
        }
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = if count == 2 {
            tree.insert(Some(parent), first_block());
            tree.insert(Some(parent), from_bottom(15., -12.))
        } else {
            let child = tree.insert(Some(parent), from_bottom(15., -12.));
            tree.insert(Some(parent), first_block());
            child
        };
        tree.insert(Some(parent), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        let pieces = geometry(&job, id, child);
        if count == 2 {
            assert_eq!(pieces, [(0, 300 * 64, 7 * 64, 20 * 64, 15 * 64)]);
        } else {
            assert_eq!(
                pieces,
                [
                    (0, 200 * 64, 7 * 64, 20 * 64, 8 * 64),
                    (1, 400 * 64, 0, 20 * 64, 7 * 64)
                ]
            );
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
