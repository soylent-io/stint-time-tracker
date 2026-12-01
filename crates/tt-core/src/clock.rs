//! Injected wall clock, so time-dependent logic is testable.

use std::sync::Arc;

use jiff::Timestamp;

pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}

pub type SharedClock = Arc<dyn Clock>;

/// The system wall clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
}

/// Wall clock driven by tokio's clock: advances with `tokio::time::advance`
/// and auto-advance in paused-time tests.
pub struct TokioClock {
    base: Timestamp,
    origin: tokio::time::Instant,
}

impl TokioClock {
    pub fn starting_at(base: Timestamp) -> Self {
        Self {
            base,
            origin: tokio::time::Instant::now(),
        }
    }
}

impl Clock for TokioClock {
    fn now(&self) -> Timestamp {
        let elapsed = tokio::time::Instant::now() - self.origin;
        self.base + elapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn tokio_clock_follows_paused_time() {
        let base = Timestamp::now();
        let clock = TokioClock::starting_at(base);
        tokio::time::advance(std::time::Duration::from_secs(90)).await;
        assert_eq!(clock.now() - base, jiff::SignedDuration::from_secs(90));
    }
}
