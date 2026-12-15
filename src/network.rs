//! Network: manages Wi-Fi connectivity, HTTPS, and time synchronization.
//!
//! `backoff` and `sntp_status` are platform-independent and tested on the host. Everything else
//! talks to ESP-IDF and runs on a dedicated worker thread (see [`worker`]) so
//! network operations never block display updates or button handling.

pub mod backoff;
pub mod sntp_status;

#[cfg(target_os = "espidf")]
pub mod http;
#[cfg(target_os = "espidf")]
pub mod setup_server;
#[cfg(target_os = "espidf")]
pub mod softap;
#[cfg(target_os = "espidf")]
pub mod wifi;
#[cfg(target_os = "espidf")]
pub mod worker;
