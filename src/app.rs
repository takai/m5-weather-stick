//! Application: owns forecast state, refresh scheduling, screen selection,
//! and recovery behavior. Platform-independent.
//!
//! [`App`] is an event-driven state machine. The caller feeds it [`Event`]s
//! together with the current [`Uptime`] and performs the returned
//! [`Command`]s (rendering, fetching, persisting, timers). The state machine
//! itself has no side effects, so it runs on the host.

pub mod display_power;

use crate::weather::freshness::{Freshness, RetrievedForecast, Timestamp};
use crate::weather::model::{Date, ForecastSnapshot};
use crate::weather::open_meteo;

/// Product name shown in logs and on screen.
pub const NAME: &str = "Weather Stick";

/// Package version from `Cargo.toml`; release tags are `v` + this value.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Line printed at boot so logs and bug reports show the installed release.
pub fn boot_message() -> String {
    format!("{NAME} {VERSION} started")
}

/// Time between successful refreshes.
pub const REFRESH_INTERVAL_SECONDS: u64 = 30 * 60;

/// Delay before the first retry after a failed fetch. Each further
/// consecutive failure doubles it, up to [`RETRY_MAX_DELAY_SECONDS`].
pub const RETRY_INITIAL_DELAY_SECONDS: u64 = 30;

/// Upper bound for the retry delay.
pub const RETRY_MAX_DELAY_SECONDS: u64 = 15 * 60;

const SECONDS_PER_HOUR: i64 = 3600;

// Retrying must never be slower than a regular refresh.
const _: () = assert!(RETRY_MAX_DELAY_SECONDS <= REFRESH_INTERVAL_SECONDS);

/// Monotonic time since boot, in whole seconds. Unlike wall-clock time it is
/// available before the clock is synchronized and never jumps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Uptime(u64);

impl Uptime {
    pub fn from_seconds(seconds: u64) -> Self {
        Self(seconds)
    }

    pub fn seconds(self) -> u64 {
        self.0
    }

    fn saturating_add_seconds(self, seconds: u64) -> Self {
        Self(self.0.saturating_add(seconds))
    }
}

/// Screen currently shown. The button cycles daily → hourly → weekly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Daily,
    Hourly,
    Weekly,
}

impl Screen {
    /// Screen shown after a button press.
    pub fn next(self) -> Self {
        match self {
            Self::Daily => Self::Hourly,
            Self::Hourly => Self::Weekly,
            Self::Weekly => Self::Daily,
        }
    }
}

/// Why a fetch did not produce a forecast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FetchFailure {
    /// Connection, TLS, timeout, or HTTP error.
    Network,
    /// The response could not be parsed or validated.
    InvalidResponse,
}

/// Why no forecast can be shown, from the most basic missing prerequisite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnavailableReason {
    /// Wi-Fi is not connected.
    NoWifi,
    /// Connected, but the clock is not synchronized yet.
    NoTimeSync,
    /// The last fetch failed; retries continue until one succeeds.
    FetchFailed,
    /// No fetch has failed yet; the first one is pending or in progress.
    Fetching,
}

impl UnavailableReason {
    pub const ALL: [Self; 4] = [
        Self::NoWifi,
        Self::NoTimeSync,
        Self::FetchFailed,
        Self::Fetching,
    ];
}

/// Input to the state machine.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Boot finished; `cached` is the forecast loaded from storage, if any.
    Started {
        cached: Option<RetrievedForecast>,
    },
    NetworkUp,
    NetworkDown,
    /// The wall clock was synchronized to this instant.
    ClockSynced(Timestamp),
    /// The fetch started by [`Command::StartFetch`] returned a valid
    /// forecast.
    FetchSucceeded(ForecastSnapshot),
    /// The fetch started by [`Command::StartFetch`] failed.
    FetchFailed(FetchFailure),
    ButtonPressed,
    /// Periodic wake-up; also sent when a [`Command::ScheduleRefresh`] time
    /// is reached.
    Tick,
}

impl Event {
    /// Result event for a completed HTTP response to the forecast request:
    /// any status other than 200 is a [`FetchFailure::Network`], a body that
    /// fails [`open_meteo::parse_forecast`] is a
    /// [`FetchFailure::InvalidResponse`]. Transport errors (no response at
    /// all) are [`FetchFailure::Network`] too.
    pub fn from_http_response(status: u16, body: &[u8]) -> Self {
        if status != 200 {
            return Self::FetchFailed(FetchFailure::Network);
        }
        match open_meteo::parse_forecast(body) {
            Ok(snapshot) => Self::FetchSucceeded(snapshot),
            Err(_) => Self::FetchFailed(FetchFailure::InvalidResponse),
        }
    }
}

/// Side effect the caller must perform.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Draw this screen from [`App::forecast`], [`App::wall_clock`], and
    /// [`App::unavailable_reason`].
    Render(Screen),
    /// Fetch a forecast and report the result with
    /// [`Event::FetchSucceeded`] or [`Event::FetchFailed`].
    StartFetch,
    /// Save this forecast as the last valid one.
    PersistForecast(RetrievedForecast),
    /// The next fetch is due at this uptime; send [`Event::Tick`] by then.
    ScheduleRefresh { at: Uptime },
}

/// Delay before retrying after `consecutive_failures` failed fetches:
/// [`RETRY_INITIAL_DELAY_SECONDS`] doubled per failure after the first,
/// capped at [`RETRY_MAX_DELAY_SECONDS`].
pub fn retry_delay_seconds(consecutive_failures: u32) -> u64 {
    let doublings = consecutive_failures.saturating_sub(1);
    2u64.checked_pow(doublings)
        .and_then(|factor| RETRY_INITIAL_DELAY_SECONDS.checked_mul(factor))
        .map_or(RETRY_MAX_DELAY_SECONDS, |delay| {
            delay.min(RETRY_MAX_DELAY_SECONDS)
        })
}

/// What the last render showed; a change triggers a re-render on tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RenderKey {
    freshness: Freshness,
    /// Local date and hour of the forecast's timezone, when known.
    local_hour: Option<(Date, u8)>,
    /// Whole hours since retrieval, only while outdated (the age is shown).
    outdated_age_hours: Option<i64>,
    /// Only while the current screen is unavailable (the reason is shown).
    unavailable_reason: Option<UnavailableReason>,
}

/// Application state. See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct App {
    forecast: Option<RetrievedForecast>,
    screen: Screen,
    network_up: bool,
    /// Wall-clock instant and the uptime at which it was observed.
    clock: Option<(Timestamp, Uptime)>,
    fetch_in_flight: bool,
    consecutive_failures: u32,
    next_fetch_at: Uptime,
    rendered: Option<RenderKey>,
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    /// Last valid forecast. Never replaced by a failed or invalid fetch.
    pub fn forecast(&self) -> Option<&RetrievedForecast> {
        self.forecast.as_ref()
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Wall-clock time at `now`, or `None` before the clock is synchronized.
    pub fn wall_clock(&self, now: Uptime) -> Option<Timestamp> {
        let (synced_at, observed_at) = self.clock?;
        let elapsed = i64::try_from(now.0.saturating_sub(observed_at.0)).ok()?;
        Timestamp::from_unix_seconds(synced_at.unix_seconds().checked_add(elapsed)?)
    }

    /// Freshness of the current forecast at `now`.
    pub fn freshness(&self, now: Uptime) -> Freshness {
        Freshness::of(self.forecast.as_ref(), self.wall_clock(now))
    }

    /// Reason to show when the current screen has no forecast to show.
    pub fn unavailable_reason(&self) -> UnavailableReason {
        if !self.network_up {
            UnavailableReason::NoWifi
        } else if self.clock.is_none() {
            UnavailableReason::NoTimeSync
        } else if self.consecutive_failures > 0 {
            UnavailableReason::FetchFailed
        } else {
            UnavailableReason::Fetching
        }
    }

    /// Applies `event` at `now` and returns the commands to perform, in
    /// order.
    pub fn handle(&mut self, event: Event, now: Uptime) -> Vec<Command> {
        let mut commands = Vec::new();
        let mut force_render = false;
        let mut schedule = None;

        match event {
            Event::Started { cached } => {
                self.forecast = cached;
                self.next_fetch_at = now;
                force_render = true;
            }
            Event::NetworkUp => self.network_up = true,
            Event::NetworkDown => self.network_up = false,
            Event::ClockSynced(time) => self.clock = Some((time, now)),
            Event::FetchSucceeded(snapshot) => {
                if !self.fetch_in_flight {
                    return commands;
                }
                self.fetch_in_flight = false;
                // A fetch only starts with a synchronized clock, so this
                // always has a value.
                if let Some(retrieved_at) = self.wall_clock(now) {
                    let forecast = RetrievedForecast::new(snapshot, retrieved_at);
                    commands.push(Command::PersistForecast(forecast.clone()));
                    self.forecast = Some(forecast);
                    self.consecutive_failures = 0;
                    self.next_fetch_at = now.saturating_add_seconds(REFRESH_INTERVAL_SECONDS);
                    force_render = true;
                } else {
                    self.record_failure(now);
                }
                schedule = Some(self.next_fetch_at);
            }
            Event::FetchFailed(_) => {
                if !self.fetch_in_flight {
                    return commands;
                }
                self.fetch_in_flight = false;
                self.record_failure(now);
                schedule = Some(self.next_fetch_at);
            }
            Event::ButtonPressed => {
                self.screen = self.screen.next();
                force_render = true;
            }
            Event::Tick => {}
        }

        let key = self.render_key(now);
        if force_render || self.rendered != Some(key) {
            self.rendered = Some(key);
            commands.push(Command::Render(self.screen));
        }
        if let Some(at) = schedule {
            commands.push(Command::ScheduleRefresh { at });
        }
        if self.fetch_due(now) {
            self.fetch_in_flight = true;
            commands.push(Command::StartFetch);
        }
        commands
    }

    fn record_failure(&mut self, now: Uptime) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.next_fetch_at =
            now.saturating_add_seconds(retry_delay_seconds(self.consecutive_failures));
    }

    /// A fetch needs the network and a synchronized clock (for TLS
    /// certificate checks and the retrieval time).
    fn fetch_due(&self, now: Uptime) -> bool {
        !self.fetch_in_flight
            && self.network_up
            && self.clock.is_some()
            && now >= self.next_fetch_at
    }

    fn render_key(&self, now: Uptime) -> RenderKey {
        let wall_clock = self.wall_clock(now);
        let local_hour = self
            .forecast
            .as_ref()
            .zip(wall_clock)
            .map(|(forecast, time)| {
                let local = time.to_local(forecast.snapshot().timezone());
                (local.date(), local.hour())
            });
        let freshness = Freshness::of(self.forecast.as_ref(), wall_clock);
        let outdated_age_hours = match (freshness, &self.forecast, wall_clock) {
            (Freshness::Outdated, Some(forecast), Some(time)) => Some(
                (time.unix_seconds() - forecast.retrieved_at().unix_seconds()) / SECONDS_PER_HOUR,
            ),
            _ => None,
        };
        RenderKey {
            freshness,
            local_hour,
            outdated_age_hours,
            unavailable_reason: self
                .shows_unavailable(freshness, wall_clock)
                .then(|| self.unavailable_reason()),
        }
    }

    /// Whether the current screen shows the unavailable screen: no valid
    /// forecast, or nothing in it for this screen (mirrors the selection in
    /// `display::*::draw_*_screen`).
    fn shows_unavailable(&self, freshness: Freshness, now: Option<Timestamp>) -> bool {
        let Some(forecast) = self.forecast.as_ref() else {
            return true;
        };
        freshness == Freshness::Unavailable
            || match self.screen {
                Screen::Daily => forecast.today(now).is_none(),
                Screen::Hourly => forecast.upcoming_hours(now, 1).is_empty(),
                Screen::Weekly => forecast.upcoming_days(now, 1).is_empty(),
            }
    }
}
