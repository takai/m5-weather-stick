//! SoftAP setup mode (ADR 0001). Platform-independent.
//!
//! The device enters setup mode when no Wi-Fi credentials are stored, when
//! the stored network fails to connect [`CONNECT_RETRY_BUDGET`] times in a
//! row after boot, or on a long button press. Setup mode always runs from a
//! fresh boot: runtime triggers ([`EntryTrigger`]) store a request and reboot,
//! and [`boot_mode`] picks it up. A [`SetupSession`] ends after
//! [`INACTIVITY_TIMEOUT_SECONDS`] without activity or after a successful
//! save; the caller then reboots into normal operation. The setup page's
//! form handling lives in [`form`] and its HTML in [`page`].

pub mod form;
pub mod page;

use std::fmt;
use std::time::Duration;

use crate::app::Uptime;

/// Consecutive failed connection attempts to the stored network, before the
/// first successful connection since boot, that enter setup mode. With the
/// worker's 15 s + 15 s attempt bounds and 2 s doubling backoff this takes at
/// most about three minutes.
pub const CONNECT_RETRY_BUDGET: u32 = 5;
const _: () = assert!(CONNECT_RETRY_BUDGET > 0);

/// Minimum button hold time that enters setup mode.
pub const LONG_PRESS: Duration = Duration::from_secs(3);

/// Setup mode ends after this long without activity.
pub const INACTIVITY_TIMEOUT_SECONDS: u64 = 10 * 60;

/// Length of the generated SoftAP passphrase.
pub const PASSPHRASE_LEN: usize = 12;

/// Characters used in passphrases: lowercase letters and digits without the
/// easily confused `0`, `1`, `i`, `l`, and `o`. 12 characters give about
/// 59 bits of entropy.
pub const PASSPHRASE_ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";

/// SoftAP SSID prefix; the last two MAC bytes follow in hex.
pub const SSID_PREFIX: &str = "WeatherStick-";

/// Why setup mode was entered. Safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryReason {
    /// No configuration (and so no Wi-Fi credentials) is stored.
    NoCredentials,
    /// A runtime trigger requested setup mode before rebooting.
    Requested,
    /// The stored network failed to connect within the retry budget.
    ConnectionFailed,
    /// The button was held for at least [`LONG_PRESS`].
    LongPress,
}

/// What to run after boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BootMode {
    Normal,
    Setup(EntryReason),
}

/// Decides the boot mode from whether Wi-Fi credentials are stored and
/// whether setup mode was requested before the last reboot.
pub fn boot_mode(has_credentials: bool, setup_requested: bool) -> BootMode {
    if !has_credentials {
        BootMode::Setup(EntryReason::NoCredentials)
    } else if setup_requested {
        BootMode::Setup(EntryReason::Requested)
    } else {
        BootMode::Normal
    }
}

/// Input to [`EntryTrigger`] during normal operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerEvent {
    /// Connected to the stored network.
    Connected,
    /// A connection attempt to the stored network failed.
    ConnectFailed,
    /// The button has been held this long; report it while held.
    ButtonHeld(Duration),
}

/// Detects runtime conditions that enter setup mode.
///
/// Connection failures count only until the first successful connection
/// since boot, so a temporary outage of a known-good network keeps showing
/// the cached forecast instead of switching to setup mode.
#[derive(Debug, Clone, Default)]
pub struct EntryTrigger {
    consecutive_failures: u32,
    connected_once: bool,
}

impl EntryTrigger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the reason to enter setup mode, if `event` calls for it.
    pub fn handle(&mut self, event: TriggerEvent) -> Option<EntryReason> {
        match event {
            TriggerEvent::Connected => {
                self.connected_once = true;
                self.consecutive_failures = 0;
                None
            }
            TriggerEvent::ConnectFailed => {
                if self.connected_once {
                    return None;
                }
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                (self.consecutive_failures >= CONNECT_RETRY_BUDGET)
                    .then_some(EntryReason::ConnectionFailed)
            }
            TriggerEvent::ButtonHeld(held) => {
                (held >= LONG_PRESS).then_some(EntryReason::LongPress)
            }
        }
    }
}

/// Input to [`SetupSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// A client used the setup page.
    Activity,
    /// Number of stations associated with the SoftAP. A rise (a station
    /// joined) counts as activity; an idle associated station does not.
    StationCount(usize),
    /// The configuration was saved successfully.
    Saved,
    /// Periodic wake-up.
    Tick,
}

/// Why the session ended. The caller reboots in either case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionExit {
    Saved,
    InactivityTimeout,
}

/// One setup-mode session, from SoftAP start to exit.
#[derive(Debug, Clone)]
pub struct SetupSession {
    last_activity: Uptime,
    stations: usize,
    exit: Option<SessionExit>,
}

impl SetupSession {
    pub fn new(now: Uptime) -> Self {
        Self {
            last_activity: now,
            stations: 0,
            exit: None,
        }
    }

    /// Uptime at which the session times out without further activity.
    pub fn deadline(&self) -> Uptime {
        Uptime::from_seconds(
            self.last_activity
                .seconds()
                .saturating_add(INACTIVITY_TIMEOUT_SECONDS),
        )
    }

    /// Applies `event` at `now` and returns why the session ended, if it has.
    /// Once ended, the session stays ended.
    pub fn handle(&mut self, event: SessionEvent, now: Uptime) -> Option<SessionExit> {
        if self.exit.is_some() {
            return self.exit;
        }
        if now >= self.deadline() {
            self.exit = Some(SessionExit::InactivityTimeout);
            return self.exit;
        }
        match event {
            SessionEvent::Activity => self.last_activity = now,
            SessionEvent::StationCount(count) => {
                if count > self.stations {
                    self.last_activity = now;
                }
                self.stations = count;
            }
            SessionEvent::Saved => self.exit = Some(SessionExit::Saved),
            SessionEvent::Tick => {}
        }
        self.exit
    }
}

/// Per-session WPA2 passphrase for the SoftAP. Shown on screen only; `Debug`
/// redacts it, so never log [`Passphrase::as_str`].
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(String);

impl Passphrase {
    /// Generates [`PASSPHRASE_LEN`] characters from [`PASSPHRASE_ALPHABET`]
    /// using uniformly distributed values from `random` (on the device, the
    /// hardware RNG). Values that would bias the result are discarded.
    pub fn generate(mut random: impl FnMut() -> u32) -> Self {
        let size = PASSPHRASE_ALPHABET.len() as u64;
        // Largest multiple of `size` not above 2^32; values from it up are
        // in an incomplete block and would favor the first characters.
        let limit = (1u64 << 32) / size * size;
        let mut text = String::with_capacity(PASSPHRASE_LEN);
        while text.len() < PASSPHRASE_LEN {
            let value = u64::from(random());
            if value < limit {
                text.push(char::from(PASSPHRASE_ALPHABET[(value % size) as usize]));
            }
        }
        Self(text)
    }

    /// Only for the SoftAP configuration and the setup screen.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Passphrase(<redacted>)")
    }
}

/// SoftAP SSID for a device with the given SoftAP MAC address, e.g.
/// `WeatherStick-AB0F`. The MAC suffix tells nearby devices apart.
pub fn ap_ssid(mac: [u8; 6]) -> String {
    format!("{SSID_PREFIX}{:02X}{:02X}", mac[4], mac[5])
}
