//! Drivers for the thermostat's peripherals.
//!
//! The I2C drivers do not own the bus: each call borrows it, so one bus can
//! serve the display, the sensor and the clock without any sharing wrapper.
//! The input drivers ([`encoder`], [`button`]) are pure state machines fed
//! with pin levels, so the board decides how and how often to sample.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod bitbang;
pub mod button;
pub mod ds3231;
pub mod encoder;
pub mod htu21d;
pub mod ssd1306;

/// Whether an I2C error means the device did not acknowledge.
pub fn is_nack<E: embedded_hal::i2c::Error>(e: &E) -> bool {
    matches!(e.kind(), embedded_hal::i2c::ErrorKind::NoAcknowledge(_))
}
