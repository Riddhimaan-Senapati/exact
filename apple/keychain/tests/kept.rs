//! Kept secrets for `exact:secrets` over a Security double (LLP 1172.009.000 D3, D4): a write
//! that names what its call saw changes nothing after another writer, and before first unlock a
//! kept name is unavailable even when the locked Keychain reports it absent.
use exact_apple_keychain::{
    Item, KeptStore, SecOps, DUPLICATE_ITEM, INTERACTION_NOT_ALLOWED, ITEM_NOT_FOUND,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const KEY: &str = "JBSWY3DPEHPK3PXP";

/// A Keychain in memory. While `locked`, before first unlock, an item that exists cannot be read
/// and nothing can be written, but an item that does not exist reads absent, as a real Keychain
/// may answer.
#[derive(Clone, Default)]
struct Double {
    items: Arc<Mutex<BTreeMap<(String, String), Vec<u8>>>>,
    locked: Arc<AtomicBool>,
}

impl Double {
    fn key(item: Item) -> (String, String) {
        (item.service.to_owned(), item.account.to_owned())
    }

    fn writable(&self) -> Result<(), i32> {
        match self.locked.load(Ordering::SeqCst) {
            true => Err(INTERACTION_NOT_ALLOWED),
            false => Ok(()),
        }
    }
}

impl SecOps for Double {
    fn copy(&self, item: Item) -> Result<Vec<u8>, i32> {
        let items = self.items.lock().unwrap();
        let found = items.get(&Self::key(item)).ok_or(ITEM_NOT_FOUND)?;
        self.writable()?;
        Ok(found.clone())
    }

    fn add(&self, item: Item, data: &[u8]) -> Result<(), i32> {
        self.writable()?;
        let mut items = self.items.lock().unwrap();
        if items.contains_key(&Self::key(item)) {
            return Err(DUPLICATE_ITEM);
        }
        items.insert(Self::key(item), data.to_vec());
        Ok(())
    }

    fn update(&self, item: Item, data: &[u8]) -> Result<(), i32> {
        self.writable()?;
        let mut items = self.items.lock().unwrap();
        let found = items.get_mut(&Self::key(item)).ok_or(ITEM_NOT_FOUND)?;
        *found = data.to_vec();
        Ok(())
    }

    fn delete(&self, item: Item) -> Result<(), i32> {
        self.writable()?;
        let mut items = self.items.lock().unwrap();
        items
            .remove(&Self::key(item))
            .map(|_| ())
            .ok_or(ITEM_NOT_FOUND)
    }
}

fn store(ops: &Double, dir: &Path) -> KeptStore<Double> {
    KeptStore::in_directory(ops.clone(), "com.exact.vault", dir).unwrap()
}

#[test]
fn a_write_after_another_writer_changes_nothing() {
    let (ops, dir) = (Double::default(), tempfile::tempdir().unwrap());
    let (store, other) = (store(&ops, dir.path()), store(&ops, dir.path()));
    let name = "totp.entries";
    assert_eq!(store.write(name, Some(None), Some(KEY)), Ok(true));
    assert_eq!(other.write(name, None, Some("newer")), Ok(true));
    assert_eq!(store.write(name, Some(Some(KEY)), Some("stale")), Ok(false));
    assert_eq!(store.write(name, Some(Some(KEY)), None), Ok(false));
    assert_eq!(store.read(name), Ok(Some("newer".into())));
    assert_eq!(store.write(name, Some(Some("newer")), None), Ok(true));
    assert_eq!(store.read(name), Ok(None));
    assert_eq!(store.write(name, Some(Some(KEY)), Some(KEY)), Ok(false));
}

#[test]
fn before_first_unlock_a_kept_name_is_unavailable_even_when_absent() {
    let (ops, dir) = (Double::default(), tempfile::tempdir().unwrap());
    let store = store(&ops, dir.path());
    assert_eq!(store.write("totp.entries", None, Some(KEY)), Ok(true));
    ops.locked.store(true, Ordering::SeqCst);
    for name in ["totp.entries", "never.kept"] {
        let read = store.read(name);
        assert!(
            matches!(read, Err(ref m) if m.starts_with("unavailable before first unlock") && !m.contains(KEY)),
            "{name}: {read:?}"
        );
    }
    let write = store.write("totp.entries", None, Some("later"));
    assert!(write.is_err(), "{write:?}");
    ops.locked.store(false, Ordering::SeqCst);
    assert_eq!(store.read("totp.entries"), Ok(Some(KEY.into())));
    assert_eq!(store.read("never.kept"), Ok(None));
}

#[test]
fn a_name_outside_the_grant_grammar_is_refused_before_the_keychain() {
    let (ops, dir) = (Double::default(), tempfile::tempdir().unwrap());
    let store = store(&ops, dir.path());
    for name in ["", "Totp", "a/b", &"x".repeat(65)] {
        assert!(store.read(name).is_err(), "{name}");
        assert!(store.write(name, None, Some(KEY)).is_err(), "{name}");
    }
    assert!(ops.items.lock().unwrap().is_empty());
}

#[test]
fn an_app_is_named_by_its_bundle_identifier() {
    let dir = tempfile::tempdir().unwrap();
    for app in ["", ".hidden", "a/b"] {
        assert!(
            KeptStore::in_directory(Double::default(), app, dir.path()).is_err(),
            "{app}"
        );
    }
}
