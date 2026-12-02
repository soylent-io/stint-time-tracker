//! Kimai API bodies (fields Stint reads). See `API_NOTES.md`.

use serde::Deserialize;

/// A related record: an id in collections, an object with `full=1` or in
/// `/api/timesheets/active`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum IdRef {
    Id(u64),
    Object { id: u64 },
}

impl IdRef {
    pub fn id(self) -> u64 {
        match self {
            Self::Id(id) | Self::Object { id } => id,
        }
    }
}

/// `GET /api/users/me`.
#[derive(Debug, Clone, Deserialize)]
pub struct Me {
    pub username: String,
    pub alias: Option<String>,
    /// IANA name from the user's preferences.
    pub timezone: Option<String>,
}

impl Me {
    /// The display name: alias, else username.
    pub fn name(&self) -> &str {
        self.alias
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .unwrap_or(&self.username)
    }
}

/// A customer.
#[derive(Debug, Clone, Deserialize)]
pub struct Customer {
    pub id: u64,
    pub name: String,
    /// `#RRGGBB` set by the user; null when unset.
    #[serde(default)]
    pub color: Option<String>,
    /// The color Kimai shows: `color`, else one it derives.
    #[serde(default, rename = "color-safe")]
    pub color_safe: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WireProject {
    pub id: u64,
    pub name: String,
    pub customer: Option<IdRef>,
    /// `#RRGGBB` set by the user; null when unset.
    #[serde(default)]
    pub color: Option<String>,
    /// The color Kimai shows: `color`, else one it derives.
    #[serde(default, rename = "color-safe")]
    pub color_safe: Option<String>,
}

/// An activity; no `project` means global.
#[derive(Debug, Clone, Deserialize)]
pub struct WireActivity {
    pub id: u64,
    pub name: String,
    pub project: Option<IdRef>,
}

/// A timesheet. Times are ISO 8601 in the user's time zone with offset.
#[derive(Debug, Clone, Deserialize)]
pub struct Timesheet {
    pub id: u64,
    pub begin: String,
    pub end: Option<String>,
    pub project: Option<IdRef>,
    pub activity: Option<IdRef>,
    pub description: Option<String>,
    /// Exported (invoiced) records are locked against edits.
    #[serde(default)]
    pub exported: bool,
}

/// The color Kimai shows for a customer or project: the user's, else the
/// derived one; `None` when neither reads as `#RRGGBB`.
pub fn color(color: Option<&str>, safe: Option<&str>) -> Option<tt_core::model::Rgb> {
    use tt_core::model::Rgb;
    color
        .and_then(Rgb::parse)
        .or_else(|| safe.and_then(Rgb::parse))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_prefers_the_users_then_the_shown_one() {
        use tt_core::model::Rgb;
        assert_eq!(
            color(Some("#112233"), Some("#445566")),
            Rgb::parse("#112233")
        );
        assert_eq!(color(None, Some("#445566")), Rgb::parse("#445566"));
        assert_eq!(color(Some("teal"), Some("#445566")), Rgb::parse("#445566"));
        assert_eq!(color(None, Some("nope")), None);
        assert_eq!(color(None, None), None);
        let c: Customer =
            serde_json::from_str(r##"{"id":1,"name":"Acme","color":null,"color-safe":"#041fd1"}"##)
                .unwrap();
        assert_eq!(c.color_safe.as_deref(), Some("#041fd1"));
    }

    #[test]
    fn related_records_as_id_or_object() {
        let t: Timesheet = serde_json::from_str(
            r#"{"id":7,"begin":"2026-11-02T10:00:00+0100","end":null,"project":{"id":3,"name":"Website"},"activity":5,"description":null}"#,
        )
        .unwrap();
        assert_eq!(t.project.map(IdRef::id), Some(3));
        assert_eq!(t.activity.map(IdRef::id), Some(5));
        assert!(!t.exported);
        let a: WireActivity =
            serde_json::from_str(r#"{"id":1,"name":"Meeting","project":null}"#).unwrap();
        assert_eq!(a.project, None);
    }

    #[test]
    fn name_prefers_alias() {
        let me = |alias: Option<&str>| Me {
            username: "ada".into(),
            alias: alias.map(Into::into),
            timezone: None,
        };
        assert_eq!(me(Some("Ada Lovelace")).name(), "Ada Lovelace");
        assert_eq!(me(Some("  ")).name(), "ada");
        assert_eq!(me(None).name(), "ada");
    }
}
