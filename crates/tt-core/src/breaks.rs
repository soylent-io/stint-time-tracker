//! Breaks: the break types offered, the break entry and the one-time notice
//! when a break runs past its planned duration.

use jiff::{SignedDuration, Timestamp};

use crate::Notice;
use crate::model::{BreakType, Catalog, EntryId, EntryKind, TimeEntry};
use crate::provider::Capabilities;

/// Name of the break offered when the provider lists no break types.
pub const GENERIC: &str = "Break";

/// The break types to offer: none when the provider records no breaks, the
/// provider's types, or one generic "Break" when it lists none.
pub fn available(caps: &Capabilities, catalog: &Catalog) -> Vec<BreakType> {
    if !caps.breaks {
        Vec::new()
    } else if catalog.break_types.is_empty() {
        vec![BreakType {
            id: String::new(),
            name: GENERIC.to_owned(),
            planned_minutes: None,
            paid: false,
        }]
    } else {
        catalog.break_types.clone()
    }
}

/// The name of the first type [`available`] offers (used for idle breaks).
pub fn first_available<'a>(caps: &Capabilities, catalog: &'a Catalog) -> Option<&'a str> {
    caps.breaks.then(|| {
        catalog
            .break_types
            .first()
            .map_or(GENERIC, |t| t.name.as_str())
    })
}

/// The break type's name; [`GENERIC`] for an untyped break.
pub fn name(entry: &TimeEntry) -> &str {
    match &entry.kind {
        EntryKind::Break {
            break_type: Some(name),
        } => name,
        _ => GENERIC,
    }
}

/// A running break of type `name` from `start`.
pub fn entry(name: &str, start: Timestamp, now: Timestamp) -> TimeEntry {
    TimeEntry {
        kind: EntryKind::Break {
            break_type: Some(name.to_owned()),
        },
        updated_at: now,
        ..TimeEntry::started(start)
    }
}

/// The planned duration of a break, from its type.
pub fn planned(entry: &TimeEntry, types: &[BreakType]) -> Option<SignedDuration> {
    if !entry.is_break() {
        return None;
    }
    planned_for(name(entry), types)
}

/// The planned duration of the break type with this name.
pub fn planned_for(name: &str, types: &[BreakType]) -> Option<SignedDuration> {
    types
        .iter()
        .find(|t| crate::model::same_name(&t.name, name))
        .and_then(|t| t.planned_minutes)
        .map(|m| SignedDuration::from_mins(i64::from(m)))
}

/// "Lunch — 30 min".
impl std::fmt::Display for BreakType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.planned_minutes {
            Some(m) => write!(f, "{} — {m} min", self.name),
            None => f.write_str(&self.name),
        }
    }
}

/// Fires one notice per break once it runs past its planned duration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrun {
    notified: Option<EntryId>,
}

impl Overrun {
    /// The running break's notice and when it is due; `None` when it has none
    /// or it was shown.
    pub fn upcoming(
        &self,
        running: Option<&TimeEntry>,
        types: &[BreakType],
    ) -> Option<(Timestamp, Notice)> {
        let entry = running.filter(|e| Some(e.id) != self.notified)?;
        let planned = planned(entry, types)?;
        Some((entry.start + planned, notice(entry, planned)))
    }

    /// The same, once, when the running break reached its planned end by `now`.
    pub fn check(
        &mut self,
        running: Option<&TimeEntry>,
        types: &[BreakType],
        now: Timestamp,
    ) -> Option<(Timestamp, Notice)> {
        let over = self
            .upcoming(running, types)
            .filter(|(due, _)| *due <= now)?;
        self.notified = running.map(|e| e.id);
        Some(over)
    }
}

fn notice(entry: &TimeEntry, planned: SignedDuration) -> Notice {
    Notice {
        title: format!("{} is over", name(entry)),
        body: format!(
            "{} min planned; the break runs until you end it.",
            planned.as_mins()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::at;

    fn coffee() -> BreakType {
        BreakType {
            id: "b1".into(),
            name: "Coffee break".into(),
            planned_minutes: Some(15),
            paid: true,
        }
    }

    #[test]
    fn available_types() {
        let mut caps = Capabilities {
            breaks: false,
            ..Capabilities::default()
        };
        let mut catalog = Catalog::default();
        assert_eq!(available(&caps, &catalog).len(), 0);
        assert_eq!(first_available(&caps, &catalog), None);
        caps.breaks = true;
        let generic = available(&caps, &catalog);
        assert_eq!(generic.len(), 1);
        assert_eq!(generic[0].name, GENERIC);
        assert_eq!(first_available(&caps, &catalog), Some(GENERIC));
        catalog.break_types = vec![coffee()];
        assert_eq!(available(&caps, &catalog), [coffee()]);
        assert_eq!(first_available(&caps, &catalog), Some("Coffee break"));
        assert_eq!(coffee().to_string(), "Coffee break — 15 min");
    }

    #[test]
    fn overrun_notifies_exactly_once() {
        let types = [coffee()];
        let entry = entry("Coffee break", at(10, 0), at(10, 0));
        let mut watch = Overrun::default();
        let upcoming = watch.upcoming(Some(&entry), &types).unwrap();
        assert_eq!(upcoming.0, at(10, 15));
        assert_eq!(watch.check(Some(&entry), &types, at(10, 14)), None);
        let (due, notice) = watch.check(Some(&entry), &types, at(10, 15)).unwrap();
        assert_eq!((due, &notice), (upcoming.0, &upcoming.1));
        assert_eq!(notice.title, "Coffee break is over");
        assert_eq!(watch.check(Some(&entry), &types, at(10, 16)), None);
        assert_eq!(watch.upcoming(Some(&entry), &types), None);
        // A new break gets its own notice.
        let next = super::entry("Coffee break", at(11, 0), at(11, 0));
        assert_eq!(watch.upcoming(Some(&next), &types).unwrap().0, at(11, 15));
    }

    #[test]
    fn no_notice_without_plan_or_for_work() {
        let types = [coffee()];
        let mut watch = Overrun::default();
        let generic = entry(GENERIC, at(10, 0), at(10, 0));
        assert_eq!(watch.check(Some(&generic), &types, at(23, 0)), None);
        let work = TimeEntry::started(at(10, 0));
        assert_eq!(watch.check(Some(&work), &types, at(23, 0)), None);
        assert_eq!(watch.check(None, &types, at(23, 0)), None);
    }
}
