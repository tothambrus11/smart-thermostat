//! Buttons and knob: bounce, speed and turns during display updates.

mod common;
use common::*;

fn depth(emu: &Emulator) -> usize {
    emu.firmware().app().depth()
}

#[test]
fn a_bouncing_click_counts_once() {
    let mut emu = booted();
    for _ in 0..20 {
        emu.click(Select);
        assert_eq!(depth(&emu), 2);
        emu.click(Mode);
        assert_eq!(depth(&emu), 1);
    }
}

#[test]
fn every_detent_counts_while_the_screen_redraws() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    // Each detent redraws two rows, which takes a while over the
    // bit-banged bus; the encoder is sampled during the transfer.
    emu.detent_ns = 20_000_000;
    emu.rotate(3);
    emu.expect_selected("Display");
    emu.rotate(-2);
    emu.expect_selected("Normal temp");
    // Spinning fast moves one row per detent too.
    emu.spin(2);
    emu.expect_selected("Display");
}

#[test]
fn fast_spins_take_bigger_steps() {
    let mut emu = booted();
    emu.spin(4);
    let target = emu
        .firmware()
        .app()
        .model()
        .thermostat
        .settings()
        .default_temperature
        .deci_rounded();
    assert!(target > 215 + 4, "accelerated to {target}");
}

#[test]
fn slow_turns_are_exact() {
    let mut emu = booted();
    emu.rotate(7);
    emu.rotate(-2);
    let target = emu
        .firmware()
        .app()
        .model()
        .thermostat
        .settings()
        .default_temperature
        .deci_rounded();
    assert_eq!(target, 220);
}

#[test]
fn holding_mode_in_a_menu_goes_home_without_toggling_night() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    emu.hold(Mode, 1500);
    assert_eq!(depth(&emu), 1);
    assert!(!emu.firmware().app().model().thermostat.status().night);
}
