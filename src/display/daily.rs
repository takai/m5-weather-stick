//! Daily weather screen: today's condition, high and low temperatures, and
//! precipitation probability, laid out to be read at a glance.
//!
//! ```text
//! +----------------------------------------+
//! |            |  ^  25°                    |
//! |   [icon]   |                            |
//! |            |  v  -3°                    |
//! |            |                            |
//! |   Label    |  o  80%                    |
//! +----------------------------------------+
//! ```

use embedded_graphics::mono_font::iso_8859_1::{FONT_10X20, FONT_7X13_BOLD, FONT_9X15_BOLD};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    Circle, Line, PrimitiveStyle, Rectangle, RoundedRectangle, Triangle,
};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use super::status::{draw_indicator, draw_unavailable, View};
use super::{Magnified, BACKGROUND};
use crate::app::UnavailableReason;
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::{Celsius, DailyForecast, WeatherCondition};

/// Screen regions. Each element is drawn entirely inside its region; regions
/// are disjoint and on screen.
pub mod layout {
    use embedded_graphics::geometry::{Point, Size};
    use embedded_graphics::primitives::Rectangle;

    /// Condition icon.
    pub const ICON: Rectangle = Rectangle::new(Point::new(20, 12), Size::new(64, 64));
    /// Condition name below the icon.
    pub const LABEL: Rectangle = Rectangle::new(Point::new(2, 92), Size::new(102, 13));
    /// High temperature row.
    pub const HIGH: Rectangle = Rectangle::new(Point::new(110, 8), Size::new(128, 30));
    /// Low temperature row.
    pub const LOW: Rectangle = Rectangle::new(Point::new(110, 52), Size::new(128, 30));
    /// Precipitation probability row.
    pub const PRECIPITATION: Rectangle = Rectangle::new(Point::new(110, 96), Size::new(128, 30));
}

/// Magnification applied to the value font (9x15 -> 18x30).
const VALUE_SCALE: u32 = 2;
/// Width of the marker drawn at the left of each value row.
const MARKER_SIZE: u32 = 16;
/// Horizontal offset of the value text within its row.
const VALUE_OFFSET_X: i32 = 22;
/// Displayed numbers are clamped so they never exceed four glyphs ("-999").
const MAX_DISPLAY_MAGNITUDE: f32 = 999.0;

const TEXT: Rgb565 = Rgb565::WHITE;
const HIGH_COLOR: Rgb565 = Rgb565::new(31, 24, 8);
const LOW_COLOR: Rgb565 = Rgb565::new(10, 44, 31);
const PRECIPITATION_COLOR: Rgb565 = Rgb565::new(6, 52, 31);
const SUN: Rgb565 = Rgb565::new(31, 54, 0);
const CLOUD: Rgb565 = Rgb565::new(26, 53, 26);
const STORM_CLOUD: Rgb565 = Rgb565::new(14, 29, 15);
const FOG: Rgb565 = Rgb565::new(20, 41, 20);
const SNOW: Rgb565 = Rgb565::WHITE;

/// Clears `target` and draws today's forecast at `now` with its freshness
/// indicator, or the unavailable screen with `reason` when there is no valid
/// forecast for today.
pub fn draw_daily_screen<D>(
    target: &mut D,
    forecast: Option<&RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let View::Forecast {
        forecast,
        indicator,
    } = View::new(forecast, now)
    else {
        return draw_unavailable(target, reason);
    };
    let Some(today) = forecast.today(now) else {
        return draw_unavailable(target, reason);
    };
    draw_daily(target, today)?;
    match indicator {
        Some(indicator) => draw_indicator(target, indicator),
        None => Ok(()),
    }
}

/// Clears `target` and draws the daily screen for `forecast`, leaving
/// [`super::status::layout::INDICATOR`] free.
pub fn draw_daily<D>(target: &mut D, forecast: &DailyForecast) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;

    draw_icon(target, forecast.condition())?;
    draw_label(target, forecast.condition())?;

    draw_up_marker(target, marker_area(&layout::HIGH), HIGH_COLOR)?;
    draw_value(target, &layout::HIGH, &temperature_text(forecast.high()))?;

    draw_down_marker(target, marker_area(&layout::LOW), LOW_COLOR)?;
    draw_value(target, &layout::LOW, &temperature_text(forecast.low()))?;

    draw_drop_marker(target, marker_area(&layout::PRECIPITATION))?;
    let percent = forecast.precipitation_probability().percent();
    draw_value(target, &layout::PRECIPITATION, &format!("{percent}%"))
}

/// Rounds to the nearest whole degree, e.g. "12°", "-3°".
fn temperature_text(temperature: Celsius) -> String {
    let degrees = temperature
        .value()
        .round()
        .clamp(-MAX_DISPLAY_MAGNITUDE, MAX_DISPLAY_MAGNITUDE) as i32;
    format!("{degrees}°")
}

fn condition_label(condition: WeatherCondition) -> &'static str {
    match condition {
        WeatherCondition::Clear => "Clear",
        WeatherCondition::PartlyCloudy => "Partly cloudy",
        WeatherCondition::Cloudy => "Cloudy",
        WeatherCondition::Fog => "Fog",
        WeatherCondition::Drizzle => "Drizzle",
        WeatherCondition::Rain => "Rain",
        WeatherCondition::Snow => "Snow",
        WeatherCondition::Thunderstorm => "Thunderstorm",
        WeatherCondition::Unknown => "Unknown",
    }
}

fn draw_label<D>(target: &mut D, condition: WeatherCondition) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let style = MonoTextStyle::new(&FONT_7X13_BOLD, TEXT);
    let alignment = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Top)
        .build();
    let anchor = Point::new(layout::LABEL.center().x, layout::LABEL.top_left.y);
    Text::with_text_style(condition_label(condition), anchor, style, alignment).draw(target)?;
    Ok(())
}

/// Draws `text` magnified, left-aligned after the row's marker.
fn draw_value<D>(target: &mut D, row: &Rectangle, text: &str) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let style = MonoTextStyle::new(&FONT_9X15_BOLD, TEXT);
    let origin = (row.top_left + Point::new(VALUE_OFFSET_X, 0)) / VALUE_SCALE as i32;
    let mut magnified = Magnified::<_, VALUE_SCALE>::new(target);
    Text::with_baseline(text, origin, style, Baseline::Top).draw(&mut magnified)?;
    Ok(())
}

/// Square marker area at the left of a row, vertically centered.
fn marker_area(row: &Rectangle) -> Rectangle {
    let y = row.top_left.y + (row.size.height - MARKER_SIZE) as i32 / 2;
    Rectangle::new(Point::new(row.top_left.x, y), Size::new_equal(MARKER_SIZE))
}

fn draw_up_marker<D>(target: &mut D, area: Rectangle, color: Rgb565) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let bottom = area.bottom_right().unwrap_or(area.top_left);
    Triangle::new(
        Point::new(area.center().x, area.top_left.y + 1),
        Point::new(area.top_left.x, bottom.y - 1),
        Point::new(bottom.x, bottom.y - 1),
    )
    .into_styled(PrimitiveStyle::with_fill(color))
    .draw(target)
}

fn draw_down_marker<D>(target: &mut D, area: Rectangle, color: Rgb565) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let bottom = area.bottom_right().unwrap_or(area.top_left);
    Triangle::new(
        Point::new(area.top_left.x, area.top_left.y + 1),
        Point::new(bottom.x, area.top_left.y + 1),
        Point::new(area.center().x, bottom.y - 1),
    )
    .into_styled(PrimitiveStyle::with_fill(color))
    .draw(target)
}

/// Raindrop: a circle with a point on top.
fn draw_drop_marker<D>(target: &mut D, area: Rectangle) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let fill = PrimitiveStyle::with_fill(PRECIPITATION_COLOR);
    let center_x = area.center().x;
    let top = area.top_left.y;
    Circle::with_center(Point::new(center_x, top + 10), 11)
        .into_styled(fill)
        .draw(target)?;
    Triangle::new(
        Point::new(center_x, top),
        Point::new(center_x - 5, top + 9),
        Point::new(center_x + 5, top + 9),
    )
    .into_styled(fill)
    .draw(target)
}

fn draw_icon<D>(target: &mut D, condition: WeatherCondition) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let o = layout::ICON.top_left;
    match condition {
        WeatherCondition::Clear => sun(target, o + Point::new(32, 32), 14, 4, 12),
        WeatherCondition::PartlyCloudy => {
            sun(target, o + Point::new(22, 22), 10, 3, 8)?;
            cloud(target, o + Point::new(4, 8), CLOUD)
        }
        WeatherCondition::Cloudy => cloud(target, o, CLOUD),
        WeatherCondition::Fog => {
            let style = PrimitiveStyle::with_stroke(FOG, 4);
            for (y, x0, x1) in [(20, 8, 50), (32, 14, 56), (44, 8, 50)] {
                Line::new(o + Point::new(x0, y), o + Point::new(x1, y))
                    .into_styled(style)
                    .draw(target)?;
            }
            Ok(())
        }
        WeatherCondition::Drizzle => {
            cloud(target, o + Point::new(0, -8), CLOUD)?;
            let fill = PrimitiveStyle::with_fill(PRECIPITATION_COLOR);
            for (x, y) in [(20, 48), (32, 54), (44, 48), (26, 58), (38, 58)] {
                Circle::with_center(o + Point::new(x, y), 4)
                    .into_styled(fill)
                    .draw(target)?;
            }
            Ok(())
        }
        WeatherCondition::Rain => {
            cloud(target, o + Point::new(0, -8), CLOUD)?;
            slanted_lines(target, o, PRECIPITATION_COLOR)
        }
        WeatherCondition::Snow => {
            cloud(target, o + Point::new(0, -8), CLOUD)?;
            let style = PrimitiveStyle::with_stroke(SNOW, 2);
            for center in [Point::new(20, 50), Point::new(44, 50), Point::new(32, 57)] {
                let c = o + center;
                for d in [
                    Point::new(4, 0),
                    Point::new(0, 4),
                    Point::new(3, 3),
                    Point::new(3, -3),
                ] {
                    Line::new(c - d, c + d).into_styled(style).draw(target)?;
                }
            }
            Ok(())
        }
        WeatherCondition::Thunderstorm => {
            cloud(target, o + Point::new(0, -8), STORM_CLOUD)?;
            let fill = PrimitiveStyle::with_fill(SUN);
            Triangle::new(
                o + Point::new(36, 38),
                o + Point::new(24, 52),
                o + Point::new(34, 52),
            )
            .into_styled(fill)
            .draw(target)?;
            Triangle::new(
                o + Point::new(34, 48),
                o + Point::new(40, 48),
                o + Point::new(28, 63),
            )
            .into_styled(fill)
            .draw(target)
        }
        WeatherCondition::Unknown => {
            let style = MonoTextStyle::new(&FONT_10X20, CLOUD);
            let alignment = TextStyleBuilder::new()
                .alignment(Alignment::Center)
                .baseline(Baseline::Middle)
                .build();
            let mut magnified = Magnified::<_, 2>::new(target);
            Text::with_text_style("?", layout::ICON.center() / 2, style, alignment)
                .draw(&mut magnified)?;
            Ok(())
        }
    }
}

/// Filled sun with eight rays from `ray_gap` to `ray_gap + ray_length`
/// beyond its edge.
fn sun<D>(
    target: &mut D,
    center: Point,
    radius: u32,
    ray_gap: u32,
    ray_length: u32,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    Circle::with_center(center, radius * 2 + 1)
        .into_styled(PrimitiveStyle::with_fill(SUN))
        .draw(target)?;
    let inner = (radius + ray_gap) as f32;
    let outer = inner + ray_length as f32;
    let style = PrimitiveStyle::with_stroke(SUN, 2);
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        let (sin, cos) = angle.sin_cos();
        let at = |r: f32| center + Point::new((cos * r).round() as i32, (sin * r).round() as i32);
        Line::new(at(inner), at(outer))
            .into_styled(style)
            .draw(target)?;
    }
    Ok(())
}

/// Cloud spanning roughly x 11..54, y 14..48 relative to `origin`.
pub(super) fn cloud<D>(target: &mut D, origin: Point, color: Rgb565) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let fill = PrimitiveStyle::with_fill(color);
    Circle::with_center(origin + Point::new(22, 36), 22)
        .into_styled(fill)
        .draw(target)?;
    Circle::with_center(origin + Point::new(34, 28), 28)
        .into_styled(fill)
        .draw(target)?;
    Circle::with_center(origin + Point::new(44, 36), 20)
        .into_styled(fill)
        .draw(target)?;
    RoundedRectangle::with_equal_corners(
        Rectangle::new(origin + Point::new(12, 34), Size::new(42, 14)),
        Size::new_equal(6),
    )
    .into_styled(fill)
    .draw(target)
}

/// Rain streaks below a raised cloud.
fn slanted_lines<D>(target: &mut D, origin: Point, color: Rgb565) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let style = PrimitiveStyle::with_stroke(color, 3);
    for x in [20, 32, 44] {
        Line::new(origin + Point::new(x, 44), origin + Point::new(x - 6, 60))
            .into_styled(style)
            .draw(target)?;
    }
    Ok(())
}
