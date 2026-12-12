//! Host tests for outdated, unknown-freshness, and unavailable forecast
//! states, rendered to an in-memory framebuffer.

mod common;

use common::{assert_regions_on_screen_and_disjoint, Framebuffer};
use embedded_graphics::primitives::Rectangle;
use weather_stick::app::UnavailableReason;
use weather_stick::display::daily::{self, draw_daily_screen};
use weather_stick::display::status::{
    self, age_text, draw_indicator, draw_unavailable, Indicator, View,
};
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
/// 15th 00:00 local), retrieved at the 12th 09:00 local.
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

/// Every display state, as (case, forecast, now).
fn states() -> Vec<(&'static str, Option<RetrievedForecast>, Option<Timestamp>)> {
    vec![
        ("current", Some(forecast()), Some(ts(DEC_12_UTC + HOUR))),
        (
            "outdated",
            Some(forecast()),
            Some(ts(DEC_12_UTC + 5 * HOUR)),
        ),
        ("unknown", Some(forecast()), None),
        ("no forecast", None, Some(ts(DEC_12_UTC))),
        ("no forecast, no clock", None, None),
        ("expired", Some(forecast()), Some(ts(DEC_12_UTC + 3 * DAY))),
    ]
}

fn render_daily(
    forecast: Option<&RetrievedForecast>,
    now: Option<Timestamp>,
    reason: UnavailableReason,
) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_daily_screen(&mut fb, forecast, now, reason).unwrap();
    fb
}

fn unavailable_regions() -> [(&'static str, Rectangle); 3] {
    [
        ("icon", status::layout::UNAVAILABLE_ICON),
        ("title", status::layout::UNAVAILABLE_TITLE),
        ("reason", status::layout::UNAVAILABLE_REASON),
    ]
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
fn indicator_region_is_disjoint_from_daily_regions() {
    let regions = [
        ("indicator", status::layout::INDICATOR),
        ("icon", daily::layout::ICON),
        ("label", daily::layout::LABEL),
        ("high", daily::layout::HIGH),
        ("low", daily::layout::LOW),
        ("precipitation", daily::layout::PRECIPITATION),
    ];
    assert_regions_on_screen_and_disjoint(&regions);
}

#[test]
fn unavailable_regions_are_on_screen_and_disjoint() {
    assert_regions_on_screen_and_disjoint(&unavailable_regions());
}

// Rendering each freshness state

fn render_unavailable(reason: UnavailableReason) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_unavailable(&mut fb, reason).unwrap();
    fb
}

#[test]
fn indicator_is_drawn_only_for_outdated_and_unknown_forecasts() {
    for (case, forecast, now) in states() {
        let fb = render_daily(forecast.as_ref(), now, UnavailableReason::NoWifi);
        fb.assert_on_screen_and_cleared(case);
        let unavailable = matches!(case, "no forecast" | "no forecast, no clock" | "expired");
        if unavailable {
            // Exactly the unavailable screen: no indicator, no forecast.
            assert!(
                fb.pixels == render_unavailable(UnavailableReason::NoWifi).pixels,
                "{case}: not the plain unavailable screen"
            );
        } else {
            let expected = matches!(case, "outdated" | "unknown");
            let drawn = fb.drawn_count_in(&status::layout::INDICATOR) > 0;
            assert_eq!(drawn, expected, "{case}: indicator drawn = {drawn}");
            assert!(
                fb.drawn_count_in(&daily::layout::HIGH) > 0,
                "{case}: forecast missing"
            );
        }
    }
}

#[test]
fn forecast_content_is_identical_across_available_states() {
    // The indicator is added on top of the screen; it never changes the
    // forecast itself.
    let f = forecast();
    let current = render_daily(
        Some(&f),
        Some(ts(DEC_12_UTC + HOUR)),
        UnavailableReason::NoWifi,
    );
    for now in [Some(ts(DEC_12_UTC + 5 * HOUR)), None] {
        let fb = render_daily(Some(&f), now, UnavailableReason::NoWifi);
        for area in [
            daily::layout::ICON,
            daily::layout::LABEL,
            daily::layout::HIGH,
            daily::layout::LOW,
            daily::layout::PRECIPITATION,
        ] {
            assert_eq!(fb.region(&area), current.region(&area), "{now:?} {area:?}");
        }
    }
}

#[test]
fn outdated_and_unknown_indicators_differ() {
    let f = forecast();
    let outdated = render_daily(
        Some(&f),
        Some(ts(DEC_12_UTC + 5 * HOUR)),
        UnavailableReason::NoWifi,
    );
    let unknown = render_daily(Some(&f), None, UnavailableReason::NoWifi);
    assert_ne!(
        outdated.region(&status::layout::INDICATOR),
        unknown.region(&status::layout::INDICATOR)
    );
}

#[test]
fn outdated_indicator_shows_the_age() {
    let f = forecast();
    let indicator = |hours| {
        render_daily(
            Some(&f),
            Some(ts(DEC_12_UTC + hours * HOUR)),
            UnavailableReason::NoWifi,
        )
        .region(&status::layout::INDICATOR)
    };
    assert_ne!(indicator(4), indicator(5));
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
        fb.pixels.fill(weather_stick::display::BACKGROUND);
        draw_indicator(&mut fb, indicator).unwrap();
        let case = format!("{indicator:?}");
        assert!(fb.out_of_bounds.is_empty(), "{case}: off screen");
        let stray = fb
            .drawn_points()
            .find(|p| !status::layout::INDICATOR.contains(*p));
        assert_eq!(stray, None, "{case}: drawn outside indicator region");
    }
}

#[test]
fn unavailable_reasons_render_distinctly_within_regions() {
    let reasons = UnavailableReason::ALL;
    let screens: Vec<Framebuffer> = reasons.iter().map(|&r| render_unavailable(r)).collect();
    for (reason, fb) in reasons.iter().zip(&screens) {
        let case = format!("{reason:?}");
        fb.assert_on_screen_and_cleared(&case);
        for (name, area) in unavailable_regions() {
            assert!(fb.drawn_count_in(&area) > 0, "{case}: {name} is empty");
        }
        if let Some(stray) = fb
            .drawn_points()
            .find(|p| !unavailable_regions().iter().any(|(_, r)| r.contains(*p)))
        {
            panic!("{case}: pixel {stray:?} drawn outside every region");
        }
    }
    let area = status::layout::UNAVAILABLE_REASON;
    for (i, a) in screens.iter().enumerate() {
        for (j, b) in screens.iter().enumerate().skip(i + 1) {
            assert_ne!(
                a.region(&area),
                b.region(&area),
                "{:?} and {:?} share a reason",
                reasons[i],
                reasons[j]
            );
        }
    }
}

#[test]
fn unavailable_daily_screen_shows_the_given_reason() {
    let no_wifi = render_daily(None, None, UnavailableReason::NoWifi);
    let failed = render_daily(None, None, UnavailableReason::FetchFailed);
    let area = status::layout::UNAVAILABLE_REASON;
    assert_ne!(no_wifi.region(&area), failed.region(&area));
}
