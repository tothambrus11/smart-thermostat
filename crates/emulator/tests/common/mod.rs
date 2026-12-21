//! Helpers shared by the emulator tests.
#![allow(dead_code, unused_imports)]

pub use thermo_app::Button::{Mode, Select};
pub use thermo_core::{Date, DateTime};
pub use thermo_emulator::screen::ascii;
pub use thermo_emulator::snapshot::assert_snapshot;
pub use thermo_emulator::{Emulator, Options};

pub fn at(y: u16, mo: u8, d: u8, h: u8, mi: u8) -> DateTime {
    DateTime::new(Date::new(y, mo, d).unwrap(), h, mi, 0).unwrap()
}

/// An emulated thermostat whose health ([`check_health`]) is checked when
/// the test ends, unless the test failed already.
pub struct Device {
    emu: Emulator,
}

impl Device {
    pub fn new(options: Options) -> Device {
        Device {
            emu: Emulator::new(options),
        }
    }
}

impl std::ops::Deref for Device {
    type Target = Emulator;
    fn deref(&self) -> &Emulator {
        &self.emu
    }
}

impl std::ops::DerefMut for Device {
    fn deref_mut(&mut self) -> &mut Emulator {
        &mut self.emu
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_health(&self.emu);
        }
    }
}

/// A thermostat that has booted and settled, Monday 2026-12-21 12:00, room
/// at 20 °C.
pub fn booted() -> Device {
    booted_with(Options::default())
}

pub fn booted_with(options: Options) -> Device {
    let mut emu = Device::new(options);
    emu.run_for(3000);
    check_health(&emu);
    emu
}

/// Checks that nothing went wrong on the bus or with the display, that the
/// bus kept the clock chip's timing, and that the firmware fed the watchdog
/// in time.
#[track_caller]
pub fn check_health(emu: &Emulator) {
    let hw = emu.hardware();
    assert!(
        hw.display.errors.is_empty(),
        "display errors: {:?}",
        hw.display.errors
    );
    assert!(
        hw.engine.violations.is_empty(),
        "bus violations: {:?}",
        hw.engine.violations
    );
    let starved = hw.watchdog_starved_ns();
    assert!(
        starved < thermo_emulator::hardware::WATCHDOG_NS,
        "watchdog starved for {} ms",
        starved / 1_000_000
    );
    // tLOW and tHIGH minimums: standard mode for the DS1307, else fast.
    let (low, high) = match hw.rtc.chip {
        thermo_drivers::ds3231::Chip::Ds1307 => (4700, 4000),
        thermo_drivers::ds3231::Chip::Ds3231 => (1300, 600),
    };
    assert!(
        hw.min_scl_low_ns >= low && hw.min_scl_high_ns >= high,
        "SCL low for {} ns, high for {} ns",
        hw.min_scl_low_ns,
        hw.min_scl_high_ns
    );
}

/// Opens the main menu from the home screen and moves to `entry`.
pub fn open_menu(emu: &mut Emulator, entry: &str) {
    emu.click(Select);
    emu.expect_text("Menu");
    select_row(emu, entry);
}

/// Turns the knob until `label` is the highlighted row (at most 15 rows).
#[track_caller]
pub fn select_row(emu: &mut Emulator, label: &str) {
    // A message box may cover rows: let it go away.
    emu.run_until(3000, |e| e.firmware().app().model().toast.is_none());
    emu.run_for(100);
    // Start from the top so the search is deterministic.
    emu.spin(-20);
    for _ in 0..15 {
        if emu.find_text(label).is_some_and(|m| m.inverted) {
            return;
        }
        emu.rotate(1);
    }
    panic!("no row {label:?}:\n{}", ascii(&emu.screen()));
}
