//! API keys. They live only in the OS keychain (agents.md, rule 4).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::model::ProviderKind;

/// Keychain service name of every PaperZ key; the user name is the provider.
const SERVICE: &str = "paperz";

/// Errors from a key store. They never contain a key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("the API key is empty or contains spaces or other invalid characters")]
    Invalid,
    #[error("{0} does not use an API key")]
    NotNeeded(ProviderKind),
    #[error("the system keychain failed: {0}")]
    Keychain(String),
}

/// Where API keys are kept. Calls may block.
pub trait KeyStore: Send + Sync {
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, KeyError>;
    /// Stores a key, replacing any earlier one. Surrounding whitespace is dropped.
    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), KeyError>;
    /// Removes a key. Removing one that is not there is fine.
    fn delete(&self, provider: ProviderKind) -> Result<(), KeyError>;
}

/// The trimmed key, if it can be sent as an HTTP header.
fn checked(provider: ProviderKind, key: &str) -> Result<&str, KeyError> {
    if !provider.needs_key() {
        return Err(KeyError::NotNeeded(provider));
    }
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(KeyError::Invalid);
    }
    Ok(key)
}

/// The OS keychain.
#[derive(Debug, Clone, Copy, Default)]
pub struct Keychain;

impl Keychain {
    fn entry(provider: ProviderKind) -> Result<keyring::Entry, KeyError> {
        keyring::Entry::new(SERVICE, provider.as_str()).map_err(failed)
    }
}

fn failed(error: keyring::Error) -> KeyError {
    KeyError::Keychain(match error {
        keyring::Error::BadEncoding(_) => "the stored key is not text".to_owned(),
        other => other.to_string(),
    })
}

impl KeyStore for Keychain {
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, KeyError> {
        match Self::entry(provider)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(failed(e)),
        }
    }

    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), KeyError> {
        let key = checked(provider, key)?;
        Self::entry(provider)?.set_password(key).map_err(failed)
    }

    fn delete(&self, provider: ProviderKind) -> Result<(), KeyError> {
        match Self::entry(provider)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(failed(e)),
        }
    }
}

/// Keys in memory, for tests.
#[derive(Default)]
pub struct MemoryKeys(Mutex<HashMap<ProviderKind, String>>);

impl KeyStore for MemoryKeys {
    fn get(&self, provider: ProviderKind) -> Result<Option<String>, KeyError> {
        let keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(keys.get(&provider).cloned())
    }

    fn set(&self, provider: ProviderKind, key: &str) -> Result<(), KeyError> {
        let key = checked(provider, key)?.to_owned();
        let mut keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        keys.insert(provider, key);
        Ok(())
    }

    fn delete(&self, provider: ProviderKind) -> Result<(), KeyError> {
        let mut keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        keys.remove(&provider);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_trimmed_and_checked() {
        let keys = MemoryKeys::default();
        let kind = ProviderKind::Anthropic;
        assert_eq!(keys.set(kind, "  key-1\r\n"), Ok(()));
        assert_eq!(keys.get(kind), Ok(Some("key-1".to_owned())));
        for bad in ["", " \n", "a b", "a\nb", "khóa"] {
            assert_eq!(keys.set(kind, bad), Err(KeyError::Invalid), "{bad:?}");
        }
        assert_eq!(
            keys.set(ProviderKind::Ollama, "x"),
            Err(KeyError::NotNeeded(ProviderKind::Ollama))
        );
        assert_eq!(keys.delete(kind), Ok(()));
        assert_eq!(keys.delete(kind), Ok(()));
        assert_eq!(keys.get(kind), Ok(None));
    }
}
