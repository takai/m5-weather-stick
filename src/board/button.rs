//! Button debouncing and press classification. Platform-independent.
//!
//! [`Debouncer`] turns raw pin samples into at most one [`ButtonEvent`] per
//! physical press: [`ButtonEvent::LongPress`] as soon as the button has been
//! held for [`LONG_PRESS_DURATION`], otherwise [`ButtonEvent::ShortPress`]
//! on release.

use std::time::Duration;

/// A level change must stay stable this long before it is accepted.
pub const DEBOUNCE_INTERVAL: Duration = Duration::from_millis(20);

/// Holding a button this long (after debouncing) is a long press.
pub const LONG_PRESS_DURATION: Duration = Duration::from_millis(1000);

/// Front-panel buttons of the M5StickS3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// Large button below the screen (KEY1).
    A,
    /// Side button (KEY2).
    B,
}

/// Classified press, delivered once per physical press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonEvent {
    /// Released before [`LONG_PRESS_DURATION`].
    ShortPress,
    /// Held for [`LONG_PRESS_DURATION`]; reported while still held.
    LongPress,
}

/// Debounces one button. `pressed` levels are logical (true = pressed),
/// independent of the pin polarity. `now` is monotonic time since boot.
#[derive(Debug, Clone)]
pub struct Debouncer {
    raw: bool,
    raw_since: Duration,
    stable: bool,
    pressed_at: Duration,
    /// The current press already produced its event, or started before
    /// the debouncer, so its release produces nothing.
    press_consumed: bool,
}

impl Debouncer {
    /// Debouncer for a button that is released at boot.
    pub fn new() -> Self {
        Self::new_with_level(false, Duration::ZERO)
    }

    /// Debouncer starting from the level sampled at `now`. A button already
    /// held at start produces no event for that press.
    pub fn new_with_level(pressed: bool, now: Duration) -> Self {
        Self {
            raw: pressed,
            raw_since: now,
            stable: pressed,
            pressed_at: now,
            press_consumed: pressed,
        }
    }

    /// Feeds one sample and returns the event it completes, if any. Call
    /// periodically, at least twice per [`DEBOUNCE_INTERVAL`] (every 10 ms).
    pub fn update(&mut self, pressed: bool, now: Duration) -> Option<ButtonEvent> {
        if pressed != self.raw {
            self.raw = pressed;
            self.raw_since = now;
            return None;
        }

        if self.raw != self.stable {
            if now.saturating_sub(self.raw_since) < DEBOUNCE_INTERVAL {
                return None;
            }
            self.stable = self.raw;
            if self.stable {
                self.pressed_at = now;
                self.press_consumed = false;
                return None;
            }
            let consumed = std::mem::replace(&mut self.press_consumed, false);
            return (!consumed).then_some(ButtonEvent::ShortPress);
        }

        if self.stable
            && !self.press_consumed
            && now.saturating_sub(self.pressed_at) >= LONG_PRESS_DURATION
        {
            self.press_consumed = true;
            return Some(ButtonEvent::LongPress);
        }
        None
    }
}

impl Default for Debouncer {
    fn default() -> Self {
        Self::new()
    }
}
