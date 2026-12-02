//! solidtime API bodies (fields Stint reads), confirmed against v0.23.0.

use jiff::Timestamp;
use serde::Deserialize;

/// `{"data": …}` around single resources.
#[derive(Debug, Deserialize)]
pub struct Data<T> {
    pub data: T,
}

/// A page of a catalog collection (`?page=n`, 500 per page).
#[derive(Debug, Deserialize)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub meta: PageMeta,
}

#[derive(Debug, Deserialize)]
pub struct PageMeta {
    pub last_page: u32,
}

/// A page of time entries (`?limit&offset`).
#[derive(Debug, Deserialize)]
pub struct EntryPage {
    pub data: Vec<WireEntry>,
    pub meta: EntryMeta,
}

#[derive(Debug, Deserialize)]
pub struct EntryMeta {
    pub total: usize,
}

#[derive(Debug, Deserialize)]
pub struct User {
    pub name: String,
}

/// `GET /users/me/memberships`; the membership id is the member id.
#[derive(Debug, Clone, Deserialize)]
pub struct Membership {
    pub id: String,
    pub organization: Organization,
    pub role: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Organization {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct WireClient {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub is_archived: bool,
}

#[derive(Debug, Deserialize)]
pub struct WireProject {
    pub id: String,
    pub name: String,
    pub client_id: Option<String>,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub is_billable: bool,
    /// `#RRGGBB`; absent or null without a color.
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WireTask {
    pub id: String,
    pub name: String,
    pub project_id: String,
    #[serde(default)]
    pub is_done: bool,
}

/// A time entry. Times are UTC, whole seconds (`2026-12-01T08:00:00Z`).
#[derive(Debug, Deserialize)]
pub struct WireEntry {
    pub id: String,
    pub start: Timestamp,
    pub end: Option<Timestamp>,
    pub description: Option<String>,
    pub project_id: Option<String>,
    pub task_id: Option<String>,
    pub organization_id: String,
    /// `work` or `break`.
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
}

/// Error bodies: `{"message": …}`, API exceptions add `{"error": true, "key": …}`.
#[derive(Debug, Default, Deserialize)]
pub struct ErrorBody {
    pub key: Option<String>,
    pub message: Option<String>,
}
