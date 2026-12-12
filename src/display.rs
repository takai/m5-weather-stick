//! Presentation: transforms application state into display output,
//! independently of networking and persistence. Platform-independent.
//!
//! Screens draw onto any `embedded-graphics` [`DrawTarget`] with
//! [`Rgb565`] pixels, so the same code drives the device's ST7789 panel and
//! in-memory framebuffers in host tests.

pub mod daily;
pub mod test_pattern;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

/// M5StickS3 panel (135x240) in landscape orientation.
pub const SCREEN_SIZE: Size = Size::new(240, 135);

/// Color every screen is cleared to before drawing.
pub const BACKGROUND: Rgb565 = Rgb565::BLACK;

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
