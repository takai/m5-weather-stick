//! Host tests for SNTP configuration and the unsynchronized-clock diagnostics.

use std::time::{Duration, Instant};

use weather_stick::network::sntp_status::{
    describe_servers, ServerStatus, StatusLogTimer, SNTP_SERVER_COUNT, STATUS_LOG_INTERVAL,
};

/// Value of `key` in `sdkconfig.defaults`, if set.
fn sdkconfig_value(key: &str) -> Option<String> {
    let defaults = include_str!("../sdkconfig.defaults");
    defaults.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k == key).then(|| v.to_string())
    })
}

#[test]
fn lwip_keeps_every_configured_sntp_server() {
    // With fewer slots, lwIP silently drops the extra pool servers and keeps
    // retrying the first one even when it never answers.
    let max: usize = sdkconfig_value("CONFIG_LWIP_SNTP_MAX_SERVERS")
        .expect("CONFIG_LWIP_SNTP_MAX_SERVERS must be set in sdkconfig.defaults")
        .parse()
        .expect("CONFIG_LWIP_SNTP_MAX_SERVERS must be a number");
    assert!(max >= SNTP_SERVER_COUNT, "{max} < {SNTP_SERVER_COUNT}");
}

#[test]
fn describes_each_server_with_address_and_reachability() {
    let servers = [
        ServerStatus {
            name: Some("0.pool.ntp.org"),
            address: Some("192.0.2.1"),
            reachability: 0b0000_0000,
        },
        ServerStatus {
            name: Some("1.pool.ntp.org"),
            address: Some("198.51.100.7"),
            reachability: 0b0000_0101,
        },
    ];
    assert_eq!(
        describe_servers(&servers),
        "0.pool.ntp.org (192.0.2.1) reach=00000000, 1.pool.ntp.org (198.51.100.7) reach=00000101"
    );
}

#[test]
fn describes_missing_name_and_address() {
    let servers = [ServerStatus {
        name: None,
        address: None,
        reachability: 0xff,
    }];
    assert_eq!(describe_servers(&servers), "? (?) reach=11111111");
}

#[test]
fn describes_no_servers() {
    assert_eq!(describe_servers(&[]), "no servers");
}

#[test]
fn timer_is_not_due_before_it_starts() {
    let mut timer = StatusLogTimer::new(STATUS_LOG_INTERVAL);
    assert!(!timer.is_due(Instant::now()));
}

#[test]
fn timer_is_due_one_interval_after_start() {
    let interval = Duration::from_secs(30);
    let start = Instant::now();
    let mut timer = StatusLogTimer::new(interval);
    timer.start(start);
    assert!(!timer.is_due(start));
    assert!(!timer.is_due(start + interval - Duration::from_millis(1)));
    assert!(timer.is_due(start + interval));
}

#[test]
fn timer_fires_once_per_interval() {
    let interval = Duration::from_secs(30);
    let start = Instant::now();
    let mut timer = StatusLogTimer::new(interval);
    timer.start(start);
    assert!(timer.is_due(start + interval + Duration::from_secs(5)));
    assert!(!timer.is_due(start + interval + Duration::from_secs(6)));
    assert!(timer.is_due(start + interval * 2 + Duration::from_secs(5)));
}

#[test]
fn restarting_the_timer_postpones_it() {
    let interval = Duration::from_secs(30);
    let start = Instant::now();
    let mut timer = StatusLogTimer::new(interval);
    timer.start(start);
    timer.start(start + Duration::from_secs(20));
    assert!(!timer.is_due(start + interval));
    assert!(timer.is_due(start + Duration::from_secs(50)));
}
