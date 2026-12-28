//! The OS credential store for account secrets: Keychain on macOS and
//! iOS, Windows Credential Manager, Secret Service on Linux, a file encrypted
//! with an Android Keystore key.

use std::sync::Arc;

use keyring_core::CredentialStore;

/// Options of the platform store for each item. iOS: readable also while
/// locked, for syncing in the background, but never on another device, so
/// that backups hold no usable secret.
pub const ITEM_MODIFIERS: &[(&str, &str)] = if cfg!(target_os = "ios") {
    &[("access-policy", "after-first-unlock-this-device-only")]
} else {
    &[]
};

/// Android's file with the encrypted secrets (without `.xml`); the backup
/// rules in `mobile/android` leave it out.
pub const ANDROID_FILE: &str = "keyring-default";

/// Creates the platform credential store. Fails on Linux without a running
/// Secret Service (e.g. minimal window managers without GNOME Keyring/KWallet).
pub fn platform_store() -> keyring_core::Result<Arc<CredentialStore>> {
    #[cfg(target_os = "macos")]
    let store: Arc<CredentialStore> = apple_native_keyring_store::keychain::Store::new()?;
    #[cfg(target_os = "windows")]
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()?;
    #[cfg(target_os = "linux")]
    let store: Arc<CredentialStore> = zbus_secret_service_keyring_store::Store::new()?;
    #[cfg(target_os = "ios")]
    let store: Arc<CredentialStore> = apple_native_keyring_store::protected::Store::new()?;
    #[cfg(target_os = "android")]
    let store: Arc<CredentialStore> = android_store()?;
    Ok(store)
}

/// Without its key, which stays on the phone it was made on, the file is
/// useless and blocks the store: start anew, so that the accounts ask for their
/// credentials.
#[cfg(target_os = "android")]
fn android_store() -> keyring_core::Result<Arc<android_native_keyring_store::Store>> {
    use android_native_keyring_store::Store;

    let config = [("filename", ANDROID_FILE)].into();
    Store::new_with_configuration(&config).or_else(|e| match e {
        keyring_core::Error::BadStoreFormat(reason) => {
            tracing::warn!(%reason, "replacing the unreadable credential store");
            Store::delete(&config)?;
            Store::new_with_configuration(&config)
        }
        e => Err(e),
    })
}
