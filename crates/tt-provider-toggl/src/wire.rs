//! Toggl 2.0 API bodies (fields Stint reads), from Toggl's Swagger file and
//! live answers.

use jiff::Timestamp;
use serde::Deserialize;

/// `GET /organizations`.
#[derive(Debug, Deserialize)]
pub struct Organization {
    pub id: u64,
    pub name: String,
}

/// `GET /workspaces`.
#[derive(Debug, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    pub organization_id: u64,
}

/// `GET /users/me/settings`.
#[derive(Debug, Deserialize)]
pub struct Settings {
    pub current_workspace_id: Option<u64>,
}

/// A page of a list (`page`, `per_page`, `data`, sometimes `total`).
#[derive(Debug, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub struct Page<T> {
    #[serde(default, deserialize_with = "null_is_empty")]
    pub data: Vec<T>,
    /// Page size Toggl used (`per_page`).
    #[serde(rename = "per_page")]
    pub size: Option<usize>,
    pub total: Option<usize>,
}

fn null_is_empty<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct WireClient {
    pub id: u64,
    pub name: String,
    #[serde(default = "yes")]
    pub active: bool,
}

#[derive(Debug, Deserialize)]
pub struct WireProject {
    pub id: u64,
    pub name: String,
    /// Absent without a client.
    pub client_id: Option<u64>,
    /// `false` when archived or completed.
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub is_template: bool,
    /// `#RRGGBB`; absent or null without a color.
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WireTask {
    pub id: u64,
    pub name: String,
    pub project_id: Option<u64>,
    pub archived_at: Option<String>,
    pub deleted_at: Option<String>,
    #[serde(default)]
    pub is_template: bool,
    pub status: Option<TaskStatus>,
}

impl WireTask {
    /// Archived, or its status is a done one.
    pub fn is_closed(&self) -> bool {
        self.archived_at.is_some() || self.status.as_ref().is_some_and(|s| s.kind == "done")
    }
}

/// A task's workflow status; `type` is `todo`, `in_progress`, `blocked` or `done`.
#[derive(Debug, Deserialize)]
pub struct TaskStatus {
    #[serde(rename = "type")]
    pub kind: String,
}

/// A time entry: `start` plus `duration` in seconds; a running entry has no
/// `duration`, a planned-only one no `start`. Times carry the profile's
/// offset.
#[derive(Debug, Deserialize)]
pub struct WireEntry {
    pub id: u64,
    pub project_id: Option<u64>,
    pub task_id: Option<u64>,
    pub start: Option<Timestamp>,
    pub duration: Option<i64>,
    pub description: Option<String>,
    pub deleted_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    /// `activity` or `break`.
    #[serde(rename = "type", default)]
    pub kind: String,
}

impl WireEntry {
    /// End time; `None` while running (or planned only).
    pub fn end(&self) -> Option<Timestamp> {
        let start = self.start?;
        let secs = self.duration.filter(|d| *d >= 0)?;
        start
            .checked_add(jiff::SignedDuration::from_secs(secs))
            .ok()
    }

    /// Work Stint shows: not a break or draft.
    pub fn is_work(&self) -> bool {
        !self.draft && self.kind != "break"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = include_str!("../tests/fixtures/entry_running.json");

    #[test]
    fn running_entry_has_no_end() {
        let mut e: WireEntry = serde_json::from_str(ENTRY).unwrap();
        assert_eq!(e.start, Some("2026-12-01T08:00:00Z".parse().unwrap()));
        assert_eq!(e.end(), None);
        assert!(e.is_work());
        e.duration = Some(90);
        assert_eq!(e.end(), Some("2026-12-01T08:01:30Z".parse().unwrap()));
        e.start = None;
        assert_eq!(e.end(), None, "planned only");
        e.kind = "break".into();
        assert!(!e.is_work());
    }

    #[test]
    fn page_reads_null_data_as_empty() {
        let p: Page<WireClient> =
            serde_json::from_str(r#"{"page":1,"per_page":100,"data":null}"#).unwrap();
        assert!(p.data.is_empty());
        assert_eq!(p.total, None);
    }
}
