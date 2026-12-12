//! Host tests for Open-Meteo request building and response parsing.
//!
//! `tokyo.json` and `st_johns.json` follow the Open-Meteo response format for
//! the URL built by `forecast_url`; `scripts/record-open-meteo-fixtures.sh`
//! re-records them (expected values below must then be updated). The other
//! fixtures are hand-made invalid variants.

use std::path::Path;

use serde_json::{json, Value};
use weather_stick::weather::model::{
    Celsius, Date, ForecastSnapshot, LocalDateTime, Location, ModelError, Probability,
    WeatherCondition,
};
use weather_stick::weather::open_meteo::{
    condition_from_wmo, forecast_url, parse_forecast, ParseError,
};

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/open_meteo")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn tokyo_value() -> Value {
    serde_json::from_slice(&fixture("tokyo.json")).unwrap()
}

fn parse_value(value: &Value) -> Result<ForecastSnapshot, ParseError> {
    parse_forecast(&serde_json::to_vec(value).unwrap())
}

fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).unwrap()
}

fn celsius(value: f32) -> Celsius {
    Celsius::new(value).unwrap()
}

fn pct(value: u8) -> Probability {
    Probability::new(value).unwrap()
}

// Request URL

#[test]
fn forecast_url_requests_fields_needed_by_domain_models() {
    let url = forecast_url(Location::new(35.6895, 139.6917).unwrap(), "Asia/Tokyo");
    assert_eq!(
        url,
        "https://api.open-meteo.com/v1/forecast\
         ?latitude=35.6895&longitude=139.6917\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &hourly=weather_code,temperature_2m,precipitation_probability\
         &timezone=Asia%2FTokyo&forecast_days=7&forecast_hours=24"
    );
}

#[test]
fn forecast_url_encodes_timezone_and_negative_coordinates() {
    let url = forecast_url(
        Location::new(-33.5, -70.25).unwrap(),
        "America/Port-au Prince+x",
    );
    assert!(url.contains("latitude=-33.5&longitude=-70.25&"));
    assert!(url.contains("&timezone=America%2FPort-au%20Prince%2Bx&"));
}

// Valid fixtures

#[test]
fn parses_tokyo_fixture() {
    let snapshot = parse_forecast(&fixture("tokyo.json")).unwrap();

    assert_eq!(snapshot.location(), Location::new(35.7, 139.6875).unwrap());
    assert_eq!(snapshot.timezone().name(), "Asia/Tokyo");
    assert_eq!(snapshot.timezone().utc_offset_seconds(), 32400);

    let hourly = snapshot.hourly();
    assert_eq!(hourly.len(), 24);
    assert_eq!(
        hourly[0].time(),
        LocalDateTime::new(date(2026, 12, 12), 14, 0).unwrap()
    );
    assert_eq!(hourly[0].condition(), WeatherCondition::Cloudy);
    assert_eq!(hourly[0].temperature(), celsius(12.4));
    assert_eq!(hourly[0].precipitation_probability(), pct(5));
    assert_eq!(
        hourly[20].time(),
        LocalDateTime::new(date(2026, 12, 13), 10, 0).unwrap()
    );
    assert_eq!(hourly[20].condition(), WeatherCondition::Rain);
    assert_eq!(hourly[20].temperature(), celsius(9.5));
    assert_eq!(hourly[20].precipitation_probability(), pct(75));

    let days = snapshot.weekly().days();
    assert_eq!(days.len(), 7);
    assert_eq!(days[0].date(), date(2026, 12, 12));
    assert_eq!(days[0].condition(), WeatherCondition::Cloudy);
    assert_eq!(days[0].high(), celsius(13.1));
    assert_eq!(days[0].low(), celsius(5.0));
    assert_eq!(days[0].precipitation_probability(), pct(10));
    assert_eq!(days[6].date(), date(2026, 12, 18));
    assert_eq!(days[6].condition(), WeatherCondition::Rain);
    assert_eq!(days[6].high(), celsius(10.9));
    assert_eq!(days[6].low(), celsius(6.0));
    assert_eq!(days[6].precipitation_probability(), pct(45));
}

#[test]
fn parses_st_johns_fixture_with_negative_offset_and_subzero_temperatures() {
    let snapshot = parse_forecast(&fixture("st_johns.json")).unwrap();

    assert_eq!(snapshot.location(), Location::new(47.56, -52.70).unwrap());
    assert_eq!(snapshot.timezone().name(), "America/St_Johns");
    assert_eq!(snapshot.timezone().utc_offset_seconds(), -12600);

    let hourly = snapshot.hourly();
    assert_eq!(hourly.len(), 24);
    assert_eq!(hourly[0].condition(), WeatherCondition::Snow);
    assert_eq!(hourly[0].temperature(), celsius(-2.1));
    assert_eq!(
        hourly[23].time(),
        LocalDateTime::new(date(2026, 12, 13), 1, 0).unwrap()
    );

    let days = snapshot.weekly().days();
    assert_eq!(days.len(), 7);
    assert_eq!(days[1].high(), celsius(-1.2));
    assert_eq!(days[1].low(), celsius(-6.4));
    assert_eq!(days[1].precipitation_probability(), pct(95));
    assert_eq!(days[3].condition(), WeatherCondition::Fog);
    assert_eq!(days[6].condition(), WeatherCondition::PartlyCloudy);
}

// WMO weather codes

#[test]
fn maps_wmo_codes_to_conditions() {
    let cases: &[(&[u8], WeatherCondition)] = &[
        (&[0, 1], WeatherCondition::Clear),
        (&[2], WeatherCondition::PartlyCloudy),
        (&[3], WeatherCondition::Cloudy),
        (&[45, 48], WeatherCondition::Fog),
        (&[51, 53, 55, 56, 57], WeatherCondition::Drizzle),
        (&[61, 63, 65, 66, 67, 80, 81, 82], WeatherCondition::Rain),
        (&[71, 73, 75, 77, 85, 86], WeatherCondition::Snow),
        (&[95, 96, 99], WeatherCondition::Thunderstorm),
        (&[4, 10, 50, 98], WeatherCondition::Unknown),
    ];
    for (codes, expected) in cases {
        for &code in *codes {
            assert_eq!(condition_from_wmo(code), *expected, "code {code}");
        }
    }
}

// Invalid fixtures

#[test]
fn rejects_truncated_json() {
    let err = parse_forecast(&fixture("truncated.json")).unwrap_err();
    assert!(matches!(err, ParseError::Json(_)), "{err:?}");
}

#[test]
fn rejects_empty_body() {
    assert!(matches!(parse_forecast(b""), Err(ParseError::Json(_))));
}

#[test]
fn rejects_missing_daily_section() {
    let err = parse_forecast(&fixture("missing_daily.json")).unwrap_err();
    assert!(matches!(err, ParseError::Json(_)), "{err:?}");
    assert!(err.to_string().contains("daily"), "{err}");
}

#[test]
fn rejects_mismatched_array_lengths() {
    let err = parse_forecast(&fixture("length_mismatch.json")).unwrap_err();
    assert!(
        matches!(
            err,
            ParseError::LengthMismatch {
                field: "hourly.temperature_2m",
                expected: 2,
                actual: 1
            }
        ),
        "{err:?}"
    );
}

#[test]
fn rejects_out_of_range_probability() {
    let err = parse_forecast(&fixture("probability_out_of_range.json")).unwrap_err();
    assert!(
        matches!(
            err,
            ParseError::OutOfRange {
                field: "daily.precipitation_probability_max",
                index: 1
            }
        ),
        "{err:?}"
    );
}

// Invalid variants of the Tokyo fixture

fn assert_rejected(mutate: impl FnOnce(&mut Value), check: impl FnOnce(&ParseError) -> bool) {
    let mut value = tokyo_value();
    mutate(&mut value);
    let err = parse_value(&value).unwrap_err();
    assert!(check(&err), "unexpected error: {err:?}");
}

#[test]
fn rejects_each_missing_field() {
    for (section, field) in [
        ("hourly", "time"),
        ("hourly", "weather_code"),
        ("hourly", "temperature_2m"),
        ("hourly", "precipitation_probability"),
        ("daily", "time"),
        ("daily", "weather_code"),
        ("daily", "temperature_2m_max"),
        ("daily", "temperature_2m_min"),
        ("daily", "precipitation_probability_max"),
    ] {
        assert_rejected(
            |v| {
                v[section].as_object_mut().unwrap().remove(field);
            },
            |e| matches!(e, ParseError::Json(_)) && e.to_string().contains(field),
        );
    }
    for field in [
        "latitude",
        "longitude",
        "utc_offset_seconds",
        "timezone",
        "hourly",
    ] {
        assert_rejected(
            |v| {
                v.as_object_mut().unwrap().remove(field);
            },
            |e| matches!(e, ParseError::Json(_)),
        );
    }
}

#[test]
fn rejects_wrong_value_types() {
    assert_rejected(
        |v| v["daily"]["temperature_2m_max"][0] = json!("hot"),
        |e| matches!(e, ParseError::Json(_)),
    );
    assert_rejected(
        |v| v["hourly"]["precipitation_probability"][0] = json!(12.5),
        |e| matches!(e, ParseError::Json(_)),
    );
}

#[test]
fn rejects_null_values() {
    assert_rejected(
        |v| v["hourly"]["temperature_2m"][3] = Value::Null,
        |e| {
            matches!(
                e,
                ParseError::MissingValue {
                    field: "hourly.temperature_2m",
                    index: 3
                }
            )
        },
    );
    assert_rejected(
        |v| v["daily"]["weather_code"][6] = Value::Null,
        |e| {
            matches!(
                e,
                ParseError::MissingValue {
                    field: "daily.weather_code",
                    index: 6
                }
            )
        },
    );
}

#[test]
fn rejects_mismatched_daily_lengths() {
    assert_rejected(
        |v| {
            v["daily"]["precipitation_probability_max"]
                .as_array_mut()
                .unwrap()
                .push(json!(10));
        },
        |e| {
            matches!(
                e,
                ParseError::LengthMismatch {
                    field: "daily.precipitation_probability_max",
                    expected: 7,
                    actual: 8
                }
            )
        },
    );
}

#[test]
fn rejects_empty_series() {
    for section in ["hourly", "daily"] {
        assert_rejected(
            |v| {
                for (_, values) in v[section].as_object_mut().unwrap() {
                    *values = json!([]);
                }
            },
            |e| matches!(e, ParseError::Empty { series } if *series == section),
        );
    }
}

#[test]
fn rejects_out_of_range_values() {
    let cases: [(&str, &str, Value, &str); 6] = [
        (
            "hourly",
            "temperature_2m",
            json!(60.1),
            "hourly.temperature_2m",
        ),
        (
            "daily",
            "temperature_2m_min",
            json!(-90.1),
            "daily.temperature_2m_min",
        ),
        (
            "hourly",
            "precipitation_probability",
            json!(-1),
            "hourly.precipitation_probability",
        ),
        ("hourly", "weather_code", json!(100), "hourly.weather_code"),
        ("daily", "weather_code", json!(-1), "daily.weather_code"),
        (
            "daily",
            "precipitation_probability_max",
            json!(101),
            "daily.precipitation_probability_max",
        ),
    ];
    for (section, key, bad, expected_field) in cases {
        assert_rejected(
            |v| v[section][key][1] = bad,
            |e| matches!(e, ParseError::OutOfRange { field, index: 1 } if *field == expected_field),
        );
    }
}

#[test]
fn accepts_temperature_range_bounds() {
    let mut value = tokyo_value();
    value["daily"]["temperature_2m_max"][0] = json!(60.0);
    value["daily"]["temperature_2m_min"][0] = json!(-90.0);
    let snapshot = parse_value(&value).unwrap();
    assert_eq!(snapshot.weekly().days()[0].high(), celsius(60.0));
    assert_eq!(snapshot.weekly().days()[0].low(), celsius(-90.0));
}

#[test]
fn rejects_malformed_timestamps() {
    for bad in [
        "2026-12-12 15:00",
        "2026-12-12T15",
        "2026-13-12T15:00",
        "2026-12-12T24:00",
        "２０２６-12-12T15:00",
    ] {
        assert_rejected(
            |v| v["hourly"]["time"][1] = json!(bad),
            |e| {
                matches!(
                    e,
                    ParseError::InvalidTime {
                        field: "hourly.time",
                        index: 1
                    }
                )
            },
        );
    }
    for bad in ["2026-02-30", "2026-12-1", "20261213", "2026-12-13T00:00"] {
        assert_rejected(
            |v| v["daily"]["time"][1] = json!(bad),
            |e| {
                matches!(
                    e,
                    ParseError::InvalidTime {
                        field: "daily.time",
                        index: 1
                    }
                )
            },
        );
    }
}

#[test]
fn rejects_domain_invariant_violations() {
    assert_rejected(
        |v| {
            v["daily"]["temperature_2m_max"][2] = json!(1.0);
            v["daily"]["temperature_2m_min"][2] = json!(2.0);
        },
        |e| matches!(e, ParseError::Model(ModelError::HighBelowLow)),
    );
    assert_rejected(
        |v| v["daily"]["time"][2] = json!("2026-12-13"),
        |e| matches!(e, ParseError::Model(ModelError::DailyNotAscending)),
    );
    assert_rejected(
        |v| v["hourly"]["time"][2] = json!("2026-12-12T14:00"),
        |e| matches!(e, ParseError::Model(ModelError::HourlyNotAscending)),
    );
    assert_rejected(
        |v| v["latitude"] = json!(90.5),
        |e| matches!(e, ParseError::Model(ModelError::InvalidLocation)),
    );
    assert_rejected(
        |v| v["utc_offset_seconds"] = json!(18 * 3600 + 1),
        |e| matches!(e, ParseError::Model(ModelError::InvalidTimezone)),
    );
}

#[test]
fn reports_provider_error_reason() {
    let err = parse_forecast(
        br#"{"error":true,"reason":"Cannot initialize WeatherVariable from invalid String value foo"}"#,
    )
    .unwrap_err();
    assert!(
        matches!(&err, ParseError::Provider(reason) if reason.starts_with("Cannot initialize")),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        "Open-Meteo error: Cannot initialize WeatherVariable from invalid String value foo"
    );
}

#[test]
fn errors_have_readable_messages() {
    let err = parse_forecast(&fixture("length_mismatch.json")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "hourly.temperature_2m has 1 values, expected 2"
    );
    let err = parse_forecast(&fixture("probability_out_of_range.json")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "daily.precipitation_probability_max[1] is out of range"
    );
}
