//! Open-Meteo forecast API: request URL and response parsing.
//!
//! Response types mirror Open-Meteo's JSON and stay private to this module;
//! callers only see the domain models in [`super::model`]. A response is
//! either converted completely or rejected; no partial forecast is produced.

use std::fmt;

use serde::Deserialize;

use super::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    ModelError, Probability, Timezone, WeatherCondition, WeeklyForecast,
};

const BASE_URL: &str = "https://api.open-meteo.com/v1/forecast";
const DAILY_FIELDS: &str =
    "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max";
const HOURLY_FIELDS: &str = "weather_code,temperature_2m,precipitation_probability";

/// Number of daily forecasts requested, starting today.
pub const FORECAST_DAYS: u8 = 7;
/// Number of hourly forecasts requested, starting at the current hour.
pub const FORECAST_HOURS: u8 = 24;

/// Plausible temperature range in °C (slightly wider than recorded extremes).
const MIN_CELSIUS: f64 = -90.0;
const MAX_CELSIUS: f64 = 60.0;
/// WMO weather interpretation codes are 0-99.
const MAX_WMO_CODE: u8 = 99;

/// Error returned when a response cannot be converted into a forecast.
#[derive(Debug)]
pub enum ParseError {
    /// Body is not valid JSON, is truncated, lacks a required field, or has a
    /// value of the wrong type.
    Json(serde_json::Error),
    /// Open-Meteo returned an error object with this reason.
    Provider(String),
    /// A series (`hourly` or `daily`) contains no entries.
    Empty { series: &'static str },
    /// An array's length differs from its series' `time` array.
    LengthMismatch {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    /// An array entry is `null`.
    MissingValue { field: &'static str, index: usize },
    /// An array entry is outside its plausible range.
    OutOfRange { field: &'static str, index: usize },
    /// A timestamp is not `YYYY-MM-DD` / `YYYY-MM-DDTHH:MM` or is not a valid
    /// date or time.
    InvalidTime { field: &'static str, index: usize },
    /// Values violate a domain model invariant.
    Model(ModelError),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "invalid forecast JSON: {e}"),
            Self::Provider(reason) => write!(f, "Open-Meteo error: {reason}"),
            Self::Empty { series } => write!(f, "{series} forecast is empty"),
            Self::LengthMismatch {
                field,
                expected,
                actual,
            } => write!(f, "{field} has {actual} values, expected {expected}"),
            Self::MissingValue { field, index } => write!(f, "{field}[{index}] is null"),
            Self::OutOfRange { field, index } => write!(f, "{field}[{index}] is out of range"),
            Self::InvalidTime { field, index } => {
                write!(f, "{field}[{index}] is not a valid timestamp")
            }
            Self::Model(e) => write!(f, "invalid forecast: {e}"),
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::Model(e) => Some(e),
            _ => None,
        }
    }
}

impl From<ModelError> for ParseError {
    fn from(e: ModelError) -> Self {
        Self::Model(e)
    }
}

/// Builds the forecast request URL for `location` with times and dates in
/// `timezone` (an IANA name such as `Asia/Tokyo`, or `auto`).
pub fn forecast_url(location: Location, timezone: &str) -> String {
    format!(
        "{BASE_URL}?latitude={}&longitude={}&daily={DAILY_FIELDS}&hourly={HOURLY_FIELDS}\
         &timezone={}&forecast_days={FORECAST_DAYS}&forecast_hours={FORECAST_HOURS}",
        location.latitude(),
        location.longitude(),
        percent_encode(timezone),
    )
}

/// Parses an Open-Meteo forecast response body built from [`forecast_url`].
pub fn parse_forecast(body: &[u8]) -> Result<ForecastSnapshot, ParseError> {
    if let Ok(error) = serde_json::from_slice::<ErrorResponse>(body) {
        if error.error {
            return Err(ParseError::Provider(error.reason));
        }
    }
    let response: Response = serde_json::from_slice(body).map_err(ParseError::Json)?;
    response.into_snapshot()
}

/// Maps a WMO weather interpretation code to a condition. Codes Open-Meteo
/// does not document map to [`WeatherCondition::Unknown`].
pub fn condition_from_wmo(code: u8) -> WeatherCondition {
    match code {
        0 | 1 => WeatherCondition::Clear,
        2 => WeatherCondition::PartlyCloudy,
        3 => WeatherCondition::Cloudy,
        45 | 48 => WeatherCondition::Fog,
        51 | 53 | 55 | 56 | 57 => WeatherCondition::Drizzle,
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => WeatherCondition::Rain,
        71 | 73 | 75 | 77 | 85 | 86 => WeatherCondition::Snow,
        95 | 96 | 99 => WeatherCondition::Thunderstorm,
        _ => WeatherCondition::Unknown,
    }
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: bool,
    reason: String,
}

#[derive(Deserialize)]
struct Response {
    latitude: f64,
    longitude: f64,
    utc_offset_seconds: i32,
    timezone: String,
    hourly: HourlySeries,
    daily: DailySeries,
}

#[derive(Deserialize)]
struct HourlySeries {
    time: Vec<String>,
    weather_code: Vec<Option<i64>>,
    temperature_2m: Vec<Option<f64>>,
    precipitation_probability: Vec<Option<i64>>,
}

#[derive(Deserialize)]
struct DailySeries {
    time: Vec<String>,
    weather_code: Vec<Option<i64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<i64>>,
}

impl Response {
    fn into_snapshot(self) -> Result<ForecastSnapshot, ParseError> {
        let location = Location::new(self.latitude, self.longitude)?;
        let timezone = Timezone::new(self.timezone, self.utc_offset_seconds)?;
        let hourly = self.hourly.into_forecasts()?;
        let weekly = WeeklyForecast::new(self.daily.into_forecasts()?)?;
        Ok(ForecastSnapshot::new(location, timezone, hourly, weekly)?)
    }
}

impl HourlySeries {
    fn into_forecasts(self) -> Result<Vec<HourlyForecast>, ParseError> {
        check_lengths(
            "hourly",
            self.time.len(),
            &[
                ("hourly.weather_code", self.weather_code.len()),
                ("hourly.temperature_2m", self.temperature_2m.len()),
                (
                    "hourly.precipitation_probability",
                    self.precipitation_probability.len(),
                ),
            ],
        )?;
        self.time
            .iter()
            .enumerate()
            .map(|(i, time)| {
                Ok(HourlyForecast::new(
                    parse_date_time(time).ok_or(ParseError::InvalidTime {
                        field: "hourly.time",
                        index: i,
                    })?,
                    condition(&self.weather_code, "hourly.weather_code", i)?,
                    temperature(&self.temperature_2m, "hourly.temperature_2m", i)?,
                    probability(
                        &self.precipitation_probability,
                        "hourly.precipitation_probability",
                        i,
                    )?,
                ))
            })
            .collect()
    }
}

impl DailySeries {
    fn into_forecasts(self) -> Result<Vec<DailyForecast>, ParseError> {
        check_lengths(
            "daily",
            self.time.len(),
            &[
                ("daily.weather_code", self.weather_code.len()),
                ("daily.temperature_2m_max", self.temperature_2m_max.len()),
                ("daily.temperature_2m_min", self.temperature_2m_min.len()),
                (
                    "daily.precipitation_probability_max",
                    self.precipitation_probability_max.len(),
                ),
            ],
        )?;
        self.time
            .iter()
            .enumerate()
            .map(|(i, date)| {
                Ok(DailyForecast::new(
                    parse_date(date).ok_or(ParseError::InvalidTime {
                        field: "daily.time",
                        index: i,
                    })?,
                    condition(&self.weather_code, "daily.weather_code", i)?,
                    temperature(&self.temperature_2m_max, "daily.temperature_2m_max", i)?,
                    temperature(&self.temperature_2m_min, "daily.temperature_2m_min", i)?,
                    probability(
                        &self.precipitation_probability_max,
                        "daily.precipitation_probability_max",
                        i,
                    )?,
                )?)
            })
            .collect()
    }
}

/// Requires a non-empty series whose arrays all match the `time` length.
fn check_lengths(
    series: &'static str,
    expected: usize,
    fields: &[(&'static str, usize)],
) -> Result<(), ParseError> {
    if expected == 0 {
        return Err(ParseError::Empty { series });
    }
    match fields.iter().find(|(_, actual)| *actual != expected) {
        Some(&(field, actual)) => Err(ParseError::LengthMismatch {
            field,
            expected,
            actual,
        }),
        None => Ok(()),
    }
}

fn value<T: Copy>(
    values: &[Option<T>],
    field: &'static str,
    index: usize,
) -> Result<T, ParseError> {
    values[index].ok_or(ParseError::MissingValue { field, index })
}

fn condition(
    values: &[Option<i64>],
    field: &'static str,
    index: usize,
) -> Result<WeatherCondition, ParseError> {
    let code = value(values, field, index)?;
    u8::try_from(code)
        .ok()
        .filter(|&code| code <= MAX_WMO_CODE)
        .map(condition_from_wmo)
        .ok_or(ParseError::OutOfRange { field, index })
}

fn temperature(
    values: &[Option<f64>],
    field: &'static str,
    index: usize,
) -> Result<Celsius, ParseError> {
    let celsius = value(values, field, index)?;
    if !(MIN_CELSIUS..=MAX_CELSIUS).contains(&celsius) {
        return Err(ParseError::OutOfRange { field, index });
    }
    Ok(Celsius::new(celsius as f32)?)
}

fn probability(
    values: &[Option<i64>],
    field: &'static str,
    index: usize,
) -> Result<Probability, ParseError> {
    let percent = value(values, field, index)?;
    u8::try_from(percent)
        .ok()
        .and_then(|percent| Probability::new(percent).ok())
        .ok_or(ParseError::OutOfRange { field, index })
}

/// Parses `YYYY-MM-DD`.
fn parse_date(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = digits(&b[0..4])?;
    let month = digits(&b[5..7])?;
    let day = digits(&b[8..10])?;
    Date::new(year, u8::try_from(month).ok()?, u8::try_from(day).ok()?).ok()
}

/// Parses `YYYY-MM-DDTHH:MM`.
fn parse_date_time(s: &str) -> Option<LocalDateTime> {
    let b = s.as_bytes();
    if b.len() != 16 || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    let date = parse_date(s.get(..10)?)?;
    let hour = digits(&b[11..13])?;
    let minute = digits(&b[14..16])?;
    LocalDateTime::new(date, u8::try_from(hour).ok()?, u8::try_from(minute).ok()?).ok()
}

/// Parses ASCII decimal digits (at most 4).
fn digits(b: &[u8]) -> Option<u16> {
    b.iter().try_fold(0u16, |acc, &c| {
        c.is_ascii_digit().then(|| acc * 10 + u16::from(c - b'0'))
    })
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
