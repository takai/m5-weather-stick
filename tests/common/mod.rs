//! Shared helpers for host-side screen tests.

#![allow(dead_code)]

use std::convert::Infallible;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::{BACKGROUND, SCREEN_SIZE};

/// Screen-sized framebuffer that records draws outside the screen instead of
/// discarding them.
pub struct Framebuffer {
    pub pixels: Vec<Rgb565>,
    pub out_of_bounds: Vec<Point>,
}

impl Framebuffer {
    pub fn new() -> Self {
        // Magenta so a missing clear is detected.
        Self {
            pixels: vec![Rgb565::MAGENTA; (SCREEN_SIZE.width * SCREEN_SIZE.height) as usize],
            out_of_bounds: Vec::new(),
        }
    }

    pub fn pixel(&self, point: Point) -> Rgb565 {
        self.pixels[(point.y as u32 * SCREEN_SIZE.width + point.x as u32) as usize]
    }

    pub fn points(&self) -> impl Iterator<Item = (Point, Rgb565)> + '_ {
        Rectangle::new(Point::zero(), SCREEN_SIZE)
            .points()
            .map(|p| (p, self.pixel(p)))
    }

    pub fn drawn_points(&self) -> impl Iterator<Item = Point> + '_ {
        self.points()
            .filter(|(_, c)| *c != BACKGROUND)
            .map(|(p, _)| p)
    }

    pub fn drawn_count_in(&self, area: &Rectangle) -> usize {
        self.drawn_points().filter(|p| area.contains(*p)).count()
    }

    /// Pixels inside `area`, row by row.
    pub fn region(&self, area: &Rectangle) -> Vec<Rgb565> {
        area.points().map(|p| self.pixel(p)).collect()
    }

    /// Asserts nothing was drawn off screen and the screen was fully cleared.
    pub fn assert_on_screen_and_cleared(&self, case: &str) {
        assert!(
            self.out_of_bounds.is_empty(),
            "{case}: drew {} pixels off screen, first at {:?}",
            self.out_of_bounds.len(),
            self.out_of_bounds.first()
        );
        assert!(
            self.points().all(|(_, c)| c != Rgb565::MAGENTA),
            "{case}: screen not fully cleared"
        );
    }
}

impl OriginDimensions for Framebuffer {
    fn size(&self) -> Size {
        SCREEN_SIZE
    }
}

impl DrawTarget for Framebuffer {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let screen = Rectangle::new(Point::zero(), SCREEN_SIZE);
        for Pixel(point, color) in pixels {
            if screen.contains(point) {
                let index = (point.y as u32 * SCREEN_SIZE.width + point.x as u32) as usize;
                self.pixels[index] = color;
            } else {
                self.out_of_bounds.push(point);
            }
        }
        Ok(())
    }
}

/// Asserts that regions are on screen and pairwise disjoint.
pub fn assert_regions_on_screen_and_disjoint(regions: &[(&str, Rectangle)]) {
    let screen = Rectangle::new(Point::zero(), SCREEN_SIZE);
    for (name, area) in regions {
        assert!(
            screen.contains(area.top_left) && screen.contains(area.bottom_right().unwrap()),
            "{name} is not on screen"
        );
    }
    for (i, (a_name, a)) in regions.iter().enumerate() {
        for (b_name, b) in &regions[i + 1..] {
            assert!(
                a.intersection(b).is_zero_sized(),
                "{a_name} overlaps {b_name}"
            );
        }
    }
}
