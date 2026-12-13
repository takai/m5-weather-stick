//! Host tests for persisting configuration and the cached forecast.

use weather_stick::config::{ActiveHours, Brightness, Config, TimezoneName, WifiCredentials};
use weather_stick::storage::{
    KeyValueStore, MemoryStore, Storage, CONFIG_KEY, FORECAST_KEY, FORMAT_VERSION,
    SETUP_REQUEST_KEY,
};
use weather_stick::weather::freshness::{RetrievedForecast, Timestamp};
use weather_stick::weather::model::{
    Celsius, DailyForecast, Date, ForecastSnapshot, HourlyForecast, LocalDateTime, Location,
    Probability, Timezone, WeatherCondition, WeeklyForecast,
};

/// 2026-12-12T00:00:00Z.
const DEC_12_UTC: i64 = 1_797_033_600;

fn config(brightness: u8) -> Config {
    Config::new(
        WifiCredentials::new("HomeNet", "hunter2-secret").unwrap(),
        Location::new(35.68, 139.69).unwrap(),
        TimezoneName::new("Asia/Tokyo").unwrap(),
        Brightness::new(brightness).unwrap(),
        ActiveHours::new(22, 6).unwrap(),
    )
}

fn date(day: u8) -> Date {
    Date::new(2026, 12, day).unwrap()
}

fn forecast(retrieved_at: i64) -> RetrievedForecast {
    let hourly = (0..24)
        .map(|hour| {
            HourlyForecast::new(
                LocalDateTime::new(date(12), hour, 0).unwrap(),
                WeatherCondition::ALL[usize::from(hour) % WeatherCondition::ALL.len()],
                Celsius::new(f32::from(hour) * 0.7 - 3.3).unwrap(),
                Probability::new(hour * 4).unwrap(),
            )
        })
        .collect();
    let days = (12..19)
        .map(|day| {
            DailyForecast::new(
                date(day),
                WeatherCondition::ALL[usize::from(day) % WeatherCondition::ALL.len()],
                Celsius::new(12.3).unwrap(),
                Celsius::new(-1.5).unwrap(),
                Probability::new(day * 5).unwrap(),
            )
            .unwrap()
        })
        .collect();
    let snapshot = ForecastSnapshot::new(
        Location::new(35.68, 139.69).unwrap(),
        Timezone::new("Asia/Tokyo", 9 * 3600).unwrap(),
        hourly,
        WeeklyForecast::new(days).unwrap(),
    )
    .unwrap();
    RetrievedForecast::new(
        snapshot,
        Timestamp::from_unix_seconds(retrieved_at).unwrap(),
    )
}

fn storage() -> Storage<MemoryStore> {
    Storage::new(MemoryStore::default())
}

#[test]
fn empty_storage_has_no_values() {
    let mut storage = storage();
    assert_eq!(storage.load_config().unwrap(), None);
    assert_eq!(storage.load_forecast().unwrap(), None);
}

#[test]
fn config_round_trips() {
    let mut storage = storage();
    assert!(storage.save_config(&config(3)).unwrap());
    assert_eq!(storage.load_config().unwrap(), Some(config(3)));
}

#[test]
fn forecast_round_trips_with_retrieval_time() {
    let mut storage = storage();
    let forecast = forecast(DEC_12_UTC);
    assert!(storage.save_forecast(&forecast).unwrap());

    let loaded = storage.load_forecast().unwrap().unwrap();
    assert_eq!(loaded, forecast);
    assert_eq!(loaded.retrieved_at().unix_seconds(), DEC_12_UTC);
    assert_eq!(loaded.valid_until(), forecast.valid_until());
}

#[test]
fn values_survive_a_new_storage_instance() {
    let mut first = storage();
    first.save_config(&config(2)).unwrap();
    first.save_forecast(&forecast(DEC_12_UTC)).unwrap();

    let mut second = Storage::new(first.into_inner());
    assert_eq!(second.load_config().unwrap(), Some(config(2)));
    assert_eq!(second.load_forecast().unwrap(), Some(forecast(DEC_12_UTC)));
}

#[test]
fn unchanged_values_are_not_rewritten() {
    let mut storage = storage();
    assert!(storage.save_config(&config(3)).unwrap());
    assert!(storage.save_forecast(&forecast(DEC_12_UTC)).unwrap());
    assert_eq!(storage.store().writes(), 2);

    assert!(!storage.save_config(&config(3)).unwrap());
    assert!(!storage.save_forecast(&forecast(DEC_12_UTC)).unwrap());
    assert_eq!(storage.store().writes(), 2);
}

#[test]
fn changed_values_are_rewritten() {
    let mut storage = storage();
    storage.save_config(&config(3)).unwrap();
    storage.save_forecast(&forecast(DEC_12_UTC)).unwrap();

    assert!(storage.save_config(&config(4)).unwrap());
    assert!(storage.save_forecast(&forecast(DEC_12_UTC + 3600)).unwrap());
    assert_eq!(storage.store().writes(), 4);
    assert_eq!(storage.load_config().unwrap(), Some(config(4)));
    assert_eq!(
        storage.load_forecast().unwrap(),
        Some(forecast(DEC_12_UTC + 3600))
    );
}

#[test]
fn corrupt_data_is_ignored() {
    let corrupt: [&[u8]; 6] = [
        b"",
        b"\xff\xfe\x00garbage",
        b"{\"version\":1,\"data\":{\"wifi\"",
        b"{\"data\":{}}",
        b"{\"version\":1,\"data\":{}}",
        b"[1,2,3]",
    ];
    for bytes in corrupt {
        let mut store = MemoryStore::default();
        store.set(CONFIG_KEY, bytes).unwrap();
        store.set(FORECAST_KEY, bytes).unwrap();
        let mut storage = Storage::new(store);
        assert_eq!(storage.load_config().unwrap(), None, "{bytes:?}");
        assert_eq!(storage.load_forecast().unwrap(), None, "{bytes:?}");
    }
}

/// Re-encodes a stored value after editing its JSON.
fn tamper(
    storage: Storage<MemoryStore>,
    key: &str,
    edit: impl FnOnce(&mut serde_json::Value),
) -> Storage<MemoryStore> {
    let mut store = storage.into_inner();
    let mut value: serde_json::Value =
        serde_json::from_slice(&store.get(key).unwrap().unwrap()).unwrap();
    edit(&mut value);
    store
        .set(key, &serde_json::to_vec(&value).unwrap())
        .unwrap();
    Storage::new(store)
}

#[test]
fn other_format_versions_are_ignored() {
    for version in [0, FORMAT_VERSION + 1] {
        let mut storage = storage();
        storage.save_config(&config(3)).unwrap();
        storage.save_forecast(&forecast(DEC_12_UTC)).unwrap();
        let storage = tamper(storage, CONFIG_KEY, |v| v["version"] = version.into());
        let mut storage = tamper(storage, FORECAST_KEY, |v| v["version"] = version.into());

        assert_eq!(storage.load_config().unwrap(), None);
        assert_eq!(storage.load_forecast().unwrap(), None);
    }
}

#[test]
fn values_violating_invariants_are_ignored() {
    let mut storage = storage();
    storage.save_config(&config(3)).unwrap();
    storage.save_forecast(&forecast(DEC_12_UTC)).unwrap();
    let storage = tamper(storage, CONFIG_KEY, |v| v["data"]["brightness"] = 99.into());
    let mut storage = tamper(storage, FORECAST_KEY, |v| {
        v["data"]["retrieved_at"] = (-1).into()
    });
    assert_eq!(storage.load_config().unwrap(), None);
    assert_eq!(storage.load_forecast().unwrap(), None);

    let mut storage = Storage::new(MemoryStore::default());
    storage.save_forecast(&forecast(DEC_12_UTC)).unwrap();
    let mut storage = tamper(storage, FORECAST_KEY, |v| {
        v["data"]["daily"][0]["probability"] = 101.into()
    });
    assert_eq!(storage.load_forecast().unwrap(), None);
}

#[test]
fn corrupt_value_is_replaced_on_next_save() {
    let mut store = MemoryStore::default();
    store.set(CONFIG_KEY, b"garbage").unwrap();
    let mut storage = Storage::new(store);
    assert!(storage.save_config(&config(3)).unwrap());
    assert_eq!(storage.load_config().unwrap(), Some(config(3)));
}

#[test]
fn storage_debug_does_not_expose_the_password() {
    let mut storage = storage();
    storage.save_config(&config(3)).unwrap();
    let debug = format!("{storage:?}");
    let password_bytes = format!("{:?}", b"hunter2-secret");
    assert!(!debug.contains("hunter2-secret"), "{debug}");
    assert!(
        !debug.contains(password_bytes.trim_matches(['[', ']'])),
        "{debug}"
    );
}

struct FailingStore;

impl KeyValueStore for FailingStore {
    fn get(&mut self, _key: &str) -> anyhow::Result<Option<Vec<u8>>> {
        anyhow::bail!("read failed")
    }

    fn set(&mut self, _key: &str, _value: &[u8]) -> anyhow::Result<()> {
        anyhow::bail!("write failed")
    }
}

#[test]
fn backend_errors_are_propagated() {
    let mut storage = Storage::new(FailingStore);
    assert!(storage.load_config().is_err());
    assert!(storage.load_forecast().is_err());
    assert!(storage.save_config(&config(3)).is_err());
    assert!(storage.save_forecast(&forecast(DEC_12_UTC)).is_err());
    assert!(storage.request_setup().is_err());
    assert!(storage.take_setup_request().is_err());
}

#[test]
fn no_setup_request_by_default() {
    let mut storage = storage();
    assert!(!storage.take_setup_request().unwrap());
    assert_eq!(storage.store().writes(), 0);
}

#[test]
fn setup_request_is_taken_once() {
    let mut storage = storage();
    storage.request_setup().unwrap();
    let mut storage = Storage::new(storage.into_inner());
    assert!(storage.take_setup_request().unwrap());
    assert!(!storage.take_setup_request().unwrap());
}

#[test]
fn taking_without_a_request_does_not_write() {
    let mut storage = storage();
    storage.request_setup().unwrap();
    storage.take_setup_request().unwrap();
    let writes = storage.store().writes();
    storage.take_setup_request().unwrap();
    assert_eq!(storage.store().writes(), writes);
}

#[test]
fn unknown_setup_request_value_is_not_a_request() {
    let mut store = MemoryStore::default();
    store.set(SETUP_REQUEST_KEY, b"garbage").unwrap();
    let mut storage = Storage::new(store);
    assert!(!storage.take_setup_request().unwrap());
}

#[test]
fn setup_request_key_fits_nvs() {
    assert!(SETUP_REQUEST_KEY.len() <= 15);
}
