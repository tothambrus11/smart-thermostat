//! The language is chosen with the knob, in the menu, and kept.

mod common;
use common::*;
use thermo_core::Language;
use thermo_emulator::devices::SensorFault;

fn language(emu: &Emulator) -> Language {
    emu.firmware().app().model().thermostat.settings().language
}

/// Opens the language row and turns it one step.
fn switch_language(emu: &mut Emulator, row: &str) {
    emu.click(Select);
    select_row(emu, row);
    emu.click(Select);
    emu.rotate(1);
    emu.click(Select);
}

#[test]
fn the_language_is_switched_and_survives_a_power_cut() {
    let mut emu = booted();
    assert_eq!(language(&emu), Language::English);
    switch_language(&mut emu, "Language");
    assert_eq!(language(&emu), Language::Hungarian);
    // The page itself is redrawn in Hungarian at once.
    emu.expect_text("Menü");
    emu.expect_selected("Nyelv");
    emu.expect_text("Magyar");
    emu.spin(-20);
    emu.expect_selected("Vissza");
    emu.click(Select);
    emu.expect_text("Cél 21.5°");
    emu.expect_text("Normál");

    // Saved like any setting.
    emu.run_for(6000);
    assert!(emu.firmware().app().model().hardware.saves >= 1);
    emu.power_cycle(500);
    emu.run_for(3000);
    assert_eq!(language(&emu), Language::Hungarian);
    emu.expect_text("Cél 21.5°");

    // And back.
    switch_language(&mut emu, "Nyelv");
    assert_eq!(language(&emu), Language::English);
    emu.expect_text("Menu");
    check_health(&emu);
}

#[test]
fn messages_and_warnings_are_translated() {
    let mut emu = booted();
    switch_language(&mut emu, "Language");
    emu.hold(Mode, 1000);
    emu.click(Mode);
    emu.expect_text("Éjszakai mód be");
    emu.run_for(3000);
    emu.expect_text("Éjszaka 06:00-ig");
    emu.hardware_mut().sensor.fault = SensorFault::Disconnected;
    emu.run_for(40_000);
    emu.expect_text("ÉRZÉKELŐHIBA - fűtés ki");
}
