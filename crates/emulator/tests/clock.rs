//! The real-time clock: lost time, faults and the DS1307 variant.

mod common;
use common::*;
use thermo_drivers::ds3231::Chip;

#[test]
fn a_clock_without_time_asks_to_be_set() {
    let mut emu = booted_with(Options {
        start: None,
        ..Options::default()
    });
    emu.expect_text("--:--");
    emu.expect_text("Clock not set");
    emu.click(Mode);
    emu.expect_text("Set the clock first");
    emu.run_for(2000);
    open_menu(&mut emu, "Clock");
    emu.expect_text("not set");
    emu.click(Select);
    for _ in 0..5 {
        emu.click(Select);
    }
    emu.run_for(2000);
    emu.hold(Mode, 1000);
    emu.expect_text("Thu 12:00");
    assert!(!emu.shows("Clock not set"));
    assert!(emu.rtc_time().is_some());
}

#[test]
fn time_advances() {
    let mut emu = booted();
    emu.poll_cost_ns = 5_000_000;
    emu.run_for(61 * 60_000);
    emu.expect_text("Mon 13:01");
}

#[test]
fn clock_chip_failure_keeps_time_and_warns() {
    let mut emu = booted();
    emu.hardware_mut().rtc.connected = false;
    emu.run_for(5000);
    emu.expect_text("CLOCK ERROR");
    emu.run_for(60_000);
    emu.expect_text("Mon 12:01");
    emu.hardware_mut().rtc.connected = true;
    emu.run_for(2000);
    assert!(!emu.shows("CLOCK ERROR"));
    check_health(&emu);
}

#[test]
fn a_time_set_while_the_chip_is_unplugged_is_stored_once_it_is_back() {
    let mut emu = booted();
    emu.hardware_mut().rtc.connected = false;
    emu.run_for(2000);
    open_menu(&mut emu, "Clock");
    for _ in 0..4 {
        emu.click(Select);
    }
    emu.rotate(2);
    emu.click(Select);
    emu.click(Select);
    emu.expect_text("Clock chip error");
    emu.hardware_mut().rtc.connected = true;
    emu.run_for(3000);
    assert_eq!(emu.rtc_time().unwrap().hour(), 14);
    emu.hold(Mode, 1000);
    emu.expect_text("Mon 14:00");
    emu.power_cycle(1000);
    emu.run_for(3000);
    emu.expect_text("Mon 14:00");
}

#[test]
fn clock_survives_power_cuts_on_its_battery() {
    let mut emu = booted();
    emu.power_cycle(3_600_000);
    emu.run_for(3000);
    emu.expect_text("Mon 13:00");
}

#[test]
fn battery_loss_is_detected() {
    let mut emu = booted();
    emu.hardware_mut().rtc.lose_time();
    emu.power_cycle(1000);
    emu.run_for(3000);
    emu.expect_text("Clock not set");
}

#[test]
fn ds1307_shield_works_too() {
    let mut emu = booted_with(Options {
        rtc_chip: Chip::Ds1307,
        config: thermo_firmware::Config {
            rtc_chip: Chip::Ds1307,
            ..Default::default()
        },
        ..Options::default()
    });
    emu.expect_text("Mon 12:00");
    open_menu(&mut emu, "Clock");
    emu.click(Select);
    emu.click(Select);
    emu.click(Select);
    emu.click(Select);
    emu.rotate(2);
    emu.click(Select);
    emu.click(Select);
    assert_eq!(emu.rtc_time().unwrap().hour(), 14);
    emu.hardware_mut().rtc.lose_time();
    emu.power_cycle(1000);
    emu.run_for(3000);
    emu.expect_text("Clock not set");
}
