//! Storage: persists configuration and the last valid forecast.
//!
//! [`Storage`] encodes values, versions them, and skips unchanged writes on
//! top of any [`KeyValueStore`], so this logic is platform-independent and
//! tested on the host with [`MemoryStore`]. The ESP-IDF NVS backend lives in
//! [`nvs`] and compiles only for the device.
//!
//! Values are stored as JSON envelopes `{"version": N, "data": ...}`. Data
//! that cannot be decoded, has another format version, or violates a domain
//! invariant is treated as absent instead of failing.

mod codec;
mod memory;
#[cfg(target_os = "espidf")]
pub mod nvs;

pub use memory::MemoryStore;

use crate::config::Config;
use crate::weather::freshness::RetrievedForecast;

/// Key of the stored configuration. NVS keys are at most 15 bytes.
pub const CONFIG_KEY: &str = "config";
/// Key of the cached forecast.
pub const FORECAST_KEY: &str = "forecast";
/// Current format version. Bump it whenever the encoding changes
/// incompatibly; values with any other version are discarded.
pub const FORMAT_VERSION: u32 = 1;

/// Byte-blob storage backend.
pub trait KeyValueStore {
    /// Returns `None` if the key has never been written.
    fn get(&mut self, key: &str) -> anyhow::Result<Option<Vec<u8>>>;

    fn set(&mut self, key: &str, value: &[u8]) -> anyhow::Result<()>;
}

/// Typed access to the configuration and the cached forecast.
#[derive(Debug)]
pub struct Storage<S> {
    store: S,
}

impl<S: KeyValueStore> Storage<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn into_inner(self) -> S {
        self.store
    }

    /// Stored configuration, or `None` if absent, corrupt, or in another
    /// format version. Errors only on backend failures.
    pub fn load_config(&mut self) -> anyhow::Result<Option<Config>> {
        Ok(self
            .store
            .get(CONFIG_KEY)?
            .and_then(|bytes| codec::decode_config(&bytes)))
    }

    /// Whether any configuration entry exists, even one that
    /// [`load_config`](Self::load_config) cannot read (e.g. written by a
    /// newer format version). Errors only on backend failures.
    pub fn has_config_entry(&mut self) -> anyhow::Result<bool> {
        Ok(self.store.get(CONFIG_KEY)?.is_some())
    }

    /// Writes the configuration unless it is already stored. Returns whether
    /// it was written.
    pub fn save_config(&mut self, config: &Config) -> anyhow::Result<bool> {
        self.write_if_changed(CONFIG_KEY, &codec::encode_config(config)?)
    }

    /// Cached forecast with its retrieval time, or `None` if absent, corrupt,
    /// or in another format version. Errors only on backend failures.
    pub fn load_forecast(&mut self) -> anyhow::Result<Option<RetrievedForecast>> {
        Ok(self
            .store
            .get(FORECAST_KEY)?
            .and_then(|bytes| codec::decode_forecast(&bytes)))
    }

    /// Writes the forecast unless it is already stored. Returns whether it
    /// was written.
    pub fn save_forecast(&mut self, forecast: &RetrievedForecast) -> anyhow::Result<bool> {
        self.write_if_changed(FORECAST_KEY, &codec::encode_forecast(forecast)?)
    }

    /// Avoids flash wear by comparing with the stored bytes first.
    fn write_if_changed(&mut self, key: &str, bytes: &[u8]) -> anyhow::Result<bool> {
        if self.store.get(key)?.as_deref() == Some(bytes) {
            return Ok(false);
        }
        self.store.set(key, bytes)?;
        Ok(true)
    }
}
