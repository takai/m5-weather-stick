//! Development-only build-time defaults (ADR 0001).
//!
//! An optional, gitignored `config.toml` is embedded at build time and
//! seeds storage on first boot when no configuration is stored. Errors never
//! contain values from the file, so they are safe to log.

use std::fmt;

use serde::Deserialize;

use super::{ActiveHours, Brightness, Config, ConfigError, TimezoneName, WifiCredentials};
use crate::storage::{KeyValueStore, Storage};
use crate::weather::model::Location;

/// Why `config.toml` was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedError {
    /// Not valid TOML, or a field is missing, unknown, or of the wrong type.
    /// Details are dropped because parser messages quote the input.
    Syntax,
    /// Latitude or longitude is out of range.
    InvalidLocation,
    /// A value failed validation.
    Invalid(ConfigError),
}

impl fmt::Display for SeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax => write!(
                f,
                "config.toml is not valid TOML or has a missing, unknown, or mistyped field"
            ),
            Self::InvalidLocation => {
                write!(f, "latitude must be -90 to 90 and longitude -180 to 180")
            }
            Self::Invalid(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SeedError {}

impl From<ConfigError> for SeedError {
    fn from(e: ConfigError) -> Self {
        Self::Invalid(e)
    }
}

/// Result of [`seed_storage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedOutcome {
    /// No `config.toml` was embedded.
    NotProvided,
    /// A configuration entry is already stored (readable or not); it is kept.
    AlreadyConfigured,
    /// The embedded configuration was stored.
    Seeded,
    /// The embedded configuration is invalid; nothing was stored.
    Rejected(SeedError),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SeedFile {
    wifi: WifiSection,
    location: LocationSection,
    display: DisplaySection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WifiSection {
    ssid: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocationSection {
    latitude: f64,
    longitude: f64,
    timezone: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisplaySection {
    brightness: u8,
    active_start_hour: u8,
    active_end_hour: u8,
}

/// Parses and validates the contents of `config.toml`.
pub fn parse(toml: &str) -> Result<Config, SeedError> {
    let file: SeedFile = toml::from_str(toml).map_err(|_| SeedError::Syntax)?;
    Ok(Config::new(
        WifiCredentials::new(&file.wifi.ssid, &file.wifi.password)?,
        Location::new(file.location.latitude, file.location.longitude)
            .map_err(|_| SeedError::InvalidLocation)?,
        TimezoneName::new(&file.location.timezone)?,
        Brightness::new(file.display.brightness)?,
        ActiveHours::new(file.display.active_start_hour, file.display.active_end_hour)?,
    ))
}

/// Stores the configuration from `seed` unless a configuration entry already
/// exists. A stored entry always wins, even an unreadable one (e.g. from a
/// newer format version), so settings saved later (e.g. from the setup page)
/// are never overwritten. Errors only on backend failures.
pub fn seed_storage<S: KeyValueStore>(
    storage: &mut Storage<S>,
    seed: Option<&str>,
) -> anyhow::Result<SeedOutcome> {
    if storage.has_config_entry()? {
        return Ok(SeedOutcome::AlreadyConfigured);
    }
    let Some(seed) = seed else {
        return Ok(SeedOutcome::NotProvided);
    };
    match parse(seed) {
        Ok(config) => {
            storage.save_config(&config)?;
            Ok(SeedOutcome::Seeded)
        }
        Err(e) => Ok(SeedOutcome::Rejected(e)),
    }
}
