use super::*;

fn trailing_position(tree: &mut SimpleTree, parent: NodeKey, height: f32) -> NodeKey {
    let mut first = block(Some(10.));
    first.size_containment_mut();
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut absolute = block(Some(height));
    absolute.position = Position::Absolute;
    absolute.inset[3] = LengthValue::Px(0.);
    absolute.size[0] = LengthValue::Px(20.);
    tree.insert(Some(parent), absolute)
}

#[test]
fn an_empty_sibling_consumes_the_adjacent_forced_break() {
    for nested in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        if nested {
            relative.padding[2] = LengthValue::Px(6.);
        }
        let outer = tree.insert(Some(root), relative);
        let parent = if nested {
            tree.insert(Some(outer), block(None))
        } else {
            outer
        };
        let absolute = trailing_position(&mut tree, parent, 5.);
        let mut empty = block(Some(0.));
        empty.size_containment_mut();
        if !nested {
            empty.margin[2] = LengthValue::Px(20.);
        }
        let empty = tree.insert(Some(if nested { outer } else { root }), empty);
        let next = (!nested).then(|| tree.insert(Some(root), block(Some(10.))));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, empty), [(0, w, 0, w, 0)]);
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 5 * 64)]);
        if let Some(next) = next {
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 10 * 64)]);
        } else {
            assert_eq!(
                geometry(&job, id, outer),
                [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 6 * 64)]
            );
        }
    }
}
