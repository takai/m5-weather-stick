//! Presentation: transforms application state into display output,
//! independently of networking and persistence. Platform-independent.
//!
//! Screens draw onto any `embedded-graphics` [`DrawTarget`] with
//! [`Rgb565`] pixels, so the same code drives the device's ST7789 panel and
//! in-memory framebuffers in host tests.

pub mod daily;
pub mod hourly;
mod icon;
pub mod setup;
pub mod snapshot;
pub mod status;
pub mod test_pattern;
pub mod weekly;

use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use crate::app::{Screen, UnavailableReason};
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::Celsius;

/// M5StickS3 panel (135x240) in landscape orientation.
pub const SCREEN_SIZE: Size = Size::new(240, 135);

/// Color every screen is cleared to before drawing.
pub const BACKGROUND: Rgb565 = Rgb565::BLACK;

/// Clears `target` and draws `screen` for `forecast` at `now`, or the
/// unavailable screen with `reason` (see each screen's `draw_*_screen`).
pub fn draw_screen<D>(
    target: &mut D,
    screen: Screen,
    forecast: Option<&RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    match screen {
        Screen::Daily => daily::draw_daily_screen(target, forecast, now, reason),
        Screen::Hourly => hourly::draw_hourly_screen(target, forecast, now, reason),
        Screen::Weekly => weekly::draw_weekly_screen(target, forecast, now, reason),
    }
}

const TEXT: Rgb565 = Rgb565::WHITE;
const HIGH_COLOR: Rgb565 = Rgb565::new(31, 24, 8);
const LOW_COLOR: Rgb565 = Rgb565::new(10, 44, 31);
const PRECIPITATION_COLOR: Rgb565 = Rgb565::new(6, 52, 31);

/// Rounds to the nearest whole degree and clamps to `±max_magnitude`, e.g.
/// "12°", "-3°".
fn temperature_text(temperature: Celsius, max_magnitude: f32) -> String {
    let degrees = temperature
        .value()
        .round()
        .clamp(-max_magnitude, max_magnitude) as i32;
    format!("{degrees}°")
}

/// Draws `text` horizontally centered in `area`, starting at its top edge.
fn draw_centered<D>(
    target: &mut D,
    text: &str,
    area: &Rectangle,
    style: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let alignment = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Top)
        .build();
    let anchor = Point::new(area.center().x, area.top_left.y);
    Text::with_text_style(text, anchor, style, alignment).draw(target)?;
    Ok(())
}

/// Draw target adapter that magnifies every pixel into a `FACTOR`x`FACTOR`
/// block, so the built-in bitmap fonts can be drawn larger than their native
/// size. Coordinates passed to it are in magnified units.
struct Magnified<'a, D, const FACTOR: u32> {
    target: &'a mut D,
}

impl<'a, D, const FACTOR: u32> Magnified<'a, D, FACTOR> {
    fn new(target: &'a mut D) -> Self {
        Self { target }
    }
}

impl<D: DrawTarget, const FACTOR: u32> Dimensions for Magnified<'_, D, FACTOR> {
    fn bounding_box(&self) -> Rectangle {
        let outer = self.target.bounding_box();
        Rectangle::new(outer.top_left / FACTOR as i32, outer.size / FACTOR)
    }
}

impl<D: DrawTarget, const FACTOR: u32> DrawTarget for Magnified<'_, D, FACTOR> {
    type Color = D::Color;
    type Error = D::Error;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            self.fill_solid(&Rectangle::new(point, Size::new(1, 1)), color)?;
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let magnified = Rectangle::new(area.top_left * FACTOR as i32, area.size * FACTOR);
        self.target.fill_solid(&magnified, color)
    }
}

/// Draw target adapter that shrinks drawings by `FACTOR` and places them at
/// `offset`, so artwork designed on a large grid can be reused at a smaller
/// size. Point `p` lands on `offset + p / FACTOR` (rounded down).
struct Shrunk<'a, D, const FACTOR: u32> {
    target: &'a mut D,
    offset: Point,
}

impl<'a, D, const FACTOR: u32> Shrunk<'a, D, FACTOR> {
    fn new(target: &'a mut D, offset: Point) -> Self {
        Self { target, offset }
    }
}

impl<D: DrawTarget, const FACTOR: u32> Dimensions for Shrunk<'_, D, FACTOR> {
    fn bounding_box(&self) -> Rectangle {
        let outer = self.target.bounding_box();
        Rectangle::new(
            (outer.top_left - self.offset) * FACTOR as i32,
            outer.size * FACTOR,
        )
    }
}

impl<D: DrawTarget, const FACTOR: u32> DrawTarget for Shrunk<'_, D, FACTOR> {
    type Color = D::Color;
    type Error = D::Error;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let factor = FACTOR as i32;
        let offset = self.offset;
        self.target
            .draw_iter(pixels.into_iter().map(|Pixel(point, color)| {
                let shrunk = Point::new(point.x.div_euclid(factor), point.y.div_euclid(factor));
                Pixel(offset + shrunk, color)
            }))
    }
}
