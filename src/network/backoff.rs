//! Exponential backoff for failed network operations. Platform-independent.

use std::time::Duration;

/// Retry delays for Wi-Fi connection: 2 s doubling up to 30 s. The low cap
/// keeps reconnection quick once the access point returns after an outage
/// (for example when the router boots more slowly than the device).
pub const RECONNECT_BACKOFF: BackoffPolicy =
    BackoffPolicy::new(Duration::from_secs(2), Duration::from_secs(30));

/// Retry delays that double after each consecutive failure, up to a cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffPolicy {
    initial: Duration,
    max: Duration,
}

impl BackoffPolicy {
    /// Creates a policy whose first retry waits `initial` and no retry waits
    /// longer than `max`.
    pub const fn new(initial: Duration, max: Duration) -> Self {
        Self { initial, max }
    }

    /// Delay before the next attempt after `failures` consecutive failures:
    /// zero with no failures, otherwise `initial * 2^(failures - 1)` capped at
    /// `max`. Never overflows.
    pub fn delay(&self, failures: u32) -> Duration {
        if failures == 0 {
            return Duration::ZERO;
        }
        let first = self.initial.min(self.max);
        if first.is_zero() {
            return Duration::ZERO;
        }
        let doublings = failures - 1;
        1u32.checked_shl(doublings)
            .and_then(|factor| first.checked_mul(factor))
            .map_or(self.max, |delay| delay.min(self.max))
    }
}

/// Tracks consecutive failures of one operation against a [`BackoffPolicy`].
#[derive(Debug, Clone)]
pub struct Backoff {
    policy: BackoffPolicy,
    failures: u32,
}

impl Backoff {
    /// Starts with no recorded failures.
    pub const fn new(policy: BackoffPolicy) -> Self {
        Self::with_failures(policy, 0)
    }

    /// Starts with `failures` consecutive failures already recorded.
    pub const fn with_failures(policy: BackoffPolicy, failures: u32) -> Self {
        Self { policy, failures }
    }

    /// Number of consecutive failures since the last success.
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// Delay to wait before the next attempt.
    pub fn current_delay(&self) -> Duration {
        self.policy.delay(self.failures)
    }

    /// Records a failure and returns the delay before the next attempt.
    pub fn record_failure(&mut self) -> Duration {
        self.failures = self.failures.saturating_add(1);
        self.current_delay()
    }

    /// Records a success; the next failure starts again from the initial delay.
    pub fn record_success(&mut self) {
        self.failures = 0;
    }
}
