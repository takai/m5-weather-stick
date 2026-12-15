//! SNTP diagnostics while the clock is unsynchronized. Platform-independent.
//!
//! The ESP-IDF side reads each lwIP SNTP server slot and logs it with
//! [`describe_servers`] every [`STATUS_LOG_INTERVAL`], so a clock that never
//! syncs shows which servers were tried and whether any of them answered.

use std::time::{Duration, Instant};

/// Servers in `SntpConf::default()` (`0.pool.ntp.org` to `3.pool.ntp.org`).
/// `CONFIG_LWIP_SNTP_MAX_SERVERS` must be at least this, or lwIP drops the
/// rest.
pub const SNTP_SERVER_COUNT: usize = 4;

/// How often SNTP server status is logged while Wi-Fi is up but the clock is
/// not synchronized.
pub const STATUS_LOG_INTERVAL: Duration = Duration::from_secs(30);

/// State of one lwIP SNTP server slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerStatus<'a> {
    /// Configured host name.
    pub name: Option<&'a str>,
    /// Resolved address; `0.0.0.0` until DNS resolves the name.
    pub address: Option<&'a str>,
    /// lwIP reachability shift register: bit 0 is the latest request, set if
    /// it was answered.
    pub reachability: u8,
}

/// Formats server slots for a log line, for example
/// `0.pool.ntp.org (192.0.2.1) reach=00000101`.
pub fn describe_servers(servers: &[ServerStatus]) -> String {
    if servers.is_empty() {
        return "no servers".to_string();
    }
    servers
        .iter()
        .map(|s| {
            format!(
                "{} ({}) reach={:08b}",
                s.name.unwrap_or("?"),
                s.address.unwrap_or("?"),
                s.reachability
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Fires once per interval after [`StatusLogTimer::start`]; never before.
#[derive(Debug, Clone, Copy)]
pub struct StatusLogTimer {
    interval: Duration,
    next: Option<Instant>,
}

impl StatusLogTimer {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: None,
        }
    }

    /// (Re)starts the timer; it is next due one interval after `now`.
    pub fn start(&mut self, now: Instant) {
        self.next = Some(now + self.interval);
    }

    /// Whether the timer is due at `now`. When it is, the next deadline moves
    /// to one interval after `now`.
    pub fn is_due(&mut self, now: Instant) -> bool {
        match self.next {
            Some(next) if now >= next => {
                self.next = Some(now + self.interval);
                true
            }
            _ => false,
        }
    }
}
