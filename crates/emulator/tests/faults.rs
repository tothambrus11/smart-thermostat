//! Bus and display faults.

mod common;
use common::*;

#[test]
fn display_reconnected_is_reinitialised() {
    let mut emu = booted();
    emu.hardware_mut().display.connected = false;
    emu.run_for(3000);
    // It lost power with its connection: back in the reset state.
    let seed = 99;
    emu.hardware_mut().display.power_cycle(seed);
    emu.hardware_mut().display.connected = true;
    // Repaired by the next periodic refresh.
    emu.run_for(11_000);
    emu.expect_text("Target 21.5°");
    check_health(&emu);
}

#[test]
fn screen_ram_noise_is_cleared_at_boot() {
    let emu = booted();
    let frame = emu.screen();
    // Nothing is drawn in the gap between the second line and the bottom.
    for y in 48..53 {
        for x in 0..128 {
            use thermo_gfx::Canvas;
            assert!(!frame.pixel(x, y), "noise at {x},{y}:\n{}", ascii(&frame));
        }
    }
}

#[test]
fn a_slave_holding_sda_low_is_survived() {
    let mut emu = booted();
    emu.hardware_mut().sda_stuck_low = true;
    emu.run_for(5000);
    emu.hardware_mut().sda_stuck_low = false;
    emu.run_for(10_000);
    emu.rotate(1);
    emu.expect_text("21.6°C");
    let hw = emu.hardware();
    assert!(hw.watchdog_max_gap_ns < thermo_emulator::hardware::WATCHDOG_NS);
}

#[test]
fn relay_is_off_while_booting() {
    let mut emu = booted_with(Options {
        room: 10.0,
        ..Options::default()
    });
    emu.run_for(120_000);
    assert!(emu.relay());
    emu.power_cycle(1000);
    assert!(!emu.relay(), "off after power-up");
    emu.run_for(5000);
    assert!(!emu.relay(), "the minimum off time applies after boot");
    emu.run_for(120_000);
    assert!(emu.relay());
}
