//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    use std::time::Duration;

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkRequest};
    use weather_stick::weather::model::Location;
    use weather_stick::weather::open_meteo;

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut board = weather_stick::board::Board::take()?;
    println!("{} started", weather_stick::app::NAME);

    // Development-only credentials until stored configuration lands (REC-17,
    // REC-18). Never logged.
    let (Some(ssid), Some(password)) = (
        option_env!("WEATHER_STICK_WIFI_SSID"),
        option_env!("WEATHER_STICK_WIFI_PASSWORD"),
    ) else {
        log::warn!("no Wi-Fi credentials configured; networking disabled");
        return Ok(());
    };
    let credentials = WifiCredentials {
        ssid: ssid.into(),
        password: password.into(),
    };

    let modem = board
        .take_modem()
        .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;
    let network = worker::spawn(
        modem,
        EspSystemEventLoop::take()?,
        Some(EspDefaultNvsPartition::take()?),
        credentials,
    )?;

    // Temporary smoke check: fetch one forecast on every (re)connection.
    // Refresh scheduling belongs to the application state issue.
    let url = open_meteo::forecast_url(Location::new(47.5615, -52.7126)?, "auto");
    loop {
        // Bounded wait so the loop can also serve display and buttons.
        match network.event_timeout(Duration::from_millis(100)) {
            Some(NetworkEvent::Connected) => {
                if let Err(e) = network.submit(NetworkRequest::Get { url: url.clone() }) {
                    log::warn!("forecast request not queued: {e:?}");
                }
            }
            Some(NetworkEvent::Response { result, .. }) => match result {
                Ok(response) => log::info!(
                    "forecast fetched: HTTP {}, {} bytes, clock synced: {}",
                    response.status,
                    response.body.len(),
                    network.is_time_synchronized()
                ),
                Err(e) => log::warn!("forecast fetch failed: {e:#}"),
            },
            Some(event) => log::info!("network event: {event:?}"),
            None => {}
        }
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
