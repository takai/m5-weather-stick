//! HTTP server for the setup page (ADR 0001). ESP-IDF only.
//!
//! Moves bytes between `esp_http_server` and [`crate::setup::page`], which
//! does all parsing, validation, rendering, and saving. Request bodies are
//! never logged: they contain the Wi-Fi password.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use anyhow::anyhow;
use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write;

use crate::setup::form::MAX_BODY_BYTES;
use crate::setup::page::{self, PostReply};
use crate::storage::nvs::NvsStore;
use crate::storage::Storage;

/// Handler task stack. Rendering and the NVS write need more than the
/// ESP-IDF default of 4096 bytes.
const STACK_SIZE: usize = 10 * 1024;

const HTML: (&str, &str) = ("Content-Type", "text/html; charset=utf-8");
const NO_STORE: (&str, &str) = ("Cache-Control", "no-store");

/// What the setup page reports to the setup-mode loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageEvent {
    /// A request was handled.
    Activity,
    /// A valid configuration was saved and the reply sent.
    Saved,
}

/// Running setup page server on port 80. Stops when dropped.
pub struct SetupServer {
    _server: EspHttpServer<'static>,
}

impl SetupServer {
    /// Serves `GET /` (the form) and `POST /` (submission). Reports every
    /// request and successful saves on `events`.
    pub fn start(
        storage: Arc<Mutex<Storage<NvsStore>>>,
        events: Sender<PageEvent>,
    ) -> anyhow::Result<Self> {
        let mut server = EspHttpServer::new(&Configuration {
            stack_size: STACK_SIZE,
            ..Default::default()
        })?;

        let get_storage = storage.clone();
        let get_events = events.clone();
        server.fn_handler("/", Method::Get, move |req| -> anyhow::Result<()> {
            let _ = get_events.send(PageEvent::Activity);
            let html = page::get(&mut *lock(&get_storage)?)?;
            req.into_response(200, None, &[HTML, NO_STORE])?
                .write_all(html.as_bytes())?;
            Ok(())
        })?;

        server.fn_handler("/", Method::Post, move |mut req| -> anyhow::Result<()> {
            let _ = events.send(PageEvent::Activity);
            let body = read_body(&mut req)?;
            let reply = page::post(&mut *lock(&storage)?, &body)?;
            req.into_response(reply.status(), None, &[HTML, NO_STORE])?
                .write_all(reply.html().as_bytes())?;
            if matches!(reply, PostReply::Saved(_)) {
                let _ = events.send(PageEvent::Saved);
            }
            Ok(())
        })?;

        Ok(Self { _server: server })
    }
}

fn lock(
    storage: &Mutex<Storage<NvsStore>>,
) -> anyhow::Result<std::sync::MutexGuard<'_, Storage<NvsStore>>> {
    storage.lock().map_err(|_| anyhow!("storage lock poisoned"))
}

/// Reads at most `MAX_BODY_BYTES + 1` bytes, enough for
/// [`page::post`] to reject oversized bodies without buffering them.
fn read_body(req: &mut Request<&mut EspHttpConnection<'_>>) -> anyhow::Result<Vec<u8>> {
    let limit = MAX_BODY_BYTES + 1;
    let expected = req
        .connection()
        .header("Content-Length")
        .and_then(|len| len.parse::<usize>().ok())
        .map_or(limit, |len| len.min(limit));
    let mut body = vec![0; expected];
    let mut filled = 0;
    while filled < expected {
        let read = req.read(&mut body[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    body.truncate(filled);
    Ok(body)
}
