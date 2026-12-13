//! Shared helpers for screen tests: a screen-sized in-memory framebuffer and
//! layout assertions.

#![allow(dead_code)]

use std::convert::Infallible;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::{BACKGROUND, SCREEN_SIZE};

/// Screen-sized framebuffer that records draws outside the screen instead of
/// discarding them.
pub struct Framebuffer {
    pixels: Vec<Rgb565>,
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
        screen().points().map(|p| (p, self.pixel(p)))
    }

    pub fn drawn_points(&self) -> impl Iterator<Item = Point> + '_ {
        self.points()
            .filter(|(_, c)| *c != BACKGROUND)
            .map(|(p, _)| p)
    }

    pub fn drawn_count_in(&self, area: &Rectangle) -> usize {
        self.drawn_points().filter(|p| area.contains(*p)).count()
    }

    /// Pixels of `area`, row by row.
    pub fn area_pixels(&self, area: &Rectangle) -> Vec<Rgb565> {
        area.points().map(|p| self.pixel(p)).collect()
    }

    /// Bounding box of drawn pixels inside `area`.
    pub fn ink_bounds(&self, area: &Rectangle) -> Rectangle {
        let points: Vec<Point> = self.drawn_points().filter(|p| area.contains(*p)).collect();
        let min_x = points.iter().map(|p| p.x).min().unwrap();
        let max_x = points.iter().map(|p| p.x).max().unwrap();
        let min_y = points.iter().map(|p| p.y).min().unwrap();
        let max_y = points.iter().map(|p| p.y).max().unwrap();
        Rectangle::with_corners(Point::new(min_x, min_y), Point::new(max_x, max_y))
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
        let screen = screen();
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

pub fn screen() -> Rectangle {
    Rectangle::new(Point::zero(), SCREEN_SIZE)
}

/// Asserts that every region is on screen and no two regions overlap.
pub fn assert_regions_on_screen_and_disjoint(regions: &[(String, Rectangle)]) {
    let screen = screen();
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

/// Asserts that the screen was cleared, nothing was drawn off screen, and
/// every drawn pixel lies inside one of `regions`.
pub fn assert_drawn_within(fb: &Framebuffer, regions: &[(String, Rectangle)], case: &str) {
    assert!(
        fb.out_of_bounds.is_empty(),
        "{case}: drew {} pixels off screen, first at {:?}",
        fb.out_of_bounds.len(),
        fb.out_of_bounds.first()
    );
    assert!(
        fb.points().all(|(_, c)| c != Rgb565::MAGENTA),
        "{case}: screen not fully cleared"
    );
    if let Some(stray) = fb
        .drawn_points()
        .find(|p| !regions.iter().any(|(_, r)| r.contains(*p)))
    {
        panic!("{case}: pixel {stray:?} drawn outside every layout region");
    }
}

/// Asserts that every one of `regions` has at least one drawn pixel.
pub fn assert_regions_filled(fb: &Framebuffer, regions: &[(String, Rectangle)], case: &str) {
    for (name, area) in regions {
        assert!(
            fb.drawn_count_in(area) > 0,
            "{case}: {name} region is empty"
        );
    }
}
