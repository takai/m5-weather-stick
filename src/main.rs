//! Firmware entry point for the M5StickS3.
//!
//! Runs the flow in `docs/architecture.md` §5: a single event loop feeds
//! board, network, and timer events to `app::App` and performs the returned
//! commands. All network work happens on the bounded network worker, so the
//! loop never waits for it and keeps polling buttons every 10 ms. Without a
//! stored configuration, or when requested, the device runs setup mode
//! instead.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    device::main()
}

#[cfg(target_os = "espidf")]
mod device {
    use std::collections::VecDeque;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::hal::modem::Modem;
    use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvsPartition, NvsDefault};
    use esp_idf_svc::sys::{
        bootloader_random_disable, bootloader_random_enable, esp_random, esp_restart,
    };
    use weather_stick::app::display_power::{backlight_brightness, DisplayPower, PressOutcome};
    use weather_stick::app::{App, Command, Event, FetchFailure, Uptime};
    use weather_stick::board::backlight::Brightness;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::{Board, Display};
    use weather_stick::config::Config;
    use weather_stick::display::draw_screen;
    use weather_stick::display::setup::{draw_setup, SetupInfo};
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
    use weather_stick::weather::freshness::Timestamp;
    use weather_stick::weather::open_meteo;

    /// How often setup mode checks for associated stations and the timeout.
    const SETUP_POLL_INTERVAL: Duration = Duration::from_secs(1);
    /// Pause between the last setup page reply and the restart.
    const SETUP_EXIT_DELAY: Duration = Duration::from_secs(1);
    /// Pause before restarting after a fatal error, so a persistent failure
    /// does not turn into a tight reboot loop.
    const ERROR_RESTART_DELAY: Duration = Duration::from_secs(10);
    /// Buttons must be polled at least every 10 ms (`board::Buttons::poll`).
    const POLL_INTERVAL_MS: u32 = 10;
    /// Interval of `Event::Tick`. Refresh times and on-screen labels have
    /// whole-second resolution, so ticking every second covers both.
    const TICK_INTERVAL: Duration = Duration::from_secs(1);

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
        let boot = Instant::now();
        let mut board = Board::take()?;
        println!("{}", weather_stick::app::boot_message());

        let sysloop = EspSystemEventLoop::take()?;
        let nvs = EspDefaultNvsPartition::take()?;
        let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
        seed_storage(&mut storage)?;
        let config = storage.load_config()?;
        let setup_requested = storage.take_setup_request()?;
        let modem = board
            .take_modem()
            .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;

        match (boot_mode(config.is_some(), setup_requested), config) {
            (BootMode::Setup(reason), _) => {
                run_setup(&mut board, storage, modem, sysloop, reason, boot)
            }
            (BootMode::Normal, Some(config)) => {
                run_normal(board, storage, config, modem, sysloop, nvs, boot)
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

    /// The network worker and the forecast URL for the stored location.
    struct Network {
        handle: NetworkHandle,
        url: String,
    }

    /// Everything the loop needs to perform `app::Command`s.
    struct Runtime {
        app: App,
        display: Display,
        storage: Storage<NvsStore>,
        network: Option<Network>,
        /// Detects network conditions that enter setup mode.
        trigger: EntryTrigger,
        boot: Instant,
    }

    impl Runtime {
        fn uptime(&self) -> Uptime {
            Uptime::from_seconds(self.boot.elapsed().as_secs())
        }

        /// Current local hour, or `None` until both the wall clock and the
        /// forecast's UTC offset are known.
        fn local_hour(&self, now: Uptime) -> Option<u8> {
            let time = self.app.wall_clock(now)?;
            let timezone = self.app.forecast()?.snapshot().timezone();
            Some(time.to_local(timezone).hour())
        }

        /// Applies `event` and performs the resulting commands, including
        /// events that performing them produces (a request the worker
        /// refuses fails immediately).
        fn dispatch(&mut self, event: Event) {
            let mut pending = VecDeque::from([event]);
            while let Some(event) = pending.pop_front() {
                let now = self.uptime();
                for command in self.app.handle(event, now) {
                    if let Some(event) = self.perform(command, now) {
                        pending.push_back(event);
                    }
                }
            }
        }

        fn perform(&mut self, command: Command, now: Uptime) -> Option<Event> {
            match command {
                Command::Render(screen) => {
                    let app = &self.app;
                    if let Err(e) = draw_screen(
                        &mut self.display,
                        screen,
                        app.forecast(),
                        app.wall_clock(now),
                        app.unavailable_reason(),
                    ) {
                        log::warn!("render {screen:?} failed: {e:?}");
                    }
                }
                Command::StartFetch => {
                    // The app only fetches after `NetworkUp`, which only a
                    // running worker sends.
                    let network = self.network.as_ref()?;
                    let request = NetworkRequest::Get {
                        url: network.url.clone(),
                    };
                    if let Err(e) = network.handle.submit(request) {
                        log::warn!("forecast request not queued: {e:?}");
                        return Some(Event::FetchFailed(FetchFailure::Network));
                    }
                }
                Command::PersistForecast(forecast) => match self.storage.save_forecast(&forecast) {
                    Ok(written) => log::info!("forecast persisted (written: {written})"),
                    Err(e) => log::warn!("failed to persist forecast: {e:#}"),
                },
                Command::ScheduleRefresh { at } => {
                    log::info!("next fetch at uptime {}s", at.seconds());
                }
            }
            None
        }

        /// Translates queued worker notifications into app events, without
        /// waiting. Restarts into setup mode when the stored network keeps
        /// failing.
        fn drain_network_events(&mut self) -> anyhow::Result<()> {
            while let Some(event) = self.network.as_ref().and_then(|n| n.handle.try_event()) {
                let entry = match &event {
                    NetworkEvent::Connected => self.trigger.handle(TriggerEvent::Connected),
                    NetworkEvent::Disconnected { .. } => {
                        self.trigger.handle(TriggerEvent::ConnectFailed)
                    }
                    _ => None,
                };
                if let Some(reason) = entry {
                    request_setup_and_restart(&mut self.storage, reason)?;
                }
                let event = match event {
                    NetworkEvent::Connected => Event::NetworkUp,
                    NetworkEvent::Disconnected { retry_in } => {
                        log::info!("Wi-Fi down; retrying in {retry_in:?}");
                        Event::NetworkDown
                    }
                    NetworkEvent::TimeSynchronized => match system_time() {
                        Some(time) => Event::ClockSynced(time),
                        None => {
                            log::warn!("system time out of range after SNTP sync");
                            continue;
                        }
                    },
                    NetworkEvent::Response { result, .. } => match result {
                        Ok(response) => {
                            let event = Event::from_http_response(response.status, &response.body);
                            if let Event::FetchFailed(failure) = &event {
                                log::warn!(
                                    "forecast rejected: HTTP {}, {failure:?}",
                                    response.status
                                );
                            }
                            event
                        }
                        // Already logged by the worker.
                        Err(_) => Event::FetchFailed(FetchFailure::Network),
                    },
                };
                self.dispatch(event);
            }
            Ok(())
        }
    }

    /// Current system time, set by SNTP.
    fn system_time() -> Option<Timestamp> {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        Timestamp::from_unix_seconds(i64::try_from(seconds).ok()?)
    }

    fn run_normal(
        board: Board,
        mut storage: Storage<NvsStore>,
        mut config: Config,
        modem: Modem,
        sysloop: EspSystemEventLoop,
        nvs: EspNvsPartition<NvsDefault>,
        boot: Instant,
    ) -> anyhow::Result<()> {
        // A storage failure must not keep the device from fetching anew.
        let cached = storage.load_forecast().unwrap_or_else(|e| {
            log::warn!("failed to load cached forecast: {e:#}");
            None
        });
        log::info!("cached forecast: {}", cached.is_some());

        let Board {
            display,
            mut backlight,
            mut buttons,
            ..
        } = board;
        let mut runtime = Runtime {
            app: App::new(),
            display,
            storage,
            network: None,
            trigger: EntryTrigger::new(),
            boot,
        };
        let mut power = DisplayPower::new(config.brightness(), config.active_hours());

        // Draw the first frame before turning the backlight on.
        runtime.dispatch(Event::Started { cached });
        let now = runtime.uptime();
        backlight.set(backlight_brightness(
            power.mode(runtime.local_hour(now), now),
        ))?;

        let url = open_meteo::forecast_url(config.location(), config.timezone().as_str());
        // Never logged.
        let credentials = WifiCredentials {
            ssid: config.wifi().ssid().into(),
            password: config.wifi().password().into(),
        };
        // Keep showing the cached forecast and handling buttons rather than
        // stopping the loop.
        runtime.network = match worker::spawn(modem, sysloop, Some(nvs), credentials) {
            Ok(handle) => Some(Network { handle, url }),
            Err(e) => {
                log::error!("network unavailable: {e:#}");
                None
            }
        };

        // A long press that enters setup mode is reported here once the
        // board reports how long a button is held.
        let mut next_tick = Instant::now() + TICK_INTERVAL;
        loop {
            let now = runtime.uptime();
            let hour = runtime.local_hour(now);

            // Outside active hours a short press first only wakes the
            // display. A cycles the screens; B cycles and saves brightness.
            for (button, event) in buttons.poll() {
                if event != ButtonEvent::ShortPress || power.press(hour, now) == PressOutcome::Woke
                {
                    continue;
                }
                match button {
                    Button::A => runtime.dispatch(Event::ButtonPressed),
                    Button::B => {
                        let level = power.cycle_brightness();
                        log::info!("brightness level {}", level.level());
                        config = config.with_brightness(level);
                        // `Storage` skips unchanged writes.
                        if let Err(e) = runtime.storage.save_config(&config) {
                            log::warn!("brightness not saved: {e:#}");
                        }
                    }
                }
            }

            // Only the backlight follows active hours; networking continues.
            let target: Brightness = backlight_brightness(power.mode(hour, now));
            if target != backlight.brightness() {
                backlight.set(target)?;
            }

            // Never block here: buttons must be polled every 10 ms.
            runtime.drain_network_events()?;

            let instant = Instant::now();
            if instant >= next_tick {
                next_tick = instant + TICK_INTERVAL;
                runtime.dispatch(Event::Tick);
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
