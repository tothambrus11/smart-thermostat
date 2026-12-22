//! The thermostat's state as a whole: settings, schedule, night mode and
//! regulator, and the rules that tie them together.

use crate::night::{NightMode, NightOverride, ToggleResult};
use crate::regulator::{Regulator, RegulatorConfig};
use crate::schedule::{Interval, Schedule};
use crate::settings::{Settings, SETPOINT_MAX, SETPOINT_MIN, SETPOINT_STEP};
use crate::temperature::Temperature;
use crate::time::{DateTime, TimeOfDay};

/// What survives a power cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PersistentState {
    pub settings: Settings,
    pub schedule: Schedule,
    pub night: NightOverride,
}

/// Where the current set point comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetSource {
    /// No interval is active: the default ("normal") temperature.
    Default,
    /// The interval at this position of the schedule.
    Interval(usize),
    /// The clock is not set, so the schedule cannot be followed and the
    /// default temperature applies.
    ClockUnset,
}

/// The outcome of one control step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub target: Temperature,
    pub source: TargetSource,
    /// Whether night mode is in effect.
    pub night: bool,
    /// The calibrated room temperature, if the sensor works.
    pub room: Option<Temperature>,
    /// The relay state.
    pub heating: bool,
    /// Whether heat is wanted (may lead `heating` by the anti-short-cycle
    /// delay).
    pub demand: bool,
}

/// Minimum relay on and off times, fixed per installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CycleLimits {
    pub min_on_ms: u32,
    pub min_off_ms: u32,
}

impl Default for CycleLimits {
    fn default() -> Self {
        let d = RegulatorConfig::default();
        CycleLimits {
            min_on_ms: d.min_on_ms,
            min_off_ms: d.min_off_ms,
        }
    }
}

/// The domain model. Every change to persistent state bumps
/// [`Thermostat::revision`], which the storage layer watches.
#[derive(Clone, Debug)]
pub struct Thermostat {
    settings: Settings,
    schedule: Schedule,
    night: NightMode,
    regulator: Regulator,
    limits: CycleLimits,
    revision: u32,
    status: Status,
    /// The night window the override's end was computed for.
    night_window: NightWindow,
}

/// The parts of the night interval an override's end depends on.
type NightWindow = (bool, TimeOfDay, TimeOfDay);

fn night_window(night: &Interval) -> NightWindow {
    (night.enabled, night.start, night.end)
}

impl Thermostat {
    pub fn new(state: PersistentState, limits: CycleLimits) -> Thermostat {
        Thermostat {
            settings: state.settings,
            schedule: state.schedule,
            night: NightMode::new(state.night),
            regulator: Regulator::new(),
            limits,
            revision: 0,
            status: Status {
                target: state.settings.default_temperature,
                source: TargetSource::ClockUnset,
                night: false,
                room: None,
                heating: false,
                demand: false,
            },
            night_window: night_window(state.schedule.night()),
        }
    }

    pub fn persistent_state(&self) -> PersistentState {
        PersistentState {
            settings: self.settings,
            schedule: self.schedule,
            night: self.night.override_state(),
        }
    }

    /// Increases whenever persistent state changes.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Mutable settings; counts as a change.
    pub fn settings_mut(&mut self) -> &mut Settings {
        self.touch();
        &mut self.settings
    }

    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// Mutable schedule; counts as a change.
    pub fn schedule_mut(&mut self) -> &mut Schedule {
        self.touch();
        &mut self.schedule
    }

    pub fn night_override(&self) -> NightOverride {
        self.night.override_state()
    }

    /// The result of the last [`Thermostat::update`].
    pub fn status(&self) -> Status {
        self.status
    }

    /// The set point and its source at `now` (`None` if the clock is unset).
    /// Expires stale night overrides first.
    pub fn target_at(&mut self, now: Option<DateTime>) -> (Temperature, TargetSource, bool) {
        let Some(now) = now else {
            return (
                self.settings.default_temperature,
                TargetSource::ClockUnset,
                false,
            );
        };
        let night = *self.schedule.night();
        let window = night_window(&night);
        if window != self.night_window {
            self.night_window = window;
            if self.night.retarget(&night, now) {
                self.touch();
            }
        }
        if self.night.expire(&night, now) {
            self.touch();
        }
        let night_active = self.night.is_active(&night, now);
        match self.schedule.active_index(now, night_active) {
            Some(i) => (
                self.schedule.as_slice()[i].temperature,
                TargetSource::Interval(i),
                night_active,
            ),
            None => (
                self.settings.default_temperature,
                TargetSource::Default,
                night_active,
            ),
        }
    }

    /// The mode button. Without a clock the night schedule cannot be
    /// followed, so the button does nothing.
    pub fn toggle_night(&mut self, now: Option<DateTime>) -> ToggleResult {
        let Some(now) = now else {
            return ToggleResult::Disabled;
        };
        let night = *self.schedule.night();
        self.night_window = night_window(&night);
        let before = self.night.override_state();
        let result = self.night.toggle(&night, now);
        if self.night.override_state() != before {
            self.touch();
        }
        result
    }

    /// Turns the knob on the home screen: changes the set point that is in
    /// effect now (the active interval's, or the default temperature) by
    /// `steps` tenths of a degree. Returns the new set point.
    pub fn adjust_current_target(&mut self, now: Option<DateTime>, steps: i32) -> Temperature {
        let step = |t: Temperature| t.stepped(steps, SETPOINT_STEP, SETPOINT_MIN, SETPOINT_MAX);
        let (_, source, _) = self.target_at(now);
        if let TargetSource::Interval(i) = source {
            if let Some(interval) = self.schedule.get(i) {
                let new = step(interval.temperature);
                // Only a real change is saved: turning past a limit is not.
                if new != interval.temperature {
                    if let Some(interval) = self.schedule_mut().get_mut(i) {
                        interval.temperature = new;
                    }
                }
                return new;
            }
        }
        let new = step(self.settings.default_temperature);
        if new != self.settings.default_temperature {
            self.settings_mut().default_temperature = new;
        }
        new
    }

    /// One control step: works out the set point, applies the sensor
    /// calibration and runs the regulator. `raw_room` is the uncalibrated
    /// reading, `None` if the sensor has failed or its reading is stale.
    pub fn update(
        &mut self,
        now_ms: u64,
        now: Option<DateTime>,
        raw_room: Option<Temperature>,
    ) -> Status {
        let (target, source, night) = self.target_at(now);
        let room = raw_room.map(|t| t.saturating_add(self.settings.sensor_offset));
        let config = RegulatorConfig {
            hysteresis: self.settings.hysteresis,
            min_on_ms: self.limits.min_on_ms,
            min_off_ms: self.limits.min_off_ms,
        };
        let out = self.regulator.update(now_ms, room, target, &config);
        self.status = Status {
            target,
            source,
            night,
            room,
            heating: out.relay,
            demand: out.demand,
        };
        self.status
    }

    /// Restores factory settings and the default schedule. The language is
    /// kept: whoever reset the device should still be able to read it.
    pub fn factory_reset(&mut self) {
        let fresh = PersistentState::default();
        let language = self.settings.language;
        self.settings = fresh.settings;
        self.settings.language = language;
        self.schedule = fresh.schedule;
        self.night = NightMode::new(fresh.night);
        self.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{Date, TimeOfDay};

    fn at(h: u8, m: u8) -> Option<DateTime> {
        DateTime::new(Date::new(2026, 12, 21).unwrap(), h, m, 0)
    }
    fn deg(deci: i16) -> Temperature {
        Temperature::from_deci(deci)
    }
    fn thermostat() -> Thermostat {
        Thermostat::new(
            PersistentState::default(),
            CycleLimits {
                min_on_ms: 0,
                min_off_ms: 0,
            },
        )
    }

    #[test]
    fn editing_the_night_window_moves_a_forced_nights_end() {
        let mut t = thermostat();
        t.update(0, at(15, 0), Some(deg(200)));
        assert_eq!(t.toggle_night(at(15, 0)), ToggleResult::NightOn);
        let n = t.schedule().night_index();
        t.schedule_mut().get_mut(n).unwrap().start = TimeOfDay::new(23, 0).unwrap();
        t.update(1, at(16, 0), Some(deg(200)));
        // The forced night used to end at the old start, 22:00.
        assert!(t.update(2, at(22, 30), Some(deg(200))).night);
        assert!(t.update(3, at(23, 30), Some(deg(200))).night);
        assert_eq!(t.night_override(), NightOverride::None);
    }

    #[test]
    fn turning_past_a_limit_changes_nothing() {
        let mut t = thermostat();
        t.adjust_current_target(at(12, 0), 1000);
        let r = t.revision();
        assert_eq!(t.adjust_current_target(at(12, 0), 1), SETPOINT_MAX);
        assert_eq!(t.revision(), r);
        assert_eq!(
            t.adjust_current_target(at(12, 0), -1),
            SETPOINT_MAX.stepped(-1, SETPOINT_STEP, SETPOINT_MIN, SETPOINT_MAX)
        );
        assert!(t.revision() != r);
    }

    #[test]
    fn default_temperature_applies_outside_intervals() {
        let mut t = thermostat();
        let s = t.update(0, at(12, 0), Some(deg(200)));
        assert_eq!(s.target, deg(215));
        assert_eq!(s.source, TargetSource::Default);
        assert!(s.heating);
        assert!(!s.night);
    }

    #[test]
    fn night_interval_applies_at_night() {
        let mut t = thermostat();
        let s = t.update(0, at(23, 0), Some(deg(200)));
        assert_eq!(s.target, deg(180));
        assert_eq!(s.source, TargetSource::Interval(0));
        assert!(s.night);
        assert!(!s.heating);
    }

    #[test]
    fn unset_clock_falls_back_to_default() {
        let mut t = thermostat();
        let s = t.update(0, None, Some(deg(200)));
        assert_eq!(s.source, TargetSource::ClockUnset);
        assert_eq!(s.target, deg(215));
        assert_eq!(t.toggle_night(None), ToggleResult::Disabled);
    }

    #[test]
    fn sensor_offset_calibrates_the_reading() {
        let mut t = thermostat();
        t.settings_mut().sensor_offset = deg(-15);
        let s = t.update(0, at(12, 0), Some(deg(225)));
        assert_eq!(s.room, Some(deg(210)));
        assert!(s.heating);
    }

    #[test]
    fn knob_changes_the_active_set_point() {
        let mut t = thermostat();
        assert_eq!(t.adjust_current_target(at(12, 0), 3), deg(218));
        assert_eq!(t.settings().default_temperature, deg(218));
        assert_eq!(t.adjust_current_target(at(23, 0), -5), deg(175));
        assert_eq!(t.schedule().night().temperature, deg(175));
        assert_eq!(
            t.adjust_current_target(None, -1000),
            Temperature::from_deci(50)
        );
    }

    #[test]
    fn changes_bump_the_revision() {
        let mut t = thermostat();
        let r0 = t.revision();
        t.update(0, at(12, 0), Some(deg(200)));
        assert_eq!(
            t.revision(),
            r0,
            "a control step alone changes nothing persistent"
        );
        t.toggle_night(at(12, 0));
        let r1 = t.revision();
        assert!(r1 != r0);
        // The override expires when scheduled night starts: also a change.
        t.update(1, at(22, 0), Some(deg(200)));
        assert!(t.revision() != r1);
        assert_eq!(t.night_override(), NightOverride::None);
    }

    #[test]
    fn higher_priority_custom_interval_beats_night() {
        let mut t = thermostat();
        let i = t.schedule_mut().add(Date::MIN).unwrap();
        {
            let iv = t.schedule_mut().get_mut(i).unwrap();
            iv.enabled = true;
            iv.start = TimeOfDay::new(21, 0).unwrap();
            iv.end = TimeOfDay::new(23, 30).unwrap();
            iv.temperature = deg(240);
        }
        assert_eq!(
            t.update(0, at(22, 30), Some(deg(200))).target,
            deg(180),
            "night is first"
        );
        t.schedule_mut().move_up(i).unwrap();
        let s = t.update(0, at(22, 30), Some(deg(200)));
        assert_eq!(s.target, deg(240));
        assert_eq!(s.source, TargetSource::Interval(0));
        assert!(s.night, "night mode is still in effect, only outranked");
    }

    #[test]
    fn factory_reset_restores_defaults() {
        let mut t = thermostat();
        t.settings_mut().default_temperature = deg(190);
        t.schedule_mut().add(Date::MIN).unwrap();
        t.toggle_night(at(12, 0));
        t.factory_reset();
        assert_eq!(t.persistent_state(), PersistentState::default());
    }

    #[test]
    fn factory_reset_keeps_the_language() {
        let mut t = thermostat();
        t.settings_mut().language = crate::Language::Hungarian;
        t.settings_mut().brightness = 1;
        t.factory_reset();
        let mut expected = PersistentState::default();
        expected.settings.language = crate::Language::Hungarian;
        assert_eq!(t.persistent_state(), expected);
    }
}
