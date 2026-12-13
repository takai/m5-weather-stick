//! Host tests for the setup-mode screen, rendered to an in-memory
//! framebuffer.

mod common;

use common::{
    assert_drawn_within, assert_regions_filled, assert_regions_on_screen_and_disjoint, Framebuffer,
};
use embedded_graphics::primitives::Rectangle;
use weather_stick::display::setup::{draw_setup, layout, SetupInfo};

const INFO: SetupInfo<'static> = SetupInfo {
    ssid: "WeatherStick-AB0F",
    passphrase: "k7m3qz9wfh2x",
    address: "http://192.168.71.1",
};

fn render(info: &SetupInfo<'_>) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_setup(&mut fb, info).unwrap();
    fb
}

fn regions() -> Vec<(String, Rectangle)> {
    vec![
        ("title".into(), layout::TITLE),
        ("ssid label".into(), layout::SSID_LABEL),
        ("ssid".into(), layout::SSID),
        ("passphrase label".into(), layout::PASSPHRASE_LABEL),
        ("passphrase".into(), layout::PASSPHRASE),
        ("address label".into(), layout::ADDRESS_LABEL),
        ("address".into(), layout::ADDRESS),
    ]
}

#[test]
fn debug_output_redacts_the_passphrase() {
    let debug = format!("{INFO:?}");
    assert!(!debug.contains(INFO.passphrase), "{debug}");
    assert!(debug.contains(INFO.ssid), "{debug}");
}

#[test]
fn layout_regions_are_on_screen_and_disjoint() {
    assert_regions_on_screen_and_disjoint(&regions());
}

#[test]
fn renders_every_element_within_its_region() {
    let fb = render(&INFO);
    assert_drawn_within(&fb, &regions(), "typical");
    assert_regions_filled(&fb, &regions(), "typical");
}

#[test]
fn longest_values_fit_their_regions() {
    let info = SetupInfo {
        ssid: "WeatherStick-FFFF",
        passphrase: "wwwwwwwwwwww",
        address: "http://255.255.255.255",
    };
    let fb = render(&info);
    assert_drawn_within(&fb, &regions(), "longest");
    assert_regions_filled(&fb, &regions(), "longest");
}

#[test]
fn overlong_values_are_clipped_to_their_regions() {
    let long = "W".repeat(64);
    let info = SetupInfo {
        ssid: &long,
        passphrase: &long,
        address: &long,
    };
    assert_drawn_within(&render(&info), &regions(), "overlong");
}

#[test]
fn each_value_is_visible() {
    let base = render(&INFO);
    let cases = [
        (
            layout::SSID,
            SetupInfo {
                ssid: "WeatherStick-0000",
                ..INFO
            },
        ),
        (
            layout::PASSPHRASE,
            SetupInfo {
                passphrase: "aaaaaaaaaaaa",
                ..INFO
            },
        ),
        (
            layout::ADDRESS,
            SetupInfo {
                address: "http://10.0.0.1",
                ..INFO
            },
        ),
    ];
    for (area, info) in cases {
        let changed = render(&info);
        assert_ne!(
            base.area_pixels(&area),
            changed.area_pixels(&area),
            "change not visible in {area:?}"
        );
        for (name, other) in regions() {
            if other != area {
                assert_eq!(
                    base.area_pixels(&other),
                    changed.area_pixels(&other),
                    "{name} changed"
                );
            }
        }
    }
}
