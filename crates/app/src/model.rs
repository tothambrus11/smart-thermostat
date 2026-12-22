//! What the screens read and change: the thermostat plus the state of the
//! hardware around it.

use crate::format::{self, Text};
use crate::lang::Strings;
use thermo_core::{DateTime, Temperature, Thermostat};

/// Health of the temperature sensor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SensorHealth {
    /// No reading yet since power-up.
    #[default]
    Starting,
    Ok,
    /// Readings have failed for too long; heating is off.
    Fault,
}

/// Health of the real-time clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClockHealth {
    #[default]
    Ok,
    /// The clock lost its time (battery) and must be set.
    NotSet,
    /// The clock does not answer.
    Fault,
}

/// What the firmware knows about the hardware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HardwareStatus {
    pub sensor: SensorHealth,
    pub sensor_errors: u32,
    pub clock: ClockHealth,
    /// Whether the last save to flash succeeded.
    pub storage_ok: bool,
    pub saves: u32,
}

/// One step's worth of input from the firmware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Environment {
    /// Milliseconds since power-up.
    pub now_ms: u64,
    /// The wall-clock time, if the clock is set.
    pub clock: Option<DateTime>,
    /// The latest valid (uncalibrated) room temperature, `None` if the
    /// sensor has failed or its reading is stale.
    pub room: Option<Temperature>,
    pub hardware: HardwareStatus,
}

/// Counters shown on the information screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// How many times the relay switched on since power-up.
    pub heating_cycles: u32,
    /// How long the relay has been on since power-up.
    pub heating_ms: u64,
}

/// Wrong PIN attempts before entry is blocked for a while.
pub const PIN_ATTEMPTS: u8 = 3;
pub const PIN_LOCKOUT_MS: u64 = 30_000;
/// How long a toast message stays on screen.
pub const TOAST_MS: u64 = 1800;

/// The application model shared by all screens.
#[derive(Clone, Debug)]
pub struct Model {
    pub thermostat: Thermostat,
    pub now_ms: u64,
    pub clock: Option<DateTime>,
    pub hardware: HardwareStatus,
    pub stats: Stats,
    /// A new time for the clock, waiting for the firmware to write it.
    pub pending_clock: Option<DateTime>,
    /// Ask the firmware to save immediately instead of after the usual
    /// delay (after a factory reset).
    pub save_now: bool,
    /// Whether the PIN has been entered and the device has not been idle
    /// for [`crate::IDLE_MS`] since (idle relocks it).
    pub unlocked: bool,
    pub pin_failures: u8,
    pub pin_blocked_until: Option<u64>,
    /// A short message over the current screen, and when it disappears.
    pub toast: Option<(Text, u64)>,
}

impl Model {
    pub fn new(thermostat: Thermostat) -> Model {
        Model {
            thermostat,
            now_ms: 0,
            clock: None,
            hardware: HardwareStatus::default(),
            stats: Stats::default(),
            pending_clock: None,
            save_now: false,
            unlocked: false,
            pin_failures: 0,
            pin_blocked_until: None,
            toast: None,
        }
    }

    /// The texts of the chosen language.
    pub fn strings(&self) -> &'static Strings {
        crate::lang::strings(self.thermostat.settings().language)
    }

    /// Shows a short message for [`TOAST_MS`].
    pub fn show_toast(&mut self, text: &str) {
        self.toast = Some((format::text(text), self.now_ms + TOAST_MS));
    }

    /// Whether the menus must ask for the PIN.
    pub fn needs_pin(&self) -> bool {
        self.thermostat.settings().lock_enabled && !self.unlocked
    }

    /// Milliseconds until PIN entry is allowed again, if blocked.
    pub fn pin_blocked_for(&self) -> Option<u64> {
        self.pin_blocked_until
            .filter(|&t| t > self.now_ms)
            .map(|t| t - self.now_ms)
    }

    /// The date used for new intervals: today, or the earliest date if the
    /// clock is not set.
    pub fn today(&self) -> thermo_core::Date {
        self.clock.map_or(thermo_core::Date::MIN, |c| c.date())
    }
}
