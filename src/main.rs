//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    use std::time::{Instant, SystemTime};

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use weather_stick::app::display_power::{backlight_brightness, DisplayPower, PressOutcome};
    use weather_stick::app::Uptime;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::Board;
    use weather_stick::display::test_pattern::draw_test_pattern;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkRequest};
    use weather_stick::storage::nvs::NvsStore;
    use weather_stick::storage::Storage;
    use weather_stick::weather::freshness::Timestamp;
    use weather_stick::weather::model::{Location, Timezone};
    use weather_stick::weather::open_meteo;

    const POLL_INTERVAL_MS: u32 = 10;

    /// Current local hour, or `None` until the clock is synchronized and
    /// the UTC offset is known from a fetched forecast.
    fn local_hour(clock_synced: bool, timezone: Option<&Timezone>) -> Option<u8> {
        if !clock_synced {
            return None;
        }
        let unix = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_secs();
        let now = Timestamp::from_unix_seconds(i64::try_from(unix).ok()?)?;
        Some(now.to_local(timezone?).hour())
    }

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let started = Instant::now();
    let mut board = Board::take()?;
    println!("{} started", weather_stick::app::NAME);

    let nvs = EspDefaultNvsPartition::take()?;
    let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
    let mut config = storage.load_config().unwrap_or_else(|e| {
        log::warn!("configuration not loaded: {e:#}");
        None
    });
    // Without a stored configuration: always on at full brightness.
    let mut power = config.as_ref().map_or_else(DisplayPower::default, |c| {
        DisplayPower::new(c.brightness(), c.active_hours())
    });

    // Hardware check until the application is wired up: show the test
    // pattern and log every button event. A short press of B cycles the
    // brightness; outside active hours any press first wakes the display.
    draw_test_pattern(&mut board.display).map_err(|e| anyhow::anyhow!("draw: {e:?}"))?;
    let mut timezone: Option<Timezone> = None;

    // Development-only credentials until stored configuration lands (REC-17,
    // REC-18). Never logged.
    let network = match (
        option_env!("WEATHER_STICK_WIFI_SSID"),
        option_env!("WEATHER_STICK_WIFI_PASSWORD"),
    ) {
        (Some(ssid), Some(password)) => {
            let modem = board
                .take_modem()
                .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;
            Some(worker::spawn(
                modem,
                EspSystemEventLoop::take()?,
                Some(nvs),
                WifiCredentials {
                    ssid: ssid.into(),
                    password: password.into(),
                },
            )?)
        }
        _ => {
            log::warn!("no Wi-Fi credentials configured; networking disabled");
            None
        }
    };

    // Temporary smoke check: fetch one forecast on every (re)connection.
    // Refresh scheduling belongs to the application state issue.
    // The stored location, if any, so active hours follow its local time.
    let location = match &config {
        Some(c) => c.location(),
        None => Location::new(47.5615, -52.7126)?,
    };
    let url = open_meteo::forecast_url(location, "auto");

    loop {
        let now = Uptime::from_seconds(started.elapsed().as_secs());
        let clock_synced = network.as_ref().is_some_and(|n| n.is_time_synchronized());
        let hour = local_hour(clock_synced, timezone.as_ref());

        for (button, event) in board.buttons.poll() {
            println!("button {button:?}: {event:?}");
            if event != ButtonEvent::ShortPress || power.press(hour, now) == PressOutcome::Woke {
                continue;
            }
            if button == Button::B {
                let level = power.cycle_brightness();
                println!("brightness level {}", level.level());
                if let Some(current) = config.take() {
                    let updated = current.with_brightness(level);
                    if let Err(e) = storage.save_config(&updated) {
                        log::warn!("brightness not saved: {e:#}");
                    }
                    config = Some(updated);
                } else {
                    log::warn!("no stored configuration; brightness not saved");
                }
            }
        }

        // Only the backlight follows active hours; networking continues.
        let target = backlight_brightness(power.mode(hour, now));
        if target != board.backlight.brightness() {
            board.backlight.set(target)?;
            println!("backlight {}%", target.percent());
        }

        // Never block here: buttons must be polled every 10 ms.
        if let Some(network) = &network {
            while let Some(event) = network.try_event() {
                match event {
                    NetworkEvent::Connected => {
                        if let Err(e) = network.submit(NetworkRequest::Get { url: url.clone() }) {
                            log::warn!("forecast request not queued: {e:?}");
                        }
                    }
                    NetworkEvent::Response { result, .. } => match result {
                        Ok(response) => {
                            log::info!(
                                "forecast fetched: HTTP {}, {} bytes, clock synced: {}",
                                response.status,
                                response.body.len(),
                                network.is_time_synchronized()
                            );
                            // The forecast's UTC offset gives the local hour
                            // for active hours.
                            match open_meteo::parse_forecast(&response.body) {
                                Ok(snapshot) => timezone = Some(snapshot.timezone().clone()),
                                Err(e) => log::warn!("forecast not parsed: {e}"),
                            }
                        }
                        Err(e) => log::warn!("forecast fetch failed: {e:#}"),
                    },
                    event => log::info!("network event: {event:?}"),
                }
            }
        }

        esp_idf_hal::delay::FreeRtos::delay_ms(POLL_INTERVAL_MS);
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
