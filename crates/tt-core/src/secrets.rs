//! Account secrets in the OS credential store (Keychain, Credential Manager,
//! Secret Service, Android Keystore) via `keyring-core`. The platform store is chosen by
//! `tt-platform`; tests use `keyring_core::mock`.
//!
//! One item per account: service `tt.<account-id>`, user `credentials`, value
//! the JSON-encoded [`Credentials`]. Secrets never go to files, the database
//! or logs.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error};

use crate::model::AccountId;
use crate::os::Os;
use crate::provider::Credentials;

const USER: &str = "credentials";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// No credential store, or it refused access (e.g. no Secret Service on Linux).
    Unavailable(String),
    /// The store reported another failure.
    Failed(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(detail) => write!(
                f,
                "the system credential store ({}) is not available: {detail}",
                store_name()
            ),
            Self::Failed(detail) => write!(f, "the system credential store failed: {detail}"),
        }
    }
}

impl std::error::Error for SecretError {}

/// Name of the OS credential store, for error messages.
pub fn store_name() -> &'static str {
    store_name_on(Os::current())
}

const fn store_name_on(os: Os) -> &'static str {
    match os {
        Os::MacOs => "macOS Keychain",
        Os::Windows => "Windows Credential Manager",
        Os::Linux => "Secret Service (e.g. GNOME Keyring or KWallet)",
        Os::Ios => "iOS Keychain",
        Os::Android => "Android Keystore",
    }
}

fn map(e: Error) -> SecretError {
    match e {
        Error::NoStorageAccess(p) => SecretError::Unavailable(p.to_string()),
        Error::NoDefaultStore => SecretError::Unavailable("no credential store configured".into()),
        other => SecretError::Failed(other.to_string()),
    }
}

/// Where account secrets are kept.
pub trait SecretStore: Send + Sync {
    fn save(&self, account: AccountId, credentials: &Credentials) -> Result<(), SecretError>;
    /// `Ok(None)` when no secret is stored.
    fn load(&self, account: AccountId) -> Result<Option<Credentials>, SecretError>;
    /// Deleting a missing secret succeeds.
    fn delete(&self, account: AccountId) -> Result<(), SecretError>;
}

/// [`SecretStore`] backed by a `keyring-core` credential store.
pub struct KeyringSecrets {
    store: Option<Arc<CredentialStore>>,
    modifiers: HashMap<&'static str, &'static str>,
}

impl KeyringSecrets {
    pub fn new(store: Arc<CredentialStore>) -> Self {
        Self {
            store: Some(store),
            modifiers: HashMap::new(),
        }
    }

    /// Options that `store` takes for each item.
    #[must_use]
    pub fn with_modifiers(mut self, modifiers: &[(&'static str, &'static str)]) -> Self {
        self.modifiers = modifiers.iter().copied().collect();
        self
    }

    /// No platform store could be created; every call fails with `Unavailable`.
    pub fn unavailable() -> Self {
        Self {
            store: None,
            modifiers: HashMap::new(),
        }
    }

    fn entry(&self, account: AccountId) -> Result<Entry, SecretError> {
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| SecretError::Unavailable("no credential store found".into()))?;
        Entry::new_in_store_with_modifiers(store, &service(account), USER, &self.modifiers)
            .map_err(map)
    }
}

/// Keychain service name of an account.
pub fn service(account: AccountId) -> String {
    format!("tt.{account}")
}

impl SecretStore for KeyringSecrets {
    fn save(&self, account: AccountId, credentials: &Credentials) -> Result<(), SecretError> {
        let value =
            serde_json::to_string(credentials).map_err(|e| SecretError::Failed(e.to_string()))?;
        self.entry(account)?.set_password(&value).map_err(map)
    }

    fn load(&self, account: AccountId) -> Result<Option<Credentials>, SecretError> {
        match self.entry(account)?.get_password() {
            Ok(value) => serde_json::from_str(&value)
                .map(Some)
                .map_err(|e| SecretError::Failed(e.to_string())),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(map(e)),
        }
    }

    fn delete(&self, account: AccountId) -> Result<(), SecretError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(map(e)),
        }
    }
}

/// In-memory secrets for tests and development.
#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
pub struct MemorySecrets {
    items: std::sync::Mutex<std::collections::HashMap<AccountId, Credentials>>,
    /// When set, every call fails with this error.
    pub fail: std::sync::Mutex<Option<SecretError>>,
}

#[cfg(any(test, feature = "test-support"))]
impl MemorySecrets {
    pub fn contains(&self, account: AccountId) -> bool {
        self.items.lock().unwrap().contains_key(&account)
    }

    fn check(&self) -> Result<(), SecretError> {
        self.fail.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl SecretStore for MemorySecrets {
    fn save(&self, account: AccountId, credentials: &Credentials) -> Result<(), SecretError> {
        self.check()?;
        self.items
            .lock()
            .unwrap()
            .insert(account, credentials.clone());
        Ok(())
    }

    fn load(&self, account: AccountId) -> Result<Option<Credentials>, SecretError> {
        self.check()?;
        Ok(self.items.lock().unwrap().get(&account).cloned())
    }

    fn delete(&self, account: AccountId) -> Result<(), SecretError> {
        self.check()?;
        self.items.lock().unwrap().remove(&account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use keyring_core::mock;

    use super::*;

    fn creds() -> Credentials {
        Credentials::from([
            ("client_id".to_owned(), "id-123".to_owned()),
            ("client_secret".to_owned(), "s3cr3t-value".to_owned()),
        ])
    }

    #[test]
    fn keyring_round_trip_and_delete() {
        let secrets = KeyringSecrets::new(mock::Store::new().unwrap());
        let account = AccountId::new();
        assert_eq!(secrets.load(account), Ok(None));
        secrets.save(account, &creds()).unwrap();
        assert_eq!(secrets.load(account), Ok(Some(creds())));
        secrets.delete(account).unwrap();
        assert_eq!(secrets.load(account), Ok(None));
        // Deleting again is fine.
        secrets.delete(account).unwrap();
    }

    #[test]
    fn accounts_use_separate_items() {
        let secrets = KeyringSecrets::new(mock::Store::new().unwrap());
        let (a, b) = (AccountId::new(), AccountId::new());
        secrets.save(a, &creds()).unwrap();
        assert_eq!(secrets.load(b), Ok(None));
        assert_eq!(service(a), format!("tt.{a}"));
    }

    #[test]
    fn no_storage_access_is_reported_as_unavailable() {
        let store = mock::Store::new().unwrap();
        let account = AccountId::new();
        let entry = Entry::new_in_store(
            &(store.clone() as Arc<CredentialStore>),
            &service(account),
            USER,
        )
        .unwrap();
        let cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
        cred.set_error(Error::NoStorageAccess(Box::new(std::io::Error::other(
            "locked",
        ))));
        let secrets = KeyringSecrets::new(store);
        let error = secrets.save(account, &creds()).unwrap_err();
        assert!(matches!(error, SecretError::Unavailable(_)), "{error:?}");
        assert!(error.to_string().contains(store_name()), "{error}");
    }

    #[test]
    fn mobile_stores_have_their_own_names() {
        assert_eq!(store_name_on(Os::Ios), "iOS Keychain");
        assert_eq!(store_name_on(Os::Android), "Android Keystore");
    }

    #[test]
    fn missing_store_is_unavailable() {
        let error = KeyringSecrets::unavailable()
            .save(AccountId::new(), &creds())
            .unwrap_err();
        assert!(matches!(error, SecretError::Unavailable(_)));
    }
}
