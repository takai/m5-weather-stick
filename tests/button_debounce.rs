//! Host tests for button debouncing and press classification.

use std::time::Duration;

use weather_stick::board::button::{
    ButtonEvent, Debouncer, DEBOUNCE_INTERVAL, LONG_PRESS_DURATION,
};

const POLL: Duration = Duration::from_millis(5);

/// Feeds `level` every [`POLL`] from `start` for `duration` and collects
/// the events. Returns the events and the time after the last sample.
fn hold(
    debouncer: &mut Debouncer,
    level: bool,
    start: Duration,
    duration: Duration,
) -> (Vec<ButtonEvent>, Duration) {
    let mut events = Vec::new();
    let mut now = start;
    while now < start + duration {
        events.extend(debouncer.update(level, now));
        now += POLL;
    }
    (events, now)
}

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn idle_button_produces_no_events() {
    let mut debouncer = Debouncer::new();
    let (events, _) = hold(&mut debouncer, false, ms(0), ms(5_000));
    assert!(events.is_empty());
}

#[test]
fn short_press_produces_one_event_on_release() {
    let mut debouncer = Debouncer::new();
    let (pressed, now) = hold(&mut debouncer, true, ms(0), ms(100));
    assert!(pressed.is_empty(), "no event while held: {pressed:?}");
    let (released, _) = hold(&mut debouncer, false, now, ms(100));
    assert_eq!(released, vec![ButtonEvent::ShortPress]);
}

#[test]
fn contact_bounce_produces_exactly_one_event() {
    let mut debouncer = Debouncer::new();
    let mut events = Vec::new();
    let mut now = ms(0);
    // Bounce on press, hold, bounce on release, settle.
    for level in [true, false, true, false, true] {
        events.extend(debouncer.update(level, now));
        now += ms(1);
    }
    let (held, now) = hold(&mut debouncer, true, now, ms(100));
    events.extend(held);
    let mut now = now;
    for level in [false, true, false, true, false] {
        events.extend(debouncer.update(level, now));
        now += ms(1);
    }
    let (settled, _) = hold(&mut debouncer, false, now, ms(100));
    events.extend(settled);
    assert_eq!(events, vec![ButtonEvent::ShortPress]);
}

#[test]
fn glitch_shorter_than_debounce_interval_is_ignored() {
    let mut debouncer = Debouncer::new();
    let glitch = DEBOUNCE_INTERVAL - ms(1);
    let mut events: Vec<_> = debouncer.update(true, ms(0)).into_iter().collect();
    events.extend(debouncer.update(true, glitch));
    let (rest, _) = hold(&mut debouncer, false, glitch + ms(1), ms(200));
    events.extend(rest);
    assert!(events.is_empty(), "{events:?}");
}

#[test]
fn long_press_fires_once_while_held_and_nothing_on_release() {
    let mut debouncer = Debouncer::new();
    let (held, now) = hold(
        &mut debouncer,
        true,
        ms(0),
        DEBOUNCE_INTERVAL + LONG_PRESS_DURATION + ms(2_000),
    );
    assert_eq!(held, vec![ButtonEvent::LongPress]);
    let (released, _) = hold(&mut debouncer, false, now, ms(100));
    assert!(released.is_empty(), "{released:?}");
}

#[test]
fn long_press_is_measured_from_the_debounced_press() {
    let mut debouncer = Debouncer::new();
    let (held, now) = hold(
        &mut debouncer,
        true,
        ms(0),
        DEBOUNCE_INTERVAL + LONG_PRESS_DURATION - ms(10),
    );
    assert!(held.is_empty(), "{held:?}");
    let (released, _) = hold(&mut debouncer, false, now, ms(100));
    assert_eq!(released, vec![ButtonEvent::ShortPress]);
}

#[test]
fn consecutive_presses_each_produce_one_event() {
    let mut debouncer = Debouncer::new();
    let mut events = Vec::new();
    let mut now = ms(0);
    for _ in 0..3 {
        let (pressed, after_press) = hold(&mut debouncer, true, now, ms(80));
        let (released, after_release) = hold(&mut debouncer, false, after_press, ms(80));
        events.extend(pressed);
        events.extend(released);
        now = after_release;
    }
    assert_eq!(events, vec![ButtonEvent::ShortPress; 3]);
}

#[test]
fn button_held_at_boot_produces_no_event() {
    let mut debouncer = Debouncer::new_with_level(true, ms(0));
    let (held, now) = hold(&mut debouncer, true, ms(0), LONG_PRESS_DURATION + ms(500));
    let (released, _) = hold(&mut debouncer, false, now, ms(100));
    assert!(held.is_empty(), "{held:?}");
    assert!(released.is_empty(), "{released:?}");
}

#[test]
fn time_going_backwards_does_not_panic() {
    let mut debouncer = Debouncer::new();
    debouncer.update(true, ms(100));
    debouncer.update(true, ms(50));
    debouncer.update(false, ms(0));
}
