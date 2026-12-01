//! Sync engine pieces: local-first change recording, the push queue with
//! backoff, pull/merge, connectivity tracking and catch-up sync. The core
//! worker ([`crate::worker`]) schedules them.

pub mod backoff;
pub mod catchup;
pub mod connectivity;
pub mod local;
pub mod merge;
pub mod push;
