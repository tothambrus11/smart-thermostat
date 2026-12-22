//! Night mode: the night interval's schedule plus a manual override from the
//! mode button.
//!
//! The button flips between night and day. Like the original firmware, an
//! override only lasts until the scheduled state catches up with it: forcing
//! night in the evening ends once the scheduled night starts, and forcing day
//! during the night ends when the scheduled night ends. Each override also
//! stores that moment, so one set before a power cut cannot outlive it.

use crate::schedule::Interval;
use crate::time::DateTime;

/// A manual override of the night schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NightOverride {
    /// Follow the schedule.
    #[default]
    None,
    /// Night mode although the schedule says day, until `until` at the latest.
    ForceNight { until: DateTime },
    /// Day mode although the schedule says night, until `until` at the latest.
    ForceDay { until: DateTime },
}

/// The outcome of pressing the night-mode button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleResult {
    /// Night mode is now on.
    NightOn,
    /// Night mode is now off.
    NightOff,
    /// The night interval is disabled, so there is nothing to toggle.
    Disabled,
}

/// Night-mode state machine. Holds only the override; the schedule is passed
/// in, so it always sees the current night interval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NightMode {
    override_: NightOverride,
}

impl NightMode {
    pub const fn new(override_: NightOverride) -> NightMode {
        NightMode { override_ }
    }

    pub const fn override_state(&self) -> NightOverride {
        self.override_
    }

    /// Whether the night interval's own window covers `now`.
    pub fn scheduled(night: &Interval, now: DateTime) -> bool {
        night.enabled && night.covers(now)
    }

    /// Drops an override that has run its course. Returns whether anything
    /// changed (so the caller can persist the new state).
    pub fn expire(&mut self, night: &Interval, now: DateTime) -> bool {
        let scheduled = Self::scheduled(night, now);
        let expired = match self.override_ {
            NightOverride::None => false,
            _ if !night.enabled => true,
            NightOverride::ForceNight { until } => scheduled || now >= until,
            NightOverride::ForceDay { until } => !scheduled || now >= until,
        };
        if expired {
            self.override_ = NightOverride::None;
        }
        expired
    }

    /// Recomputes an override's end for a night window that was edited
    /// while it was in force: forced day still ends when the (new) night
    /// ends, forced night when the (new) night starts. An override the new
    /// window makes pointless is dropped. Returns whether anything changed.
    pub fn retarget(&mut self, night: &Interval, now: DateTime) -> bool {
        let scheduled = Self::scheduled(night, now);
        let new = match self.override_ {
            NightOverride::None => NightOverride::None,
            _ if !night.enabled => NightOverride::None,
            NightOverride::ForceDay { .. } if scheduled => NightOverride::ForceDay {
                until: now.next_occurrence(night.end),
            },
            NightOverride::ForceNight { .. } if !scheduled => NightOverride::ForceNight {
                until: now.next_occurrence(night.start),
            },
            _ => NightOverride::None,
        };
        let changed = new != self.override_;
        self.override_ = new;
        changed
    }

    /// Whether night mode is in effect at `now`, after overrides. Call
    /// [`NightMode::expire`] first.
    pub fn is_active(&self, night: &Interval, now: DateTime) -> bool {
        if !night.enabled {
            return false;
        }
        match self.override_ {
            NightOverride::None => Self::scheduled(night, now),
            NightOverride::ForceNight { .. } => true,
            NightOverride::ForceDay { .. } => false,
        }
    }

    /// The mode button: switches between night and day.
    pub fn toggle(&mut self, night: &Interval, now: DateTime) -> ToggleResult {
        if !night.enabled {
            self.override_ = NightOverride::None;
            return ToggleResult::Disabled;
        }
        self.expire(night, now);
        let scheduled = Self::scheduled(night, now);
        if self.is_active(night, now) {
            self.override_ = if scheduled {
                NightOverride::ForceDay {
                    until: now.next_occurrence(night.end),
                }
            } else {
                NightOverride::None
            };
            ToggleResult::NightOff
        } else {
            self.override_ = if scheduled {
                NightOverride::None
            } else {
                NightOverride::ForceNight {
                    until: now.next_occurrence(night.start),
                }
            };
            ToggleResult::NightOn
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{Date, TimeOfDay};

    fn at(d: u8, h: u8, m: u8) -> DateTime {
        DateTime::new(Date::new(2026, 12, d).unwrap(), h, m, 0).unwrap()
    }

    #[test]
    fn an_edited_window_moves_the_end_of_an_override() {
        let mut night = Interval::night(); // 22:00–06:00
        let mut mode = NightMode::default();
        // Day forced at 23:00, then the night is made to end at 08:00:
        // the day lasts until 08:00, not the old 06:00.
        assert_eq!(mode.toggle(&night, at(21, 23, 0)), ToggleResult::NightOff);
        night.end = TimeOfDay::new(8, 0).unwrap();
        assert!(mode.retarget(&night, at(21, 23, 30)));
        assert!(!mode.expire(&night, at(22, 6, 0)));
        assert!(!mode.is_active(&night, at(22, 6, 0)));
        assert!(mode.expire(&night, at(22, 8, 0)));

        // Night forced at 15:00, then the night is made to start at 23:00:
        // the forced night lasts until 23:00.
        let mut night = Interval::night();
        let mut mode = NightMode::default();
        assert_eq!(mode.toggle(&night, at(21, 15, 0)), ToggleResult::NightOn);
        night.start = TimeOfDay::new(23, 0).unwrap();
        mode.retarget(&night, at(21, 16, 0));
        assert!(!mode.expire(&night, at(21, 22, 30)));
        assert!(mode.is_active(&night, at(21, 22, 30)));
        assert!(mode.expire(&night, at(21, 23, 0)));

        // A window that now covers the forced night makes it pointless.
        let mut night = Interval::night();
        let mut mode = NightMode::default();
        mode.toggle(&night, at(21, 15, 0));
        night.start = TimeOfDay::new(14, 0).unwrap();
        assert!(mode.retarget(&night, at(21, 16, 0)));
        assert_eq!(mode.override_state(), NightOverride::None);
        assert!(mode.is_active(&night, at(21, 16, 0)));
    }

    #[test]
    fn follows_the_schedule_without_override() {
        let night = Interval::night(); // 22:00–06:00
        let mode = NightMode::default();
        assert!(mode.is_active(&night, at(21, 23, 0)));
        assert!(mode.is_active(&night, at(22, 5, 59)));
        assert!(!mode.is_active(&night, at(22, 6, 0)));
    }

    #[test]
    fn forcing_night_lasts_until_scheduled_night_takes_over() {
        let night = Interval::night();
        let mut mode = NightMode::default();
        assert_eq!(mode.toggle(&night, at(21, 15, 0)), ToggleResult::NightOn);
        assert!(mode.is_active(&night, at(21, 15, 0)));
        assert!(!mode.expire(&night, at(21, 21, 59)));
        assert!(mode.is_active(&night, at(21, 21, 59)));
        // Scheduled night begins: the override is no longer needed.
        assert!(mode.expire(&night, at(21, 22, 0)));
        assert_eq!(mode.override_state(), NightOverride::None);
        assert!(mode.is_active(&night, at(21, 23, 0)));
        assert!(
            !mode.is_active(&night, at(22, 7, 0)),
            "and the next morning is day again"
        );
    }

    #[test]
    fn forcing_day_lasts_until_the_night_ends() {
        let night = Interval::night();
        let mut mode = NightMode::default();
        assert_eq!(mode.toggle(&night, at(21, 23, 0)), ToggleResult::NightOff);
        assert!(!mode.is_active(&night, at(22, 2, 0)));
        assert!(mode.expire(&night, at(22, 6, 0)));
        assert!(!mode.is_active(&night, at(22, 6, 0)));
        // The next scheduled night is honoured again.
        mode.expire(&night, at(22, 22, 30));
        assert!(mode.is_active(&night, at(22, 22, 30)));
    }

    #[test]
    fn toggling_twice_cancels_the_override() {
        let night = Interval::night();
        let mut mode = NightMode::default();
        mode.toggle(&night, at(21, 12, 0));
        assert_eq!(mode.toggle(&night, at(21, 12, 1)), ToggleResult::NightOff);
        assert_eq!(mode.override_state(), NightOverride::None);
        mode.toggle(&night, at(21, 23, 0));
        assert_eq!(mode.toggle(&night, at(21, 23, 1)), ToggleResult::NightOn);
        assert_eq!(mode.override_state(), NightOverride::None);
    }

    #[test]
    fn stale_override_from_before_a_power_cut_expires() {
        let night = Interval::night();
        let mut mode = NightMode::default();
        mode.toggle(&night, at(21, 23, 0)); // day forced until 06:00 on the 22nd
                                            // Power returns the next night at 23:00: scheduled night again, but the
                                            // override's own deadline has passed.
        assert!(mode.expire(&night, at(22, 23, 0)));
        assert!(mode.is_active(&night, at(22, 23, 0)));
    }

    #[test]
    fn disabled_night_interval_ignores_the_button() {
        let mut night = Interval::night();
        night.enabled = false;
        let mut mode = NightMode::new(NightOverride::ForceNight {
            until: at(25, 0, 0),
        });
        assert!(!mode.is_active(&night, at(21, 23, 0)));
        assert_eq!(mode.toggle(&night, at(21, 23, 0)), ToggleResult::Disabled);
        assert_eq!(mode.override_state(), NightOverride::None);
        let mut mode = NightMode::new(NightOverride::ForceDay {
            until: at(25, 0, 0),
        });
        assert!(mode.expire(&night, at(21, 12, 0)));
    }

    #[test]
    fn whole_day_night_window_can_be_overridden() {
        let mut night = Interval::night();
        night.start = TimeOfDay::new(0, 0).unwrap();
        night.end = night.start;
        let mut mode = NightMode::default();
        assert_eq!(mode.toggle(&night, at(21, 12, 0)), ToggleResult::NightOff);
        assert!(!mode.is_active(&night, at(21, 18, 0)));
        assert!(mode.expire(&night, at(22, 0, 0)));
    }
}
