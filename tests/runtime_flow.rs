//! Host tests for the runtime flow in `main` (architecture §5): HTTP
//! responses become application events, `display::draw_screen` renders the
//! application's screen, and a fetched forecast survives a reboot through
//! storage.

mod common;

use std::path::Path;

use common::Framebuffer;
use weather_stick::app::{App, Command, Event, FetchFailure, Screen, UnavailableReason, Uptime};
use weather_stick::display::{self, daily, hourly, weekly};
use weather_stick::storage::{MemoryStore, Storage};
use weather_stick::weather::freshness::{Freshness, RetrievedForecast, Timestamp};
use weather_stick::weather::open_meteo::parse_forecast;

/// 2026-12-12T14:00 in Tokyo, the first hourly entry of `tokyo.json`.
const FIXTURE_START_UTC: i64 = 1_797_051_600;
const HOUR: u64 = 3600;
/// Offline, as on every boot until Wi-Fi connects.
const REASON: UnavailableReason = UnavailableReason::NoWifi;

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/open_meteo")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn ts(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_seconds(unix_seconds).unwrap()
}

fn at(seconds: u64) -> Uptime {
    Uptime::from_seconds(seconds)
}

#[test]
fn ok_response_with_valid_forecast_succeeds() {
    let body = fixture("tokyo.json");
    assert_eq!(
        Event::from_http_response(200, &body),
        Event::FetchSucceeded(parse_forecast(&body).unwrap())
    );
}

#[test]
fn http_error_status_is_a_network_failure() {
    let body = fixture("tokyo.json");
    for status in [199, 204, 301, 400, 404, 429, 500, 503] {
        assert_eq!(
            Event::from_http_response(status, &body),
            Event::FetchFailed(FetchFailure::Network),
            "status {status}"
        );
    }
}

#[test]
fn invalid_body_is_an_invalid_response() {
    for name in [
        "truncated.json",
        "missing_daily.json",
        "length_mismatch.json",
    ] {
        assert_eq!(
            Event::from_http_response(200, &fixture(name)),
            Event::FetchFailed(FetchFailure::InvalidResponse),
            "{name}"
        );
    }
    assert_eq!(
        Event::from_http_response(200, b""),
        Event::FetchFailed(FetchFailure::InvalidResponse)
    );
}

fn render_with_entry_point(
    screen: Screen,
    forecast: Option<&RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
) -> Framebuffer {
    let mut fb = Framebuffer::new();
    match screen {
        Screen::Daily => daily::draw_daily_screen(&mut fb, forecast, now, reason),
        Screen::Hourly => hourly::draw_hourly_screen(&mut fb, forecast, now, reason),
        Screen::Weekly => weekly::draw_weekly_screen(&mut fb, forecast, now, reason),
    }
    .unwrap();
    fb
}

fn render(
    screen: Screen,
    forecast: Option<&RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
) -> Framebuffer {
    let mut fb = Framebuffer::new();
    display::draw_screen(&mut fb, screen, forecast, now, reason).unwrap();
    fb
}

fn same_pixels(a: &Framebuffer, b: &Framebuffer) -> bool {
    a.points().eq(b.points())
}

#[test]
fn draw_screen_dispatches_to_each_screen_entry_point() {
    let forecast = RetrievedForecast::new(
        parse_forecast(&fixture("tokyo.json")).unwrap(),
        ts(FIXTURE_START_UTC),
    );
    let now = Some(ts(FIXTURE_START_UTC + 4 * 3600));
    for screen in [Screen::Daily, Screen::Hourly, Screen::Weekly] {
        for (forecast, now) in [(Some(&forecast), now), (Some(&forecast), None), (None, now)] {
            let expected = render_with_entry_point(screen, forecast, now, REASON);
            let actual = render(screen, forecast, now, REASON);
            assert!(same_pixels(&expected, &actual), "{screen:?}");
        }
    }
    // The screens differ, so dispatching to the wrong one is detected.
    let daily = render(Screen::Daily, Some(&forecast), now, REASON);
    let hourly = render(Screen::Hourly, Some(&forecast), now, REASON);
    let weekly = render(Screen::Weekly, Some(&forecast), now, REASON);
    assert!(!same_pixels(&daily, &hourly));
    assert!(!same_pixels(&hourly, &weekly));
}

/// Performs `commands` the way `main` does and returns the screens rendered
/// and whether a fetch was started.
fn perform(
    app: &App,
    storage: &mut Storage<MemoryStore>,
    commands: Vec<Command>,
    now: Uptime,
) -> (Vec<Framebuffer>, bool) {
    let mut frames = Vec::new();
    let mut fetch = false;
    for command in commands {
        match command {
            Command::Render(screen) => frames.push(render(
                screen,
                app.forecast(),
                app.wall_clock(now),
                app.unavailable_reason(),
            )),
            Command::StartFetch => fetch = true,
            Command::PersistForecast(forecast) => {
                storage.save_forecast(&forecast).unwrap();
            }
            Command::ScheduleRefresh { .. } => {}
        }
    }
    (frames, fetch)
}

#[test]
fn boot_without_cache_shows_unavailable_then_the_fetched_forecast() {
    let mut storage = Storage::new(MemoryStore::default());
    let mut app = App::new();

    let cached = storage.load_forecast().unwrap();
    let commands = app.handle(Event::Started { cached }, at(0));
    let (frames, fetch) = perform(&app, &mut storage, commands, at(0));
    assert!(!fetch);
    assert!(same_pixels(
        &frames[0],
        &render(Screen::Daily, None, None, REASON)
    ));

    app.handle(Event::NetworkUp, at(5));
    let commands = app.handle(Event::ClockSynced(ts(FIXTURE_START_UTC)), at(6));
    let (_, fetch) = perform(&app, &mut storage, commands, at(6));
    assert!(fetch, "fetch starts once connected and synced");

    let event = Event::from_http_response(200, &fixture("tokyo.json"));
    let commands = app.handle(event, at(8));
    let (frames, _) = perform(&app, &mut storage, commands, at(8));
    assert_eq!(app.freshness(at(8)), Freshness::Current);
    let expected = render(
        Screen::Daily,
        app.forecast(),
        app.wall_clock(at(8)),
        app.unavailable_reason(),
    );
    assert!(same_pixels(frames.last().unwrap(), &expected));
    assert_eq!(storage.load_forecast().unwrap().as_ref(), app.forecast());
}

#[test]
fn reboot_offline_shows_the_cached_forecast_then_recovers() {
    let mut storage = Storage::new(MemoryStore::default());
    let retrieved = RetrievedForecast::new(
        parse_forecast(&fixture("tokyo.json")).unwrap(),
        ts(FIXTURE_START_UTC),
    );
    storage.save_forecast(&retrieved).unwrap();

    // Reboot: the clock is unknown until SNTP syncs, so the age is unknown.
    let mut app = App::new();
    let cached = storage.load_forecast().unwrap();
    let commands = app.handle(Event::Started { cached }, at(0));
    let (frames, _) = perform(&app, &mut storage, commands, at(0));
    assert_eq!(app.freshness(at(0)), Freshness::Unknown);
    assert!(same_pixels(
        &frames[0],
        &render(Screen::Daily, Some(&retrieved), None, REASON)
    ));

    // Wi-Fi comes back 4 h later: outdated until the fetch succeeds.
    app.handle(Event::NetworkUp, at(4 * HOUR));
    let synced = ts(FIXTURE_START_UTC + 4 * HOUR as i64);
    let commands = app.handle(Event::ClockSynced(synced), at(4 * HOUR));
    assert_eq!(app.freshness(at(4 * HOUR)), Freshness::Outdated);
    let (_, fetch) = perform(&app, &mut storage, commands, at(4 * HOUR));
    assert!(fetch);

    // A failed fetch keeps the cached forecast.
    let commands = app.handle(Event::from_http_response(503, b""), at(4 * HOUR + 1));
    perform(&app, &mut storage, commands, at(4 * HOUR + 1));
    assert_eq!(app.forecast(), Some(&retrieved));

    // The retry succeeds and replaces it.
    let retry = at(4 * HOUR + 31);
    let commands = app.handle(Event::Tick, retry);
    assert!(commands.contains(&Command::StartFetch));
    let fetched = Event::from_http_response(200, &fixture("tokyo.json"));
    let commands = app.handle(fetched, retry);
    perform(&app, &mut storage, commands, retry);
    assert_eq!(app.freshness(retry), Freshness::Current);
    assert_eq!(storage.load_forecast().unwrap().as_ref(), app.forecast());
}

#[test]
fn button_switches_screens_while_a_fetch_is_in_flight() {
    let mut storage = Storage::new(MemoryStore::default());
    let mut app = App::new();
    app.handle(Event::Started { cached: None }, at(0));
    app.handle(Event::NetworkUp, at(1));
    let commands = app.handle(Event::ClockSynced(ts(FIXTURE_START_UTC)), at(1));
    assert!(commands.contains(&Command::StartFetch));

    for expected in [Screen::Hourly, Screen::Weekly, Screen::Daily] {
        let commands = app.handle(Event::ButtonPressed, at(2));
        assert_eq!(commands, vec![Command::Render(expected)]);
        let (frames, fetch) = perform(&app, &mut storage, commands, at(2));
        assert_eq!(frames.len(), 1);
        assert!(!fetch, "no second fetch while one is in flight");
    }
}
