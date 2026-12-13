//! Setup page form: parsing and validation. Platform-independent.
//!
//! The browser posts `application/x-www-form-urlencoded` data. Parsing never
//! fails; [`validate`] turns the raw values into a [`Config`] or reports an
//! error per field. Error messages never contain submitted values.

use std::fmt;

use crate::config::{ActiveHours, Brightness, Config, TimezoneName, WifiCredentials};
use crate::weather::model::Location;

/// Largest accepted request body. A form with every field at its maximum
/// length, fully percent-encoded, stays well below this.
pub const MAX_BODY_BYTES: usize = 2048;

/// Brightness preselected when no configuration is stored.
const DEFAULT_BRIGHTNESS: u8 = 3;

/// A form field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Ssid,
    Password,
    Latitude,
    Longitude,
    Timezone,
    Brightness,
    ActiveStartHour,
    ActiveEndHour,
}

impl Field {
    /// The HTML `name` of the input.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ssid => "ssid",
            Self::Password => "password",
            Self::Latitude => "latitude",
            Self::Longitude => "longitude",
            Self::Timezone => "timezone",
            Self::Brightness => "brightness",
            Self::ActiveStartHour => "active_start_hour",
            Self::ActiveEndHour => "active_end_hour",
        }
    }
}

/// Raw form values. `Debug` redacts the password.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FormInput {
    pub ssid: String,
    /// Empty keeps the stored password for the same SSID (see [`validate`]).
    pub password: String,
    pub latitude: String,
    pub longitude: String,
    pub timezone: String,
    pub brightness: String,
    pub active_start_hour: String,
    pub active_end_hour: String,
}

impl FormInput {
    /// Parses an `application/x-www-form-urlencoded` body. Missing fields
    /// stay empty, unknown fields are ignored, and the first occurrence of a
    /// repeated field wins. Malformed percent escapes are kept literally and
    /// invalid UTF-8 is replaced. Values other than the SSID and password
    /// are trimmed, since spaces can be part of those two.
    pub fn parse(body: &[u8]) -> Self {
        let mut input = Self::default();
        let mut seen = Vec::new();
        for pair in body.split(|&b| b == b'&') {
            let mut parts = pair.splitn(2, |&b| b == b'=');
            let name = decode(parts.next().unwrap_or_default());
            let Some(value) = parts.next() else {
                continue;
            };
            if seen.contains(&name) {
                continue;
            }
            let value = decode(value);
            let slot = match name.as_str() {
                "ssid" => &mut input.ssid,
                "password" => &mut input.password,
                "latitude" => &mut input.latitude,
                "longitude" => &mut input.longitude,
                "timezone" => &mut input.timezone,
                "brightness" => &mut input.brightness,
                "active_start_hour" => &mut input.active_start_hour,
                "active_end_hour" => &mut input.active_end_hour,
                _ => continue,
            };
            *slot = if matches!(name.as_str(), "ssid" | "password") {
                value
            } else {
                value.trim().to_owned()
            };
            seen.push(name);
        }
        input
    }

    /// Values to prefill the form with: the stored configuration, if any,
    /// otherwise defaults. The password is always empty so the stored one is
    /// never sent to the browser.
    pub fn from_config(config: Option<&Config>) -> Self {
        let Some(config) = config else {
            return Self {
                brightness: DEFAULT_BRIGHTNESS.to_string(),
                active_start_hour: "0".into(),
                active_end_hour: "0".into(),
                ..Self::default()
            };
        };
        let location = config.location();
        let hours = config.active_hours();
        Self {
            ssid: config.wifi().ssid().to_owned(),
            password: String::new(),
            latitude: location.latitude().to_string(),
            longitude: location.longitude().to_string(),
            timezone: config.timezone().as_str().to_owned(),
            brightness: config.brightness().level().to_string(),
            active_start_hour: hours.start_hour().to_string(),
            active_end_hour: hours.end_hour().to_string(),
        }
    }
}

impl fmt::Debug for FormInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormInput")
            .field("ssid", &self.ssid)
            .field("password", &format_args!("<redacted>"))
            .field("latitude", &self.latitude)
            .field("longitude", &self.longitude)
            .field("timezone", &self.timezone)
            .field("brightness", &self.brightness)
            .field("active_start_hour", &self.active_start_hour)
            .field("active_end_hour", &self.active_end_hour)
            .finish()
    }
}

/// Validation errors by field, in form order. Messages never contain the
/// submitted values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldErrors(Vec<(Field, String)>);

impl FieldErrors {
    pub fn get(&self, field: Field) -> Option<&str> {
        self.0
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, message)| message.as_str())
    }

    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.0.iter().map(|(field, _)| *field)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn push(&mut self, field: Field, message: impl fmt::Display) {
        self.0.push((field, message.to_string()));
    }
}

/// Validates `input` into a [`Config`], reporting every invalid field.
///
/// An empty password keeps `stored`'s password when the SSID is unchanged,
/// so settings can be edited without retyping it. With a different SSID (or
/// nothing stored), an empty password means an open network: the stored
/// password belongs to the stored network only.
pub fn validate(input: &FormInput, stored: Option<&Config>) -> Result<Config, FieldErrors> {
    let mut errors = FieldErrors::default();

    let password = match stored {
        Some(stored) if input.password.is_empty() && stored.wifi().ssid() == input.ssid => {
            stored.wifi().password()
        }
        _ => input.password.as_str(),
    };
    // Check the SSID and the password separately (each paired with a value
    // valid for the other) so each error lands on its own field.
    let ssid_valid = WifiCredentials::new(&input.ssid, "")
        .map_err(|e| errors.push(Field::Ssid, e))
        .is_ok();
    let password_valid = WifiCredentials::new("-", password)
        .map_err(|e| errors.push(Field::Password, e))
        .is_ok();
    let wifi = if ssid_valid && password_valid {
        WifiCredentials::new(&input.ssid, password).ok()
    } else {
        None
    };

    let latitude = coordinate(&input.latitude, 90.0);
    if latitude.is_none() {
        errors.push(Field::Latitude, "latitude must be a number from -90 to 90");
    }
    let longitude = coordinate(&input.longitude, 180.0);
    if longitude.is_none() {
        errors.push(
            Field::Longitude,
            "longitude must be a number from -180 to 180",
        );
    }
    let location = latitude
        .zip(longitude)
        .and_then(|(lat, lon)| Location::new(lat, lon).ok());

    let timezone = TimezoneName::new(&input.timezone)
        .map_err(|e| errors.push(Field::Timezone, e))
        .ok();

    let brightness = input
        .brightness
        .parse()
        .ok()
        .and_then(|level| Brightness::new(level).ok());
    if brightness.is_none() {
        errors.push(
            Field::Brightness,
            format_args!("brightness must be {}-{}", Brightness::MIN, Brightness::MAX),
        );
    }

    let start = hour(&input.active_start_hour);
    if start.is_none() {
        errors.push(Field::ActiveStartHour, "start hour must be 0-23");
    }
    let end = hour(&input.active_end_hour);
    if end.is_none() {
        errors.push(Field::ActiveEndHour, "end hour must be 0-23");
    }
    let active_hours = start
        .zip(end)
        .and_then(|(start, end)| ActiveHours::new(start, end).ok());

    match (wifi, location, timezone, brightness, active_hours) {
        (Some(wifi), Some(location), Some(timezone), Some(brightness), Some(active_hours))
            if errors.is_empty() =>
        {
            Ok(Config::new(
                wifi,
                location,
                timezone,
                brightness,
                active_hours,
            ))
        }
        _ => Err(errors),
    }
}

/// Parses a finite coordinate within `±limit`.
fn coordinate(text: &str, limit: f64) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && (-limit..=limit).contains(value))
}

/// Parses an hour of the day (0-23).
fn hour(text: &str) -> Option<u8> {
    text.parse().ok().filter(|hour| *hour <= 23)
}

/// Decodes one `application/x-www-form-urlencoded` component: `+` is a
/// space and `%XX` a byte; anything else, including a malformed escape, is
/// kept as is.
fn decode(component: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(component.len());
    let mut i = 0;
    while i < component.len() {
        match component[i] {
            b'+' => bytes.push(b' '),
            b'%' => {
                let escaped = component
                    .get(i + 1..i + 3)
                    .filter(|hex| hex.iter().all(u8::is_ascii_hexdigit))
                    .and_then(|hex| std::str::from_utf8(hex).ok())
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                if let Some(byte) = escaped {
                    bytes.push(byte);
                    i += 2;
                } else {
                    bytes.push(b'%');
                }
            }
            byte => bytes.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
