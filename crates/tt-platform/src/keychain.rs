//! The OS credential store for account secrets: macOS Keychain, Windows
//! Credential Manager, Secret Service on Linux.

use std::sync::Arc;

use keyring_core::CredentialStore;

/// Creates the platform credential store. Fails on Linux without a running
/// Secret Service (e.g. minimal window managers without GNOME Keyring/KWallet).
pub fn platform_store() -> keyring_core::Result<Arc<CredentialStore>> {
    #[cfg(target_os = "macos")]
    let store: Arc<CredentialStore> = apple_native_keyring_store::keychain::Store::new()?;
    #[cfg(target_os = "windows")]
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()?;
    #[cfg(target_os = "linux")]
    let store: Arc<CredentialStore> = zbus_secret_service_keyring_store::Store::new()?;
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    let store: Arc<CredentialStore> = return Err(keyring_core::Error::NotSupportedByStore(
        "no credential store on this platform".into(),
    ));
    Ok(store)
}
