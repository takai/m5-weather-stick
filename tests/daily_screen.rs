//! Host tests for the daily weather screen, rendered to an in-memory
//! framebuffer.

use std::convert::Infallible;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::daily::{draw_daily, layout};
use weather_stick::display::{BACKGROUND, SCREEN_SIZE};
use weather_stick::weather::model::{Celsius, DailyForecast, Date, Probability, WeatherCondition};

/// Screen-sized framebuffer that records draws outside the screen instead of
/// discarding them.
struct Framebuffer {
    pixels: Vec<Rgb565>,
    out_of_bounds: Vec<Point>,
}

impl Framebuffer {
    fn new() -> Self {
        // Magenta so a missing clear is detected.
        Self {
            pixels: vec![Rgb565::MAGENTA; (SCREEN_SIZE.width * SCREEN_SIZE.height) as usize],
            out_of_bounds: Vec::new(),
        }
    }

    fn pixel(&self, point: Point) -> Rgb565 {
        self.pixels[(point.y as u32 * SCREEN_SIZE.width + point.x as u32) as usize]
    }

    fn points(&self) -> impl Iterator<Item = (Point, Rgb565)> + '_ {
        Rectangle::new(Point::zero(), SCREEN_SIZE)
            .points()
            .map(|p| (p, self.pixel(p)))
    }

    fn drawn_points(&self) -> impl Iterator<Item = Point> + '_ {
        self.points()
            .filter(|(_, c)| *c != BACKGROUND)
            .map(|(p, _)| p)
    }

    fn drawn_count_in(&self, area: &Rectangle) -> usize {
        self.drawn_points().filter(|p| area.contains(*p)).count()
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

fn forecast(condition: WeatherCondition, high: f32, low: f32, pop: u8) -> DailyForecast {
    DailyForecast::new(
        Date::new(2026, 12, 12).unwrap(),
        condition,
        Celsius::new(high).unwrap(),
        Celsius::new(low).unwrap(),
        Probability::new(pop).unwrap(),
    )
    .unwrap()
}

fn render(forecast: &DailyForecast) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_daily(&mut fb, forecast).unwrap();
    fb
}

fn regions() -> [(&'static str, Rectangle); 5] {
    [
        ("icon", layout::ICON),
        ("label", layout::LABEL),
        ("high", layout::HIGH),
        ("low", layout::LOW),
        ("precipitation", layout::PRECIPITATION),
    ]
}

/// Asserts the screen invariants that must hold for any forecast.
fn assert_fits(fb: &Framebuffer, case: &str) {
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
        .find(|p| !regions().iter().any(|(_, r)| r.contains(*p)))
    {
        panic!("{case}: pixel {stray:?} drawn outside every layout region");
    }
    for (name, area) in regions() {
        assert!(
            fb.drawn_count_in(&area) > 0,
            "{case}: {name} region is empty"
        );
    }
}

/// Bounding box of drawn pixels inside `area`.
fn ink_bounds(fb: &Framebuffer, area: &Rectangle) -> Rectangle {
    let points: Vec<Point> = fb.drawn_points().filter(|p| area.contains(*p)).collect();
    let min_x = points.iter().map(|p| p.x).min().unwrap();
    let max_x = points.iter().map(|p| p.x).max().unwrap();
    let min_y = points.iter().map(|p| p.y).min().unwrap();
    let max_y = points.iter().map(|p| p.y).max().unwrap();
    Rectangle::with_corners(Point::new(min_x, min_y), Point::new(max_x, max_y))
}

#[test]
fn layout_regions_are_on_screen_and_disjoint() {
    let screen = Rectangle::new(Point::zero(), SCREEN_SIZE);
    let all = regions();
    for (name, area) in all {
        assert!(
            screen.contains(area.top_left) && screen.contains(area.bottom_right().unwrap()),
            "{name} is not on screen"
        );
    }
    for (i, (a_name, a)) in all.iter().enumerate() {
        for (b_name, b) in &all[i + 1..] {
            assert!(
                a.intersection(b).is_zero_sized(),
                "{a_name} overlaps {b_name}"
            );
        }
    }
}

#[test]
fn screen_targets_landscape_m5sticks3_display() {
    assert_eq!(SCREEN_SIZE, Size::new(240, 135));
}

#[test]
fn renders_typical_forecast_within_regions() {
    let fb = render(&forecast(WeatherCondition::Rain, 12.4, 4.0, 80));
    assert_fits(&fb, "typical");
}

#[test]
fn every_condition_has_an_icon_and_label_that_fit() {
    for condition in WeatherCondition::ALL {
        let fb = render(&forecast(condition, 20.0, 10.0, 30));
        assert_fits(&fb, &format!("{condition:?}"));
    }
}

#[test]
fn conditions_render_distinct_icons() {
    let icons: Vec<Vec<Rgb565>> = WeatherCondition::ALL
        .iter()
        .map(|&c| {
            let fb = render(&forecast(c, 20.0, 10.0, 30));
            layout::ICON.points().map(|p| fb.pixel(p)).collect()
        })
        .collect();
    for (i, a) in icons.iter().enumerate() {
        for (j, b) in icons.iter().enumerate().skip(i + 1) {
            assert_ne!(
                a,
                b,
                "{:?} and {:?} share an icon",
                WeatherCondition::ALL[i],
                WeatherCondition::ALL[j]
            );
        }
    }
}

#[test]
fn extreme_values_fit_on_screen() {
    // (case, high, low, precipitation probability)
    let cases = [
        ("negative", -5.0, -12.0, 0),
        ("three digits", 100.0, 99.5, 100),
        ("negative three digits", -100.0, -120.0, 100),
        ("absurd", 1.0e9, -1.0e9, 100),
    ];
    for (case, high, low, pop) in cases {
        let f = forecast(WeatherCondition::Thunderstorm, high, low, pop);
        assert_fits(&render(&f), case);
    }
}

#[test]
fn wider_values_take_more_width() {
    // Guards against values being silently truncated: more glyphs, more ink.
    let narrow = render(&forecast(WeatherCondition::Clear, 5.0, 1.0, 0));
    let wide = render(&forecast(WeatherCondition::Clear, 100.0, -10.0, 100));
    for area in [layout::HIGH, layout::LOW, layout::PRECIPITATION] {
        assert!(
            ink_bounds(&wide, &area).size.width > ink_bounds(&narrow, &area).size.width,
            "value in {area:?} did not grow"
        );
    }
}

#[test]
fn temperatures_round_to_nearest_degree() {
    let a = render(&forecast(WeatherCondition::Clear, 12.4, -0.4, 10));
    let b = render(&forecast(WeatherCondition::Clear, 12.0, 0.0, 10));
    for area in [layout::HIGH, layout::LOW] {
        let pa: Vec<Rgb565> = area.points().map(|p| a.pixel(p)).collect();
        let pb: Vec<Rgb565> = area.points().map(|p| b.pixel(p)).collect();
        assert_eq!(pa, pb, "rounding differs in {area:?}");
    }
}

#[test]
fn different_values_render_differently() {
    let a = render(&forecast(WeatherCondition::Clear, 21.0, 3.0, 10));
    let b = render(&forecast(WeatherCondition::Clear, 22.0, 4.0, 20));
    for area in [layout::HIGH, layout::LOW, layout::PRECIPITATION] {
        let pa: Vec<Rgb565> = area.points().map(|p| a.pixel(p)).collect();
        let pb: Vec<Rgb565> = area.points().map(|p| b.pixel(p)).collect();
        assert_ne!(pa, pb, "value change not visible in {area:?}");
    }
}
