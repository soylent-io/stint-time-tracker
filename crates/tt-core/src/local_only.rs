//! `LocalOnly`: a provider that keeps everything on this computer.
//!
//! Every operation succeeds immediately without network access. The catalog is
//! managed by the user. In the app, local-only mode means no account is current:
//! entries get no sync targets and the catalog lives in the store under
//! [`AccountId::LOCAL`](crate::model::AccountId::LOCAL). This implementation
//! backs that mode's capabilities and setup info, development and tests.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::model::{
    Activity, Catalog, Client, Identity, Project, RemoteRef, SyncTarget, TimeEntry,
};
use crate::provider::{Capabilities, DateRange, Provider, RemoteEntry, Result, SetupInfo};

pub const KIND: &str = "local";
pub const DISPLAY_NAME: &str = "Local only";

#[derive(Default)]
pub struct LocalOnly {
    catalog: Mutex<Catalog>,
    entries: Mutex<BTreeMap<String, RemoteEntry>>,
}

/// Which catalog list a locally managed item goes to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LocalItem {
    #[default]
    Client,
    Project,
    Activity,
}

impl LocalItem {
    pub const ALL: [Self; 3] = [Self::Client, Self::Project, Self::Activity];
}

impl std::fmt::Display for LocalItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Client => "Client",
            Self::Project => "Project",
            Self::Activity => "Activity",
        })
    }
}

/// Adds a user-managed item (id = name lowercased, so duplicates by name merge).
/// Returns the item id.
pub fn add_local_item(catalog: &mut Catalog, item: LocalItem, name: &str) -> String {
    let name = name.trim().to_owned();
    let id = name.to_lowercase();
    match item {
        LocalItem::Client => {
            if !catalog.clients.iter().any(|c| c.id == id) {
                catalog.clients.push(Client {
                    id: id.clone(),
                    name,
                    archived: false,
                    color: None,
                });
            }
        }
        LocalItem::Project => {
            if !catalog.projects.iter().any(|p| p.id == id) {
                catalog.projects.push(Project {
                    id: id.clone(),
                    name,
                    client_id: None,
                    archived: false,
                    color: None,
                });
            }
        }
        LocalItem::Activity => {
            if !catalog.activities.iter().any(|a| a.id == id) {
                catalog.activities.push(Activity {
                    id: id.clone(),
                    name,
                    project_id: None,
                    archived: false,
                });
            }
        }
    }
    id
}

impl LocalOnly {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&self, item: LocalItem, name: &str) -> String {
        add_local_item(&mut self.catalog.lock().unwrap(), item, name)
    }

    fn put(&self, entry: &TimeEntry, target: &SyncTarget) -> RemoteRef {
        let remote = RemoteRef::new(entry.id.to_string());
        let stored = RemoteEntry::from_local(entry, target, remote.clone());
        self.entries
            .lock()
            .unwrap()
            .insert(remote.key.clone(), stored);
        remote
    }
}

#[async_trait]
impl Provider for LocalOnly {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn setup_info(&self) -> SetupInfo {
        SetupInfo {
            display_name: DISPLAY_NAME.into(),
            steps: vec!["Entries stay on this computer. No account is needed.".into()],
            credentials_url: None,
            fields: vec![],
        }
    }

    async fn verify(&self) -> Result<Identity> {
        Ok(Identity {
            person: "You".into(),
            organization: "This computer".into(),
            ..Identity::default()
        })
    }

    async fn ping(&self) -> Result<()> {
        Ok(())
    }

    async fn catalog(&self) -> Result<Catalog> {
        Ok(self.catalog.lock().unwrap().clone())
    }

    async fn start(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        Ok(self.put(entry, target))
    }

    async fn stop(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        Ok(self.put(entry, target))
    }

    async fn create(&self, entry: &TimeEntry, target: &SyncTarget) -> Result<RemoteRef> {
        Ok(self.put(entry, target))
    }

    async fn update(
        &self,
        _before: &TimeEntry,
        after: &TimeEntry,
        target: &SyncTarget,
    ) -> Result<RemoteRef> {
        Ok(self.put(after, target))
    }

    async fn delete(&self, entry: &TimeEntry, _target: &SyncTarget) -> Result<()> {
        self.entries.lock().unwrap().remove(&entry.id.to_string());
        Ok(())
    }

    async fn list(&self, range: DateRange) -> Result<Vec<RemoteEntry>> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .values()
            .filter(|e| range.overlaps(e.start, e.end))
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AccountId, SyncMode};
    use crate::store::tests::{at, day};

    #[tokio::test]
    async fn start_stop_update_delete_list_without_network() {
        let p = LocalOnly::new();
        let target = SyncTarget::new(AccountId::LOCAL, SyncMode::Timer);
        let mut entry = TimeEntry::started(at(9, 0));
        let remote = p.start(&entry, &target).await.unwrap();
        assert_eq!(remote.key, entry.id.to_string());
        let listed = p.list(day()).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].end, None);

        let before = entry.clone();
        entry.end = Some(at(10, 0));
        p.stop(&entry, &target).await.unwrap();
        assert_eq!(p.list(day()).await.unwrap()[0].end, Some(at(10, 0)));

        entry.description = "notes".into();
        p.update(&before, &entry, &target).await.unwrap();
        assert_eq!(p.list(day()).await.unwrap()[0].description, "notes");

        let mut other = TimeEntry::started(at(11, 0));
        other.end = Some(at(12, 0));
        p.create(&other, &target).await.unwrap();
        assert_eq!(p.list(day()).await.unwrap().len(), 2);
        assert_eq!(
            p.list(DateRange::new(at(13, 0), at(14, 0))).await.unwrap(),
            Vec::new()
        );

        p.delete(&entry, &target).await.unwrap();
        assert_eq!(p.list(day()).await.unwrap().len(), 1);
        assert!(p.ping().await.is_ok());
        assert_eq!(p.verify().await.unwrap().organization, "This computer");
    }

    #[tokio::test]
    async fn catalog_is_user_managed() {
        let p = LocalOnly::new();
        assert_eq!(p.add(LocalItem::Client, " Acme "), "acme");
        p.add(LocalItem::Project, "Website");
        p.add(LocalItem::Activity, "Design");
        // Same name (any case) does not duplicate.
        p.add(LocalItem::Client, "acme");
        let catalog = p.catalog().await.unwrap();
        assert_eq!(catalog.clients.len(), 1);
        assert_eq!(catalog.clients[0].name, "Acme");
        assert_eq!(catalog.projects[0].name, "Website");
        assert_eq!(catalog.activities[0].name, "Design");
    }
}
