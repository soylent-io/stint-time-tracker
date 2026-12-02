//! Breaks (unconfirmed, see `API_NOTES.md` B1–B4): break types from the
//! person's schedule and the `Out` punch with a `breakId` that starts a break.
//! Used only while [`crate::provider::BREAK_PUNCHES`] is on, except for
//! reading breaks made in Jibble's own apps.

use serde::Deserialize;
use serde_json::{Value, json};
use tt_core::model::{BreakType, same_name};

use crate::duration;

/// `People({id})?$select=id,scheduleId` (live: the field exists).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSchedule {
    #[serde(default)]
    pub schedule_id: Option<String>,
}

/// A schedule with its breaks (`Schedules`; live: `breaks` is a plain
/// property, its fields are assumed, B2).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    #[serde(default)]
    pub breaks: Vec<ScheduleBreak>,
    /// `Paid` or `Unpaid`, for all breaks of the schedule.
    #[serde(default)]
    pub breaks_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScheduleBreak {
    pub id: String,
    pub name: String,
    /// ISO-8601, e.g. `PT30M`.
    #[serde(default)]
    pub duration: Option<String>,
}

/// The break types of the schedule `id` (none when it is not listed).
pub fn types(schedules: &[Schedule], id: &str) -> Vec<BreakType> {
    let Some(schedule) = schedules.iter().find(|s| s.id == id) else {
        return Vec::new();
    };
    let paid = schedule.breaks_type.as_deref() == Some("Paid");
    schedule
        .breaks
        .iter()
        .map(|b| BreakType {
            id: b.id.clone(),
            name: b.name.clone(),
            planned_minutes: b
                .duration
                .as_deref()
                .and_then(duration::parse)
                .and_then(|d| u32::try_from(d.as_mins()).ok()),
            paid,
        })
        .collect()
}

/// The id of the break type named `name`; `None` when the schedule has no such type.
pub fn id_of<'a>(types: &'a [BreakType], name: &str) -> Option<&'a str> {
    types
        .iter()
        .find(|t| same_name(&t.name, name))
        .map(|t| t.id.as_str())
}

/// The name of the break type `id`.
pub fn name_of(types: &[BreakType], id: &str) -> Option<String> {
    types.iter().find(|t| t.id == id).map(|t| t.name.clone())
}

/// The fields of a break `Out` punch (B1). Without a known id, `breakId`
/// is left out: `null` would turn the break into a clock-out.
pub fn punch_fields(break_id: Option<&str>) -> Value {
    break_id.map_or_else(|| json!({}), |id| json!({ "breakId": id }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedules() -> Vec<Schedule> {
        serde_json::from_value(json!([
            {"id": "s-1", "breaksType": "Unpaid", "breaks": [
                {"id": "b-lunch", "name": "Lunch", "duration": "PT30M", "from": "12:00", "to": "14:00"},
                {"id": "b-coffee", "name": "Coffee break", "duration": "PT15M"}
            ]},
            {"id": "s-2", "breaks": []}
        ]))
        .unwrap()
    }

    #[test]
    fn schedule_breaks_become_types() {
        let t = types(&schedules(), "s-1");
        assert_eq!(t.len(), 2);
        assert_eq!(
            t[0],
            BreakType {
                id: "b-lunch".into(),
                name: "Lunch".into(),
                planned_minutes: Some(30),
                paid: false
            }
        );
        assert_eq!(t[1].planned_minutes, Some(15));
        assert_eq!(types(&schedules(), "s-2").len(), 0, "no breaks");
        assert_eq!(types(&schedules(), "gone").len(), 0);
        assert_eq!(id_of(&t, "coffee BREAK"), Some("b-coffee"));
        assert_eq!(id_of(&t, "Break"), None);
        assert_eq!(name_of(&t, "b-lunch").as_deref(), Some("Lunch"));
        assert_eq!(punch_fields(Some("b-lunch")), json!({"breakId": "b-lunch"}));
        assert_eq!(punch_fields(None), json!({}));
    }
}
