# Weather Stick

Weather Stick turns an M5StickS3 into a small, always-on weather display. It shows today's weather, the next few hours, and the week ahead, so you can decide what to wear and whether to take an umbrella without picking up your phone.

Forecasts come from [Open-Meteo](https://open-meteo.com/) and refresh automatically every 30 minutes. No account, app, or subscription is needed.

<img src="docs/images/screen-daily.png" width="240" alt="Today's screen: a cloud icon labeled Cloudy, high 13°, low 5°, 10% chance of rain">

## What you need

- An M5StickS3.
- A USB-C cable and a USB power source (a phone charger or a computer). The device runs from USB power and stays on.
- A 2.4 GHz Wi-Fi network with internet access.
- A phone or computer with a web browser, for the first-time setup.

## Installing the firmware

### With the web installer

You need a computer with desktop Chrome or Edge, and a USB-C cable that carries data (some cables only charge).

1. Open the [Weather Stick installer](https://takai.github.io/m5-weather-stick/).
2. Connect the M5StickS3 to your computer with the USB-C cable.
3. Press **Install**, choose the device's serial port, and press **Connect**.
4. Choose to install Weather Stick. When asked about **Erase device**, leave it unchecked to keep your settings.
5. Confirm the installation and wait until it says it is done. Keep the device connected until then.

Then continue with [First-time setup](#first-time-setup).

### Manually

Use this if your browser cannot run the web installer (Firefox, Safari, or a phone).

1. Download `weather-stick-X.Y.Z.bin` from the [latest release](https://github.com/takai/m5-weather-stick/releases/latest).
2. Connect the device and write the file at offset `0x0` with [espflash](https://github.com/esp-rs/espflash) or [esptool](https://github.com/espressif/esptool):

   ```sh
   espflash write-bin 0x0 weather-stick-X.Y.Z.bin
   # or
   esptool.py --chip esp32s3 write_flash 0x0 weather-stick-X.Y.Z.bin
   ```

To build the firmware yourself, see [Building from source](docs/development.md).

### Updating

Run the installer again with **Erase device** unchecked, or flash a newer release manually. Your settings are kept.

## First-time setup

The first time Weather Stick starts, it has no settings, so it opens its own setup network.

1. Connect the device to USB power. The screen shows **Wi-Fi setup** with three values:

   <img src="docs/images/screen-setup.png" width="240" alt="Wi-Fi setup screen showing the network name, password, and setup page address">

   - **Network**: the setup network name, for example `WeatherStick-AB0F`.
   - **Password**: a 12-character password for that network. It is new every time setup opens.
   - **Then open**: the setup page address, for example `http://192.168.71.1`.
2. On your phone or computer, join the network shown under **Network** using the password shown under **Password**. Your phone may warn that this network has no internet; stay connected anyway.
3. In a web browser, open the address shown under **Then open**. Type it exactly, including `http://`.
4. Fill in the **Weather Stick setup** page:

   | Field | What to enter |
   | --- | --- |
   | Network name (SSID) | The name of your home Wi-Fi network. |
   | Password | Your Wi-Fi password. Leave it empty only if your network has no password. |
   | Latitude, Longitude | The place to show weather for, in decimal degrees, for example `35.68` and `139.69` for Tokyo. South and west are negative. You can copy them from most map apps by pressing and holding a spot on the map. |
   | Timezone (IANA name) | The time zone of that place, written like `Asia/Tokyo`, `Europe/London`, or `America/New_York`. See the "TZ identifier" column of [this list](https://en.wikipedia.org/wiki/List_of_tz_database_time_zones). |
   | Brightness | 1 (dimmest) to 5 (brightest). |
   | Active from, Active until | The hours (0–23) when the screen should be on, for example 7 and 23 for 7:00 until 23:00. The screen is off from the second hour until the first. Choose the same hour in both to keep the screen always on. |

5. Tap **Save and restart**. If a field is marked in red, correct it and save again. When the page says **Settings saved**, the device restarts, connects to your Wi-Fi, and shows the forecast. Your phone or computer leaves the setup network on its own; you can close the page.

If nobody uses the setup page for 10 minutes, the device restarts. Without saved settings, it opens setup again with a new password.

## Reading the screens

Press **button A** (the large button on the front, below the screen) to switch screens: today → hourly → weekly → today. The device starts on today's screen.

- **Today**: a weather icon and label (Clear, Partly cloudy, Cloudy, Fog, Drizzle, Rain, Snow, or Thunderstorm), the high (▲) and low (▼) temperatures, and the highest chance of rain or snow for the day (drop icon).
- **Hourly**: six columns starting with the current hour, each with the time, an icon, the temperature, and the chance of rain or snow.
- **Weekly**: up to seven columns starting with today, each with the weekday, an icon, and the high and low temperatures.

| Today | Hourly | Weekly |
| --- | --- | --- |
| <img src="docs/images/screen-daily.png" width="240" alt="Today's screen"> | <img src="docs/images/screen-hourly.png" width="240" alt="Hourly screen with six columns from 14:00 to 19:00"> | <img src="docs/images/screen-weekly.png" width="240" alt="Weekly screen with seven columns from Saturday to Friday"> |

Temperatures are in °C. Chances of rain or snow are percentages.

### When the forecast is old or missing

The device keeps the last forecast it received and shows it even when the internet is down.

| Outdated forecast | No forecast |
| --- | --- |
| <img src="docs/images/screen-outdated.png" width="240" alt="Today's screen with a clock icon and 4h ago in the bottom-left corner"> | <img src="docs/images/screen-no-forecast.png" width="240" alt="No forecast screen with a crossed-out cloud and the message No Wi-Fi"> |

- **A clock icon with an age** in the bottom-left corner, such as `4h ago` or `2d ago`, means the forecast has not been updated for more than 3 hours. It still shows the last forecast received.
- **Age unknown** in the bottom-left corner means the device has not yet learned the current time after starting, so it cannot tell how old the forecast is. This normally clears within a minute of connecting to Wi-Fi.
- **No forecast** with a crossed-out cloud means there is nothing valid to show: either no forecast has been received yet, or the last one has run out (a forecast covers about 7 days, and the hourly screen about 24 hours). The line underneath says why:

  | Message | Meaning |
  | --- | --- |
  | No Wi-Fi | The device is not connected to your Wi-Fi network. |
  | Waiting for time sync | Connected, but the device has not learned the current time yet. |
  | Weather service error | The last attempt to get a forecast failed. The device keeps retrying. |
  | Fetching forecast | A forecast is on its way. |

The device retries on its own after any failure, starting after 30 seconds and waiting longer after each failure, up to 15 minutes between tries.

## Daily use

| Button | Action |
| --- | --- |
| A (front) | Switch screens: today → hourly → weekly. |
| B (side) | Change the brightness: 1 → 2 → 3 → 4 → 5 → 1. The new level is saved and kept after a restart. |

Both actions happen when you release the button.

### Outside active hours

Outside the hours you chose during setup, the screen turns off. The forecast keeps updating in the background.

- Press either button to light the screen dimly for 30 seconds. The first press only wakes the screen.
- While it is lit, the buttons work as usual, and each press keeps it lit for another 30 seconds.
- A brightness change made while the screen is dimmed takes effect when the active hours begin.

Right after the device starts, the screen stays on until it learns the current time and has a forecast, even outside active hours.

### Changing your settings

There is no button to reopen setup yet. Setup opens again automatically when the device starts and cannot connect to the saved Wi-Fi network. To change your settings:

1. Unplug the device.
2. Make the saved network unavailable, for example by turning off your Wi-Fi router for a few minutes or moving the device out of range.
3. Plug the device back in. After 5 failed connection attempts (within about 3 minutes), it opens setup.
4. Turn your Wi-Fi back on, then follow [First-time setup](#first-time-setup) from step 2. The page is filled in with your current settings. To keep your saved Wi-Fi password, leave the password field empty and keep the same network name.

This only happens right after the device starts. If the network drops after the device has connected once, the device keeps showing the last forecast and reconnects when the network returns; it does not open setup.

## Troubleshooting

### The screen shows "No Wi-Fi"

- Make sure your Wi-Fi network is on and uses 2.4 GHz. The device cannot use 5 GHz-only networks.
- If the network name or password is wrong, the device opens setup by itself within about 3 minutes of starting. Enter the correct details there.
- If the device connected before and the network dropped later, it keeps retrying and recovers on its own once the network is back.

### The forecast is outdated (clock icon with an age)

- The device has not been able to get a new forecast for more than 3 hours. Check that your internet connection works. The device retries on its own; the age disappears after the next successful update.
- If the screen says **Weather service error** or the age keeps growing while your internet works, check the location and timezone. A misspelled timezone, such as `Asia/Tokio`, is accepted by the setup page but rejected by the weather service. Reopen setup ([Changing your settings](#changing-your-settings)) and correct it.

### The screen shows "Waiting for time sync" or "Age unknown" for a long time

The device gets the current time from the internet. Check that your network allows internet access, then unplug the device and plug it back in.

### The screen is blank

- Check that the USB cable and power source work. Try another cable or charger.
- Check the time: outside your active hours the screen is off by design. Press a button to wake it for 30 seconds.
- If the screen is lit but very dark, press button B to raise the brightness.
- If the screen stays black and buttons do nothing, unplug the device, wait a few seconds, and plug it back in.

## For developers

- [Building from source](docs/development.md): build, flash, and test the firmware.
- [Product requirements](docs/prd.md) and [architecture](docs/architecture.md).
- [ADR 0001: Device configuration](docs/adr/0001-device-configuration.md).
