//! Weather Stick firmware library.
//!
//! Platform-independent modules (`app`, `config`, `weather`, `display`,
//! `storage`) compile on every target so they can be tested on the host.
//! Modules that talk to ESP-IDF (`board`, `network`, `storage::nvs`) are
//! compiled only for `target_os = "espidf"`.

pub mod app;
pub mod config;
pub mod display;
pub mod storage;
pub mod weather;

#[cfg(target_os = "espidf")]
pub mod board;
#[cfg(target_os = "espidf")]
pub mod network;
