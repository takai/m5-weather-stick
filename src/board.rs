//! Board: encapsulates display initialization, GPIO, buttons, backlight, and
//! board-specific power management. ESP-IDF only.

use esp_idf_hal::peripherals::Peripherals;

/// Exclusive owner of the M5StickS3 peripherals.
pub struct Board {
    _peripherals: Peripherals,
}

impl Board {
    /// Takes ownership of the chip peripherals. Fails if called twice.
    pub fn take() -> anyhow::Result<Self> {
        Ok(Self {
            _peripherals: Peripherals::take()?,
        })
    }
}
