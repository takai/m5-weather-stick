//! Host tests for display power: active hours, brightness mapping and
//! cycling, and temporary wake during inactive hours.

use weather_stick::app::display_power::{
    backlight_brightness, display_mode, DisplayMode, DisplayPower, PressOutcome, DIMMED_PERCENT,
    WAKE_DURATION_SECONDS,
};
use weather_stick::app::Uptime;
use weather_stick::board::backlight;
use weather_stick::config::{ActiveHours, Brightness};

fn level(level: u8) -> Brightness {
    Brightness::new(level).unwrap()
}

fn hours(start: u8, end: u8) -> ActiveHours {
    ActiveHours::new(start, end).unwrap()
}

fn up(seconds: u64) -> Uptime {
    Uptime::from_seconds(seconds)
}

// --- ActiveHours::contains ---

#[test]
fn daytime_range_contains_hours_from_start_up_to_end() {
    let active = hours(7, 22);
    assert!(!active.contains(6));
    assert!(active.contains(7));
    assert!(active.contains(12));
    assert!(active.contains(21));
    assert!(!active.contains(22));
    assert!(!active.contains(23));
    assert!(!active.contains(0));
}

#[test]
fn range_across_midnight_wraps() {
    // Active 22:00-07:00, i.e. inactive 07:00-22:00.
    let active = hours(22, 7);
    assert!(active.contains(22));
    assert!(active.contains(23));
    assert!(active.contains(0));
    assert!(active.contains(6));
    assert!(!active.contains(7));
    assert!(!active.contains(12));
    assert!(!active.contains(21));
}

#[test]
fn equal_bounds_are_always_active() {
    for start in [0, 7, 23] {
        let active = hours(start, start);
        assert!((0..24).all(|hour| active.contains(hour)));
    }
}

#[test]
fn hours_out_of_range_are_never_active() {
    assert!(!hours(0, 0).contains(24));
    assert!(!hours(22, 7).contains(30));
}

// --- Brightness::next ---

#[test]
fn brightness_cycles_up_and_wraps_to_minimum() {
    let levels: Vec<u8> = std::iter::successors(Some(level(1)), |b| Some(b.next()))
        .take(6)
        .map(Brightness::level)
        .collect();
    assert_eq!(levels, [1, 2, 3, 4, 5, 1]);
}

// --- backlight_brightness ---

#[test]
fn brightness_levels_map_to_increasing_nonzero_percentages() {
    let percents: Vec<u8> = (Brightness::MIN..=Brightness::MAX)
        .map(|l| backlight_brightness(DisplayMode::On(level(l))).percent())
        .collect();
    assert_eq!(percents.first(), Some(&10));
    assert_eq!(percents.last(), Some(&100));
    for pair in percents.windows(2) {
        assert!(pair[0] < pair[1], "{percents:?}");
    }
}

#[test]
fn dimmed_is_below_the_dimmest_level_and_not_off() {
    let dimmed = backlight_brightness(DisplayMode::Dimmed);
    assert_eq!(dimmed.percent(), DIMMED_PERCENT);
    assert!(!dimmed.is_off());
    assert!(dimmed < backlight_brightness(DisplayMode::On(level(Brightness::MIN))));
}

#[test]
fn off_turns_the_backlight_off() {
    assert_eq!(
        backlight_brightness(DisplayMode::Off),
        backlight::Brightness::OFF
    );
}

// --- display_mode ---

#[test]
fn inside_active_hours_is_on_at_configured_brightness() {
    assert_eq!(
        display_mode(Some(12), level(3), hours(7, 22), false),
        DisplayMode::On(level(3))
    );
}

#[test]
fn outside_active_hours_is_off() {
    assert_eq!(
        display_mode(Some(23), level(3), hours(7, 22), false),
        DisplayMode::Off
    );
    assert_eq!(
        display_mode(Some(6), level(3), hours(7, 22), false),
        DisplayMode::Off
    );
}

#[test]
fn outside_active_hours_while_woken_is_dimmed() {
    assert_eq!(
        display_mode(Some(23), level(3), hours(7, 22), true),
        DisplayMode::Dimmed
    );
}

#[test]
fn woken_inside_active_hours_stays_at_configured_brightness() {
    assert_eq!(
        display_mode(Some(12), level(4), hours(7, 22), true),
        DisplayMode::On(level(4))
    );
}

#[test]
fn range_across_midnight_decides_mode() {
    let active = hours(22, 7);
    assert_eq!(
        display_mode(Some(2), level(2), active, false),
        DisplayMode::On(level(2))
    );
    assert_eq!(
        display_mode(Some(15), level(2), active, false),
        DisplayMode::Off
    );
}

#[test]
fn unsynced_clock_keeps_display_on() {
    assert_eq!(
        display_mode(None, level(5), hours(7, 22), false),
        DisplayMode::On(level(5))
    );
}

// --- DisplayPower ---

#[test]
fn controller_reports_mode_from_settings() {
    let power = DisplayPower::new(level(3), hours(7, 22));
    assert_eq!(power.brightness(), level(3));
    assert_eq!(power.mode(Some(12), up(0)), DisplayMode::On(level(3)));
    assert_eq!(power.mode(Some(23), up(0)), DisplayMode::Off);
    assert_eq!(power.mode(None, up(0)), DisplayMode::On(level(3)));
}

#[test]
fn press_while_on_is_handled_normally() {
    let mut power = DisplayPower::new(level(3), hours(7, 22));
    assert_eq!(power.press(Some(12), up(10)), PressOutcome::Handle);
    // No wake period was started.
    assert_eq!(power.mode(Some(23), up(11)), DisplayMode::Off);
}

#[test]
fn press_while_off_only_wakes_the_display_temporarily() {
    let mut power = DisplayPower::new(level(3), hours(7, 22));
    assert_eq!(power.press(Some(23), up(100)), PressOutcome::Woke);
    assert_eq!(power.mode(Some(23), up(100)), DisplayMode::Dimmed);
    assert_eq!(
        power.mode(Some(23), up(100 + WAKE_DURATION_SECONDS - 1)),
        DisplayMode::Dimmed
    );
    assert_eq!(
        power.mode(Some(23), up(100 + WAKE_DURATION_SECONDS)),
        DisplayMode::Off
    );
}

#[test]
fn press_while_woken_is_handled_and_extends_the_wake() {
    let mut power = DisplayPower::new(level(3), hours(7, 22));
    power.press(Some(23), up(100));
    assert_eq!(power.press(Some(23), up(120)), PressOutcome::Handle);
    assert_eq!(
        power.mode(Some(23), up(120 + WAKE_DURATION_SECONDS - 1)),
        DisplayMode::Dimmed
    );
    assert_eq!(
        power.mode(Some(23), up(120 + WAKE_DURATION_SECONDS)),
        DisplayMode::Off
    );
}

#[test]
fn wake_does_not_outlast_its_period_into_the_next_inactive_hours() {
    let mut power = DisplayPower::new(level(3), hours(7, 22));
    power.press(Some(6), up(0));
    // Active hours begin while woken; the wake expires during them.
    assert_eq!(power.mode(Some(7), up(10)), DisplayMode::On(level(3)));
    assert_eq!(power.mode(Some(22), up(3600)), DisplayMode::Off);
}

#[test]
fn cycle_brightness_advances_and_returns_the_new_level() {
    let mut power = DisplayPower::new(level(5), hours(7, 22));
    assert_eq!(power.cycle_brightness(), level(1));
    assert_eq!(power.brightness(), level(1));
    assert_eq!(power.mode(Some(12), up(0)), DisplayMode::On(level(1)));
    assert_eq!(power.cycle_brightness(), level(2));
}

#[test]
fn default_settings_are_always_on_at_full_brightness() {
    let power = DisplayPower::default();
    for hour in 0..24 {
        assert_eq!(
            power.mode(Some(hour), up(0)),
            DisplayMode::On(level(Brightness::MAX))
        );
    }
}
