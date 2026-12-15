# Weather Stick — Architecture

## 1. Architectural Goals

- Run autonomously on the M5StickS3.
- Require no dedicated backend or companion application.
- Keep hardware-specific code separate from application logic.
- Remain useful during temporary network failures.
- Support reproducible builds and host-side testing.

## 2. Technology Stack

| Component | Technology |
| --- | --- |
| Hardware | M5StickS3 (ESP32-S3) |
| Language | Rust |
| Runtime | ESP-IDF with Rust standard library |
| Hardware access | `esp-idf-hal` |
| Network and system services | `esp-idf-svc` |
| Display driver | `mipidsi` (ST7789) |
| Graphics | `embedded-graphics` |
| Serialization | `serde`, `serde_json` |
| Error handling | `anyhow` |
| Weather provider | Open-Meteo API |
| Time synchronization | SNTP |
| Build and flashing | Cargo, espup, espflash |
| Task runner | mise |

Use ESP-IDF rather than a bare-metal `no_std` runtime to simplify networking, TLS, storage, and system services. Pin compatible dependency and toolchain versions.

## 3. System Architecture

```mermaid
flowchart LR
    Weather[Open-Meteo API] -->|HTTPS| Network
    Time[SNTP service] --> Network
    subgraph Device[M5StickS3]
        Network[Network services] --> App[Application]
        App --> Store[Persistent storage]
        Store --> App
        App --> UI[Presentation]
        UI --> Board[Board abstraction]
        Board --> LCD[Display]
        Board -->|Button events| App
    end
```

The device retrieves forecasts directly from the weather provider. All application state, configuration, and presentation are managed locally.

## 4. Component Boundaries

- **Application:** Owns forecast state, refresh scheduling, screen selection, and recovery behavior.
- **Weather:** Retrieves and validates forecasts, converting provider-specific responses into domain models.
- **Presentation:** Transforms application state into display output, independently of networking and persistence.
- **Board:** Encapsulates display initialization, GPIO, buttons, backlight, and board-specific power management.
- **Network:** Manages Wi-Fi connectivity, HTTPS, and time synchronization.
- **Storage:** Persists configuration and the last valid forecast using ESP-IDF storage facilities.

Keep domain models and presentation decisions independent of ESP-IDF and provider-specific JSON structures. Avoid unnecessary abstractions or dependencies.

### Forecast Domain Model

`weather::model` defines the forecast types the rest of the firmware uses:

- `ForecastSnapshot`: `Location`, `Timezone` (IANA name and UTC offset), hourly entries, and a `WeeklyForecast`.
- `WeeklyForecast`: `DailyForecast`s (date, condition, high, low, precipitation probability).
- `HourlyForecast`: local time, condition, temperature, precipitation probability.
- `WeatherCondition`: clear, partly cloudy, cloudy, fog, drizzle, rain, snow, thunderstorm, unknown.

Constructors enforce invariants and return `ModelError` on violation:

- Probability is 0–100; temperatures are finite °C; high is not below low.
- Dates and times are valid calendar values in the location's timezone.
- Daily and hourly entries are strictly ascending (no duplicates).
- Latitude is within ±90, longitude within ±180, UTC offset within ±18 h; timezone name is not blank.

### Open-Meteo Parsing

`weather::open_meteo` builds the request URL and converts the response into a `ForecastSnapshot`. Its serde types are private; only `forecast_url`, `parse_forecast`, `condition_from_wmo`, and `ParseError` are public.

- Request: `forecast_days=7`, `forecast_hours=24`; daily `weather_code`, `temperature_2m_max`, `temperature_2m_min`, `precipitation_probability_max`; hourly `weather_code`, `temperature_2m`, `precipitation_probability`; timezone percent-encoded.
- WMO codes: 0–1 clear, 2 partly cloudy, 3 cloudy, 45/48 fog, 51–57 drizzle, 61–67 and 80–82 rain, 71–77 and 85–86 snow, 95–99 thunderstorm; other codes in 0–99 are unknown.
- Rejected (`ParseError`): invalid or truncated JSON, missing fields, wrong types, `{"error":true}` bodies, empty series, arrays whose length differs from `time`, `null` entries, weather codes outside 0–99, probabilities outside 0–100, temperatures outside −90–60 °C, malformed timestamps, and domain invariant violations.
- A response is converted completely or not at all; no partial forecast is returned.
- Fixtures live in `tests/fixtures/open_meteo/`; `scripts/record-open-meteo-fixtures.sh` re-records the valid ones.

### Forecast Freshness

`weather::freshness` classifies a forecast and selects what to show. Functions take the current time as `Option<Timestamp>`; `None` means the clock is not yet synchronized.

- `RetrievedForecast` holds a `ForecastSnapshot`, its successful retrieval time, and its validity end, tracked separately.
- Validity ends at the local midnight after the last daily entry; without daily entries, one hour after the last hourly entry; for an empty snapshot or an end outside the supported range (1970–9999 UTC), at retrieval.
- `Freshness`:
  - `Unavailable`: no forecast, or current time is at or past the validity end.
  - `Outdated`: retrieved more than `CURRENT_MAX_AGE_SECONDS` (3 h) ago.
  - `Current`: otherwise, including a clock behind the retrieval time.
  - `Unknown`: a cached forecast exists but the clock is unknown.
- Today's daily forecast and upcoming hourly entries (starting with the current hour) use the current time converted with the snapshot's UTC offset. With an unknown clock, the retrieval time is used instead.
- The UTC offset captured at fetch time applies to the whole forecast; DST transitions within the forecast period are not applied.

### Application State

`app::App` is an event-driven state machine with no side effects. The caller passes each `Event` with the monotonic `Uptime` and performs the returned `Command`s in order.

- Events: `Started { cached }`, `NetworkUp`, `NetworkDown`, `ClockSynced(Timestamp)`, `FetchSucceeded(ForecastSnapshot)`, `FetchFailed(Network | InvalidResponse)`, `ButtonPressed`, `Tick`.
- Commands: `Render(Screen)`, `StartFetch`, `PersistForecast(RetrievedForecast)`, `ScheduleRefresh { at }`.
- Startup renders the daily screen immediately, with or without a cached forecast; the first fetch is due at once.
- Wall-clock time is derived from the last `ClockSynced` plus elapsed uptime; the retrieval time of a fetched forecast comes from it.
- A fetch starts only when due, the network is up, the clock is synced, and no fetch is in flight. Results with no fetch in flight are ignored.
- Success replaces, persists, and renders the forecast; next fetch after `REFRESH_INTERVAL_SECONDS` (30 min).
- Failure (network or invalid response) keeps the last valid forecast; retry after 30 s, doubling per consecutive failure, capped at 15 min (`retry_delay_seconds`). Success resets the backoff.
- `ButtonPressed` cycles daily → hourly → weekly and renders.
- Any event re-renders when the freshness or the forecast's local hour changes, so labels and hourly entries stay current. It also re-renders when an outdated forecast's age reaches a new whole hour, and when the unavailable reason changes while the current screen shows no forecast (no valid forecast, or no entries left for that screen).
- `unavailable_reason()`, checked in order: `NoWifi` (network down), `NoTimeSync` (clock not synced), `FetchFailed` (at least one consecutive failure), `Fetching`.
- `Event::from_http_response(status, body)`: `FetchSucceeded` only for HTTP 200 with a body `open_meteo::parse_forecast` accepts; another status is `FetchFailed(Network)`, a rejected body `FetchFailed(InvalidResponse)`.

### Presentation

`display` draws screens onto any `embedded-graphics` `DrawTarget<Color = Rgb565>`; it never touches the display driver or ESP-IDF.

- Screen: 240×135, landscape (`display::SCREEN_SIZE`); each screen clears to `display::BACKGROUND` first.
- Daily screen (`display::daily::draw_daily`): condition icon and label on the left; high (▲), low (▼), and precipitation probability (drop) on the right in 2× magnified 9×15 bold text.
- Hourly screen (`display::hourly::draw_hourly`): the first 6 entries of the given hours in 40 px columns, each with time (`HH:MM`), half-size icon, temperature, and precipitation probability.
- Weekly screen (`display::weekly::draw_weekly`): the first 7 days in 34 px columns, each with weekday (`Date::weekday`), half-size icon, high, and low.
- Hourly and weekly screens leave columns blank when given fewer entries; extra entries are not drawn.
- Condition icons (`display::icon`) are drawn on a 64×64 grid; compact screens reuse them at 32×32 by downsampling.
- Temperatures are rounded to whole degrees and clamped to −999…999 on the daily screen and −99…99 on the hourly and weekly screens, so any value fits in its region.
- Each screen's `layout` module defines disjoint on-screen regions; host tests render into a framebuffer and assert nothing is drawn off screen or outside those regions.
- Forecast status (`display::status`), shared by every forecast screen:
  - `View::new(forecast, now)`: `Unavailable` without a forecast or past its validity; otherwise `Forecast` with an `Indicator` — `Outdated { age_seconds }`, `Unknown` (clock not synced), or none when current.
  - `draw_indicator` draws a clock icon and the age ("45m ago", "3h ago" under two days, "2d ago", capped at 99 d) or "Age unknown" in `status::layout::INDICATOR` (bottom left). Every screen's regions stay clear of it; hourly and weekly rows end above it.
  - `draw_unavailable` replaces the screen with a crossed-out cloud, "No forecast", and the reason: "No Wi-Fi", "Waiting for time sync", "Weather service error", or "Fetching forecast".
- Screen entry points take `(forecast, now, reason)` and apply the status: content plus indicator, or the unavailable screen.
  - `daily::draw_daily_screen`: `RetrievedForecast::today`.
  - `hourly::draw_hourly_screen`: `RetrievedForecast::upcoming_hours` from the current local hour.
  - `weekly::draw_weekly_screen`: `RetrievedForecast::upcoming_days` from the current local date.
  - Each shows the unavailable screen when its selection is empty (e.g. hourly entries ended while daily entries remain valid).
  - `display::draw_screen` dispatches an `app::Screen` to its entry point.
- Test pattern (`display::test_pattern::draw_test_pattern`) for hardware checks: 1-px white frame (panel offset), red/green/blue/yellow markers at top-left/top-right/bottom-left/bottom-right (rotation, mirroring), red-green-blue-cyan-yellow-white bars (color order, inversion), and a text label.

### Board

`board::Board::take()` owns the M5StickS3 peripherals and exposes `display`, `backlight`, and `buttons`; nothing else touches pins or drivers.

- Display: ST7789 via `mipidsi` on SPI2 at 40 MHz (MOSI G39, SCLK G40, CS G41, DC G45, RST G21). Native panel 135×240 at offset (52, 40), colors inverted, RGB order, rotated 90° to 240×135. `board::Display` is a `DrawTarget<Color = Rgb565>`.
- Backlight: LEDC PWM on G38, 5 kHz, 13-bit. Starts off so the uninitialized frame memory is never shown; draw first, then `Backlight::set`.
- Brightness (`board::backlight::Brightness`): 0–100 %, 0 = off, clamped above 100. Duty = `max * (p² + p) / 10100`: roughly quadratic (perceived brightness), exact at 0 and 100, at least 1 for any non-zero percentage.
- Buttons: A on G11, B on G12, active low with internal pull-ups. `Buttons::poll()` must be called at least every 10 ms.
- Debouncing (`board::button::Debouncer`): a level change is accepted after being stable for 20 ms. Each press produces exactly one event: `LongPress` once held 1 s (reported while held), otherwise `ShortPress` on release. A button held at boot produces no event for that press.
- Power: USB-powered, always on. ESP-IDF power management and tickless idle stay disabled (`sdkconfig.defaults`).
- PMIC (`board::pmic`, M5PM1 at I2C `0x6E`, 100 kHz, I2C1 SDA G47 / SCL G48): PM1 GPIO2 switches the LCD power rail, which is off after a full power loss. `Board::take` runs `pmic::power_on_lcd` before the LCD init, following M5GFX `sticks3_power_on`:
  - Poll the device ID (`0x00`, 2 bytes LE, expect `0x2050`) up to 20 times, 10 ms apart, while the PMIC wakes up.
  - Write I2C_CFG `0x09` = 0 (no I2C idle sleep); then read-modify-write GPIO_FUNC0 `0x16` &= !`0x30`, GPIO_MODE `0x10` |= `0x04`, GPIO_DRV `0x13` &= !`0x04`, GPIO_OUT `0x11` |= `0x04` (GPIO2 as push-pull output, high).
  - Read GPIO_OUT back and require bit `0x04`. Each register access is tried up to 3 times (transient NACKs).
  - Any failure (no acknowledge, wrong device ID, bus error, rail not set) fails `Board::take`; `main` logs it as a fatal error and restarts. Other PMIC settings stay at their defaults; the I2C driver is released after init.
- `Board::take_modem` hands the radio modem to the network worker once.

### Network

`network::worker::spawn` starts Wi-Fi and SNTP and runs a dedicated `network` thread that owns them and the HTTPS client. The application talks to it through `NetworkHandle`, whose methods never block indefinitely:

- `submit(NetworkRequest::Get { url })`: queues at most one request; returns `SubmitError::Busy` if one is pending.
- `try_event` / `event_timeout`: `Connected`, `Disconnected { retry_in }`, `TimeSynchronized`, `Response { url, result }`.
- `is_time_synchronized`: set by the SNTP callback on the first successful sync after boot.
- SNTP starts at spawn, before Wi-Fi is up, and is restarted (`esp_sntp_stop` + `esp_sntp_init`) on every successful Wi-Fi connect. Otherwise its offline retry backoff delays the first sync by tens of seconds; with the restart, a request goes out right after connecting (after lwIP's random startup delay of up to 5 s, `CONFIG_LWIP_SNTP_MAXIMUM_STARTUP_DELAY`).
- SNTP uses all four servers of `SntpConf::default()` (`0.pool.ntp.org` to `3.pool.ntp.org`); `CONFIG_LWIP_SNTP_MAX_SERVERS=4` in `sdkconfig.defaults` (lwIP's default of 1 drops the rest; a compile-time assert and a host test guard it). When a server does not answer within lwIP's 15 s receive timeout, lwIP tries the next one.
- While Wi-Fi is up and the clock is unsynchronized, the worker logs every 30 s (`network::sntp_status`, platform-independent, host-tested) each server's name, resolved address, and lwIP reachability bits, e.g. `0.pool.ntp.org (192.0.2.1) reach=00000000`.

Bounds:

- Wi-Fi: 15 s to associate, 15 s to obtain an IP address. The link is checked every 1 s; on loss the worker reconnects.
- HTTPS (`network::http::get`): `https://` only; certificate verified against the ESP-IDF certificate bundle, hostname checked; 10 s per connect/read; 30 s for the whole request; body capped at 32 KiB.
- While offline, requests fail immediately with an error response.

Backoff (`network::backoff`, platform-independent, host-tested):

- `BackoffPolicy::delay(n)`: zero for no failures, otherwise `initial × 2^(n−1)` capped at `max`; saturates instead of overflowing.
- `Backoff` counts consecutive failures; `record_success` resets to the initial delay.
- Wi-Fi reconnection (`RECONNECT_BACKOFF`) uses 2 s doubling up to 30 s, so the device reconnects within about 30 s (plus one attempt) after the access point returns.

Without a stored configuration, `main` boots into setup mode.

## 5. Runtime and Data Flow

1. Initialize the board and load local configuration and any cached forecast.
2. Render the cached forecast immediately, indicating its age or unknown freshness.
3. Connect to Wi-Fi and synchronize the system clock.
4. Retrieve daily and hourly forecasts over HTTPS.
5. Validate the response, update application state, and persist the valid forecast.
6. Refresh the display and continue periodic updates and button handling.

Network operations must not block display updates or user interaction indefinitely. Begin with a simple event-driven application and a bounded network worker; introduce additional concurrency only when needed.

`main` implements this with one event loop on the main thread plus the network worker thread:

- Boot: take the board, seed and load the configuration, and pick the boot mode (`setup::boot_mode`); setup mode is described under Configuration. In normal mode, load the cached forecast (a storage error counts as no cache), send `Started`, draw the first frame, then turn the backlight on per display power.
- Spawn the network worker for the stored Wi-Fi credentials and request `open_meteo::forecast_url` for the stored location and timezone. If the worker fails to start (logged), networking stays disabled and the screen shows "No Wi-Fi".
- Every 10 ms: poll the buttons, drain worker events with `try_event`, and send `Tick` once per second. Nothing in the loop waits on the network.
- Event mapping: outside active hours a short press first only wakes the display; otherwise a short press of A → `ButtonPressed` and of B cycles and saves the brightness level (long presses are unused); `Connected` → `NetworkUp`; `Disconnected` → `NetworkDown`; `TimeSynchronized` → `ClockSynced` with the system time; `Response` → `Event::from_http_response`, or `FetchFailed(Network)` on a transport error.
- Commands: `Render` → `display::draw_screen` on the panel; `StartFetch` → `NetworkHandle::submit` (a refused request becomes `FetchFailed(Network)`); `PersistForecast` → `Storage::save_forecast`; `ScheduleRefresh` is only logged, since the 1 s `Tick` reaches any due time. Render and persistence errors are logged and do not stop the loop.
- Display power uses the local hour from `App::wall_clock` and the UTC offset of the current forecast; until both are known the display stays on.
- `setup::EntryTrigger` watches `Connected`/`Disconnected`; when the stored network keeps failing, `main` requests setup mode and restarts.
- The cached forecast is not compared with the stored location; the configuration changes only through setup mode, which reboots.

### Configuration

Users configure Wi-Fi, forecast location, brightness, and active hours through an on-device SoftAP setup page; buttons also cycle brightness, and an optional gitignored build-time file seeds defaults for development. Settings persist in NVS. See [ADR 0001](adr/0001-device-configuration.md).

`config::Config` holds the validated settings; each field type rejects invalid input with `ConfigError`, which never contains the rejected value:

- `WifiCredentials`: SSID 1–32 bytes; password empty (open network), 8–63 printable ASCII characters, or 64 hex digits.
- `Location` (from `weather::model`): latitude ±90, longitude ±180.
- `TimezoneName`: IANA syntax only (`/`-separated parts of ASCII letters, digits, `_`, `-`, `+`; at most 64 bytes); the weather provider decides whether the zone exists.
- `Brightness`: level 1–5.
- `ActiveHours`: start and end hour 0–23, half-open `[start, end)`, may wrap past midnight; equal bounds mean always active.

`Debug` output of `WifiCredentials` and `Config` shows the password as `<redacted>`.

Display power (`app::display_power`) applies brightness and active hours to the backlight only; forecast refreshes and network recovery continue during inactive hours.

- `display_mode(local_hour, brightness, active_hours, woken)`: `On(brightness)` inside active hours or while the local hour is unknown (clock unsynced or no UTC offset yet); outside them `Dimmed` if woken, else `Off`.
- `backlight_brightness`: levels 1–5 → 10, 25, 45, 70, 100 %; `Dimmed` → 5 %; `Off` → 0 %.
- `DisplayPower::press`: while off, a press only wakes the display (`PressOutcome::Woke`) for `WAKE_DURATION_SECONDS` (30 s); while woken, a press is handled normally and restarts the wake.
- `DisplayPower::cycle_brightness`: 1 → 2 → … → 5 → 1. The caller saves `Config::with_brightness`; `Storage` skips unchanged writes. While dimmed, the new level applies from the next active period.

#### Build-time defaults (development only)

An optional `config.toml` in the repository root (gitignored; template: `config.example.toml`) seeds NVS on first boot.

- For the device target, `build.rs` sets `cfg(weather_stick_seed)` and `WEATHER_STICK_SEED_PATH` only when the file exists; `main` embeds it with `include_str!`. Builds without the file, including CI, contain no seed.
- While the file is absent, each firmware build recompiles the crate (a few seconds) so that creating the file is noticed. Host builds ignore the file.
- Building with the file prints a Cargo warning: the Wi-Fi password is in the image in plaintext; do not distribute such builds.
- At boot, `config::seed::seed_storage` runs only in builds with the file. It keeps any stored configuration entry, even one it cannot read (e.g. a newer format version); otherwise it parses and validates the file and saves it. To re-seed, erase NVS.
- Unknown, missing, or mistyped fields and invalid values are rejected; nothing is stored and the device enters setup mode. `SeedError` never contains values from the file (TOML parser messages are dropped because they quote the input).
- With no stored configuration after seeding, the device enters setup mode (REC-19; until then `main` logs a warning, keeps networking disabled, and shows "No Wi-Fi").

### Persistence

`storage::Storage` loads and saves the configuration and the last valid forecast on top of a `KeyValueStore` (byte blobs by key). The logic is host-tested with `storage::MemoryStore`; `storage::nvs::NvsStore` stores blobs in NVS namespace `weather_stick` (device only).

- Keys: `config`, `forecast`, `setup_request` (one-shot setup-mode request; see Setup Mode).
- Encoding: JSON envelope `{"version": 1, "data": ...}` (`storage::FORMAT_VERSION`). The forecast stores its retrieval time; validity is recomputed on load.
- Data that is not valid JSON, has another format version, or violates a domain invariant loads as `None`; only backend failures are errors. The next save overwrites it. Bump `FORMAT_VERSION` on any incompatible encoding change.
- Saves compare with the stored bytes and write only on change; they return whether a write happened. A newly fetched forecast always differs (new retrieval time), so each successful fetch writes once (~3 KB).
- `load_forecast` does not check the cached forecast against the current configuration; callers compare its location and timezone after a configuration change.
- The Wi-Fi password is stored in plaintext in NVS (flash encryption is not enabled).

#### Flash layout

The M5StickS3 has 8 MB of flash. `partitions.csv` defines the layout; espflash writes it as the partition table (`mise run flash`, `mise run image`), and `CONFIG_ESPTOOLPY_FLASHSIZE_8MB` makes the ESP-IDF build agree on the size.

| Range | Contents |
| --- | --- |
| `0x0`–`0x8000` | Bootloader |
| `0x8000`–`0x9000` | Partition table |
| `0x9000`–`0xA000` | `phy_init` |
| `0x10000`–`0x610000` | `factory` app (6 MB; the app is about 1.5 MB) |
| `0x610000`–`0x620000` | `nvs` (64 KB) |
| `0x620000`–`0x800000` | Unused |

NVS is after the app because the release image merges everything from `0x0` to the end of the app and is flashed at `0x0`; anything inside that range is overwritten with the image's `0xFF` padding. With NVS past `factory`, flashing a release keeps settings and the cached forecast. `tests/partition_table.rs` checks the order, overlaps, and the 8 MB limit; `scripts/check-image.sh` fails the release if the image reaches the NVS offset.

### Setup Mode

Entry/exit logic lives in `setup` (platform-independent, host-tested); `network::softap` runs the access point (device only).

- Boot (`setup::boot_mode`): setup mode when no configuration is stored (and no build-time credentials), or when a setup request is pending; otherwise normal operation.
- Runtime triggers (`setup::EntryTrigger`):
  - `CONNECT_RETRY_BUDGET` (5) consecutive failed connection attempts before the first successful connection since boot (at most ~3 min with the worker's timeouts and backoff). Later outages of a known-good network never enter setup mode, so the cached forecast stays on screen.
  - A button hold of at least `LONG_PRESS` (3 s). Not wired yet: `board::Buttons` reports a single `LongPress` after 1 s but not the hold duration, so `main` does not feed `TriggerEvent::ButtonHeld` yet.
- A runtime trigger writes the `setup_request` key and reboots; the next boot takes (clears) it and enters setup mode. Setup mode therefore always starts with the modem unused.
- SoftAP: WPA2-Personal, channel 1, at most 2 stations. SSID `WeatherStick-XXXX` (last two SoftAP MAC bytes in hex). The Wi-Fi driver gets no NVS partition, so the AP configuration is not persisted.
- Passphrase (`setup::Passphrase`): 12 characters from 31 unambiguous lowercase letters and digits (~59 bits), generated per session from `esp_random` with the SAR ADC entropy source enabled (RF is still off) and rejection sampling for uniformity. `Debug` redacts it; it is never logged.
- Session (`setup::SetupSession`): ends after `INACTIVITY_TIMEOUT_SECONDS` (10 min) without activity, or immediately after a successful save; the device then reboots. Activity is a station joining the SoftAP (station count polled every 1 s and rising); an idle associated station does not keep the session open. Every setup page request is also `Activity`; a successful save is `Saved`. After either exit, `main` waits 1 s so the reply reaches the browser, then reboots.
- Release builds strip `debug`/`trace` logs (`log` feature `release_max_level_info`) because esp-idf-svc logs Wi-Fi configurations, passwords included, at debug level.
- Any fatal error in `main` (normal or setup mode) is logged and followed by a restart after 10 s.
- Setup screen (`display::setup::draw_setup`): title, then SSID, passphrase, and page URL (`http://<SoftAP IP>`) with captions, centered; values longer than their region are clipped. `main` draws it at full brightness in setup mode; logs show the SSID and URL only.

### Setup Page

Form parsing and validation (`setup::form`) and HTML rendering and saving (`setup::page`) are platform-independent and host-tested. `network::setup_server` (device only) serves them on port 80 with `esp_http_server` and forwards request bodies unchanged.

- `GET /`: form prefilled from the stored configuration (defaults when none: brightness 3, active hours 0–0). The stored SSID is shown; the password input is always empty.
- `POST /` (`application/x-www-form-urlencoded`, at most `MAX_BODY_BYTES` = 2048, else 413): fields `ssid`, `password`, `latitude`, `longitude`, `timezone`, `brightness`, `active_start_hour`, `active_end_hour`. Values other than SSID and password are trimmed.
- Validation reports one inline error per invalid field (reply 400) and re-renders the submitted values, except the password, which is never echoed. Error messages never contain submitted values.
- Password retention: an empty password keeps the stored one only when the SSID is unchanged; with a new SSID (or nothing stored) it means an open network.
- On success the configuration is saved to NVS, a "Settings saved" page is returned (200), and the session ends with `Saved`, which reboots into normal operation.
- All replies send `Cache-Control: no-store`. Request bodies are never logged.
- `CONFIG_HTTPD_MAX_REQ_HDR_LEN` is raised to 1024: phone browsers exceed the 512-byte default, which fails with 431.

## 6. Reliability and Security

- Use HTTPS with certificate and hostname verification enabled.
- Apply bounded timeouts and exponential backoff to failed network operations.
- Preserve the last valid forecast when a request fails or returns invalid data.
- Track successful retrieval time and forecast validity separately.
- Respect the configured forecast location and timezone; distinguish stale forecasts from current ones.
- Store Wi-Fi credentials locally and never commit them to source control or expose them in logs.
- Avoid unnecessary flash writes; persist only changed configuration and successful forecast updates.
- Suspend or dim the display during configured inactive hours while preserving autonomous recovery.

## 7. Repository Structure

```text
weather-stick/
├── Cargo.toml
├── Cargo.lock
├── build.rs
├── rust-toolchain.toml
├── .cargo/config.toml
├── sdkconfig.defaults
├── mise.toml
├── hk.pkl
├── README.md
├── docs/
│   ├── prd.md
│   ├── architecture.md
│   ├── development.md
│   └── adr/
├── scripts/
├── src/
│   ├── lib.rs
│   ├── main.rs
│   ├── app.rs
│   ├── config.rs
│   ├── board.rs
│   ├── weather.rs
│   ├── display.rs
│   ├── network.rs
│   └── storage.rs
└── tests/
```

Expose consistent `mise run build`, `mise run flash`, `mise run monitor`, `mise run test`, and `mise run lint` tasks.

### Crate Layout

A single package with a library and a binary, split by `cfg` gating rather than separate crates:

- `src/lib.rs` (`weather_stick`) holds all modules. `app`, `config`, `setup`, `weather`, `display`, and `storage` are platform-independent and compile on every target.
- `board`, `network`, and `storage` compile everywhere but gate their ESP-IDF parts: `board::m5sticks3` (host keeps `board::button`, `board::backlight`), `network::{wifi, softap, setup_server, http, worker}` (host keeps `network::backoff`), and `storage::nvs`.
- `esp-idf-svc` and `esp-idf-hal` are target-specific dependencies, so host builds never compile ESP-IDF.
- `build.rs` emits ESP-IDF link settings only for the device target.
- `src/main.rs` is the firmware entry point; on the host it exits with an error.
- `.cargo/config.toml` defaults to `xtensa-esp32s3-espidf`. Host tests pass `--target <host triple>` explicitly (`mise run test`).

Rationale: keeps the §7 file layout in one crate while letting host tests cover domain and presentation logic. Revisit with a workspace if the gating becomes noisy.

### Toolchain

- Rust: the Xtensa `esp` toolchain from espup, version pinned by `ESP_RUST_TOOLCHAIN_VERSION` in `mise.toml`; `rust-toolchain.toml` selects it.
- espup and espflash are pinned in `mise.toml` `[tools]`; espflash uses per-platform `asset_pattern` because its release also ships `cargo-espflash`.
- ldproxy is pinned by `LDPROXY_VERSION` in `mise.toml` and installed by `mise run setup` with the `esp` toolchain. A mise `cargo:` tool would be installed before that toolchain exists and fail on `rust-toolchain.toml`.
- ESP-IDF version is pinned by `ESP_IDF_VERSION` in `.cargo/config.toml` and installed by `esp-idf-sys` into `~/.espressif` (shared across checkouts).

## 8. Testing Strategy

- Test forecast parsing, validation, freshness, timezone handling, and application state transitions on the host using recorded fixtures.
- Test presentation with an in-memory drawing target where practical.
- Run integration tests for network failure, invalid responses, and cached forecast recovery.
- Validate board initialization, display orientation, backlight, buttons, persistence, and reconnection on physical hardware.
- Run formatting, linting, host tests, and firmware build checks in CI.

## 9. Scope and Constraints

- Target the M5StickS3 exclusively for the initial release.
- Optimize for USB-powered, always-on operation before battery optimization.
- Avoid a dedicated backend, database server, or mobile application.
- Treat board-specific display initialization and power management as hardware integration work requiring physical-device verification.
