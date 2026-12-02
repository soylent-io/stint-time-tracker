//! Clockify API bodies (fields Stint reads), from docs.clockify.me (`OpenAPI`
//! 3.0.1), checked against a live workspace.

use jiff::Timestamp;
use serde::Deserialize;

/// `GET /user`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// `GET /workspaces` items and `GET /workspaces/{id}`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub workspace_settings: Option<WorkspaceSettings>,
}

/// Workspace rules for new entries.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSettings {
    #[serde(default)]
    pub force_projects: bool,
    #[serde(default)]
    pub force_tasks: bool,
    #[serde(default)]
    pub force_description: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireClient {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub archived: bool,
}

/// A project; `hydrated=true` adds its `tasks`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireProject {
    pub id: String,
    pub name: String,
    pub client_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub billable: bool,
    /// `#RRGGBB`; absent or null without a color.
    #[serde(default)]
    pub color: Option<String>,
    /// `None` when the answer carries no task list.
    pub tasks: Option<Vec<WireTask>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireTask {
    pub id: String,
    pub name: String,
    /// Hydrated tasks may leave it out: the enclosing project's.
    pub project_id: Option<String>,
    /// `ACTIVE` or `DONE`.
    pub status: Option<String>,
}

impl WireTask {
    pub fn is_active(&self) -> bool {
        self.status.as_deref().is_none_or(|s| s == "ACTIVE")
    }
}

/// A time entry. Times are UTC, whole seconds (`2026-12-01T08:00:00Z`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireEntry {
    pub id: String,
    pub description: Option<String>,
    pub project_id: Option<String>,
    pub task_id: Option<String>,
    pub time_interval: Interval,
    /// `REGULAR`, `BREAK`, `HOLIDAY` or `TIME_OFF`.
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub is_locked: bool,
    #[serde(default)]
    pub billable: bool,
    pub tag_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct Interval {
    pub start: Timestamp,
    /// `None` while the timer runs.
    pub end: Option<Timestamp>,
}

/// Error bodies: `{"message": …, "code": …}`.
#[derive(Debug, Default, Deserialize)]
pub struct ErrorBody {
    pub message: Option<String>,
}
