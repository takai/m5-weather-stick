//! Host tests for backlight brightness to PWM duty mapping.

use weather_stick::board::backlight::Brightness;

const MAX_DUTY: u32 = 8191; // 13-bit LEDC resolution

#[test]
fn off_maps_to_zero_duty() {
    assert_eq!(Brightness::OFF.duty(MAX_DUTY), 0);
    assert!(Brightness::OFF.is_off());
}

#[test]
fn full_maps_to_max_duty() {
    assert_eq!(Brightness::FULL.duty(MAX_DUTY), MAX_DUTY);
    assert!(!Brightness::FULL.is_off());
}

#[test]
fn percent_above_100_is_clamped() {
    assert_eq!(Brightness::from_percent(150), Brightness::FULL);
    assert_eq!(Brightness::from_percent(255).percent(), 100);
}

#[test]
fn percent_is_preserved() {
    for percent in 0..=100 {
        assert_eq!(Brightness::from_percent(percent).percent(), percent);
    }
}

#[test]
fn duty_increases_strictly_with_brightness() {
    let duties: Vec<u32> = (0..=100)
        .map(|p| Brightness::from_percent(p).duty(MAX_DUTY))
        .collect();
    for pair in duties.windows(2) {
        assert!(pair[0] < pair[1], "{duties:?}");
    }
}

#[test]
fn lowest_nonzero_brightness_is_still_lit() {
    assert!(Brightness::from_percent(1).duty(MAX_DUTY) > 0);
    assert!(Brightness::from_percent(1).duty(1) > 0);
}

#[test]
fn mapping_is_perceptual_not_linear() {
    // Perceived brightness is roughly quadratic in duty, so half brightness
    // needs well under half the duty.
    let half = Brightness::from_percent(50).duty(MAX_DUTY);
    assert!(half < MAX_DUTY / 3, "half duty = {half}");
}

#[test]
fn zero_max_duty_never_overflows() {
    assert_eq!(Brightness::FULL.duty(0), 0);
    assert_eq!(Brightness::from_percent(1).duty(0), 0);
    assert_eq!(Brightness::FULL.duty(u32::MAX), u32::MAX);
}
