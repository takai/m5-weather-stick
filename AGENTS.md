# Weather Stick

A compact, always-on weather display for the M5StickS3 that provides essential weather information at a glance.

## Repository Layout

- `src/` — Firmware written in Rust using ESP-IDF.
- `tests/` — Host-side tests and fixtures.
- `docs/` — Project documentation. Keep relevant files up to date whenever system behavior changes.

## Commands

- `mise run build` — Build the firmware.
- `mise run test` — Run host-side tests without physical hardware.
- `mise run lint` — Check formatting and run linters.
- `mise run flash` — Flash the firmware to the device.
- `mise run monitor` — Monitor device serial output.

## Development Guidelines

- Follow the red-green-refactor TDD cycle.
- Use `git ai-commit` to create commits.
  - Always include a short, clear summary in English using the `--context` option.
