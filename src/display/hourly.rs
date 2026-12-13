//! Hourly forecast screen: the next [`layout::COLUMNS`] hours side by side,
//! each with its time, condition, temperature, and precipitation probability.
//!
//! ```text
//! +----------------------------------------+
//! | 09:00  10:00  11:00  12:00  13:00 14:00 |
//! | [ic]   [ic]   [ic]   [ic]   [ic]  [ic]  |
//! |  5°     6°     8°    10°    11°   11°   |
//! | 10%    20%    40%    60%    40%   20%   |
//! | (o) 3h ago                              |
//! +----------------------------------------+
//! ```

use embedded_graphics::mono_font::iso_8859_1::{FONT_7X13_BOLD, FONT_9X15_BOLD};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use super::{draw_centered, icon, status, temperature_text, BACKGROUND, PRECIPITATION_COLOR, TEXT};
use crate::app::UnavailableReason;
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::HourlyForecast;

/// Screen regions. Column `i` shows the `i`-th hour; each element is drawn
/// entirely inside its region, regions lie inside their column, and columns
/// are disjoint and on screen. Rows end above
/// [`crate::display::status::layout::INDICATOR`].
pub mod layout {
    use embedded_graphics::geometry::{Point, Size};
    use embedded_graphics::primitives::Rectangle;

    use crate::display::icon::SMALL_SIZE;
    use crate::display::SCREEN_SIZE;

    /// Number of hours shown. Six 40 px columns fit "-99°" in the 9x15 font.
    pub const COLUMNS: usize = 6;

    const WIDTH: u32 = SCREEN_SIZE.width / COLUMNS as u32;

    /// Full-height column for the `index`-th hour.
    pub const fn column(index: usize) -> Rectangle {
        Rectangle::new(
            Point::new(left(index), 0),
            Size::new(WIDTH, SCREEN_SIZE.height),
        )
    }

    /// Time of day, e.g. "09:00".
    pub const fn time(index: usize) -> Rectangle {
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

    /// Temperature.
    pub const fn temperature(index: usize) -> Rectangle {
        row(index, 66, 15)
    }

    /// Precipitation probability.
    pub const fn precipitation(index: usize) -> Rectangle {
        row(index, 90, 13)
    }

    const fn left(index: usize) -> i32 {
        (index as u32 * WIDTH) as i32
    }

    const fn row(index: usize, top: i32, height: u32) -> Rectangle {
        Rectangle::new(Point::new(left(index), top), Size::new(WIDTH, height))
    }
}

/// Temperatures are clamped to two digits ("-99°") so they fit a column.
const MAX_DISPLAY_MAGNITUDE: f32 = 99.0;

/// Clears `target` and draws the hours from the current local hour at `now`
/// with the freshness indicator, or the unavailable screen with `reason`
/// when there is no valid forecast or no hour left in it.
pub fn draw_hourly_screen<D>(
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
        |forecast| Some(forecast.upcoming_hours(now, layout::COLUMNS)).filter(|h| !h.is_empty()),
        draw_hourly,
    )
}

/// Clears `target` and draws the first [`layout::COLUMNS`] entries of
/// `hours`. Columns without an entry stay blank.
pub fn draw_hourly<D>(target: &mut D, hours: &[HourlyForecast]) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;
    for (index, hour) in hours.iter().take(layout::COLUMNS).enumerate() {
        draw_column(target, index, hour)?;
    }
    Ok(())
}

fn draw_column<D>(target: &mut D, index: usize, hour: &HourlyForecast) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let small = MonoTextStyle::new(&FONT_7X13_BOLD, TEXT);
    let time = hour.time();
    let time_text = format!("{:02}:{:02}", time.hour(), time.minute());
    draw_centered(target, &time_text, &layout::time(index), small)?;

    icon::draw_small(target, hour.condition(), layout::icon(index).top_left)?;

    draw_centered(
        target,
        &temperature_text(hour.temperature(), MAX_DISPLAY_MAGNITUDE),
        &layout::temperature(index),
        MonoTextStyle::new(&FONT_9X15_BOLD, TEXT),
    )?;

    let percent = hour.precipitation_probability().percent();
    draw_centered(
        target,
        &format!("{percent}%"),
        &layout::precipitation(index),
        MonoTextStyle::new(&FONT_7X13_BOLD, PRECIPITATION_COLOR),
    )
}
