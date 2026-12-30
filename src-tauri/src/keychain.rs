//! Stage 6.2 — Keychain & Vault Secrets (`src/keychain.rs`).
//!
//! Uses `keyring v3.6.3` in production (matching the original binary) behind an
//! injectable `KeychainStore` trait with an in-memory mock for headless CI/tests.
//!
//! Verified `.rodata` evidence:
//! - Error prefixes: `"keychain entry (...): ..."`, `"keychain get (...): ..."`,
//!   `"keychain set (...): ..."`, `"keychain delete (...): ..."` (`0xd9802`, `0xdcf3a`,
//!   `0xe9159`, `0xf09cd`).
//! - Vault secret key rule (`0x1bb2790`):
//!   `"vault secret key must start with benaios.keys: or vk:"`
//! - Vault secret value length error (`0x1bb2746`):
//!   `"vault secret value has an invalid length"`
//! - Fallback warning (`0x15297b`):
//!   `"keychain: this build has no OS credential store (keyring fell back to its in-memory mock) — session tokens will not survive a restart"`
//!
//! Unknown / Partial details:
//! - Exact original `keyring::Entry::new(service, user)` service string is not
//!   directly recovered; uses the verified app identifier `"com.benaios.context"`.
//! - Exact original upper byte-length bound for `vault_secret_set` values is not
//!   recovered; only empty values are rejected.
//! - Secret values are never logged in error messages or diagnostics.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const KEYRING_SERVICE: &str = "com.secondbrain.desktop";
pub const LEGACY_KEYRING_SERVICE: &str = "com.benaios.context";

const VAULT_SECRET_PREFIX_NEW_KEYS: &str = "secondbrain.keys:";
const VAULT_SECRET_PREFIX_KEYS: &str = "benaios.keys:";
const VAULT_SECRET_PREFIX_VK: &str = "vk:";
const MSG_INVALID_VAULT_SECRET_KEY: &str =
    "vault secret key must start with secondbrain.keys:, benaios.keys:, or vk:";
const MSG_INVALID_VAULT_SECRET_VALUE: &str = "vault secret value has an invalid length";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretNamespace {
    Keychain,
    VaultSecret,
}

/// Abstract credential store enabling headless in-memory tests without a desktop keyring.
pub trait KeychainStore: Send + Sync {
    fn get(&self, ns: SecretNamespace, key: &str) -> Result<Option<String>, String>;
    fn set(&self, ns: SecretNamespace, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, ns: SecretNamespace, key: &str) -> Result<(), String>;
}

/// Production OS keyring store backed by `keyring v3.6.3`.
#[derive(Default)]
pub struct OsKeyringStore;

impl OsKeyringStore {
    fn entry_for(service: &str, key: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(service, key).map_err(|e| format!("keychain entry ({key}): {e}"))
    }

    fn entry(key: &str) -> Result<keyring::Entry, String> {
        Self::entry_for(KEYRING_SERVICE, key)
    }

    fn legacy_entry(key: &str) -> Result<keyring::Entry, String> {
        Self::entry_for(LEGACY_KEYRING_SERVICE, key)
    }
}

impl KeychainStore for OsKeyringStore {
    fn get(&self, _ns: SecretNamespace, key: &str) -> Result<Option<String>, String> {
        let entry = Self::entry(key)?;
        match entry.get_password() {
            Ok(v) => return Ok(Some(v)),
            Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(format!("keychain get ({key}): {e}")),
        }
        // Safe dual-read migration from legacy service without deleting old credentials.
        let legacy = Self::legacy_entry(key)?;
        match legacy.get_password() {
            Ok(v) => {
                if let Ok(()) = entry.set_password(&v) {
                    let _ = entry.get_password();
                }
                Ok(Some(v))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("keychain get ({key}): {e}")),
        }
    }

    fn set(&self, _ns: SecretNamespace, key: &str, value: &str) -> Result<(), String> {
        let entry = Self::entry(key)?;
        entry
            .set_password(value)
            .map_err(|e| format!("keychain set ({key}): {e}"))
    }

    fn delete(&self, _ns: SecretNamespace, key: &str) -> Result<(), String> {
        let entry = Self::entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("keychain delete ({key}): {e}")),
        }
    }
}

/// In-memory credential store with structurally separate maps per namespace.
#[derive(Default)]
pub struct InMemoryKeychainStore {
    keychain: Mutex<HashMap<String, String>>,
    vault_secrets: Mutex<HashMap<String, String>>,
}

impl InMemoryKeychainStore {
    fn map(&self, ns: SecretNamespace) -> &Mutex<HashMap<String, String>> {
        match ns {
            SecretNamespace::Keychain => &self.keychain,
            SecretNamespace::VaultSecret => &self.vault_secrets,
        }
    }
}

impl KeychainStore for InMemoryKeychainStore {
    fn get(&self, ns: SecretNamespace, key: &str) -> Result<Option<String>, String> {
        let guard = self
            .map(ns)
            .lock()
            .map_err(|_| format!("keychain get ({key}): lock poisoned"))?;
        Ok(guard.get(key).cloned())
    }

    fn set(&self, ns: SecretNamespace, key: &str, value: &str) -> Result<(), String> {
        let mut guard = self
            .map(ns)
            .lock()
            .map_err(|_| format!("keychain set ({key}): lock poisoned"))?;
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, ns: SecretNamespace, key: &str) -> Result<(), String> {
        let mut guard = self
            .map(ns)
            .lock()
            .map_err(|_| format!("keychain delete ({key}): lock poisoned"))?;
        guard.remove(key);
        Ok(())
    }
}

#[derive(Clone)]
pub struct KeychainState(Arc<dyn KeychainStore>);

impl Default for KeychainState {
    fn default() -> Self {
        Self(Arc::new(OsKeyringStore))
    }
}

impl KeychainState {
    pub fn with_store(store: Arc<dyn KeychainStore>) -> Self {
        Self(store)
    }

    pub fn store(&self) -> Arc<dyn KeychainStore> {
        self.0.clone()
    }

    pub fn keychain_get(&self, service_key: &str) -> Result<Option<String>, String> {
        validate_keychain_key(service_key)?;
        self.0.get(SecretNamespace::Keychain, service_key)
    }

    pub fn keychain_set(&self, service_key: &str, value: &str) -> Result<(), String> {
        validate_keychain_key(service_key)?;
        self.0.set(SecretNamespace::Keychain, service_key, value)
    }

    pub fn keychain_delete(&self, service_key: &str) -> Result<(), String> {
        validate_keychain_key(service_key)?;
        self.0.delete(SecretNamespace::Keychain, service_key)
    }

    pub fn vault_secret_get(&self, key: &str) -> Result<Option<String>, String> {
        validate_vault_secret_key(key)?;
        self.0.get(SecretNamespace::VaultSecret, key)
    }

    pub fn vault_secret_set(&self, key: &str, value: &str) -> Result<(), String> {
        validate_vault_secret_key(key)?;
        validate_vault_secret_value(value)?;
        self.0.set(SecretNamespace::VaultSecret, key, value)
    }

    pub fn vault_secret_delete(&self, key: &str) -> Result<(), String> {
        validate_vault_secret_key(key)?;
        self.0.delete(SecretNamespace::VaultSecret, key)
    }
}

fn is_vault_secret_key(key: &str) -> bool {
    key.starts_with(VAULT_SECRET_PREFIX_NEW_KEYS)
        || key.starts_with(VAULT_SECRET_PREFIX_KEYS)
        || key.starts_with(VAULT_SECRET_PREFIX_VK)
}

fn validate_keychain_key(service_key: &str) -> Result<(), String> {
    if service_key.trim().is_empty() {
        return Err("keychain entry (): key must not be empty".to_string());
    }
    if is_vault_secret_key(service_key) {
        return Err(format!(
            "keychain entry ({service_key}): reserved vault secret prefix"
        ));
    }
    Ok(())
}

fn validate_vault_secret_key(key: &str) -> Result<(), String> {
    if !is_vault_secret_key(key) {
        return Err(MSG_INVALID_VAULT_SECRET_KEY.to_string());
    }
    Ok(())
}

fn validate_vault_secret_value(value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(MSG_INVALID_VAULT_SECRET_VALUE.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingStore;

    impl KeychainStore for FailingStore {
        fn get(&self, _ns: SecretNamespace, key: &str) -> Result<Option<String>, String> {
            Err(format!("keychain get ({key}): backend unavailable"))
        }

        fn set(&self, _ns: SecretNamespace, key: &str, _value: &str) -> Result<(), String> {
            Err(format!("keychain set ({key}): backend unavailable"))
        }

        fn delete(&self, _ns: SecretNamespace, key: &str) -> Result<(), String> {
            Err(format!("keychain delete ({key}): backend unavailable"))
        }
    }

    #[test]
    fn keychain_crud_missing_and_namespace_isolation() {
        let state = KeychainState::with_store(Arc::new(InMemoryKeychainStore::default()));

        assert_eq!(state.keychain_get("session-v2:https://ex").unwrap(), None);
        state
            .keychain_set("session-v2:https://ex", "tok-123")
            .unwrap();
        assert_eq!(
            state.keychain_get("session-v2:https://ex").unwrap(),
            Some("tok-123".to_string())
        );

        // Vault secret prefixes are rejected from the general keychain namespace.
        assert!(state.keychain_get("secondbrain.keys:v1|u1").is_err());
        assert!(state.keychain_get("benaios.keys:v1|u1").is_err());
        assert!(state.keychain_set("vk:v1:1", "secret").is_err());
        assert!(state.keychain_delete("vk:v1:1").is_err());

        // Non-vault prefixes are rejected from vault_secret_*.
        assert_eq!(
            state.vault_secret_get("session-v2:https://ex").unwrap_err(),
            MSG_INVALID_VAULT_SECRET_KEY
        );
        assert_eq!(
            state.vault_secret_set("vk:v1:1", "").unwrap_err(),
            MSG_INVALID_VAULT_SECRET_VALUE
        );

        state
            .vault_secret_set("secondbrain.keys:v1|u1", "k0")
            .unwrap();
        state.vault_secret_set("benaios.keys:v1|u1", "k1").unwrap();
        state.vault_secret_set("vk:v1:1", "k2").unwrap();
        assert_eq!(
            state.vault_secret_get("secondbrain.keys:v1|u1").unwrap(),
            Some("k0".to_string())
        );
        assert_eq!(
            state.vault_secret_get("benaios.keys:v1|u1").unwrap(),
            Some("k1".to_string())
        );
        assert_eq!(
            state.vault_secret_get("vk:v1:1").unwrap(),
            Some("k2".to_string())
        );

        state.keychain_delete("session-v2:https://ex").unwrap();
        assert_eq!(state.keychain_get("session-v2:https://ex").unwrap(), None);
        // Deleting missing entry succeeds idempotently.
        state.keychain_delete("session-v2:https://ex").unwrap();
        state.vault_secret_delete("vk:v1:1").unwrap();
        assert_eq!(state.vault_secret_get("vk:v1:1").unwrap(), None);
    }

    #[test]
    fn backend_failures_preserve_error_prefixes_without_leaking_values() {
        let state = KeychainState::with_store(Arc::new(FailingStore));
        let secret = "super-secret-value-do-not-log";

        let get_err = state.keychain_get("k").unwrap_err();
        assert!(get_err.starts_with("keychain get (k):"));

        let set_err = state.keychain_set("k", secret).unwrap_err();
        assert!(set_err.starts_with("keychain set (k):"));
        assert!(!set_err.contains(secret));

        let del_err = state.keychain_delete("k").unwrap_err();
        assert!(del_err.starts_with("keychain delete (k):"));

        let vs_set_err = state.vault_secret_set("vk:1:2", secret).unwrap_err();
        assert!(vs_set_err.starts_with("keychain set (vk:1:2):"));
        assert!(!vs_set_err.contains(secret));
    }
}
