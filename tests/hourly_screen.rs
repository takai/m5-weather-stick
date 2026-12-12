//! Host tests for the hourly forecast screen, rendered to an in-memory
//! framebuffer.

mod common;

use common::{
    assert_drawn_within, assert_regions_filled, assert_regions_on_screen_and_disjoint, Framebuffer,
};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::hourly::{draw_hourly, layout};
use weather_stick::weather::model::{
    Celsius, Date, HourlyForecast, LocalDateTime, Probability, WeatherCondition,
};

fn hour(
    day: u8,
    hour: u8,
    condition: WeatherCondition,
    temperature: f32,
    pop: u8,
) -> HourlyForecast {
    HourlyForecast::new(
        LocalDateTime::new(Date::new(2026, 12, day).unwrap(), hour, 0).unwrap(),
        condition,
        Celsius::new(temperature).unwrap(),
        Probability::new(pop).unwrap(),
    )
}

/// `count` consecutive hours starting at 2026-12-13 20:00, cycling through
/// every condition.
fn hours(count: usize) -> Vec<HourlyForecast> {
    (0..count)
        .map(|i| {
            let at = 20 + i;
            hour(
                13 + (at / 24) as u8,
                (at % 24) as u8,
                WeatherCondition::ALL[i % WeatherCondition::ALL.len()],
                5.0 - i as f32,
                (i * 10 % 101) as u8,
            )
        })
        .collect()
}

fn render(hours: &[HourlyForecast]) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_hourly(&mut fb, hours).unwrap();
    fb
}

/// Regions of the first `columns` columns.
fn regions(columns: usize) -> Vec<(String, Rectangle)> {
    (0..columns)
        .flat_map(|i| {
            [
                (format!("time {i}"), layout::time(i)),
                (format!("icon {i}"), layout::icon(i)),
                (format!("temperature {i}"), layout::temperature(i)),
                (format!("precipitation {i}"), layout::precipitation(i)),
            ]
        })
        .collect()
}

fn assert_fits(fb: &Framebuffer, shown: usize, case: &str) {
    assert_drawn_within(fb, &regions(shown), case);
    assert_regions_filled(fb, &regions(shown), case);
}

#[test]
fn layout_regions_are_on_screen_and_disjoint() {
    assert_regions_on_screen_and_disjoint(&regions(layout::COLUMNS));
}

#[test]
fn regions_lie_inside_their_column() {
    for i in 0..layout::COLUMNS {
        let column = layout::column(i);
        for area in [
            layout::time(i),
            layout::icon(i),
            layout::temperature(i),
            layout::precipitation(i),
        ] {
            assert_eq!(column.intersection(&area), area, "column {i}: {area:?}");
        }
    }
}

#[test]
fn shows_six_hours() {
    assert_eq!(layout::COLUMNS, 6);
}

#[test]
fn renders_full_forecast_within_regions() {
    let fb = render(&hours(24));
    assert_fits(&fb, layout::COLUMNS, "24 hours");
}

#[test]
fn short_forecasts_leave_remaining_columns_empty() {
    for count in 0..layout::COLUMNS {
        let fb = render(&hours(count));
        assert_fits(&fb, count, &format!("{count} hours"));
    }
}

#[test]
fn every_condition_has_an_icon_that_fits() {
    for condition in WeatherCondition::ALL {
        let hours: Vec<HourlyForecast> = (0..layout::COLUMNS)
            .map(|i| hour(13, i as u8, condition, 10.0, 20))
            .collect();
        let fb = render(&hours);
        assert_fits(&fb, layout::COLUMNS, &format!("{condition:?}"));
    }
}

#[test]
fn conditions_render_distinct_icons() {
    let icons: Vec<Vec<Rgb565>> = WeatherCondition::ALL
        .iter()
        .map(|&c| render(&[hour(13, 9, c, 10.0, 20)]).area_pixels(&layout::icon(0)))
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
    let hours = [
        hour(13, 0, WeatherCondition::Thunderstorm, -1.0e9, 100),
        hour(13, 10, WeatherCondition::Snow, 1.0e9, 0),
        hour(13, 12, WeatherCondition::PartlyCloudy, -100.0, 100),
        hour(13, 18, WeatherCondition::Rain, 100.0, 100),
        hour(13, 22, WeatherCondition::Drizzle, -88.8, 100),
        hour(13, 23, WeatherCondition::Fog, 59.9, 100),
    ];
    assert_fits(&render(&hours), layout::COLUMNS, "extreme");
}

#[test]
fn different_values_render_differently() {
    let a = render(&[hour(13, 9, WeatherCondition::Clear, 21.0, 10)]);
    let b = render(&[hour(13, 10, WeatherCondition::Clear, 22.0, 20)]);
    for area in [
        layout::time(0),
        layout::temperature(0),
        layout::precipitation(0),
    ] {
        assert_ne!(
            a.area_pixels(&area),
            b.area_pixels(&area),
            "value change not visible in {area:?}"
        );
    }
}

#[test]
fn temperatures_round_to_nearest_degree() {
    let a = render(&[hour(13, 9, WeatherCondition::Clear, -0.4, 10)]);
    let b = render(&[hour(13, 9, WeatherCondition::Clear, 0.0, 10)]);
    assert_eq!(
        a.area_pixels(&layout::temperature(0)),
        b.area_pixels(&layout::temperature(0))
    );
}

#[test]
fn wider_values_take_more_width() {
    let narrow = render(&[hour(13, 9, WeatherCondition::Clear, 5.0, 0)]);
    let wide = render(&[hour(13, 9, WeatherCondition::Clear, -15.0, 100)]);
    for area in [layout::temperature(0), layout::precipitation(0)] {
        assert!(
            wide.ink_bounds(&area).size.width > narrow.ink_bounds(&area).size.width,
            "value in {area:?} did not grow"
        );
    }
}
