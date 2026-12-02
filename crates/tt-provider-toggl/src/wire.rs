//! Toggl Track API v9 bodies (fields Stint reads), from Toggl's API docs.

use jiff::Timestamp;
use serde::Deserialize;

/// `GET /me`.
#[derive(Debug, Deserialize)]
pub struct Me {
    pub fullname: String,
    pub default_workspace_id: Option<u64>,
}

/// `GET /me/workspaces`.
#[derive(Debug, Clone, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct WireClient {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub archived: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct WireProject {
    pub id: u64,
    pub name: String,
    pub client_id: Option<u64>,
    /// `false` when archived.
    #[serde(default = "yes")]
    pub active: bool,
}

/// A page of `GET /workspaces/{ws}/tasks`.
#[derive(Debug, Deserialize)]
pub struct TaskPage {
    #[serde(default)]
    pub data: Option<Vec<WireTask>>,
    #[serde(default)]
    pub total_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct WireTask {
    pub id: u64,
    pub name: String,
    pub project_id: u64,
    /// `false` when done.
    #[serde(default = "yes")]
    pub active: bool,
}

/// A time entry. Times are UTC; a running entry has no `stop` and a negative
/// `duration`.
#[derive(Debug, Clone, Deserialize)]
pub struct WireEntry {
    pub id: u64,
    pub workspace_id: u64,
    pub project_id: Option<u64>,
    pub task_id: Option<u64>,
    pub start: Timestamp,
    pub stop: Option<Timestamp>,
    /// Seconds; negative while running.
    pub duration: i64,
    pub description: Option<String>,
    pub server_deleted_at: Option<String>,
}

impl WireEntry {
    /// End time; `None` while running. An entry with a duration but no stop
    /// (`duronly`) ends after its duration.
    pub fn end(&self) -> Option<Timestamp> {
        if self.duration < 0 {
            return None;
        }
        self.stop.or_else(|| {
            self.start
                .checked_add(jiff::SignedDuration::from_secs(self.duration))
                .ok()
        })
    }
}

/// `GET /me/time_entries/current`: the entry, `null` when none runs. Some
/// examples in Toggl's docs wrap it in `{"data": …}`; both are accepted, and
/// an entry that does not parse is an error (not "nothing running").
#[derive(Debug)]
pub struct Current(Option<WireEntry>);

impl<'de> Deserialize<'de> for Current {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut value = serde_json::Value::deserialize(d)?;
        if let Some(data) = value.get_mut("data") {
            value = data.take();
        }
        serde_json::from_value(value)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

impl Current {
    pub fn entry(self) -> Option<WireEntry> {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = r#"{"id":7,"workspace_id":1,"project_id":null,"task_id":null,"start":"2026-12-01T08:00:00+00:00","stop":null,"duration":-1,"description":"x","server_deleted_at":null}"#;

    #[test]
    fn current_accepts_null_plain_and_wrapped() {
        let parse = |s: &str| serde_json::from_str::<Current>(s).unwrap().entry();
        assert!(parse("null").is_none());
        assert_eq!(parse(ENTRY).unwrap().id, 7);
        assert_eq!(parse(&format!(r#"{{"data":{ENTRY}}}"#)).unwrap().id, 7);
        assert!(parse(r#"{"data":null}"#).is_none());
        // An entry Stint cannot read is an error, not "nothing running".
        assert!(serde_json::from_str::<Current>(r#"{"id":1,"wid":7}"#).is_err());
    }

    #[test]
    fn end_follows_stop_or_duration() {
        let mut e: WireEntry = serde_json::from_str(ENTRY).unwrap();
        assert_eq!(e.end(), None);
        e.duration = 90;
        assert_eq!(
            e.end(),
            Some("2026-12-01T08:01:30Z".parse().unwrap()),
            "duration without stop"
        );
        e.stop = Some("2026-12-01T09:00:00Z".parse().unwrap());
        assert_eq!(e.end(), e.stop);
    }
}
