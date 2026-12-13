//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    device::main()
}

#[cfg(target_os = "espidf")]
mod device {
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::hal::modem::Modem;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use esp_idf_svc::sys::{
        bootloader_random_disable, bootloader_random_enable, esp_random, esp_restart,
    };
    use weather_stick::app::Uptime;
    use weather_stick::board::backlight::Brightness;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::Board;
    use weather_stick::display::setup::{draw_setup, SetupInfo};
    use weather_stick::display::test_pattern::draw_test_pattern;
    use weather_stick::network::setup_server::{PageEvent, SetupServer};
    use weather_stick::network::softap::SoftAp;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkHandle, NetworkRequest};
    use weather_stick::setup::{
        boot_mode, BootMode, EntryReason, EntryTrigger, Passphrase, SessionEvent, SetupSession,
        TriggerEvent,
    };
    use weather_stick::storage::nvs::NvsStore;
    use weather_stick::storage::Storage;
    use weather_stick::weather::open_meteo;

    /// How often setup mode checks for associated stations and the timeout.
    const SETUP_POLL_INTERVAL: Duration = Duration::from_secs(1);
    /// Pause between the last setup page reply and the restart.
    const SETUP_EXIT_DELAY: Duration = Duration::from_secs(1);
    /// Pause before restarting after a fatal error, so a persistent failure
    /// does not turn into a tight reboot loop.
    const ERROR_RESTART_DELAY: Duration = Duration::from_secs(10);
    /// Brightness levels cycled by a short press of button A.
    const LEVELS: [u8; 4] = [100, 50, 10, 0];
    /// Buttons must be polled at least this often.
    const POLL_INTERVAL_MS: u32 = 10;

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
        let mut board = Board::take()?;
        println!("{} started", weather_stick::app::NAME);

        let sysloop = EspSystemEventLoop::take()?;
        let nvs = EspDefaultNvsPartition::take()?;
        let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
        seed_storage(&mut storage)?;
        let config = storage.load_config()?;
        let setup_requested = storage.take_setup_request()?;
        let modem = board
            .take_modem()
            .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;

        let mode = boot_mode(config.is_some(), setup_requested);
        match (mode, config) {
            (BootMode::Setup(reason), _) => {
                run_setup(&mut board, storage, modem, sysloop, reason, booted_at)
            }
            (BootMode::Normal, Some(config)) => {
                // Never logged.
                let credentials = WifiCredentials {
                    ssid: config.wifi().ssid().into(),
                    password: config.wifi().password().into(),
                };
                let url = open_meteo::forecast_url(config.location(), config.timezone().as_str());
                let network = worker::spawn(modem, sysloop, Some(nvs), credentials)?;
                run_normal(&mut board, &network, &mut storage, &url)
            }
            (BootMode::Normal, None) => anyhow::bail!("normal boot without configuration"),
        }
    }

    /// Seeds storage from the development-only, gitignored `config.toml`
    /// (ADR 0001), embedded by build.rs only when the file exists, so builds
    /// without it carry no seed or TOML parser. Outcomes and errors never
    /// contain configuration values.
    #[allow(unused_variables)]
    fn seed_storage(storage: &mut Storage<NvsStore>) -> anyhow::Result<()> {
        #[cfg(weather_stick_seed)]
        {
            use weather_stick::config::seed::{self, SeedOutcome};
            const SEED: &str = include_str!(env!("WEATHER_STICK_SEED_PATH"));
            match seed::seed_storage(storage, Some(SEED))? {
                SeedOutcome::Seeded => log::info!("configuration seeded from config.toml"),
                SeedOutcome::Rejected(e) => log::warn!("config.toml ignored: {e}"),
                SeedOutcome::NotProvided | SeedOutcome::AlreadyConfigured => {}
            }
        }
        Ok(())
    }

    fn run_normal(
        board: &mut Board,
        network: &NetworkHandle,
        storage: &mut Storage<NvsStore>,
        url: &str,
    ) -> anyhow::Result<()> {
        // Hardware check until the application is wired up: show the test
        // pattern, log every button event, and cycle brightness with button A.
        draw_test_pattern(&mut board.display).map_err(|e| anyhow::anyhow!("draw: {e:?}"))?;
        let mut level = 0;
        board
            .backlight
            .set(Brightness::from_percent(LEVELS[level]))?;

        // A long press that enters setup mode is reported here once the
        // board reports how long a button is held.
        let mut trigger = EntryTrigger::new();
        loop {
            for (button, event) in board.buttons.poll() {
                println!("button {button:?}: {event:?}");
                if (button, event) == (Button::A, ButtonEvent::ShortPress) {
                    level = (level + 1) % LEVELS.len();
                    let brightness = Brightness::from_percent(LEVELS[level]);
                    board.backlight.set(brightness)?;
                    println!("brightness {}%", brightness.percent());
                }
            }

            // Never block here: buttons must be polled every 10 ms.
            while let Some(event) = network.try_event() {
                let entry = match &event {
                    NetworkEvent::Connected => trigger.handle(TriggerEvent::Connected),
                    NetworkEvent::Disconnected { .. } => {
                        trigger.handle(TriggerEvent::ConnectFailed)
                    }
                    _ => None,
                };
                if let Some(reason) = entry {
                    request_setup_and_restart(storage, reason)?;
                }
                // Temporary smoke check: fetch one forecast on every
                // (re)connection. Refresh scheduling belongs to REC-15.
                match event {
                    NetworkEvent::Connected => {
                        if let Err(e) = network.submit(NetworkRequest::Get { url: url.into() }) {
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

            esp_idf_hal::delay::FreeRtos::delay_ms(POLL_INTERVAL_MS);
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
        board: &mut Board,
        storage: Storage<NvsStore>,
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
        let info = SetupInfo {
            ssid: ap.ssid(),
            passphrase: passphrase.as_str(),
            address: &address,
        };
        draw_setup(&mut board.display, &info).map_err(|e| anyhow::anyhow!("draw: {e:?}"))?;
        board.backlight.set(Brightness::FULL)?;

        let uptime = || Uptime::from_seconds(booted_at.elapsed().as_secs());
        let mut session = SetupSession::new(uptime());
        let (page_events, page_rx) = mpsc::channel();
        let _server = SetupServer::start(Arc::new(Mutex::new(storage)), page_events)?;
        let exit = loop {
            let event = match page_rx.recv_timeout(SETUP_POLL_INTERVAL) {
                Ok(PageEvent::Activity) => SessionEvent::Activity,
                Ok(PageEvent::Saved) => SessionEvent::Saved,
                Err(RecvTimeoutError::Timeout) => match ap.station_count() {
                    Ok(count) => SessionEvent::StationCount(count),
                    Err(e) => {
                        log::warn!("cannot read SoftAP stations: {e:#}");
                        SessionEvent::Tick
                    }
                },
                Err(RecvTimeoutError::Disconnected) => {
                    anyhow::bail!("setup page server stopped")
                }
            };
            if let Some(exit) = session.handle(event, uptime()) {
                break exit;
            }
        };
        log::info!("leaving setup mode ({exit:?}); restarting");
        // Let the browser receive the "Settings saved" page before the
        // SoftAP goes down.
        thread::sleep(SETUP_EXIT_DELAY);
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
