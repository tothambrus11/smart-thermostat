//! An emulator for the thermostat that runs the real firmware.
//!
//! The firmware ([`thermo_firmware::Firmware`] on a
//! [`thermo_firmware::PinBoard`]) drives emulated GPIO pins. Its bit-banged
//! I2C master talks, edge by edge, to models of the SSD1306 display, the
//! HTU21D sensor and the DS3231/DS1307 clock; the buttons and the encoder
//! produce bouncing contact levels; the relay heats a simulated room.
//! Time is simulated: delays and loop iterations advance it, so tests are
//! fast and deterministic.
//!
//! [`Emulator`] is the entry point for tests and for the interactive
//! simulator.

pub mod devices;
mod emulator;
pub mod flash;
pub mod hardware;
pub mod i2c;
pub mod panel;
pub mod room;
pub mod screen;
pub mod snapshot;

pub use emulator::{EmuBoard, EmuFirmware, Emulator, Options, MIN_PRESS_MS};
pub use flash::SimFlash;
pub use hardware::Hardware;
pub use thermo_app::Button;
