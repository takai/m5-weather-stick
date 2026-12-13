//! Backlight brightness and its PWM duty mapping. Platform-independent.

/// Backlight brightness in percent, 0 (off) to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brightness(u8);

impl Brightness {
    pub const OFF: Self = Self(0);
    pub const FULL: Self = Self(100);

    /// Brightness from a percentage; values above 100 are clamped.
    pub fn from_percent(percent: u8) -> Self {
        Self(percent.min(100))
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    pub fn is_off(self) -> bool {
        self.0 == 0
    }

    /// PWM duty for a channel whose full-on duty is `max_duty`.
    ///
    /// Perceived brightness is roughly quadratic in duty, so the mapping is
    /// `max_duty * (p² + p) / 10100`: approximately quadratic, exact at 0 and
    /// 100, strictly increasing for 13-bit resolution, and never 0 for a
    /// non-zero percentage.
    pub fn duty(self, max_duty: u32) -> u32 {
        let p = u64::from(self.0);
        let duty = u64::from(max_duty) * (p * p + p) / 10_100;
        // Fits: duty <= max_duty because p <= 100.
        let duty = duty as u32;
        if self.0 > 0 && max_duty > 0 {
            duty.max(1)
        } else {
            duty
        }
    }
}

impl Default for Brightness {
    fn default() -> Self {
        Self::FULL
    }
}
