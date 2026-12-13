//! Weather condition icons shared by every screen. Icons are designed on a
//! [`SIZE`]x[`SIZE`] grid and stay inside it; [`draw_small`] reuses the same
//! artwork at half size for compact screens.

use embedded_graphics::mono_font::iso_8859_1::FONT_10X20;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    Circle, Line, PrimitiveStyle, Rectangle, RoundedRectangle, Triangle,
};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use super::{Magnified, Shrunk, PRECIPITATION_COLOR};
use crate::weather::model::WeatherCondition;

/// Side length of a full-size icon.
pub const SIZE: u32 = 64;
/// Side length of an icon drawn with [`draw_small`].
pub const SMALL_SIZE: u32 = SIZE / SMALL_FACTOR;

const SMALL_FACTOR: u32 = 2;

const SUN: Rgb565 = Rgb565::new(31, 54, 0);
const CLOUD: Rgb565 = Rgb565::new(26, 53, 26);
const STORM_CLOUD: Rgb565 = Rgb565::new(14, 29, 15);
const FOG: Rgb565 = Rgb565::new(20, 41, 20);
const SNOW: Rgb565 = Rgb565::WHITE;

/// Draws the [`SMALL_SIZE`] icon for `condition` with its top-left corner at
/// `top_left`.
pub fn draw_small<D>(
    target: &mut D,
    condition: WeatherCondition,
    top_left: Point,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let mut shrunk = Shrunk::<_, SMALL_FACTOR>::new(target, top_left);
    draw(&mut shrunk, condition, Point::zero())
}

/// Draws the [`SIZE`] icon for `condition` with its top-left corner at
/// `top_left`. `top_left` must have even coordinates so the magnified "?" of
/// the unknown icon stays centered.
pub fn draw<D>(target: &mut D, condition: WeatherCondition, top_left: Point) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    let o = top_left;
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
            let center = Rectangle::new(o, Size::new_equal(SIZE)).center();
            let mut magnified = Magnified::<_, 2>::new(target);
            Text::with_text_style("?", center / 2, style, alignment).draw(&mut magnified)?;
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
