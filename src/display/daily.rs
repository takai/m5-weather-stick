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

use embedded_graphics::mono_font::iso_8859_1::{FONT_7X13_BOLD, FONT_9X15_BOLD};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle, Triangle};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use super::{
    icon, status, temperature_text, Magnified, BACKGROUND, HIGH_COLOR, LOW_COLOR,
    PRECIPITATION_COLOR, TEXT,
};
use crate::app::UnavailableReason;
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::{DailyForecast, WeatherCondition};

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
    status::draw_forecast_screen(
        target,
        forecast,
        now,
        reason,
        |forecast| forecast.today(now),
        draw_daily,
    )
}

/// Clears `target` and draws the daily screen for `forecast`, leaving
/// [`status::layout::INDICATOR`] free.
pub fn draw_daily<D>(target: &mut D, forecast: &DailyForecast) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;

    icon::draw(target, forecast.condition(), layout::ICON.top_left)?;
    draw_label(target, forecast.condition())?;

    draw_up_marker(target, marker_area(&layout::HIGH), HIGH_COLOR)?;
    draw_value(
        target,
        &layout::HIGH,
        &temperature_text(forecast.high(), MAX_DISPLAY_MAGNITUDE),
    )?;

    draw_down_marker(target, marker_area(&layout::LOW), LOW_COLOR)?;
    draw_value(
        target,
        &layout::LOW,
        &temperature_text(forecast.low(), MAX_DISPLAY_MAGNITUDE),
    )?;

    draw_drop_marker(target, marker_area(&layout::PRECIPITATION))?;
    let percent = forecast.precipitation_probability().percent();
    draw_value(target, &layout::PRECIPITATION, &format!("{percent}%"))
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
