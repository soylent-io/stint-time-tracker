//! What an edit does besides changing the entry: linked changes the provider
//! makes to other entries, and overlaps with other entries.

use jiff::Timestamp;

use crate::model::{EntryId, SyncMode, TimeEntry};
use crate::provider::{DateRange, EntryChange};

/// "Client / Project · Activity"; the client or project alone when the
/// other is unset, the activity alone without both; empty when none is set.
pub fn names_label(client: Option<&str>, project: Option<&str>, activity: Option<&str>) -> String {
    let names = match (client, project) {
        (Some(client), Some(project)) => format!("{client} / {project}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        (None, None) => String::new(),
    };
    match activity {
        Some(activity) if names.is_empty() => activity.to_owned(),
        Some(activity) => format!("{names} · {activity}"),
        None => names,
    }
}

/// [`names_label`] of an entry (its activity only with `activities`).
pub fn entry_names(entry: &TimeEntry, activities: bool) -> String {
    names_label(
        entry.client.as_deref(),
        entry.project.as_deref(),
        entry.activity.as_deref().filter(|_| activities),
    )
}

/// A short name for an entry in messages: its names and description, or
/// "Break: Lunch".
pub fn entry_label(entry: &TimeEntry) -> String {
    if entry.is_break() {
        return format!("Break: {}", crate::breaks::name(entry));
    }
    let names = entry_names(entry, true);
    let parts: Vec<&str> = [names.as_str(), entry.description.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        "an entry without project".to_owned()
    } else {
        parts.join(" · ")
    }
}

/// Why an overlapping edit is refused in a mode that cannot overlap.
pub fn overlap_refused(provider: &str) -> String {
    format!("{provider} cannot record overlapping entries in this sync mode.")
}

/// Another entry an edit also changes, with its times before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedChange {
    pub id: EntryId,
    pub label: String,
    pub start: (Timestamp, Timestamp),
    pub end: (Option<Timestamp>, Option<Timestamp>),
}

impl LinkedChange {
    pub fn new(entry: &TimeEntry, change: &EntryChange) -> Self {
        Self {
            id: entry.id,
            label: entry_label(entry),
            start: (entry.start, change.start),
            end: (entry.end, change.end),
        }
    }
}

/// An edited entry overlapping another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    pub label: String,
    pub other_start: Timestamp,
    pub other_end: Option<Timestamp>,
    /// The edited times moved to the other entry's boundary.
    pub adjusted: (Timestamp, Option<Timestamp>),
    /// The entry's sync mode can record overlapping entries.
    pub allowed: bool,
}

/// What saving an edit would do, for the edit dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPreview {
    pub id: EntryId,
    /// The times and mode it was computed for.
    pub start: Timestamp,
    pub end: Option<Timestamp>,
    pub mode: Option<SyncMode>,
    pub linked: Vec<LinkedChange>,
    pub overlap: Option<Overlap>,
}

/// The first of `others` the edited entry overlaps (a running entry ends at
/// `now`), with the edited times moved to that entry's boundary.
pub fn find_overlap(
    edited: &TimeEntry,
    others: &[TimeEntry],
    now: Timestamp,
    allowed: bool,
) -> Option<Overlap> {
    let span = DateRange::new(edited.start, edited.end.unwrap_or(now));
    let other = others.iter().find(|o| {
        o.id != edited.id && !o.deleted && span.overlaps(o.start, Some(o.end.unwrap_or(now)))
    })?;
    let other_end = other.end.unwrap_or(now);
    // It covers the start: start when it ends. Otherwise end when it starts.
    let adjusted = if other.start <= edited.start {
        (other_end, edited.end.map(|e| e.max(other_end)))
    } else {
        (edited.start, edited.end.map(|_| other.start))
    };
    Some(Overlap {
        label: entry_label(other),
        other_start: other.start,
        other_end: other.end,
        adjusted,
        allowed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::{at, finished};

    fn named(mut e: TimeEntry, project: &str) -> TimeEntry {
        e.project = Some(project.into());
        e
    }

    #[test]
    fn overlaps_at_start_end_and_inside() {
        let now = at(18, 0);
        let prev = named(finished(at(9, 0), at(10, 0)), "Prev");
        let next = named(finished(at(11, 0), at(12, 0)), "Next");
        let others = [prev.clone(), next.clone()];
        // Start inside the previous entry: start when it ends.
        let e = finished(at(9, 30), at(10, 30));
        let o = find_overlap(&e, &others, now, true).unwrap();
        assert_eq!(
            (o.label.as_str(), o.adjusted),
            ("Prev", (at(10, 0), Some(at(10, 30))))
        );
        // End past the next entry's start: end when it starts.
        let e = finished(at(10, 15), at(11, 30));
        let o = find_overlap(&e, &others, now, false).unwrap();
        assert_eq!(
            (o.label.as_str(), o.adjusted, o.allowed),
            ("Next", (at(10, 15), Some(at(11, 0))), false)
        );
        // Containing the next entry fully.
        let e = finished(at(10, 30), at(12, 30));
        let o = find_overlap(&e, &others, now, true).unwrap();
        assert_eq!(o.adjusted, (at(10, 30), Some(at(11, 0))));
        // Touching boundaries do not overlap; the entry itself is skipped.
        assert_eq!(
            find_overlap(&finished(at(10, 0), at(11, 0)), &others, now, true),
            None
        );
        assert_eq!(find_overlap(&prev, &others, now, true), None);
        // A running entry ends now.
        let running = TimeEntry::started(at(17, 0));
        let o = find_overlap(&finished(at(16, 0), at(17, 30)), &[running], now, true).unwrap();
        assert_eq!(o.adjusted, (at(16, 0), Some(at(17, 0))));
    }

    #[test]
    fn labels() {
        let mut e = finished(at(9, 0), at(10, 0));
        assert_eq!(entry_label(&e), "an entry without project");
        e.description = "standup".into();
        assert_eq!(entry_label(&e), "standup");
        e.project = Some("Web".into());
        assert_eq!(entry_label(&e), "Web · standup");
        e.client = Some("Acme".into());
        e.activity = Some("Dev".into());
        assert_eq!(entry_names(&e, false), "Acme / Web", "client first");
        assert_eq!(entry_label(&e), "Acme / Web · Dev · standup");
        e.project = None;
        assert_eq!(entry_names(&e, true), "Acme · Dev", "client alone");
    }
}
