//! Start/stop rules shared by the start form, the menu bar and idle handling:
//! pure validation of start and end times and of what the provider supports.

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

/// Why a start or stop is not allowed.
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
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Future => f.write_str("The time cannot be in the future."),
            Self::EndBeforeStart => f.write_str("The end cannot be before the start."),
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
    if req.activity.is_some() && !caps.activities {
        return Err(TimeError::ActivityUnsupported);
    }
    if !caps.backdated_start && start < now - NOW_TOLERANCE {
        return Err(TimeError::BackdatingUnsupported {
            provider: provider.to_owned(),
        });
    }
    for field in &caps.required_fields {
        let missing = match field {
            RequiredField::Project => req.project.is_none(),
            RequiredField::Activity => req.activity.is_none(),
            RequiredField::Description => req.description.trim().is_empty(),
        };
        if missing {
            return Err(TimeError::Required(*field));
        }
    }
    match caps.max_description_len {
        Some(max) if req.description.chars().count() > max => {
            Err(TimeError::DescriptionTooLong { max })
        }
        _ => Ok(()),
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
