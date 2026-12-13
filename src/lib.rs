//! Weather Stick firmware library.
//!
//! Platform-independent modules (`app`, `config`, `setup`, `weather`,
//! `display`, `storage`) compile on every target so they can be tested on the host.
//! `board` and `storage::nvs` are compiled only for `target_os = "espidf"`;
//! `network` compiles everywhere but gates its ESP-IDF submodules, leaving
//! `network::backoff` host-testable.

pub mod app;
pub mod config;
pub mod display;
pub mod network;
pub mod setup;
pub mod storage;
pub mod weather;

#[cfg(target_os = "espidf")]
pub mod board;
