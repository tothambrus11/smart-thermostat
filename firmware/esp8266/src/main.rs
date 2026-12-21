//! The thermostat's firmware for the Wemos D1 mini (ESP8266).
//!
//! This crate is only the board: startup, pins, clock, watchdog and flash.
//! Everything else is `thermo-firmware`, the same code the emulator and its
//! tests run.
//!
//! Wiring (as the original Arduino firmware):
//!
//! | Pin | GPIO | Connected to                                   |
//! |-----|------|------------------------------------------------|
//! | D1  | 5    | I2C SCL: display, thermometer, clock           |
//! | D2  | 4    | I2C SDA                                        |
//! | D4  | 2    | MODE button to ground                          |
//! | D5  | 14   | encoder A                                      |
//! | D6  | 12   | encoder B                                      |
//! | D7  | 13   | encoder push button to ground                  |
//! | D8  | 15   | relay driver (high = heating)                  |

#![no_std]
#![no_main]
// Inline assembly on Xtensa (the cycle counter, the entry point) is still
// unstable; the Espressif toolchain allows it.
#![feature(asm_experimental_arch)]

mod board;
mod flash;
mod regs;
mod rt;

use board::{pins, CycleClock, CycleDelay, HardwareWatchdog, Mode, Pin};
use thermo_drivers::bitbang;
use thermo_drivers::encoder::Detents;
use thermo_firmware::{Config, Firmware, PinBoard, Pins};

fn main() -> ! {
    let watchdog = HardwareWatchdog::start();
    let pins = Pins {
        sda: Pin::new(pins::D2, Mode::OpenDrain),
        scl: Pin::new(pins::D1, Mode::OpenDrain),
        encoder_a: Pin::new(pins::D5, Mode::InputPullUp),
        encoder_b: Pin::new(pins::D6, Mode::InputPullUp),
        select: Pin::new(pins::D7, Mode::InputPullUp),
        mode: Pin::new(pins::D4, Mode::InputPullUp),
        relay: Pin::new(pins::D8, Mode::Output),
    };
    let board = PinBoard::new(
        pins,
        CycleDelay,
        bitbang::Timing::default(),
        Detents::OnePerCycle,
        true,
        CycleClock::new(),
        watchdog,
    );
    let mut firmware = Firmware::new(board, flash::SettingsFlash::new(), Config::default());
    loop {
        firmware.poll();
    }
}
