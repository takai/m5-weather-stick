//! Forecast status shared by every screen: the freshness indicator drawn
//! over an outdated or unknown-freshness forecast, and the screen shown when
//! no forecast is available.
//!
//! Forecast screens draw their content, then [`draw_indicator`] when
//! [`View::new`] returns one, and leave [`layout::INDICATOR`] free for it.
//! They draw [`draw_unavailable`] instead when the view is
//! [`View::Unavailable`] or the forecast has nothing for the screen to show.
//! `draw_forecast_screen` applies this pattern.
//!
//! ```text
//! Indicator (bottom left):      Unavailable screen:
//! +------------+-----------+    +------------------------+
//! |            |           |    |        [cloud/]        |
//! |   ...      |   ...     |    |      No forecast       |
//! | (o) 3h ago |           |    |        No Wi-Fi        |
//! +------------+-----------+    +------------------------+
//! ```

use embedded_graphics::mono_font::iso_8859_1::{FONT_10X20, FONT_7X13};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use super::{icon, BACKGROUND};
use crate::app::UnavailableReason;
use crate::weather::freshness::{Freshness, RetrievedForecast, Timestamp};

/// Screen regions. Each element is drawn entirely inside its region.
pub mod layout {
    use embedded_graphics::geometry::{Point, Size};
    use embedded_graphics::primitives::Rectangle;

    /// Freshness indicator; every forecast screen keeps it free.
    pub const INDICATOR: Rectangle = Rectangle::new(Point::new(2, 112), Size::new(102, 20));
    /// Unavailable screen: crossed-out cloud.
    pub const UNAVAILABLE_ICON: Rectangle = Rectangle::new(Point::new(88, 6), Size::new(64, 64));
    /// Unavailable screen: "No forecast".
    pub const UNAVAILABLE_TITLE: Rectangle = Rectangle::new(Point::new(20, 76), Size::new(200, 20));
    /// Unavailable screen: short reason.
    pub const UNAVAILABLE_REASON: Rectangle =
        Rectangle::new(Point::new(4, 104), Size::new(232, 15));
}

/// Ages are shown in days up to this many.
const MAX_DISPLAY_DAYS: i64 = 99;

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Clock icon diameter and gap before the indicator text.
const CLOCK_SIZE: u32 = 11;
const CLOCK_GAP: u32 = 4;

const OUTDATED_COLOR: Rgb565 = Rgb565::new(31, 40, 0);
const UNKNOWN_COLOR: Rgb565 = Rgb565::new(20, 41, 20);
const TITLE_COLOR: Rgb565 = Rgb565::WHITE;
const REASON_COLOR: Rgb565 = Rgb565::new(26, 53, 26);
const CLOUD_COLOR: Rgb565 = Rgb565::new(14, 29, 15);
const SLASH_COLOR: Rgb565 = Rgb565::new(31, 12, 8);

/// Marks a forecast that is shown but not known to be current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Indicator {
    /// Retrieved this many seconds ago, beyond the current threshold.
    Outdated { age_seconds: i64 },
    /// The clock is not synchronized, so the age is unknown.
    Unknown,
}

/// What a forecast screen shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View<'a> {
    /// The forecast, with an indicator unless it is current.
    Forecast {
        forecast: &'a RetrievedForecast,
        indicator: Option<Indicator>,
    },
    /// No forecast, or it no longer covers the current time.
    Unavailable,
}

impl<'a> View<'a> {
    /// View of `forecast` at `now` (`None` before clock sync).
    pub fn new(forecast: Option<&'a RetrievedForecast>, now: Option<Timestamp>) -> Self {
        let Some(forecast) = forecast else {
            return Self::Unavailable;
        };
        let indicator = match forecast.freshness(now) {
            Freshness::Current => None,
            Freshness::Unknown => Some(Indicator::Unknown),
            Freshness::Unavailable => return Self::Unavailable,
            Freshness::Outdated => now.map(|now| Indicator::Outdated {
                age_seconds: now.unix_seconds() - forecast.retrieved_at().unix_seconds(),
            }),
        };
        Self::Forecast {
            forecast,
            indicator,
        }
    }
}

/// Draws a forecast screen at `now`: `draw` with the content `select` picks
/// from the forecast, then the freshness indicator if any. Draws the
/// unavailable screen with `reason` instead when the view is unavailable or
/// `select` returns `None`.
pub(super) fn draw_forecast_screen<'a, D, T>(
    target: &mut D,
    forecast: Option<&'a RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
    select: impl FnOnce(&'a RetrievedForecast) -> Option<T>,
    draw: impl FnOnce(&mut D, T) -> Result<(), D::Error>,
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
    let Some(content) = select(forecast) else {
        return draw_unavailable(target, reason);
    };
    draw(target, content)?;
    match indicator {
        Some(indicator) => draw_indicator(target, indicator),
        None => Ok(()),
    }
}

/// Age in the largest whole unit: "45m ago", "3h ago" (under two days),
/// "2d ago". Negative ages count as zero; days are capped at 99.
pub fn age_text(age_seconds: i64) -> String {
    let age = age_seconds.max(0);
    if age < SECONDS_PER_HOUR {
        format!("{}m ago", age / SECONDS_PER_MINUTE)
    } else if age < 2 * SECONDS_PER_DAY {
        format!("{}h ago", age / SECONDS_PER_HOUR)
    } else {
        format!("{}d ago", (age / SECONDS_PER_DAY).min(MAX_DISPLAY_DAYS))
    }
}

fn reason_text(reason: UnavailableReason) -> &'static str {
    match reason {
        UnavailableReason::NoWifi => "No Wi-Fi",
        UnavailableReason::NoTimeSync => "Waiting for time sync",
        UnavailableReason::FetchFailed => "Weather service error",
        UnavailableReason::Fetching => "Fetching forecast",
    }
}

/// Draws `indicator` centered in [`layout::INDICATOR`]: a clock icon and the
/// age, or "Age unknown". Does not clear the screen.
pub fn draw_indicator<D>(target: &mut D, indicator: Indicator) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let (text, color) = match indicator {
        Indicator::Outdated { age_seconds } => (age_text(age_seconds), OUTDATED_COLOR),
        Indicator::Unknown => ("Age unknown".to_owned(), UNKNOWN_COLOR),
    };
    let font = &FONT_7X13;
    let text_width = font.character_size.width * text.chars().count() as u32;
    let width = CLOCK_SIZE + CLOCK_GAP + text_width;
    let area = layout::INDICATOR;
    let left = area.top_left.x + (area.size.width.saturating_sub(width) / 2) as i32;
    let center_y = area.center().y;

    let clock_center = Point::new(left + (CLOCK_SIZE / 2) as i32, center_y);
    Circle::with_center(clock_center, CLOCK_SIZE)
        .into_styled(PrimitiveStyle::with_stroke(color, 1))
        .draw(target)?;
    let hands = PrimitiveStyle::with_stroke(color, 1);
    Line::new(clock_center, clock_center - Point::new(0, 3))
        .into_styled(hands)
        .draw(target)?;
    Line::new(clock_center, clock_center + Point::new(2, 0))
        .into_styled(hands)
        .draw(target)?;

    let origin = Point::new(left + (CLOCK_SIZE + CLOCK_GAP) as i32, center_y);
    Text::with_baseline(
        &text,
        origin,
        MonoTextStyle::new(font, color),
        Baseline::Middle,
    )
    .draw(target)?;
    Ok(())
}

/// Clears `target` and draws the "no forecast available" screen with
/// `reason`.
pub fn draw_unavailable<D>(target: &mut D, reason: UnavailableReason) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;

    let icon = layout::UNAVAILABLE_ICON;
    icon::cloud(target, icon.top_left, CLOUD_COLOR)?;
    Line::new(
        icon.top_left + Point::new(10, 10),
        icon.top_left + Point::new(54, 54),
    )
    .into_styled(PrimitiveStyle::with_stroke(SLASH_COLOR, 4))
    .draw(target)?;

    let centered = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Top)
        .build();
    let title = layout::UNAVAILABLE_TITLE;
    Text::with_text_style(
        "No forecast",
        Point::new(title.center().x, title.top_left.y),
        MonoTextStyle::new(&FONT_10X20, TITLE_COLOR),
        centered,
    )
    .draw(target)?;

    let area = layout::UNAVAILABLE_REASON;
    Text::with_text_style(
        reason_text(reason),
        Point::new(area.center().x, area.top_left.y + 1),
        MonoTextStyle::new(&FONT_7X13, REASON_COLOR),
        centered,
    )
    .draw(target)?;
    Ok(())
}
