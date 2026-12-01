//! Retry delays: 5 s doubling per attempt, capped at 15 min, with ±20 % jitter.

use std::time::Duration;

pub const FIRST: Duration = Duration::from_secs(5);
pub const CAP: Duration = Duration::from_mins(15);

/// Delay before retry number `attempts` (1 = first retry). `jitter` in `[0, 1)`
/// spreads the delay over ±20 %; the result never exceeds [`CAP`].
pub fn delay(attempts: u32, jitter: f64) -> Duration {
    let exp = attempts.saturating_sub(1).min(16);
    let base = FIRST.saturating_mul(1 << exp).min(CAP);
    base.mul_f64(0.8 + 0.4 * jitter.clamp(0.0, 1.0)).min(CAP)
}

/// [`delay`] with random jitter.
pub fn random_delay(attempts: u32) -> Duration {
    delay(attempts, fastrand::f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_from_five_seconds_and_caps() {
        let mid = |n| delay(n, 0.5);
        assert_eq!(mid(1), Duration::from_secs(5));
        assert_eq!(mid(2), Duration::from_secs(10));
        assert_eq!(mid(3), Duration::from_secs(20));
        assert_eq!(mid(8), Duration::from_secs(640));
        assert_eq!(mid(9), CAP);
        assert_eq!(mid(1000), CAP);
        assert_eq!(mid(0), Duration::from_secs(5));
    }

    #[test]
    fn jitter_stays_within_twenty_percent_and_cap() {
        assert_eq!(delay(1, 0.0), Duration::from_secs(4));
        assert_eq!(delay(1, 1.0), Duration::from_secs(6));
        assert_eq!(delay(20, 1.0), CAP);
        for _ in 0..100 {
            let d = random_delay(2);
            assert!(
                d >= Duration::from_secs(8) && d <= Duration::from_secs(12),
                "{d:?}"
            );
        }
    }
}
