//! Firmware entry point for the M5StickS3.
//!
//! Runs the flow in `docs/architecture.md` §5: a single event loop feeds
//! board, network, and timer events to `app::App` and performs the returned
//! commands. All network work happens on the bounded network worker, so the
//! loop never waits for it and keeps polling buttons every 10 ms.

#[cfg(target_os = "espidf")]
mod firmware {
    use std::collections::VecDeque;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use weather_stick::app::{App, Command, Event, FetchFailure, Uptime};
    use weather_stick::board::backlight::Brightness;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::{Board, Display};
    use weather_stick::display::draw_screen;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkHandle, NetworkRequest};
    use weather_stick::storage::nvs::NvsStore;
    use weather_stick::storage::Storage;
    use weather_stick::weather::freshness::Timestamp;
    use weather_stick::weather::open_meteo;

    /// Buttons must be polled at least every 10 ms (`board::Buttons::poll`).
    const POLL_INTERVAL_MS: u32 = 10;
    /// Interval of `Event::Tick`. Refresh times and on-screen labels have
    /// whole-second resolution, so ticking every second covers both.
    const TICK_INTERVAL: Duration = Duration::from_secs(1);
    /// Fixed until active hours and configured brightness land (REC-16).
    const BRIGHTNESS_PERCENT: u8 = 100;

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
        boot: Instant,
    }

    impl Runtime {
        fn uptime(&self) -> Uptime {
            Uptime::from_seconds(self.boot.elapsed().as_secs())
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
        /// waiting.
        fn drain_network_events(&mut self) {
            while let Some(event) = self.network.as_ref().and_then(|n| n.handle.try_event()) {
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
        }
    }

    /// Current system time, set by SNTP.
    fn system_time() -> Option<Timestamp> {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        Timestamp::from_unix_seconds(i64::try_from(seconds).ok()?)
    }

    pub fn main() -> anyhow::Result<()> {
        esp_idf_svc::sys::link_patches();
        esp_idf_svc::log::EspLogger::initialize_default();

        let boot = Instant::now();
        let mut board = Board::take()?;
        println!("{} started", weather_stick::app::NAME);

        let nvs = EspDefaultNvsPartition::take()?;
        let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
        // Development-only defaults from the gitignored `config.toml` (ADR
        // 0001), embedded by build.rs only when the file exists, so builds
        // without it carry no seed or TOML parser. Outcomes and errors never
        // contain configuration values.
        #[cfg(weather_stick_seed)]
        {
            use weather_stick::config::seed::{self, SeedOutcome};
            const SEED: &str = include_str!(env!("WEATHER_STICK_SEED_PATH"));
            match seed::seed_storage(&mut storage, Some(SEED))? {
                SeedOutcome::Seeded => log::info!("configuration seeded from config.toml"),
                SeedOutcome::Rejected(e) => log::warn!("config.toml ignored: {e}"),
                SeedOutcome::NotProvided | SeedOutcome::AlreadyConfigured => {}
            }
        }

        let config = storage.load_config()?;
        // A storage failure must not keep the device from fetching anew.
        let cached = storage.load_forecast().unwrap_or_else(|e| {
            log::warn!("failed to load cached forecast: {e:#}");
            None
        });
        log::info!("cached forecast: {}", cached.is_some());

        // Taken before `board.display` moves into the runtime.
        let modem = board.take_modem();
        let mut runtime = Runtime {
            app: App::new(),
            display: board.display,
            storage,
            network: None,
            boot,
        };
        // Draw the first frame before turning the backlight on.
        runtime.dispatch(Event::Started { cached });
        board
            .backlight
            .set(Brightness::from_percent(BRIGHTNESS_PERCENT))?;

        runtime.network = match config {
            Some(config) => {
                let url = open_meteo::forecast_url(config.location(), config.timezone().as_str());
                let credentials = WifiCredentials {
                    ssid: config.wifi().ssid().into(),
                    password: config.wifi().password().into(),
                };
                let spawned = modem
                    .ok_or_else(|| anyhow::anyhow!("modem already taken"))
                    .and_then(|modem| {
                        worker::spawn(modem, EspSystemEventLoop::take()?, Some(nvs), credentials)
                    });
                // Keep showing the cached forecast and handling buttons
                // rather than stopping the loop.
                match spawned {
                    Ok(handle) => Some(Network { handle, url }),
                    Err(e) => {
                        log::error!("network unavailable: {e:#}");
                        None
                    }
                }
            }
            None => {
                // Setup mode (SoftAP page) lands in REC-19; until then the
                // screen keeps showing "No Wi-Fi".
                log::warn!("no configuration stored; networking disabled until setup");
                None
            }
        };

        let mut next_tick = Instant::now() + TICK_INTERVAL;
        loop {
            // Button A cycles the screens; B and long presses are reserved
            // for brightness (REC-21) and setup mode (REC-19).
            let pressed = board
                .buttons
                .poll()
                .filter(|&event| event == (Button::A, ButtonEvent::ShortPress))
                .count();
            for _ in 0..pressed {
                runtime.dispatch(Event::ButtonPressed);
            }

            // Never block here: buttons must be polled every 10 ms.
            runtime.drain_network_events();

            let now = Instant::now();
            if now >= next_tick {
                next_tick = now + TICK_INTERVAL;
                runtime.dispatch(Event::Tick);
            }

            esp_idf_hal::delay::FreeRtos::delay_ms(POLL_INTERVAL_MS);
        }
    }
}

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    firmware::main()
}

#[cfg(not(target_os = "espidf"))]
fn main() {
    eprintln!(
        "{} firmware only runs on ESP-IDF; use `mise run test` for host tests.",
        weather_stick::app::NAME
    );
    std::process::exit(1);
}
