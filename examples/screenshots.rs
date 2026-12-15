//! Renders every screen with sample data and writes the README screenshots
//! to `docs/images/`. Host only: run with `mise run screenshots`.
//!
//! The screens are drawn by the same code as on the device, onto an
//! in-memory framebuffer, so the images match the panel pixel for pixel
//! (without the panel's own colors and bezel).

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use weather_stick::app::{Screen, UnavailableReason};
use weather_stick::display::draw_screen;
use weather_stick::display::setup::{draw_setup, SetupInfo};
use weather_stick::display::snapshot::Snapshot;
use weather_stick::display::SCREEN_SIZE;
use weather_stick::setup::ap_ssid;
use weather_stick::weather::freshness::{RetrievedForecast, Timestamp};
use weather_stick::weather::open_meteo::parse_forecast;

/// Each panel pixel becomes a square of this size, for legibility.
const SCALE: u32 = 2;

/// 2026-12-12T14:00 in Tokyo, when the sample forecast was retrieved; its
/// hourly entries start at this hour.
const RETRIEVED_AT: i64 = 1_797_051_600;
/// 30 minutes after retrieval: the forecast is fresh.
const NOW: i64 = RETRIEVED_AT + 30 * 60;
/// 4 hours after retrieval: the forecast is shown as outdated.
const LATER: i64 = RETRIEVED_AT + 4 * 3600;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let body = fs::read(root.join("tests/fixtures/open_meteo/tokyo.json"))?;
    let forecast = RetrievedForecast::new(parse_forecast(&body)?, timestamp(RETRIEVED_AT));
    let out = root.join("docs/images");
    fs::create_dir_all(&out)?;

    for (name, screen) in [
        ("daily", Screen::Daily),
        ("hourly", Screen::Hourly),
        ("weekly", Screen::Weekly),
    ] {
        let mut snapshot = Snapshot::new();
        draw_screen(
            &mut snapshot,
            screen,
            Some(&forecast),
            Some(timestamp(NOW)),
            UnavailableReason::Fetching,
        )?;
        save(&snapshot, &out, name)?;
    }

    let mut snapshot = Snapshot::new();
    draw_screen(
        &mut snapshot,
        Screen::Daily,
        Some(&forecast),
        Some(timestamp(LATER)),
        UnavailableReason::FetchFailed,
    )?;
    save(&snapshot, &out, "outdated")?;

    let mut snapshot = Snapshot::new();
    draw_screen(
        &mut snapshot,
        Screen::Daily,
        None,
        None,
        UnavailableReason::NoWifi,
    )?;
    save(&snapshot, &out, "no-forecast")?;

    // Sample values; on the device the passphrase is random for each session.
    let ssid = ap_ssid([0, 0, 0, 0, 0xAB, 0x0F]);
    let mut snapshot = Snapshot::new();
    draw_setup(
        &mut snapshot,
        &SetupInfo {
            ssid: &ssid,
            passphrase: "k7m2q9xr4tbw",
            address: "http://192.168.71.1",
        },
    )?;
    save(&snapshot, &out, "setup")?;

    Ok(())
}

fn timestamp(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_seconds(unix_seconds).expect("sample time is in range")
}

fn save(snapshot: &Snapshot, dir: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let path: PathBuf = dir.join(format!("screen-{name}.png"));
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(&path)?),
        SCREEN_SIZE.width * SCALE,
        SCREEN_SIZE.height * SCALE,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()?
        .write_image_data(&snapshot.to_rgb8(SCALE))?;
    println!("wrote {}", path.display());
    Ok(())
}
