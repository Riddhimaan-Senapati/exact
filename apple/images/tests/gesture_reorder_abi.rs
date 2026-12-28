#![cfg(exact_native)]

use core::ffi::c_void;
use exact_apple_images::snapshot as img_snapshot;
use exact_apple_session::gestures;
use exact_scene as scene;

#[derive(Default)]
struct SyncState {
    top: f64,
    height: f64,
    top_clip: f64,
    queries: Vec<u32>,
    handles: Vec<(u32, bool)>,
}

extern "C" fn query_list(ctx: *mut c_void, list_node: u32, out9: *mut f64) -> bool {
    let state = unsafe { &mut *ctx.cast::<SyncState>() };
    state.queries.push(list_node);
    let geom = unsafe { core::slice::from_raw_parts_mut(out9, 9) };
    geom.copy_from_slice(&[
        44.0,
        state.top,
        276.0,
        state.height,
        0.0,
        0.0,
        100.0,
        44.0,
        state.top_clip,
    ]);
    true
}

extern "C" fn collect_handle(ctx: *mut c_void, handle_node: u32, disabled: bool) {
    let state = unsafe { &mut *ctx.cast::<SyncState>() };
    state.handles.push((handle_node, disabled));
}

extern "C" fn collect_commit(
    ctx: *mut c_void,
    node: u64,
    wire_kind: u32,
    ptr: *const u8,
    len: usize,
) {
    let out = unsafe { &mut *ctx.cast::<Vec<(u64, u32, String)>>() };
    let payload = if len == 0 {
        String::new()
    } else {
        String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(ptr, len) }).into_owned()
    };
    out.push((node, wire_kind, payload));
}

fn image_only_revision(producer: &mut scene::Producer) -> scene::Revision {
    let mut tables = scene::Tables {
        roots: vec![1],
        ..Default::default()
    };
    tables.items.push(scene::Item {
        node: scene::Node {
            node: 1,
            generation: 1,
            kind: scene::Kind::Image as u32,
            width: 48.0,
            height: 48.0,
            ..Default::default()
        },
        children: vec![],
    });
    tables.sides.images.insert(
        1,
        (
            scene::ImageSource {
                node: 1,
                kind: 1,
                ..Default::default()
            },
            "symbol:star".into(),
        ),
    );
    let rev = producer.walked(tables).unwrap().unwrap();
    producer
        .acknowledge(&scene::Acknowledgement::new(
            rev.header.session,
            rev.header.revision,
            rev.header.generation,
        ))
        .unwrap();
    rev
}

fn image_and_reorder_revision(producer: &mut scene::Producer, grid: bool) -> scene::Revision {
    use scene::{Item, Kind, Node, Reorder};
    let mut tables = scene::Tables::default();
    let image = 10;
    let node = |node, width, height| Node {
        node,
        generation: 1,
        kind: Kind::Box as u32,
        width,
        height,
        ..Default::default()
    };
    tables.items.push(Item {
        node: Node {
            kind: Kind::Image as u32,
            ..node(image, 24., 24.)
        },
        children: vec![],
    });
    tables.sides.images.insert(
        image.into(),
        (
            scene::ImageSource {
                node: image,
                kind: 1,
                ..Default::default()
            },
            "symbol:photo".into(),
        ),
    );

    tables.roots.push(100);
    let parts = &mut tables.sides.reorders;
    let (flags, count, name) = if grid {
        (4, 6, "tiles")
    } else {
        (0, 2, "tasksboard")
    };
    parts.insert(
        100,
        (Reorder::new(100, 0, 0, 0, flags, count, 5, 0.), name.into()),
    );
    let mut children = vec![image];
    let keys: &[&str] = if grid {
        &["a", "b", "c", "d", "e", "f"]
    } else {
        &["alpha", "beta", "collapsed"]
    };
    for (index, &key) in keys.iter().enumerate() {
        let i = index as u32;
        // Node order differs from key order on a grid after a move.
        let row = if grid { 106 - i } else { 101 + i };
        let handle = row + 100;
        children.push(row);
        let (x, y, w, h) = if grid {
            ((i % 3) as f32 * 108., (i / 3) as f32 * 108., 100., 100.)
        } else {
            (0., i as f32 * 50., 320., if i == 2 { 0. } else { 50. })
        };
        tables.items.push(Item {
            node: Node {
                x,
                y,
                ..node(row, w, h)
            },
            children: vec![handle],
        });
        tables.items.push(Item {
            node: node(handle, 24., 24.),
            children: vec![],
        });
        parts.insert(
            row.into(),
            (Reorder::new(row, 1, 100, row, 0, i, 0, 0.), key.into()),
        );
        if i < count {
            let disabled = u32::from(!grid && i == 1);
            parts.insert(
                handle.into(),
                (
                    Reorder::new(handle, 2, 100, row, disabled, 0, 0, 0.),
                    String::new(),
                ),
            );
        }
    }
    tables.items.insert(
        0,
        Item {
            node: node(100, 320., if grid { 208. } else { 200. }),
            children,
        },
    );

    let rev = producer.walked(tables).unwrap().unwrap();
    producer
        .acknowledge(&scene::Acknowledgement::new(
            rev.header.session,
            rev.header.revision,
            rev.header.generation,
        ))
        .unwrap();
    rev
}

#[test]
fn image_snapshot_reorder_sync_cross_crate_abi_empty_and_populated() {
    assert_ne!(
        core::mem::size_of::<img_snapshot::Held>(),
        core::mem::size_of::<exact_apple_session::Held>(),
        "image and session snapshots have distinct layouts and must not be cast across crates"
    );

    let mut producer = scene::Producer::new(1, 1).unwrap();
    let empty_rev = image_only_revision(&mut producer);
    let populated_rev = image_and_reorder_revision(&mut producer, false);
    let cleared_rev = image_only_revision(&mut producer);

    unsafe {
        let snap = img_snapshot::exact_snapshot_create();
        let gesture = gestures::exact_gesture_session_create();
        assert!(!snap.is_null() && !gesture.is_null());

        // 1. Empty reorder scene with populated ImageSource side table must short-circuit cleanly.
        assert!(img_snapshot::exact_snapshot_apply(
            snap,
            (&empty_rev as *const scene::Revision).cast(),
        ));
        let mut state = SyncState {
            top: 100.,
            height: 0.,
            top_clip: 0.,
            queries: Vec::new(),
            handles: Vec::new(),
        };
        assert!(!gestures::exact_gesture_reorder_sync_snapshot(
            gesture,
            snap,
            Some(img_snapshot::exact_snapshot_visit_reorders),
            0.0,
            (&raw mut state).cast(),
            Some(query_list),
            Some(collect_handle),
        ));
        assert!(state.queries.is_empty());
        assert!(state.handles.is_empty());

        // Null visitor returns false without dereferencing snapshot_raw.
        assert!(!gestures::exact_gesture_reorder_sync_snapshot(
            gesture,
            snap,
            None,
            0.0,
            (&raw mut state).cast(),
            Some(query_list),
            Some(collect_handle),
        ));

        // 2. Non-empty reorder scene on exact-apple-images snapshot syncs lists, skips 0-height
        //    rows, emits enabled/disabled handles, and drives drag + commit cleanly.
        assert!(img_snapshot::exact_snapshot_apply(
            snap,
            (&populated_rev as *const scene::Revision).cast(),
        ));
        assert!(!gestures::exact_gesture_reorder_sync_snapshot(
            gesture,
            snap,
            Some(img_snapshot::exact_snapshot_visit_reorders),
            0.0,
            (&raw mut state).cast(),
            Some(query_list),
            Some(collect_handle),
        ));
        assert_eq!(state.queries, vec![100]);
        assert_eq!(state.handles, vec![(201, false), (202, true)]);

        extern "C" fn row(ctx: *mut c_void, id: u32, out: *mut f64) -> bool {
            unsafe { core::slice::from_raw_parts_mut(out, 4) }.copy_from_slice(&[
                44.,
                unsafe { (*ctx.cast::<SyncState>()).top },
                320.,
                50.,
            ]);
            id == 101
        }
        let refresh = |state: &mut SyncState, time| {
            gestures::exact_gesture_reorder_refresh(
                gesture,
                time,
                201,
                (state as *mut SyncState).cast(),
                Some(query_list),
            )
        };
        assert!(!refresh(&mut state, 0.));
        state.height = 200.;
        assert!(
            refresh(&mut state, 0.),
            "uncovered list lost its grip before the next snapshot"
        );

        let avail_201 = gestures::exact_gesture_reorder_available_actions(
            gesture,
            201,
            core::ptr::null_mut(),
            None,
        );
        assert_eq!(avail_201, 0b10, "top enabled row can move down");
        let avail_202 = gestures::exact_gesture_reorder_available_actions(
            gesture,
            202,
            core::ptr::null_mut(),
            None,
        );
        assert_eq!(avail_202, 0, "disabled handle exposes no actions");

        let hit = [201u64];
        let start = |time, state: &mut SyncState| {
            state.top = 100.;
            assert!(refresh(state, time));
            let down = gestures::exact_gesture_reorder_step_pointer(
                gesture,
                1,
                0,
                20.0,
                125.0,
                time,
                hit.as_ptr(),
                hit.len(),
                (state as *mut SyncState).cast(),
                Some(row),
            );
            assert_eq!(down, 0b010);
            state.top = 80.;
            assert!(refresh(state, time + 0.01));
            let drag = gestures::exact_gesture_reorder_step_pointer(
                gesture,
                1,
                1,
                20.0,
                170.0,
                time + 0.05,
                core::ptr::null(),
                0,
                core::ptr::null_mut(),
                None,
            );
            assert_eq!(drag & 0b111, 0b111);
            let mut nodes = [0; 4];
            let mut values = [0.; 9];
            assert!(gestures::exact_gesture_reorder_lifted(
                gesture,
                time + 0.05,
                nodes.as_mut_ptr(),
                values.as_mut_ptr()
            ));
            assert_eq!(
                values[1] + values[5] + 25.,
                170.,
                "lost grab point before activation"
            );
            assert_eq!(&values[..4], &[44., 100., 320., 50.]);
        };
        let release = |time| {
            gestures::exact_gesture_reorder_step_pointer(
                gesture,
                1,
                2,
                20.0,
                190.0,
                time,
                core::ptr::null(),
                0,
                core::ptr::null_mut(),
                None,
            )
        };
        let mut commits: Vec<(u64, u32, String)> = Vec::new();
        extern "C" fn invalid(_: *mut c_void, _: u32, out: *mut f64) -> bool {
            let geom = unsafe { core::slice::from_raw_parts_mut(out, 8) };
            geom.copy_from_slice(&[0., 100., 320., 200., 0., f64::NAN, 100., 0.]);
            true
        }
        start(0., &mut state);
        assert!(!gestures::exact_gesture_reorder_refresh(
            gesture,
            0.08,
            201,
            core::ptr::null_mut(),
            Some(invalid),
        ));
        release(0.10);
        assert_eq!(
            gestures::exact_gesture_take_commits(
                gesture,
                (&raw mut commits).cast(),
                Some(collect_commit),
            ),
            0,
            "lost geometry cannot commit the previous gap"
        );
        assert_eq!(
            gestures::exact_gesture_reorder_step_pointer(
                gesture,
                1,
                0,
                20.,
                125.,
                0.105,
                hit.as_ptr(),
                hit.len(),
                core::ptr::null_mut(),
                None,
            ),
            0,
            "an invalidated viewport must be measured again before lift"
        );
        assert!(refresh(&mut state, 0.109));
        start(0.11, &mut state);
        state.height = 0.;
        assert!(
            !gestures::exact_gesture_reorder_sync_snapshot(
                gesture,
                snap,
                Some(img_snapshot::exact_snapshot_visit_reorders),
                0.17,
                (&raw mut state).cast(),
                Some(query_list),
                Some(collect_handle),
            ),
            "settling must not report contact ownership"
        );
        state.height = 200.;
        assert!(refresh(&mut state, 0.19));
        start(0.20, &mut state);
        // A parent now hides 60 points. The row stays at y=80 while the visible
        // edge moves to 140. Treating the edge as the row would cancel this move.
        state.top += 60.;
        state.height -= 60.;
        state.top_clip = 60.;
        assert!(refresh(&mut state, 0.29));
        release(0.30);
        state.top -= 60.;
        state.height += 60.;
        state.top_clip = 0.;
        assert_eq!(
            gestures::exact_gesture_take_commits(
                gesture,
                (&raw mut commits).cast(),
                Some(collect_commit),
            ),
            1
        );
        assert_eq!(commits[0].0, 100);
        assert_eq!(commits[0].1, 17);
        assert_eq!(commits[0].2, r#"["alpha",null,"tasks","tasks"]"#);

        assert_eq!(
            gestures::exact_gesture_reorder_step_pointer(
                gesture,
                2,
                0,
                20.,
                125.,
                0.32,
                hit.as_ptr(),
                hit.len(),
                core::ptr::null_mut(),
                None,
            ),
            0,
            "a post-drop hold cannot accept another touch"
        );

        // 3. Clearing reorders via a subsequent empty image snapshot retires prior lists.
        gestures::exact_gesture_reorder_reject_hold(gesture, 0.35);
        assert!(img_snapshot::exact_snapshot_apply(
            snap,
            (&cleared_rev as *const scene::Revision).cast(),
        ));
        state.queries.clear();
        state.handles.clear();
        let _ = gestures::exact_gesture_reorder_sync_snapshot(
            gesture,
            snap,
            Some(img_snapshot::exact_snapshot_visit_reorders),
            2.0,
            (&raw mut state).cast(),
            Some(query_list),
            Some(collect_handle),
        );
        assert!(state.queries.is_empty());
        assert!(state.handles.is_empty());
        assert_eq!(
            gestures::exact_gesture_reorder_available_actions(
                gesture,
                201,
                core::ptr::null_mut(),
                None,
            ),
            0
        );

        gestures::exact_gesture_session_free(gesture);
        img_snapshot::exact_snapshot_free(snap);
    }
}

#[test]
fn a_grid_drop_moves_a_sibling_between_rows_and_names_the_next_key() {
    extern "C" fn offset(ctx: *mut c_void, row: u64, x: f64, y: f64) {
        if row == 103 {
            unsafe { *ctx.cast::<[f64; 2]>() = [x, y] };
        }
    }
    let rev = image_and_reorder_revision(&mut scene::Producer::new(1, 1).unwrap(), true);
    let mut state = SyncState {
        height: 208.,
        ..Default::default()
    };
    unsafe {
        let snap = img_snapshot::exact_snapshot_create();
        assert!(img_snapshot::exact_snapshot_apply(
            snap,
            (&raw const rev).cast()
        ));
        let gesture = gestures::exact_gesture_session_create();
        gestures::exact_gesture_reorder_sync_snapshot(
            gesture,
            snap,
            Some(img_snapshot::exact_snapshot_visit_reorders),
            0.,
            (&raw mut state).cast(),
            Some(query_list),
            None,
        );
        // The grid starts at x=44. Drag b by its centre to the first place on row two.
        let step = |phase, x, y, t| {
            gestures::exact_gesture_reorder_step_pointer(
                gesture,
                1,
                phase,
                x,
                y,
                t,
                &205,
                1,
                core::ptr::null_mut(),
                None,
            )
        };
        step(0, 202., 50., 0.01);
        step(1, 94., 158., 0.04);
        let mut shift = [0f64; 2];
        gestures::exact_gesture_reorder_sibling_offsets(
            gesture,
            1.,
            (&raw mut shift).cast(),
            Some(offset),
        );
        assert!(
            (shift[0] - 216.).abs() < 0.001 && (shift[1] + 108.).abs() < 0.001,
            "d takes the place of c as the spring settles: {shift:?}"
        );
        step(2, 94., 158., 1.05);
        let mut drops = Vec::<(u64, u32, String)>::new();
        gestures::exact_gesture_take_commits(
            gesture,
            (&raw mut drops).cast(),
            Some(collect_commit),
        );
        assert_eq!(drops, [(100, 17, r#"["b","e","tiles","tiles"]"#.into())]);
        gestures::exact_gesture_session_free(gesture);
        img_snapshot::exact_snapshot_free(snap);
    }
}
