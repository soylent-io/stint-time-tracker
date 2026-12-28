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

/// Which catalog list a locally managed item belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalItem {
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

/// A change to the local-only catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalEdit {
    AddClient {
        name: String,
    },
    /// A project of client `client_id` (`None`: without a client).
    AddProject {
        client_id: Option<String>,
        name: String,
    },
    Rename {
        item: LocalItem,
        id: String,
        name: String,
    },
    /// Deletes the item; a client takes its projects along, a project its
    /// activities.
    Delete {
        item: LocalItem,
        id: String,
    },
}

/// One item: its id, name and the parent its name is unique within (a
/// project's client, an activity's project).
struct Item<'a> {
    id: &'a mut String,
    name: &'a mut String,
    parent: Option<&'a str>,
}

fn items_mut(catalog: &mut Catalog, item: LocalItem) -> Vec<Item<'_>> {
    match item {
        LocalItem::Client => catalog
            .clients
            .iter_mut()
            .map(|c| Item {
                id: &mut c.id,
                name: &mut c.name,
                parent: None,
            })
            .collect(),
        LocalItem::Project => catalog
            .projects
            .iter_mut()
            .map(|p| Item {
                id: &mut p.id,
                name: &mut p.name,
                parent: p.client_id.as_deref(),
            })
            .collect(),
        LocalItem::Activity => catalog
            .activities
            .iter_mut()
            .map(|a| Item {
                id: &mut a.id,
                name: &mut a.name,
                parent: a.project_id.as_deref(),
            })
            .collect(),
    }
}

/// The id of the item of `item` named `name` (any case) under `parent`.
fn find(
    catalog: &mut Catalog,
    item: LocalItem,
    parent: Option<&str>,
    name: &str,
) -> Option<String> {
    items_mut(catalog, item)
        .into_iter()
        .find(|i| i.parent == parent && i.name.to_lowercase() == name.to_lowercase())
        .map(|i| i.id.clone())
}

/// A new id for `name` in list `item`: the name lowercased, numbered when
/// another item has it.
fn new_id(catalog: &mut Catalog, item: LocalItem, name: &str) -> String {
    let taken: Vec<String> = items_mut(catalog, item)
        .into_iter()
        .map(|i| i.id.clone())
        .collect();
    let base = name.to_lowercase();
    let mut id = base.clone();
    let mut n = 1;
    while taken.contains(&id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

/// Adds an item named `name` under `parent`, or finds the one that has
/// that name (any case). Returns its id.
fn add(catalog: &mut Catalog, item: LocalItem, parent: Option<&str>, name: &str) -> String {
    let name = name.trim().to_owned();
    if let Some(id) = find(catalog, item, parent, &name) {
        return id;
    }
    let id = new_id(catalog, item, &name);
    let parent = parent.map(str::to_owned);
    match item {
        LocalItem::Client => catalog.clients.push(Client {
            id: id.clone(),
            name,
            archived: false,
            color: None,
        }),
        LocalItem::Project => catalog.projects.push(Project {
            id: id.clone(),
            name,
            client_id: parent,
            archived: false,
            color: None,
        }),
        LocalItem::Activity => catalog.activities.push(Activity {
            id: id.clone(),
            name,
            project_id: parent,
            archived: false,
        }),
    }
    id
}

/// Adds a user-managed item without a parent; an item with the same name
/// (any case) is not duplicated. Returns the item id.
pub fn add_local_item(catalog: &mut Catalog, item: LocalItem, name: &str) -> String {
    add(catalog, item, None, name)
}

/// Applies `edit`. Ids never change, so projects keep their client; entries
/// keep the names they were saved with. Refused (with the reason) for an
/// empty name or a name another item under the same parent has.
pub fn edit_local_catalog(
    catalog: &mut Catalog,
    edit: LocalEdit,
) -> std::result::Result<(), String> {
    let (item, id, parent, name) = match edit {
        LocalEdit::Delete { item, id } => {
            delete(catalog, item, &id);
            return Ok(());
        }
        LocalEdit::AddClient { name } => (LocalItem::Client, None, None, name),
        LocalEdit::AddProject { client_id, name } => (LocalItem::Project, None, client_id, name),
        LocalEdit::Rename { item, id, name } => {
            let parent = items_mut(catalog, item)
                .into_iter()
                .find(|i| *i.id == id)
                .and_then(|i| i.parent.map(str::to_owned));
            (item, Some(id), parent, name)
        }
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("{item} names cannot be empty."));
    }
    if find(catalog, item, parent.as_deref(), name).is_some_and(|other| Some(&other) != id.as_ref())
    {
        return Err(format!("{item} \"{name}\" already exists."));
    }
    match id {
        None => {
            add(catalog, item, parent.as_deref(), name);
        }
        Some(id) => {
            if let Some(i) = items_mut(catalog, item).into_iter().find(|i| *i.id == id) {
                name.clone_into(i.name);
            }
        }
    }
    Ok(())
}

fn delete(catalog: &mut Catalog, item: LocalItem, id: &str) {
    match item {
        LocalItem::Client => {
            catalog.clients.retain(|c| c.id != id);
            let gone: Vec<String> = catalog
                .projects
                .iter()
                .filter(|p| p.client_id.as_deref() == Some(id))
                .map(|p| p.id.clone())
                .collect();
            for project in gone {
                delete(catalog, LocalItem::Project, &project);
            }
        }
        LocalItem::Project => {
            catalog.projects.retain(|p| p.id != id);
            catalog
                .activities
                .retain(|a| a.project_id.as_deref() != Some(id));
        }
        LocalItem::Activity => catalog.activities.retain(|a| a.id != id),
    }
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
            steps: vec![format!(
                "Entries stay on {}. No account is needed.",
                crate::os::Os::current().this_device()
            )],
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

    #[test]
    fn local_catalog_edits() {
        let mut c = Catalog::default();
        let add = |c: &mut Catalog, e| edit_local_catalog(c, e);
        add(
            &mut c,
            LocalEdit::AddClient {
                name: "Acme".into(),
            },
        )
        .unwrap();
        add(
            &mut c,
            LocalEdit::AddClient {
                name: "Globex".into(),
            },
        )
        .unwrap();
        assert_eq!(
            add(
                &mut c,
                LocalEdit::AddClient {
                    name: " acme ".into()
                }
            ),
            Err("Client \"acme\" already exists.".into())
        );
        let project = |name: &str, client: &str| LocalEdit::AddProject {
            client_id: Some(client.into()),
            name: name.into(),
        };
        add(&mut c, project("Website", "acme")).unwrap();
        // The same name under another client is another project.
        add(&mut c, project("Website", "globex")).unwrap();
        add(&mut c, project("Shop", "globex")).unwrap();
        assert!(add(&mut c, project("website", "globex")).is_err());
        assert_eq!(
            c.projects.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["website", "website-2", "shop"]
        );

        // Renames keep the id, so projects keep their client.
        let rename = |item, id: &str, name: &str| LocalEdit::Rename {
            item,
            id: id.into(),
            name: name.into(),
        };
        add(&mut c, rename(LocalItem::Client, "acme", "ACME Corp")).unwrap();
        assert_eq!(
            (c.clients[0].id.as_str(), c.clients[0].name.as_str()),
            ("acme", "ACME Corp")
        );
        add(&mut c, rename(LocalItem::Client, "acme", "acme corp")).unwrap();
        assert!(add(&mut c, rename(LocalItem::Client, "acme", "Globex")).is_err());
        assert!(add(&mut c, rename(LocalItem::Client, "acme", " ")).is_err());
        assert!(add(&mut c, rename(LocalItem::Project, "website-2", "Shop")).is_err());
        add(&mut c, rename(LocalItem::Project, "website-2", "Web")).unwrap();
        assert_eq!(c.projects[0].name, "Website", "the other client's project");

        // A client takes its projects along.
        add(
            &mut c,
            LocalEdit::Delete {
                item: LocalItem::Client,
                id: "globex".into(),
            },
        )
        .unwrap();
        assert_eq!(c.clients.len(), 1);
        assert_eq!(c.projects.len(), 1);
        add(
            &mut c,
            LocalEdit::Delete {
                item: LocalItem::Project,
                id: "website".into(),
            },
        )
        .unwrap();
        assert_eq!(c.projects, []);
    }
}
