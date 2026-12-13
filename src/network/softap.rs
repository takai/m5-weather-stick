//! WPA2 SoftAP for setup mode (ADR 0001). ESP-IDF only.

use std::net::Ipv4Addr;

use anyhow::{anyhow, Context};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::sys::{esp, esp_wifi_ap_get_sta_list, wifi_sta_list_t};
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, Configuration, EspWifi, WifiDeviceId,
};

use crate::setup::{ap_ssid, Passphrase};

/// Wi-Fi channel of the SoftAP.
const CHANNEL: u8 = 1;
/// One phone at a time is enough for setup; a second slot allows a retry
/// while a stale association times out.
const MAX_CONNECTIONS: u16 = 2;

/// Running SoftAP. Stops when dropped.
pub struct SoftAp {
    inner: BlockingWifi<EspWifi<'static>>,
    ssid: String,
}

impl SoftAp {
    /// Starts a WPA2 SoftAP named after the SoftAP MAC address
    /// ([`ap_ssid`]) and protected by `passphrase`.
    ///
    /// No NVS partition is given to the driver, so the passphrase is never
    /// written to flash.
    pub fn start(
        modem: Modem,
        sysloop: EspSystemEventLoop,
        passphrase: &Passphrase,
    ) -> anyhow::Result<Self> {
        let esp_wifi = EspWifi::new(modem, sysloop.clone(), None)?;
        let ssid = ap_ssid(esp_wifi.get_mac(WifiDeviceId::Ap)?);
        let mut inner = BlockingWifi::wrap(esp_wifi, sysloop)?;
        inner.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
            ssid: ssid
                .as_str()
                .try_into()
                .map_err(|_| anyhow!("SoftAP SSID is longer than 32 bytes"))?,
            password: passphrase
                .as_str()
                .try_into()
                .map_err(|_| anyhow!("SoftAP passphrase is longer than 64 bytes"))?,
            auth_method: AuthMethod::WPA2Personal,
            channel: CHANNEL,
            max_connections: MAX_CONNECTIONS,
            ..Default::default()
        }))?;
        inner.start()?;
        inner
            .wait_netif_up()
            .context("SoftAP interface did not come up")?;
        Ok(Self { inner, ssid })
    }

    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    /// IPv4 address of the device on the SoftAP network.
    pub fn address(&self) -> anyhow::Result<Ipv4Addr> {
        Ok(self.inner.wifi().ap_netif().get_ip_info()?.ip)
    }

    /// Number of stations currently associated with the SoftAP.
    pub fn station_count(&self) -> anyhow::Result<usize> {
        let mut list = wifi_sta_list_t::default();
        // SAFETY: `list` is a valid, writable `wifi_sta_list_t`, and the
        // SoftAP is started for as long as `self` exists.
        esp!(unsafe { esp_wifi_ap_get_sta_list(&mut list) })?;
        Ok(usize::try_from(list.num).unwrap_or(0))
    }
}
