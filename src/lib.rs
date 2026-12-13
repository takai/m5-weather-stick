//! Weather Stick firmware library.
//!
//! Platform-independent modules (`app`, `config`, `setup`, `weather`,
//! `display`, `storage`) compile on every target so they can be tested on the host.
//! `board`, `network`, and `storage` compile everywhere but gate their
//! ESP-IDF parts (`board::m5sticks3`, `network::{wifi, softap, http, worker}`,
//! `storage::nvs`), leaving their pure logic host-testable.

pub mod app;
pub mod board;
pub mod config;
pub mod display;
pub mod network;
pub mod setup;
pub mod storage;
pub mod weather;
