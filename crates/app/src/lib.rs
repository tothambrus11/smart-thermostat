//! The thermostat's user interface, independent of hardware.
//!
//! [`App`] owns the [`Thermostat`](thermo_core::Thermostat) and the screens.
//! The firmware feeds it debounced [`Input`]s and the hardware state once
//! per step ([`App::step`]), and draws [`App::render`] onto the display.
//! Every screen is plain data, so the app runs without an allocator and can
//! be driven step by step in tests.
//!
//! Controls: turn the knob to change the value or selection, press it to
//! select or confirm. MODE toggles night mode on the home screen and goes
//! back elsewhere; holding it returns home. Holding MODE for ten seconds on
//! the PIN screen resets a forgotten PIN.
#![no_std]

#[cfg(test)]
extern crate std;

mod app;
pub mod format;
pub mod icons;
pub mod input;
pub mod lang;
pub mod model;
pub mod pages;
pub mod screens;
pub mod widgets;

pub use app::{App, CONTRAST_LEVELS, DIMMED_CONTRAST, IDLE_MS, STACK_DEPTH};
pub use input::{Button, Gesture, Input, Turn};
pub use lang::Strings;
pub use model::{ClockHealth, Environment, HardwareStatus, Model, SensorHealth, Stats};
