//! Weekly forecast screen: the coming [`layout::COLUMNS`] days side by side,
//! each with its weekday, condition, and high and low temperatures.
//!
//! ```text
//! +----------------------------------------+
//! | Sun  Mon  Tue  Wed  Thu  Fri  Sat       |
//! | [ic] [ic] [ic] [ic] [ic] [ic] [ic]      |
//! | 12°  10°   9°  11°  13°  12°  10°       |
//! |  4°   2°   1°   3°   5°   6°   2°       |
//! | (o) 3h ago                              |
//! +----------------------------------------+
//! ```

use embedded_graphics::mono_font::iso_8859_1::FONT_8X13_BOLD;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use super::{
    draw_centered, icon, status, temperature_text, BACKGROUND, HIGH_COLOR, LOW_COLOR, TEXT,
};
use crate::app::UnavailableReason;
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::{DailyForecast, Weekday, WeeklyForecast};

/// Screen regions. Column `i` shows the `i`-th day; each element is drawn
/// entirely inside its region, regions lie inside their column, and columns
/// are disjoint and on screen. Rows end above
/// [`crate::display::status::layout::INDICATOR`].
pub mod layout {
    use embedded_graphics::geometry::{Point, Size};
    use embedded_graphics::primitives::Rectangle;

    use crate::display::icon::SMALL_SIZE;
    use crate::display::SCREEN_SIZE;

    /// Number of days shown: a full week. 34 px columns fit "-99°" in the
    /// 8x13 font.
    pub const COLUMNS: usize = 7;

    const WIDTH: u32 = SCREEN_SIZE.width / COLUMNS as u32;
    /// Left margin that centers the columns on screen.
    const MARGIN: u32 = (SCREEN_SIZE.width - WIDTH * COLUMNS as u32) / 2;

    /// Full-height column for the `index`-th day.
    pub const fn column(index: usize) -> Rectangle {
        Rectangle::new(
            Point::new(left(index), 0),
            Size::new(WIDTH, SCREEN_SIZE.height),
        )
    }

    /// Abbreviated weekday, e.g. "Mon".
    pub const fn weekday(index: usize) -> Rectangle {
        row(index, 6, 13)
    }

    /// Condition icon.
    pub const fn icon(index: usize) -> Rectangle {
        let inset = (WIDTH - SMALL_SIZE) as i32 / 2;
        Rectangle::new(
            Point::new(left(index) + inset, 26),
            Size::new_equal(SMALL_SIZE),
        )
    }

    /// High temperature.
    pub const fn high(index: usize) -> Rectangle {
        row(index, 68, 13)
    }

    /// Low temperature.
    pub const fn low(index: usize) -> Rectangle {
        row(index, 90, 13)
    }

    const fn left(index: usize) -> i32 {
        (MARGIN + index as u32 * WIDTH) as i32
    }

    const fn row(index: usize, top: i32, height: u32) -> Rectangle {
        Rectangle::new(Point::new(left(index), top), Size::new(WIDTH, height))
    }
}

/// Temperatures are clamped to two digits ("-99°") so they fit a column.
const MAX_DISPLAY_MAGNITUDE: f32 = 99.0;

/// Clears `target` and draws the days from the current local date at `now`
/// with the freshness indicator, or the unavailable screen with `reason`
/// when there is no valid forecast or no day left in it.
pub fn draw_weekly_screen<D>(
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
        |forecast| Some(forecast.upcoming_days(now, layout::COLUMNS)).filter(|d| !d.is_empty()),
        draw_days,
    )
}

/// Clears `target` and draws the first [`layout::COLUMNS`] days of
/// `forecast`. Columns without a day stay blank.
pub fn draw_weekly<D>(target: &mut D, forecast: &WeeklyForecast) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_days(target, forecast.days())
}

fn draw_days<D>(target: &mut D, days: &[DailyForecast]) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;
    for (index, day) in days.iter().take(layout::COLUMNS).enumerate() {
        draw_column(target, index, day)?;
    }
    Ok(())
}

fn draw_column<D>(target: &mut D, index: usize, day: &DailyForecast) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_centered(
        target,
        weekday_label(day.date().weekday()),
        &layout::weekday(index),
        MonoTextStyle::new(&FONT_8X13_BOLD, TEXT),
    )?;

    icon::draw_small(target, day.condition(), layout::icon(index).top_left)?;

    draw_centered(
        target,
        &temperature_text(day.high(), MAX_DISPLAY_MAGNITUDE),
        &layout::high(index),
        MonoTextStyle::new(&FONT_8X13_BOLD, HIGH_COLOR),
    )?;
    draw_centered(
        target,
        &temperature_text(day.low(), MAX_DISPLAY_MAGNITUDE),
        &layout::low(index),
        MonoTextStyle::new(&FONT_8X13_BOLD, LOW_COLOR),
    )
}

fn weekday_label(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}
