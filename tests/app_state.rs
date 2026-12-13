//! Host integration tests for the application state machine: startup,
//! refresh scheduling, failure recovery, and screen selection.

use weather_stick::app::{
    retry_delay_seconds, App, Command, Event, FetchFailure, Screen, UnavailableReason, Uptime,
    REFRESH_INTERVAL_SECONDS, RETRY_INITIAL_DELAY_SECONDS, RETRY_MAX_DELAY_SECONDS,
};
use weather_stick::weather::freshness::{Freshness, RetrievedForecast, Timestamp};
use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    Probability, Timezone, WeatherCondition, WeeklyForecast,
};
use weather_stick::weather::open_meteo::parse_forecast;

/// 2026-12-12T00:00:00Z (09:00 in Tokyo).
const DEC_12_UTC: i64 = 1_797_033_600;
const HOUR: i64 = 3600;

fn ts(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_seconds(unix_seconds).unwrap()
}

fn up(seconds: u64) -> Uptime {
    Uptime::from_seconds(seconds)
}

fn date(day: u8) -> Date {
    Date::new(2026, 12, day).unwrap()
}

/// Tokyo snapshot with daily entries for the 12th..=14th and hourly entries
/// for the 12th. `high` distinguishes snapshots in assertions.
fn snapshot(high: f32) -> ForecastSnapshot {
    let days = (12..=14)
        .map(|day| {
            DailyForecast::new(
                date(day),
                WeatherCondition::Clear,
                Celsius::new(high).unwrap(),
                Celsius::new(0.0).unwrap(),
                Probability::new(10).unwrap(),
            )
            .unwrap()
        })
        .collect();
    let hours = (0..24)
        .map(|hour| {
            HourlyForecast::new(
                LocalDateTime::new(date(12), hour, 0).unwrap(),
                WeatherCondition::Cloudy,
                Celsius::new(5.0).unwrap(),
                Probability::new(20).unwrap(),
            )
        })
        .collect();
    ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", 9 * 3600).unwrap(),
        hours,
        WeeklyForecast::new(days).unwrap(),
    )
    .unwrap()
}

/// Cached forecast retrieved one hour before `DEC_12_UTC`.
fn cached() -> RetrievedForecast {
    RetrievedForecast::new(snapshot(10.0), ts(DEC_12_UTC - HOUR))
}

fn high_of(app: &App) -> Option<f32> {
    app.forecast()
        .and_then(|forecast| forecast.snapshot().first_day())
        .map(|day| day.high().value())
}

fn fetch_count(commands: &[Command]) -> usize {
    commands
        .iter()
        .filter(|command| matches!(command, Command::StartFetch))
        .count()
}

/// Started with `cache`, network up, and clock synced to `DEC_12_UTC` at
/// uptime 0. Returns the app and the commands from the last event.
fn online_app(cache: Option<RetrievedForecast>) -> (App, Vec<Command>) {
    let mut app = App::new();
    app.handle(Event::Started { cached: cache }, up(0));
    app.handle(Event::NetworkUp, up(0));
    let commands = app.handle(Event::ClockSynced(ts(DEC_12_UTC)), up(0));
    (app, commands)
}

#[test]
fn startup_with_cache_renders_it_immediately() {
    let mut app = App::new();

    let commands = app.handle(
        Event::Started {
            cached: Some(cached()),
        },
        up(0),
    );

    assert_eq!(commands, vec![Command::Render(Screen::Daily)]);
    assert_eq!(app.forecast(), Some(&cached()));
    assert_eq!(app.screen(), Screen::Daily);
    assert_eq!(app.freshness(up(0)), Freshness::Unknown);
}

#[test]
fn startup_without_cache_renders_unavailable_daily_screen() {
    let mut app = App::new();

    let commands = app.handle(Event::Started { cached: None }, up(0));

    assert_eq!(commands, vec![Command::Render(Screen::Daily)]);
    assert_eq!(app.forecast(), None);
    assert_eq!(app.freshness(up(0)), Freshness::Unavailable);
}

#[test]
fn first_fetch_waits_for_network_and_clock() {
    let mut app = App::new();
    app.handle(Event::Started { cached: None }, up(0));

    assert_eq!(fetch_count(&app.handle(Event::Tick, up(1))), 0);
    assert_eq!(fetch_count(&app.handle(Event::NetworkUp, up(2))), 0);
    let commands = app.handle(Event::ClockSynced(ts(DEC_12_UTC)), up(3));

    assert_eq!(fetch_count(&commands), 1);
}

#[test]
fn clock_sync_rerenders_cached_forecast_with_known_freshness() {
    let mut app = App::new();
    app.handle(
        Event::Started {
            cached: Some(cached()),
        },
        up(0),
    );

    let commands = app.handle(Event::ClockSynced(ts(DEC_12_UTC)), up(5));

    assert_eq!(commands, vec![Command::Render(Screen::Daily)]);
    assert_eq!(app.wall_clock(up(65)), Some(ts(DEC_12_UTC + 60)));
    assert_eq!(app.freshness(up(5)), Freshness::Current);
}

#[test]
fn successful_refresh_replaces_persists_renders_and_schedules() {
    let (mut app, commands) = online_app(Some(cached()));
    assert_eq!(fetch_count(&commands), 1);

    let commands = app.handle(Event::FetchSucceeded(snapshot(20.0)), up(10));

    let expected = RetrievedForecast::new(snapshot(20.0), ts(DEC_12_UTC + 10));
    assert_eq!(app.forecast(), Some(&expected));
    assert_eq!(
        commands,
        vec![
            Command::PersistForecast(expected),
            Command::Render(Screen::Daily),
            Command::ScheduleRefresh {
                at: up(10 + REFRESH_INTERVAL_SECONDS),
            },
        ]
    );
}

#[test]
fn refresh_repeats_after_interval() {
    let (mut app, _) = online_app(None);
    app.handle(Event::FetchSucceeded(snapshot(20.0)), up(10));

    let before = app.handle(Event::Tick, up(9 + REFRESH_INTERVAL_SECONDS));
    let due = app.handle(Event::Tick, up(10 + REFRESH_INTERVAL_SECONDS));

    assert_eq!(fetch_count(&before), 0);
    assert_eq!(fetch_count(&due), 1);
}

#[test]
fn only_one_fetch_is_in_flight() {
    let (mut app, _) = online_app(None);

    assert_eq!(fetch_count(&app.handle(Event::Tick, up(1))), 0);
    assert_eq!(fetch_count(&app.handle(Event::NetworkUp, up(2))), 0);
}

#[test]
fn network_failure_keeps_cached_forecast() {
    let (mut app, _) = online_app(Some(cached()));

    let commands = app.handle(Event::FetchFailed(FetchFailure::Network), up(10));

    assert_eq!(app.forecast(), Some(&cached()));
    assert_eq!(
        commands,
        vec![Command::ScheduleRefresh {
            at: up(10 + RETRY_INITIAL_DELAY_SECONDS),
        }]
    );
}

#[test]
fn invalid_response_keeps_cached_forecast() {
    let (mut app, _) = online_app(Some(cached()));
    let body = include_bytes!("fixtures/open_meteo/truncated.json");
    let event = match parse_forecast(body) {
        Ok(snapshot) => Event::FetchSucceeded(snapshot),
        Err(_) => Event::FetchFailed(FetchFailure::InvalidResponse),
    };

    let commands = app.handle(event, up(10));

    assert_eq!(app.forecast(), Some(&cached()));
    assert!(!commands
        .iter()
        .any(|command| matches!(command, Command::PersistForecast(_))));
    assert_eq!(high_of(&app), Some(10.0));
}

#[test]
fn failures_back_off_exponentially_then_recover() {
    let (mut app, _) = online_app(Some(cached()));
    let mut now = 0;
    let mut delays = Vec::new();

    for _ in 0..3 {
        now += 1;
        let commands = app.handle(Event::FetchFailed(FetchFailure::Network), up(now));
        let [Command::ScheduleRefresh { at }] = commands[..] else {
            panic!("expected a single ScheduleRefresh, got {commands:?}");
        };
        let delay = at.seconds() - now;
        delays.push(delay);

        assert_eq!(
            fetch_count(&app.handle(Event::Tick, up(now + delay - 1))),
            0
        );
        now += delay;
        assert_eq!(fetch_count(&app.handle(Event::Tick, up(now))), 1);
    }

    let initial = RETRY_INITIAL_DELAY_SECONDS;
    assert_eq!(delays, vec![initial, initial * 2, initial * 4]);
    assert_eq!(high_of(&app), Some(10.0));

    now += 1;
    let commands = app.handle(Event::FetchSucceeded(snapshot(20.0)), up(now));
    assert_eq!(high_of(&app), Some(20.0));
    assert!(commands.contains(&Command::ScheduleRefresh {
        at: up(now + REFRESH_INTERVAL_SECONDS),
    }));

    // Backoff restarts from the initial delay after a success.
    now += REFRESH_INTERVAL_SECONDS;
    assert_eq!(fetch_count(&app.handle(Event::Tick, up(now))), 1);
    let commands = app.handle(Event::FetchFailed(FetchFailure::Network), up(now));
    assert_eq!(
        commands,
        vec![Command::ScheduleRefresh {
            at: up(now + initial),
        }]
    );
}

#[test]
fn retry_delay_is_capped() {
    assert_eq!(retry_delay_seconds(0), RETRY_INITIAL_DELAY_SECONDS);
    assert_eq!(retry_delay_seconds(1), RETRY_INITIAL_DELAY_SECONDS);
    assert_eq!(retry_delay_seconds(2), RETRY_INITIAL_DELAY_SECONDS * 2);
    assert_eq!(retry_delay_seconds(64), RETRY_MAX_DELAY_SECONDS);
    assert_eq!(retry_delay_seconds(u32::MAX), RETRY_MAX_DELAY_SECONDS);
}

#[test]
fn network_down_defers_due_fetch_until_network_returns() {
    let (mut app, _) = online_app(None);
    app.handle(Event::FetchFailed(FetchFailure::Network), up(1));
    app.handle(Event::NetworkDown, up(2));

    let offline = app.handle(Event::Tick, up(1 + RETRY_INITIAL_DELAY_SECONDS));
    let back = app.handle(Event::NetworkUp, up(100));

    assert_eq!(fetch_count(&offline), 0);
    assert_eq!(fetch_count(&back), 1);
}

#[test]
fn unexpected_fetch_result_is_ignored() {
    let mut app = App::new();
    app.handle(
        Event::Started {
            cached: Some(cached()),
        },
        up(0),
    );

    let commands = app.handle(Event::FetchSucceeded(snapshot(20.0)), up(1));

    assert_eq!(commands, vec![]);
    assert_eq!(app.forecast(), Some(&cached()));
}

#[test]
fn button_cycles_daily_hourly_weekly() {
    let mut app = App::new();
    app.handle(Event::Started { cached: None }, up(0));
    let mut rendered = Vec::new();

    for _ in 0..4 {
        rendered.extend(app.handle(Event::ButtonPressed, up(1)));
    }

    assert_eq!(
        rendered,
        vec![
            Command::Render(Screen::Hourly),
            Command::Render(Screen::Weekly),
            Command::Render(Screen::Daily),
            Command::Render(Screen::Hourly),
        ]
    );
    assert_eq!(app.screen(), Screen::Hourly);
}

#[test]
fn tick_rerenders_when_local_hour_or_freshness_changes() {
    let (mut app, _) = online_app(Some(cached()));
    // Synced at 09:00 Tokyo; already rendered at sync.

    assert_eq!(app.handle(Event::Tick, up(59 * 60)), vec![]);
    assert_eq!(
        app.handle(Event::Tick, up(60 * 60)),
        vec![Command::Render(Screen::Daily)]
    );
    assert_eq!(app.handle(Event::Tick, up(60 * 60 + 1)), vec![]);

    // The cache was retrieved an hour before sync, so it turns outdated one
    // second after the 11:00 hour change.
    assert_eq!(
        app.handle(Event::Tick, up(2 * 3600)),
        vec![Command::Render(Screen::Daily)]
    );
    assert_eq!(app.freshness(up(2 * 3600)), Freshness::Current);
    assert_eq!(
        app.handle(Event::Tick, up(2 * 3600 + 1)),
        vec![Command::Render(Screen::Daily)]
    );
    assert_eq!(app.freshness(up(2 * 3600 + 1)), Freshness::Outdated);
}

#[test]
fn unavailable_reason_follows_connectivity_and_fetch_state() {
    let mut app = App::new();
    app.handle(Event::Started { cached: None }, up(0));
    assert_eq!(app.unavailable_reason(), UnavailableReason::NoWifi);

    app.handle(Event::NetworkUp, up(1));
    assert_eq!(app.unavailable_reason(), UnavailableReason::NoTimeSync);

    app.handle(Event::ClockSynced(ts(DEC_12_UTC)), up(2));
    assert_eq!(app.unavailable_reason(), UnavailableReason::Fetching);

    app.handle(Event::FetchFailed(FetchFailure::Network), up(3));
    assert_eq!(app.unavailable_reason(), UnavailableReason::FetchFailed);

    app.handle(Event::NetworkDown, up(4));
    assert_eq!(app.unavailable_reason(), UnavailableReason::NoWifi);
}

#[test]
fn unavailable_screen_rerenders_when_reason_changes() {
    let mut app = App::new();
    app.handle(Event::Started { cached: None }, up(0));

    assert_eq!(
        app.handle(Event::NetworkUp, up(1)),
        vec![Command::Render(Screen::Daily)]
    );
    let commands = app.handle(Event::ClockSynced(ts(DEC_12_UTC)), up(2));
    assert_eq!(
        commands,
        vec![Command::Render(Screen::Daily), Command::StartFetch]
    );
    assert_eq!(
        app.handle(Event::FetchFailed(FetchFailure::Network), up(3)),
        vec![
            Command::Render(Screen::Daily),
            Command::ScheduleRefresh {
                at: up(3 + RETRY_INITIAL_DELAY_SECONDS),
            },
        ]
    );
    assert_eq!(app.handle(Event::Tick, up(4)), vec![]);
}

#[test]
fn connectivity_changes_do_not_rerender_an_available_forecast() {
    let (mut app, _) = online_app(Some(cached()));

    assert_eq!(app.handle(Event::NetworkDown, up(1)), vec![]);
}

#[test]
fn screen_without_entries_rerenders_when_reason_changes() {
    // At 2026-12-13 01:00 Tokyo the hourly entries (12th only) have ended,
    // so the hourly screen shows the reason while the daily screen does not.
    let (mut app, _) = online_app(Some(cached()));
    let later = (16 * HOUR) as u64;
    app.handle(Event::FetchFailed(FetchFailure::Network), up(0));
    app.handle(Event::Tick, up(later));
    assert_eq!(app.freshness(up(later)), Freshness::Outdated);
    assert_eq!(app.handle(Event::NetworkDown, up(later)), vec![]);

    app.handle(Event::ButtonPressed, up(later));
    let commands = app.handle(Event::NetworkUp, up(later));

    assert!(commands.contains(&Command::Render(Screen::Hourly)));
}

#[test]
fn outdated_forecast_rerenders_when_its_age_reaches_a_new_hour() {
    // Retrieved at 08:30 Tokyo, so age hours change at half past, apart from
    // local hour changes.
    let cache = RetrievedForecast::new(snapshot(10.0), ts(DEC_12_UTC - HOUR / 2));
    let (mut app, _) = online_app(Some(cache));
    app.handle(Event::FetchFailed(FetchFailure::Network), up(0));
    let outdated_at = (5 * HOUR / 2 + 1) as u64;
    app.handle(Event::Tick, up(outdated_at));
    assert_eq!(app.freshness(up(outdated_at)), Freshness::Outdated);
    app.handle(Event::Tick, up(3 * 3600));

    let before = app.handle(Event::Tick, up(7 * 1800 - 1));
    let at = app.handle(Event::Tick, up(7 * 1800));

    assert!(!before.contains(&Command::Render(Screen::Daily)));
    assert!(at.contains(&Command::Render(Screen::Daily)));
}
