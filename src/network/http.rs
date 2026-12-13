//! HTTPS GET with certificate and hostname verification. ESP-IDF only.

use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use esp_idf_svc::http::client::{Configuration, EspHttpConnection};
use esp_idf_svc::http::Method;

/// Timeout for connecting and for each socket read or write.
pub const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum time for a whole request, including reading the body.
pub const REQUEST_DEADLINE: Duration = Duration::from_secs(30);
/// Largest accepted response body. Open-Meteo forecasts are a few KiB.
pub const MAX_BODY_BYTES: usize = 32 * 1024;

/// A completed HTTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Performs an HTTPS GET. The server certificate is verified against the
/// ESP-IDF certificate bundle and its name against the URL host.
pub fn get(url: &str) -> anyhow::Result<HttpResponse> {
    if !url.starts_with("https://") {
        bail!("only https:// URLs are allowed");
    }
    let started = Instant::now();
    let mut conn = EspHttpConnection::new(&Configuration {
        timeout: Some(IO_TIMEOUT),
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        use_global_ca_store: false,
        ..Default::default()
    })?;

    conn.initiate_request(Method::Get, url, &[("Accept", "application/json")])
        .context("HTTPS request failed")?;
    conn.initiate_response().context("HTTPS response failed")?;
    let status = conn.status();

    let mut body = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        if started.elapsed() > REQUEST_DEADLINE {
            bail!("HTTPS request exceeded {}s", REQUEST_DEADLINE.as_secs());
        }
        let n = conn.read(&mut buf).context("reading HTTPS body failed")?;
        if n == 0 {
            break;
        }
        if body.len() + n > MAX_BODY_BYTES {
            bail!("HTTPS body exceeds {MAX_BODY_BYTES} bytes");
        }
        body.extend_from_slice(&buf[..n]);
    }
    Ok(HttpResponse { status, body })
}
