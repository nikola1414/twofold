//! The provider API key (architecture 8): `TWOFOLD_API_KEY` overrides, else the OS keychain.
//! The key is never printed, logged or written to a file by Twofold.

use crate::Error;

pub const ENV: &str = "TWOFOLD_API_KEY";

pub trait KeyStore {
    fn get(&self) -> Result<Option<String>, Error>;
    fn set(&self, key: &str) -> Result<(), Error>;
}

/// Windows Credential Manager, macOS Keychain, Linux kernel keyutils.
// ponytail: Linux keyutils keys last for the login session; add the secret-service feature if users want them kept across reboots.
pub struct OsKeyStore;

fn entry() -> Result<keyring::Entry, Error> {
    keyring::Entry::new("twofold", "mt-api-key").map_err(|e| Error(format!("keychain: {e}")))
}

impl KeyStore for OsKeyStore {
    fn get(&self) -> Result<Option<String>, Error> {
        match entry()?.get_password() {
            Ok(k) => Ok(Some(k)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error(format!("keychain: {e}"))),
        }
    }
    fn set(&self, key: &str) -> Result<(), Error> {
        entry()?
            .set_password(key)
            .map_err(|e| Error(format!("keychain: {e}")))
    }
}

/// The key to use: the environment variable if set and not empty, else the store.
pub fn resolve(store: &dyn KeyStore) -> Result<Option<String>, Error> {
    match std::env::var(ENV) {
        Ok(k) if !k.trim().is_empty() => Ok(Some(k)),
        // An unreachable keychain (e.g. keyutils blocked in a container) is not fatal:
        // keyless endpoints still work, and a keyed one answers 401.
        _ => Ok(store.get().unwrap_or_else(|e| {
            eprintln!("warning: {}; continuing without an API key", e.0);
            None
        })),
    }
}

#[cfg(test)]
pub struct MemoryStore(pub std::cell::RefCell<Option<String>>);

#[cfg(test)]
impl KeyStore for MemoryStore {
    fn get(&self) -> Result<Option<String>, Error> {
        Ok(self.0.borrow().clone())
    }
    fn set(&self, key: &str) -> Result<(), Error> {
        *self.0.borrow_mut() = Some(key.to_string());
        Ok(())
    }
}
