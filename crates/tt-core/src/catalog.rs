//! Catalog helpers: matching entry names to a provider's catalog ids.

use crate::model::{AccountId, Catalog, Project, Rgb, SyncMode, SyncState, SyncTarget, TimeEntry};
use crate::provider::{Capabilities, RequiredField};

/// Catalog ids for an entry's names, plus the names with no match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matched {
    pub client_id: Option<String>,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    /// Names the catalog does not have, e.g. `Project "Website"`.
    pub unmatched: Vec<String>,
}

/// Name key for matching: trimmed, lowercase.
fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// What the provider supports, given its cached catalog: activities only
/// when the catalog has an active one or the provider requires one.
pub fn effective_capabilities(mut caps: Capabilities, catalog: &Catalog) -> Capabilities {
    caps.activities &= catalog.activities.iter().any(|a| !a.archived)
        || caps.required_fields.contains(&RequiredField::Activity);
    caps
}

/// Matches client, project and activity names to `catalog` (exact, ignoring
/// case and surrounding spaces). With duplicate names, active items win, then a
/// project of the matched client, then an activity of the matched project;
/// ties keep catalog order.
pub fn match_names(
    catalog: &Catalog,
    client: Option<&str>,
    project: Option<&str>,
    activity: Option<&str>,
) -> Matched {
    let mut m = Matched::default();
    if let Some(name) = client {
        let k = key(name);
        m.client_id = catalog
            .clients
            .iter()
            .filter(|c| key(&c.name) == k)
            .min_by_key(|c| c.archived)
            .map(|c| c.id.clone());
        if m.client_id.is_none() {
            m.unmatched.push(format!("Client \"{name}\""));
        }
    }
    if let Some(name) = project {
        let k = key(name);
        let of_client = |p: &&Project| m.client_id.is_some() && p.client_id == m.client_id;
        m.project_id = catalog
            .projects
            .iter()
            .filter(|p| key(&p.name) == k)
            .min_by_key(|p| (p.archived, !of_client(p)))
            .map(|p| p.id.clone());
        if m.project_id.is_none() {
            m.unmatched.push(format!("Project \"{name}\""));
        }
    }
    if let Some(name) = activity {
        let k = key(name);
        m.activity_id = catalog
            .activities
            .iter()
            .filter(|a| {
                key(&a.name) == k && (a.project_id.is_none() || a.project_id == m.project_id)
            })
            .min_by_key(|a| (a.archived, a.project_id.is_none()))
            .map(|a| a.id.clone());
        if m.activity_id.is_none() {
            m.unmatched.push(format!("Activity \"{name}\""));
        }
    }
    m
}

/// Matches an entry's names.
pub fn match_entry(catalog: &Catalog, entry: &TimeEntry) -> Matched {
    match_names(
        catalog,
        entry.client.as_deref(),
        entry.project.as_deref(),
        entry.activity.as_deref(),
    )
}

/// Writes matched ids into a target.
pub fn apply(target: &mut SyncTarget, matched: &Matched) {
    target.client_id.clone_from(&matched.client_id);
    target.project_id.clone_from(&matched.project_id);
    target.activity_id.clone_from(&matched.activity_id);
}

/// A new pending target at `account` with ids matched from the entry's names.
pub fn new_target(
    account: AccountId,
    mode: SyncMode,
    catalog: &Catalog,
    entry: &TimeEntry,
) -> SyncTarget {
    let mut target = SyncTarget::new(account, mode);
    apply(&mut target, &match_entry(catalog, entry));
    target
}

/// Re-matches the ids of the entry's target at `account` and marks it pending.
/// Returns `false` when the entry has no target there.
pub fn retarget(entry: &mut TimeEntry, account: AccountId, catalog: &Catalog) -> bool {
    let matched = match_entry(catalog, entry);
    let Some(t) = entry.target_mut(account) else {
        return false;
    };
    apply(t, &matched);
    t.state = SyncState::Pending;
    true
}

/// The color to show an entry's names on: its project's, else that
/// project's client's, else its client's. Ids come from the entry's target at
/// `current`, else from its names, matched like [`match_entry`].
pub fn entry_color(
    catalog: &Catalog,
    entry: &TimeEntry,
    current: Option<AccountId>,
) -> Option<Rgb> {
    let ids = current
        .and_then(|a| entry.target(a))
        .filter(|t| t.project_id.is_some() || t.client_id.is_some());
    // Names are matched as sync matches them.
    let matched;
    let (client_id, project_id) = if let Some(t) = ids {
        (t.client_id.as_deref(), t.project_id.as_deref())
    } else {
        matched = match_entry(catalog, entry);
        (matched.client_id.as_deref(), matched.project_id.as_deref())
    };
    let client = client_id.and_then(|id| catalog.client(id));
    let project = project_id.and_then(|id| catalog.project(id));
    project
        .and_then(|p| {
            p.color.or_else(|| {
                p.client_id
                    .as_deref()
                    .and_then(|id| catalog.client(id))
                    .and_then(|c| c.color)
            })
        })
        .or_else(|| client.and_then(|c| c.color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Activity, Client, Project};

    fn catalog() -> Catalog {
        Catalog {
            clients: vec![
                Client {
                    id: "c-acme".into(),
                    name: "Acme".into(),
                    archived: false,
                    color: None,
                },
                Client {
                    id: "c-acme-old".into(),
                    name: "ACME".into(),
                    archived: true,
                    color: None,
                },
                Client {
                    id: "c-globex".into(),
                    name: "Globex".into(),
                    archived: false,
                    color: None,
                },
            ],
            projects: vec![
                Project {
                    id: "p-web-g".into(),
                    name: "Website".into(),
                    client_id: Some("c-globex".into()),
                    archived: false,
                    color: None,
                },
                Project {
                    id: "p-web-a".into(),
                    name: "Website".into(),
                    client_id: Some("c-acme".into()),
                    archived: false,
                    color: None,
                },
                Project {
                    id: "p-int".into(),
                    name: "Internal".into(),
                    client_id: None,
                    archived: false,
                    color: None,
                },
            ],
            activities: vec![
                Activity {
                    id: "a-dev".into(),
                    name: "Development".into(),
                    project_id: None,
                    archived: false,
                },
                Activity {
                    id: "a-dev-web".into(),
                    name: "development".into(),
                    project_id: Some("p-web-a".into()),
                    archived: false,
                },
                Activity {
                    id: "a-other".into(),
                    name: "Review".into(),
                    project_id: Some("p-int".into()),
                    archived: false,
                },
            ],
            break_types: vec![],
        }
    }

    #[test]
    fn matching_table() {
        struct Case {
            names: (
                Option<&'static str>,
                Option<&'static str>,
                Option<&'static str>,
            ),
            ids: (
                Option<&'static str>,
                Option<&'static str>,
                Option<&'static str>,
            ),
            unmatched: &'static [&'static str],
        }
        let c = catalog();
        let cases = [
            // Exact names.
            Case {
                names: (Some("Acme"), Some("Website"), Some("Development")),
                ids: (Some("c-acme"), Some("p-web-a"), Some("a-dev-web")),
                unmatched: &[],
            },
            // Case and surrounding spaces ignored; active duplicate wins over archived.
            Case {
                names: (Some(" acme "), None, None),
                ids: (Some("c-acme"), None, None),
                unmatched: &[],
            },
            // Duplicate project name: the matched client's project wins.
            Case {
                names: (Some("Globex"), Some("website"), None),
                ids: (Some("c-globex"), Some("p-web-g"), None),
                unmatched: &[],
            },
            // No client: first in catalog order.
            Case {
                names: (None, Some("Website"), None),
                ids: (None, Some("p-web-g"), None),
                unmatched: &[],
            },
            // Partial names never match.
            Case {
                names: (Some("Acm"), Some("Web"), Some("Dev")),
                ids: (None, None, None),
                unmatched: &["Client \"Acm\"", "Project \"Web\"", "Activity \"Dev\""],
            },
            // Project-scoped activity of another project is not offered.
            Case {
                names: (None, Some("Website"), Some("Review")),
                ids: (None, Some("p-web-g"), None),
                unmatched: &["Activity \"Review\""],
            },
            // Workspace-wide activity matches without a project.
            Case {
                names: (None, None, Some("DEVELOPMENT")),
                ids: (None, None, Some("a-dev")),
                unmatched: &[],
            },
            // Nothing set: nothing to match.
            Case {
                names: (None, None, None),
                ids: (None, None, None),
                unmatched: &[],
            },
        ];
        for (i, case) in cases.iter().enumerate() {
            let m = match_names(&c, case.names.0, case.names.1, case.names.2);
            assert_eq!(
                (
                    m.client_id.as_deref(),
                    m.project_id.as_deref(),
                    m.activity_id.as_deref()
                ),
                case.ids,
                "case {i}"
            );
            assert_eq!(m.unmatched, case.unmatched, "case {i}");
        }
    }

    #[test]
    fn archived_only_match_is_still_used() {
        let mut c = catalog();
        c.clients.retain(|x| x.archived);
        assert_eq!(
            match_names(&c, Some("acme"), None, None)
                .client_id
                .as_deref(),
            Some("c-acme-old")
        );
    }

    #[test]
    fn activities_follow_the_catalog() {
        let with = catalog();
        assert!(with.activities.iter().any(|a| !a.archived));
        let caps = Capabilities::default();
        assert!(effective_capabilities(caps.clone(), &with).activities);
        let mut without = with.clone();
        for a in &mut without.activities {
            a.archived = true;
        }
        assert!(!effective_capabilities(caps.clone(), &without).activities);
        assert!(!effective_capabilities(caps.clone(), &Catalog::default()).activities);
        let required = Capabilities {
            required_fields: vec![RequiredField::Activity],
            ..caps
        };
        assert!(effective_capabilities(required, &Catalog::default()).activities);
        let unsupported = Capabilities {
            activities: false,
            ..Capabilities::default()
        };
        assert!(!effective_capabilities(unsupported, &with).activities);
    }

    #[test]
    fn entry_color_falls_back_from_project_to_client() {
        let green = Rgb::parse("#2da608");
        let red = Rgb::parse("#EF5350");
        let mut cat = catalog();
        let mut e = TimeEntry::started(jiff::Timestamp::UNIX_EPOCH);
        e.project = Some("Website".into());
        e.client = Some("Acme".into());
        assert_eq!(entry_color(&cat, &e, None), None, "no colors");

        cat.clients[0].color = red; // Acme
        assert_eq!(entry_color(&cat, &e, None), red, "project's client");
        cat.projects[1].color = green; // Website of Acme
        assert_eq!(entry_color(&cat, &e, None), green, "project");

        // The target's ids win over the names: Website of Globex has no
        // color, nor has Globex; the entry's own client Acme has.
        let account = AccountId::new();
        let mut t = SyncTarget::new(account, SyncMode::Timer);
        t.project_id = Some("p-web-g".into());
        t.client_id = Some("c-globex".into());
        e.targets.push(t);
        assert_eq!(entry_color(&cat, &e, Some(account)), None);
        cat.clients[2].color = green;
        assert_eq!(entry_color(&cat, &e, Some(account)), green);

        // Client only.
        let mut c = TimeEntry::started(jiff::Timestamp::UNIX_EPOCH);
        c.client = Some("acme".into());
        assert_eq!(entry_color(&cat, &c, Some(account)), red);
    }
}
