//! Host tests for the hardware check test pattern.

use std::convert::Infallible;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::test_pattern::{draw_test_pattern, layout};
use weather_stick::display::SCREEN_SIZE;

struct Framebuffer {
    pixels: Vec<Rgb565>,
    out_of_bounds: usize,
}

impl Framebuffer {
    fn new() -> Self {
        Self {
            pixels: vec![Rgb565::MAGENTA; (SCREEN_SIZE.width * SCREEN_SIZE.height) as usize],
            out_of_bounds: 0,
        }
    }

    fn pixel(&self, x: i32, y: i32) -> Rgb565 {
        self.pixels[(y as u32 * SCREEN_SIZE.width + x as u32) as usize]
    }

    fn center_of(&self, area: &Rectangle) -> Rgb565 {
        let c = area.center();
        self.pixel(c.x, c.y)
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
                self.out_of_bounds += 1;
            }
        }
        Ok(())
    }
}

fn render() -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_test_pattern(&mut fb).unwrap();
    fb
}

#[test]
fn draws_nothing_off_screen_and_covers_every_pixel() {
    let fb = render();
    assert_eq!(fb.out_of_bounds, 0);
    // The pattern never uses magenta, so any left over means a pixel was
    // not drawn.
    assert!(!layout::BARS.contains(&Rgb565::MAGENTA));
    assert!(!fb.pixels.contains(&Rgb565::MAGENTA));
}

#[test]
fn outermost_pixels_form_a_white_frame() {
    let fb = render();
    let (w, h) = (SCREEN_SIZE.width as i32, SCREEN_SIZE.height as i32);
    for x in 0..w {
        assert_eq!(fb.pixel(x, 0), Rgb565::WHITE, "top edge at x={x}");
        assert_eq!(fb.pixel(x, h - 1), Rgb565::WHITE, "bottom edge at x={x}");
    }
    for y in 0..h {
        assert_eq!(fb.pixel(0, y), Rgb565::WHITE, "left edge at y={y}");
        assert_eq!(fb.pixel(w - 1, y), Rgb565::WHITE, "right edge at y={y}");
    }
}

#[test]
fn corner_markers_identify_orientation() {
    let fb = render();
    assert_eq!(fb.center_of(&layout::TOP_LEFT), Rgb565::RED);
    assert_eq!(fb.center_of(&layout::TOP_RIGHT), Rgb565::GREEN);
    assert_eq!(fb.center_of(&layout::BOTTOM_LEFT), Rgb565::BLUE);
    assert_eq!(fb.center_of(&layout::BOTTOM_RIGHT), Rgb565::YELLOW);
    let (w, h) = (SCREEN_SIZE.width as i32, SCREEN_SIZE.height as i32);
    assert_eq!(fb.pixel(8, 8), Rgb565::RED, "red near top-left corner");
    assert_eq!(fb.pixel(w - 9, 8), Rgb565::GREEN, "green near top-right");
    assert_eq!(fb.pixel(8, h - 9), Rgb565::BLUE, "blue near bottom-left");
    assert_eq!(
        fb.pixel(w - 9, h - 9),
        Rgb565::YELLOW,
        "yellow at bottom-right"
    );
}

#[test]
fn color_bars_appear_left_to_right() {
    let fb = render();
    let bar_width = layout::BAR_AREA.size.width / layout::BARS.len() as u32;
    for (i, expected) in layout::BARS.iter().enumerate() {
        let bar = Rectangle::new(
            layout::BAR_AREA.top_left + Point::new((i as u32 * bar_width) as i32, 0),
            Size::new(bar_width, layout::BAR_AREA.size.height),
        );
        assert_eq!(fb.center_of(&bar), *expected, "bar {i}");
    }
}

#[test]
fn regions_are_on_screen_and_disjoint() {
    let screen = Rectangle::new(Point::zero(), SCREEN_SIZE);
    let regions = [
        layout::TOP_LEFT,
        layout::TOP_RIGHT,
        layout::BOTTOM_LEFT,
        layout::BOTTOM_RIGHT,
        layout::BAR_AREA,
        layout::LABEL,
    ];
    for (i, a) in regions.iter().enumerate() {
        assert!(screen.contains(a.top_left) && screen.contains(a.bottom_right().unwrap()));
        for b in &regions[i + 1..] {
            assert!(a.intersection(b).is_zero_sized(), "{a:?} overlaps {b:?}");
        }
    }
}
