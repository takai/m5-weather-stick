//! Display power: configured brightness and active display hours.
//! Platform-independent.
//!
//! Outside the configured active hours the display is off; a button press
//! wakes it dimmed for [`WAKE_DURATION_SECONDS`]. Before the local time is
//! known the display stays on. This only controls the backlight: forecast
//! refreshes and network recovery are unaffected.

use super::Uptime;
use crate::board::backlight;
use crate::config::{ActiveHours, Brightness};

/// How long a button press keeps the display on during inactive hours,
/// counted from the last press.
pub const WAKE_DURATION_SECONDS: u64 = 30;

/// Backlight percentage while woken during inactive hours; below the
/// dimmest configurable level.
pub const DIMMED_PERCENT: u8 = 5;

/// Backlight percentage for each configured level, from
/// [`Brightness::MIN`] to [`Brightness::MAX`].
const LEVEL_PERCENTS: [u8; 5] = [10, 25, 45, 70, 100];

const _: () = assert!(LEVEL_PERCENTS.len() == (Brightness::MAX - Brightness::MIN + 1) as usize);
const _: () = assert!(DIMMED_PERCENT > 0 && DIMMED_PERCENT < LEVEL_PERCENTS[0]);

/// What the backlight should show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisplayMode {
    /// Active hours, or local time unknown: the configured brightness.
    On(Brightness),
    /// Woken by a button during inactive hours.
    Dimmed,
    /// Inactive hours.
    Off,
}

/// Backlight brightness for `mode`.
pub fn backlight_brightness(mode: DisplayMode) -> backlight::Brightness {
    let percent = match mode {
        DisplayMode::On(level) => LEVEL_PERCENTS[usize::from(level.level() - Brightness::MIN)],
        DisplayMode::Dimmed => DIMMED_PERCENT,
        DisplayMode::Off => 0,
    };
    backlight::Brightness::from_percent(percent)
}

/// Decides the display mode. `local_hour` is the current local hour (0-23),
/// or `None` while the clock or UTC offset is unknown, which keeps the
/// display on. `woken` means a button press woke the display recently.
pub fn display_mode(
    local_hour: Option<u8>,
    brightness: Brightness,
    active_hours: ActiveHours,
    woken: bool,
) -> DisplayMode {
    match local_hour {
        None => DisplayMode::On(brightness),
        Some(hour) if active_hours.contains(hour) => DisplayMode::On(brightness),
        Some(_) if woken => DisplayMode::Dimmed,
        Some(_) => DisplayMode::Off,
    }
}

/// What the caller should do with a button press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PressOutcome {
    /// The press only woke the display; ignore it otherwise.
    Woke,
    /// The display was visible; perform the button's normal action.
    Handle,
}

/// Display power state: settings plus the temporary wake. Has no side
/// effects; the caller applies [`backlight_brightness`] of [`Self::mode`]
/// and persists brightness changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayPower {
    brightness: Brightness,
    active_hours: ActiveHours,
    /// Uptime at which the current wake ends.
    wake_until: Option<Uptime>,
}

impl DisplayPower {
    pub fn new(brightness: Brightness, active_hours: ActiveHours) -> Self {
        Self {
            brightness,
            active_hours,
            wake_until: None,
        }
    }

    pub fn brightness(&self) -> Brightness {
        self.brightness
    }

    /// Mode at `now` for the given local hour (see [`display_mode`]).
    pub fn mode(&self, local_hour: Option<u8>, now: Uptime) -> DisplayMode {
        let woken = self.wake_until.is_some_and(|until| now < until);
        display_mode(local_hour, self.brightness, self.active_hours, woken)
    }

    /// Registers a button press at `now`. A press while the display is off
    /// wakes it and should be ignored otherwise; a press while woken extends
    /// the wake.
    pub fn press(&mut self, local_hour: Option<u8>, now: Uptime) -> PressOutcome {
        let mode = self.mode(local_hour, now);
        if mode == DisplayMode::On(self.brightness) {
            return PressOutcome::Handle;
        }
        self.wake_until = Some(Uptime::from_seconds(
            now.seconds().saturating_add(WAKE_DURATION_SECONDS),
        ));
        if mode == DisplayMode::Off {
            PressOutcome::Woke
        } else {
            PressOutcome::Handle
        }
    }

    /// Advances to the next brightness level and returns it so the caller
    /// can persist it. While dimmed, the new level applies from the next
    /// active period.
    pub fn cycle_brightness(&mut self) -> Brightness {
        self.brightness = self.brightness.next();
        self.brightness
    }
}

impl Default for DisplayPower {
    /// Settings used without a stored configuration: always on at full
    /// brightness.
    fn default() -> Self {
        let brightness = Brightness::new(Brightness::MAX).expect("MAX is a valid level");
        let always = ActiveHours::new(0, 0).expect("0 is a valid hour");
        Self::new(brightness, always)
    }
}
