//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    use std::time::Duration;

    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::nvs::EspDefaultNvsPartition;
    use weather_stick::network::wifi::WifiCredentials;
    use weather_stick::network::worker::{self, NetworkEvent, NetworkRequest};
    use weather_stick::storage::nvs::NvsStore;
    use weather_stick::storage::Storage;
    use weather_stick::weather::open_meteo;

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut board = weather_stick::board::Board::take()?;
    println!("{} started", weather_stick::app::NAME);

    let nvs = EspDefaultNvsPartition::take()?;
    let mut storage = Storage::new(NvsStore::new(nvs.clone())?);
    // Development-only defaults from the gitignored `config.toml` (ADR 0001),
    // embedded by build.rs only when the file exists, so builds without it
    // carry no seed or TOML parser. Outcomes and errors never contain
    // configuration values.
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
    let Some(config) = storage.load_config()? else {
        // Setup mode (SoftAP page) lands in REC-19.
        log::warn!("no configuration stored; entering setup mode");
        return Ok(());
    };
    let credentials = WifiCredentials {
        ssid: config.wifi().ssid().into(),
        password: config.wifi().password().into(),
    };

    let modem = board
        .take_modem()
        .ok_or_else(|| anyhow::anyhow!("modem already taken"))?;
    let network = worker::spawn(modem, EspSystemEventLoop::take()?, Some(nvs), credentials)?;

    // Temporary smoke check: fetch one forecast on every (re)connection.
    // Refresh scheduling belongs to the application state issue.
    let url = open_meteo::forecast_url(config.location(), config.timezone().as_str());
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
