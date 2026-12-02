//! Jibble JSON shapes and the organization's time-tracking policy.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::Value;

/// `{ "value": [...] }` collection page.
#[derive(Debug, Deserialize)]
pub struct Page<T> {
    pub value: Vec<T>,
}

/// Token response: `access_token` (OAuth spelling) plus Jibble's `personId`.
#[derive(Debug, Deserialize)]
pub struct Token {
    pub access_token: String,
    /// Seconds until the token expires (3600 on the test environment).
    pub expires_in: Option<u64>,
    #[serde(rename = "personId")]
    pub person_id: String,
}

/// `status: "Archived"` marks deleted records and archived catalog items.
pub fn is_archived(status: Option<&str>) -> bool {
    status == Some("Archived")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum PunchType {
    In,
    Out,
    /// Unknown types (none seen live); ignored for entries.
    #[serde(other)]
    Other,
}

/// A clock-in/out punch (`TimeEntries`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Punch {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: PunchType,
    pub time: Timestamp,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    pub note: Option<String>,
    pub status: Option<String>,
    /// Set on an `Out` that starts a break (live: every punch has the field;
    /// its use is assumed, B1).
    #[serde(default)]
    pub break_id: Option<String>,
    /// Jibble locked it (e.g. approved timesheet): changes are refused.
    #[serde(default)]
    pub is_locked: bool,
}

/// A duration-only hour entry (`HourEntries`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourEntry {
    pub id: String,
    pub date: Date,
    pub duration: String,
    pub project_id: Option<String>,
    pub activity_id: Option<String>,
    pub note: Option<String>,
    pub status: Option<String>,
    /// See [`Punch::is_locked`].
    #[serde(default)]
    pub is_locked: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireProject {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client: Option<Named>,
}

/// A pay period of the person (`PayPeriodSummary`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayPeriod {
    pub start_date: Date,
    pub end_date: Date,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

impl PayPeriod {
    /// Approved or locked periods win over local data.
    pub fn frozen(&self) -> bool {
        self.locked
            || matches!(
                self.status.as_deref(),
                Some("Approved" | "Locked" | "Closed")
            )
    }

    pub fn contains(&self, date: Date) -> bool {
        self.start_date <= date && date <= self.end_date
    }
}

/// Organization settings that matter for API time tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent org settings
pub struct Policy {
    pub name: String,
    /// Zone of `belongsToDate` and hour-entry dates.
    pub tz: TimeZone,
    pub selfie_required: bool,
    pub location_required: bool,
    /// Allowed clients (e.g. `Mobile`, `Web`, `Kiosk`); empty = unknown.
    pub allowed_devices: Vec<String>,
    pub offline_allowed: bool,
    pub edit_allowed: bool,
    pub activity_required: bool,
}

impl Default for Policy {
    /// What is assumed before the organization settings are read.
    fn default() -> Self {
        Self {
            name: String::new(),
            tz: TimeZone::UTC,
            selfie_required: false,
            location_required: false,
            allowed_devices: Vec::new(),
            offline_allowed: true,
            edit_allowed: true,
            activity_required: false,
        }
    }
}

impl Policy {
    /// Reads an `Organizations` item (flattened `IGroup/Setting` keys);
    /// missing settings keep the defaults.
    pub fn from_organization(o: &Value) -> Self {
        let text = |k: &str| o.get(k).and_then(Value::as_str);
        let flag = |k: &str, default: bool| o.get(k).and_then(Value::as_bool).unwrap_or(default);
        let d = Self::default();
        Self {
            name: text("name").unwrap_or_default().to_owned(),
            tz: text("ICalculationSettings/TimeSheetTimeZone")
                .or_else(|| text("ICultureSettings/TimeZone"))
                .and_then(|z| TimeZone::get(z).ok())
                .unwrap_or(d.tz),
            selfie_required: flag("ITimeTrackingSettings/IsSelfieRequired", false)
                || text("ITimeTrackingSettings/VerificationMethod").is_some_and(|m| m != "None"),
            location_required: flag("ITimeTrackingSettings/IsLocationRequired", false)
                || flag("ITimeTrackingSettings/IsAreaRestrictionEnabled", false),
            allowed_devices: o
                .get("ITimeTrackingSettings/AllowedDevices")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
            offline_allowed: flag("ITimeTrackingSettings/IsOfflineAllowed", d.offline_allowed),
            edit_allowed: flag(
                "ITimeTrackingSettings/IsEditTimeEntriesAllowed",
                d.edit_allowed,
            ),
            activity_required: flag(
                "ITimeTrackingSettings/IsActivityRequired",
                d.activity_required,
            ),
        }
    }

    /// Settings that can block API punches, as user-facing warnings.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if self.selfie_required {
            w.push("Your organization requires a selfie or face check to clock in, so clock in/out from Stint may be rejected. Hour entry mode avoids this.".to_owned());
        }
        if self.location_required {
            w.push("Your organization requires a location to clock in, so clock in/out from Stint may be rejected. Hour entry mode avoids this.".to_owned());
        }
        if !self.allowed_devices.is_empty()
            && !self
                .allowed_devices
                .iter()
                .any(|d| d.eq_ignore_ascii_case("Web"))
        {
            w.push(format!(
                "Your organization only allows clocking in from {}, so clock in/out from Stint may be rejected. Hour entry mode avoids this.",
                self.allowed_devices.join(", ")
            ));
        }
        if !self.offline_allowed {
            w.push("Your organization does not allow offline or backdated punches: a start time in the past may be rejected.".to_owned());
        }
        if !self.edit_allowed {
            w.push("Your organization does not allow editing time entries: edits made in Stint may be rejected.".to_owned());
        }
        w
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn org(settings: &Value) -> Value {
        let mut o =
            json!({"name": "Acme", "ICalculationSettings/TimeSheetTimeZone": "Europe/Samara"});
        o.as_object_mut()
            .unwrap()
            .extend(settings.as_object().unwrap().clone());
        o
    }

    #[test]
    fn permissive_org_has_no_warnings() {
        let p = Policy::from_organization(&org(&json!({
            "ITimeTrackingSettings/AllowedDevices": ["Mobile", "Web"],
            "ITimeTrackingSettings/IsOfflineAllowed": true,
            "ITimeTrackingSettings/IsSelfieRequired": false,
            "ITimeTrackingSettings/VerificationMethod": "None",
        })));
        assert_eq!(p.tz.iana_name(), Some("Europe/Samara"));
        assert_eq!(p.name, "Acme");
        assert_eq!(p.warnings(), Vec::<String>::new());
    }

    #[test]
    fn missing_or_unknown_zone_is_utc() {
        assert_eq!(
            Policy::from_organization(
                &json!({"ICalculationSettings/TimeSheetTimeZone": "Mars/Base"})
            )
            .tz,
            TimeZone::UTC
        );
        assert_eq!(Policy::from_organization(&json!({})), Policy::default());
    }

    #[test]
    fn each_restriction_warns() {
        for (settings, needle) in [
            (
                json!({"ITimeTrackingSettings/IsSelfieRequired": true}),
                "selfie",
            ),
            (
                json!({"ITimeTrackingSettings/VerificationMethod": "FacialRecognition"}),
                "selfie",
            ),
            (
                json!({"ITimeTrackingSettings/IsLocationRequired": true}),
                "location",
            ),
            (
                json!({"ITimeTrackingSettings/IsAreaRestrictionEnabled": true}),
                "location",
            ),
            (
                json!({"ITimeTrackingSettings/AllowedDevices": ["Mobile", "Kiosk"]}),
                "only allows clocking in from Mobile, Kiosk",
            ),
            (
                json!({"ITimeTrackingSettings/IsOfflineAllowed": false}),
                "backdated",
            ),
            (
                json!({"ITimeTrackingSettings/IsEditTimeEntriesAllowed": false}),
                "editing",
            ),
        ] {
            let w = Policy::from_organization(&org(&settings)).warnings();
            assert_eq!(w.len(), 1, "{settings}: {w:?}");
            assert!(w[0].contains(needle), "{settings}: {w:?}");
        }
    }

    #[test]
    fn punch_types_and_archive() {
        let p: Punch = serde_json::from_value(json!({
            "id": "a", "type": "Break", "time": "2024-06-12T23:42:00Z", "belongsToDate": "2024-06-13", "status": "Archived"
        }))
        .unwrap();
        assert_eq!(p.kind, PunchType::Other);
        assert!(is_archived(p.status.as_deref()));
        assert!(!is_archived(Some("Active")));
    }

    #[test]
    fn frozen_pay_periods() {
        let p: PayPeriod = serde_json::from_value(json!({"startDate": "2025-03-03", "endDate": "2025-03-09", "status": "Open", "locked": false})).unwrap();
        assert!(!p.frozen());
        assert!(p.contains(jiff::civil::date(2025, 3, 9)));
        let p: PayPeriod = serde_json::from_value(
            json!({"startDate": "2025-03-03", "endDate": "2025-03-09", "status": "Approved"}),
        )
        .unwrap();
        assert!(p.frozen());
    }
}
