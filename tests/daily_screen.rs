//! Host tests for the daily weather screen, rendered to an in-memory
//! framebuffer.

mod common;

use common::{
    assert_drawn_within, assert_regions_filled, assert_regions_on_screen_and_disjoint, Framebuffer,
};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::daily::{draw_daily, layout};
use weather_stick::display::SCREEN_SIZE;
use weather_stick::weather::model::{Celsius, DailyForecast, Date, Probability, WeatherCondition};

fn forecast(condition: WeatherCondition, high: f32, low: f32, pop: u8) -> DailyForecast {
    DailyForecast::new(
        Date::new(2026, 12, 12).unwrap(),
        condition,
        Celsius::new(high).unwrap(),
        Celsius::new(low).unwrap(),
        Probability::new(pop).unwrap(),
    )
    .unwrap()
}

fn render(forecast: &DailyForecast) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_daily(&mut fb, forecast).unwrap();
    fb
}

fn regions() -> Vec<(String, Rectangle)> {
    [
        ("icon", layout::ICON),
        ("label", layout::LABEL),
        ("high", layout::HIGH),
        ("low", layout::LOW),
        ("precipitation", layout::PRECIPITATION),
    ]
    .into_iter()
    .map(|(name, area)| (name.to_string(), area))
    .collect()
}

/// Asserts the screen invariants that must hold for any forecast.
fn assert_fits(fb: &Framebuffer, case: &str) {
    let regions = regions();
    assert_drawn_within(fb, &regions, case);
    assert_regions_filled(fb, &regions, case);
}

#[test]
fn layout_regions_are_on_screen_and_disjoint() {
    assert_regions_on_screen_and_disjoint(&regions());
}

#[test]
fn screen_targets_landscape_m5sticks3_display() {
    assert_eq!(SCREEN_SIZE, Size::new(240, 135));
}

#[test]
fn renders_typical_forecast_within_regions() {
    let fb = render(&forecast(WeatherCondition::Rain, 12.4, 4.0, 80));
    assert_fits(&fb, "typical");
}

#[test]
fn every_condition_has_an_icon_and_label_that_fit() {
    for condition in WeatherCondition::ALL {
        let fb = render(&forecast(condition, 20.0, 10.0, 30));
        assert_fits(&fb, &format!("{condition:?}"));
    }
}

#[test]
fn conditions_render_distinct_icons() {
    let icons: Vec<Vec<Rgb565>> = WeatherCondition::ALL
        .iter()
        .map(|&c| render(&forecast(c, 20.0, 10.0, 30)).area_pixels(&layout::ICON))
        .collect();
    for (i, a) in icons.iter().enumerate() {
        for (j, b) in icons.iter().enumerate().skip(i + 1) {
            assert_ne!(
                a,
                b,
                "{:?} and {:?} share an icon",
                WeatherCondition::ALL[i],
                WeatherCondition::ALL[j]
            );
        }
    }
}

#[test]
fn extreme_values_fit_on_screen() {
    // (case, high, low, precipitation probability)
    let cases = [
        ("negative", -5.0, -12.0, 0),
        ("three digits", 100.0, 99.5, 100),
        ("negative three digits", -100.0, -120.0, 100),
        ("absurd", 1.0e9, -1.0e9, 100),
    ];
    for (case, high, low, pop) in cases {
        let f = forecast(WeatherCondition::Thunderstorm, high, low, pop);
        assert_fits(&render(&f), case);
    }
}

#[test]
fn wider_values_take_more_width() {
    // Guards against values being silently truncated: more glyphs, more ink.
    let narrow = render(&forecast(WeatherCondition::Clear, 5.0, 1.0, 0));
    let wide = render(&forecast(WeatherCondition::Clear, 100.0, -10.0, 100));
    for area in [layout::HIGH, layout::LOW, layout::PRECIPITATION] {
        assert!(
            wide.ink_bounds(&area).size.width > narrow.ink_bounds(&area).size.width,
            "value in {area:?} did not grow"
        );
    }
}

#[test]
fn temperatures_round_to_nearest_degree() {
    let a = render(&forecast(WeatherCondition::Clear, 12.4, -0.4, 10));
    let b = render(&forecast(WeatherCondition::Clear, 12.0, 0.0, 10));
    for area in [layout::HIGH, layout::LOW] {
        assert_eq!(
            a.area_pixels(&area),
            b.area_pixels(&area),
            "rounding differs in {area:?}"
        );
    }
}

#[test]
fn different_values_render_differently() {
    let a = render(&forecast(WeatherCondition::Clear, 21.0, 3.0, 10));
    let b = render(&forecast(WeatherCondition::Clear, 22.0, 4.0, 20));
    for area in [layout::HIGH, layout::LOW, layout::PRECIPITATION] {
        assert_ne!(
            a.area_pixels(&area),
            b.area_pixels(&area),
            "value change not visible in {area:?}"
        );
    }
}
