//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    device::main()
}

#[cfg(target_os = "espidf")]
mod device {
    use std::thread;
    use std::time::{Duration, Instant};

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::hal::modem::Modem;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use esp_idf_svc::sys::{
        bootloader_random_disable, bootloader_random_enable, esp_random, esp_restart,
    };
    use weather_stick::app::Uptime;
    use weather_stick::network::softap::SoftAp;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkHandle, NetworkRequest};
    use weather_stick::setup::{
        boot_mode, BootMode, EntryReason, EntryTrigger, Passphrase, SessionEvent, SetupSession,
        TriggerEvent,
    };
    use weather_stick::storage::nvs::NvsStore;
    use weather_stick::storage::Storage;
    use weather_stick::weather::model::Location;
    use weather_stick::weather::open_meteo;

    /// How often setup mode checks for associated stations and the timeout.
    const SETUP_POLL_INTERVAL: Duration = Duration::from_secs(1);
    /// Pause before restarting after a fatal error, so a persistent failure
    /// does not turn into a tight reboot loop.
    const ERROR_RESTART_DELAY: Duration = Duration::from_secs(10);

    /// Runs the firmware. An always-on device must recover on its own, so
    /// any error restarts it instead of halting.
    pub fn main() -> anyhow::Result<()> {
        esp_idf_svc::sys::link_patches();
        esp_idf_svc::log::EspLogger::initialize_default();

        if let Err(e) = run() {
            log::error!("fatal error: {e:#}; restarting in {ERROR_RESTART_DELAY:?}");
            thread::sleep(ERROR_RESTART_DELAY);
        }
        restart()
    }

    fn run() -> anyhow::Result<()> {
        let booted_at = Instant::now();
        let mut board = weather_stick::board::Board::take()?;
        println!("{} started", weather_stick::app::NAME);

        let sysloop = EspSystemEventLoop::take()?;
        let nvs = EspDefaultNvsPartition::take()?;
        let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
        let credentials = wifi_credentials(&mut storage)?;
        let setup_requested = storage.take_setup_request()?;
        let modem = board
            .take_modem()
            .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;

        let mode = boot_mode(credentials.is_some(), setup_requested);
        match (mode, credentials) {
            (BootMode::Setup(reason), _) => run_setup(modem, sysloop, reason, booted_at),
            (BootMode::Normal, Some(credentials)) => {
                let network = worker::spawn(modem, sysloop, Some(nvs), credentials)?;
                run_normal(&network, &mut storage)
            }
            (BootMode::Normal, None) => anyhow::bail!("normal boot without Wi-Fi credentials"),
        }
    }

    /// Stored credentials, or the development-only build-time ones until
    /// REC-18 seeds NVS from `config.toml`. Never logged.
    fn wifi_credentials(
        storage: &mut Storage<NvsStore>,
    ) -> anyhow::Result<Option<WifiCredentials>> {
        if let Some(config) = storage.load_config()? {
            return Ok(Some(WifiCredentials {
                ssid: config.wifi().ssid().into(),
                password: config.wifi().password().into(),
            }));
        }
        Ok(option_env!("WEATHER_STICK_WIFI_SSID")
            .zip(option_env!("WEATHER_STICK_WIFI_PASSWORD"))
            .map(|(ssid, password)| WifiCredentials {
                ssid: ssid.into(),
                password: password.into(),
            }))
    }

    fn run_normal(network: &NetworkHandle, storage: &mut Storage<NvsStore>) -> anyhow::Result<()> {
        // Long presses are reported here once the board reads the button
        // (REC-21).
        let mut trigger = EntryTrigger::new();
        // Temporary smoke check: fetch one forecast on every (re)connection.
        // Refresh scheduling belongs to the application state issue.
        let url = open_meteo::forecast_url(Location::new(47.5615, -52.7126)?, "auto");
        loop {
            // Bounded wait so the loop can also serve display and buttons.
            let Some(event) = network.event_timeout(Duration::from_millis(100)) else {
                continue;
            };
            let entry = match &event {
                NetworkEvent::Connected => trigger.handle(TriggerEvent::Connected),
                NetworkEvent::Disconnected { .. } => trigger.handle(TriggerEvent::ConnectFailed),
                _ => None,
            };
            if let Some(reason) = entry {
                request_setup_and_restart(storage, reason)?;
            }
            match event {
                NetworkEvent::Connected => {
                    if let Err(e) = network.submit(NetworkRequest::Get { url: url.clone() }) {
                        log::warn!("forecast request not queued: {e:?}");
                    }
                }
                NetworkEvent::Response { result, .. } => match result {
                    Ok(response) => log::info!(
                        "forecast fetched: HTTP {}, {} bytes, clock synced: {}",
                        response.status,
                        response.body.len(),
                        network.is_time_synchronized()
                    ),
                    Err(e) => log::warn!("forecast fetch failed: {e:#}"),
                },
                event => log::info!("network event: {event:?}"),
            }
        }
    }

    /// Setup mode always starts from a fresh boot so the SoftAP gets the
    /// modem without tearing down the station worker.
    fn request_setup_and_restart(
        storage: &mut Storage<NvsStore>,
        reason: EntryReason,
    ) -> anyhow::Result<()> {
        log::warn!("entering setup mode ({reason:?}); restarting");
        storage.request_setup()?;
        restart()
    }

    fn run_setup(
        modem: Modem,
        sysloop: EspSystemEventLoop,
        reason: EntryReason,
        booted_at: Instant,
    ) -> anyhow::Result<()> {
        log::info!("setup mode ({reason:?})");
        let passphrase = random_passphrase();
        let ap = SoftAp::start(modem, sysloop, &passphrase)?;
        let address = format!("http://{}", ap.address()?);
        // The passphrase is shown on screen only, never logged.
        log::info!("setup AP {} is up; setup page at {address}", ap.ssid());
        // TODO: draw `display::setup::draw_setup` once the board drives the
        // display.

        let uptime = || Uptime::from_seconds(booted_at.elapsed().as_secs());
        let mut session = SetupSession::new(uptime());
        let exit = loop {
            thread::sleep(SETUP_POLL_INTERVAL);
            let event = match ap.station_count() {
                Ok(count) => SessionEvent::StationCount(count),
                Err(e) => {
                    log::warn!("cannot read SoftAP stations: {e:#}");
                    SessionEvent::Tick
                }
            };
            if let Some(exit) = session.handle(event, uptime()) {
                break exit;
            }
        };
        log::info!("leaving setup mode ({exit:?}); restarting");
        restart()
    }

    /// Generates the SoftAP passphrase from the hardware RNG. The RF
    /// subsystem is still off, so the SAR ADC entropy source is enabled
    /// while generating to make `esp_random` truly random.
    fn random_passphrase() -> Passphrase {
        // SAFETY: called before Wi-Fi starts and with no ADC in use, as
        // `bootloader_random_enable` requires; disabled again right after.
        unsafe { bootloader_random_enable() };
        // SAFETY: `esp_random` has no preconditions.
        let passphrase = Passphrase::generate(|| unsafe { esp_random() });
        // SAFETY: pairs with the enable call above.
        unsafe { bootloader_random_disable() };
        passphrase
    }

    fn restart() -> ! {
        // SAFETY: `esp_restart` has no preconditions and does not return.
        unsafe { esp_restart() }
    }
}

#[cfg(not(target_os = "espidf"))]
fn main() {
    eprintln!(
        "{} firmware only runs on ESP-IDF; use `mise run test` for host tests.",
        weather_stick::app::NAME
    );
    std::process::exit(1);
}
