//! Host tests for the setup web page: form parsing, validation, password
//! retention, HTML rendering, and saving.

use weather_stick::config::{ActiveHours, Brightness, Config, TimezoneName, WifiCredentials};
use weather_stick::setup::form::{validate, Field, FormInput, MAX_BODY_BYTES};
use weather_stick::setup::page::{self, PostReply};
use weather_stick::storage::{MemoryStore, Storage};
use weather_stick::weather::model::Location;

const STORED_PASSWORD: &str = "stored-secret-pw";

fn stored_config() -> Config {
    Config::new(
        WifiCredentials::new("HomeNet", STORED_PASSWORD).unwrap(),
        Location::new(35.68, 139.69).unwrap(),
        TimezoneName::new("Asia/Tokyo").unwrap(),
        Brightness::new(3).unwrap(),
        ActiveHours::new(7, 23).unwrap(),
    )
}

fn storage_with(config: Option<&Config>) -> Storage<MemoryStore> {
    let mut storage = Storage::new(MemoryStore::default());
    if let Some(config) = config {
        storage.save_config(config).unwrap();
    }
    storage
}

const VALID_BODY: &str = "ssid=Cafe+WiFi&password=new-password&latitude=47.5615\
    &longitude=-52.7126&timezone=America%2FSt_Johns&brightness=5\
    &active_start_hour=6&active_end_hour=22";

fn valid_input() -> FormInput {
    FormInput::parse(VALID_BODY.as_bytes())
}

// --- Parsing ---

#[test]
fn parses_all_fields_from_urlencoded_body() {
    let input = valid_input();
    assert_eq!(input.ssid, "Cafe WiFi");
    assert_eq!(input.password, "new-password");
    assert_eq!(input.latitude, "47.5615");
    assert_eq!(input.longitude, "-52.7126");
    assert_eq!(input.timezone, "America/St_Johns");
    assert_eq!(input.brightness, "5");
    assert_eq!(input.active_start_hour, "6");
    assert_eq!(input.active_end_hour, "22");
}

#[test]
fn decodes_percent_escapes_including_utf8_and_reserved_characters() {
    let input = FormInput::parse(b"ssid=Caf%C3%A9+%26+Bar&password=p%2Bw%3Dd%25%20x%21");
    assert_eq!(input.ssid, "Café & Bar");
    assert_eq!(input.password, "p+w=d% x!");
}

#[test]
fn keeps_malformed_percent_escapes_literally() {
    let input = FormInput::parse(b"ssid=100%&password=%zz%4");
    assert_eq!(input.ssid, "100%");
    assert_eq!(input.password, "%zz%4");
}

#[test]
fn missing_and_unknown_fields_are_ignored_and_left_empty() {
    let input = FormInput::parse(b"ssid=Net&unknown=1&&=x&latitude");
    assert_eq!(input.ssid, "Net");
    assert_eq!(input.latitude, "");
    assert_eq!(input.timezone, "");
}

#[test]
fn first_occurrence_of_a_repeated_field_wins() {
    let input = FormInput::parse(b"ssid=First&ssid=Second");
    assert_eq!(input.ssid, "First");
}

#[test]
fn trims_whitespace_except_in_ssid_and_password() {
    let input = FormInput::parse(b"ssid=+Net+&password=+pass+word+&latitude=+1.5+&timezone=+UTC+");
    assert_eq!(input.ssid, " Net ");
    assert_eq!(input.password, " pass word ");
    assert_eq!(input.latitude, "1.5");
    assert_eq!(input.timezone, "UTC");
}

#[test]
fn input_debug_redacts_password() {
    let debug = format!("{:?}", valid_input());
    assert!(!debug.contains("new-password"), "{debug}");
    assert!(debug.contains("<redacted>"), "{debug}");
}

#[test]
fn prefills_from_stored_config_without_password() {
    let input = FormInput::from_config(Some(&stored_config()));
    assert_eq!(input.ssid, "HomeNet");
    assert_eq!(input.password, "");
    assert_eq!(input.latitude, "35.68");
    assert_eq!(input.longitude, "139.69");
    assert_eq!(input.timezone, "Asia/Tokyo");
    assert_eq!(input.brightness, "3");
    assert_eq!(input.active_start_hour, "7");
    assert_eq!(input.active_end_hour, "23");
}

#[test]
fn prefills_defaults_without_stored_config() {
    let input = FormInput::from_config(None);
    assert_eq!(input.ssid, "");
    assert_eq!(input.password, "");
    assert_eq!(input.latitude, "");
    assert_eq!(input.timezone, "");
    assert_eq!(input.brightness, "3");
    assert_eq!(input.active_start_hour, "0");
    assert_eq!(input.active_end_hour, "0");
}

// --- Validation ---

#[test]
fn valid_input_produces_config() {
    let config = validate(&valid_input(), None).unwrap();
    assert_eq!(config.wifi().ssid(), "Cafe WiFi");
    assert_eq!(config.wifi().password(), "new-password");
    assert_eq!(config.location(), Location::new(47.5615, -52.7126).unwrap());
    assert_eq!(config.timezone().as_str(), "America/St_Johns");
    assert_eq!(config.brightness().level(), 5);
    assert_eq!(config.active_hours(), ActiveHours::new(6, 22).unwrap());
}

#[test]
fn reports_an_error_for_every_invalid_field() {
    let input = FormInput::parse(
        b"ssid=&password=short&latitude=91&longitude=abc&timezone=Not+A+Zone\
          &brightness=9&active_start_hour=24&active_end_hour=-1",
    );
    let errors = validate(&input, None).unwrap_err();
    for field in [
        Field::Ssid,
        Field::Password,
        Field::Latitude,
        Field::Longitude,
        Field::Timezone,
        Field::Brightness,
        Field::ActiveStartHour,
        Field::ActiveEndHour,
    ] {
        assert!(errors.get(field).is_some(), "no error for {field:?}");
    }
}

#[test]
fn reports_only_the_invalid_field() {
    let mut input = valid_input();
    input.longitude = "180.5".into();
    let errors = validate(&input, None).unwrap_err();
    assert_eq!(errors.fields().collect::<Vec<_>>(), vec![Field::Longitude]);
}

#[test]
fn rejects_empty_and_non_finite_coordinates() {
    for value in ["", "NaN", "inf", "-infinity", "1e999"] {
        let mut input = valid_input();
        input.latitude = value.into();
        let errors = validate(&input, None).unwrap_err();
        assert!(errors.get(Field::Latitude).is_some(), "accepted {value:?}");
    }
}

#[test]
fn accepts_coordinate_bounds() {
    let mut input = valid_input();
    input.latitude = "-90".into();
    input.longitude = "180".into();
    assert!(validate(&input, None).is_ok());
}

#[test]
fn rejects_non_integer_brightness_and_hours() {
    for (field, value) in [
        (Field::Brightness, "2.5"),
        (Field::Brightness, ""),
        (Field::ActiveStartHour, "seven"),
        (Field::ActiveEndHour, "256"),
    ] {
        let mut input = valid_input();
        match field {
            Field::Brightness => input.brightness = value.into(),
            Field::ActiveStartHour => input.active_start_hour = value.into(),
            _ => input.active_end_hour = value.into(),
        }
        let errors = validate(&input, None).unwrap_err();
        assert!(
            errors.get(field).is_some(),
            "accepted {field:?} = {value:?}"
        );
    }
}

#[test]
fn error_messages_never_contain_the_rejected_password() {
    let mut input = valid_input();
    input.password = "bad\u{7f}-secret".into();
    let errors = validate(&input, None).unwrap_err();
    let message = errors.get(Field::Password).unwrap();
    assert!(!message.contains("secret"), "{message}");
}

// --- Password retention ---

#[test]
fn empty_password_keeps_stored_password_for_the_same_ssid() {
    let stored = stored_config();
    let mut input = FormInput::from_config(Some(&stored));
    input.brightness = "1".into();
    let config = validate(&input, Some(&stored)).unwrap();
    assert_eq!(config.wifi().ssid(), "HomeNet");
    assert_eq!(config.wifi().password(), STORED_PASSWORD);
    assert_eq!(config.brightness().level(), 1);
}

#[test]
fn non_empty_password_replaces_stored_password() {
    let stored = stored_config();
    let mut input = FormInput::from_config(Some(&stored));
    input.password = "another-password".into();
    let config = validate(&input, Some(&stored)).unwrap();
    assert_eq!(config.wifi().password(), "another-password");
}

#[test]
fn empty_password_for_a_different_ssid_means_open_network() {
    let stored = stored_config();
    let mut input = FormInput::from_config(Some(&stored));
    input.ssid = "OpenCafe".into();
    let config = validate(&input, Some(&stored)).unwrap();
    assert_eq!(config.wifi().ssid(), "OpenCafe");
    assert_eq!(config.wifi().password(), "");
}

#[test]
fn empty_password_without_stored_config_means_open_network() {
    let mut input = valid_input();
    input.password = String::new();
    let config = validate(&input, None).unwrap();
    assert_eq!(config.wifi().password(), "");
}

// --- Rendering ---

#[test]
fn get_page_shows_stored_settings_but_never_the_stored_password() {
    let mut storage = storage_with(Some(&stored_config()));
    let html = page::get(&mut storage).unwrap();
    assert!(html.contains("HomeNet"), "stored SSID not shown");
    assert!(html.contains("Asia/Tokyo"));
    assert!(html.contains("35.68"));
    assert!(!html.contains(STORED_PASSWORD), "stored password leaked");
    assert!(html.contains(r#"type="password""#));
}

#[test]
fn get_page_without_stored_config_renders_empty_form() {
    let mut storage = storage_with(None);
    let html = page::get(&mut storage).unwrap();
    assert!(html.contains(r#"<form method="post" action="/""#), "{html}");
    for field in [
        "ssid",
        "password",
        "latitude",
        "longitude",
        "timezone",
        "brightness",
        "active_start_hour",
        "active_end_hour",
    ] {
        assert!(
            html.contains(&format!(r#"name="{field}""#)),
            "missing {field}"
        );
    }
}

#[test]
fn rendered_values_are_html_escaped() {
    let mut storage = storage_with(None);
    let reply = page::post(
        &mut storage,
        b"ssid=%22%3E%3Cscript%3Ealert(1)%3C%2Fscript%3E&timezone=%3Cb%3E",
    )
    .unwrap();
    let html = reply.html();
    assert!(!html.contains("<script>"), "{html}");
    assert!(!html.contains("<b>"), "{html}");
    assert!(html.contains("&quot;&gt;&lt;script&gt;"), "{html}");
}

// --- Submitting ---

#[test]
fn valid_post_saves_config_and_reports_saved() {
    let mut storage = storage_with(None);
    let reply = page::post(&mut storage, VALID_BODY.as_bytes()).unwrap();
    assert!(matches!(reply, PostReply::Saved(_)));
    assert_eq!(reply.status(), 200);
    let saved = storage.load_config().unwrap().unwrap();
    assert_eq!(saved, validate(&valid_input(), None).unwrap());
}

#[test]
fn post_with_empty_password_retains_stored_password() {
    let stored = stored_config();
    let mut storage = storage_with(Some(&stored));
    let body = "ssid=HomeNet&password=&latitude=1&longitude=2&timezone=UTC\
                &brightness=4&active_start_hour=0&active_end_hour=0";
    let reply = page::post(&mut storage, body.as_bytes()).unwrap();
    assert!(matches!(reply, PostReply::Saved(_)));
    assert!(!reply.html().contains(STORED_PASSWORD));
    let saved = storage.load_config().unwrap().unwrap();
    assert_eq!(saved.wifi().password(), STORED_PASSWORD);
    assert_eq!(saved.brightness().level(), 4);
}

#[test]
fn invalid_post_shows_inline_errors_and_keeps_stored_config() {
    let stored = stored_config();
    let mut storage = storage_with(Some(&stored));
    let body = "ssid=HomeNet&password=typed-password&latitude=100&longitude=2\
                &timezone=UTC&brightness=4&active_start_hour=0&active_end_hour=0";
    let reply = page::post(&mut storage, body.as_bytes()).unwrap();
    assert!(matches!(reply, PostReply::Invalid(_)));
    assert_eq!(reply.status(), 400);
    let html = reply.html();
    assert!(html.contains("latitude must be"), "{html}");
    // Submitted values are kept, except passwords, which are never echoed.
    assert!(html.contains(r#"value="100""#), "{html}");
    assert!(!html.contains("typed-password"), "{html}");
    assert!(!html.contains(STORED_PASSWORD), "{html}");
    assert_eq!(storage.load_config().unwrap(), Some(stored));
}

#[test]
fn oversized_post_is_rejected_without_saving() {
    let mut storage = storage_with(None);
    let mut body = VALID_BODY.as_bytes().to_vec();
    body.resize(MAX_BODY_BYTES + 1, b'x');
    let reply = page::post(&mut storage, &body).unwrap();
    assert!(matches!(reply, PostReply::TooLarge(_)));
    assert_eq!(reply.status(), 413);
    assert_eq!(storage.load_config().unwrap(), None);
}

#[test]
fn saved_page_announces_restart() {
    let mut storage = storage_with(None);
    let reply = page::post(&mut storage, VALID_BODY.as_bytes()).unwrap();
    assert!(reply.html().contains("restart"), "{}", reply.html());
}
