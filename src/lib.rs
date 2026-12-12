//! Weather Stick firmware library.
//!
//! Platform-independent modules (`app`, `weather`, `display`) compile on every
//! target so they can be tested on the host. Modules that talk to ESP-IDF are
//! compiled only for `target_os = "espidf"`; `board` compiles everywhere but
//! gates its drivers, so its pure logic is host-tested.

pub mod app;
pub mod board;
pub mod display;
pub mod weather;

#[cfg(target_os = "espidf")]
pub mod network;
#[cfg(target_os = "espidf")]
pub mod storage;
