//! HTU21D temperature and humidity sensor (temperature only).
//!
//! A no-hold measurement takes [`CONVERSION_NS`]; reading before it is done
//! is not acknowledged, as on the real chip. A soft reset makes the chip
//! deaf for 15 ms. Faults can be injected.

use crate::i2c::I2cTarget;
use thermo_drivers::htu21d::crc8;

pub const ADDRESS: u8 = 0x40;
/// 14-bit temperature conversion time (datasheet maximum is 50 ms; typical
/// parts take about 44 ms).
pub const CONVERSION_NS: u64 = 44_000_000;
pub const RESET_NS: u64 = 15_000_000;

/// Injectable faults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SensorFault {
    #[default]
    None,
    /// The sensor does not answer at all.
    Disconnected,
    /// Results arrive with a wrong checksum.
    BadChecksum,
    /// Conversions never finish.
    Stuck,
}

#[derive(Clone, Debug)]
pub struct Htu21dModel {
    pub fault: SensorFault,
    /// The temperature at the sensor, in °C.
    pub temperature: f64,
    /// The sensor's own error, added to every reading (to test the
    /// firmware's calibration offset).
    pub error: f64,
    measuring_until: Option<u64>,
    deaf_until: u64,
    result: [u8; 3],
    result_ready: bool,
    read_index: usize,
    reading: bool,
    command: Option<u8>,
    pub measurements: u64,
}

/// The raw 14-bit word for a temperature, with the status bits clear.
pub fn raw_for(celsius: f64) -> u16 {
    let s = ((celsius + 46.85) * 65536.0 / 175.72)
        .round()
        .clamp(0.0, 65535.0) as u16;
    s & 0xfffc
}

impl Htu21dModel {
    pub fn new(temperature: f64) -> Htu21dModel {
        Htu21dModel {
            fault: SensorFault::None,
            temperature,
            error: 0.0,
            measuring_until: None,
            deaf_until: 0,
            result: [0; 3],
            result_ready: false,
            read_index: 0,
            reading: false,
            command: None,
            measurements: 0,
        }
    }

    pub fn power_cycle(&mut self, now: u64) {
        self.measuring_until = None;
        self.result_ready = false;
        self.deaf_until = now + RESET_NS;
    }

    fn finish(&mut self, now: u64) {
        if let Some(until) = self.measuring_until {
            if now >= until && self.fault != SensorFault::Stuck {
                let [hi, lo] = raw_for(self.temperature + self.error).to_be_bytes();
                let mut crc = crc8(&[hi, lo]);
                if self.fault == SensorFault::BadChecksum {
                    crc ^= 0x5a;
                }
                self.result = [hi, lo, crc];
                self.result_ready = true;
                self.measuring_until = None;
                self.measurements += 1;
            }
        }
    }
}

impl I2cTarget for Htu21dModel {
    fn responds_to(&self, address: u8) -> bool {
        address == ADDRESS && self.fault != SensorFault::Disconnected
    }

    fn start(&mut self, read: bool, now: u64) -> bool {
        if now < self.deaf_until {
            return false;
        }
        self.finish(now);
        self.reading = read;
        if read {
            if !self.result_ready {
                return false;
            }
            self.read_index = 0;
        }
        self.command = None;
        true
    }

    fn write(&mut self, byte: u8, now: u64) -> bool {
        if self.command.is_some() {
            return false;
        }
        self.command = Some(byte);
        match byte {
            0xf3 | 0xe3 => {
                self.result_ready = false;
                self.measuring_until = Some(now + CONVERSION_NS);
                true
            }
            0xfe => {
                self.measuring_until = None;
                self.result_ready = false;
                self.deaf_until = now + RESET_NS;
                true
            }
            0xe7 | 0xe6 => true,
            _ => false,
        }
    }

    fn read(&mut self, _now: u64) -> u8 {
        let byte = self.result.get(self.read_index).copied().unwrap_or(0xff);
        self.read_index += 1;
        if self.read_index >= 3 {
            self.result_ready = false;
        }
        byte
    }

    fn stop(&mut self, _now: u64) {}
}
