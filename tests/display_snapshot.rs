//! Host tests for the snapshot framebuffer that renders screens to RGB
//! images (used for README screenshots).

use embedded_graphics::pixelcolor::{Rgb565, Rgb888};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use weather_stick::display::snapshot::Snapshot;
use weather_stick::display::{BACKGROUND, SCREEN_SIZE};

fn rgb_at(rgb: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 3) as usize;
    [rgb[i], rgb[i + 1], rgb[i + 2]]
}

#[test]
fn has_the_screen_size() {
    assert_eq!(Snapshot::new().size(), SCREEN_SIZE);
}

#[test]
fn starts_cleared_to_the_background() {
    let rgb = Snapshot::new().to_rgb8(1);
    let background = Rgb888::from(BACKGROUND);
    assert!(rgb
        .chunks(3)
        .all(|p| p == [background.r(), background.g(), background.b()]));
}

#[test]
fn unscaled_image_is_three_bytes_per_pixel() {
    let rgb = Snapshot::new().to_rgb8(1);
    assert_eq!(
        rgb.len(),
        (SCREEN_SIZE.width * SCREEN_SIZE.height * 3) as usize
    );
}

#[test]
fn converts_rgb565_to_full_range_rgb888() {
    let mut snapshot = Snapshot::new();
    Pixel(Point::new(0, 0), Rgb565::WHITE)
        .draw(&mut snapshot)
        .unwrap();
    Pixel(Point::new(1, 0), Rgb565::RED)
        .draw(&mut snapshot)
        .unwrap();

    let rgb = snapshot.to_rgb8(1);

    assert_eq!(rgb_at(&rgb, SCREEN_SIZE.width, 0, 0), [255, 255, 255]);
    assert_eq!(rgb_at(&rgb, SCREEN_SIZE.width, 1, 0), [255, 0, 0]);
}

#[test]
fn scaling_repeats_each_pixel_in_a_square() {
    let mut snapshot = Snapshot::new();
    Pixel(Point::new(2, 1), Rgb565::GREEN)
        .draw(&mut snapshot)
        .unwrap();
    let scale = 3;
    let width = SCREEN_SIZE.width * scale;

    let rgb = snapshot.to_rgb8(scale);

    assert_eq!(rgb.len(), (width * SCREEN_SIZE.height * scale * 3) as usize);
    for y in 3..6 {
        for x in 6..9 {
            assert_eq!(rgb_at(&rgb, width, x, y), [0, 255, 0], "({x}, {y})");
        }
    }
    assert_eq!(rgb_at(&rgb, width, 5, 3), [0, 0, 0]);
    assert_eq!(rgb_at(&rgb, width, 9, 3), [0, 0, 0]);
    assert_eq!(rgb_at(&rgb, width, 6, 2), [0, 0, 0]);
    assert_eq!(rgb_at(&rgb, width, 6, 6), [0, 0, 0]);
}

#[test]
fn ignores_pixels_off_screen() {
    let mut snapshot = Snapshot::new();
    Rectangle::new(Point::new(-5, -5), Size::new(400, 400))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::BLUE))
        .draw(&mut snapshot)
        .unwrap();

    let rgb = snapshot.to_rgb8(1);

    assert!(rgb.chunks(3).all(|p| p == [0, 0, 255]));
}

#[test]
#[should_panic(expected = "scale")]
fn rejects_zero_scale() {
    Snapshot::new().to_rgb8(0);
}
