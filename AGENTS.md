# Weather Stick

A compact, always-on weather display for the M5StickS3 that provides essential weather information at a glance.

## Repository Layout

- `src/` — Firmware written in Rust using ESP-IDF. One package with a library (`src/lib.rs`) and the firmware binary (`src/main.rs`).
  - `app`, `config`, `setup`, `weather`, `display`, `storage` are platform-independent and must not use ESP-IDF crates; they compile and are tested on the host.
  - ESP-IDF code is gated with `#[cfg(target_os = "espidf")]`: `storage::nvs`, `network`'s ESP-IDF submodules (`network::backoff` and `network::sntp_status` are platform-independent), and `board`'s drivers (`board::m5sticks3`; `board::button` and `board::backlight` are platform-independent).
  - ESP-IDF crates are declared under `[target.'cfg(target_os = "espidf")'.dependencies]`.
- `tests/` — Host-side tests and fixtures.
- `examples/` — Host-only tools; `screenshots.rs` renders the README screenshots into `docs/images/`.
- `scripts/` — Helper scripts used by mise tasks and hk.
- `.github/workflows/` — CI; runs `mise run lint`, `mise run test`, and `mise run build` on pushes to `main` and pull requests; `release.yml` publishes the firmware image on `v*` tags and deploys the web installer to GitHub Pages.
- `docs/` — Project documentation. Keep relevant files up to date whenever system behavior changes.
  - `docs/web/` — Web installer page and ESP Web Tools manifest template; `scripts/build-site.sh` builds the GitHub Pages site from them on release.

## Commands

- `mise run setup` — Install the pinned Xtensa Rust toolchain via espup (run automatically by `build`, `test`, `lint`).
- `mise run build` — Build the firmware.
- `mise run test` — Run host-side tests without physical hardware.
- `mise run lint` — Check formatting and run linters.
- `mise run screenshots` — Render the README screenshots to `docs/images/` (rerun after changing a screen).
- `mise run flash` — Flash the firmware to the device.
- `mise run image -- <output.bin>` — Write the merged release image (bootloader, `partitions.csv`, app) and check it ends before NVS.
- `mise run monitor` — Monitor device serial output.

## Development Guidelines

- Follow the red-green-refactor TDD cycle.
- Use `git ai-commit` to create commits.
  - Always include a short, clear summary in English using the `--context` option.
