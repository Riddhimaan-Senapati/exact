use super::*;

#[test]
fn a_forced_break_between_empty_blocks_keeps_the_row_empty() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut first = block(Some(0.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(root), first);
    tree.insert(Some(root), block(Some(0.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    assert_eq!(row.size.height, LayoutUnit::ZERO);
    assert_eq!(row.children.len(), 2);
    assert_eq!(row.children.get(1).unwrap().offset.x.to_f64(), 300.);
}

#[test]
fn a_forced_break_keeps_the_overflow_of_each_run() {
    for positioned in [false, true] {
        let mut tree = SimpleTree::default();
        let fill = if positioned {
            ColumnFill::Balance
        } else {
            ColumnFill::Auto
        };
        let root = tree.insert(None, container(2, None, fill));
        let mut first = block(Some(20.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), first);
        let mut wrapper = block(Some(10.));
        let mut child = block(Some(70.));
        if positioned {
            wrapper.position = Position::Relative;
            child.position = Position::Absolute;
            child.size[0] = LengthValue::Px(20.);
            child.inset[0] = LengthValue::Px(0.);
            child.inset[3] = LengthValue::Px(0.);
        }
        let parent = tree.insert(Some(root), wrapper);
        tree.insert(Some(parent), child);
        if !positioned {
            let mut spanner = block(Some(10.));
            spanner.column_style_mut().spans_all = true;
            tree.insert(Some(root), spanner);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        let expected = if positioned { 70. } else { 80. };
        assert_eq!(row.size.height.to_f64(), expected);
        let second = row.children.get(1).unwrap();
        assert_eq!(second.offset.x.to_f64(), 300.);
        let second = job.arena().get(second.fragment);
        let placed = second.children.get(0).unwrap();
        assert_eq!(job.arena().get(placed.fragment).size.height.to_f64(), 70.);
    }
}
