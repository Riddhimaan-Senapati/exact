//! The module borrows the current worker on main. The worker consumes each retained
//! context once and returns it to Swift for invalidation on drop.
use super::Worker;
use exact_apple_keychain::Unlock;
use std::ffi::c_void;

/// Return a retained access control for the same policy the store uses for new items.
///
/// # Safety
/// The worker is live and borrowed on main. The name points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_begin(
    raw: *const c_void,
    name: *const u8,
    len: usize,
) -> *const c_void {
    let worker = &*raw.cast::<Worker>();
    std::str::from_utf8(std::slice::from_raw_parts(name, len))
        .ok()
        .and_then(|name| worker.unlocks.begin(name))
        .and_then(|policy| policy.access_control().ok())
        .unwrap_or(std::ptr::null())
}

/// Install one evaluated context, or revoke it on expiry or module destruction.
///
/// # Safety
/// As for `exact_secret_begin`. A non-null context is a retained, evaluated LAContext
/// with interaction disabled. The callback invalidates it and releases that reference.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_set(
    raw: *const c_void,
    name: *const u8,
    len: usize,
    context: *const c_void,
    end: unsafe extern "C" fn(*const c_void),
) -> bool {
    let worker = &*raw.cast::<Worker>();
    let unlock = (!context.is_null()).then(|| Unlock::new(context, move |ctx| end(ctx)));
    std::str::from_utf8(std::slice::from_raw_parts(name, len))
        .is_ok_and(|name| worker.unlocks.set(name, unlock))
}
