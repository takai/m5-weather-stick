//! Stored JSON encoding. The serde types are private and mirror the domain
//! models; decoding goes through the domain constructors, so invariants are
//! checked again on load.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::FORMAT_VERSION;
use crate::config::{ActiveHours, Brightness, Config, TimezoneName, WifiCredentials};
use crate::weather::freshness::{RetrievedForecast, Timestamp};
use crate::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    Probability, Timezone, WeatherCondition, WeeklyForecast,
};

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    version: u32,
    data: &'a T,
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

fn encode<T: Serialize>(data: &T) -> anyhow::Result<Vec<u8>> {
    Ok(serde_json::to_vec(&EnvelopeRef {
        version: FORMAT_VERSION,
        data,
    })?)
}

/// The version is checked before the data so an old layout is never
/// misread as the current one.
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let header: Header = serde_json::from_slice(bytes).ok()?;
    if header.version != FORMAT_VERSION {
        return None;
    }
    let envelope: Envelope<T> = serde_json::from_slice(bytes).ok()?;
    Some(envelope.data)
}

#[derive(Serialize, Deserialize)]
struct StoredConfig {
    ssid: String,
    password: String,
    latitude: f64,
    longitude: f64,
    timezone: String,
    brightness: u8,
    active_start_hour: u8,
    active_end_hour: u8,
}

pub(super) fn encode_config(config: &Config) -> anyhow::Result<Vec<u8>> {
    let location = config.location();
    let active_hours = config.active_hours();
    encode(&StoredConfig {
        ssid: config.wifi().ssid().to_owned(),
        password: config.wifi().password().to_owned(),
        latitude: location.latitude(),
        longitude: location.longitude(),
        timezone: config.timezone().as_str().to_owned(),
        brightness: config.brightness().level(),
        active_start_hour: active_hours.start_hour(),
        active_end_hour: active_hours.end_hour(),
    })
}

pub(super) fn decode_config(bytes: &[u8]) -> Option<Config> {
    let stored: StoredConfig = decode(bytes)?;
    Some(Config::new(
        WifiCredentials::new(&stored.ssid, &stored.password).ok()?,
        Location::new(stored.latitude, stored.longitude).ok()?,
        TimezoneName::new(&stored.timezone).ok()?,
        Brightness::new(stored.brightness).ok()?,
        ActiveHours::new(stored.active_start_hour, stored.active_end_hour).ok()?,
    ))
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredCondition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunderstorm,
    Unknown,
}

impl From<WeatherCondition> for StoredCondition {
    fn from(condition: WeatherCondition) -> Self {
        match condition {
            WeatherCondition::Clear => Self::Clear,
            WeatherCondition::PartlyCloudy => Self::PartlyCloudy,
            WeatherCondition::Cloudy => Self::Cloudy,
            WeatherCondition::Fog => Self::Fog,
            WeatherCondition::Drizzle => Self::Drizzle,
            WeatherCondition::Rain => Self::Rain,
            WeatherCondition::Snow => Self::Snow,
            WeatherCondition::Thunderstorm => Self::Thunderstorm,
            WeatherCondition::Unknown => Self::Unknown,
        }
    }
}

impl From<StoredCondition> for WeatherCondition {
    fn from(condition: StoredCondition) -> Self {
        match condition {
            StoredCondition::Clear => Self::Clear,
            StoredCondition::PartlyCloudy => Self::PartlyCloudy,
            StoredCondition::Cloudy => Self::Cloudy,
            StoredCondition::Fog => Self::Fog,
            StoredCondition::Drizzle => Self::Drizzle,
            StoredCondition::Rain => Self::Rain,
            StoredCondition::Snow => Self::Snow,
            StoredCondition::Thunderstorm => Self::Thunderstorm,
            StoredCondition::Unknown => Self::Unknown,
        }
    }
}

/// `[year, month, day]`.
type StoredDate = (u16, u8, u8);
/// `[year, month, day, hour, minute]`.
type StoredDateTime = (u16, u8, u8, u8, u8);

#[derive(Serialize, Deserialize)]
struct StoredHourly {
    time: StoredDateTime,
    condition: StoredCondition,
    temperature: f32,
    probability: u8,
}

#[derive(Serialize, Deserialize)]
struct StoredDaily {
    date: StoredDate,
    condition: StoredCondition,
    high: f32,
    low: f32,
    probability: u8,
}

#[derive(Serialize, Deserialize)]
struct StoredForecast {
    /// Unix seconds of the successful retrieval.
    retrieved_at: i64,
    latitude: f64,
    longitude: f64,
    timezone: String,
    utc_offset_seconds: i32,
    hourly: Vec<StoredHourly>,
    daily: Vec<StoredDaily>,
}

pub(super) fn encode_forecast(forecast: &RetrievedForecast) -> anyhow::Result<Vec<u8>> {
    let snapshot = forecast.snapshot();
    let date = |d: Date| (d.year(), d.month(), d.day());
    encode(&StoredForecast {
        retrieved_at: forecast.retrieved_at().unix_seconds(),
        latitude: snapshot.location().latitude(),
        longitude: snapshot.location().longitude(),
        timezone: snapshot.timezone().name().to_owned(),
        utc_offset_seconds: snapshot.timezone().utc_offset_seconds(),
        hourly: snapshot
            .hourly()
            .iter()
            .map(|entry| {
                let time = entry.time();
                let (year, month, day) = date(time.date());
                StoredHourly {
                    time: (year, month, day, time.hour(), time.minute()),
                    condition: entry.condition().into(),
                    temperature: entry.temperature().value(),
                    probability: entry.precipitation_probability().percent(),
                }
            })
            .collect(),
        daily: snapshot
            .weekly()
            .days()
            .iter()
            .map(|entry| StoredDaily {
                date: date(entry.date()),
                condition: entry.condition().into(),
                high: entry.high().value(),
                low: entry.low().value(),
                probability: entry.precipitation_probability().percent(),
            })
            .collect(),
    })
}

pub(super) fn decode_forecast(bytes: &[u8]) -> Option<RetrievedForecast> {
    let stored: StoredForecast = decode(bytes)?;
    let hourly = stored
        .hourly
        .into_iter()
        .map(|entry| {
            let (year, month, day, hour, minute) = entry.time;
            Some(HourlyForecast::new(
                LocalDateTime::new(Date::new(year, month, day).ok()?, hour, minute).ok()?,
                entry.condition.into(),
                Celsius::new(entry.temperature).ok()?,
                Probability::new(entry.probability).ok()?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let daily = stored
        .daily
        .into_iter()
        .map(|entry| {
            let (year, month, day) = entry.date;
            DailyForecast::new(
                Date::new(year, month, day).ok()?,
                entry.condition.into(),
                Celsius::new(entry.high).ok()?,
                Celsius::new(entry.low).ok()?,
                Probability::new(entry.probability).ok()?,
            )
            .ok()
        })
        .collect::<Option<Vec<_>>>()?;
    let snapshot = ForecastSnapshot::new(
        Location::new(stored.latitude, stored.longitude).ok()?,
        Timezone::new(stored.timezone, stored.utc_offset_seconds).ok()?,
        hourly,
        WeeklyForecast::new(daily).ok()?,
    )
    .ok()?;
    Some(RetrievedForecast::new(
        snapshot,
        Timestamp::from_unix_seconds(stored.retrieved_at)?,
    ))
}
