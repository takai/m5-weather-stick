//! Board: encapsulates display initialization, GPIO, buttons, backlight, and
//! board-specific power management.
//!
//! [`button`] and [`backlight`] hold the platform-independent logic
//! (debouncing, brightness mapping) and compile on the host. The M5StickS3
//! drivers that use them are compiled only for ESP-IDF.

pub mod backlight;
pub mod button;

#[cfg(target_os = "espidf")]
mod m5sticks3;

#[cfg(target_os = "espidf")]
pub use m5sticks3::{Backlight, Board, Buttons, Display};
