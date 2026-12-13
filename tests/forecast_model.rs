//! Host tests for the forecast domain models.

use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    ModelError, Probability, Timezone, WeatherCondition, Weekday, WeeklyForecast,
};

fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).unwrap()
}

fn celsius(value: f32) -> Celsius {
    Celsius::new(value).unwrap()
}

fn pct(value: u8) -> Probability {
    Probability::new(value).unwrap()
}

fn daily(day: u8) -> DailyForecast {
    DailyForecast::new(
        date(2026, 12, day),
        WeatherCondition::Rain,
        celsius(12.5),
        celsius(4.0),
        pct(80),
    )
    .unwrap()
}

fn hourly(hour: u8) -> HourlyForecast {
    HourlyForecast::new(
        LocalDateTime::new(date(2026, 12, 12), hour, 0).unwrap(),
        WeatherCondition::Cloudy,
        celsius(8.0),
        pct(30),
    )
}

fn tokyo() -> (Location, Timezone) {
    (
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", 9 * 3600).unwrap(),
    )
}

// WeatherCondition

#[test]
fn condition_covers_all_ui_conditions() {
    let all = WeatherCondition::ALL;
    assert_eq!(all.len(), 9);
    for condition in [
        WeatherCondition::Clear,
        WeatherCondition::PartlyCloudy,
        WeatherCondition::Cloudy,
        WeatherCondition::Fog,
        WeatherCondition::Drizzle,
        WeatherCondition::Rain,
        WeatherCondition::Snow,
        WeatherCondition::Thunderstorm,
        WeatherCondition::Unknown,
    ] {
        assert!(all.contains(&condition));
    }
}

#[test]
fn condition_defaults_to_unknown() {
    assert_eq!(WeatherCondition::default(), WeatherCondition::Unknown);
}

// Probability

#[test]
fn probability_accepts_0_to_100() {
    assert_eq!(Probability::new(0).unwrap().percent(), 0);
    assert_eq!(Probability::new(100).unwrap().percent(), 100);
}

#[test]
fn probability_rejects_above_100() {
    assert_eq!(
        Probability::new(101),
        Err(ModelError::ProbabilityOutOfRange(101))
    );
}

// Celsius

#[test]
fn celsius_keeps_value() {
    assert_eq!(Celsius::new(-3.5).unwrap().value(), -3.5);
}

#[test]
fn celsius_rejects_non_finite() {
    assert_eq!(
        Celsius::new(f32::NAN),
        Err(ModelError::NonFiniteTemperature)
    );
    assert_eq!(
        Celsius::new(f32::INFINITY),
        Err(ModelError::NonFiniteTemperature)
    );
}

// Date and time

#[test]
fn date_accepts_valid_dates() {
    let d = date(2024, 2, 29);
    assert_eq!((d.year(), d.month(), d.day()), (2024, 2, 29));
    assert!(Date::new(2026, 12, 31).is_ok());
}

#[test]
fn date_rejects_invalid_dates() {
    for (y, m, d) in [
        (2026, 0, 1),
        (2026, 13, 1),
        (2026, 1, 0),
        (2026, 4, 31),
        (2026, 2, 29),
        (1900, 2, 29),
    ] {
        assert_eq!(
            Date::new(y, m, d),
            Err(ModelError::InvalidDate {
                year: y,
                month: m,
                day: d
            })
        );
    }
    assert!(Date::new(2000, 2, 29).is_ok());
}

#[test]
fn dates_order_chronologically() {
    assert!(date(2026, 12, 31) < date(2027, 1, 1));
    assert!(date(2026, 11, 30) < date(2026, 12, 1));
}

#[test]
fn local_date_time_validates_time_of_day() {
    let t = LocalDateTime::new(date(2026, 12, 12), 23, 59).unwrap();
    assert_eq!(
        (t.date(), t.hour(), t.minute()),
        (date(2026, 12, 12), 23, 59)
    );
    assert_eq!(
        LocalDateTime::new(date(2026, 12, 12), 24, 0),
        Err(ModelError::InvalidTime {
            hour: 24,
            minute: 0
        })
    );
    assert_eq!(
        LocalDateTime::new(date(2026, 12, 12), 0, 60),
        Err(ModelError::InvalidTime {
            hour: 0,
            minute: 60
        })
    );
}

// DailyForecast

#[test]
fn daily_forecast_exposes_fields() {
    let d = daily(12);
    assert_eq!(d.date(), date(2026, 12, 12));
    assert_eq!(d.condition(), WeatherCondition::Rain);
    assert_eq!(d.high(), celsius(12.5));
    assert_eq!(d.low(), celsius(4.0));
    assert_eq!(d.precipitation_probability(), pct(80));
}

#[test]
fn daily_forecast_allows_equal_high_and_low() {
    assert!(DailyForecast::new(
        date(2026, 12, 12),
        WeatherCondition::Fog,
        celsius(5.0),
        celsius(5.0),
        pct(0),
    )
    .is_ok());
}

#[test]
fn daily_forecast_rejects_high_below_low() {
    assert_eq!(
        DailyForecast::new(
            date(2026, 12, 12),
            WeatherCondition::Clear,
            celsius(3.0),
            celsius(4.0),
            pct(0),
        ),
        Err(ModelError::HighBelowLow)
    );
}

// HourlyForecast

#[test]
fn hourly_forecast_exposes_fields() {
    let h = hourly(9);
    assert_eq!(
        h.time(),
        LocalDateTime::new(date(2026, 12, 12), 9, 0).unwrap()
    );
    assert_eq!(h.condition(), WeatherCondition::Cloudy);
    assert_eq!(h.temperature(), celsius(8.0));
    assert_eq!(h.precipitation_probability(), pct(30));
}

// WeeklyForecast

#[test]
fn weekly_forecast_keeps_days_in_order() {
    let week = WeeklyForecast::new((12..=18).map(daily).collect()).unwrap();
    assert_eq!(week.days().len(), 7);
    assert_eq!(week.days()[0].date(), date(2026, 12, 12));
    assert_eq!(week.days()[6].date(), date(2026, 12, 18));
}

#[test]
fn weekly_forecast_may_be_empty() {
    assert!(WeeklyForecast::new(Vec::new()).unwrap().days().is_empty());
}

#[test]
fn weekly_forecast_rejects_unordered_or_duplicate_days() {
    assert_eq!(
        WeeklyForecast::new(vec![daily(13), daily(12)]),
        Err(ModelError::DailyNotAscending)
    );
    assert_eq!(
        WeeklyForecast::new(vec![daily(12), daily(12)]),
        Err(ModelError::DailyNotAscending)
    );
}

// Location and Timezone

#[test]
fn location_accepts_valid_coordinates() {
    let l = Location::new(-90.0, 180.0).unwrap();
    assert_eq!((l.latitude(), l.longitude()), (-90.0, 180.0));
}

#[test]
fn location_rejects_invalid_coordinates() {
    assert_eq!(Location::new(90.1, 0.0), Err(ModelError::InvalidLocation));
    assert_eq!(Location::new(0.0, -180.1), Err(ModelError::InvalidLocation));
    assert_eq!(
        Location::new(f64::NAN, 0.0),
        Err(ModelError::InvalidLocation)
    );
}

#[test]
fn timezone_keeps_name_and_offset() {
    let tz = Timezone::new("America/St_Johns", -(3 * 3600 + 1800)).unwrap();
    assert_eq!(tz.name(), "America/St_Johns");
    assert_eq!(tz.utc_offset_seconds(), -12600);
}

#[test]
fn timezone_rejects_empty_name_or_out_of_range_offset() {
    assert_eq!(Timezone::new("", 0), Err(ModelError::InvalidTimezone));
    assert_eq!(Timezone::new("  ", 0), Err(ModelError::InvalidTimezone));
    assert_eq!(
        Timezone::new("Etc/Bad", 18 * 3600 + 1),
        Err(ModelError::InvalidTimezone)
    );
    assert!(Timezone::new("Pacific/Kiritimati", 14 * 3600).is_ok());
}

// ForecastSnapshot

#[test]
fn snapshot_groups_forecasts_with_location_and_timezone() {
    let (location, timezone) = tokyo();
    let week = WeeklyForecast::new((12..=18).map(daily).collect()).unwrap();
    let hours: Vec<_> = (0..24).map(hourly).collect();

    let snapshot =
        ForecastSnapshot::new(location, timezone.clone(), hours.clone(), week.clone()).unwrap();

    assert_eq!(snapshot.location(), location);
    assert_eq!(snapshot.timezone(), &timezone);
    assert_eq!(snapshot.hourly(), hours.as_slice());
    assert_eq!(snapshot.weekly(), &week);
    assert_eq!(snapshot.first_day(), Some(&daily(12)));
}

#[test]
fn snapshot_first_day_is_none_without_daily_forecasts() {
    let (location, timezone) = tokyo();
    let snapshot =
        ForecastSnapshot::new(location, timezone, Vec::new(), WeeklyForecast::default()).unwrap();
    assert_eq!(snapshot.first_day(), None);
}

#[test]
fn snapshot_rejects_unordered_hourly_entries() {
    let (location, timezone) = tokyo();
    assert_eq!(
        ForecastSnapshot::new(
            location,
            timezone,
            vec![hourly(10), hourly(9)],
            WeeklyForecast::default(),
        ),
        Err(ModelError::HourlyNotAscending)
    );
}

#[test]
fn errors_have_readable_messages() {
    assert_eq!(
        ModelError::ProbabilityOutOfRange(120).to_string(),
        "precipitation probability 120 is outside 0-100"
    );
    assert_eq!(
        ModelError::HighBelowLow.to_string(),
        "high temperature is below low temperature"
    );
}

#[test]
fn date_reports_day_of_week() {
    let cases = [
        (date(2026, 12, 13), Weekday::Sunday),
        (date(2026, 12, 14), Weekday::Monday),
        (date(2026, 12, 19), Weekday::Saturday),
        (date(2000, 1, 1), Weekday::Saturday),
        (date(2024, 2, 29), Weekday::Thursday),
        (date(2100, 3, 1), Weekday::Monday),
        (date(1970, 1, 1), Weekday::Thursday),
        (date(0, 1, 1), Weekday::Saturday),
        (date(9999, 12, 31), Weekday::Friday),
    ];
    for (date, expected) in cases {
        assert_eq!(date.weekday(), expected, "{date:?}");
    }
}
