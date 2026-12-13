//! Host tests for the weekly forecast screen, rendered to an in-memory
//! framebuffer.

mod common;

use common::{
    assert_drawn_within, assert_regions_filled, assert_regions_on_screen_and_disjoint, Framebuffer,
};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::weekly::{draw_weekly, layout};
use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, Probability, WeatherCondition, WeeklyForecast,
};

fn day(day: u8, condition: WeatherCondition, high: f32, low: f32) -> DailyForecast {
    DailyForecast::new(
        Date::new(2026, 12, day).unwrap(),
        condition,
        Celsius::new(high).unwrap(),
        Celsius::new(low).unwrap(),
        Probability::new(40).unwrap(),
    )
    .unwrap()
}

/// `count` consecutive days starting on 2026-12-13, cycling through every
/// condition.
fn week(count: usize) -> WeeklyForecast {
    WeeklyForecast::new(
        (0..count)
            .map(|i| {
                day(
                    13 + i as u8,
                    WeatherCondition::ALL[i % WeatherCondition::ALL.len()],
                    10.0 + i as f32,
                    2.0 - i as f32,
                )
            })
            .collect(),
    )
    .unwrap()
}

fn render(forecast: &WeeklyForecast) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_weekly(&mut fb, forecast).unwrap();
    fb
}

/// Renders a one-day forecast for 2026-12-`date` with a clear sky.
fn render_one(date: u8, high: f32, low: f32) -> Framebuffer {
    render(&WeeklyForecast::new(vec![day(date, WeatherCondition::Clear, high, low)]).unwrap())
}

/// Regions of the first `columns` columns.
fn regions(columns: usize) -> Vec<(String, Rectangle)> {
    (0..columns)
        .flat_map(|i| {
            [
                (format!("weekday {i}"), layout::weekday(i)),
                (format!("icon {i}"), layout::icon(i)),
                (format!("high {i}"), layout::high(i)),
                (format!("low {i}"), layout::low(i)),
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
            layout::weekday(i),
            layout::icon(i),
            layout::high(i),
            layout::low(i),
        ] {
            assert_eq!(column.intersection(&area), area, "column {i}: {area:?}");
        }
    }
}

#[test]
fn shows_a_full_week() {
    assert_eq!(layout::COLUMNS, 7);
}

#[test]
fn renders_full_week_within_regions() {
    assert_fits(&render(&week(7)), 7, "7 days");
}

#[test]
fn extra_days_are_not_drawn() {
    assert_fits(&render(&week(10)), layout::COLUMNS, "10 days");
}

#[test]
fn short_forecasts_leave_remaining_columns_empty() {
    for count in 0..layout::COLUMNS {
        assert_fits(&render(&week(count)), count, &format!("{count} days"));
    }
}

#[test]
fn every_condition_has_an_icon_that_fits() {
    for condition in WeatherCondition::ALL {
        let forecast =
            WeeklyForecast::new((0..7).map(|i| day(13 + i, condition, 20.0, 10.0)).collect())
                .unwrap();
        assert_fits(&render(&forecast), 7, &format!("{condition:?}"));
    }
}

#[test]
fn conditions_render_distinct_icons() {
    let icons: Vec<Vec<Rgb565>> = WeatherCondition::ALL
        .iter()
        .map(|&c| {
            let forecast = WeeklyForecast::new(vec![day(13, c, 20.0, 10.0)]).unwrap();
            render(&forecast).area_pixels(&layout::icon(0))
        })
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
fn consecutive_days_have_distinct_weekday_labels() {
    let fb = render(&week(7));
    let labels: Vec<Vec<Rgb565>> = (0..7)
        .map(|i| fb.area_pixels(&layout::weekday(i)))
        .collect();
    for (i, a) in labels.iter().enumerate() {
        for (j, b) in labels.iter().enumerate().skip(i + 1) {
            assert_ne!(a, b, "days {i} and {j} share a weekday label");
        }
    }
}

#[test]
fn same_weekday_renders_the_same_label() {
    let a = render_one(13, 5.0, 1.0);
    let b = render_one(20, 5.0, 1.0);
    assert_eq!(
        a.area_pixels(&layout::weekday(0)),
        b.area_pixels(&layout::weekday(0))
    );
}

#[test]
fn extreme_values_fit_on_screen() {
    let forecast = WeeklyForecast::new(vec![
        day(13, WeatherCondition::Thunderstorm, 1.0e9, -1.0e9),
        day(14, WeatherCondition::Snow, -100.0, -120.0),
        day(15, WeatherCondition::Rain, 100.0, 99.5),
        day(16, WeatherCondition::PartlyCloudy, -88.8, -89.9),
        day(17, WeatherCondition::Drizzle, 59.9, -15.0),
        day(18, WeatherCondition::Fog, -10.0, -10.0),
        day(19, WeatherCondition::Unknown, 0.0, 0.0),
    ])
    .unwrap();
    assert_fits(&render(&forecast), 7, "extreme");
}

#[test]
fn different_values_render_differently() {
    let a = render_one(13, 21.0, 3.0);
    let b = render_one(13, 22.0, 4.0);
    for area in [layout::high(0), layout::low(0)] {
        assert_ne!(
            a.area_pixels(&area),
            b.area_pixels(&area),
            "value change not visible in {area:?}"
        );
    }
}

#[test]
fn wider_values_take_more_width() {
    let narrow = render_one(13, 5.0, 1.0);
    let wide = render_one(13, 35.0, -15.0);
    for area in [layout::high(0), layout::low(0)] {
        assert!(
            wide.ink_bounds(&area).size.width > narrow.ink_bounds(&area).size.width,
            "value in {area:?} did not grow"
        );
    }
}
