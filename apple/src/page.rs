//! The state of a UIKit scene in `exactPage()` (LLP 1212.003 D3).
use crate::Session;

#[cfg(all(exact_sounds, not(exact_core_product)))]
fn stop_sequence(hidden: bool) -> bool {
    #[cfg(target_os = "ios")]
    unsafe {
        extern "C" {
            fn exact_sequence_background_audio() -> bool;
        }
        return hidden && !exact_sequence_background_audio();
    }
    #[cfg(not(target_os = "ios"))]
    hidden
}

/// Answers 1 when the session has something to take, 0 when nothing it reads changed or it is
/// not open yet, and -1 with the session's error when it refuses.
///
/// # Safety
/// The caller exclusively owns this live session for the turn.
#[no_mangle]
pub unsafe extern "C" fn exact_session_window_visibility(
    raw: *mut core::ffi::c_void,
    focused: bool,
    hidden: bool,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    #[cfg(all(exact_sounds, not(exact_core_product)))]
    let stop = {
        let stop = stop_sequence(hidden);
        // Hiding a sequence clears its wake before the player takes the cancellations.
        let needs_drain = stop && session.sounds.next_sequence_wake().is_some();
        session.sounds.set_sequence_hidden(stop);
        needs_drain
    };
    #[cfg(not(all(exact_sounds, not(exact_core_product))))]
    let stop = false;
    let result = session.engine().and_then(|loaded| {
        (loaded.engine.set_window_visibility(focused, hidden))
            .map(|changed| changed && loaded.engine.is_open())
            .map_err(|_| "window visibility refused".into())
    });
    let changed = result == Ok(true);
    let kept = session.record(result.map(drop)) && (!changed || session.run());
    if kept {
        (changed || stop).into()
    } else {
        -1
    }
}
