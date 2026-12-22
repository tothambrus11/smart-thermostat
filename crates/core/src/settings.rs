//! User settings and their limits.

use crate::temperature::Temperature;

/// Lowest set point the user can choose (frost protection).
pub const SETPOINT_MIN: Temperature = Temperature::from_deci(50);
/// Highest set point the user can choose.
pub const SETPOINT_MAX: Temperature = Temperature::from_deci(300);
/// Set points move in steps of a tenth of a degree.
pub const SETPOINT_STEP: Temperature = Temperature::from_deci(1);

pub const HYSTERESIS_MIN: Temperature = Temperature::from_deci(1);
pub const HYSTERESIS_MAX: Temperature = Temperature::from_deci(20);
pub const SENSOR_OFFSET_LIMIT: Temperature = Temperature::from_deci(50);

/// Display brightness levels 1..=BRIGHTNESS_LEVELS.
pub const BRIGHTNESS_LEVELS: u8 = 4;

/// A four-digit PIN that locks the menus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pin([u8; 4]);

impl Pin {
    /// The factory PIN, 0000.
    pub const DEFAULT: Pin = Pin([0; 4]);

    /// A PIN from four digits 0–9.
    pub fn new(digits: [u8; 4]) -> Option<Pin> {
        if digits.iter().all(|&d| d <= 9) {
            Some(Pin(digits))
        } else {
            None
        }
    }

    pub const fn digits(&self) -> [u8; 4] {
        self.0
    }

    /// Compares in constant time, so timing reveals nothing about the PIN.
    pub fn matches(&self, attempt: &[u8; 4]) -> bool {
        let diff = self
            .0
            .iter()
            .zip(attempt)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        diff == 0
    }
}

/// When the screen dims after the last button press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimTimeout {
    Never,
    Seconds30,
    #[default]
    Minute1,
    Minutes5,
}

impl DimTimeout {
    pub const ALL: [DimTimeout; 4] = [
        DimTimeout::Never,
        DimTimeout::Seconds30,
        DimTimeout::Minute1,
        DimTimeout::Minutes5,
    ];

    /// The timeout in milliseconds, `None` for never.
    pub const fn millis(self) -> Option<u64> {
        match self {
            DimTimeout::Never => None,
            DimTimeout::Seconds30 => Some(30_000),
            DimTimeout::Minute1 => Some(60_000),
            DimTimeout::Minutes5 => Some(300_000),
        }
    }

    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(code: u8) -> Option<DimTimeout> {
        match code {
            0 => Some(DimTimeout::Never),
            1 => Some(DimTimeout::Seconds30),
            2 => Some(DimTimeout::Minute1),
            3 => Some(DimTimeout::Minutes5),
            _ => None,
        }
    }
}

/// The language of the user interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Hungarian,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Hungarian];

    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(code: u8) -> Option<Language> {
        match code {
            0 => Some(Language::English),
            1 => Some(Language::Hungarian),
            _ => None,
        }
    }
}

/// Everything the user can configure besides the schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The set point when no interval is active ("normal temperature").
    pub default_temperature: Temperature,
    /// Half-width of the regulator's band.
    pub hysteresis: Temperature,
    /// Added to every sensor reading, to calibrate the sensor.
    pub sensor_offset: Temperature,
    /// 1 (dimmest) to [`BRIGHTNESS_LEVELS`].
    pub brightness: u8,
    pub dim_timeout: DimTimeout,
    /// Whether the menus ask for the PIN.
    pub lock_enabled: bool,
    pub pin: Pin,
    pub language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_temperature: Temperature::from_deci(215),
            hysteresis: Temperature::from_deci(3),
            sensor_offset: Temperature::ZERO,
            brightness: BRIGHTNESS_LEVELS,
            dim_timeout: DimTimeout::default(),
            lock_enabled: false,
            pin: Pin::DEFAULT,
            language: Language::English,
        }
    }
}

impl Settings {
    /// Whether every field is within its limits (used to validate stored
    /// data).
    pub fn is_valid(&self) -> bool {
        (SETPOINT_MIN..=SETPOINT_MAX).contains(&self.default_temperature)
            && (HYSTERESIS_MIN..=HYSTERESIS_MAX).contains(&self.hysteresis)
            && (Temperature::ZERO.saturating_sub(SENSOR_OFFSET_LIMIT)..=SENSOR_OFFSET_LIMIT)
                .contains(&self.sensor_offset)
            && (1..=BRIGHTNESS_LEVELS).contains(&self.brightness)
    }

    /// Forgets the PIN: back to 0000 and unlocked.
    pub fn reset_pin(&mut self) {
        self.pin = Pin::DEFAULT;
        self.lock_enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        assert!(Settings::default().is_valid());
    }

    #[test]
    fn invalid_settings_are_detected() {
        assert!(!Settings {
            brightness: 0,
            ..Settings::default()
        }
        .is_valid());
        assert!(!Settings {
            default_temperature: Temperature::from_deci(400),
            ..Settings::default()
        }
        .is_valid());
        assert!(!Settings {
            sensor_offset: Temperature::from_deci(-51),
            ..Settings::default()
        }
        .is_valid());
    }

    #[test]
    fn pins() {
        assert!(Pin::new([1, 2, 3, 10]).is_none());
        let pin = Pin::new([1, 2, 3, 4]).unwrap();
        assert!(pin.matches(&[1, 2, 3, 4]));
        assert!(!pin.matches(&[1, 2, 3, 5]));
        let mut s = Settings {
            pin,
            lock_enabled: true,
            ..Settings::default()
        };
        s.reset_pin();
        assert_eq!(s.pin, Pin::DEFAULT);
        assert!(!s.lock_enabled);
    }

    #[test]
    fn language_codes_round_trip() {
        for l in Language::ALL {
            assert_eq!(Language::from_code(l.code()), Some(l));
        }
        assert_eq!(Language::from_code(2), None);
    }

    #[test]
    fn dim_timeout_codes_round_trip() {
        for t in DimTimeout::ALL {
            assert_eq!(DimTimeout::from_code(t.code()), Some(t));
        }
        assert_eq!(DimTimeout::from_code(9), None);
        assert_eq!(DimTimeout::Never.millis(), None);
    }
}
