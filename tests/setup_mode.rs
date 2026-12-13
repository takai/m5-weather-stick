//! Host tests for SoftAP setup mode: entry, exit, passphrase, and SSID.

use std::collections::HashSet;
use std::time::Duration;

use weather_stick::app::Uptime;
use weather_stick::setup::{
    ap_ssid, boot_mode, BootMode, EntryReason, EntryTrigger, Passphrase, SessionEvent, SessionExit,
    SetupSession, TriggerEvent, CONNECT_RETRY_BUDGET, INACTIVITY_TIMEOUT_SECONDS, LONG_PRESS,
    PASSPHRASE_ALPHABET, PASSPHRASE_LEN,
};

fn at(seconds: u64) -> Uptime {
    Uptime::from_seconds(seconds)
}

/// Deterministic generator for tests (xorshift32).
fn xorshift(seed: u32) -> impl FnMut() -> u32 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    }
}

// --- Boot decision ---

#[test]
fn boots_into_setup_without_credentials() {
    assert_eq!(
        boot_mode(false, false),
        BootMode::Setup(EntryReason::NoCredentials)
    );
    assert_eq!(
        boot_mode(false, true),
        BootMode::Setup(EntryReason::NoCredentials)
    );
}

#[test]
fn boots_into_setup_when_requested_before_reboot() {
    assert_eq!(
        boot_mode(true, true),
        BootMode::Setup(EntryReason::Requested)
    );
}

#[test]
fn boots_normally_with_credentials_and_no_request() {
    assert_eq!(boot_mode(true, false), BootMode::Normal);
}

// --- Runtime entry triggers ---

#[test]
fn enters_setup_after_retry_budget_of_connection_failures() {
    let mut trigger = EntryTrigger::new();
    for _ in 1..CONNECT_RETRY_BUDGET {
        assert_eq!(trigger.handle(TriggerEvent::ConnectFailed), None);
    }
    assert_eq!(
        trigger.handle(TriggerEvent::ConnectFailed),
        Some(EntryReason::ConnectionFailed)
    );
}

#[test]
fn failures_after_a_successful_connection_never_enter_setup() {
    let mut trigger = EntryTrigger::new();
    trigger.handle(TriggerEvent::ConnectFailed);
    assert_eq!(trigger.handle(TriggerEvent::Connected), None);
    for _ in 0..CONNECT_RETRY_BUDGET * 4 {
        assert_eq!(trigger.handle(TriggerEvent::ConnectFailed), None);
    }
}

#[test]
fn long_press_enters_setup() {
    let mut trigger = EntryTrigger::new();
    assert_eq!(
        trigger.handle(TriggerEvent::ButtonHeld(LONG_PRESS)),
        Some(EntryReason::LongPress)
    );
    assert_eq!(
        trigger.handle(TriggerEvent::ButtonHeld(LONG_PRESS * 3)),
        Some(EntryReason::LongPress)
    );
}

#[test]
fn long_press_enters_setup_even_after_connecting() {
    let mut trigger = EntryTrigger::new();
    trigger.handle(TriggerEvent::Connected);
    assert_eq!(
        trigger.handle(TriggerEvent::ButtonHeld(LONG_PRESS)),
        Some(EntryReason::LongPress)
    );
}

#[test]
fn short_press_does_not_enter_setup() {
    let mut trigger = EntryTrigger::new();
    for held in [
        Duration::ZERO,
        Duration::from_millis(100),
        LONG_PRESS - Duration::from_millis(1),
    ] {
        assert_eq!(trigger.handle(TriggerEvent::ButtonHeld(held)), None);
    }
}

#[test]
fn short_presses_do_not_affect_the_failure_count() {
    let mut trigger = EntryTrigger::new();
    for _ in 1..CONNECT_RETRY_BUDGET {
        trigger.handle(TriggerEvent::ConnectFailed);
        trigger.handle(TriggerEvent::ButtonHeld(Duration::from_millis(50)));
    }
    assert_eq!(
        trigger.handle(TriggerEvent::ConnectFailed),
        Some(EntryReason::ConnectionFailed)
    );
}

// --- Session exit ---

#[test]
fn inactivity_timeout_is_ten_minutes() {
    assert_eq!(INACTIVITY_TIMEOUT_SECONDS, 600);
}

#[test]
fn session_exits_after_ten_minutes_without_activity() {
    let mut session = SetupSession::new(at(100));
    assert_eq!(session.deadline(), at(700));
    assert_eq!(session.handle(SessionEvent::Tick, at(699)), None);
    assert_eq!(
        session.handle(SessionEvent::Tick, at(700)),
        Some(SessionExit::InactivityTimeout)
    );
}

#[test]
fn activity_extends_the_deadline() {
    let mut session = SetupSession::new(at(0));
    assert_eq!(session.handle(SessionEvent::Activity, at(500)), None);
    assert_eq!(session.deadline(), at(1100));
    assert_eq!(session.handle(SessionEvent::Tick, at(1099)), None);
    assert_eq!(
        session.handle(SessionEvent::Tick, at(1100)),
        Some(SessionExit::InactivityTimeout)
    );
}

#[test]
fn a_newly_associated_station_is_activity() {
    let mut session = SetupSession::new(at(0));
    assert_eq!(session.handle(SessionEvent::StationCount(1), at(300)), None);
    assert_eq!(session.deadline(), at(900));
    assert_eq!(session.handle(SessionEvent::StationCount(2), at(400)), None);
    assert_eq!(session.deadline(), at(1000));
}

#[test]
fn an_idle_associated_station_does_not_keep_the_session_open() {
    let mut session = SetupSession::new(at(0));
    session.handle(SessionEvent::StationCount(1), at(10));
    for t in (11..610).step_by(10) {
        assert_eq!(session.handle(SessionEvent::StationCount(1), at(t)), None);
    }
    assert_eq!(
        session.handle(SessionEvent::StationCount(1), at(610)),
        Some(SessionExit::InactivityTimeout)
    );
}

#[test]
fn a_station_rejoining_after_leaving_is_activity() {
    let mut session = SetupSession::new(at(0));
    session.handle(SessionEvent::StationCount(1), at(10));
    session.handle(SessionEvent::StationCount(0), at(20));
    session.handle(SessionEvent::StationCount(1), at(500));
    assert_eq!(session.deadline(), at(1100));
}

#[test]
fn activity_after_the_deadline_still_times_out() {
    let mut session = SetupSession::new(at(0));
    assert_eq!(
        session.handle(SessionEvent::Activity, at(600)),
        Some(SessionExit::InactivityTimeout)
    );
}

#[test]
fn session_exits_immediately_after_a_successful_save() {
    let mut session = SetupSession::new(at(0));
    assert_eq!(
        session.handle(SessionEvent::Saved, at(1)),
        Some(SessionExit::Saved)
    );
}

#[test]
fn session_exit_is_sticky() {
    let mut session = SetupSession::new(at(0));
    assert_eq!(
        session.handle(SessionEvent::Saved, at(1)),
        Some(SessionExit::Saved)
    );
    assert_eq!(
        session.handle(SessionEvent::Activity, at(2)),
        Some(SessionExit::Saved)
    );
    assert_eq!(
        session.handle(SessionEvent::Tick, at(10_000)),
        Some(SessionExit::Saved)
    );
}

#[test]
fn deadline_saturates_near_the_end_of_uptime() {
    let session = SetupSession::new(at(u64::MAX - 1));
    assert_eq!(session.deadline(), at(u64::MAX));
}

// --- Passphrase ---

#[test]
fn passphrase_is_a_valid_wpa2_passphrase() {
    let passphrase = Passphrase::generate(xorshift(1));
    let text = passphrase.as_str();
    assert_eq!(text.len(), PASSPHRASE_LEN);
    assert!((8..=63).contains(&text.len()));
    assert!(text.bytes().all(|b| PASSPHRASE_ALPHABET.contains(&b)));
}

#[test]
fn passphrase_alphabet_avoids_ambiguous_characters() {
    for ambiguous in *b"01iloILO" {
        assert!(!PASSPHRASE_ALPHABET.contains(&ambiguous), "{ambiguous}");
    }
    let unique: HashSet<u8> = PASSPHRASE_ALPHABET.iter().copied().collect();
    assert_eq!(unique.len(), PASSPHRASE_ALPHABET.len());
}

#[test]
fn passphrase_has_at_least_56_bits_of_entropy() {
    let bits = PASSPHRASE_LEN as f64 * (PASSPHRASE_ALPHABET.len() as f64).log2();
    assert!(bits >= 56.0, "{bits} bits");
}

#[test]
fn passphrases_differ_between_sessions() {
    let mut random = xorshift(7);
    let passphrases: HashSet<String> = (0..100)
        .map(|_| Passphrase::generate(&mut random).as_str().to_owned())
        .collect();
    assert_eq!(passphrases.len(), 100);
}

#[test]
fn passphrase_uses_every_alphabet_character() {
    let mut random = xorshift(42);
    let seen: HashSet<u8> = (0..200)
        .flat_map(|_| {
            Passphrase::generate(&mut random)
                .as_str()
                .bytes()
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(seen.len(), PASSPHRASE_ALPHABET.len());
}

#[test]
fn passphrase_rejects_biased_random_values() {
    // u32::MAX lies in the incomplete final block of the alphabet size, so
    // it must be discarded; zero maps to the first character.
    let mut values = [u32::MAX, 0].into_iter().cycle();
    let passphrase = Passphrase::generate(|| values.next().unwrap());
    let first = PASSPHRASE_ALPHABET[0] as char;
    assert_eq!(
        passphrase.as_str(),
        first.to_string().repeat(PASSPHRASE_LEN)
    );
}

#[test]
fn passphrase_debug_output_is_redacted() {
    let passphrase = Passphrase::generate(xorshift(3));
    let debug = format!("{passphrase:?}");
    assert!(!debug.contains(passphrase.as_str()), "{debug}");
    assert!(debug.contains("redacted"), "{debug}");
}

// --- SSID ---

#[test]
fn ssid_ends_with_the_last_two_mac_bytes() {
    assert_eq!(
        ap_ssid([0x24, 0x0a, 0xc4, 0x12, 0xab, 0x0f]),
        "WeatherStick-AB0F"
    );
}

#[test]
fn ssid_is_a_valid_wifi_ssid() {
    let ssid = ap_ssid([0xff; 6]);
    assert!((1..=32).contains(&ssid.len()));
    assert!(ssid.is_ascii());
}
