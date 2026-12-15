//! Network worker thread. ESP-IDF only.
//!
//! The worker owns Wi-Fi, SNTP, and the HTTPS client. Callers talk to it
//! through [`NetworkHandle`], whose methods never block, so the main loop keeps
//! updating the display and handling buttons while the network is slow or
//! down. Every operation inside the worker is bounded by a timeout, and failed
//! connection attempts are retried with exponential backoff.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use log::{info, warn};

use super::backoff::{Backoff, RECONNECT_BACKOFF};
use super::http::{self, HttpResponse};
use super::wifi::{Wifi, WifiCredentials};

/// How often the worker checks the link while idle.
const LINK_POLL_INTERVAL: Duration = Duration::from_secs(1);
const WORKER_STACK_BYTES: usize = 12 * 1024;

/// Work the application asks the network worker to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkRequest {
    /// HTTPS GET; answered with [`NetworkEvent::Response`].
    Get { url: String },
}

/// Notifications from the network worker.
#[derive(Debug)]
pub enum NetworkEvent {
    /// Wi-Fi is associated and has an IP address.
    Connected,
    /// The Wi-Fi link was lost or a connection attempt failed; the worker
    /// retries after `retry_in`.
    Disconnected { retry_in: Duration },
    /// The system clock was synchronized via SNTP.
    TimeSynchronized,
    /// Result of a [`NetworkRequest::Get`]. Fails immediately while offline.
    Response {
        url: String,
        result: anyhow::Result<HttpResponse>,
    },
}

/// Returned when the worker cannot accept a request right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError {
    /// A request is already pending.
    Busy,
    /// The worker thread has stopped.
    Stopped,
}

/// Non-blocking interface to the network worker.
pub struct NetworkHandle {
    requests: SyncSender<NetworkRequest>,
    events: Receiver<NetworkEvent>,
    time_synchronized: Arc<AtomicBool>,
}

impl NetworkHandle {
    /// Queues a request without waiting. At most one request is pending.
    pub fn submit(&self, request: NetworkRequest) -> Result<(), SubmitError> {
        self.requests.try_send(request).map_err(|e| match e {
            TrySendError::Full(_) => SubmitError::Busy,
            TrySendError::Disconnected(_) => SubmitError::Stopped,
        })
    }

    /// Returns the next event, if any, without waiting.
    pub fn try_event(&self) -> Option<NetworkEvent> {
        self.events.try_recv().ok()
    }

    /// Waits at most `timeout` for the next event.
    pub fn event_timeout(&self, timeout: Duration) -> Option<NetworkEvent> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Whether the system clock has been synchronized via SNTP since boot.
    pub fn is_time_synchronized(&self) -> bool {
        self.time_synchronized.load(Ordering::Acquire)
    }
}

/// Starts Wi-Fi and SNTP on a dedicated thread.
pub fn spawn(
    modem: Modem,
    sysloop: EspSystemEventLoop,
    nvs: Option<EspDefaultNvsPartition>,
    credentials: WifiCredentials,
) -> anyhow::Result<NetworkHandle> {
    let (request_tx, request_rx) = mpsc::sync_channel(1);
    let (event_tx, event_rx) = mpsc::channel();
    let time_synchronized = Arc::new(AtomicBool::new(false));

    let wifi = Wifi::new(modem, sysloop, nvs, &credentials)?;
    let synced = Arc::clone(&time_synchronized);
    let sync_events = event_tx.clone();
    // SNTP retries in the background and is restarted on each Wi-Fi connect;
    // the callback runs on each successful sync.
    let sntp = EspSntp::new_with_callback(&SntpConf::default(), move |_| {
        if !synced.swap(true, Ordering::AcqRel) {
            info!("system clock synchronized");
            let _ = sync_events.send(NetworkEvent::TimeSynchronized);
        }
    })?;

    thread::Builder::new()
        .name("network".into())
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || {
            let _sntp = sntp;
            let _ = run(wifi, request_rx, event_tx);
            info!("network worker stopped");
        })
        .context("failed to spawn network worker")?;

    Ok(NetworkHandle {
        requests: request_tx,
        events: event_rx,
        time_synchronized,
    })
}

/// The application dropped its [`NetworkHandle`]; the worker exits.
struct Stopped;

fn notify(events: &Sender<NetworkEvent>, event: NetworkEvent) -> Result<(), Stopped> {
    events.send(event).map_err(|_| Stopped)
}

fn run(
    mut wifi: Wifi,
    requests: Receiver<NetworkRequest>,
    events: Sender<NetworkEvent>,
) -> Result<(), Stopped> {
    let mut backoff = Backoff::new(RECONNECT_BACKOFF);
    let mut online = false;
    loop {
        if !online {
            match wifi.connect() {
                Ok(()) => {
                    info!("Wi-Fi connected");
                    backoff.record_success();
                    online = true;
                    restart_sntp();
                    notify(&events, NetworkEvent::Connected)?;
                }
                Err(e) => {
                    let retry_in = backoff.record_failure();
                    warn!("Wi-Fi connection failed: {e:#}; retrying in {retry_in:?}");
                    notify(&events, NetworkEvent::Disconnected { retry_in })?;
                    // Keep answering requests while waiting to retry.
                    serve_offline(&requests, &events, retry_in)?;
                    continue;
                }
            }
        }

        match requests.recv_timeout(LINK_POLL_INTERVAL) {
            Ok(NetworkRequest::Get { url }) => {
                let result = http::get(&url);
                if let Err(e) = &result {
                    warn!("HTTPS GET failed: {e:#}");
                }
                notify(&events, NetworkEvent::Response { url, result })?;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(Stopped),
        }

        if !wifi.is_up() {
            warn!("Wi-Fi link lost");
            online = false;
            let retry_in = backoff.current_delay();
            notify(&events, NetworkEvent::Disconnected { retry_in })?;
        }
    }
}

/// Sends a fresh SNTP request now. SNTP starts before Wi-Fi is up and its
/// retries back off while offline, so without a restart the first sync after
/// connecting can take tens of seconds.
fn restart_sntp() {
    use esp_idf_svc::sys::{esp_sntp_enabled, esp_sntp_init, esp_sntp_stop};

    // SAFETY: these are ESP-IDF's thread-safe SNTP wrappers (also used by
    // `EspSntp`) and take no arguments. The server, operating mode, and sync
    // callback configured by `EspSntp` survive a stop/init cycle. `EspSntp`
    // stays alive in the worker thread while this runs.
    unsafe {
        if !esp_sntp_enabled() {
            warn!("SNTP restart skipped: SNTP is not running");
            return;
        }
        esp_sntp_stop();
        esp_sntp_init();
    }
    info!("SNTP restarted");
}

/// Fails incoming requests until `wait` elapses.
fn serve_offline(
    requests: &Receiver<NetworkRequest>,
    events: &Sender<NetworkEvent>,
    wait: Duration,
) -> Result<(), Stopped> {
    let deadline = Instant::now() + wait;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match requests.recv_timeout(remaining) {
            Ok(NetworkRequest::Get { url }) => {
                let result = Err(anyhow!("Wi-Fi is not connected"));
                notify(events, NetworkEvent::Response { url, result })?;
            }
            Err(RecvTimeoutError::Timeout) => return Ok(()),
            Err(RecvTimeoutError::Disconnected) => return Err(Stopped),
        }
    }
}
