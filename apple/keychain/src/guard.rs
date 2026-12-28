//! Kept names behind a presence policy (LLP 1172.009.000 D4). The item carries a
//! `SecAccessControl` built from the policy, and every operation on it passes the `LAContext`
//! that `@exact/local-auth`'s `authenticate` evaluated for that name. The context does not
//! allow interaction, so no Keychain call opens a prompt: without an unlock, or with one the
//! item's policy does not accept, the operation fails with `PresenceRequired`.

use crate::{Item, SecOps};
use std::ffi::c_void;
use std::fmt;

/// `SecAccessControlCreateFlags` for each policy.
const USER_PRESENCE: u64 = 1 << 0;
const BIOMETRY_ANY: u64 = 1 << 1;
const BIOMETRY_CURRENT_SET: u64 = 1 << 3;
const DEVICE_PASSCODE: u64 = 1 << 4;

/// When a protected item can be read, besides its policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accessible {
    /// After the device's first unlock, on this device only: the store's default.
    AfterFirstUnlock,
    /// While the device is unlocked, on this device only.
    WhenUnlocked,
    /// While a passcode is set, on this device only. Removing the passcode deletes the item.
    WhenPasscodeSet,
}

/// The protection a `secret.keep` line asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protection {
    /// The `SecAccessControlCreateFlags` of the policy.
    pub flags: u64,
    pub accessible: Accessible,
}

impl Protection {
    /// The protection of the words after a `secret.keep` name, `None` for a plain secret, or
    /// why this store cannot apply them.
    pub fn from_words(words: &str) -> Result<Option<Self>, String> {
        let words: Vec<&str> = words.split_whitespace().collect();
        let Some(presence) = exact_grants::presence_words(&words)? else {
            return Ok(None);
        };
        if let Some(word) = exact_grants::apple_unapplied(&presence) {
            return Err(format!("the Apple Keychain store cannot apply `{word}`"));
        }
        let flags = match presence.policy {
            exact_grants::Policy::UserPresence => USER_PRESENCE,
            exact_grants::Policy::BiometryAny => BIOMETRY_ANY,
            exact_grants::Policy::BiometryCurrentSet => BIOMETRY_CURRENT_SET,
            exact_grants::Policy::DeviceCredential => DEVICE_PASSCODE,
        };
        let accessible = if presence.has("apple.accessible=whenUnlockedThisDeviceOnly") {
            Accessible::WhenUnlocked
        } else if presence.has("apple.accessible=whenPasscodeSetThisDeviceOnly") {
            Accessible::WhenPasscodeSet
        } else {
            Accessible::AfterFirstUnlock
        };
        Ok(Some(Self { flags, accessible }))
    }

    /// The part of the Keychain service that names this protection. An item made under one
    /// protection is never read or replaced under another, so a changed policy starts the
    /// name empty instead of keeping the value under the weaker one.
    pub(crate) fn service_suffix(&self) -> String {
        let accessible = match self.accessible {
            Accessible::AfterFirstUnlock => "",
            Accessible::WhenUnlocked => ".unlocked",
            Accessible::WhenPasscodeSet => ".passcode",
        };
        format!("presence.{}{accessible}", self.flags)
    }
}

/// One unlock that `authenticate` left for a name: a retained, evaluated `LAContext` that
/// allows no interaction. It serves one operation of the store and ends when it drops.
pub struct Unlock {
    context: *const c_void,
    end: Option<Box<dyn FnOnce(*const c_void) + Send + Sync>>,
}

// SAFETY: An `LAContext` may be used and invalidated from any thread. `Unlock` only hands the
// pointer to Security calls, and only its drop invalidates the context.
unsafe impl Send for Unlock {}
// SAFETY: As above; a shared `Unlock` gives out the pointer and nothing else.
unsafe impl Sync for Unlock {}

impl Unlock {
    /// An unlock of `context`, which `end` invalidates and releases.
    pub fn new(
        context: *const c_void,
        end: impl FnOnce(*const c_void) + Send + Sync + 'static,
    ) -> Self {
        Self {
            context,
            end: Some(Box::new(end)),
        }
    }

    /// The `LAContext`, for `kSecUseAuthenticationContext`.
    pub fn context(&self) -> *const c_void {
        self.context
    }
}

impl fmt::Debug for Unlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Unlock").finish_non_exhaustive()
    }
}

impl Drop for Unlock {
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            end(self.context);
        }
    }
}

/// Where the store finds the unlock that `authenticate` left for a name.
pub trait Unlocks: Send + Sync {
    /// The unlock for `name`, taken so that no other operation uses it.
    fn take(&self, name: &str) -> Option<Unlock>;
}

/// No unlocks, as for a store that no `authenticate` reaches.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoUnlocks;

impl Unlocks for NoUnlocks {
    fn take(&self, _: &str) -> Option<Unlock> {
        None
    }
}

/// What a protected item's Security calls add to the query.
#[derive(Clone, Copy, Debug)]
pub struct Guard<'a> {
    pub protection: Protection,
    pub unlock: &'a Unlock,
}

/// `SecOps` over a protected item: each call goes to its guarded form with `guard`.
pub(crate) struct Guarded<'a, S> {
    pub ops: &'a S,
    pub guard: Guard<'a>,
}

impl<S: SecOps> SecOps for Guarded<'_, S> {
    fn copy(&self, item: Item) -> Result<Vec<u8>, i32> {
        self.ops.copy_guarded(item, &self.guard)
    }

    fn add(&self, item: Item, data: &[u8]) -> Result<(), i32> {
        self.ops.add_guarded(item, &self.guard, data)
    }

    fn update(&self, item: Item, data: &[u8]) -> Result<(), i32> {
        self.ops.update_guarded(item, &self.guard, data)
    }

    fn delete(&self, item: Item) -> Result<(), i32> {
        self.ops.delete_guarded(item, &self.guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_policy_takes_its_own_flags_and_service() {
        let flags = |words| Protection::from_words(words).unwrap().unwrap().flags;
        assert_eq!(flags("user-presence"), USER_PRESENCE);
        assert_eq!(flags("biometry-any"), BIOMETRY_ANY);
        assert_eq!(flags("biometry-current-set"), BIOMETRY_CURRENT_SET);
        assert_eq!(flags("device-credential"), DEVICE_PASSCODE);
        let suffix = |words| {
            Protection::from_words(words)
                .unwrap()
                .unwrap()
                .service_suffix()
        };
        let services = [
            suffix("user-presence"),
            suffix("biometry-any"),
            suffix("user-presence apple.accessible=whenUnlockedThisDeviceOnly"),
            suffix("user-presence apple.accessible=whenPasscodeSetThisDeviceOnly"),
        ];
        for (i, a) in services.iter().enumerate() {
            for b in &services[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(Protection::from_words(""), Ok(None));
        let refused = Protection::from_words("user-presence optional").unwrap_err();
        assert!(refused.contains("`optional`"), "{refused}");
    }

    #[test]
    fn an_unlock_ends_once_when_it_drops() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let ended = Arc::new(AtomicUsize::new(0));
        let counter = ended.clone();
        let unlock = Unlock::new(std::ptr::null(), move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        drop(unlock);
        assert_eq!(ended.load(Ordering::SeqCst), 1);
    }
}
