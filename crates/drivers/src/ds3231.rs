//! Real-time clock: DS3231, or the DS1307 of the Wemos "RTC shield". Both
//! keep the time in the same seven BCD registers; they differ in how they
//! report that the time was lost.

use embedded_hal::i2c::I2c;
use thermo_core::{Date, DateTime};

pub const ADDRESS: u8 = 0x68;

const REG_SECONDS: u8 = 0x00;
/// DS3231 control register; bit 7 (EOSC) stops the oscillator on battery.
const REG_DS3231_CONTROL: u8 = 0x0e;
/// DS3231 status register; bit 7 (OSF) is set when the oscillator stopped.
const REG_DS3231_STATUS: u8 = 0x0f;
const OSF: u8 = 0x80;
const EOSC: u8 = 0x80;
/// DS1307 seconds register bit 7: clock halt.
const CLOCK_HALT: u8 = 0x80;
/// Hours register bit 6: 12-hour mode.
const MODE_12H: u8 = 0x40;

/// Which chip is fitted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chip {
    #[default]
    Ds3231,
    Ds1307,
}

impl Chip {
    /// The bus timing the chip needs: the DS1307 is a 100 kHz part, and
    /// the whole bus has to run at its pace.
    pub fn bus_timing(self) -> crate::bitbang::Timing {
        match self {
            Chip::Ds3231 => crate::bitbang::Timing::FAST,
            Chip::Ds1307 => crate::bitbang::Timing::STANDARD,
        }
    }
}

/// Why the time could not be read or set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtcError {
    Bus,
    /// The clock lost power or was never set: its time is meaningless.
    NotSet,
    /// The registers hold an impossible value.
    Invalid,
}

pub fn bcd_to_bin(bcd: u8) -> Option<u8> {
    let (hi, lo) = (bcd >> 4, bcd & 0x0f);
    if hi > 9 || lo > 9 {
        None
    } else {
        Some(hi * 10 + lo)
    }
}

pub fn bin_to_bcd(bin: u8) -> u8 {
    ((bin / 10) << 4) | (bin % 10)
}

/// Decodes the seven time registers (seconds first). Handles 12-hour mode;
/// ignores the weekday register, which is derived from the date.
pub fn decode_time(regs: &[u8; 7]) -> Result<DateTime, RtcError> {
    let second = bcd_to_bin(regs[0] & 0x7f).ok_or(RtcError::Invalid)?;
    let minute = bcd_to_bin(regs[1] & 0x7f).ok_or(RtcError::Invalid)?;
    let hour = if regs[2] & MODE_12H != 0 {
        let h12 = bcd_to_bin(regs[2] & 0x1f).ok_or(RtcError::Invalid)?;
        if !(1..=12).contains(&h12) {
            return Err(RtcError::Invalid);
        }
        let pm = regs[2] & 0x20 != 0;
        (h12 % 12) + if pm { 12 } else { 0 }
    } else {
        bcd_to_bin(regs[2] & 0x3f).ok_or(RtcError::Invalid)?
    };
    let day = bcd_to_bin(regs[4] & 0x3f).ok_or(RtcError::Invalid)?;
    let month = bcd_to_bin(regs[5] & 0x1f).ok_or(RtcError::Invalid)?;
    let year = 2000 + bcd_to_bin(regs[6]).ok_or(RtcError::Invalid)? as u16;
    let date = Date::new(year, month, day).ok_or(RtcError::Invalid)?;
    DateTime::new(date, hour, minute, second).ok_or(RtcError::Invalid)
}

/// Encodes a time into the seven registers, in 24-hour mode with the
/// oscillator running.
pub fn encode_time(t: &DateTime) -> [u8; 7] {
    let d = t.date();
    [
        bin_to_bcd(t.second()),
        bin_to_bcd(t.minute()),
        bin_to_bcd(t.hour()),
        t.weekday().index() + 1,
        bin_to_bcd(d.day()),
        bin_to_bcd(d.month()),
        bin_to_bcd((d.year() - 2000) as u8),
    ]
}

/// The clock driver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rtc {
    chip: Chip,
}

impl Rtc {
    pub const fn new(chip: Chip) -> Rtc {
        Rtc { chip }
    }

    pub const fn chip(&self) -> Chip {
        self.chip
    }

    /// Makes sure a DS3231 keeps time on its backup battery. Leaves a halted
    /// DS1307 halted: its time would be wrong anyway until it is set.
    pub fn init<I: I2c>(&mut self, i2c: &mut I) -> Result<(), RtcError> {
        if self.chip == Chip::Ds3231 {
            let mut control = [0u8];
            i2c.write_read(ADDRESS, &[REG_DS3231_CONTROL], &mut control)
                .map_err(|_| RtcError::Bus)?;
            if control[0] & EOSC != 0 {
                i2c.write(ADDRESS, &[REG_DS3231_CONTROL, control[0] & !EOSC])
                    .map_err(|_| RtcError::Bus)?;
            }
        }
        Ok(())
    }

    /// Reads the current time. Fails with [`RtcError::NotSet`] if the chip
    /// reports a power loss since it was last set.
    pub fn now<I: I2c>(&mut self, i2c: &mut I) -> Result<DateTime, RtcError> {
        let mut regs = [0u8; 7];
        i2c.write_read(ADDRESS, &[REG_SECONDS], &mut regs)
            .map_err(|_| RtcError::Bus)?;
        match self.chip {
            Chip::Ds1307 if regs[0] & CLOCK_HALT != 0 => return Err(RtcError::NotSet),
            Chip::Ds3231 => {
                let mut status = [0u8];
                i2c.write_read(ADDRESS, &[REG_DS3231_STATUS], &mut status)
                    .map_err(|_| RtcError::Bus)?;
                if status[0] & OSF != 0 {
                    return Err(RtcError::NotSet);
                }
            }
            Chip::Ds1307 => {}
        }
        decode_time(&regs)
    }

    /// Sets the time and clears the power-loss flag.
    pub fn set<I: I2c>(&mut self, i2c: &mut I, time: &DateTime) -> Result<(), RtcError> {
        let regs = encode_time(time);
        let mut buf = [0u8; 8];
        buf[0] = REG_SECONDS;
        buf[1..].copy_from_slice(&regs);
        i2c.write(ADDRESS, &buf).map_err(|_| RtcError::Bus)?;
        if self.chip == Chip::Ds3231 {
            let mut status = [0u8];
            i2c.write_read(ADDRESS, &[REG_DS3231_STATUS], &mut status)
                .map_err(|_| RtcError::Bus)?;
            i2c.write(ADDRESS, &[REG_DS3231_STATUS, status[0] & !OSF])
                .map_err(|_| RtcError::Bus)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_hal::i2c::{ErrorKind, ErrorType, Operation};

    /// Register file of a clock chip, with a register pointer.
    struct FakeRtc {
        regs: [u8; 64],
        ptr: usize,
    }

    impl ErrorType for FakeRtc {
        type Error = ErrorKind;
    }

    impl I2c for FakeRtc {
        fn transaction(&mut self, address: u8, ops: &mut [Operation<'_>]) -> Result<(), ErrorKind> {
            assert_eq!(address, ADDRESS);
            for op in ops {
                match op {
                    Operation::Write(w) => {
                        self.ptr = w[0] as usize;
                        for &b in &w[1..] {
                            self.regs[self.ptr] = b;
                            self.ptr += 1;
                        }
                    }
                    Operation::Read(r) => {
                        for b in r.iter_mut() {
                            *b = self.regs[self.ptr];
                            self.ptr += 1;
                        }
                    }
                }
            }
            Ok(())
        }
    }

    fn time(y: u16, mo: u8, d: u8, h: u8, mi: u8, s: u8) -> DateTime {
        DateTime::new(Date::new(y, mo, d).unwrap(), h, mi, s).unwrap()
    }

    #[test]
    fn bcd() {
        assert_eq!(bcd_to_bin(0x59), Some(59));
        assert_eq!(bcd_to_bin(0x5a), None);
        assert_eq!(bin_to_bcd(47), 0x47);
    }

    #[test]
    fn encode_decode_round_trip() {
        let t = time(2026, 12, 21, 19, 45, 3);
        let regs = encode_time(&t);
        assert_eq!(regs, [0x03, 0x45, 0x19, 1, 0x21, 0x12, 0x26]);
        assert_eq!(decode_time(&regs), Ok(t));
    }

    #[test]
    fn twelve_hour_mode() {
        // 12:30 AM is 00:30; 12:05 PM is 12:05; 7 PM is 19.
        let mut regs = [0, 0x30, MODE_12H | 0x12, 1, 0x01, 0x01, 0x26];
        assert_eq!(decode_time(&regs).unwrap().hour(), 0);
        regs[2] = MODE_12H | 0x20 | 0x12;
        assert_eq!(decode_time(&regs).unwrap().hour(), 12);
        regs[2] = MODE_12H | 0x20 | 0x07;
        assert_eq!(decode_time(&regs).unwrap().hour(), 19);
        regs[2] = MODE_12H | 0x13;
        assert_eq!(decode_time(&regs), Err(RtcError::Invalid));
    }

    #[test]
    fn impossible_dates_are_invalid() {
        assert_eq!(
            decode_time(&[0, 0, 0, 1, 0x30, 0x02, 0x26]),
            Err(RtcError::Invalid)
        );
        assert_eq!(
            decode_time(&[0, 0, 0x24, 1, 0x01, 0x01, 0x26]),
            Err(RtcError::Invalid)
        );
    }

    #[test]
    fn ds3231_power_loss_flag() {
        let mut bus = FakeRtc {
            regs: [0; 64],
            ptr: 0,
        };
        bus.regs[REG_DS3231_STATUS as usize] = OSF;
        bus.regs[REG_DS3231_CONTROL as usize] = EOSC | 0x1c;
        let mut rtc = Rtc::new(Chip::Ds3231);
        rtc.init(&mut bus).unwrap();
        assert_eq!(
            bus.regs[REG_DS3231_CONTROL as usize], 0x1c,
            "oscillator enabled on battery"
        );
        assert_eq!(rtc.now(&mut bus), Err(RtcError::NotSet));
        let t = time(2030, 6, 15, 8, 0, 0);
        rtc.set(&mut bus, &t).unwrap();
        assert_eq!(bus.regs[REG_DS3231_STATUS as usize] & OSF, 0);
        assert_eq!(rtc.now(&mut bus), Ok(t));
    }

    #[test]
    fn ds1307_clock_halt() {
        let mut bus = FakeRtc {
            regs: [0; 64],
            ptr: 0,
        };
        bus.regs[0] = CLOCK_HALT;
        let mut rtc = Rtc::new(Chip::Ds1307);
        rtc.init(&mut bus).unwrap();
        assert_eq!(rtc.now(&mut bus), Err(RtcError::NotSet));
        let t = time(2026, 1, 2, 3, 4, 5);
        rtc.set(&mut bus, &t).unwrap();
        assert_eq!(bus.regs[0] & CLOCK_HALT, 0);
        assert_eq!(rtc.now(&mut bus), Ok(t));
    }
}
