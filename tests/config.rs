//! Host tests for the device configuration model and its validation.

use weather_stick::config::{
    ActiveHours, Brightness, Config, ConfigError, TimezoneName, WifiCredentials,
};
use weather_stick::weather::model::Location;

const PASSWORD: &str = "hunter2-secret";

fn config() -> Config {
    Config::new(
        WifiCredentials::new("HomeNet", PASSWORD).unwrap(),
        Location::new(35.68, 139.69).unwrap(),
        TimezoneName::new("Asia/Tokyo").unwrap(),
        Brightness::new(3).unwrap(),
        ActiveHours::new(7, 23).unwrap(),
    )
}

#[test]
fn with_brightness_replaces_only_the_brightness() {
    let original = config();
    let updated = original
        .clone()
        .with_brightness(Brightness::new(5).unwrap());
    assert_eq!(updated.brightness().level(), 5);
    assert_eq!(
        updated.clone().with_brightness(original.brightness()),
        original
    );
}

#[test]
fn accessors_return_validated_values() {
    let config = config();
    assert_eq!(config.wifi().ssid(), "HomeNet");
    assert_eq!(config.wifi().password(), PASSWORD);
    assert_eq!(config.location().latitude(), 35.68);
    assert_eq!(config.location().longitude(), 139.69);
    assert_eq!(config.timezone().as_str(), "Asia/Tokyo");
    assert_eq!(config.brightness().level(), 3);
    assert_eq!(config.active_hours().start_hour(), 7);
    assert_eq!(config.active_hours().end_hour(), 23);
}

#[test]
fn ssid_must_be_1_to_32_bytes() {
    assert_eq!(
        WifiCredentials::new("", PASSWORD).unwrap_err(),
        ConfigError::InvalidSsid
    );
    assert!(WifiCredentials::new(&"s".repeat(32), PASSWORD).is_ok());
    assert_eq!(
        WifiCredentials::new(&"s".repeat(33), PASSWORD).unwrap_err(),
        ConfigError::InvalidSsid
    );
}

#[test]
fn password_may_be_empty_for_open_networks() {
    let wifi = WifiCredentials::new("Cafe", "").unwrap();
    assert_eq!(wifi.password(), "");
}

#[test]
fn passphrase_must_be_8_to_63_printable_ascii() {
    assert!(WifiCredentials::new("Net", "12345678").is_ok());
    assert!(WifiCredentials::new("Net", &"p".repeat(63)).is_ok());
    assert!(WifiCredentials::new("Net", "with space ~!").is_ok());
    for bad in ["1234567", "pass\u{7f}word", "pässwörd", "tab\there!"] {
        assert_eq!(
            WifiCredentials::new("Net", bad).unwrap_err(),
            ConfigError::InvalidPassword,
            "{bad:?}"
        );
    }
}

#[test]
fn password_of_64_characters_must_be_a_hex_key() {
    assert!(WifiCredentials::new("Net", &"aF09".repeat(16)).is_ok());
    assert_eq!(
        WifiCredentials::new("Net", &"g".repeat(64)).unwrap_err(),
        ConfigError::InvalidPassword
    );
    assert_eq!(
        WifiCredentials::new("Net", &"a".repeat(65)).unwrap_err(),
        ConfigError::InvalidPassword
    );
}

#[test]
fn timezone_accepts_iana_names() {
    for name in [
        "UTC",
        "Asia/Tokyo",
        "America/St_Johns",
        "America/Argentina/Buenos_Aires",
        "Etc/GMT+9",
        "Etc/GMT-14",
        "America/Port-au-Prince",
    ] {
        assert_eq!(TimezoneName::new(name).unwrap().as_str(), name);
    }
}

#[test]
fn timezone_rejects_malformed_names() {
    let too_long = format!("Area/{}", "x".repeat(60));
    for name in [
        "",
        " ",
        "Asia/ Tokyo",
        "/Asia",
        "Asia/",
        "Asia//Tokyo",
        "../etc",
        "Asia/Tokyo&x=1",
        "Asia/東京",
        too_long.as_str(),
    ] {
        assert_eq!(
            TimezoneName::new(name).unwrap_err(),
            ConfigError::InvalidTimezone,
            "{name:?}"
        );
    }
}

#[test]
fn brightness_levels_are_bounded() {
    assert_eq!(
        Brightness::new(0).unwrap_err(),
        ConfigError::InvalidBrightness
    );
    assert_eq!(Brightness::new(Brightness::MIN).unwrap().level(), 1);
    assert_eq!(Brightness::new(Brightness::MAX).unwrap().level(), 5);
    assert_eq!(
        Brightness::new(Brightness::MAX + 1).unwrap_err(),
        ConfigError::InvalidBrightness
    );
}

#[test]
fn active_hours_must_be_valid_hours() {
    assert!(ActiveHours::new(0, 23).is_ok());
    assert!(ActiveHours::new(22, 6).is_ok());
    assert!(ActiveHours::new(8, 8).is_ok());
    assert_eq!(
        ActiveHours::new(24, 6).unwrap_err(),
        ConfigError::InvalidActiveHours
    );
    assert_eq!(
        ActiveHours::new(6, 24).unwrap_err(),
        ConfigError::InvalidActiveHours
    );
}

#[test]
fn location_uses_the_domain_validation() {
    assert!(Location::new(91.0, 0.0).is_err());
    assert!(Location::new(f64::NAN, 0.0).is_err());
}

#[test]
fn debug_output_redacts_the_password() {
    let config = config();
    let debug = format!("{config:?}");
    assert!(!debug.contains(PASSWORD), "{debug}");
    assert!(debug.contains("HomeNet"), "{debug}");
    assert!(debug.contains("redacted"), "{debug}");

    let pretty = format!("{:#?}", config.wifi());
    assert!(!pretty.contains(PASSWORD), "{pretty}");
}

#[test]
fn validation_errors_do_not_echo_the_password() {
    let secret = "short";
    let error = WifiCredentials::new("Net", secret).unwrap_err();
    assert!(!format!("{error}").contains(secret));
    assert!(!format!("{error:?}").contains(secret));
}
