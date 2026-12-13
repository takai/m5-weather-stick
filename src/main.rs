//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use weather_stick::board::backlight::Brightness;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::Board;
    use weather_stick::display::test_pattern::draw_test_pattern;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkRequest};
    use weather_stick::weather::model::Location;
    use weather_stick::weather::open_meteo;

    /// Brightness levels cycled by a short press of button A.
    const LEVELS: [u8; 4] = [100, 50, 10, 0];
    const POLL_INTERVAL_MS: u32 = 10;

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut board = Board::take()?;
    println!("{} started", weather_stick::app::NAME);

    // Hardware check until the application is wired up: show the test
    // pattern, log every button event, and cycle brightness with button A.
    draw_test_pattern(&mut board.display).map_err(|e| anyhow::anyhow!("draw: {e:?}"))?;
    let mut level = 0;
    board
        .backlight
        .set(Brightness::from_percent(LEVELS[level]))?;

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
                Some(EspDefaultNvsPartition::take()?),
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
    let url = open_meteo::forecast_url(Location::new(47.5615, -52.7126)?, "auto");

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
        if let Some(network) = &network {
            while let Some(event) = network.try_event() {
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
