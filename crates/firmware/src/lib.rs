//! The firmware's main loop, independent of the microcontroller.
//!
//! [`Firmware`] owns the application and the device drivers and runs one
//! non-blocking iteration per [`Firmware::poll`]: read inputs, read the
//! clock and the sensor on their schedules, run the thermostat, switch the
//! relay, refresh the display and save changed settings. The [`Board`]
//! trait is all a target has to provide; the ESP8266 build and the
//! emulator implement it, so both run this same code.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod board;
mod firmware;
pub mod inputs;

pub use board::{Monotonic, NoWatchdog, PinBoard, Pins, Watchdog};
pub use firmware::{Board, Config, Firmware, Timing};
