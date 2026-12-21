//! HTU21D / Si7021 / SHT21 temperature sensor over I2C, in "no hold master"
//! mode: a measurement is triggered, and the result is collected later, so
//! the bus is never held for the conversion time.

use crate::is_nack;
use embedded_hal::i2c::I2c;
use thermo_core::Temperature;

pub const ADDRESS: u8 = 0x40;
pub const TRIGGER_TEMPERATURE_NO_HOLD: u8 = 0xf3;
pub const SOFT_RESET: u8 = 0xfe;

/// A 14-bit temperature conversion takes up to 50 ms.
pub const CONVERSION_MS: u64 = 50;
/// A measurement that has not delivered after this long has failed.
pub const TIMEOUT_MS: u64 = 200;

/// Why a measurement failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorError {
    /// The bus reported an error other than "not ready".
    Bus,
    /// The checksum did not match.
    Checksum,
    /// No result within [`TIMEOUT_MS`].
    Timeout,
}

/// What [`Htu21d::poll`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    /// No measurement in progress.
    Idle,
    /// Still converting.
    Pending,
    Done(Result<Temperature, SensorError>),
}

/// CRC-8 with polynomial x⁸+x⁵+x⁴+1 (0x31), initial value 0, as in the
/// HTU21D datasheet.
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x31
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Converts a raw temperature word (status bits included) to hundredths of
/// a degree: T = −46.85 + 175.72 × S / 2¹⁶.
pub fn convert(raw: u16) -> Temperature {
    let s = (raw & 0xfffc) as i32;
    let centi = ((17_572 * s) >> 16) - 4685;
    Temperature::from_centi(centi as i16)
}

/// Checks a 3-byte result (MSB, LSB, CRC) and converts it.
pub fn decode(bytes: [u8; 3]) -> Result<Temperature, SensorError> {
    if crc8(&bytes[..2]) != bytes[2] {
        return Err(SensorError::Checksum);
    }
    // The two status bits are not checked: the datasheet's own temperature
    // example (0x683A) has the "humidity" bit set, and clones differ.
    Ok(convert(u16::from_be_bytes([bytes[0], bytes[1]])))
}

/// Driver state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Htu21d {
    started_ms: Option<u64>,
}

impl Htu21d {
    pub const fn new() -> Htu21d {
        Htu21d { started_ms: None }
    }

    /// Resets the sensor; it needs 15 ms before the next command.
    pub fn reset<I: I2c>(&mut self, i2c: &mut I) -> Result<(), SensorError> {
        self.started_ms = None;
        i2c.write(ADDRESS, &[SOFT_RESET])
            .map_err(|_| SensorError::Bus)
    }

    /// Whether a measurement is in progress.
    pub fn is_measuring(&self) -> bool {
        self.started_ms.is_some()
    }

    /// Triggers a temperature measurement.
    pub fn start<I: I2c>(&mut self, i2c: &mut I, now_ms: u64) -> Result<(), SensorError> {
        match i2c.write(ADDRESS, &[TRIGGER_TEMPERATURE_NO_HOLD]) {
            Ok(()) => {
                self.started_ms = Some(now_ms);
                Ok(())
            }
            Err(_) => {
                self.started_ms = None;
                Err(SensorError::Bus)
            }
        }
    }

    /// Collects the result when it is ready. While converting, the sensor
    /// does not acknowledge its read address; that is reported as pending.
    pub fn poll<I: I2c>(&mut self, i2c: &mut I, now_ms: u64) -> Poll {
        let Some(started) = self.started_ms else {
            return Poll::Idle;
        };
        let elapsed = now_ms.saturating_sub(started);
        if elapsed < CONVERSION_MS {
            return Poll::Pending;
        }
        let mut bytes = [0u8; 3];
        match i2c.read(ADDRESS, &mut bytes) {
            Ok(()) => {
                self.started_ms = None;
                Poll::Done(decode(bytes))
            }
            Err(e) if is_nack(&e) && elapsed < TIMEOUT_MS => Poll::Pending,
            Err(e) => {
                self.started_ms = None;
                Poll::Done(Err(if is_nack(&e) {
                    SensorError::Timeout
                } else {
                    SensorError::Bus
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_hal::i2c::{ErrorKind, ErrorType, NoAcknowledgeSource, Operation};

    /// A sensor that answers `result` once `ready_after` reads were refused.
    struct FakeSensor {
        ready_after: usize,
        result: [u8; 3],
        triggered: bool,
        bus_error: bool,
    }

    impl ErrorType for FakeSensor {
        type Error = ErrorKind;
    }

    impl I2c for FakeSensor {
        fn transaction(&mut self, address: u8, ops: &mut [Operation<'_>]) -> Result<(), ErrorKind> {
            assert_eq!(address, ADDRESS);
            if self.bus_error {
                return Err(ErrorKind::Bus);
            }
            for op in ops {
                match op {
                    Operation::Write(w) => {
                        assert_eq!(w, &[TRIGGER_TEMPERATURE_NO_HOLD]);
                        self.triggered = true;
                    }
                    Operation::Read(r) => {
                        if !self.triggered || self.ready_after > 0 {
                            self.ready_after = self.ready_after.saturating_sub(1);
                            return Err(ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address));
                        }
                        r.copy_from_slice(&self.result);
                    }
                }
            }
            Ok(())
        }
    }

    #[test]
    fn datasheet_crc_example() {
        // HTU21D datasheet: 0x683A gives checksum 0x7C.
        assert_eq!(crc8(&[0x68, 0x3a]), 0x7c);
        assert_eq!(crc8(&[0x4e, 0x85]), 0x6b);
    }

    #[test]
    fn conversion_matches_the_formula() {
        // 0x683A -> 24.68 °C (datasheet example: 24.7 °C).
        assert_eq!(convert(0x683a), Temperature::from_centi(2468));
        assert_eq!(convert(0x0000), Temperature::from_centi(-4685));
        assert_eq!(convert(0xffff), Temperature::from_centi(12885));
    }

    #[test]
    fn decode_checks_crc_and_kind() {
        assert_eq!(
            decode([0x68, 0x3a, 0x7c]),
            Ok(Temperature::from_centi(2468))
        );
        assert_eq!(decode([0x68, 0x3a, 0x7d]), Err(SensorError::Checksum));
        let other = [0x66, 0x5c, crc8(&[0x66, 0x5c])];
        assert_eq!(decode(other), Ok(convert(0x665c)));
    }

    #[test]
    fn measurement_cycle() {
        let mut bus = FakeSensor {
            ready_after: 2,
            result: [0x68, 0x3a, 0x7c],
            triggered: false,
            bus_error: false,
        };
        let mut s = Htu21d::new();
        assert_eq!(s.poll(&mut bus, 0), Poll::Idle);
        s.start(&mut bus, 1000).unwrap();
        assert_eq!(s.poll(&mut bus, 1010), Poll::Pending, "too early to ask");
        assert_eq!(s.poll(&mut bus, 1050), Poll::Pending, "NACK: converting");
        assert_eq!(s.poll(&mut bus, 1060), Poll::Pending);
        assert_eq!(
            s.poll(&mut bus, 1070),
            Poll::Done(Ok(Temperature::from_centi(2468)))
        );
        assert_eq!(s.poll(&mut bus, 1080), Poll::Idle);
    }

    #[test]
    fn a_silent_sensor_times_out() {
        let mut bus = FakeSensor {
            ready_after: usize::MAX,
            result: [0; 3],
            triggered: false,
            bus_error: false,
        };
        let mut s = Htu21d::new();
        s.start(&mut bus, 0).unwrap();
        assert_eq!(s.poll(&mut bus, 199), Poll::Pending);
        assert_eq!(s.poll(&mut bus, 200), Poll::Done(Err(SensorError::Timeout)));
        assert!(!s.is_measuring());
    }

    #[test]
    fn bus_errors_are_reported() {
        let mut bus = FakeSensor {
            ready_after: 0,
            result: [0; 3],
            triggered: true,
            bus_error: true,
        };
        let mut s = Htu21d::new();
        assert_eq!(s.start(&mut bus, 0), Err(SensorError::Bus));
        assert!(!s.is_measuring());
    }
}
