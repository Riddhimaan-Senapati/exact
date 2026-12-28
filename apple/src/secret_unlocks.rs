//! The unlocks that `@exact/local-auth`'s `authenticate` leaves for protected kept names
//! (LLP 1172.009.000 D4). A press calls `authenticate` with a `secret` option. On success its
//! `LAContext`, evaluated against that name's policy and allowing no interaction, waits here
//! for the next operation of `exact:secrets` on the name. That operation takes it and
//! invalidates it when done. An unlock that no operation takes within [`LIMIT`], or whose
//! module session ends, is invalidated unused. Nothing here outlives the process (P12).
//!
//! The adapter's Swift calls these functions by name, and the session is linked into every app
//! that links the adapter. In an app that keeps no protected name no policy is declared, so
//! `authenticate` is refused before it leaves anything.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long an unlock waits for the operation it was made for.
pub const LIMIT: Duration = Duration::from_secs(10);

struct Waiting {
    /// The module session that left it.
    owner: u64,
    /// A retained `LAContext`.
    context: usize,
    left: Instant,
}

#[derive(Default)]
struct Slot {
    /// The access-control flags of each protected name, as the store declared them.
    policies: BTreeMap<String, u64>,
    unlocks: BTreeMap<String, Waiting>,
}

static SLOT: Mutex<Slot> = Mutex::new(Slot {
    policies: BTreeMap::new(),
    unlocks: BTreeMap::new(),
});

fn slot() -> std::sync::MutexGuard<'static, Slot> {
    SLOT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Record that the kept store applies `flags`, the `SecAccessControlCreateFlags` of its
/// policy, to `name`.
pub fn declare(name: &str, flags: u64) {
    slot().policies.insert(name.to_owned(), flags);
}

/// The retained context waiting for `name`, taken so no other operation uses it. The caller
/// ends it with [`end`] once its operation is done.
pub fn take(name: &str) -> Option<*const c_void> {
    let waiting = slot().unlocks.remove(name)?;
    if waiting.left.elapsed() > LIMIT {
        end(waiting.context as *const c_void);
        return None;
    }
    Some(waiting.context as *const c_void)
}

/// Invalidate and release a context that [`take`] gave out or that waited too long.
pub fn end(context: *const c_void) {
    if context.is_null() {
        return;
    }
    // SAFETY: `context` is an `LAContext` this module holds one reference to. `invalidate`
    // takes no arguments and returns nothing.
    unsafe {
        let invalidate: extern "C" fn(*const c_void, *const c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        invalidate(context, sel_registerName(c"invalidate".as_ptr()));
        CFRelease(context);
    }
}

#[link(name = "objc")]
extern "C" {
    fn objc_msgSend();
    fn sel_registerName(name: *const c_char) -> *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(value: *const c_void);
}

fn name_of<'a>(name: *const u8, len: usize) -> Option<&'a str> {
    if name.is_null() {
        return None;
    }
    // SAFETY: the caller passes `len` readable bytes that live for the call.
    let bytes = unsafe { std::slice::from_raw_parts(name, len) };
    std::str::from_utf8(bytes).ok()
}

/// The access-control flags of the protected name `name`, 0 when the kept store applies no
/// policy to it.
///
/// # Safety
/// `name` points to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_unlock_policy(name: *const u8, len: usize) -> u64 {
    name_of(name, len)
        .and_then(|name| slot().policies.get(name).copied())
        .unwrap_or(0)
}

/// Leave `context`, an evaluated `LAContext` with one reference for this module, for the next
/// operation on `name`. It replaces an unlock already waiting there. `false` when `name` is
/// not protected: the context is ended at once.
///
/// # Safety
/// `name` points to `len` readable bytes; `context` is a retained `LAContext`.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_unlock_leave(
    owner: u64,
    name: *const u8,
    len: usize,
    context: *const c_void,
) -> bool {
    let mut slot = slot();
    let Some(name) = name_of(name, len).filter(|name| slot.policies.contains_key(*name)) else {
        drop(slot);
        end(context);
        return false;
    };
    let waiting = Waiting {
        owner,
        context: context as usize,
        left: Instant::now(),
    };
    let replaced = slot.unlocks.insert(name.to_owned(), waiting);
    drop(slot);
    if let Some(replaced) = replaced {
        end(replaced.context as *const c_void);
    }
    true
}

/// End every unlock that the module session `owner` left, as its session ends.
#[no_mangle]
pub extern "C" fn exact_secret_unlock_end(owner: u64) {
    end_where(|waiting| waiting.owner == owner);
}

/// End every unlock that waited longer than [`LIMIT`].
#[no_mangle]
pub extern "C" fn exact_secret_unlock_expire() {
    end_where(|waiting| waiting.left.elapsed() > LIMIT);
}

fn end_where(ended: impl Fn(&Waiting) -> bool) {
    let mut slot = slot();
    let names: Vec<String> = slot
        .unlocks
        .iter()
        .filter(|(_, waiting)| ended(waiting))
        .map(|(name, _)| name.clone())
        .collect();
    let contexts: Vec<usize> = names
        .iter()
        .filter_map(|name| slot.unlocks.remove(name))
        .map(|waiting| waiting.context)
        .collect();
    drop(slot);
    for context in contexts {
        end(context as *const c_void);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "LocalAuthentication", kind = "framework")]
    extern "C" {}

    extern "C" {
        fn objc_getClass(name: *const c_char) -> *const c_void;
    }

    /// A new `LAContext` with one reference.
    fn context() -> *const c_void {
        // SAFETY: `alloc` and `init` take no arguments and return an object.
        unsafe {
            let send: extern "C" fn(*const c_void, *const c_void) -> *const c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let class = objc_getClass(c"LAContext".as_ptr());
            let made = send(class, sel_registerName(c"alloc".as_ptr()));
            send(made, sel_registerName(c"init".as_ptr()))
        }
    }

    fn leave(owner: u64, name: &str) -> bool {
        // SAFETY: the name's bytes live for the call; the context is new and retained.
        unsafe { exact_secret_unlock_leave(owner, name.as_ptr(), name.len(), context()) }
    }

    fn policy(name: &str) -> u64 {
        // SAFETY: the name's bytes live for the call.
        unsafe { exact_secret_unlock_policy(name.as_ptr(), name.len()) }
    }

    #[test]
    fn an_unlock_serves_one_operation_on_a_protected_name() {
        assert!(!leave(1, "test.undeclared"), "no policy, no unlock");
        assert!(take("test.undeclared").is_none());
        assert_eq!(policy("test.undeclared"), 0);

        declare("test.vault", 8);
        assert_eq!(policy("test.vault"), 8);
        assert!(leave(1, "test.vault"));
        let taken = take("test.vault").expect("the unlock waits for its operation");
        assert!(take("test.vault").is_none(), "one operation only");
        end(taken);

        assert!(leave(1, "test.vault"));
        assert!(
            leave(1, "test.vault"),
            "a new unlock replaces the waiting one"
        );
        end(take("test.vault").unwrap());
    }

    #[test]
    fn an_unlock_ends_with_its_session_or_after_the_limit() {
        declare("test.session", 1);
        declare("test.other", 1);
        assert!(leave(7, "test.session"));
        assert!(leave(8, "test.other"));
        exact_secret_unlock_end(7);
        assert!(take("test.session").is_none());
        end(take("test.other").expect("another session's unlock stays"));

        declare("test.stale", 1);
        assert!(leave(9, "test.stale"));
        slot().unlocks.get_mut("test.stale").unwrap().left -= LIMIT + Duration::from_secs(1);
        assert!(take("test.stale").is_none(), "too late for its operation");
        assert!(leave(9, "test.stale"));
        slot().unlocks.get_mut("test.stale").unwrap().left -= LIMIT + Duration::from_secs(1);
        exact_secret_unlock_expire();
        assert!(!slot().unlocks.contains_key("test.stale"));
    }
}
