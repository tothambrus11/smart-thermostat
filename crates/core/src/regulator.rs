//! Two-point (hysteresis) control of the heating relay, with protection
//! against short cycling and a fail-safe for sensor faults.

use crate::temperature::Temperature;

/// Tuning of the [`Regulator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegulatorConfig {
    /// Heating starts at `target - hysteresis` and stops at
    /// `target + hysteresis`.
    pub hysteresis: Temperature,
    /// Once on, the relay stays on at least this long (unless the sensor
    /// fails), so the boiler is not switched off right after starting.
    pub min_on_ms: u32,
    /// Once off, the relay stays off at least this long, so the boiler is not
    /// restarted immediately.
    pub min_off_ms: u32,
}

impl Default for RegulatorConfig {
    fn default() -> Self {
        RegulatorConfig {
            hysteresis: Temperature::from_centi(30),
            min_on_ms: 60_000,
            min_off_ms: 120_000,
        }
    }
}

/// What the regulator decided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegulatorOutput {
    /// The relay state to apply.
    pub relay: bool,
    /// Whether heat is wanted. Differs from `relay` while a minimum on or
    /// off time holds the relay back.
    pub demand: bool,
}

/// The heating controller.
///
/// Within the hysteresis band the relay keeps its state. When the target
/// changes, the band is re-entered from a fresh decision (heat if below the
/// new target), so turning the set point up reacts at once, as in the
/// original firmware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regulator {
    relay: bool,
    demand: bool,
    last_switch_ms: Option<u64>,
    last_target: Option<Temperature>,
}

impl Default for Regulator {
    fn default() -> Self {
        Regulator::new()
    }
}

impl Regulator {
    /// A regulator that has just powered up. Power-up counts as switching
    /// the relay off at time 0, so the minimum off time also protects the
    /// boiler from a device that keeps rebooting.
    pub const fn new() -> Regulator {
        Regulator {
            relay: false,
            demand: false,
            last_switch_ms: Some(0),
            last_target: None,
        }
    }

    pub const fn relay(&self) -> bool {
        self.relay
    }

    /// Runs one control step. `measured` is `None` when no valid reading is
    /// available, which switches the relay off immediately (fail-safe).
    pub fn update(
        &mut self,
        now_ms: u64,
        measured: Option<Temperature>,
        target: Temperature,
        config: &RegulatorConfig,
    ) -> RegulatorOutput {
        let Some(temp) = measured else {
            self.demand = false;
            self.last_target = None;
            if self.relay {
                self.switch(now_ms, false);
            }
            return self.output();
        };
        let target_changed = self.last_target != Some(target);
        self.last_target = Some(target);
        self.demand = if target_changed {
            temp < target
        } else if self.demand {
            temp < target.saturating_add(config.hysteresis)
        } else {
            temp <= target.saturating_sub(config.hysteresis)
        };
        if self.demand != self.relay {
            let min_ms = if self.relay {
                config.min_on_ms
            } else {
                config.min_off_ms
            };
            let allowed = match self.last_switch_ms {
                None => true,
                Some(at) => now_ms.saturating_sub(at) >= min_ms as u64,
            };
            if allowed {
                self.switch(now_ms, self.demand);
            }
        }
        self.output()
    }

    fn switch(&mut self, now_ms: u64, on: bool) {
        self.relay = on;
        self.last_switch_ms = Some(now_ms);
    }

    fn output(&self) -> RegulatorOutput {
        RegulatorOutput {
            relay: self.relay,
            demand: self.demand,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(deci: i16) -> Option<Temperature> {
        Some(Temperature::from_deci(deci))
    }
    fn target(deci: i16) -> Temperature {
        Temperature::from_deci(deci)
    }
    fn instant() -> RegulatorConfig {
        RegulatorConfig {
            hysteresis: Temperature::from_deci(5),
            min_on_ms: 0,
            min_off_ms: 0,
        }
    }

    #[test]
    fn hysteresis_band() {
        let cfg = instant();
        let mut r = Regulator::new();
        assert!(r.update(0, c(200), target(210), &cfg).relay);
        assert!(
            r.update(1, c(214), target(210), &cfg).relay,
            "keeps heating inside the band"
        );
        assert!(
            !r.update(2, c(215), target(210), &cfg).relay,
            "stops at target + hysteresis"
        );
        assert!(
            !r.update(3, c(206), target(210), &cfg).relay,
            "stays off inside the band"
        );
        assert!(
            r.update(4, c(205), target(210), &cfg).relay,
            "restarts at target - hysteresis"
        );
    }

    #[test]
    fn target_change_decides_afresh() {
        let cfg = instant();
        let mut r = Regulator::new();
        r.update(0, c(212), target(210), &cfg);
        assert!(!r.relay());
        assert!(
            r.update(1, c(212), target(215), &cfg).relay,
            "raising the target heats at once"
        );
        assert!(
            !r.update(2, c(212), target(205), &cfg).relay,
            "lowering it stops at once"
        );
    }

    #[test]
    fn sensor_failure_turns_heating_off_immediately() {
        let cfg = RegulatorConfig {
            min_on_ms: 1_000_000,
            ..instant()
        };
        let mut r = Regulator::new();
        assert!(r.update(0, c(150), target(210), &cfg).relay);
        let out = r.update(1, None, target(210), &cfg);
        assert!(!out.relay && !out.demand);
        assert!(
            r.update(2, c(150), target(210), &cfg).relay,
            "recovers when readings return"
        );
    }

    #[test]
    fn minimum_off_time_delays_restart() {
        let cfg = RegulatorConfig {
            min_off_ms: 1000,
            min_on_ms: 0,
            ..instant()
        };
        let mut r = Regulator::new();
        assert!(
            !r.update(0, c(200), target(210), &cfg).relay,
            "power-up counts as switching off"
        );
        assert!(r.update(1000, c(200), target(210), &cfg).relay);
        assert!(!r.update(1010, c(220), target(210), &cfg).relay);
        let held = r.update(1020, c(200), target(210), &cfg);
        assert!(
            held.demand && !held.relay,
            "demand is visible while held back"
        );
        assert!(!r.update(2009, c(200), target(210), &cfg).relay);
        assert!(r.update(2010, c(200), target(210), &cfg).relay);
    }

    #[test]
    fn minimum_on_time_delays_stop() {
        let cfg = RegulatorConfig {
            min_on_ms: 500,
            min_off_ms: 0,
            ..instant()
        };
        let mut r = Regulator::new();
        r.update(0, c(200), target(210), &cfg);
        assert!(r.update(100, c(230), target(210), &cfg).relay);
        assert!(!r.update(500, c(230), target(210), &cfg).relay);
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let cfg = RegulatorConfig {
            hysteresis: Temperature::from_centi(i16::MAX),
            ..instant()
        };
        let mut r = Regulator::new();
        r.update(
            0,
            Some(Temperature::from_centi(i16::MIN)),
            Temperature::from_centi(i16::MAX),
            &cfg,
        );
        r.update(
            u64::MAX,
            Some(Temperature::from_centi(i16::MAX)),
            Temperature::from_centi(i16::MAX),
            &cfg,
        );
    }
}
