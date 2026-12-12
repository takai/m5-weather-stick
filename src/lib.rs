//! Weather Stick firmware library.
//!
//! Platform-independent modules (`app`, `weather`, `display`) compile on every
//! target so they can be tested on the host. Modules that talk to ESP-IDF are
//! compiled only for `target_os = "espidf"`; `network` compiles everywhere but
//! gates its ESP-IDF submodules, leaving `network::backoff` host-testable.

pub mod app;
pub mod display;
pub mod network;
pub mod weather;

#[cfg(target_os = "espidf")]
pub mod board;
#[cfg(target_os = "espidf")]
pub mod storage;
