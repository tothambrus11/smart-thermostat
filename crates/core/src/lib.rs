//! The thermostat's domain logic, independent of any hardware.
//!
//! * [`time`]: calendar dates and times of day.
//! * [`temperature`]: fixed-point temperatures.
//! * [`schedule`]: the prioritised list of heating intervals.
//! * [`night`]: night mode and its manual override.
//! * [`regulator`]: hysteresis control of the relay.
//! * [`settings`]: user settings and limits.
//! * [`thermostat`]: the aggregate that ties them together.
//! * [`codec`] and [`store`]: power-fail-safe persistence in flash.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod codec;
pub mod night;
pub mod regulator;
pub mod schedule;
pub mod settings;
pub mod store;
pub mod temperature;
pub mod thermostat;
pub mod time;

pub use night::{NightOverride, ToggleResult};
pub use schedule::{Interval, IntervalKind, Repeat, Schedule};
pub use settings::{DimTimeout, Language, Pin, Settings};
pub use temperature::Temperature;
pub use thermostat::{CycleLimits, PersistentState, Status, TargetSource, Thermostat};
pub use time::{Date, DateTime, TimeOfDay, Weekday, WeekdaySet};
