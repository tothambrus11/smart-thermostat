//! DS3231 and DS1307 real-time clocks.
//!
//! The clock keeps counting with simulated time while the board is off
//! (backup battery). Removing the battery stops it and raises the chip's
//! "time lost" indication: OSF on the DS3231, CH on the DS1307.

use crate::i2c::I2cTarget;
use thermo_core::DateTime;
use thermo_drivers::ds3231::{decode_time, encode_time, Chip};

pub const ADDRESS: u8 = 0x68;
const NS_PER_S: u64 = 1_000_000_000;

#[derive(Clone, Debug)]
pub struct RtcModel {
    pub chip: Chip,
    pub connected: bool,
    regs: [u8; 64],
    /// The time at `base_ns`, or `None` while the oscillator is stopped.
    base: Option<(DateTime, u64)>,
    pointer: usize,
    first_write: bool,
    time_written: bool,
    /// The chip runs this many parts per million fast.
    pub drift_ppm: i64,
}

const DS3231_CONTROL: usize = 0x0e;
const DS3231_STATUS: usize = 0x0f;

impl RtcModel {
    /// A clock showing `time` (or stopped and flagged as lost when `None`).
    pub fn new(chip: Chip, time: Option<DateTime>, now: u64) -> RtcModel {
        let mut regs = [0u8; 64];
        if chip == Chip::Ds3231 {
            regs[DS3231_CONTROL] = 0x1c;
        }
        let mut rtc = RtcModel {
            chip,
            connected: true,
            regs,
            base: time.map(|t| (t, now)),
            pointer: 0,
            first_write: false,
            time_written: false,
            drift_ppm: 0,
        };
        if time.is_none() {
            rtc.lose_time();
        }
        rtc
    }

    fn register_count(&self) -> usize {
        match self.chip {
            Chip::Ds3231 => 0x13,
            Chip::Ds1307 => 0x40,
        }
    }

    /// The battery was removed: the time is lost.
    pub fn lose_time(&mut self) {
        self.base = None;
        match self.chip {
            Chip::Ds3231 => self.regs[DS3231_STATUS] |= 0x80,
            Chip::Ds1307 => self.regs[0] |= 0x80,
        }
    }

    /// The time the chip holds now.
    pub fn time(&self, now: u64) -> Option<DateTime> {
        self.base.map(|(t, at)| {
            let elapsed = now.saturating_sub(at) as i128;
            let elapsed = elapsed + elapsed * self.drift_ppm as i128 / 1_000_000;
            t.add_seconds((elapsed / NS_PER_S as i128) as i64)
        })
    }

    /// Copies the running time into the time registers (the chip's
    /// read buffer is loaded at START).
    fn latch(&mut self, now: u64) {
        if let Some(t) = self.time(now) {
            let regs = encode_time(&t);
            let halt = self.regs[0] & 0x80;
            self.regs[..7].copy_from_slice(&regs);
            if self.chip == Chip::Ds1307 {
                self.regs[0] |= halt;
            }
        }
    }
}

impl I2cTarget for RtcModel {
    fn responds_to(&self, address: u8) -> bool {
        self.connected && address == ADDRESS
    }

    fn start(&mut self, read: bool, now: u64) -> bool {
        self.latch(now);
        self.first_write = !read;
        true
    }

    fn write(&mut self, byte: u8, _now: u64) -> bool {
        if self.first_write {
            self.first_write = false;
            self.pointer = byte as usize % self.register_count();
            return true;
        }
        let p = self.pointer;
        match (self.chip, p) {
            // OSF can only be cleared by writing 0.
            (Chip::Ds3231, DS3231_STATUS) => {
                self.regs[p] = (self.regs[p] & byte & 0x80) | (byte & 0x7f)
            }
            _ => self.regs[p] = byte,
        }
        if p < 7 {
            self.time_written = true;
        }
        self.pointer = (p + 1) % self.register_count();
        true
    }

    fn read(&mut self, _now: u64) -> u8 {
        let byte = self.regs[self.pointer];
        self.pointer = (self.pointer + 1) % self.register_count();
        byte
    }

    fn stop(&mut self, now: u64) {
        if self.time_written {
            self.time_written = false;
            let mut regs = [0u8; 7];
            regs.copy_from_slice(&self.regs[..7]);
            let halted = self.chip == Chip::Ds1307 && regs[0] & 0x80 != 0;
            self.base = match decode_time(&regs) {
                Ok(t) if !halted => Some((t, now)),
                _ => None,
            };
        }
    }
}
