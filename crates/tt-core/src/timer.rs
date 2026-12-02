//! Start, stop and edit rules shared by the forms, the menu bar and idle
//! handling: pure validation of times and of what the provider supports.

use std::borrow::Cow;
use std::fmt;

use jiff::{SignedDuration, Timestamp};

use crate::model::TimeEntry;
use crate::provider::{Capabilities, RequiredField};

/// A recently used client/project/activity combination (menu bar Start submenu).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecentProject {
    pub client: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
}

impl RecentProject {
    /// Starts it now with an empty description.
    pub fn start_request(&self) -> StartRequest {
        StartRequest {
            client: self.client.clone(),
            project: self.project.clone(),
            activity: self.activity.clone(),
            description: String::new(),
            start: None,
        }
    }
}

/// What a new entry should be: names are optional, `start` `None` = now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartRequest {
    pub client: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
    pub description: String,
    pub start: Option<Timestamp>,
}

impl StartRequest {
    /// "Start again": the entry's names and description, starting now.
    pub fn again(entry: &TimeEntry) -> Self {
        Self {
            client: entry.client.clone(),
            project: entry.project.clone(),
            activity: entry.activity.clone(),
            description: entry.description.clone(),
            start: None,
        }
    }

    /// A running entry starting at `start`.
    pub fn into_entry(self, start: Timestamp, now: Timestamp) -> TimeEntry {
        TimeEntry {
            client: self.client,
            project: self.project,
            activity: self.activity,
            description: self.description,
            updated_at: now,
            ..TimeEntry::started(start)
        }
    }
}

/// Why a start, stop or edit is not allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeError {
    /// The start or end is after now.
    Future,
    /// The end is before the start.
    EndBeforeStart,
    /// The new start is before the running entry's start.
    BeforeRunning { running_start: Timestamp },
    /// The start is before the previous entry's end.
    Overlap { previous_end: Timestamp },
    /// The provider does not support a past start.
    BackdatingUnsupported { provider: String },
    /// The provider does not support activities.
    ActivityUnsupported,
    /// The provider requires this field.
    Required(RequiredField),
    /// The description is longer than the provider allows.
    DescriptionTooLong { max: usize },
    /// An edit gave a running entry an end (stop it instead).
    RunningHasNoEnd,
    /// An edit removed a finished entry's end.
    EndRequired,
    /// The provider does not allow editing entries.
    EditUnsupported { provider: String },
    /// The provider does not allow deleting entries.
    DeleteUnsupported { provider: String },
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Future => f.write_str("The time cannot be in the future."),
            Self::EndBeforeStart => f.write_str("The end must be after the start."),
            Self::BeforeRunning { .. } => {
                f.write_str("The start cannot be before the running entry's start.")
            }
            Self::Overlap { .. } => f.write_str("The start overlaps the previous entry."),
            Self::BackdatingUnsupported { provider } => {
                write!(f, "{provider} only starts entries now.")
            }
            Self::ActivityUnsupported => f.write_str("This provider has no activities."),
            Self::Required(RequiredField::Project) => f.write_str("A project is required."),
            Self::Required(RequiredField::Activity) => f.write_str("An activity is required."),
            Self::Required(RequiredField::Description) => f.write_str("A description is required."),
            Self::DescriptionTooLong { max } => {
                write!(f, "The description can have at most {max} characters.")
            }
            Self::RunningHasNoEnd => f.write_str("A running entry has no end; stop it instead."),
            Self::EndRequired => f.write_str("A finished entry needs an end."),
            Self::EditUnsupported { provider } => {
                write!(f, "{provider} does not allow editing entries.")
            }
            Self::DeleteUnsupported { provider } => {
                write!(f, "{provider} does not allow deleting entries.")
            }
        }
    }
}

impl std::error::Error for TimeError {}

/// Starts this close to now count as "now" (the form has minute precision).
pub const NOW_TOLERANCE: SignedDuration = SignedDuration::from_secs(60);

/// Checks a start time against now, the running entry and the latest
/// finished entry's end.
pub fn validate_start(
    start: Timestamp,
    now: Timestamp,
    running_start: Option<Timestamp>,
    previous_end: Option<Timestamp>,
) -> Result<(), TimeError> {
    if start > now {
        return Err(TimeError::Future);
    }
    if let Some(running_start) = running_start.filter(|r| start < *r) {
        return Err(TimeError::BeforeRunning { running_start });
    }
    if let Some(previous_end) = previous_end.filter(|e| start < *e) {
        return Err(TimeError::Overlap { previous_end });
    }
    Ok(())
}

/// Checks an end time against the entry's start and now.
pub fn validate_stop(start: Timestamp, end: Timestamp, now: Timestamp) -> Result<(), TimeError> {
    if end > now {
        Err(TimeError::Future)
    } else if end < start {
        Err(TimeError::EndBeforeStart)
    } else {
        Ok(())
    }
}

/// Checks a start request against what the provider supports.
pub fn check_capabilities(
    req: &StartRequest,
    start: Timestamp,
    now: Timestamp,
    caps: &Capabilities,
    provider: &str,
) -> Result<(), TimeError> {
    if !caps.backdated_start && start < now - NOW_TOLERANCE {
        return Err(TimeError::BackdatingUnsupported {
            provider: provider.to_owned(),
        });
    }
    check_fields(
        req.project.as_deref(),
        req.activity.as_deref(),
        &req.description,
        caps,
    )
}

/// Checks the fields of an entry against what the provider supports and
/// requires.
fn check_fields(
    project: Option<&str>,
    activity: Option<&str>,
    description: &str,
    caps: &Capabilities,
) -> Result<(), TimeError> {
    if activity.is_some() && !caps.activities {
        return Err(TimeError::ActivityUnsupported);
    }
    for field in &caps.required_fields {
        let missing = match field {
            RequiredField::Project => project.is_none(),
            RequiredField::Activity => activity.is_none(),
            RequiredField::Description => description.trim().is_empty(),
        };
        if missing {
            return Err(TimeError::Required(*field));
        }
    }
    match caps.max_description_len {
        Some(max) if description.chars().count() > max => {
            Err(TimeError::DescriptionTooLong { max })
        }
        _ => Ok(()),
    }
}

/// Checks an edit: the provider allows editing, no time is in the future,
/// the end is after the start, a running entry stays running and a finished
/// one keeps an end, and the fields fit the provider.
pub fn check_edit(
    before: &TimeEntry,
    after: &TimeEntry,
    now: Timestamp,
    caps: &Capabilities,
    provider: &str,
) -> Result<(), TimeError> {
    check_editable(caps, provider)?;
    if after.start > now {
        return Err(TimeError::Future);
    }
    match (before.end, after.end) {
        (None, Some(_)) => return Err(TimeError::RunningHasNoEnd),
        (Some(_), None) => return Err(TimeError::EndRequired),
        (_, Some(end)) if end > now => return Err(TimeError::Future),
        (_, Some(end)) if end <= after.start => return Err(TimeError::EndBeforeStart),
        _ => {}
    }
    // Breaks carry no names, so required fields do not apply.
    if after.is_break() {
        return Ok(());
    }
    // An activity the entry already had stays allowed while the activity
    // field is hidden (e.g. the catalog no longer has active activities).
    let caps = if after.activity.is_some() && after.activity == before.activity {
        Cow::Owned(Capabilities {
            activities: true,
            ..caps.clone()
        })
    } else {
        Cow::Borrowed(caps)
    };
    check_fields(
        after.project.as_deref(),
        after.activity.as_deref(),
        &after.description,
        &caps,
    )
}

/// Checks that the provider allows editing entries.
pub fn check_editable(caps: &Capabilities, provider: &str) -> Result<(), TimeError> {
    if caps.edit {
        Ok(())
    } else {
        Err(TimeError::EditUnsupported {
            provider: provider.to_owned(),
        })
    }
}

/// Checks that the provider allows deleting entries.
pub fn check_delete(caps: &Capabilities, provider: &str) -> Result<(), TimeError> {
    if caps.delete {
        Ok(())
    } else {
        Err(TimeError::DeleteUnsupported {
            provider: provider.to_owned(),
        })
    }
}

/// Everything about starting `req` at `start`: time rules first, then the
/// provider's limits. The start form and core both use this.
pub fn check_start(
    req: &StartRequest,
    start: Timestamp,
    now: Timestamp,
    running_start: Option<Timestamp>,
    previous_end: Option<Timestamp>,
    caps: &Capabilities,
    provider: &str,
) -> Result<(), TimeError> {
    validate_start(start, now, running_start, previous_end)?;
    check_capabilities(req, start, now, caps, provider)
}

/// A duration as `h:mm` (hours unbounded); negative shows `0:00`.
pub fn format_duration(d: SignedDuration) -> String {
    let mins = d.as_mins().max(0);
    format!("{}:{:02}", mins / 60, mins % 60)
}

/// Elapsed time as `H:MM:SS` (hours unbounded); negative spans show `0:00:00`.
pub fn format_elapsed(start: Timestamp, now: Timestamp) -> String {
    let secs = (now - start).as_secs().max(0);
    format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::at;

    #[test]
    fn start_rules() {
        let now = at(10, 0);
        // Defaults: now.
        assert_eq!(validate_start(now, now, None, None), Ok(()));
        // Backdated.
        assert_eq!(validate_start(at(9, 30), now, None, None), Ok(()));
        // Future.
        assert_eq!(
            validate_start(at(10, 1), now, None, None),
            Err(TimeError::Future)
        );
        // Overlap with the previous entry (ended 10:00, start 09:45).
        assert_eq!(
            validate_start(at(9, 45), at(10, 5), None, Some(at(10, 0))),
            Err(TimeError::Overlap {
                previous_end: at(10, 0)
            })
        );
        // Exactly at the previous end is fine.
        assert_eq!(
            validate_start(at(10, 0), at(10, 5), None, Some(at(10, 0))),
            Ok(())
        );
        // Switch: not before the running entry's start.
        assert_eq!(
            validate_start(at(8, 0), now, Some(at(9, 0)), None),
            Err(TimeError::BeforeRunning {
                running_start: at(9, 0)
            })
        );
        assert_eq!(validate_start(at(9, 30), now, Some(at(9, 0)), None), Ok(()));
    }

    #[test]
    fn stop_rules() {
        let now = at(18, 0);
        assert_eq!(validate_stop(at(9, 0), now, now), Ok(()));
        assert_eq!(validate_stop(at(9, 0), at(17, 0), now), Ok(()));
        assert_eq!(
            validate_stop(at(9, 0), at(8, 0), now),
            Err(TimeError::EndBeforeStart)
        );
        assert_eq!(
            validate_stop(at(9, 0), at(18, 1), now),
            Err(TimeError::Future)
        );
    }

    #[test]
    fn capabilities_are_enforced() {
        let now = at(10, 0);
        let check = |req: &StartRequest, start, caps: &Capabilities| {
            check_capabilities(req, start, now, caps, "Jibble")
        };
        let req = StartRequest {
            activity: Some("Dev".into()),
            ..StartRequest::default()
        };
        let no_activities = Capabilities {
            activities: false,
            ..Capabilities::default()
        };
        assert_eq!(
            check(&req, now, &no_activities),
            Err(TimeError::ActivityUnsupported)
        );
        let now_only = Capabilities {
            backdated_start: false,
            ..Capabilities::default()
        };
        let plain = StartRequest::default();
        let err = check(&plain, at(9, 0), &now_only).unwrap_err();
        assert_eq!(err.to_string(), "Jibble only starts entries now.");
        assert_eq!(
            check(&plain, now - SignedDuration::from_secs(30), &now_only),
            Ok(()),
            "within tolerance"
        );
        let required = Capabilities {
            required_fields: vec![RequiredField::Project],
            ..Capabilities::default()
        };
        assert_eq!(
            check(&plain, now, &required),
            Err(TimeError::Required(RequiredField::Project))
        );
        let with_project = StartRequest {
            project: Some("Web".into()),
            ..StartRequest::default()
        };
        assert_eq!(check(&with_project, now, &required), Ok(()));
        let short = Capabilities {
            max_description_len: Some(3),
            ..Capabilities::default()
        };
        let long = StartRequest {
            description: "four".into(),
            ..StartRequest::default()
        };
        assert_eq!(
            check(&long, now, &short),
            Err(TimeError::DescriptionTooLong { max: 3 })
        );
        // Time rules come first.
        assert_eq!(
            check_start(&req, at(11, 0), now, None, None, &no_activities, "J"),
            Err(TimeError::Future)
        );
    }

    #[test]
    fn edit_rules() {
        let now = at(18, 0);
        let caps = Capabilities::default();
        let check =
            |before: &TimeEntry, after: &TimeEntry| check_edit(before, after, now, &caps, "J");
        let mut before = TimeEntry::started(at(9, 0));
        before.end = Some(at(10, 0));
        let edited = |start, end| TimeEntry {
            start,
            end,
            ..before.clone()
        };
        assert_eq!(check(&before, &edited(at(8, 30), Some(at(10, 0)))), Ok(()));
        assert_eq!(
            check(&before, &edited(at(10, 0), Some(at(9, 0)))),
            Err(TimeError::EndBeforeStart)
        );
        assert_eq!(
            check(&before, &edited(at(10, 0), Some(at(10, 0)))),
            Err(TimeError::EndBeforeStart),
            "the end must be later"
        );
        assert_eq!(
            check(&before, &edited(at(9, 0), Some(at(18, 1)))),
            Err(TimeError::Future)
        );
        assert_eq!(
            check(&before, &edited(at(18, 1), None)),
            Err(TimeError::Future)
        );
        assert_eq!(
            check(&before, &edited(at(9, 0), None)),
            Err(TimeError::EndRequired)
        );
        let running = TimeEntry::started(at(17, 0));
        let moved = TimeEntry {
            start: at(16, 45),
            ..running.clone()
        };
        assert_eq!(check(&running, &moved), Ok(()));
        let ended = TimeEntry {
            end: Some(at(17, 30)),
            ..running.clone()
        };
        assert_eq!(check(&running, &ended), Err(TimeError::RunningHasNoEnd));
        let no_edit = Capabilities {
            edit: false,
            delete: false,
            ..Capabilities::default()
        };
        assert_eq!(
            check_edit(&running, &moved, now, &no_edit, "Jibble")
                .unwrap_err()
                .to_string(),
            "Jibble does not allow editing entries."
        );
        assert_eq!(check_delete(&caps, "J"), Ok(()));
        assert_eq!(
            check_delete(&no_edit, "Jibble").unwrap_err().to_string(),
            "Jibble does not allow deleting entries."
        );
    }

    #[test]
    fn requests_from_and_to_entries() {
        let mut e = TimeEntry::started(at(9, 0));
        e.project = Some("Web".into());
        e.description = "x".into();
        let req = StartRequest::again(&e);
        assert_eq!(
            (req.project.as_deref(), req.description.as_str(), req.start),
            (Some("Web"), "x", None)
        );
        let next = req.into_entry(at(10, 0), at(10, 1));
        assert_eq!(
            (next.start, next.updated_at, next.end),
            (at(10, 0), at(10, 1), None)
        );
        assert_ne!(next.id, e.id);
    }

    #[test]
    fn elapsed_format() {
        assert_eq!(format_elapsed(at(9, 0), at(9, 0)), "0:00:00");
        assert_eq!(
            format_elapsed(at(9, 0), at(10, 5) + SignedDuration::from_secs(3)),
            "1:05:03"
        );
        assert_eq!(
            format_elapsed(at(9, 0), at(9, 0) + SignedDuration::from_hours(101)),
            "101:00:00"
        );
        // Clock jumped back before the start: no negative time.
        assert_eq!(format_elapsed(at(9, 0), at(8, 0)), "0:00:00");
    }
}
