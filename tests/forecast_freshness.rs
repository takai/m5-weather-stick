//! Host tests for forecast freshness and timezone-aware selection.

use weather_stick::weather::freshness::{
    Freshness, RetrievedForecast, Timestamp, CURRENT_MAX_AGE_SECONDS,
};
use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    Probability, Timezone, WeatherCondition, WeeklyForecast,
};

/// 2026-12-12T00:00:00Z.
const DEC_12_UTC: i64 = 1_797_033_600;
const HOUR: i64 = 3600;
const TOKYO_OFFSET: i32 = 9 * 3600;

fn ts(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_seconds(unix_seconds).unwrap()
}

fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).unwrap()
}

fn local(day: u8, hour: u8, minute: u8) -> LocalDateTime {
    LocalDateTime::new(date(2026, 12, day), hour, minute).unwrap()
}

fn daily(day: u8) -> DailyForecast {
    DailyForecast::new(
        date(2026, 12, day),
        WeatherCondition::Clear,
        Celsius::new(10.0).unwrap(),
        Celsius::new(2.0).unwrap(),
        Probability::new(10).unwrap(),
    )
    .unwrap()
}

fn hourly(day: u8, hour: u8) -> HourlyForecast {
    HourlyForecast::new(
        local(day, hour, 0),
        WeatherCondition::Cloudy,
        Celsius::new(5.0).unwrap(),
        Probability::new(20).unwrap(),
    )
}

/// Tokyo forecast: daily 12th-14th, hourly from 12th 00:00 to 13th 23:00.
fn snapshot_in(timezone: Timezone) -> ForecastSnapshot {
    let hours = [12, 13]
        .into_iter()
        .flat_map(|day| (0..24).map(move |hour| hourly(day, hour)))
        .collect();
    ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        timezone,
        hours,
        WeeklyForecast::new((12..=14).map(daily).collect()).unwrap(),
    )
    .unwrap()
}

fn tokyo_snapshot() -> ForecastSnapshot {
    snapshot_in(Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap())
}

/// Retrieved at 2026-12-12 09:00 Tokyo time (00:00Z).
fn tokyo_forecast() -> RetrievedForecast {
    RetrievedForecast::new(tokyo_snapshot(), ts(DEC_12_UTC))
}

// Timestamp

#[test]
fn timestamp_rejects_values_outside_supported_range() {
    assert!(Timestamp::from_unix_seconds(-1).is_none());
    assert!(Timestamp::from_unix_seconds(253_402_300_800).is_none());
    assert_eq!(ts(0).unix_seconds(), 0);
    assert_eq!(ts(253_402_300_799).unix_seconds(), 253_402_300_799);
}

#[test]
fn timestamp_converts_to_local_time_with_positive_offset() {
    let tz = Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap();
    assert_eq!(ts(DEC_12_UTC).to_local(&tz), local(12, 9, 0));
    assert_eq!(ts(DEC_12_UTC + 15 * HOUR).to_local(&tz), local(13, 0, 0));
}

#[test]
fn timestamp_converts_to_local_time_with_negative_offset() {
    let tz = Timezone::new("America/St_Johns", -(3 * 3600 + 1800)).unwrap();
    assert_eq!(ts(DEC_12_UTC).to_local(&tz), local(11, 20, 30));
}

#[test]
fn timestamp_conversion_handles_leap_day_and_year_end() {
    let utc = Timezone::new("Etc/UTC", 0).unwrap();
    assert_eq!(
        ts(1_709_164_800).to_local(&utc),
        LocalDateTime::new(date(2024, 2, 29), 0, 0).unwrap()
    );
    let kiritimati = Timezone::new("Pacific/Kiritimati", 14 * 3600).unwrap();
    // 2026-12-31T10:00:00Z is 2027-01-01 00:00 in UTC+14.
    assert_eq!(
        ts(DEC_12_UTC + 19 * 24 * HOUR + 10 * HOUR).to_local(&kiritimati),
        LocalDateTime::new(date(2027, 1, 1), 0, 0).unwrap()
    );
}

#[test]
fn timestamp_round_trips_through_local_time() {
    let tz = Timezone::new("Asia/Kolkata", 5 * 3600 + 1800).unwrap();
    let t = local(12, 5, 30);
    assert_eq!(Timestamp::from_local(t, &tz).unwrap().to_local(&tz), t);
    assert_eq!(
        Timestamp::from_local(t, &tz).unwrap().unix_seconds(),
        DEC_12_UTC
    );
    for (y, m, d) in [(2024, 2, 29), (2024, 3, 1), (2027, 1, 1), (2000, 2, 29)] {
        let t = LocalDateTime::new(date(y, m, d), 13, 45).unwrap();
        assert_eq!(Timestamp::from_local(t, &tz).unwrap().to_local(&tz), t);
    }
}

#[test]
fn timestamp_from_local_rejects_times_outside_supported_range() {
    let tokyo = Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap();
    let epoch_local = LocalDateTime::new(date(1970, 1, 1), 0, 0).unwrap();
    assert!(Timestamp::from_local(epoch_local, &tokyo).is_none());
    for year in [0, 65535] {
        let t = LocalDateTime::new(date(year, 6, 1), 0, 0).unwrap();
        assert!(Timestamp::from_local(t, &tokyo).is_none());
    }
}

// Retrieval time and validity

#[test]
fn retrieval_time_and_validity_are_tracked_separately() {
    let forecast = tokyo_forecast();
    assert_eq!(forecast.retrieved_at(), ts(DEC_12_UTC));
    // Valid until the end of the last daily date: 2026-12-15 00:00 Tokyo.
    assert_eq!(forecast.valid_until(), ts(DEC_12_UTC + 63 * HOUR));
}

#[test]
fn validity_falls_back_to_hourly_entries_without_daily_forecasts() {
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap(),
        vec![hourly(12, 9), hourly(12, 10)],
        WeeklyForecast::default(),
    )
    .unwrap();
    let forecast = RetrievedForecast::new(snapshot, ts(DEC_12_UTC));
    // Last hourly entry 10:00 Tokyo covers until 11:00 Tokyo (02:00Z).
    assert_eq!(forecast.valid_until(), ts(DEC_12_UTC + 2 * HOUR));
}

#[test]
fn validity_rolls_over_into_the_next_year() {
    let tz = Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap();
    let last_day = DailyForecast::new(
        date(2026, 12, 31),
        WeatherCondition::Snow,
        Celsius::new(1.0).unwrap(),
        Celsius::new(-3.0).unwrap(),
        Probability::new(60).unwrap(),
    )
    .unwrap();
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        tz.clone(),
        Vec::new(),
        WeeklyForecast::new(vec![last_day]).unwrap(),
    )
    .unwrap();
    let forecast = RetrievedForecast::new(snapshot, ts(DEC_12_UTC));
    assert_eq!(
        forecast.valid_until().to_local(&tz),
        LocalDateTime::new(date(2027, 1, 1), 0, 0).unwrap()
    );
}

#[test]
fn validity_out_of_supported_range_falls_back_to_retrieval_time() {
    let far_future = DailyForecast::new(
        date(65535, 12, 31),
        WeatherCondition::Clear,
        Celsius::new(1.0).unwrap(),
        Celsius::new(0.0).unwrap(),
        Probability::new(0).unwrap(),
    )
    .unwrap();
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap(),
        Vec::new(),
        WeeklyForecast::new(vec![far_future]).unwrap(),
    )
    .unwrap();
    let forecast = RetrievedForecast::new(snapshot, ts(DEC_12_UTC));
    assert_eq!(forecast.valid_until(), ts(DEC_12_UTC));
}

#[test]
fn empty_forecast_is_valid_only_until_retrieval() {
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap(),
        Vec::new(),
        WeeklyForecast::default(),
    )
    .unwrap();
    let forecast = RetrievedForecast::new(snapshot, ts(DEC_12_UTC));
    assert_eq!(forecast.valid_until(), ts(DEC_12_UTC));
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC))),
        Freshness::Unavailable
    );
}

// Freshness

#[test]
fn recent_forecast_is_current() {
    let forecast = tokyo_forecast();
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + 1800))),
        Freshness::Current
    );
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + CURRENT_MAX_AGE_SECONDS))),
        Freshness::Current
    );
}

#[test]
fn forecast_older_than_threshold_is_outdated() {
    let forecast = tokyo_forecast();
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + CURRENT_MAX_AGE_SECONDS + 1))),
        Freshness::Outdated
    );
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + 63 * HOUR - 1))),
        Freshness::Outdated
    );
}

#[test]
fn forecast_past_its_validity_is_unavailable() {
    let forecast = tokyo_forecast();
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + 63 * HOUR))),
        Freshness::Unavailable
    );
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC + 100 * HOUR))),
        Freshness::Unavailable
    );
}

#[test]
fn missing_forecast_is_unavailable() {
    assert_eq!(
        Freshness::of(None, Some(ts(DEC_12_UTC))),
        Freshness::Unavailable
    );
    assert_eq!(Freshness::of(None, None), Freshness::Unavailable);
}

#[test]
fn freshness_of_existing_forecast_delegates_to_the_forecast() {
    let forecast = tokyo_forecast();
    for offset in [0, CURRENT_MAX_AGE_SECONDS + 1, 63 * HOUR] {
        let now = Some(ts(DEC_12_UTC + offset));
        assert_eq!(Freshness::of(Some(&forecast), now), forecast.freshness(now));
    }
}

#[test]
fn cached_forecast_has_unknown_freshness_before_clock_sync() {
    let forecast = tokyo_forecast();
    assert_eq!(forecast.freshness(None), Freshness::Unknown);
    assert_eq!(Freshness::of(Some(&forecast), None), Freshness::Unknown);
}

#[test]
fn clock_behind_retrieval_time_counts_as_current() {
    let forecast = tokyo_forecast();
    assert_eq!(
        forecast.freshness(Some(ts(DEC_12_UTC - HOUR))),
        Freshness::Current
    );
}

// Today's forecast

#[test]
fn today_uses_the_forecast_timezone_across_local_midnight() {
    let forecast = tokyo_forecast();
    // 2026-12-12T14:59:59Z is 23:59:59 on the 12th in Tokyo.
    let before = ts(DEC_12_UTC + 15 * HOUR - 1);
    // 2026-12-12T15:00:00Z is already the 13th in Tokyo, still the 12th in UTC.
    let after = ts(DEC_12_UTC + 15 * HOUR);

    assert_eq!(
        forecast.today(Some(before)).unwrap().date(),
        date(2026, 12, 12)
    );
    assert_eq!(
        forecast.today(Some(after)).unwrap().date(),
        date(2026, 12, 13)
    );
}

#[test]
fn today_uses_local_date_behind_utc_for_negative_offset() {
    let forecast = RetrievedForecast::new(
        snapshot_in(Timezone::new("America/New_York", -5 * 3600).unwrap()),
        ts(DEC_12_UTC + 5 * HOUR),
    );
    // 2026-12-13T04:59:59Z is still 23:59:59 on the 12th in New York.
    let now = ts(DEC_12_UTC + 29 * HOUR - 1);
    assert_eq!(
        forecast.today(Some(now)).unwrap().date(),
        date(2026, 12, 12)
    );
}

#[test]
fn today_is_none_when_forecast_does_not_cover_the_date() {
    let forecast = tokyo_forecast();
    assert!(forecast.today(Some(ts(DEC_12_UTC + 63 * HOUR))).is_none());
}

#[test]
fn today_falls_back_to_retrieval_time_when_clock_is_unknown() {
    let forecast = RetrievedForecast::new(tokyo_snapshot(), ts(DEC_12_UTC + 15 * HOUR));
    assert_eq!(forecast.today(None).unwrap().date(), date(2026, 12, 13));
}

// Upcoming days

fn dates(days: &[DailyForecast]) -> Vec<Date> {
    days.iter().map(DailyForecast::date).collect()
}

#[test]
fn upcoming_days_start_at_the_local_date() {
    let forecast = tokyo_forecast();
    // 2026-12-12T15:00:00Z is already the 13th in Tokyo.
    let days = forecast.upcoming_days(Some(ts(DEC_12_UTC + 15 * HOUR)), 7);
    assert_eq!(dates(days), [date(2026, 12, 13), date(2026, 12, 14)]);
}

#[test]
fn upcoming_days_are_limited_to_count() {
    let forecast = tokyo_forecast();
    let days = forecast.upcoming_days(Some(ts(DEC_12_UTC)), 2);
    assert_eq!(dates(days), [date(2026, 12, 12), date(2026, 12, 13)]);
}

#[test]
fn upcoming_days_are_empty_after_the_last_day() {
    let forecast = tokyo_forecast();
    assert!(forecast
        .upcoming_days(Some(ts(DEC_12_UTC + 63 * HOUR)), 7)
        .is_empty());
}

#[test]
fn upcoming_days_fall_back_to_retrieval_time_when_clock_is_unknown() {
    let forecast = RetrievedForecast::new(tokyo_snapshot(), ts(DEC_12_UTC + 15 * HOUR));
    assert_eq!(
        dates(forecast.upcoming_days(None, 7))[0],
        date(2026, 12, 13)
    );
}

// Upcoming hours

#[test]
fn upcoming_hours_start_at_the_current_local_hour() {
    let forecast = tokyo_forecast();
    // 2026-12-12T01:30:00Z is 10:30 in Tokyo.
    let hours = forecast.upcoming_hours(Some(ts(DEC_12_UTC + HOUR + 1800)), 3);
    let times: Vec<_> = hours.iter().map(HourlyForecast::time).collect();
    assert_eq!(
        times,
        [local(12, 10, 0), local(12, 11, 0), local(12, 12, 0)]
    );
}

#[test]
fn upcoming_hours_continue_across_local_midnight() {
    let forecast = tokyo_forecast();
    // 2026-12-12T14:30:00Z is 23:30 on the 12th in Tokyo.
    let hours = forecast.upcoming_hours(Some(ts(DEC_12_UTC + 14 * HOUR + 1800)), 3);
    let times: Vec<_> = hours.iter().map(HourlyForecast::time).collect();
    assert_eq!(times, [local(12, 23, 0), local(13, 0, 0), local(13, 1, 0)]);
}

#[test]
fn upcoming_hours_are_truncated_at_the_end_of_the_forecast() {
    let forecast = tokyo_forecast();
    // 2026-12-13T13:00:00Z is 22:00 on the 13th in Tokyo.
    let hours = forecast.upcoming_hours(Some(ts(DEC_12_UTC + 37 * HOUR)), 6);
    assert_eq!(hours.len(), 2);
    assert!(forecast
        .upcoming_hours(Some(ts(DEC_12_UTC + 39 * HOUR)), 6)
        .is_empty());
}

#[test]
fn upcoming_hours_with_zero_count_is_empty() {
    assert!(tokyo_forecast()
        .upcoming_hours(Some(ts(DEC_12_UTC)), 0)
        .is_empty());
}

#[test]
fn upcoming_hours_keep_a_mid_hour_entry_within_the_current_hour() {
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", TOKYO_OFFSET).unwrap(),
        vec![
            HourlyForecast::new(
                local(12, 9, 30),
                WeatherCondition::Fog,
                Celsius::new(3.0).unwrap(),
                Probability::new(0).unwrap(),
            ),
            hourly(12, 10),
        ],
        WeeklyForecast::default(),
    )
    .unwrap();
    let forecast = RetrievedForecast::new(snapshot, ts(DEC_12_UTC));
    // 2026-12-12T00:45:00Z is 09:45 in Tokyo.
    let hours = forecast.upcoming_hours(Some(ts(DEC_12_UTC + 2700)), 2);
    let times: Vec<_> = hours.iter().map(HourlyForecast::time).collect();
    assert_eq!(times, [local(12, 9, 30), local(12, 10, 0)]);
}

#[test]
fn upcoming_hours_fall_back_to_retrieval_time_when_clock_is_unknown() {
    let forecast = tokyo_forecast();
    let hours = forecast.upcoming_hours(None, 2);
    let times: Vec<_> = hours.iter().map(HourlyForecast::time).collect();
    assert_eq!(times, [local(12, 9, 0), local(12, 10, 0)]);
}

#[test]
fn forecast_exposes_its_snapshot() {
    assert_eq!(tokyo_forecast().snapshot(), &tokyo_snapshot());
}
