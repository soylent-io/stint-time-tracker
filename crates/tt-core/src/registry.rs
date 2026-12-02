//! Available provider implementations. `tt-app` registers them at startup
//! (core depends on no provider crate).

use std::fmt;
use std::sync::Arc;

use crate::model::ProviderKind;
use crate::provider::{Capabilities, Credentials, Provider, SetupInfo};

/// Builds a provider from credentials. Must not do network I/O.
pub type Factory = Arc<dyn Fn(Credentials) -> Arc<dyn Provider> + Send + Sync>;

/// Warnings about credentials as typed (e.g. a server URL without
/// encryption), shown in the connect dialog. Pure, no network.
#[derive(Clone, Copy)]
pub struct CredentialCheck(pub fn(&Credentials) -> Vec<String>);

impl CredentialCheck {
    pub fn warnings(&self, credentials: &Credentials) -> Vec<String> {
        (self.0)(credentials)
    }
}

impl Default for CredentialCheck {
    /// No warnings.
    fn default() -> Self {
        Self(|_| Vec::new())
    }
}

impl fmt::Debug for CredentialCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CredentialCheck")
    }
}

/// The same function (a change of the provider list is what matters).
impl PartialEq for CredentialCheck {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl Eq for CredentialCheck {}

/// A provider offered for new accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    pub kind: ProviderKind,
    pub setup: SetupInfo,
    pub capabilities: Capabilities,
    pub credential_warnings: CredentialCheck,
}

impl ProviderInfo {
    pub fn find<'a>(providers: &'a [Self], kind: &ProviderKind) -> Option<&'a Self> {
        providers.iter().find(|p| &p.kind == kind)
    }
}

#[derive(Clone, Default)]
pub struct ProviderRegistry {
    factories: Vec<(ProviderKind, Factory)>,
    checks: Vec<(ProviderKind, CredentialCheck)>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(
        mut self,
        kind: &str,
        factory: impl Fn(Credentials) -> Arc<dyn Provider> + Send + Sync + 'static,
    ) -> Self {
        self.factories
            .push((ProviderKind::new(kind), Arc::new(factory)));
        self
    }

    /// Checks credentials of `kind` as typed. Default: no warnings.
    #[must_use]
    pub fn with_check(mut self, kind: &str, check: fn(&Credentials) -> Vec<String>) -> Self {
        self.checks
            .push((ProviderKind::new(kind), CredentialCheck(check)));
        self
    }

    pub fn create(
        &self,
        kind: &ProviderKind,
        credentials: Credentials,
    ) -> Option<Arc<dyn Provider>> {
        self.factories
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, f)| f(credentials))
    }

    /// Every registered provider with its static setup info.
    pub fn providers(&self) -> Vec<ProviderInfo> {
        self.factories
            .iter()
            .map(|(kind, f)| {
                let p = f(Credentials::new());
                ProviderInfo {
                    kind: kind.clone(),
                    setup: p.setup_info(),
                    capabilities: p.capabilities(),
                    credential_warnings: self
                        .checks
                        .iter()
                        .find(|(k, _)| k == kind)
                        .map_or_default(|(_, check)| *check),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeProvider;

    #[test]
    fn providers_are_listed_and_created_by_kind() {
        let registry = ProviderRegistry::new()
            .with("fake", |_| Arc::new(FakeProvider::new()))
            .with_check("fake", |c| {
                c.get("api_key")
                    .filter(|k| *k == "bad")
                    .map(|_| "api_key looks wrong".to_owned())
                    .into_iter()
                    .collect()
            });
        let list = registry.providers();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].setup.display_name, "Fake");
        let typed = Credentials::from([("api_key".to_owned(), "bad".to_owned())]);
        assert_eq!(
            list[0].credential_warnings.warnings(&typed),
            ["api_key looks wrong"]
        );
        assert_eq!(
            list[0].credential_warnings.warnings(&Credentials::new()),
            Vec::<String>::new()
        );
        assert!(
            registry
                .create(&ProviderKind::new("fake"), Credentials::new())
                .is_some()
        );
        assert!(
            registry
                .create(&ProviderKind::new("nope"), Credentials::new())
                .is_none()
        );
    }
}
