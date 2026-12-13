//! Host tests for development-only build-time configuration defaults
//! (`config.toml`, ADR 0001).

use weather_stick::config::seed::{self, SeedError, SeedOutcome};
use weather_stick::config::{
    ActiveHours, Brightness, Config, ConfigError, TimezoneName, WifiCredentials,
};
use weather_stick::storage::{KeyValueStore, MemoryStore, Storage, CONFIG_KEY};
use weather_stick::weather::model::Location;

const SECRET: &str = "hunter2-secret";

const VALID: &str = r#"
[wifi]
ssid = "HomeNet"
password = "hunter2-secret"

[location]
latitude = 47.5615
longitude = -52.7126
timezone = "America/St_Johns"

[display]
brightness = 4
active_start_hour = 7
active_end_hour = 23
"#;

fn expected() -> Config {
    Config::new(
        WifiCredentials::new("HomeNet", SECRET).unwrap(),
        Location::new(47.5615, -52.7126).unwrap(),
        TimezoneName::new("America/St_Johns").unwrap(),
        Brightness::new(4).unwrap(),
        ActiveHours::new(7, 23).unwrap(),
    )
}

fn other() -> Config {
    Config::new(
        WifiCredentials::new("Office", "another-secret").unwrap(),
        Location::new(35.68, 139.69).unwrap(),
        TimezoneName::new("Asia/Tokyo").unwrap(),
        Brightness::new(2).unwrap(),
        ActiveHours::new(22, 6).unwrap(),
    )
}

#[test]
fn parses_valid_file() {
    assert_eq!(seed::parse(VALID), Ok(expected()));
}

#[test]
fn example_file_is_valid() {
    let example = include_str!("../config.example.toml");
    assert!(seed::parse(example).is_ok());
}

#[test]
fn accepts_integer_coordinates() {
    let toml = VALID.replace("47.5615", "47").replace("-52.7126", "-52");
    let config = seed::parse(&toml).unwrap();
    assert_eq!(config.location(), Location::new(47.0, -52.0).unwrap());
}

#[test]
fn rejects_malformed_toml() {
    assert_eq!(seed::parse("[wifi"), Err(SeedError::Syntax));
}

#[test]
fn rejects_missing_field() {
    let toml = VALID.replace("brightness = 4\n", "");
    assert_eq!(seed::parse(&toml), Err(SeedError::Syntax));
}

#[test]
fn rejects_unknown_field() {
    let toml = VALID.replace("[display]\n", "[display]\nbrigthness = 4\n");
    assert_eq!(seed::parse(&toml), Err(SeedError::Syntax));
}

#[test]
fn rejects_wrong_type() {
    let toml = VALID.replace("brightness = 4", "brightness = \"4\"");
    assert_eq!(seed::parse(&toml), Err(SeedError::Syntax));
}

#[test]
fn rejects_invalid_values() {
    let cases = [
        (
            VALID.replace("\"hunter2-secret\"", "\"short\""),
            SeedError::Invalid(ConfigError::InvalidPassword),
        ),
        (
            VALID.replace("\"HomeNet\"", "\"\""),
            SeedError::Invalid(ConfigError::InvalidSsid),
        ),
        (VALID.replace("47.5615", "91.0"), SeedError::InvalidLocation),
        (
            VALID.replace("America/St_Johns", "not a zone"),
            SeedError::Invalid(ConfigError::InvalidTimezone),
        ),
        (
            VALID.replace("brightness = 4", "brightness = 9"),
            SeedError::Invalid(ConfigError::InvalidBrightness),
        ),
        (
            VALID.replace("active_end_hour = 23", "active_end_hour = 24"),
            SeedError::Invalid(ConfigError::InvalidActiveHours),
        ),
        // Out of u8 range is a type error, not a silently truncated value.
        (
            VALID.replace("brightness = 4", "brightness = 260"),
            SeedError::Syntax,
        ),
    ];
    for (toml, error) in cases {
        assert_eq!(seed::parse(&toml), Err(error));
    }
}

#[test]
fn errors_never_contain_secret() {
    let inputs = [
        VALID.replace("password = \"hunter2-secret\"", "password = hunter2-secret"),
        VALID.replace("brightness = 4", "brightness = \"hunter2-secret\""),
        VALID.replace("\"hunter2-secret\"", "\"hunter2-secret\u{7}\""),
        format!("{VALID}\nextra = \"{SECRET}\""),
    ];
    for toml in inputs {
        let error = seed::parse(&toml).unwrap_err();
        assert!(!format!("{error}").contains("hunter2"), "{error}");
        assert!(!format!("{error:?}").contains("hunter2"), "{error:?}");
    }
}

#[test]
fn seeds_empty_storage() {
    let mut storage = Storage::new(MemoryStore::default());
    let outcome = seed::seed_storage(&mut storage, Some(VALID)).unwrap();
    assert_eq!(outcome, SeedOutcome::Seeded);
    assert_eq!(storage.load_config().unwrap(), Some(expected()));
}

#[test]
fn without_seed_storage_stays_unconfigured() {
    let mut storage = Storage::new(MemoryStore::default());
    let outcome = seed::seed_storage(&mut storage, None).unwrap();
    assert_eq!(outcome, SeedOutcome::NotProvided);
    assert_eq!(storage.load_config().unwrap(), None);
}

#[test]
fn never_overwrites_stored_config() {
    let mut storage = Storage::new(MemoryStore::default());
    storage.save_config(&other()).unwrap();
    let outcome = seed::seed_storage(&mut storage, Some(VALID)).unwrap();
    assert_eq!(outcome, SeedOutcome::AlreadyConfigured);
    assert_eq!(storage.load_config().unwrap(), Some(other()));
}

#[test]
fn never_overwrites_unreadable_stored_config() {
    // E.g. saved by a newer firmware with another format version.
    let mut store = MemoryStore::default();
    store
        .set(CONFIG_KEY, br#"{"version": 999, "data": {}}"#)
        .unwrap();
    let mut storage = Storage::new(store);
    let outcome = seed::seed_storage(&mut storage, Some(VALID)).unwrap();
    assert_eq!(outcome, SeedOutcome::AlreadyConfigured);
    assert_eq!(storage.store().writes(), 1);
    assert_eq!(storage.load_config().unwrap(), None);
}

#[test]
fn stored_config_wins_even_if_seed_is_invalid() {
    let mut storage = Storage::new(MemoryStore::default());
    storage.save_config(&other()).unwrap();
    let outcome = seed::seed_storage(&mut storage, Some("[wifi")).unwrap();
    assert_eq!(outcome, SeedOutcome::AlreadyConfigured);
}

#[test]
fn invalid_seed_leaves_storage_unconfigured() {
    let mut storage = Storage::new(MemoryStore::default());
    let outcome = seed::seed_storage(&mut storage, Some("[wifi")).unwrap();
    assert_eq!(outcome, SeedOutcome::Rejected(SeedError::Syntax));
    assert_eq!(storage.load_config().unwrap(), None);
    assert_eq!(storage.store().writes(), 0);
}

#[test]
fn seeding_twice_writes_once() {
    let mut storage = Storage::new(MemoryStore::default());
    seed::seed_storage(&mut storage, Some(VALID)).unwrap();
    let outcome = seed::seed_storage(&mut storage, Some(VALID)).unwrap();
    assert_eq!(outcome, SeedOutcome::AlreadyConfigured);
    assert_eq!(storage.store().writes(), 1);
}

#[test]
fn error_messages_are_descriptive() {
    assert!(SeedError::Syntax.to_string().contains("config.toml"));
    assert!(SeedError::InvalidLocation.to_string().contains("latitude"));
    assert!(SeedError::Invalid(ConfigError::InvalidBrightness)
        .to_string()
        .contains("brightness"));
}
