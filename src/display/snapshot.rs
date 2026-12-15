//! In-memory framebuffer that turns a rendered screen into an RGB image, for
//! README screenshots (`examples/screenshots.rs`). Platform-independent.

use std::convert::Infallible;

use embedded_graphics::pixelcolor::{Rgb565, Rgb888};
use embedded_graphics::prelude::*;

use super::{BACKGROUND, SCREEN_SIZE};

/// Screen-sized framebuffer, cleared to [`BACKGROUND`]. Pixels drawn off
/// screen are dropped, as on the panel.
pub struct Snapshot {
    pixels: Vec<Rgb565>,
}

impl Snapshot {
    pub fn new() -> Self {
        Self {
            pixels: vec![BACKGROUND; (SCREEN_SIZE.width * SCREEN_SIZE.height) as usize],
        }
    }

    /// The image as 8-bit RGB triples, row by row, with each pixel enlarged
    /// to a `scale` x `scale` square. Panics if `scale` is zero.
    pub fn to_rgb8(&self, scale: u32) -> Vec<u8> {
        assert!(scale > 0, "scale must be at least 1");
        let scale = scale as usize;
        let width = SCREEN_SIZE.width as usize;
        let mut rgb = Vec::with_capacity(self.pixels.len() * scale * scale * 3);
        for row in self.pixels.chunks(width) {
            let mut line = Vec::with_capacity(width * scale * 3);
            for &color in row {
                let color = Rgb888::from(color);
                for _ in 0..scale {
                    line.extend_from_slice(&[color.r(), color.g(), color.b()]);
                }
            }
            for _ in 0..scale {
                rgb.extend_from_slice(&line);
            }
        }
        rgb
    }
}

impl Default for Snapshot {
    fn default() -> Self {
        Self::new()
    }
}

impl OriginDimensions for Snapshot {
    fn size(&self) -> Size {
        SCREEN_SIZE
    }
}

impl DrawTarget for Snapshot {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let (width, height) = (SCREEN_SIZE.width as i32, SCREEN_SIZE.height as i32);
        for Pixel(point, color) in pixels {
            if (0..width).contains(&point.x) && (0..height).contains(&point.y) {
                self.pixels[(point.y * width + point.x) as usize] = color;
            }
        }
        Ok(())
    }
}
