//! Wi-Fi station connection with bounded waits. ESP-IDF only.

use std::fmt;
use std::time::Duration;

use anyhow::{anyhow, Context};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};

/// Maximum time to wait for association with the access point.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Maximum time to wait for an IP address after association.
pub const NETIF_UP_TIMEOUT: Duration = Duration::from_secs(15);

/// Station credentials. `Debug` never prints the password.
#[derive(Clone)]
pub struct WifiCredentials {
    pub ssid: String,
    pub password: String,
}

impl fmt::Debug for WifiCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WifiCredentials")
            .field("ssid", &self.ssid)
            .field("password", &"<redacted>")
            .finish()
    }
}

/// Wi-Fi station driver.
pub struct Wifi {
    inner: BlockingWifi<EspWifi<'static>>,
}

impl Wifi {
    /// Configures and starts the station interface without connecting.
    pub fn new(
        modem: Modem,
        sysloop: EspSystemEventLoop,
        nvs: Option<EspDefaultNvsPartition>,
        credentials: &WifiCredentials,
    ) -> anyhow::Result<Self> {
        let esp_wifi = EspWifi::new(modem, sysloop.clone(), nvs)?;
        let mut inner = BlockingWifi::wrap(esp_wifi, sysloop)?;
        inner.set_configuration(&Configuration::Client(client_configuration(credentials)?))?;
        inner.start()?;
        Ok(Self { inner })
    }

    /// Connects and waits for an IP address, each step bounded by a timeout.
    pub fn connect(&mut self) -> anyhow::Result<()> {
        // Drop any half-open association left over from a previous attempt.
        let _ = self.inner.wifi_mut().disconnect();
        self.inner.wifi_mut().connect()?;
        let wifi = &self.inner;
        wifi.wifi_wait_while(
            || wifi.wifi().is_connected().map(|c| !c),
            Some(CONNECT_TIMEOUT),
        )
        .context("Wi-Fi association timed out")?;
        wifi.ip_wait_while(|| wifi.wifi().is_up().map(|up| !up), Some(NETIF_UP_TIMEOUT))
            .context("timed out waiting for an IP address")?;
        Ok(())
    }

    /// Whether the station is associated and has an IP address.
    pub fn is_up(&self) -> bool {
        self.inner.is_up().unwrap_or(false)
    }
}

fn client_configuration(credentials: &WifiCredentials) -> anyhow::Result<ClientConfiguration> {
    let auth_method = if credentials.password.is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    };
    Ok(ClientConfiguration {
        ssid: credentials
            .ssid
            .as_str()
            .try_into()
            .map_err(|_| anyhow!("SSID is longer than 32 bytes"))?,
        password: credentials
            .password
            .as_str()
            .try_into()
            .map_err(|_| anyhow!("Wi-Fi password is longer than 64 bytes"))?,
        auth_method,
        ..Default::default()
    })
}
