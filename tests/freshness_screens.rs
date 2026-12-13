//! Host tests for outdated, unknown-freshness, and unavailable forecast
//! states on every forecast screen, rendered to an in-memory framebuffer.

mod common;

use common::{assert_drawn_within, assert_regions_on_screen_and_disjoint, screen, Framebuffer};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use weather_stick::app::UnavailableReason;
use weather_stick::display::status::{
    self, age_text, draw_indicator, draw_unavailable, Indicator, View,
};
use weather_stick::display::{daily, hourly, weekly, BACKGROUND};
use weather_stick::weather::freshness::{RetrievedForecast, Timestamp};
use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    Probability, Timezone, WeatherCondition, WeeklyForecast,
};

/// 2026-12-12T00:00:00Z (09:00 in Tokyo).
const DEC_12_UTC: i64 = 1_797_033_600;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

fn ts(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_seconds(unix_seconds).unwrap()
}

fn date(day: u8) -> Date {
    Date::new(2026, 12, day).unwrap()
}

/// Tokyo forecast with daily entries for the 12th..=14th (valid until the
/// 15th 00:00 local) and hourly entries for the 12th, retrieved at the 12th
/// 09:00 local.
fn forecast() -> RetrievedForecast {
    let days = (12..=14)
        .map(|day| {
            DailyForecast::new(
                date(day),
                WeatherCondition::Rain,
                Celsius::new(12.0).unwrap(),
                Celsius::new(4.0).unwrap(),
                Probability::new(80).unwrap(),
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
    let snapshot = ForecastSnapshot::new(
        Location::new(35.6895, 139.6917).unwrap(),
        Timezone::new("Asia/Tokyo", 9 * 3600).unwrap(),
        hours,
        WeeklyForecast::new(days).unwrap(),
    )
    .unwrap();
    RetrievedForecast::new(snapshot, ts(DEC_12_UTC))
}

#[derive(Debug, Clone, Copy)]
enum Screen {
    Daily,
    Hourly,
    Weekly,
}

const SCREENS: [Screen; 3] = [Screen::Daily, Screen::Hourly, Screen::Weekly];

impl Screen {
    fn render(
        self,
        forecast: Option<&RetrievedForecast>,
        now: Option<Timestamp>,
        reason: UnavailableReason,
    ) -> Framebuffer {
        let mut fb = Framebuffer::new();
        match self {
            Screen::Daily => daily::draw_daily_screen(&mut fb, forecast, now, reason),
            Screen::Hourly => hourly::draw_hourly_screen(&mut fb, forecast, now, reason),
            Screen::Weekly => weekly::draw_weekly_screen(&mut fb, forecast, now, reason),
        }
        .unwrap();
        fb
    }

    /// Every content region of the screen.
    fn regions(self) -> Vec<(String, Rectangle)> {
        let named = |name: &str, area| (name.to_string(), area);
        match self {
            Screen::Daily => vec![
                named("icon", daily::layout::ICON),
                named("label", daily::layout::LABEL),
                named("high", daily::layout::HIGH),
                named("low", daily::layout::LOW),
                named("precipitation", daily::layout::PRECIPITATION),
            ],
            Screen::Hourly => (0..hourly::layout::COLUMNS)
                .flat_map(|i| {
                    [
                        (format!("time {i}"), hourly::layout::time(i)),
                        (format!("icon {i}"), hourly::layout::icon(i)),
                        (format!("temperature {i}"), hourly::layout::temperature(i)),
                        (
                            format!("precipitation {i}"),
                            hourly::layout::precipitation(i),
                        ),
                    ]
                })
                .collect(),
            Screen::Weekly => (0..weekly::layout::COLUMNS)
                .flat_map(|i| {
                    [
                        (format!("weekday {i}"), weekly::layout::weekday(i)),
                        (format!("icon {i}"), weekly::layout::icon(i)),
                        (format!("high {i}"), weekly::layout::high(i)),
                        (format!("low {i}"), weekly::layout::low(i)),
                    ]
                })
                .collect(),
        }
    }

    /// A region drawn whenever the screen shows a forecast.
    fn primary_region(self) -> Rectangle {
        match self {
            Screen::Daily => daily::layout::HIGH,
            Screen::Hourly => hourly::layout::temperature(0),
            Screen::Weekly => weekly::layout::high(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Expected {
    Plain,
    Indicator,
    Unavailable,
}

/// Every display state, as (case, forecast, now, expected on every screen).
fn states() -> Vec<(
    &'static str,
    Option<RetrievedForecast>,
    Option<Timestamp>,
    Expected,
)> {
    vec![
        (
            "current",
            Some(forecast()),
            Some(ts(DEC_12_UTC + HOUR)),
            Expected::Plain,
        ),
        (
            "outdated",
            Some(forecast()),
            Some(ts(DEC_12_UTC + 5 * HOUR)),
            Expected::Indicator,
        ),
        ("unknown", Some(forecast()), None, Expected::Indicator),
        (
            "no forecast",
            None,
            Some(ts(DEC_12_UTC)),
            Expected::Unavailable,
        ),
        ("no forecast, no clock", None, None, Expected::Unavailable),
        (
            "expired",
            Some(forecast()),
            Some(ts(DEC_12_UTC + 3 * DAY)),
            Expected::Unavailable,
        ),
    ]
}

fn render_unavailable(reason: UnavailableReason) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_unavailable(&mut fb, reason).unwrap();
    fb
}

fn unavailable_regions() -> Vec<(String, Rectangle)> {
    [
        ("icon", status::layout::UNAVAILABLE_ICON),
        ("title", status::layout::UNAVAILABLE_TITLE),
        ("reason", status::layout::UNAVAILABLE_REASON),
    ]
    .into_iter()
    .map(|(name, area)| (name.to_string(), area))
    .collect()
}

fn indicator_region() -> (String, Rectangle) {
    ("indicator".to_string(), status::layout::INDICATOR)
}

fn whole_screen(fb: &Framebuffer) -> Vec<embedded_graphics::pixelcolor::Rgb565> {
    fb.area_pixels(&screen())
}

/// Asserts `fb` shows a forecast on `screen` and, exactly when
/// `with_indicator`, the indicator.
fn assert_forecast_shown(fb: &Framebuffer, screen: Screen, with_indicator: bool, case: &str) {
    let mut regions = screen.regions();
    regions.push(indicator_region());
    assert_drawn_within(fb, &regions, case);
    let drawn = fb.drawn_count_in(&status::layout::INDICATOR) > 0;
    assert_eq!(drawn, with_indicator, "{case}: indicator drawn = {drawn}");
    assert!(
        fb.drawn_count_in(&screen.primary_region()) > 0,
        "{case}: forecast missing"
    );
}

// View selection

#[test]
fn view_shows_forecast_without_indicator_when_current() {
    let f = forecast();
    let view = View::new(Some(&f), Some(ts(DEC_12_UTC + HOUR)));
    assert_eq!(
        view,
        View::Forecast {
            forecast: &f,
            indicator: None
        }
    );
}

#[test]
fn view_shows_outdated_indicator_with_age() {
    let f = forecast();
    let view = View::new(Some(&f), Some(ts(DEC_12_UTC + 5 * HOUR + 10 * MINUTE)));
    assert_eq!(
        view,
        View::Forecast {
            forecast: &f,
            indicator: Some(Indicator::Outdated {
                age_seconds: 5 * HOUR + 10 * MINUTE
            })
        }
    );
}

#[test]
fn view_shows_unknown_indicator_without_clock() {
    let f = forecast();
    assert_eq!(
        View::new(Some(&f), None),
        View::Forecast {
            forecast: &f,
            indicator: Some(Indicator::Unknown)
        }
    );
}

#[test]
fn view_is_unavailable_without_forecast_or_after_validity() {
    let f = forecast();
    assert_eq!(View::new(None, Some(ts(DEC_12_UTC))), View::Unavailable);
    assert_eq!(View::new(None, None), View::Unavailable);
    assert_eq!(
        View::new(Some(&f), Some(ts(DEC_12_UTC + 3 * DAY))),
        View::Unavailable
    );
}

// Age text

#[test]
fn age_text_uses_largest_whole_unit() {
    let cases = [
        (-5, "0m ago"),
        (0, "0m ago"),
        (59 * MINUTE, "59m ago"),
        (HOUR, "1h ago"),
        (3 * HOUR + 59 * MINUTE, "3h ago"),
        (47 * HOUR, "47h ago"),
        (48 * HOUR, "2d ago"),
        (6 * DAY + 23 * HOUR, "6d ago"),
        (99 * DAY, "99d ago"),
        (100 * DAY, "99d ago"),
        (i64::MAX, "99d ago"),
    ];
    for (age, expected) in cases {
        assert_eq!(age_text(age), expected, "age {age}s");
    }
}

// Layout

#[test]
fn indicator_region_is_disjoint_from_every_screen_region() {
    for screen in SCREENS {
        let mut regions = screen.regions();
        regions.push(indicator_region());
        assert_regions_on_screen_and_disjoint(&regions);
    }
}

#[test]
fn unavailable_regions_are_on_screen_and_disjoint() {
    assert_regions_on_screen_and_disjoint(&unavailable_regions());
}

// Rendering each freshness state

#[test]
fn indicator_is_drawn_only_for_outdated_and_unknown_forecasts() {
    let unavailable = whole_screen(&render_unavailable(UnavailableReason::NoWifi));
    for screen in SCREENS {
        for (case, forecast, now, expected) in states() {
            let fb = screen.render(forecast.as_ref(), now, UnavailableReason::NoWifi);
            let case = format!("{screen:?} {case}");
            match expected {
                Expected::Unavailable => assert!(
                    whole_screen(&fb) == unavailable,
                    "{case}: not the plain unavailable screen"
                ),
                Expected::Plain => assert_forecast_shown(&fb, screen, false, &case),
                Expected::Indicator => assert_forecast_shown(&fb, screen, true, &case),
            }
        }
    }
}

#[test]
fn forecast_content_is_identical_across_available_states() {
    // The indicator is added on top of the screen; it never changes the
    // forecast itself.
    let f = forecast();
    for screen in SCREENS {
        let current = screen.render(
            Some(&f),
            Some(ts(DEC_12_UTC + HOUR)),
            UnavailableReason::NoWifi,
        );
        // Same local hour as `current` (10:00), retrieved 5 h earlier.
        let outdated_forecast =
            RetrievedForecast::new(f.snapshot().clone(), ts(DEC_12_UTC - 4 * HOUR));
        let outdated = screen.render(
            Some(&outdated_forecast),
            Some(ts(DEC_12_UTC + HOUR)),
            UnavailableReason::NoWifi,
        );
        // Unknown clock falls back to the retrieval time (10:00).
        let unknown_forecast = RetrievedForecast::new(f.snapshot().clone(), ts(DEC_12_UTC + HOUR));
        let unknown = screen.render(Some(&unknown_forecast), None, UnavailableReason::NoWifi);
        for (state, fb) in [("outdated", outdated), ("unknown", unknown)] {
            assert!(fb.drawn_count_in(&status::layout::INDICATOR) > 0);
            for (name, area) in screen.regions() {
                assert_eq!(
                    fb.area_pixels(&area),
                    current.area_pixels(&area),
                    "{screen:?} {state}: {name}"
                );
            }
        }
    }
}

#[test]
fn outdated_and_unknown_indicators_differ() {
    let f = forecast();
    for screen in SCREENS {
        let outdated = screen.render(
            Some(&f),
            Some(ts(DEC_12_UTC + 5 * HOUR)),
            UnavailableReason::NoWifi,
        );
        let unknown = screen.render(Some(&f), None, UnavailableReason::NoWifi);
        assert_ne!(
            outdated.area_pixels(&status::layout::INDICATOR),
            unknown.area_pixels(&status::layout::INDICATOR),
            "{screen:?}"
        );
    }
}

#[test]
fn outdated_indicator_shows_the_age() {
    let f = forecast();
    for screen in SCREENS {
        let indicator = |hours| {
            screen
                .render(
                    Some(&f),
                    Some(ts(DEC_12_UTC + hours * HOUR)),
                    UnavailableReason::NoWifi,
                )
                .area_pixels(&status::layout::INDICATOR)
        };
        assert_ne!(indicator(4), indicator(5), "{screen:?}");
    }
}

#[test]
fn hourly_screen_is_unavailable_when_no_hours_remain() {
    // 2026-12-13 01:00 in Tokyo: today and the coming days are still
    // covered, but the hourly entries ended at the 12th 23:00.
    let f = forecast();
    let now = Some(ts(DEC_12_UTC + 16 * HOUR));
    let fb = Screen::Hourly.render(Some(&f), now, UnavailableReason::FetchFailed);
    assert!(
        whole_screen(&fb) == whole_screen(&render_unavailable(UnavailableReason::FetchFailed)),
        "hourly screen without upcoming hours is not the unavailable screen"
    );
    for screen in [Screen::Daily, Screen::Weekly] {
        let fb = screen.render(Some(&f), now, UnavailableReason::FetchFailed);
        assert_forecast_shown(&fb, screen, true, &format!("{screen:?}"));
    }
}

#[test]
fn weekly_screen_starts_at_the_local_date() {
    // 2026-12-13 01:00 in Tokyo: the 12th is no longer shown.
    let f = forecast();
    let today = Screen::Weekly.render(
        Some(&f),
        Some(ts(DEC_12_UTC + 16 * HOUR)),
        UnavailableReason::NoWifi,
    );
    assert!(today.drawn_count_in(&weekly::layout::high(1)) > 0);
    assert_eq!(today.drawn_count_in(&weekly::layout::high(2)), 0);
}

#[test]
fn widest_indicators_fit_their_region() {
    for indicator in [
        Indicator::Unknown,
        Indicator::Outdated {
            age_seconds: 47 * HOUR,
        },
        Indicator::Outdated {
            age_seconds: i64::MAX,
        },
    ] {
        let mut fb = Framebuffer::new();
        fb.clear(BACKGROUND).unwrap();
        draw_indicator(&mut fb, indicator).unwrap();
        assert_drawn_within(&fb, &[indicator_region()], &format!("{indicator:?}"));
    }
}

#[test]
fn unavailable_reasons_render_distinctly_within_regions() {
    let reasons = UnavailableReason::ALL;
    let screens: Vec<Framebuffer> = reasons.iter().map(|&r| render_unavailable(r)).collect();
    for (reason, fb) in reasons.iter().zip(&screens) {
        let case = format!("{reason:?}");
        assert_drawn_within(fb, &unavailable_regions(), &case);
        for (name, area) in unavailable_regions() {
            assert!(fb.drawn_count_in(&area) > 0, "{case}: {name} is empty");
        }
    }
    let area = status::layout::UNAVAILABLE_REASON;
    for (i, a) in screens.iter().enumerate() {
        for (j, b) in screens.iter().enumerate().skip(i + 1) {
            assert_ne!(
                a.area_pixels(&area),
                b.area_pixels(&area),
                "{:?} and {:?} share a reason",
                reasons[i],
                reasons[j]
            );
        }
    }
}

#[test]
fn unavailable_screens_show_the_given_reason() {
    let area = status::layout::UNAVAILABLE_REASON;
    for screen in SCREENS {
        let no_wifi = screen.render(None, None, UnavailableReason::NoWifi);
        let failed = screen.render(None, None, UnavailableReason::FetchFailed);
        assert_ne!(
            no_wifi.area_pixels(&area),
            failed.area_pixels(&area),
            "{screen:?}"
        );
    }
}
