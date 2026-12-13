//! Setup-mode screen: what a phone needs to join the SoftAP and open the
//! setup page.
//!
//! ```text
//! +----------------------------------------+
//! |              Wi-Fi setup               |
//! |                Network                 |
//! |           WeatherStick-AB0F            |
//! |                Password                |
//! |              k7m3qz9wfh2x              |
//! |               Then open                |
//! |          http://192.168.71.1           |
//! +----------------------------------------+
//! ```

use std::fmt;

use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_9X15_BOLD};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::{draw_centered, BACKGROUND, HIGH_COLOR, TEXT};

/// Values shown on the setup screen. `Debug` redacts the passphrase.
#[derive(Clone, Copy)]
pub struct SetupInfo<'a> {
    /// SoftAP network name.
    pub ssid: &'a str,
    /// SoftAP WPA2 passphrase.
    pub passphrase: &'a str,
    /// Setup page URL, e.g. `http://192.168.71.1`.
    pub address: &'a str,
}

impl fmt::Debug for SetupInfo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SetupInfo")
            .field("ssid", &self.ssid)
            .field("passphrase", &format_args!("<redacted>"))
            .field("address", &self.address)
            .finish()
    }
}

/// Screen regions. Each element is drawn entirely inside its region; values
/// too long for their region are clipped. Regions are disjoint and on
/// screen.
pub mod layout {
    use embedded_graphics::geometry::{Point, Size};
    use embedded_graphics::primitives::Rectangle;

    use crate::display::SCREEN_SIZE;

    const MARGIN: u32 = 4;
    const LABEL_HEIGHT: u32 = 10;
    const VALUE_HEIGHT: u32 = 15;
    /// Vertical distance between label/value groups.
    const GROUP_STEP: i32 = 38;
    const FIRST_GROUP: i32 = 24;

    /// "Wi-Fi setup".
    pub const TITLE: Rectangle = row(3, VALUE_HEIGHT);
    /// "Network" caption.
    pub const SSID_LABEL: Rectangle = label(0);
    /// SoftAP SSID.
    pub const SSID: Rectangle = value(0);
    /// "Password" caption.
    pub const PASSPHRASE_LABEL: Rectangle = label(1);
    /// SoftAP passphrase.
    pub const PASSPHRASE: Rectangle = value(1);
    /// "Then open" caption.
    pub const ADDRESS_LABEL: Rectangle = label(2);
    /// Setup page URL.
    pub const ADDRESS: Rectangle = value(2);

    const fn label(group: i32) -> Rectangle {
        row(FIRST_GROUP + group * GROUP_STEP, LABEL_HEIGHT)
    }

    const fn value(group: i32) -> Rectangle {
        row(
            FIRST_GROUP + group * GROUP_STEP + LABEL_HEIGHT as i32 + 1,
            VALUE_HEIGHT,
        )
    }

    const fn row(top: i32, height: u32) -> Rectangle {
        Rectangle::new(
            Point::new(MARGIN as i32, top),
            Size::new(SCREEN_SIZE.width - 2 * MARGIN, height),
        )
    }
}

const LABEL_COLOR: Rgb565 = Rgb565::new(20, 40, 20);

/// Clears `target` and draws the setup screen.
pub fn draw_setup<D>(target: &mut D, info: &SetupInfo<'_>) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;
    let title = MonoTextStyle::new(&FONT_9X15_BOLD, TEXT);
    let label = MonoTextStyle::new(&FONT_6X10, LABEL_COLOR);
    let value = MonoTextStyle::new(&FONT_9X15_BOLD, TEXT);
    let secret = MonoTextStyle::new(&FONT_9X15_BOLD, HIGH_COLOR);

    let items = [
        ("Wi-Fi setup", layout::TITLE, title),
        ("Network", layout::SSID_LABEL, label),
        (info.ssid, layout::SSID, value),
        ("Password", layout::PASSPHRASE_LABEL, label),
        (info.passphrase, layout::PASSPHRASE, secret),
        ("Then open", layout::ADDRESS_LABEL, label),
        (info.address, layout::ADDRESS, value),
    ];
    for (text, area, style) in items {
        draw_clipped(target, text, &area, style)?;
    }
    Ok(())
}

/// Draws `text` centered in `area`, discarding anything outside it.
fn draw_clipped<D>(
    target: &mut D,
    text: &str,
    area: &Rectangle,
    style: MonoTextStyle<'_, Rgb565>,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_centered(&mut target.clipped(area), text, area, style)
}
