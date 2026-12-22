//! Byte-level encoding of [`PersistentState`] into a versioned, checksummed
//! record.
//!
//! Record layout (little endian):
//!
//! ```text
//! offset  size  field
//! 0       4     magic "THRM"
//! 4       1     format version (2; version 1 is still read)
//! 5       4     sequence number (newest record wins)
//! 9       2     payload length n
//! 11      n     payload
//! 11+n    4     CRC-32 (IEEE) of bytes 4 .. 11+n
//! ```
//!
//! Version 2 added the language, as the payload's last byte. A version 1
//! record (from older firmware) reads as English.

use crate::night::NightOverride;
use crate::schedule::{Interval, IntervalKind, Repeat, Schedule, MAX_INTERVALS};
use crate::settings::{DimTimeout, Language, Pin, Settings};
use crate::temperature::Temperature;
use crate::thermostat::PersistentState;
use crate::time::{Date, DateTime, TimeOfDay, WeekdaySet};

pub const MAGIC: [u8; 4] = *b"THRM";
pub const FORMAT_VERSION: u8 = 2;
/// The oldest format version still read.
pub const OLDEST_VERSION: u8 = 1;
pub const HEADER_LEN: usize = 11;
pub const CRC_LEN: usize = 4;
/// Upper bound of an encoded record; buffers of this size always suffice.
pub const MAX_RECORD_LEN: usize = 256;

/// Why a record could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Not a record (blank or foreign data).
    BadMagic,
    /// Written by a newer firmware.
    UnsupportedVersion(u8),
    /// The record is cut short or its length field is impossible.
    Truncated,
    /// The checksum does not match (torn write or bit rot).
    BadChecksum,
    /// The checksum matches but a field is out of range.
    InvalidValue,
}

/// CRC-32 (IEEE 802.3, reflected, as used by zlib).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

struct Writer<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl Writer<'_> {
    fn u8(&mut self, v: u8) {
        // The buffer is MAX_RECORD_LEN, which the largest state fits in (see
        // the `largest_state_fits` test), so this cannot run out.
        if let Some(slot) = self.buf.get_mut(self.pos) {
            *slot = v;
        }
        self.pos += 1;
    }
    fn bytes(&mut self, v: &[u8]) {
        for &b in v {
            self.u8(b);
        }
    }
    fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.bytes(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.u8(v as u8);
    }
    fn temperature(&mut self, t: Temperature) {
        self.i16(t.centi());
    }
    fn date(&mut self, d: Date) {
        self.u16(d.year());
        self.u8(d.month());
        self.u8(d.day());
    }
    fn time(&mut self, t: TimeOfDay) {
        self.u8(t.hour());
        self.u8(t.minute());
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

type R<T> = Result<T, DecodeError>;

impl Reader<'_> {
    fn u8(&mut self) -> R<u8> {
        let v = *self.buf.get(self.pos).ok_or(DecodeError::Truncated)?;
        self.pos += 1;
        Ok(v)
    }
    fn array<const N: usize>(&mut self) -> R<[u8; N]> {
        let mut out = [0u8; N];
        for b in &mut out {
            *b = self.u8()?;
        }
        Ok(out)
    }
    fn u16(&mut self) -> R<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn i16(&mut self) -> R<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> R<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn bool(&mut self) -> R<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(DecodeError::InvalidValue),
        }
    }
    fn temperature(&mut self) -> R<Temperature> {
        Ok(Temperature::from_centi(self.i16()?))
    }
    fn date(&mut self) -> R<Date> {
        let (y, m, d) = (self.u16()?, self.u8()?, self.u8()?);
        Date::new(y, m, d).ok_or(DecodeError::InvalidValue)
    }
    fn time(&mut self) -> R<TimeOfDay> {
        let (h, m) = (self.u8()?, self.u8()?);
        TimeOfDay::new(h, m).ok_or(DecodeError::InvalidValue)
    }
    fn datetime(&mut self) -> R<DateTime> {
        let date = self.date()?;
        let (h, m, s) = (self.u8()?, self.u8()?, self.u8()?);
        DateTime::new(date, h, m, s).ok_or(DecodeError::InvalidValue)
    }
}

fn write_payload(w: &mut Writer<'_>, state: &PersistentState) {
    let s = &state.settings;
    w.temperature(s.default_temperature);
    w.temperature(s.hysteresis);
    w.temperature(s.sensor_offset);
    w.u8(s.brightness);
    w.u8(s.dim_timeout.code());
    w.bool(s.lock_enabled);
    w.bytes(&s.pin.digits());

    let (tag, until) = match state.night {
        NightOverride::None => (0, None),
        NightOverride::ForceNight { until } => (1, Some(until)),
        NightOverride::ForceDay { until } => (2, Some(until)),
    };
    w.u8(tag);
    let until = until.unwrap_or(DateTime::at(Date::MIN, TimeOfDay::MIDNIGHT));
    w.date(until.date());
    w.u8(until.hour());
    w.u8(until.minute());
    w.u8(until.second());

    let intervals = state.schedule.as_slice();
    w.u8(intervals.len() as u8);
    for i in intervals {
        w.u8(match i.kind() {
            IntervalKind::Night => 0,
            IntervalKind::Custom => 1,
        });
        w.bool(i.enabled);
        w.temperature(i.temperature);
        w.u8(match i.repeat {
            Repeat::Daily => 0,
            Repeat::Weekly => 1,
            Repeat::Once => 2,
        });
        w.time(i.start);
        w.time(i.end);
        w.u8(i.days.bits());
        w.date(i.start_date);
        w.date(i.end_date);
    }
    w.u8(s.language.code());
}

fn read_payload(r: &mut Reader<'_>, version: u8) -> R<PersistentState> {
    let mut settings = Settings {
        default_temperature: r.temperature()?,
        hysteresis: r.temperature()?,
        sensor_offset: r.temperature()?,
        brightness: r.u8()?,
        dim_timeout: DimTimeout::from_code(r.u8()?).ok_or(DecodeError::InvalidValue)?,
        lock_enabled: r.bool()?,
        pin: Pin::new(r.array()?).ok_or(DecodeError::InvalidValue)?,
        language: Language::English,
    };
    if !settings.is_valid() {
        return Err(DecodeError::InvalidValue);
    }

    let tag = r.u8()?;
    let until = r.datetime()?;
    let night = match tag {
        0 => NightOverride::None,
        1 => NightOverride::ForceNight { until },
        2 => NightOverride::ForceDay { until },
        _ => return Err(DecodeError::InvalidValue),
    };

    let count = r.u8()? as usize;
    if count > MAX_INTERVALS {
        return Err(DecodeError::InvalidValue);
    }
    let mut intervals = [Interval::night(); MAX_INTERVALS];
    for slot in intervals.iter_mut().take(count) {
        let kind = match r.u8()? {
            0 => IntervalKind::Night,
            1 => IntervalKind::Custom,
            _ => return Err(DecodeError::InvalidValue),
        };
        let enabled = r.bool()?;
        let temperature = r.temperature()?;
        if !(crate::settings::SETPOINT_MIN..=crate::settings::SETPOINT_MAX).contains(&temperature) {
            return Err(DecodeError::InvalidValue);
        }
        let repeat = match r.u8()? {
            0 => Repeat::Daily,
            1 => Repeat::Weekly,
            2 => Repeat::Once,
            _ => return Err(DecodeError::InvalidValue),
        };
        let start = r.time()?;
        let end = r.time()?;
        let days = r.u8()?;
        if days > 0x7f {
            return Err(DecodeError::InvalidValue);
        }
        let start_date = r.date()?;
        let end_date = r.date()?;
        *slot = Interval::from_parts(
            kind,
            enabled,
            temperature,
            repeat,
            start,
            end,
            WeekdaySet::from_bits(days),
            start_date,
            end_date,
        );
    }
    let schedule =
        Schedule::from_intervals(&intervals[..count]).ok_or(DecodeError::InvalidValue)?;
    if version >= 2 {
        settings.language = Language::from_code(r.u8()?).ok_or(DecodeError::InvalidValue)?;
    }
    Ok(PersistentState {
        settings,
        schedule,
        night,
    })
}

/// Encodes `state` as a record with sequence number `seq` into `buf`;
/// returns the record's length.
pub fn encode(state: &PersistentState, seq: u32, buf: &mut [u8; MAX_RECORD_LEN]) -> usize {
    let mut w = Writer {
        buf: &mut buf[..],
        pos: 0,
    };
    w.bytes(&MAGIC);
    w.u8(FORMAT_VERSION);
    w.u32(seq);
    w.u16(0); // payload length, patched below
    write_payload(&mut w, state);
    let payload_len = w.pos - HEADER_LEN;
    let end = w.pos;
    buf[9..11].copy_from_slice(&(payload_len as u16).to_le_bytes());
    let crc = crc32(&buf[4..end]);
    buf[end..end + CRC_LEN].copy_from_slice(&crc.to_le_bytes());
    end + CRC_LEN
}

/// The sequence number and length of a record, read from its header alone.
pub fn peek_header(bytes: &[u8]) -> Result<(u32, usize), DecodeError> {
    let (_, seq, len) = header(bytes)?;
    Ok((seq, len))
}

/// The format version, sequence number and length of a record.
fn header(bytes: &[u8]) -> Result<(u8, u32, usize), DecodeError> {
    let mut r = Reader { buf: bytes, pos: 0 };
    if r.array::<4>()? != MAGIC {
        return Err(DecodeError::BadMagic);
    }
    let version = r.u8()?;
    if !(OLDEST_VERSION..=FORMAT_VERSION).contains(&version) {
        return Err(DecodeError::UnsupportedVersion(version));
    }
    let seq = r.u32()?;
    let len = HEADER_LEN + r.u16()? as usize + CRC_LEN;
    if len > MAX_RECORD_LEN {
        return Err(DecodeError::Truncated);
    }
    Ok((version, seq, len))
}

/// Decodes a record; returns its sequence number and state.
pub fn decode(bytes: &[u8]) -> Result<(u32, PersistentState), DecodeError> {
    let (version, seq, len) = header(bytes)?;
    if bytes.len() < len {
        return Err(DecodeError::Truncated);
    }
    let crc_at = len - CRC_LEN;
    let stored = u32::from_le_bytes([
        bytes[crc_at],
        bytes[crc_at + 1],
        bytes[crc_at + 2],
        bytes[crc_at + 3],
    ]);
    if crc32(&bytes[4..crc_at]) != stored {
        return Err(DecodeError::BadChecksum);
    }
    let mut r = Reader {
        buf: &bytes[..crc_at],
        pos: HEADER_LEN,
    };
    let state = read_payload(&mut r, version)?;
    if r.pos != crc_at {
        return Err(DecodeError::InvalidValue);
    }
    Ok((seq, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Pin;

    fn rich_state() -> PersistentState {
        let mut s = PersistentState::default();
        s.settings.default_temperature = Temperature::from_deci(205);
        s.settings.lock_enabled = true;
        s.settings.pin = Pin::new([4, 0, 9, 1]).unwrap();
        s.settings.dim_timeout = DimTimeout::Minutes5;
        s.settings.sensor_offset = Temperature::from_centi(-120);
        s.settings.language = Language::Hungarian;
        let today = Date::new(2026, 12, 21).unwrap();
        for _ in 1..MAX_INTERVALS {
            let i = s.schedule.add(today).unwrap();
            let iv = s.schedule.get_mut(i).unwrap();
            iv.repeat = Repeat::ALL[i % 3];
            iv.enabled = i % 2 == 0;
            iv.temperature = Temperature::from_deci(150 + i as i16);
            iv.days = WeekdaySet::from_bits(i as u8);
            iv.end_date = today.add_days(i as i32);
        }
        s.schedule.move_down(0).unwrap();
        s.night = NightOverride::ForceDay {
            until: DateTime::new(today, 6, 0, 0).unwrap(),
        };
        s
    }

    #[test]
    fn crc_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn round_trip() {
        for state in [PersistentState::default(), rich_state()] {
            let mut buf = [0u8; MAX_RECORD_LEN];
            let len = encode(&state, 42, &mut buf);
            assert_eq!(decode(&buf[..len]), Ok((42, state)));
        }
    }

    #[test]
    fn largest_state_fits() {
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&rich_state(), 1, &mut buf);
        assert!(len <= MAX_RECORD_LEN, "{len}");
        assert_eq!(peek_header(&buf).unwrap(), (1, len));
    }

    #[test]
    fn every_single_bit_flip_is_detected() {
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&rich_state(), 7, &mut buf);
        for byte in 0..len {
            for bit in 0..8 {
                let mut copy = buf;
                copy[byte] ^= 1 << bit;
                assert!(
                    decode(&copy[..len]).is_err(),
                    "flip at byte {byte} bit {bit} went unnoticed"
                );
            }
        }
    }

    #[test]
    fn blank_flash_and_truncation_are_rejected() {
        assert_eq!(decode(&[0xff; 64]), Err(DecodeError::BadMagic));
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&PersistentState::default(), 1, &mut buf);
        assert_eq!(decode(&buf[..len - 1]), Err(DecodeError::Truncated));
        assert_eq!(decode(&buf[..3]), Err(DecodeError::Truncated));
    }

    #[test]
    fn newer_versions_are_refused() {
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&PersistentState::default(), 1, &mut buf);
        buf[4] = FORMAT_VERSION + 1;
        assert_eq!(
            decode(&buf[..len]),
            Err(DecodeError::UnsupportedVersion(FORMAT_VERSION + 1))
        );
        buf[4] = 0;
        assert_eq!(decode(&buf[..len]), Err(DecodeError::UnsupportedVersion(0)));
    }

    /// Rewrites a record with a new last payload byte (or none) and version.
    fn rewrite(buf: &mut [u8; MAX_RECORD_LEN], len: usize, version: u8, last: Option<u8>) -> usize {
        let payload_end = len - CRC_LEN;
        let end = match last {
            Some(byte) => {
                buf[payload_end - 1] = byte;
                payload_end
            }
            None => payload_end - 1,
        };
        buf[4] = version;
        buf[9..11].copy_from_slice(&((end - HEADER_LEN) as u16).to_le_bytes());
        let crc = crc32(&buf[4..end]);
        buf[end..end + CRC_LEN].copy_from_slice(&crc.to_le_bytes());
        end + CRC_LEN
    }

    #[test]
    fn version_1_records_read_as_english() {
        let state = rich_state();
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&state, 5, &mut buf);
        // Version 1 had no language byte.
        let len = rewrite(&mut buf, len, 1, None);
        let mut expected = state;
        expected.settings.language = Language::English;
        assert_eq!(decode(&buf[..len]), Ok((5, expected)));
    }

    #[test]
    fn unknown_languages_are_rejected() {
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&rich_state(), 5, &mut buf);
        let len = rewrite(&mut buf, len, FORMAT_VERSION, Some(7));
        assert_eq!(decode(&buf[..len]), Err(DecodeError::InvalidValue));
    }

    #[test]
    fn checksummed_but_invalid_values_are_rejected() {
        let mut buf = [0u8; MAX_RECORD_LEN];
        let len = encode(&PersistentState::default(), 1, &mut buf);
        // Brightness 0 at payload offset 6, then fix up the checksum.
        buf[HEADER_LEN + 6] = 0;
        let crc = crc32(&buf[4..len - 4]);
        buf[len - 4..len].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(decode(&buf[..len]), Err(DecodeError::InvalidValue));
    }
}
