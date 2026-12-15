# Building from source

How to build Weather Stick and install it on an M5StickS3. For device usage, see the [README](../README.md).

## Requirements

- macOS or Linux (x86-64 or ARM64).
- [git](https://git-scm.com/), [rustup](https://rustup.rs/), [mise](https://mise.jdx.dev/), and Python 3 (used by the ESP-IDF build).
- A USB-C data cable. On Linux, your user needs access to the serial device (usually the `dialout` or `uucp` group).

mise installs the pinned tools (espup, espflash, hk). `mise run setup` installs the pinned Xtensa Rust toolchain and ldproxy; `build`, `test`, and `lint` run it automatically. The first build also downloads ESP-IDF into `~/.espressif` and takes a while.

## Build and flash

```sh
git clone https://github.com/takai/m5-weather-stick.git
cd m5-weather-stick
mise trust
mise install
mise run flash      # builds the release firmware, then flashes it over USB
mise run monitor    # optional: show the device's serial log
```

After flashing, the device boots into setup mode; continue with [First-time setup](../README.md#first-time-setup).

## Commands

| Command | Purpose |
| --- | --- |
| `mise run setup` | Install the pinned Xtensa Rust toolchain via espup. |
| `mise run build` | Build the firmware (`target/xtensa-esp32s3-espidf/release/weather-stick`). |
| `mise run flash` | Build, then flash the firmware to the connected device. |
| `mise run monitor` | Monitor device serial output. |
| `mise run test` | Run host-side tests; no hardware needed. |
| `mise run lint` | Check formatting and run linters. |
| `mise run screenshots` | Render the README screenshots to `docs/images/`; no hardware needed. |

The screenshots are drawn by the firmware's own screen code (`examples/screenshots.rs`) with the Tokyo sample forecast in `tests/fixtures/open_meteo/`. Run `mise run screenshots` after changing a screen and commit the updated images.

## Development-only defaults

To skip the setup page during development, copy `config.example.toml` to `config.toml` (gitignored) and edit it. When the file exists at build time, its settings are stored on first boot if the device has no configuration. The Wi-Fi password is embedded in the firmware in plaintext: do not distribute such builds. Details: [architecture](architecture.md#build-time-defaults-development-only).

## Releasing

1. Bump `version` in `Cargo.toml` (and `Cargo.lock`, via `mise run build`) and merge the change to `main`.
2. Tag that commit on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

The tag push runs `.github/workflows/release.yml`. It fails if the tag is not `v` + the `Cargo.toml` version, if the tagged commit is not on `main`, or if `config.toml` is present or embedded in the build. Otherwise it runs lint, test, and build, then creates a GitHub Release with generated notes (a prerelease if the version has a `-` suffix, such as `0.2.0-rc.1`) and attaches:

- `weather-stick-X.Y.Z.bin`: bootloader, partition table, and app merged into one image, flashed at offset `0x0` (`espflash write-bin 0x0 weather-stick-X.Y.Z.bin`).
- `weather-stick-X.Y.Z.bin.sha256`: its checksum (`sha256sum -c weather-stick-X.Y.Z.bin.sha256`).

The image is also uploaded as the workflow artifact `firmware`. The device prints `Weather Stick X.Y.Z started` at boot.

## Resetting stored settings

Stored settings and the cached forecast live in flash and survive reflashing. To erase them (the device then boots into setup mode, or re-seeds from `config.toml`):

```sh
espflash erase-flash
mise run flash
```
