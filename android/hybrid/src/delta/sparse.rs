//! Rows of the sparse scene tables that a build carries only when its app uses them.

use exact_scene::Snapshot;

#[cfg(any(
    exact_text_language,
    not(any(target_os = "android", exact_no_scene_colours))
))]
pub(super) fn text_language(snapshot: &Snapshot, id: u32) -> &str {
    snapshot
        .row::<exact_scene::TextLanguage>(id)
        .map_or("", |(_, tag)| tag)
}

#[cfg(not(any(
    exact_text_language,
    not(any(target_os = "android", exact_no_scene_colours))
)))]
pub(super) fn text_language(_: &Snapshot, _: u32) -> &str {
    ""
}

#[cfg(any(
    exact_scroll_clip,
    not(any(target_os = "android", exact_no_scene_colours))
))]
pub(super) fn scroll_clip(snapshot: &Snapshot, id: u32) -> Option<[f32; 2]> {
    let row = snapshot.row::<exact_scene::ScrollClip>(id)?;
    Some([row.0.x, row.0.y])
}

#[cfg(not(any(
    exact_scroll_clip,
    not(any(target_os = "android", exact_no_scene_colours))
)))]
pub(super) fn scroll_clip(_: &Snapshot, _: u32) -> Option<[f32; 2]> {
    None
}

/// The most that a person can zoom the child of this scroller.
#[cfg(any(
    exact_scroll_zoom,
    not(any(target_os = "android", exact_no_scene_colours))
))]
pub(super) fn max_zoom(snapshot: &Snapshot, id: u32) -> Option<f32> {
    let (zoom, _) = snapshot.row::<exact_scene::ScrollZoom>(id)?;
    Some(zoom.max)
}

#[cfg(not(any(
    exact_scroll_zoom,
    not(any(target_os = "android", exact_no_scene_colours))
)))]
pub(super) fn max_zoom(_: &Snapshot, _: u32) -> Option<f32> {
    None
}

/// The picture that an image shows until its own is ready, and the milliseconds of the fade.
#[cfg(any(
    exact_image_fade,
    not(any(target_os = "android", exact_no_scene_colours))
))]
pub(super) fn push_stand_in(buf: &mut Vec<u8>, snapshot: &Snapshot, id: u32) {
    if let Some((image, source)) = snapshot.row::<exact_scene::ImageStandIn>(id) {
        buf.push(0x2e);
        super::push_f32(buf, image.fade);
        super::push_str(buf, source);
    }
}

#[cfg(not(any(
    exact_image_fade,
    not(any(target_os = "android", exact_no_scene_colours))
)))]
pub(super) fn push_stand_in(_: &mut Vec<u8>, _: &Snapshot, _: u32) {}

/// The place of an element in its app's own list, tree or grid.
#[cfg(exact_access_sets)]
pub(super) fn push_access_set(buf: &mut Vec<u8>, snapshot: &Snapshot, id: u32) {
    let Some((set, role)) = snapshot.row::<exact_scene::AccessSet>(id) else {
        return;
    };
    buf.push(0x28);
    for value in [
        set.position,
        set.size,
        set.rows,
        set.columns,
        set.row,
        set.column,
        set.multiselectable,
    ] {
        super::push_u32(buf, value);
    }
    super::push_str(buf, role);
}
