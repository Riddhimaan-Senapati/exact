//! The secrets that the module keeps with `exact:secrets`.
use exact_secrets::{CredentialLease, LeasedBackend, SecretError};
use exact_service_secrets::SecretStore;
use std::sync::Mutex;

type Open<S> = Box<dyn FnMut() -> Result<S, SecretError> + Send>;

/// The records of a leased store, by the names of `secret.keep`.
pub struct Kept<S>(Mutex<(Open<S>, Option<S>)>);

impl<S: LeasedBackend> Kept<S> {
    /// The store opens for the first secret. One that does not open is tried again for the next.
    pub fn new(open: impl FnMut() -> Result<S, SecretError> + Send + 'static) -> Self {
        Self(Mutex::new((Box::new(open), None)))
    }

    fn with<T>(
        &self,
        run: impl FnOnce(&dyn CredentialLease) -> Result<T, SecretError>,
    ) -> Result<T, String> {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (open, store) = &mut *held;
        let serve = || {
            let store = match store {
                Some(store) => store,
                none => none.insert(open()?),
            };
            let lease = store.lease()?;
            run(&lease)
        };
        serve().map_err(|e| e.to_string())
    }
}

impl<S: LeasedBackend> SecretStore for Kept<S> {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        self.with(|lease| lease.read_credential(name))
    }

    fn write(
        &self,
        name: &str,
        seen: Option<Option<&str>>,
        value: Option<&str>,
    ) -> Result<bool, String> {
        self.with(|lease| {
            if let Some(seen) = seen {
                if lease.read_credential(name)?.as_deref() != seen {
                    return Ok(false);
                }
            }
            lease.write_credential(name, value)?;
            Ok(true)
        })
    }
}
