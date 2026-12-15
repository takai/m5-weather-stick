//! Host tests for the M5PM1 PMIC boot sequence (LCD power rail).

use std::collections::{HashMap, VecDeque};

use weather_stick::board::pmic::{
    self, PmicBus, PmicError, DEVICE_ID, REG_DEVICE_ID, REG_GPIO_DRV, REG_GPIO_FUNC0,
    REG_GPIO_MODE, REG_GPIO_OUT, REG_I2C_CFG,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Nack;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Read(u8),
    Write(u8, u8),
}

/// Simulated PM1 register file. Each queued failure NACKs one transaction.
struct FakePmic {
    regs: HashMap<u8, u8>,
    failures: VecDeque<bool>,
    log: Vec<Op>,
    /// Ignore writes to GPIO_OUT, as a PMIC that does not latch the output.
    stuck_output: bool,
}

impl FakePmic {
    fn new() -> Self {
        let mut regs = HashMap::new();
        let [lo, hi] = DEVICE_ID.to_le_bytes();
        regs.insert(REG_DEVICE_ID, lo);
        regs.insert(REG_DEVICE_ID + 1, hi);
        // Power-on defaults with other pins' bits set, to check that
        // read-modify-write keeps them.
        regs.insert(REG_I2C_CFG, 0x01);
        regs.insert(REG_GPIO_FUNC0, 0xFF);
        regs.insert(REG_GPIO_MODE, 0x01);
        regs.insert(REG_GPIO_DRV, 0xFF);
        regs.insert(REG_GPIO_OUT, 0x01);
        Self {
            regs,
            failures: VecDeque::new(),
            log: Vec::new(),
            stuck_output: false,
        }
    }

    fn fail_next(&mut self, count: usize) {
        self.failures.extend(std::iter::repeat_n(true, count));
    }

    fn reg(&self, reg: u8) -> u8 {
        self.regs[&reg]
    }

    fn nack(&mut self) -> bool {
        self.failures.pop_front().unwrap_or(false)
    }
}

impl PmicBus for FakePmic {
    type Error = Nack;

    fn read(&mut self, reg: u8, buf: &mut [u8]) -> Result<(), Nack> {
        if self.nack() {
            return Err(Nack);
        }
        self.log.push(Op::Read(reg));
        for (i, byte) in buf.iter_mut().enumerate() {
            *byte = self.regs.get(&(reg + i as u8)).copied().unwrap_or(0);
        }
        Ok(())
    }

    fn write(&mut self, reg: u8, value: u8) -> Result<(), Nack> {
        if self.nack() {
            return Err(Nack);
        }
        self.log.push(Op::Write(reg, value));
        if !(self.stuck_output && reg == REG_GPIO_OUT) {
            self.regs.insert(reg, value);
        }
        Ok(())
    }
}

#[test]
fn register_map_matches_m5pm1() {
    assert_eq!(pmic::ADDRESS, 0x6E);
    assert_eq!(DEVICE_ID, 0x2050);
    assert_eq!(REG_DEVICE_ID, 0x00);
    assert_eq!(REG_I2C_CFG, 0x09);
    assert_eq!(REG_GPIO_MODE, 0x10);
    assert_eq!(REG_GPIO_OUT, 0x11);
    assert_eq!(REG_GPIO_DRV, 0x13);
    assert_eq!(REG_GPIO_FUNC0, 0x16);
}

#[test]
fn power_on_lcd_drives_gpio2_high_and_keeps_other_bits() {
    let mut bus = FakePmic::new();
    pmic::power_on_lcd(&mut bus, || {}).unwrap();

    assert_eq!(bus.reg(REG_I2C_CFG), 0x00);
    assert_eq!(bus.reg(REG_GPIO_FUNC0), 0xCF);
    assert_eq!(bus.reg(REG_GPIO_MODE), 0x05);
    assert_eq!(bus.reg(REG_GPIO_DRV), 0xFB);
    assert_eq!(bus.reg(REG_GPIO_OUT), 0x05);
}

#[test]
fn power_on_lcd_follows_m5gfx_order() {
    let mut bus = FakePmic::new();
    pmic::power_on_lcd(&mut bus, || {}).unwrap();

    let writes: Vec<u8> = bus
        .log
        .iter()
        .filter_map(|op| match op {
            Op::Write(reg, _) => Some(*reg),
            Op::Read(_) => None,
        })
        .collect();
    assert_eq!(
        writes,
        [
            REG_I2C_CFG,
            REG_GPIO_FUNC0,
            REG_GPIO_MODE,
            REG_GPIO_DRV,
            REG_GPIO_OUT
        ]
    );
    // Device ID first, output read back last.
    assert_eq!(bus.log.first(), Some(&Op::Read(REG_DEVICE_ID)));
    assert_eq!(bus.log.last(), Some(&Op::Read(REG_GPIO_OUT)));
}

#[test]
fn waits_for_pmic_to_wake_up() {
    let mut bus = FakePmic::new();
    // NACKs for most of the boot window.
    bus.fail_next(pmic::READY_ATTEMPTS as usize - 1);
    let mut sleeps = 0;
    pmic::power_on_lcd(&mut bus, || sleeps += 1).unwrap();

    assert_eq!(sleeps, pmic::READY_ATTEMPTS - 1);
    assert_eq!(
        bus.reg(REG_GPIO_OUT) & pmic::LCD_POWER_BIT,
        pmic::LCD_POWER_BIT
    );
}

#[test]
fn fails_when_pmic_never_acknowledges() {
    let mut bus = FakePmic::new();
    bus.fail_next(1000);
    let mut sleeps = 0;
    let err = pmic::power_on_lcd(&mut bus, || sleeps += 1).unwrap_err();

    assert_eq!(err, PmicError::NotResponding(Nack));
    // Gives up after the boot window and writes nothing.
    assert_eq!(sleeps, pmic::READY_ATTEMPTS - 1);
    assert!(bus.log.is_empty());
    assert!(err.to_string().contains("not responding"));
}

#[test]
fn fails_on_unexpected_device_id() {
    let mut bus = FakePmic::new();
    bus.regs.insert(REG_DEVICE_ID, 0x34);
    bus.regs.insert(REG_DEVICE_ID + 1, 0x12);
    let err = pmic::power_on_lcd(&mut bus, || {}).unwrap_err();

    assert_eq!(err, PmicError::UnexpectedDeviceId(0x1234));
    assert!(err.to_string().contains("0x1234"));
    assert!(!bus.log.iter().any(|op| matches!(op, Op::Write(..))));
}

#[test]
fn retries_transient_nack_during_sequence() {
    let mut bus = FakePmic::new();
    // Device ID read succeeds, then the I2C_CFG write NACKs once.
    bus.failures.extend([false, true]);
    pmic::power_on_lcd(&mut bus, || {}).unwrap();

    assert_eq!(
        bus.reg(REG_GPIO_OUT) & pmic::LCD_POWER_BIT,
        pmic::LCD_POWER_BIT
    );
}

#[test]
fn fails_when_register_access_keeps_failing() {
    let mut bus = FakePmic::new();
    bus.failures.push_back(false);
    bus.fail_next(pmic::TRANSFER_ATTEMPTS as usize);
    let err = pmic::power_on_lcd(&mut bus, || {}).unwrap_err();

    assert_eq!(
        err,
        PmicError::Bus {
            reg: REG_I2C_CFG,
            source: Nack
        }
    );
    assert!(err.to_string().contains("0x09"));
}

#[test]
fn fails_when_lcd_power_does_not_read_back() {
    let mut bus = FakePmic::new();
    bus.stuck_output = true;
    bus.regs.insert(REG_GPIO_OUT, 0x00);
    let err = pmic::power_on_lcd(&mut bus, || {}).unwrap_err();

    assert_eq!(err, PmicError::LcdPowerNotSet(0x00));
}
