//! Board: encapsulates display initialization, GPIO, buttons, backlight, and
//! board-specific power management. ESP-IDF only.

use esp_idf_hal::modem::Modem;
use esp_idf_hal::peripheral::Peripheral;
use esp_idf_hal::peripherals::Peripherals;

/// Exclusive owner of the M5StickS3 peripherals.
pub struct Board {
    peripherals: Peripherals,
    modem_taken: bool,
}

impl Board {
    /// Takes ownership of the chip peripherals. Fails if called twice.
    pub fn take() -> anyhow::Result<Self> {
        Ok(Self {
            peripherals: Peripherals::take()?,
            modem_taken: false,
        })
    }

    /// Hands the radio modem to the network stack. Returns `None` after the
    /// first call.
    pub fn take_modem(&mut self) -> Option<Modem> {
        if self.modem_taken {
            return None;
        }
        self.modem_taken = true;
        // SAFETY: the board never uses its own modem field, and the flag
        // above ensures only one handle is ever given out.
        Some(unsafe { self.peripherals.modem.clone_unchecked() })
    }
}
