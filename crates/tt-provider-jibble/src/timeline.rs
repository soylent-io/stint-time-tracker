//! Punch timeline: one person's punches, ordered by time, become entries.
//! An `In` starts an entry that ends at the next punch: an `Out` (stop) or
//! another `In` (switch). A trailing `In` is a running entry. An `Out` with no
//! open entry is ignored and logged. Archived `In` punches are reported as
//! deleted entries so foreign deletions can win.

use jiff::{SignedDuration, Timestamp};
use tt_core::model::{EntryKind, RemoteRef, SyncMode};
use tt_core::provider::RemoteEntry;

use crate::wire::{HourEntry, Punch, PunchType, is_archived};

/// `RemoteRef::extra` key of the `Out` punch that ends an entry.
pub const OUT: &str = "out";
/// `RemoteRef::extra` key of the next `In` that ends an entry (switch).
pub const NEXT_IN: &str = "next_in";
/// `RemoteRef::extra` key of the previous entry's `In` when this entry
/// started with a switch (its `In` ends the previous entry).
pub const PREV_IN: &str = "prev_in";

fn punch_entry(
    punch: &Punch,
    end: Option<Timestamp>,
    remote: RemoteRef,
    deleted: bool,
    break_name: &dyn Fn(&str) -> Option<String>,
) -> RemoteEntry {
    let kind = if is_break(punch) {
        EntryKind::Break {
            break_type: punch.break_id.as_deref().and_then(break_name),
        }
    } else {
        EntryKind::Work
    };
    RemoteEntry {
        remote,
        sync_mode: SyncMode::ClockInOut,
        kind,
        start: punch.time,
        end,
        client_id: None,
        project_id: punch.project_id.clone(),
        activity_id: punch.activity_id.clone(),
        description: punch.note.clone().unwrap_or_default(),
        deleted,
        modified_by: None,
        locked: punch.is_locked,
    }
}

/// An hour entry starting at `start` (the date's local midnight).
pub fn hour_entry(h: &HourEntry, start: Timestamp, duration: SignedDuration) -> RemoteEntry {
    RemoteEntry {
        remote: RemoteRef::new(&h.id),
        sync_mode: SyncMode::HourEntry,
        kind: EntryKind::Work,
        start,
        end: Some(start + duration),
        client_id: None,
        project_id: h.project_id.clone(),
        activity_id: h.activity_id.clone(),
        description: h.note.clone().unwrap_or_default(),
        deleted: is_archived(h.status.as_deref()),
        modified_by: None,
        locked: h.is_locked,
    }
}

/// Entries from punches (any order; archived ones included).
pub fn entries(punches: &[Punch]) -> Vec<RemoteEntry> {
    entries_with_breaks(punches, &|_| None)
}

/// An `Out` with a `breakId` starts a break (assumed, `API_NOTES.md` B1).
fn is_break(p: &Punch) -> bool {
    p.kind == PunchType::Out && p.break_id.is_some()
}

/// [`entries`], naming breaks by their `breakId` with `break_name`. A break
/// `Out` ends the open entry and starts a break segment, like an `In`.
pub fn entries_with_breaks(
    punches: &[Punch],
    break_name: &dyn Fn(&str) -> Option<String>,
) -> Vec<RemoteEntry> {
    let starts = |p: &Punch| p.kind == PunchType::In || is_break(p);
    let archived = |p: &Punch| is_archived(p.status.as_deref());
    let mut active: Vec<&Punch> = punches
        .iter()
        .filter(|p| !archived(p) && p.kind != PunchType::Other)
        .collect();
    // At the same instant an `Out` comes first (the Out + In switch fallback).
    active.sort_by_key(|p| (p.time, starts(p)));
    let start_ref = |p: &Punch, from: Option<&Punch>| {
        let r = RemoteRef::new(&p.id);
        match from {
            Some(f) => r.with(PREV_IN, &f.id),
            None => r,
        }
    };
    let mut out = Vec::new();
    // The open entry's In and the In of the entry it switched from.
    let mut open: Option<(&Punch, Option<&Punch>)> = None;
    for p in active {
        let Some((prev, from)) = open else {
            if starts(p) {
                open = Some((p, None));
            } else {
                tracing::warn!(punch = %p.id, time = %p.time, "Jibble clock-out without a clock-in ignored");
            }
            continue;
        };
        let (key, next) = if starts(p) {
            (NEXT_IN, Some((p, Some(prev))))
        } else {
            (OUT, None)
        };
        out.push(punch_entry(
            prev,
            Some(p.time),
            start_ref(prev, from).with(key, &p.id),
            false,
            break_name,
        ));
        open = next;
    }
    if let Some((prev, from)) = open {
        out.push(punch_entry(
            prev,
            None,
            start_ref(prev, from),
            false,
            break_name,
        ));
    }
    for p in punches.iter().filter(|p| archived(p) && starts(p)) {
        out.push(punch_entry(
            p,
            None,
            RemoteRef::new(&p.id),
            true,
            break_name,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (
        Timestamp,
        Option<Timestamp>,
        String,
        Vec<(String, String)>,
        bool,
    );

    fn at(h: u32, m: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
    }

    fn punch(id: &str, kind: PunchType, h: u32, m: u32, project: &str) -> Punch {
        Punch {
            id: id.into(),
            kind,
            time: at(h, m),
            project_id: Some(project.into()).filter(|p: &String| !p.is_empty()),
            activity_id: None,
            note: None,
            status: Some("Active".into()),
            break_id: None,
            is_locked: false,
        }
    }

    /// (start, end, key, extra) per entry.
    fn summary(e: &[RemoteEntry]) -> Vec<Row> {
        e.iter()
            .map(|x| {
                (
                    x.start,
                    x.end,
                    x.remote.key.clone(),
                    x.remote.extra.clone().into_iter().collect(),
                    x.deleted,
                )
            })
            .collect()
    }

    #[test]
    fn timeline_table() {
        use PunchType::{In, Out};
        let ex = |k: &str, v: &str| vec![(k.to_owned(), v.to_owned())];
        let cases: Vec<(&str, Vec<Punch>, Vec<Row>)> = vec![
            (
                "stop",
                vec![punch("i1", In, 9, 0, "A"), punch("o1", Out, 10, 0, "")],
                vec![(at(9, 0), Some(at(10, 0)), "i1".into(), ex(OUT, "o1"), false)],
            ),
            (
                "switch then stop",
                vec![
                    punch("i1", In, 9, 0, "A"),
                    punch("i2", In, 10, 30, "B"),
                    punch("o1", Out, 12, 0, ""),
                ],
                vec![
                    (
                        at(9, 0),
                        Some(at(10, 30)),
                        "i1".into(),
                        ex(NEXT_IN, "i2"),
                        false,
                    ),
                    (
                        at(10, 30),
                        Some(at(12, 0)),
                        "i2".into(),
                        vec![
                            (OUT.to_owned(), "o1".to_owned()),
                            (PREV_IN.to_owned(), "i1".to_owned()),
                        ],
                        false,
                    ),
                ],
            ),
            (
                "running",
                vec![punch("i1", In, 9, 0, "A")],
                vec![(at(9, 0), None, "i1".into(), vec![], false)],
            ),
            (
                "orphan out",
                vec![
                    punch("o0", Out, 8, 0, ""),
                    punch("i1", In, 9, 0, "A"),
                    punch("o1", Out, 10, 0, ""),
                ],
                vec![(at(9, 0), Some(at(10, 0)), "i1".into(), ex(OUT, "o1"), false)],
            ),
            // Unsorted input is ordered by time.
            (
                "unsorted",
                vec![punch("o1", Out, 10, 0, ""), punch("i1", In, 9, 0, "A")],
                vec![(at(9, 0), Some(at(10, 0)), "i1".into(), ex(OUT, "o1"), false)],
            ),
            ("empty", vec![], vec![]),
        ];
        for (name, punches, expected) in cases {
            assert_eq!(summary(&entries(&punches)), expected, "{name}");
        }
    }

    #[test]
    fn archived_punches_are_deleted_entries_and_skipped_in_timeline() {
        let mut gone = punch("i1", PunchType::In, 9, 0, "A");
        gone.status = Some("Archived".into());
        let mut gone_out = punch("o1", PunchType::Out, 10, 0, "");
        gone_out.status = Some("Archived".into());
        let e = entries(&[gone, gone_out, punch("i2", PunchType::In, 11, 0, "B")]);
        assert_eq!(
            summary(&e),
            vec![
                (at(11, 0), None, "i2".into(), vec![], false),
                (at(9, 0), None, "i1".into(), vec![], true),
            ]
        );
    }

    #[test]
    fn fields_are_mapped() {
        let mut p = punch("i1", PunchType::In, 9, 0, "proj");
        p.activity_id = Some("act".into());
        p.note = Some("note".into());
        p.is_locked = true;
        let e = &entries(&[p])[0];
        assert_eq!(
            (
                e.project_id.as_deref(),
                e.activity_id.as_deref(),
                e.description.as_str()
            ),
            (Some("proj"), Some("act"), "note")
        );
        assert_eq!(e.sync_mode, SyncMode::ClockInOut);
        assert!(e.locked);
    }

    #[test]
    fn out_and_in_at_same_time_is_a_switch_fallback() {
        // Fallback switch (Out + In at the same instant) reads as stop then start.
        let e = entries(&[
            punch("i1", PunchType::In, 9, 0, "A"),
            punch("i2", PunchType::In, 10, 30, "B"),
            punch("o1", PunchType::Out, 10, 30, ""),
        ]);
        assert_eq!(e[0].end, Some(at(10, 30)));
        assert_eq!(e[0].remote.get(OUT), Some("o1"));
        assert_eq!(e[1].start, at(10, 30));
        assert_eq!(e[1].end, None);
    }
}
