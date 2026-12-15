//! Host tests for the network retry backoff calculation.

use std::time::Duration;

use weather_stick::network::backoff::{Backoff, BackoffPolicy, RECONNECT_BACKOFF};

const POLICY: BackoffPolicy = BackoffPolicy::new(Duration::from_secs(2), Duration::from_secs(60));

#[test]
fn no_delay_before_any_failure() {
    assert_eq!(POLICY.delay(0), Duration::ZERO);
}

#[test]
fn delay_doubles_with_each_consecutive_failure() {
    let delays: Vec<u64> = (1..=5).map(|n| POLICY.delay(n).as_secs()).collect();
    assert_eq!(delays, [2, 4, 8, 16, 32]);
}

#[test]
fn delay_is_capped_at_maximum() {
    assert_eq!(POLICY.delay(6), Duration::from_secs(60));
    assert_eq!(POLICY.delay(7), Duration::from_secs(60));
}

#[test]
fn delay_saturates_instead_of_overflowing() {
    assert_eq!(POLICY.delay(64), Duration::from_secs(60));
    assert_eq!(POLICY.delay(u32::MAX), Duration::from_secs(60));

    let huge = BackoffPolicy::new(Duration::MAX, Duration::MAX);
    assert_eq!(huge.delay(u32::MAX), Duration::MAX);
}

#[test]
fn initial_delay_above_maximum_is_clamped() {
    let policy = BackoffPolicy::new(Duration::from_secs(90), Duration::from_secs(60));
    assert_eq!(policy.delay(1), Duration::from_secs(60));
}

#[test]
fn sub_second_delays_keep_precision() {
    let policy = BackoffPolicy::new(Duration::from_millis(250), Duration::from_secs(1));
    assert_eq!(policy.delay(1), Duration::from_millis(250));
    assert_eq!(policy.delay(2), Duration::from_millis(500));
    assert_eq!(policy.delay(3), Duration::from_secs(1));
}

#[test]
fn tracker_grows_delay_on_consecutive_failures() {
    let mut backoff = Backoff::new(POLICY);
    assert_eq!(backoff.failures(), 0);
    assert_eq!(backoff.current_delay(), Duration::ZERO);

    assert_eq!(backoff.record_failure(), Duration::from_secs(2));
    assert_eq!(backoff.record_failure(), Duration::from_secs(4));
    assert_eq!(backoff.record_failure(), Duration::from_secs(8));
    assert_eq!(backoff.failures(), 3);
    assert_eq!(backoff.current_delay(), Duration::from_secs(8));
}

#[test]
fn tracker_stays_at_cap() {
    let mut backoff = Backoff::new(POLICY);
    let last = (0..100).map(|_| backoff.record_failure()).last();
    assert_eq!(last, Some(Duration::from_secs(60)));
}

#[test]
fn tracker_resets_after_success() {
    let mut backoff = Backoff::new(POLICY);
    backoff.record_failure();
    backoff.record_failure();

    backoff.record_success();

    assert_eq!(backoff.failures(), 0);
    assert_eq!(backoff.current_delay(), Duration::ZERO);
    assert_eq!(backoff.record_failure(), Duration::from_secs(2));
}

#[test]
fn failure_count_saturates() {
    let mut backoff = Backoff::new(POLICY);
    for _ in 0..3 {
        backoff.record_failure();
    }
    // Simulate a very long outage without looping u32::MAX times.
    let mut long = Backoff::with_failures(POLICY, u32::MAX);
    assert_eq!(long.record_failure(), Duration::from_secs(60));
    assert_eq!(long.failures(), u32::MAX);
}

#[test]
fn wifi_reconnect_starts_at_two_seconds_and_caps_at_thirty() {
    let delays: Vec<u64> = (1..=7)
        .map(|n| RECONNECT_BACKOFF.delay(n).as_secs())
        .collect();
    assert_eq!(delays, [2, 4, 8, 16, 30, 30, 30]);
    assert_eq!(RECONNECT_BACKOFF.delay(u32::MAX), Duration::from_secs(30));
}
