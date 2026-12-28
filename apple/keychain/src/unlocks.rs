//! Each app worker shares its own protected names with the local authentication module
//! (LLP 1172.009.000 D4). Only the worker can consume an unlock.
use crate::{Protection, Unlock};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(10);

struct Entry {
    policy: Protection,
    waiting: Option<(Instant, Unlock)>,
}

#[derive(Clone, Default)]
pub struct Unlocks(Arc<Mutex<BTreeMap<String, Entry>>>);

impl Unlocks {
    /// Make prompt policies available before the worker opens its store.
    pub fn from_grants(lines: &[String]) -> Result<Self, String> {
        let unlocks = Self::default();
        for line in lines {
            if let Some((name, presence)) = exact_grants::line_presence(line) {
                unlocks.declare(name, Protection::from_presence(presence)?);
            }
        }
        Ok(unlocks)
    }

    pub(crate) fn declare(&self, name: &str, policy: Protection) {
        let mut names = self.0.lock().unwrap();
        if names.get(name).is_none_or(|entry| entry.policy != policy) {
            names.insert(
                name.to_owned(),
                Entry {
                    policy,
                    waiting: None,
                },
            );
        }
    }

    pub(crate) fn policy(&self, name: &str) -> Option<Protection> {
        Some(self.0.lock().unwrap().get(name)?.policy)
    }

    /// Starting another prompt revokes the previous unlock even if this prompt is cancelled.
    pub fn begin(&self, name: &str) -> Option<Protection> {
        let mut names = self.0.lock().unwrap();
        let entry = names.get_mut(name)?;
        let policy = entry.policy;
        let old = entry.waiting.take();
        drop(names);
        drop(old);
        Some(policy)
    }

    /// Replace or revoke an unlock. The callback on the old context runs outside the lock.
    pub fn set(&self, name: &str, unlock: Option<Unlock>) -> bool {
        let mut names = self.0.lock().unwrap();
        let Some(entry) = names.get_mut(name) else {
            return false;
        };
        let old = std::mem::replace(&mut entry.waiting, unlock.map(|u| (Instant::now(), u)));
        drop(names);
        drop(old);
        true
    }

    /// A worker can finish queued work after its view closes. Keep the policies in force.
    pub fn revoke_all(&self) {
        let waiting: Vec<_> = self
            .0
            .lock()
            .unwrap()
            .values_mut()
            .filter_map(|entry| entry.waiting.take())
            .collect();
        drop(waiting);
    }

    pub(crate) fn take(&self, name: &str) -> Option<Unlock> {
        let (left, unlock) = self.0.lock().unwrap().get_mut(name)?.waiting.take()?;
        (left.elapsed() < LIMIT).then_some(unlock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlock() -> Unlock {
        // SAFETY: These tests never hand the placeholder to Security.
        unsafe { Unlock::new(std::ptr::null(), |_| {}) }
    }

    #[test]
    fn same_name_in_two_sessions() {
        let first = Unlocks::default();
        let second = Unlocks::default();
        assert!(!first.set("missing", Some(unlock())));
        let policy = Protection::from_words("biometry-current-set")
            .unwrap()
            .unwrap();
        for slot in [&first, &second] {
            slot.declare("same", policy);
            assert_eq!(slot.begin("same"), Some(policy));
            assert!(slot.set("same", Some(unlock())));
            // A separate call can bind the same grants while the unlock waits.
            slot.declare("same", policy);
        }
        second.revoke_all();
        assert_eq!(second.policy("same"), Some(policy));
        assert!(second.take("same").is_none());
        assert!(first.take("same").is_some());
        assert!(first.take("same").is_none());
    }

    #[test]
    fn another_prompt_or_the_deadline_retires_an_unused_unlock() {
        let slot = Unlocks::default();
        let policy = Protection::from_words("user-presence").unwrap().unwrap();
        slot.declare("vault", policy);
        slot.set("vault", Some(unlock()));
        assert_eq!(slot.begin("vault"), Some(policy));
        assert!(slot.take("vault").is_none());
        slot.set("vault", Some(unlock()));
        {
            let mut names = slot.0.lock().unwrap();
            let entry = names.get_mut("vault").unwrap();
            entry.waiting.as_mut().unwrap().0 -= LIMIT;
        }
        assert!(slot.take("vault").is_none());
    }
}
