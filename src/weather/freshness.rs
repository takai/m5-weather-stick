//! Forecast freshness and timezone-aware selection.
//!
//! Functions take the current time as an argument so they can be tested on
//! the host. `None` means the clock is unknown (before SNTP sync).
//!
//! Local times use the snapshot's UTC offset at fetch time; DST transitions
//! inside the forecast period are not applied.

use super::model::{
    DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Timezone,
};

/// A forecast older than this many seconds is outdated.
pub const CURRENT_MAX_AGE_SECONDS: i64 = 3 * 3600;

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3600;
const SECONDS_PER_DAY: i64 = 86_400;

/// Instant in UTC, whole seconds since the Unix epoch.
///
/// Limited to 1970-01-01T00:00:00Z..=9999-12-31T23:59:59Z so every instant
/// converts to a valid [`LocalDateTime`] for any supported UTC offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    const MAX_UNIX_SECONDS: i64 = 253_402_300_799;

    /// Returns `None` outside the supported range.
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        (0..=Self::MAX_UNIX_SECONDS)
            .contains(&seconds)
            .then_some(Self(seconds))
    }

    /// Instant at which `time` occurs in `timezone`. Returns `None` outside
    /// the supported range.
    pub fn from_local(time: LocalDateTime, timezone: &Timezone) -> Option<Self> {
        let date = time.date();
        let days = days_from_civil(date.year().into(), date.month().into(), date.day().into());
        let local_seconds = days * SECONDS_PER_DAY
            + i64::from(time.hour()) * SECONDS_PER_HOUR
            + i64::from(time.minute()) * SECONDS_PER_MINUTE;
        Self::from_unix_seconds(local_seconds - i64::from(timezone.utc_offset_seconds()))
    }

    pub fn unix_seconds(self) -> i64 {
        self.0
    }

    /// Local date and time in `timezone`, truncated to the minute.
    pub fn to_local(self, timezone: &Timezone) -> LocalDateTime {
        let local_seconds = self.0 + i64::from(timezone.utc_offset_seconds());
        let days = local_seconds.div_euclid(SECONDS_PER_DAY);
        let second_of_day = local_seconds.rem_euclid(SECONDS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let date = u16::try_from(year)
            .ok()
            .and_then(|year| Date::new(year, month, day).ok())
            .expect("supported timestamp range maps to a valid date");
        LocalDateTime::new(
            date,
            (second_of_day / SECONDS_PER_HOUR) as u8,
            (second_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE) as u8,
        )
        .expect("second of day maps to a valid time")
    }

    fn checked_add_seconds(self, seconds: i64) -> Option<Self> {
        Self::from_unix_seconds(self.0.checked_add(seconds)?)
    }
}

/// Whether a displayed forecast can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Freshness {
    /// Retrieved within [`CURRENT_MAX_AGE_SECONDS`] and still valid.
    Current,
    /// Still valid, but retrieved more than [`CURRENT_MAX_AGE_SECONDS`] ago.
    Outdated,
    /// No forecast, or the forecast no longer covers the current time.
    Unavailable,
    /// A cached forecast exists but the clock is not yet synchronized.
    Unknown,
}

impl Freshness {
    /// Classifies an optional forecast at `now`.
    pub fn of(forecast: Option<&RetrievedForecast>, now: Option<Timestamp>) -> Self {
        forecast.map_or(Self::Unavailable, |forecast| forecast.freshness(now))
    }
}

/// A forecast snapshot with its successful retrieval time and the end of the
/// period it covers, tracked separately.
#[derive(Debug, Clone, PartialEq)]
pub struct RetrievedForecast {
    snapshot: ForecastSnapshot,
    retrieved_at: Timestamp,
    valid_until: Timestamp,
}

impl RetrievedForecast {
    /// `retrieved_at` must come from a synchronized clock. The validity end is
    /// derived from the snapshot's entries.
    pub fn new(snapshot: ForecastSnapshot, retrieved_at: Timestamp) -> Self {
        let valid_until = valid_until(&snapshot).unwrap_or(retrieved_at);
        Self {
            snapshot,
            retrieved_at,
            valid_until,
        }
    }

    pub fn snapshot(&self) -> &ForecastSnapshot {
        &self.snapshot
    }

    pub fn retrieved_at(&self) -> Timestamp {
        self.retrieved_at
    }

    /// First instant the forecast no longer covers: the local midnight after
    /// the last daily entry, or the end of the last hourly entry if there are
    /// no daily entries, or `retrieved_at` if the snapshot is empty or the
    /// end is outside the supported range.
    pub fn valid_until(&self) -> Timestamp {
        self.valid_until
    }

    /// Classifies the forecast at `now`. A clock behind `retrieved_at` counts
    /// as zero age.
    pub fn freshness(&self, now: Option<Timestamp>) -> Freshness {
        let Some(now) = now else {
            return Freshness::Unknown;
        };
        if now >= self.valid_until {
            Freshness::Unavailable
        } else if now.unix_seconds() - self.retrieved_at.unix_seconds() > CURRENT_MAX_AGE_SECONDS {
            Freshness::Outdated
        } else {
            Freshness::Current
        }
    }

    /// Daily forecast for the current local date in the snapshot's timezone.
    pub fn today(&self, now: Option<Timestamp>) -> Option<&DailyForecast> {
        let today = self.local_now(now).date();
        self.snapshot
            .weekly()
            .days()
            .iter()
            .find(|day| day.date() == today)
    }

    /// Up to `count` daily entries starting with the current local date.
    pub fn upcoming_days(&self, now: Option<Timestamp>, count: usize) -> &[DailyForecast] {
        let today = self.local_now(now).date();
        let days = self.snapshot.weekly().days();
        let start = days.partition_point(|day| day.date() < today);
        let end = start.saturating_add(count).min(days.len());
        &days[start..end]
    }

    /// Up to `count` hourly entries starting with the current local hour.
    pub fn upcoming_hours(&self, now: Option<Timestamp>, count: usize) -> &[HourlyForecast] {
        let now = self.local_now(now);
        let current_hour =
            LocalDateTime::new(now.date(), now.hour(), 0).expect("hour of a valid time is valid");
        let hourly = self.snapshot.hourly();
        let start = hourly.partition_point(|entry| entry.time() < current_hour);
        let end = start.saturating_add(count).min(hourly.len());
        &hourly[start..end]
    }

    /// Local time used for selection. With an unknown clock, the retrieval
    /// time is the best available lower bound.
    fn local_now(&self, now: Option<Timestamp>) -> LocalDateTime {
        now.unwrap_or(self.retrieved_at)
            .to_local(self.snapshot.timezone())
    }
}

fn valid_until(snapshot: &ForecastSnapshot) -> Option<Timestamp> {
    let timezone = snapshot.timezone();
    if let Some(last_day) = snapshot.weekly().days().last() {
        let midnight = LocalDateTime::new(last_day.date(), 0, 0).expect("midnight is valid");
        return Timestamp::from_local(midnight, timezone)?.checked_add_seconds(SECONDS_PER_DAY);
    }
    let last_hour = snapshot.hourly().last()?;
    Timestamp::from_local(last_hour.time(), timezone)?.checked_add_seconds(SECONDS_PER_HOUR)
}

/// Days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Inverse of [`days_from_civil`]: `(year, month, day)`.
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u8;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u8;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
