//! Temperatures as fixed-point hundredths of a degree Celsius.

use core::fmt;

/// A temperature in hundredths of a degree Celsius. Fixed point keeps set
/// points exact (21.5 °C is exactly 2150) and comparisons deterministic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Temperature(i16);

impl Temperature {
    pub const ZERO: Temperature = Temperature(0);

    /// From hundredths of a degree.
    pub const fn from_centi(centi: i16) -> Temperature {
        Temperature(centi)
    }

    /// From tenths of a degree, saturating.
    pub const fn from_deci(deci: i16) -> Temperature {
        Temperature(deci.saturating_mul(10))
    }

    /// From a float, rounded to the nearest hundredth and saturating. NaN
    /// becomes zero; callers should validate sensor values first.
    pub fn from_celsius_f32(celsius: f32) -> Temperature {
        let centi = celsius * 100.0;
        let rounded = if centi >= 0.0 {
            centi + 0.5
        } else {
            centi - 0.5
        };
        // `as` saturates and maps NaN to 0.
        Temperature(rounded as i16)
    }

    pub const fn centi(self) -> i16 {
        self.0
    }

    /// Rounded to the nearest tenth of a degree, halves away from zero.
    pub const fn deci_rounded(self) -> i16 {
        // Widened so that the rounding offset cannot overflow at the extremes.
        let c = self.0 as i32;
        (if c >= 0 { (c + 5) / 10 } else { (c - 5) / 10 }) as i16
    }

    /// The same temperature rounded to a whole tenth of a degree.
    #[must_use]
    pub const fn round_to_deci(self) -> Temperature {
        Temperature::from_deci(self.deci_rounded())
    }

    #[must_use]
    pub const fn saturating_add(self, other: Temperature) -> Temperature {
        Temperature(self.0.saturating_add(other.0))
    }

    #[must_use]
    pub const fn saturating_sub(self, other: Temperature) -> Temperature {
        Temperature(self.0.saturating_sub(other.0))
    }

    #[must_use]
    pub fn clamp_to(self, min: Temperature, max: Temperature) -> Temperature {
        Temperature(self.0.clamp(min.0, max.0))
    }

    /// `self + steps * step`, clamped to [`min`, `max`].
    #[must_use]
    pub fn stepped(
        self,
        steps: i32,
        step: Temperature,
        min: Temperature,
        max: Temperature,
    ) -> Temperature {
        let raw = (self.0 as i32).saturating_add(steps.saturating_mul(step.0 as i32));
        Temperature(raw.clamp(min.0 as i32, max.0 as i32) as i16)
    }
}

impl fmt::Display for Temperature {
    /// Formats with one decimal, e.g. `21.5` or `-0.3` (no unit).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let deci = self.deci_rounded();
        let sign = if deci < 0 { "-" } else { "" };
        let abs = deci.unsigned_abs();
        write!(f, "{}{}.{}", sign, abs / 10, abs % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::{String, ToString};

    fn text(t: Temperature) -> String {
        t.to_string()
    }

    #[test]
    fn display_rounds_to_one_decimal() {
        assert_eq!(text(Temperature::from_centi(2150)), "21.5");
        assert_eq!(text(Temperature::from_centi(2154)), "21.5");
        assert_eq!(text(Temperature::from_centi(2155)), "21.6");
        assert_eq!(text(Temperature::from_centi(-30)), "-0.3");
        assert_eq!(text(Temperature::from_centi(-4)), "0.0");
        assert_eq!(text(Temperature::from_centi(-5)), "-0.1");
        assert_eq!(text(Temperature::from_centi(0)), "0.0");
        assert_eq!(text(Temperature::from_centi(i16::MIN)), "-327.7");
    }

    #[test]
    fn float_conversion_rounds_and_saturates() {
        assert_eq!(
            Temperature::from_celsius_f32(21.004),
            Temperature::from_centi(2100)
        );
        assert_eq!(
            Temperature::from_celsius_f32(21.005),
            Temperature::from_centi(2101)
        );
        assert_eq!(
            Temperature::from_celsius_f32(-1.006),
            Temperature::from_centi(-101)
        );
        assert_eq!(
            Temperature::from_celsius_f32(1e9),
            Temperature::from_centi(i16::MAX)
        );
        assert_eq!(Temperature::from_celsius_f32(f32::NAN), Temperature::ZERO);
    }

    #[test]
    fn stepping_clamps() {
        let min = Temperature::from_deci(50);
        let max = Temperature::from_deci(300);
        let step = Temperature::from_deci(1);
        let t = Temperature::from_deci(215);
        assert_eq!(t.stepped(3, step, min, max), Temperature::from_deci(218));
        assert_eq!(t.stepped(-1000, step, min, max), min);
        assert_eq!(t.stepped(i32::MAX, step, min, max), max);
        assert_eq!(
            Temperature::from_deci(i16::MAX),
            Temperature::from_centi(i16::MAX)
        );
    }

    #[test]
    fn rounding_to_tenths() {
        assert_eq!(
            Temperature::from_centi(2149).round_to_deci(),
            Temperature::from_centi(2150)
        );
        assert_eq!(Temperature::from_centi(-2149).deci_rounded(), -215);
    }
}
