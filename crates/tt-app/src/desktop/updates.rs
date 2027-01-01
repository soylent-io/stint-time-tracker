//! [`Updates`] on macOS, Windows and Linux.

use std::path::PathBuf;

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use tt_core::dirs::{APP_ID, AppDirs};
use tt_core::update::{MANIFEST, Version, fetch};
use tt_platform::update::{
    self, AppNames, InstallError, InstallKind, Installed, ThisComputer, install_kind,
};

use crate::app::{Checked, Update, Updates};
use crate::ui::{APP_NAME, SHORT_NAME};

/// From `packaging/update-signing*.pub` (build.rs); empty without the files.
const KEYS: &str = env!("STINT_UPDATE_KEYS");
/// The newest release that is not a pre-release.
const RELEASE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest/download/");
const NAMES: AppNames = AppNames {
    name: APP_NAME,
    package: SHORT_NAME,
    id: APP_ID,
};
const UNVERIFIED_CHECK: &str = "The answer of the update server could not be verified.";
const NOT_INSTALLED: &str = "The update could not be installed. The log has the details.";

#[derive(Debug, Clone)]
pub struct Desktop {
    url: String,
    /// Set with another `url`: for tests between release candidates.
    prereleases: bool,
    /// A signature by any of them counts.
    keys: Vec<fetch::PublicKey>,
    /// Emptied at the start and before each download.
    dir: PathBuf,
}

impl Desktop {
    /// `url`: a manifest to use instead of the newest release's.
    pub fn new(dirs: &AppDirs, url: Option<String>) -> Self {
        Self {
            prereleases: url.is_some(),
            url: url.unwrap_or_else(|| format!("{RELEASE}{MANIFEST}")),
            keys: KEYS
                .split_whitespace()
                .map(|key| fetch::public_key(key).expect("checked by build.rs"))
                .collect(),
            dir: dirs.updates_dir.clone(),
        }
    }

    /// Removes what an earlier update left. Before any download; blocking.
    pub fn clean(&self) {
        if cfg!(target_os = "macos")
            && let Some(kind) = install_kind(&NAMES)
        {
            update::clean(&ThisComputer, &kind, &self.dir);
        }
        fetch::clean(&self.dir);
    }

    /// Checks for the app installed as `kind`; `None`: not by an installer.
    async fn check_for(self, kind: Option<InstallKind>) -> Result<Checked, String> {
        let Some(kind) = kind.filter(|_| !self.keys.is_empty()) else {
            return Ok(Checked::Unavailable);
        };
        let client = fetch::client().map_err(|e| logged(&e))?;
        let manifest = fetch::manifest(&client, &self.url, &self.keys)
            .await
            .map_err(|e| {
                let text = logged(&e);
                match e {
                    fetch::Error::Failed(_) => text,
                    fetch::Error::Unverified(_) => UNVERIFIED_CHECK.to_owned(),
                }
            })?;
        let Some(manifest) = manifest else {
            tracing::info!(url = self.url, "no update manifest published");
            return Ok(Checked::UpToDate);
        };
        let offer = manifest
            .offer(
                Version::current(),
                &kind.manifest_key(std::env::consts::ARCH),
                self.prereleases,
            )
            .inspect_err(|e| tracing::warn!(error = e, "update"))?;
        Ok(offer.map_or(Checked::UpToDate, |offer| {
            Checked::Newer(Update { offer, kind })
        }))
    }
}

fn logged(e: &fetch::Error) -> String {
    tracing::warn!(error = ?e, "update");
    e.to_string()
}

impl Updates for Desktop {
    fn check(&self) -> BoxFuture<'static, Result<Checked, String>> {
        let this = self.clone();
        async move {
            // Off the async threads: on Linux it asks the package manager.
            let kind = tokio::task::spawn_blocking(|| install_kind(&NAMES));
            let kind = kind.await.ok().flatten();
            if kind.as_ref().is_some_and(InstallKind::is_package) && update::is_replaced() {
                return Ok(Checked::Replaced);
            }
            this.check_for(kind).await
        }
        .boxed()
    }

    fn download(
        &self,
        Update { offer, kind }: Update,
        mut progress: Box<dyn FnMut(u8) + Send>,
    ) -> BoxFuture<'static, Result<PathBuf, String>> {
        let this = self.clone();
        async move {
            let client = fetch::client().map_err(|e| logged(&e))?;
            let size = offer.artifact.size.max(1);
            let mut shown = 0;
            let progress = move |bytes: u64| {
                let percent = u8::try_from(bytes * 100 / size).unwrap_or(100);
                if percent != shown {
                    shown = percent;
                    progress(percent);
                }
            };
            fetch::download(
                &client,
                &offer,
                &this.keys,
                &this.dir,
                kind.extension(),
                progress,
            )
            .await
            .map_err(|e| logged(&e))
        }
        .boxed()
    }

    fn install(
        &self,
        kind: InstallKind,
        file: PathBuf,
    ) -> BoxFuture<'static, Result<Installed, String>> {
        async move {
            // Not a task of the runtime, which would wait for it when the user
            // quits; the next start cleans up.
            let (done, installed) = oneshot::channel();
            std::thread::spawn(move || {
                let result = update::install(&ThisComputer, &kind, &file, &NAMES).map_err(|e| {
                    tracing::error!(error = ?e, "installing the update failed");
                    match e {
                        InstallError::Failed(_) => NOT_INSTALLED.to_owned(),
                        InstallError::Unverified(_) => fetch::UNVERIFIED.to_owned(),
                        InstallError::OldSystem(needed) => {
                            format!("The new version needs macOS {needed} or newer.")
                        }
                    }
                });
                let _ = done.send(result);
            });
            installed
                .await
                .unwrap_or_else(|_| Err(NOT_INSTALLED.to_owned()))
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_are_on_github() {
        let desktop = Desktop::new(&AppDirs::in_profile("/p".as_ref()), None);
        assert_eq!(
            desktop.url,
            "https://github.com/soylent-io/stint-time-tracker/releases/latest/download/latest.json"
        );
        assert!(!desktop.prereleases);
    }

    #[tokio::test]
    async fn builds_without_installer_or_key_make_no_request() {
        let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let check = |key: Option<&str>, kind| {
            Desktop {
                keys: key
                    .iter()
                    .map(|key| fetch::public_key(key).unwrap())
                    .collect(),
                // Port 9 (discard): any request fails.
                ..Desktop::new(
                    &AppDirs::in_profile("/nowhere".as_ref()),
                    Some("http://127.0.0.1:9/latest.json".into()),
                )
            }
            .check_for(kind)
        };
        assert_eq!(check(Some(key), None).await, Ok(Checked::Unavailable));
        assert_eq!(
            check(None, Some(InstallKind::Msi)).await,
            Ok(Checked::Unavailable)
        );
        assert!(check(Some(key), Some(InstallKind::Msi)).await.is_err());
    }
}
