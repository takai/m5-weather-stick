//! M5PM1 PMIC boot sequence that switches on the M5StickS3 LCD power rail.
//! Platform-independent; the I2C transport is behind [`PmicBus`].
//!
//! The LCD rail is switched by PM1 GPIO2. The PMIC keeps its register state
//! while it has power, but resets to defaults (rail off) after a full power
//! loss, so the firmware drives the rail on at every boot.
//!
//! Register map and sequence follow M5GFX `sticks3_power_on`
//! (`src/board_detect/m5/pmic_ops.hpp`, commit `504242a`) and M5Unified
//! `M5PM1_Class.inl` (commit `fb20bf9`).

use std::fmt;

/// 7-bit I2C address (100 kHz, internal bus SDA G47 / SCL G48).
pub const ADDRESS: u8 = 0x6E;
/// Expected value of [`REG_DEVICE_ID`] (2 bytes, little-endian).
pub const DEVICE_ID: u16 = 0x2050;

pub const REG_DEVICE_ID: u8 = 0x00;
/// I2C configuration; 0 disables I2C idle sleep.
pub const REG_I2C_CFG: u8 = 0x09;
/// GPIO direction, 1 bit per pin; 1 = output.
pub const REG_GPIO_MODE: u8 = 0x10;
/// GPIO output level, 1 bit per pin.
pub const REG_GPIO_OUT: u8 = 0x11;
/// GPIO drive mode, 1 bit per pin; 0 = push-pull.
pub const REG_GPIO_DRV: u8 = 0x13;
/// Pin function for GPIO0–3, 2 bits per pin; 0 = GPIO.
pub const REG_GPIO_FUNC0: u8 = 0x16;

/// PM1 GPIO2 bit in the 1-bit-per-pin registers.
pub const LCD_POWER_BIT: u8 = 1 << 2;
/// PM1 GPIO2 function field (bits 5:4) in [`REG_GPIO_FUNC0`].
const LCD_POWER_FUNC_MASK: u8 = 0b11 << 4;

/// Device ID reads attempted while the PMIC may still be waking up.
pub const READY_ATTEMPTS: u32 = 20;
/// Interval between device ID reads; with [`READY_ATTEMPTS`], about the
/// 200 ms M5GFX waits.
pub const READY_POLL_MS: u32 = 10;
/// Attempts per register access, to ride out transient NACKs.
pub const TRANSFER_ATTEMPTS: u32 = 3;

/// Register access to the PM1.
pub trait PmicBus {
    type Error;

    /// Reads `buf.len()` consecutive registers starting at `reg`.
    fn read(&mut self, reg: u8, buf: &mut [u8]) -> Result<(), Self::Error>;

    fn write(&mut self, reg: u8, value: u8) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PmicError<E> {
    /// No acknowledge within the boot window.
    NotResponding(E),
    UnexpectedDeviceId(u16),
    /// A register access failed after [`TRANSFER_ATTEMPTS`].
    Bus {
        reg: u8,
        source: E,
    },
    /// GPIO_OUT read back without the LCD power bit; holds the value read.
    LcdPowerNotSet(u8),
}

impl<E: fmt::Debug> fmt::Display for PmicError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotResponding(e) => write!(
                f,
                "PMIC (M5PM1) at I2C 0x{ADDRESS:02X} not responding: {e:?}"
            ),
            Self::UnexpectedDeviceId(id) => write!(
                f,
                "PMIC device ID 0x{id:04X}, expected 0x{DEVICE_ID:04X} (M5PM1)"
            ),
            Self::Bus { reg, source } => {
                write!(f, "PMIC register 0x{reg:02X} access failed: {source:?}")
            }
            Self::LcdPowerNotSet(value) => write!(
                f,
                "PMIC LCD power (GPIO2) not set: GPIO_OUT reads 0x{value:02X}"
            ),
        }
    }
}

impl<E: fmt::Debug> std::error::Error for PmicError<E> {}

/// Waits for the PM1, then drives PM1 GPIO2 high as a push-pull output to
/// power the LCD, and verifies it by reading GPIO_OUT back.
///
/// `sleep` is called between device ID polls and should wait
/// [`READY_POLL_MS`]. Steps 2–5 are read-modify-write and keep other pins.
pub fn power_on_lcd<B: PmicBus>(
    bus: &mut B,
    sleep: impl FnMut(),
) -> Result<(), PmicError<B::Error>> {
    let id = wait_ready(bus, sleep)?;
    if id != DEVICE_ID {
        return Err(PmicError::UnexpectedDeviceId(id));
    }

    write(bus, REG_I2C_CFG, 0x00)?;
    update(bus, REG_GPIO_FUNC0, |v| v & !LCD_POWER_FUNC_MASK)?;
    update(bus, REG_GPIO_MODE, |v| v | LCD_POWER_BIT)?;
    update(bus, REG_GPIO_DRV, |v| v & !LCD_POWER_BIT)?;
    update(bus, REG_GPIO_OUT, |v| v | LCD_POWER_BIT)?;

    let out = read(bus, REG_GPIO_OUT)?;
    if out & LCD_POWER_BIT == 0 {
        return Err(PmicError::LcdPowerNotSet(out));
    }
    Ok(())
}

fn wait_ready<B: PmicBus>(
    bus: &mut B,
    mut sleep: impl FnMut(),
) -> Result<u16, PmicError<B::Error>> {
    let mut attempt = 1;
    loop {
        let mut id = [0u8; 2];
        match bus.read(REG_DEVICE_ID, &mut id) {
            Ok(()) => return Ok(u16::from_le_bytes(id)),
            Err(e) if attempt >= READY_ATTEMPTS => return Err(PmicError::NotResponding(e)),
            Err(_) => {
                attempt += 1;
                sleep();
            }
        }
    }
}

fn retry<B: PmicBus, T>(
    bus: &mut B,
    reg: u8,
    mut op: impl FnMut(&mut B) -> Result<T, B::Error>,
) -> Result<T, PmicError<B::Error>> {
    let mut attempt = 1;
    loop {
        match op(bus) {
            Ok(value) => return Ok(value),
            Err(source) if attempt >= TRANSFER_ATTEMPTS => {
                return Err(PmicError::Bus { reg, source })
            }
            Err(_) => attempt += 1,
        }
    }
}

fn read<B: PmicBus>(bus: &mut B, reg: u8) -> Result<u8, PmicError<B::Error>> {
    retry(bus, reg, |bus| {
        let mut value = [0u8];
        bus.read(reg, &mut value).map(|()| value[0])
    })
}

fn write<B: PmicBus>(bus: &mut B, reg: u8, value: u8) -> Result<(), PmicError<B::Error>> {
    retry(bus, reg, |bus| bus.write(reg, value))
}

fn update<B: PmicBus>(
    bus: &mut B,
    reg: u8,
    f: impl FnOnce(u8) -> u8,
) -> Result<(), PmicError<B::Error>> {
    let value = read(bus, reg)?;
    write(bus, reg, f(value))
}
