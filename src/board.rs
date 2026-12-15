//! Board: encapsulates display initialization, GPIO, buttons, backlight, and
//! board-specific power management.
//!
//! [`button`], [`backlight`], and [`pmic`] hold the platform-independent
//! logic (debouncing, brightness mapping, PMIC init sequence) and compile on
//! the host. The M5StickS3 drivers that use them are compiled only for
//! ESP-IDF.

pub mod backlight;
pub mod button;
pub mod pmic;

#[cfg(target_os = "espidf")]
mod m5sticks3;

#[cfg(target_os = "espidf")]
pub use m5sticks3::{Backlight, Board, Buttons, Display};
