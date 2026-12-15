//! M5StickS3 drivers: ST7789 display over SPI, LEDC backlight, buttons, and
//! the M5PM1 PMIC over I2C. ESP-IDF only.
//!
//! Power: the firmware targets USB-powered, always-on operation. ESP-IDF
//! power management and automatic light sleep stay disabled
//! (`sdkconfig.defaults`), so the CPU and peripherals never sleep. At boot
//! the PMIC is configured to switch on the LCD power rail ([`super::pmic`]);
//! its other settings stay at their power-on defaults.

use std::time::{Duration, Instant};

use anyhow::{anyhow, Context};
use esp_idf_hal::delay::{Ets, FreeRtos, TickType};
use esp_idf_hal::gpio::{AnyIOPin, Gpio21, Gpio45, IOPin, Input, Output, PinDriver, Pull};
use esp_idf_hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_hal::ledc::config::TimerConfig;
use esp_idf_hal::ledc::{LedcDriver, LedcTimerDriver, Resolution};
use esp_idf_hal::modem::Modem;
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_hal::spi::config::Config as SpiConfig;
use esp_idf_hal::spi::{SpiDeviceDriver, SpiDriver, SpiDriverConfig};
use esp_idf_hal::units::FromValueType;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, ColorOrder, Orientation, Rotation};
use mipidsi::Builder;

use super::backlight::Brightness;
use super::button::{Button, ButtonEvent, Debouncer};
use super::pmic::{self, PmicBus};

/// Panel geometry in its native portrait orientation. The 135x240 panel
/// sits at this offset in the ST7789's 240x320 frame memory.
const PANEL_WIDTH: u16 = 135;
const PANEL_HEIGHT: u16 = 240;
const PANEL_OFFSET_X: u16 = 52;
const PANEL_OFFSET_Y: u16 = 40;

/// Landscape, matching `display::SCREEN_SIZE` (240x135).
const ROTATION: Rotation = Rotation::Deg90;

const SPI_BAUDRATE_MHZ: u32 = 40;
/// Bytes buffered per SPI transfer by the display interface.
const SPI_BUFFER_SIZE: usize = 512;

const BACKLIGHT_PWM_KHZ: u32 = 5;

const PMIC_I2C_KHZ: u32 = 100;
/// Per-transaction timeout on the internal I2C bus.
const PMIC_I2C_TIMEOUT_MS: u64 = 10;

/// ST7789 panel as an `embedded-graphics` `DrawTarget<Color = Rgb565>`.
pub type Display = mipidsi::Display<
    SpiInterface<
        'static,
        SpiDeviceDriver<'static, SpiDriver<'static>>,
        PinDriver<'static, Gpio45, Output>,
    >,
    ST7789,
    PinDriver<'static, Gpio21, Output>,
>;

/// Initialized M5StickS3 hardware.
///
/// The backlight starts off so the uninitialized frame memory is never
/// shown; draw the first frame, then call [`Backlight::set`].
pub struct Board {
    pub display: Display,
    pub backlight: Backlight,
    pub buttons: Buttons,
    modem: Option<Modem>,
}

impl Board {
    /// Takes the chip peripherals and initializes the board. Fails if
    /// called twice or if a driver fails to initialize.
    ///
    /// Pins: LCD MOSI G39, SCLK G40, CS G41, DC G45, RST G21, backlight G38;
    /// buttons A G11, B G12 (active low); PMIC I2C SDA G47, SCL G48.
    pub fn take() -> anyhow::Result<Self> {
        let peripherals = Peripherals::take()?;
        let pins = peripherals.pins;

        // The LCD rail is off after a full power loss; switch it on before
        // the panel init. The I2C driver is released afterwards.
        {
            let i2c = I2cDriver::new(
                peripherals.i2c1,
                pins.gpio47,
                pins.gpio48,
                &I2cConfig::new().baudrate(PMIC_I2C_KHZ.kHz().into()),
            )
            .context("PMIC I2C bus")?;
            pmic::power_on_lcd(&mut Pm1 { i2c }, || FreeRtos::delay_ms(pmic::READY_POLL_MS))
                .context("PMIC init (LCD power)")?;
        }

        // Backlight first, so it is off while the panel resets.
        let backlight_timer = LedcTimerDriver::new(
            peripherals.ledc.timer0,
            &TimerConfig::new()
                .frequency(BACKLIGHT_PWM_KHZ.kHz().into())
                .resolution(Resolution::Bits13),
        )
        .context("backlight timer")?;
        let backlight_channel =
            LedcDriver::new(peripherals.ledc.channel0, backlight_timer, pins.gpio38)
                .context("backlight channel")?;
        let mut backlight = Backlight {
            channel: backlight_channel,
            brightness: Brightness::OFF,
        };
        backlight.set(Brightness::OFF)?;

        let spi = SpiDriver::new(
            peripherals.spi2,
            pins.gpio40,
            pins.gpio39,
            None::<AnyIOPin>,
            &SpiDriverConfig::new(),
        )
        .context("LCD SPI bus")?;
        let spi_device = SpiDeviceDriver::new(
            spi,
            Some(pins.gpio41),
            &SpiConfig::new().baudrate(SPI_BAUDRATE_MHZ.MHz().into()),
        )
        .context("LCD SPI device")?;
        let dc = PinDriver::output(pins.gpio45).context("LCD DC pin")?;
        let rst = PinDriver::output(pins.gpio21).context("LCD RST pin")?;
        // The display lives for the whole program.
        let buffer: &'static mut [u8] = Box::leak(Box::new([0u8; SPI_BUFFER_SIZE]));
        let interface = SpiInterface::new(spi_device, dc, buffer);

        let display = Builder::new(ST7789, interface)
            .display_size(PANEL_WIDTH, PANEL_HEIGHT)
            .display_offset(PANEL_OFFSET_X, PANEL_OFFSET_Y)
            .invert_colors(ColorInversion::Inverted)
            .color_order(ColorOrder::Rgb)
            .orientation(Orientation::new().rotate(ROTATION))
            .reset_pin(rst)
            .init(&mut Ets)
            .map_err(|e| anyhow!("LCD init: {e:?}"))?;

        let buttons = Buttons::new(pins.gpio11.downgrade(), pins.gpio12.downgrade())?;

        Ok(Self {
            display,
            backlight,
            buttons,
            modem: Some(peripherals.modem),
        })
    }

    /// Hands the radio modem to the network stack. Returns `None` after the
    /// first call.
    pub fn take_modem(&mut self) -> Option<Modem> {
        self.modem.take()
    }
}

/// M5PM1 register access over I2C.
struct Pm1<'d> {
    i2c: I2cDriver<'d>,
}

impl PmicBus for Pm1<'_> {
    type Error = esp_idf_hal::sys::EspError;

    fn read(&mut self, reg: u8, buf: &mut [u8]) -> Result<(), Self::Error> {
        let timeout = TickType::new_millis(PMIC_I2C_TIMEOUT_MS).ticks();
        self.i2c.write_read(pmic::ADDRESS, &[reg], buf, timeout)
    }

    fn write(&mut self, reg: u8, value: u8) -> Result<(), Self::Error> {
        let timeout = TickType::new_millis(PMIC_I2C_TIMEOUT_MS).ticks();
        self.i2c.write(pmic::ADDRESS, &[reg, value], timeout)
    }
}

/// PWM-dimmed LCD backlight.
pub struct Backlight {
    channel: LedcDriver<'static>,
    brightness: Brightness,
}

impl Backlight {
    /// Sets the brightness; [`Brightness::OFF`] turns the backlight off.
    pub fn set(&mut self, brightness: Brightness) -> anyhow::Result<()> {
        let duty = brightness.duty(self.channel.get_max_duty());
        self.channel.set_duty(duty).context("backlight duty")?;
        self.brightness = brightness;
        Ok(())
    }

    pub fn brightness(&self) -> Brightness {
        self.brightness
    }
}

/// Debounced front-panel buttons.
pub struct Buttons {
    a: ButtonInput,
    b: ButtonInput,
    start: Instant,
}

struct ButtonInput {
    pin: PinDriver<'static, AnyIOPin, Input>,
    debouncer: Debouncer,
}

impl ButtonInput {
    fn new(pin: AnyIOPin, now: Duration) -> anyhow::Result<Self> {
        let mut pin = PinDriver::input(pin).context("button pin")?;
        pin.set_pull(Pull::Up).context("button pull-up")?;
        // If the line has not settled after enabling the pull-up, the press
        // is treated as held at boot; the next stable release clears it.
        let debouncer = Debouncer::new_with_level(pin.is_low(), now);
        Ok(Self { pin, debouncer })
    }

    fn poll(&mut self, now: Duration) -> Option<ButtonEvent> {
        // Active low: pressed pulls the pin to ground.
        self.debouncer.update(self.pin.is_low(), now)
    }
}

impl Buttons {
    fn new(a: AnyIOPin, b: AnyIOPin) -> anyhow::Result<Self> {
        let start = Instant::now();
        Ok(Self {
            a: ButtonInput::new(a, Duration::ZERO)?,
            b: ButtonInput::new(b, Duration::ZERO)?,
            start,
        })
    }

    /// Samples both buttons and returns completed events. Call about every
    /// 10 ms (at least twice per debounce interval).
    pub fn poll(&mut self) -> impl Iterator<Item = (Button, ButtonEvent)> {
        let now = self.start.elapsed();
        [(Button::A, self.a.poll(now)), (Button::B, self.b.poll(now))]
            .into_iter()
            .filter_map(|(button, event)| event.map(|event| (button, event)))
    }
}
