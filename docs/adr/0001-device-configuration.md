# ADR 0001: Device Configuration Mechanism

- Status: Proposed
- Date: 2026-12-12
- Issue: REC-11

## Context

PRD §5.5 requires users to configure the forecast location, Wi-Fi credentials, display brightness, and active display hours.

Constraints:

- No companion app or dedicated backend (PRD §6). This rules out ESP-IDF BLE/SoftAP provisioning, which expects a vendor phone app.
- Wi-Fi credentials must never be committed to source control or written to logs (`architecture.md` §6).
- The M5StickS3 has a small screen and only a few buttons; entering text on the device is impractical.
- Persistent configuration lives in local storage (`architecture.md` §4), i.e. ESP-IDF NVS.

## Options

| Option | Effort | User experience | Security |
| --- | --- | --- | --- |
| A. Build-time (env vars or a gitignored config file compiled in) | Low | Any change needs a toolchain, rebuild, and reflash. Unusable for non-developers. | Credentials sit in plaintext in the firmware image; risk of committing the config file. |
| B. USB serial console | Low–medium | Needs a computer, cable, and terminal; command syntax to learn. Works without Wi-Fi. | Physical access only. Input must not be echoed or logged. |
| C. On-device SoftAP with a web page | Medium–high (HTTP server, form handling, setup mode, DNS redirect optional) | Any phone or laptop browser; no tools. Best fit for the PRD. | Setup traffic is local only. AP must be WPA2-protected and time-limited; page must never return the stored password. |
| D. Combination | Sum of chosen parts | Best of each part | Depends on parts |

## Decision

Adopt option D:

1. **SoftAP setup page (primary).** Configure all four settings from a browser. Settings are validated and stored in NVS.
2. **Buttons for brightness.** A button press cycles through brightness levels without entering setup mode. Active hours stay in the web page.
3. **Build-time defaults (development only).** An optional, gitignored `config.toml` seeds NVS on first boot when it is empty. Release builds do not require it.

A serial console is not adopted: it duplicates the web page and adds a second input surface to secure.

### Setup mode rules

- Enter automatically when no Wi-Fi credentials are stored or the stored network fails to connect after the retry budget; enter manually with a long button press.
- AP uses WPA2 with a random passphrase generated per session and shown on screen with the SSID.
- Setup mode exits after 10 minutes of inactivity or after a successful save, then reboots into normal operation.
- The page shows the stored SSID but never the stored password; an empty password field keeps the current one.
- Location is entered as latitude/longitude; timezone is an IANA name. No geocoding service (keeps the device dependent on Open-Meteo only).
- Logs never contain the Wi-Fi password or the AP passphrase.

## Consequences

- Highest implementation effort of the options, but the only one that lets a non-developer reconfigure the device.
- Configuration model, validation, and form parsing must be host-testable, independent of ESP-IDF.
- The display needs a setup-mode screen (SSID, passphrase, address).
- `config.toml` must be listed in `.gitignore` before the build-time defaults land.

## Follow-up work

1. REC-17: Configuration model, validation, and NVS persistence.
2. REC-18: Development-only build-time defaults from a gitignored `config.toml`.
3. REC-19: SoftAP setup mode and setup screen.
4. REC-20: Setup web page: form, validation errors, save, reboot.
5. REC-21: Brightness button cycling and active-hours scheduling.
