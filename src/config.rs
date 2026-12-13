//! Device configuration model (ADR 0001). Platform-independent.
//!
//! Every field is validated on construction, so any [`Config`] that exists is
//! usable. The Wi-Fi password never appears in `Debug` output or in errors.

pub mod seed;

use std::fmt;

use crate::weather::model::Location;

/// Error returned when a configuration value is invalid. Never contains the
/// rejected value, so it is safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// SSID is empty or longer than 32 bytes.
    InvalidSsid,
    /// Password is not empty, an 8-63 character printable ASCII passphrase,
    /// or a 64-digit hex key.
    InvalidPassword,
    /// Timezone is not a well-formed IANA name.
    InvalidTimezone,
    /// Brightness is outside [`Brightness::MIN`]..=[`Brightness::MAX`].
    InvalidBrightness,
    /// An active-hours bound is not an hour of the day (0-23).
    InvalidActiveHours,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSsid => write!(f, "Wi-Fi SSID must be 1-32 bytes"),
            Self::InvalidPassword => write!(
                f,
                "Wi-Fi password must be empty, 8-63 printable ASCII characters, or 64 hex digits"
            ),
            Self::InvalidTimezone => write!(f, "timezone must be an IANA name such as Asia/Tokyo"),
            Self::InvalidBrightness => write!(
                f,
                "brightness must be {}-{}",
                Brightness::MIN,
                Brightness::MAX
            ),
            Self::InvalidActiveHours => write!(f, "active hours must be 0-23"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Wi-Fi network name and password. `Debug` redacts the password.
#[derive(Clone, PartialEq, Eq)]
pub struct WifiCredentials {
    ssid: String,
    password: String,
}

impl WifiCredentials {
    const MAX_SSID_BYTES: usize = 32;
    const MIN_PASSPHRASE_LEN: usize = 8;
    const MAX_PASSPHRASE_LEN: usize = 63;
    const HEX_KEY_LEN: usize = 64;

    /// An empty password means an open network.
    pub fn new(ssid: &str, password: &str) -> Result<Self, ConfigError> {
        if ssid.is_empty() || ssid.len() > Self::MAX_SSID_BYTES {
            return Err(ConfigError::InvalidSsid);
        }
        if !Self::is_valid_password(password) {
            return Err(ConfigError::InvalidPassword);
        }
        Ok(Self {
            ssid: ssid.to_owned(),
            password: password.to_owned(),
        })
    }

    fn is_valid_password(password: &str) -> bool {
        let len = password.len();
        if len == 0 {
            return true;
        }
        if len == Self::HEX_KEY_LEN {
            return password.bytes().all(|b| b.is_ascii_hexdigit());
        }
        (Self::MIN_PASSPHRASE_LEN..=Self::MAX_PASSPHRASE_LEN).contains(&len)
            && password.bytes().all(|b| (b' '..=b'~').contains(&b))
    }

    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    /// Only for connecting to the network. Never log the returned value.
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for WifiCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WifiCredentials")
            .field("ssid", &self.ssid)
            .field("password", &format_args!("<redacted>"))
            .finish()
    }
}

/// IANA timezone name, such as `Asia/Tokyo`.
///
/// Only the syntax is checked; whether the zone exists is decided by the
/// weather provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimezoneName(String);

impl TimezoneName {
    const MAX_LEN: usize = 64;

    /// Accepts `/`-separated parts of ASCII letters, digits, `_`, `-`, and
    /// `+`, at most 64 bytes in total.
    pub fn new(name: &str) -> Result<Self, ConfigError> {
        let valid_part = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
        };
        if name.len() > Self::MAX_LEN || !name.split('/').all(valid_part) {
            return Err(ConfigError::InvalidTimezone);
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Display brightness level, [`Brightness::MIN`] (dimmest) to
/// [`Brightness::MAX`] (brightest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Brightness(u8);

impl Brightness {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 5;

    pub fn new(level: u8) -> Result<Self, ConfigError> {
        if !(Self::MIN..=Self::MAX).contains(&level) {
            return Err(ConfigError::InvalidBrightness);
        }
        Ok(Self(level))
    }

    pub fn level(self) -> u8 {
        self.0
    }

    /// Next level for button cycling: one brighter, wrapping from
    /// [`Brightness::MAX`] to [`Brightness::MIN`].
    pub fn next(self) -> Self {
        if self.0 >= Self::MAX {
            Self(Self::MIN)
        } else {
            Self(self.0 + 1)
        }
    }
}

/// Local hours during which the display is active: from `start_hour:00`
/// up to, but excluding, `end_hour:00`. The range may wrap past midnight;
/// equal bounds mean always active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActiveHours {
    start_hour: u8,
    end_hour: u8,
}

impl ActiveHours {
    pub fn new(start_hour: u8, end_hour: u8) -> Result<Self, ConfigError> {
        if start_hour > 23 || end_hour > 23 {
            return Err(ConfigError::InvalidActiveHours);
        }
        Ok(Self {
            start_hour,
            end_hour,
        })
    }

    pub fn start_hour(self) -> u8 {
        self.start_hour
    }

    pub fn end_hour(self) -> u8 {
        self.end_hour
    }

    /// Whether the local `hour` (0-23) is active. Values above 23 are never
    /// active.
    pub fn contains(self, hour: u8) -> bool {
        if hour > 23 {
            return false;
        }
        if self.start_hour <= self.end_hour {
            self.start_hour == self.end_hour || (self.start_hour..self.end_hour).contains(&hour)
        } else {
            hour >= self.start_hour || hour < self.end_hour
        }
    }
}

/// Complete device configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    wifi: WifiCredentials,
    location: Location,
    timezone: TimezoneName,
    brightness: Brightness,
    active_hours: ActiveHours,
}

impl Config {
    pub fn new(
        wifi: WifiCredentials,
        location: Location,
        timezone: TimezoneName,
        brightness: Brightness,
        active_hours: ActiveHours,
    ) -> Self {
        Self {
            wifi,
            location,
            timezone,
            brightness,
            active_hours,
        }
    }

    pub fn wifi(&self) -> &WifiCredentials {
        &self.wifi
    }

    pub fn location(&self) -> Location {
        self.location
    }

    pub fn timezone(&self) -> &TimezoneName {
        &self.timezone
    }

    pub fn brightness(&self) -> Brightness {
        self.brightness
    }

    /// This configuration with `brightness` replaced, e.g. after a button
    /// press.
    pub fn with_brightness(self, brightness: Brightness) -> Self {
        Self { brightness, ..self }
    }

    pub fn active_hours(&self) -> ActiveHours {
        self.active_hours
    }
}
