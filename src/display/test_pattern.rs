//! Hardware check pattern: verifies panel offsets, orientation, and color
//! order on the device.
//!
//! - A 1-pixel white frame on the outermost pixels; a missing or doubled
//!   edge means the panel offset is wrong.
//! - Corner markers: red top-left, green top-right, blue bottom-left, yellow
//!   bottom-right. Swapped corners mean wrong rotation or mirroring.
//! - Color bars left to right: red, green, blue, cyan, yellow, white. Red and
//!   blue swapped means the RGB/BGR order is wrong; inverted colors mean
//!   the inversion setting is wrong.
//! - A text label, which reads mirrored if the X axis is flipped.

use embedded_graphics::mono_font::ascii::FONT_6X10;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};

use super::{BACKGROUND, SCREEN_SIZE};

/// On-screen regions of the test pattern.
pub mod layout {
    use embedded_graphics::pixelcolor::Rgb565;
    use embedded_graphics::prelude::*;
    use embedded_graphics::primitives::Rectangle;

    use crate::display::SCREEN_SIZE;

    const MARKER: u32 = 20;
    const INSET: i32 = 4;
    const RIGHT: i32 = SCREEN_SIZE.width as i32 - INSET - MARKER as i32;
    const BOTTOM: i32 = SCREEN_SIZE.height as i32 - INSET - MARKER as i32;

    pub const TOP_LEFT: Rectangle =
        Rectangle::new(Point::new(INSET, INSET), Size::new(MARKER, MARKER));
    pub const TOP_RIGHT: Rectangle =
        Rectangle::new(Point::new(RIGHT, INSET), Size::new(MARKER, MARKER));
    pub const BOTTOM_LEFT: Rectangle =
        Rectangle::new(Point::new(INSET, BOTTOM), Size::new(MARKER, MARKER));
    pub const BOTTOM_RIGHT: Rectangle =
        Rectangle::new(Point::new(RIGHT, BOTTOM), Size::new(MARKER, MARKER));

    /// Color bars, drawn left to right with equal widths.
    pub const BARS: [Rgb565; 6] = [
        Rgb565::RED,
        Rgb565::GREEN,
        Rgb565::BLUE,
        Rgb565::CYAN,
        Rgb565::YELLOW,
        Rgb565::WHITE,
    ];
    pub const BAR_AREA: Rectangle = Rectangle::new(Point::new(30, 35), Size::new(180, 45));

    /// Area of the text label.
    pub const LABEL: Rectangle = Rectangle::new(Point::new(30, 90), Size::new(180, 12));
}

const LABEL_TEXT: &str = "M5StickS3 TOP";

/// Draws the test pattern over the whole screen.
pub fn draw_test_pattern<D>(target: &mut D) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    target.clear(BACKGROUND)?;

    Rectangle::new(Point::zero(), SCREEN_SIZE)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 1))
        .draw(target)?;

    for (area, color) in [
        (layout::TOP_LEFT, Rgb565::RED),
        (layout::TOP_RIGHT, Rgb565::GREEN),
        (layout::BOTTOM_LEFT, Rgb565::BLUE),
        (layout::BOTTOM_RIGHT, Rgb565::YELLOW),
    ] {
        target.fill_solid(&area, color)?;
    }

    let bar_width = layout::BAR_AREA.size.width / layout::BARS.len() as u32;
    for (i, color) in layout::BARS.iter().enumerate() {
        let offset = Point::new((i as u32 * bar_width) as i32, 0);
        let bar = Rectangle::new(
            layout::BAR_AREA.top_left + offset,
            Size::new(bar_width, layout::BAR_AREA.size.height),
        );
        target.fill_solid(&bar, *color)?;
    }

    let style = TextStyleBuilder::new()
        .alignment(Alignment::Center)
        .baseline(Baseline::Top)
        .build();
    let anchor = Point::new(layout::LABEL.center().x, layout::LABEL.top_left.y);
    Text::with_text_style(
        LABEL_TEXT,
        anchor,
        MonoTextStyle::new(&FONT_6X10, Rgb565::WHITE),
        style,
    )
    .draw(target)?;

    Ok(())
}
