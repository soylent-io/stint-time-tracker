//! Request budget for Toggl's hourly API quota: a sliding one-hour window of
//! sent requests, corrected by the quota headers Toggl returns. Pure: callers
//! pass the time, so tests run on a fake clock.

use std::collections::VecDeque;

use jiff::{SignedDuration, Timestamp};

/// Toggl's quota window (sliding).
pub const WINDOW: SignedDuration = SignedDuration::from_hours(1);
/// Requests per window on the Free plan; raised when Toggl reports more.
pub const FREE_LIMIT: u32 = 30;
/// Requests kept for pushes: pulls stop when no more than this many remain.
pub const PUSH_RESERVE: u32 = 5;

/// Pushes (sending local changes) may use the whole budget; pulls leave
/// [`PUSH_RESERVE`] requests for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Pull,
    Push,
}

#[derive(Debug, Clone)]
pub struct Budget {
    limit: u32,
    /// Requests sent in the current window, oldest first.
    sent: VecDeque<Timestamp>,
    /// Toggl's last count: requests left, and when its window resets.
    server: Option<(u32, Timestamp)>,
    /// No requests before this time (quota exhausted or rate limited).
    blocked_until: Option<Timestamp>,
}

impl Default for Budget {
    fn default() -> Self {
        Self::new(FREE_LIMIT)
    }
}

impl Budget {
    pub fn new(limit: u32) -> Self {
        Self {
            limit,
            sent: VecDeque::new(),
            server: None,
            blocked_until: None,
        }
    }

    fn forget_expired(&mut self, now: Timestamp) {
        while self.sent.front().is_some_and(|t| *t + WINDOW <= now) {
            self.sent.pop_front();
        }
        if self.server.is_some_and(|(_, reset)| reset <= now) {
            self.server = None;
        }
        if self.blocked_until.is_some_and(|t| t <= now) {
            self.blocked_until = None;
        }
    }

    fn sent(&self) -> u32 {
        u32::try_from(self.sent.len()).unwrap_or(u32::MAX)
    }

    fn local_left(&self) -> u32 {
        self.limit.saturating_sub(self.sent())
    }

    /// Requests left now.
    pub fn remaining(&mut self, now: Timestamp) -> u32 {
        self.forget_expired(now);
        if self.blocked_until.is_some() {
            return 0;
        }
        let local = self.local_left();
        self.server.map_or(local, |(left, _)| left.min(local))
    }

    /// Takes one request, or returns when to try again.
    pub fn take(&mut self, now: Timestamp, priority: Priority) -> Result<(), Timestamp> {
        self.forget_expired(now);
        if let Some(until) = self.blocked_until {
            return Err(until);
        }
        let keep = match priority {
            Priority::Pull => PUSH_RESERVE.min(self.limit.saturating_sub(1)),
            Priority::Push => 0,
        };
        let local = self.local_left();
        let server_ok = self.server.is_none_or(|(left, _)| left > keep);
        if server_ok && local > keep {
            self.sent.push_back(now);
            if let Some((left, _)) = &mut self.server {
                *left -= 1;
            }
            return Ok(());
        }
        // Toggl's count resets at once; the local window frees one request
        // whenever the oldest one leaves it.
        let server_free = match self.server {
            Some((left, reset)) if left <= keep => reset,
            _ => now,
        };
        let local_free = if local > keep {
            now
        } else {
            let index = usize::try_from(keep - local).unwrap_or(usize::MAX);
            self.sent.get(index).map_or(now, |t| *t + WINDOW)
        };
        Err(server_free.max(local_free))
    }

    /// Gives back the latest request: it never reached Toggl.
    pub fn refund(&mut self) {
        if self.sent.pop_back().is_some()
            && let Some((left, _)) = &mut self.server
        {
            *left += 1;
        }
    }

    /// Toggl's quota headers from a response: requests left and seconds until
    /// its window resets. A higher count than the local limit allows means a
    /// paid plan, so the limit grows to match.
    pub fn observe(&mut self, now: Timestamp, remaining: u32, resets_in: SignedDuration) {
        self.forget_expired(now);
        let reset = now + resets_in.max(SignedDuration::ZERO);
        self.server = Some((remaining, reset));
        self.limit = self.limit.max(remaining.saturating_add(self.sent()));
        if remaining == 0 {
            self.block(now, resets_in);
        }
    }

    /// Toggl refused a request for the quota or rate limit: no requests for
    /// `wait`.
    pub fn block(&mut self, now: Timestamp, wait: SignedDuration) {
        let until = now + wait.max(SignedDuration::from_secs(1));
        self.blocked_until = Some(self.blocked_until.map_or(until, |t| t.max(until)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Timestamp {
        "2026-12-01T09:00:00Z".parse().unwrap()
    }

    fn mins(m: i64) -> SignedDuration {
        SignedDuration::from_mins(m)
    }

    #[test]
    fn pulls_leave_a_reserve_for_pushes() {
        let mut b = Budget::default();
        let now = t0();
        for _ in 0..FREE_LIMIT - PUSH_RESERVE {
            b.take(now, Priority::Pull).unwrap();
        }
        // The first pull is free again when it leaves the window.
        assert_eq!(b.take(now, Priority::Pull), Err(now + WINDOW));
        assert_eq!(b.remaining(now), PUSH_RESERVE);
        for _ in 0..PUSH_RESERVE {
            b.take(now, Priority::Push).unwrap();
        }
        assert_eq!(b.take(now, Priority::Push), Err(now + WINDOW));
        assert_eq!(b.remaining(now), 0);
    }

    #[test]
    fn window_slides() {
        let mut b = Budget::new(3);
        b.take(t0(), Priority::Push).unwrap();
        b.take(t0() + mins(10), Priority::Push).unwrap();
        b.take(t0() + mins(20), Priority::Push).unwrap();
        assert_eq!(b.take(t0() + mins(30), Priority::Push), Err(t0() + WINDOW));
        // One hour after the first request, one is free again.
        b.take(t0() + WINDOW, Priority::Push).unwrap();
        assert_eq!(b.take(t0() + WINDOW, Priority::Push), Err(t0() + mins(70)));
        assert_eq!(b.remaining(t0() + mins(75)), 1);
        assert_eq!(b.remaining(t0() + mins(80)), 2);
    }

    #[test]
    fn pull_waits_for_enough_requests_to_leave_the_window() {
        let mut b = Budget::new(10);
        for m in 0..10 {
            b.take(t0() + mins(m), Priority::Push).unwrap();
        }
        // A pull needs 6 left (5 reserved): the 6th oldest must expire.
        assert_eq!(
            b.take(t0() + mins(10), Priority::Pull),
            Err(t0() + mins(5) + WINDOW)
        );
    }

    #[test]
    fn tiny_limit_still_allows_pulls() {
        let mut b = Budget::new(2);
        b.take(t0(), Priority::Pull).unwrap();
        assert!(b.take(t0(), Priority::Pull).is_err());
        b.take(t0(), Priority::Push).unwrap();
    }

    #[test]
    fn server_count_wins_when_lower() {
        let mut b = Budget::default();
        b.take(t0(), Priority::Pull).unwrap();
        // Another client used most of the quota.
        b.observe(t0(), 6, mins(20));
        assert_eq!(b.remaining(t0()), 6);
        b.take(t0(), Priority::Pull).unwrap();
        assert_eq!(b.take(t0(), Priority::Pull), Err(t0() + mins(20)));
        b.take(t0(), Priority::Push).unwrap();
        // After Toggl's reset only the local window counts.
        assert_eq!(b.remaining(t0() + mins(20)), FREE_LIMIT - 3);
    }

    #[test]
    fn higher_server_count_raises_the_limit() {
        let mut b = Budget::default();
        b.take(t0(), Priority::Pull).unwrap();
        b.observe(t0(), 239, mins(59));
        assert_eq!(b.remaining(t0()), 239);
        // Toggl's count expires, the raised limit stays.
        assert_eq!(b.remaining(t0() + mins(59)), 239);
        assert_eq!(b.remaining(t0() + WINDOW), 240);
    }

    #[test]
    fn exhausted_quota_blocks_until_reset() {
        let mut b = Budget::default();
        b.observe(t0(), 0, mins(12));
        assert_eq!(b.take(t0(), Priority::Push), Err(t0() + mins(12)));
        assert_eq!(b.remaining(t0() + mins(11)), 0);
        b.take(t0() + mins(12), Priority::Push).unwrap();
    }

    #[test]
    fn refund_returns_the_request() {
        let mut b = Budget::new(2);
        b.take(t0(), Priority::Push).unwrap();
        b.take(t0(), Priority::Push).unwrap();
        b.refund();
        assert_eq!(b.remaining(t0()), 1);
        b.refund();
        b.refund();
        assert_eq!(b.remaining(t0()), 2);
    }

    #[test]
    fn block_keeps_the_later_time() {
        let mut b = Budget::default();
        b.block(t0(), mins(30));
        b.block(t0(), mins(2));
        assert_eq!(b.take(t0() + mins(5), Priority::Push), Err(t0() + mins(30)));
        b.take(t0() + mins(30), Priority::Push).unwrap();
        // A zero wait still pauses for a second.
        b.block(t0() + mins(31), SignedDuration::ZERO);
        assert!(b.take(t0() + mins(31), Priority::Push).is_err());
    }
}
