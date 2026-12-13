//! Forecast domain models.
//!
//! These types are independent of ESP-IDF and of the weather provider's JSON
//! format. Constructors validate invariants, so any value that exists is
//! consistent. Converting provider responses into these types is the parser's
//! job.

use std::fmt;

/// Error returned when a domain value violates an invariant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Precipitation probability above 100 percent.
    ProbabilityOutOfRange(u8),
    /// Temperature is NaN or infinite.
    NonFiniteTemperature,
    /// Daily high temperature is below the daily low.
    HighBelowLow,
    /// Calendar date does not exist.
    InvalidDate { year: u16, month: u8, day: u8 },
    /// Time of day outside 00:00-23:59.
    InvalidTime { hour: u8, minute: u8 },
    /// Latitude outside -90..=90 or longitude outside -180..=180.
    InvalidLocation,
    /// Timezone name is blank or UTC offset is outside +/-18 hours.
    InvalidTimezone,
    /// Daily forecasts are not in strictly ascending date order.
    DailyNotAscending,
    /// Hourly forecasts are not in strictly ascending time order.
    HourlyNotAscending,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProbabilityOutOfRange(value) => {
                write!(f, "precipitation probability {value} is outside 0-100")
            }
            Self::NonFiniteTemperature => write!(f, "temperature is not a finite number"),
            Self::HighBelowLow => write!(f, "high temperature is below low temperature"),
            Self::InvalidDate { year, month, day } => {
                write!(f, "invalid date {year:04}-{month:02}-{day:02}")
            }
            Self::InvalidTime { hour, minute } => {
                write!(f, "invalid time {hour:02}:{minute:02}")
            }
            Self::InvalidLocation => write!(f, "latitude or longitude is out of range"),
            Self::InvalidTimezone => {
                write!(f, "timezone name is blank or UTC offset is out of range")
            }
            Self::DailyNotAscending => write!(f, "daily forecasts are not in ascending date order"),
            Self::HourlyNotAscending => {
                write!(f, "hourly forecasts are not in ascending time order")
            }
        }
    }
}

impl std::error::Error for ModelError {}

/// Weather conditions the UI distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WeatherCondition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunderstorm,
    /// Condition the provider reported but the UI does not distinguish.
    #[default]
    Unknown,
}

impl WeatherCondition {
    /// Every condition, in declaration order.
    pub const ALL: [Self; 9] = [
        Self::Clear,
        Self::PartlyCloudy,
        Self::Cloudy,
        Self::Fog,
        Self::Drizzle,
        Self::Rain,
        Self::Snow,
        Self::Thunderstorm,
        Self::Unknown,
    ];
}

/// Precipitation probability in whole percent, 0-100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Probability(u8);

impl Probability {
    pub fn new(percent: u8) -> Result<Self, ModelError> {
        if percent > 100 {
            return Err(ModelError::ProbabilityOutOfRange(percent));
        }
        Ok(Self(percent))
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

/// Temperature in degrees Celsius. Always finite.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Celsius(f32);

impl Celsius {
    pub fn new(value: f32) -> Result<Self, ModelError> {
        if !value.is_finite() {
            return Err(ModelError::NonFiniteTemperature);
        }
        Ok(Self(value))
    }

    pub fn value(self) -> f32 {
        self.0
    }
}

/// Calendar date in the forecast location's timezone.
///
/// Field order makes the derived ordering chronological.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, ModelError> {
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap_year(year) => 29,
            2 => 28,
            _ => 0,
        };
        if day == 0 || day > days_in_month {
            return Err(ModelError::InvalidDate { year, month, day });
        }
        Ok(Self { year, month, day })
    }

    pub fn year(self) -> u16 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// Day of the week in the proleptic Gregorian calendar.
    pub fn weekday(self) -> Weekday {
        // Sakamoto's method; 0 is Sunday. Weekdays repeat every 400 years, so
        // shifting by one cycle keeps January and February of year 0 from
        // underflowing.
        const MONTH_OFFSETS: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let year = u32::from(self.year) + 400 - u32::from(self.month < 3);
        let index = (year + year / 4 - year / 100
            + year / 400
            + MONTH_OFFSETS[usize::from(self.month - 1)]
            + u32::from(self.day))
            % 7;
        Weekday::FROM_SUNDAY[index as usize]
    }
}

/// Day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    const FROM_SUNDAY: [Self; 7] = [
        Self::Sunday,
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
    ];
}

fn is_leap_year(year: u16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Date and time of day in the forecast location's timezone, minute precision.
///
/// Field order makes the derived ordering chronological.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDateTime {
    date: Date,
    hour: u8,
    minute: u8,
}

impl LocalDateTime {
    pub fn new(date: Date, hour: u8, minute: u8) -> Result<Self, ModelError> {
        if hour > 23 || minute > 59 {
            return Err(ModelError::InvalidTime { hour, minute });
        }
        Ok(Self { date, hour, minute })
    }

    pub fn date(self) -> Date {
        self.date
    }

    pub fn hour(self) -> u8 {
        self.hour
    }

    pub fn minute(self) -> u8 {
        self.minute
    }
}

/// Forecast for one day.
#[derive(Debug, Clone, PartialEq)]
pub struct DailyForecast {
    date: Date,
    condition: WeatherCondition,
    high: Celsius,
    low: Celsius,
    precipitation_probability: Probability,
}

impl DailyForecast {
    /// Fails with [`ModelError::HighBelowLow`] if `high < low`.
    pub fn new(
        date: Date,
        condition: WeatherCondition,
        high: Celsius,
        low: Celsius,
        precipitation_probability: Probability,
    ) -> Result<Self, ModelError> {
        if high < low {
            return Err(ModelError::HighBelowLow);
        }
        Ok(Self {
            date,
            condition,
            high,
            low,
            precipitation_probability,
        })
    }

    pub fn date(&self) -> Date {
        self.date
    }

    pub fn condition(&self) -> WeatherCondition {
        self.condition
    }

    pub fn high(&self) -> Celsius {
        self.high
    }

    pub fn low(&self) -> Celsius {
        self.low
    }

    pub fn precipitation_probability(&self) -> Probability {
        self.precipitation_probability
    }
}

/// Forecast for one hour.
#[derive(Debug, Clone, PartialEq)]
pub struct HourlyForecast {
    time: LocalDateTime,
    condition: WeatherCondition,
    temperature: Celsius,
    precipitation_probability: Probability,
}

impl HourlyForecast {
    pub fn new(
        time: LocalDateTime,
        condition: WeatherCondition,
        temperature: Celsius,
        precipitation_probability: Probability,
    ) -> Self {
        Self {
            time,
            condition,
            temperature,
            precipitation_probability,
        }
    }

    pub fn time(&self) -> LocalDateTime {
        self.time
    }

    pub fn condition(&self) -> WeatherCondition {
        self.condition
    }

    pub fn temperature(&self) -> Celsius {
        self.temperature
    }

    pub fn precipitation_probability(&self) -> Probability {
        self.precipitation_probability
    }
}

/// Daily forecasts for the coming days, in strictly ascending date order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeeklyForecast {
    days: Vec<DailyForecast>,
}

impl WeeklyForecast {
    /// Fails with [`ModelError::DailyNotAscending`] on out-of-order or
    /// duplicate dates.
    pub fn new(days: Vec<DailyForecast>) -> Result<Self, ModelError> {
        if !days.windows(2).all(|w| w[0].date < w[1].date) {
            return Err(ModelError::DailyNotAscending);
        }
        Ok(Self { days })
    }

    pub fn days(&self) -> &[DailyForecast] {
        &self.days
    }
}

/// Geographic coordinates in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    latitude: f64,
    longitude: f64,
}

impl Location {
    pub fn new(latitude: f64, longitude: f64) -> Result<Self, ModelError> {
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return Err(ModelError::InvalidLocation);
        }
        Ok(Self {
            latitude,
            longitude,
        })
    }

    pub fn latitude(self) -> f64 {
        self.latitude
    }

    pub fn longitude(self) -> f64 {
        self.longitude
    }
}

/// Timezone a forecast was fetched for: IANA name and UTC offset at fetch
/// time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timezone {
    name: String,
    utc_offset_seconds: i32,
}

impl Timezone {
    const MAX_OFFSET_SECONDS: i32 = 18 * 3600;

    pub fn new(name: impl Into<String>, utc_offset_seconds: i32) -> Result<Self, ModelError> {
        let name = name.into();
        if name.trim().is_empty() || utc_offset_seconds.abs() > Self::MAX_OFFSET_SECONDS {
            return Err(ModelError::InvalidTimezone);
        }
        Ok(Self {
            name,
            utc_offset_seconds,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn utc_offset_seconds(&self) -> i32 {
        self.utc_offset_seconds
    }
}

/// Forecast fetched for one location and timezone.
#[derive(Debug, Clone, PartialEq)]
pub struct ForecastSnapshot {
    location: Location,
    timezone: Timezone,
    hourly: Vec<HourlyForecast>,
    weekly: WeeklyForecast,
}

impl ForecastSnapshot {
    /// Fails with [`ModelError::HourlyNotAscending`] on out-of-order or
    /// duplicate hourly times.
    pub fn new(
        location: Location,
        timezone: Timezone,
        hourly: Vec<HourlyForecast>,
        weekly: WeeklyForecast,
    ) -> Result<Self, ModelError> {
        if !hourly.windows(2).all(|w| w[0].time < w[1].time) {
            return Err(ModelError::HourlyNotAscending);
        }
        Ok(Self {
            location,
            timezone,
            hourly,
            weekly,
        })
    }

    pub fn location(&self) -> Location {
        self.location
    }

    pub fn timezone(&self) -> &Timezone {
        &self.timezone
    }

    pub fn hourly(&self) -> &[HourlyForecast] {
        &self.hourly
    }

    pub fn weekly(&self) -> &WeeklyForecast {
        &self.weekly
    }

    /// Earliest daily forecast. Whether it is today depends on the current
    /// date, which is decided by the freshness rules.
    pub fn first_day(&self) -> Option<&DailyForecast> {
        self.weekly.days.first()
    }
}
