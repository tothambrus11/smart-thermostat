//! Every feature reached through the buttons and the knob, checked on the
//! emulated display.

mod common;
use common::*;
use thermo_core::Temperature;

fn deg(deci: i16) -> Temperature {
    Temperature::from_deci(deci)
}

fn settings(emu: &Emulator) -> thermo_core::Settings {
    *emu.firmware().app().model().thermostat.settings()
}

#[test]
fn knob_on_home_screen_adjusts_the_target() {
    let mut emu = booted();
    emu.rotate(3);
    emu.expect_text("Set target");
    emu.expect_text("21.8°C");
    emu.run_for(3500);
    emu.expect_text("20.0°C");
    emu.expect_text("Target 21.8°");
    assert_eq!(settings(&emu).default_temperature, deg(218));
    check_health(&emu);
}

#[test]
fn mode_button_toggles_night_mode() {
    let mut emu = booted();
    emu.click(Mode);
    emu.expect_text("Night mode on");
    emu.run_for(2000);
    emu.expect_text("Target 18.0°");
    emu.expect_text("Night until 06:00");
    emu.click(Mode);
    emu.expect_text("Night mode off");
    emu.run_for(2000);
    emu.expect_text("Target 21.5°");
}

#[test]
fn normal_temperature_is_edited_in_the_menu() {
    let mut emu = booted();
    open_menu(&mut emu, "Normal temp");
    emu.click(Select);
    emu.rotate(-5);
    emu.expect_text("21.0°");
    assert_eq!(
        settings(&emu).default_temperature,
        deg(215),
        "only saved when confirmed"
    );
    emu.click(Select);
    assert_eq!(settings(&emu).default_temperature, deg(210));
    emu.hold(Mode, 1000);
    emu.expect_text("Target 21.0°");
}

#[test]
fn adding_an_interval_that_covers_now_changes_the_target() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    emu.expect_text("Interval 2");
    emu.expect_text("Added, turned off");
    select_row(&mut emu, "Enabled");
    emu.click(Select);
    emu.expect_text("On");
    emu.hold(Mode, 1000);
    emu.run_for(500);
    emu.expect_text("Target 23.0°");
    emu.expect_text("Interval 2 until 14:00");
    check_health(&emu);
}

#[test]
fn weekly_interval_days_are_chosen_on_their_own_screen() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    select_row(&mut emu, "Repeat");
    emu.click(Select);
    emu.rotate(1);
    emu.expect_text("Weekly");
    emu.click(Select);
    select_row(&mut emu, "Days");
    emu.expect_text("MTWTF··");
    emu.click(Select);
    emu.expect_text("Mon");
    emu.click(Select); // Monday off
    emu.rotate(6); // Sunday
    emu.expect_text("Sun");
    emu.click(Select); // Sunday on
    emu.rotate(1);
    emu.click(Select); // OK
    emu.expect_text("·TWTF·S");
    let schedule = *emu.firmware().app().model().thermostat.schedule();
    let days = schedule.get(1).unwrap().days;
    assert!(!days.contains(thermo_core::Weekday::Monday));
    assert!(days.contains(thermo_core::Weekday::Sunday));
}

#[test]
fn interval_times_are_set_with_the_time_editor() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    select_row(&mut emu, "Start");
    emu.click(Select);
    emu.expect_text("Start");
    emu.rotate(-3); // 07
    emu.click(Select);
    emu.rotate(15); // 07:15
    emu.click(Select);
    emu.expect_text("07:15");
    let interval = *emu
        .firmware()
        .app()
        .model()
        .thermostat
        .schedule()
        .get(1)
        .unwrap();
    assert_eq!((interval.start.hour(), interval.start.minute()), (7, 15));
}

#[test]
fn deleting_an_interval_asks_for_confirmation() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    select_row(&mut emu, "Delete");
    emu.click(Select);
    emu.expect_text("Delete this");
    emu.expect_selected("No");
    emu.rotate(1);
    emu.expect_selected("Yes");
    emu.click(Select);
    emu.expect_text("Interval deleted");
    emu.expect_text("Schedule");
    assert_eq!(emu.firmware().app().model().thermostat.schedule().len(), 1);
}

#[test]
fn setting_the_clock_writes_the_clock_chip() {
    let mut emu = booted();
    open_menu(&mut emu, "Clock");
    emu.click(Select);
    emu.expect_text("Set clock");
    emu.expect_text("2026");
    emu.click(Select); // year
    emu.click(Select); // month
    emu.rotate(4); // day 25
    emu.click(Select);
    emu.rotate(-4); // 08
    emu.click(Select);
    emu.rotate(30); // 08:30
    emu.click(Select);
    emu.expect_text("Clock set");
    let t = emu.rtc_time().unwrap();
    assert_eq!((t.date().day(), t.hour(), t.minute()), (25, 8, 30));
    emu.hold(Mode, 1000);
    emu.expect_text("Fri 08:30");
}

#[test]
fn display_brightness_changes_the_contrast() {
    let mut emu = booted();
    assert_eq!(
        emu.hardware().display.contrast,
        thermo_app::CONTRAST_LEVELS[3]
    );
    open_menu(&mut emu, "Display");
    emu.click(Select);
    select_row(&mut emu, "Brightness");
    emu.click(Select);
    emu.rotate(-2);
    assert_eq!(
        emu.hardware().display.contrast,
        thermo_app::CONTRAST_LEVELS[1],
        "previewed"
    );
    emu.click(Select);
    emu.expect_text("2/4");
    assert_eq!(settings(&emu).brightness, 2);
}

#[test]
fn display_dims_when_idle_and_wakes_without_acting() {
    let mut emu = booted();
    emu.run_for(61_000);
    assert_eq!(emu.hardware().display.contrast, thermo_app::DIMMED_CONTRAST);
    emu.click(Select);
    assert_eq!(
        emu.hardware().display.contrast,
        thermo_app::CONTRAST_LEVELS[3]
    );
    emu.expect_text("Target 21.5°");
}

#[test]
fn heating_settings() {
    let mut emu = booted();
    open_menu(&mut emu, "Heating");
    emu.click(Select);
    select_row(&mut emu, "Sensor offset");
    emu.click(Select);
    emu.rotate(-10);
    emu.click(Select);
    emu.expect_text("-1.0°");
    select_row(&mut emu, "Hysteresis");
    emu.click(Select);
    emu.rotate(2);
    emu.click(Select);
    emu.expect_text("±0.5°");
    emu.hold(Mode, 1000);
    emu.run_for(3000);
    emu.expect_text("19.0°C");
}

#[test]
fn information_page() {
    let mut emu = booted();
    open_menu(&mut emu, "Information");
    emu.click(Select);
    // "V" reaches left of its pen position; the row must not clip it.
    emu.expect_text("Version");
    emu.expect_text("2.0.0");
    emu.expect_text("Uptime");
    emu.rotate(4);
    emu.expect_text("Sensor");
}

#[test]
fn pin_lock_full_cycle() {
    let mut emu = booted();
    open_menu(&mut emu, "Security");
    emu.click(Select);
    select_row(&mut emu, "PIN lock");
    emu.click(Select);
    emu.expect_text("New PIN");
    for d in [1, 2, 3, 4] {
        emu.rotate(d);
        emu.click(Select);
    }
    emu.expect_text("Repeat new PIN");
    for d in [1, 2, 3, 4] {
        emu.rotate(d);
        emu.click(Select);
    }
    emu.expect_text("Lock on");
    assert!(settings(&emu).lock_enabled);

    // Left alone, the menus close and lock.
    emu.run_for(61_000);
    emu.expect_text("Target 21.5°");
    emu.rotate(2);
    emu.expect_text("Locked");
    emu.run_for(2000);
    emu.click(Mode);
    emu.expect_text("Locked");
    assert_eq!(settings(&emu).default_temperature, deg(215));

    // Wrong PIN, then the right one.
    emu.click(Select);
    emu.expect_text("Enter PIN");
    for _ in 0..4 {
        emu.click(Select);
    }
    emu.expect_text("Wrong PIN");
    for d in [1, 2, 3, 4] {
        emu.rotate(d);
        emu.click(Select);
    }
    emu.expect_text("Menu");
}

#[test]
fn forgotten_pin_is_reset_by_holding_mode_for_ten_seconds() {
    let mut emu = booted();
    {
        let s = emu
            .firmware_mut()
            .app_mut()
            .model_mut()
            .thermostat
            .settings_mut();
        s.lock_enabled = true;
        s.pin = thermo_core::Pin::new([7, 3, 9, 1]).unwrap();
    }
    emu.click(Select);
    emu.expect_text("Hold MODE 10 s to reset");
    emu.push_down(Mode);
    emu.run_for(4000);
    emu.expect_text("Keep holding MODE");
    emu.run_for(6500);
    emu.release(Mode);
    emu.expect_text("Menu");
    assert!(!settings(&emu).lock_enabled);
    assert!(settings(&emu).pin.matches(&[0, 0, 0, 0]));
}

#[test]
fn three_wrong_pins_block_for_thirty_seconds() {
    let mut emu = booted();
    {
        let s = emu
            .firmware_mut()
            .app_mut()
            .model_mut()
            .thermostat
            .settings_mut();
        s.lock_enabled = true;
        s.pin = thermo_core::Pin::new([5, 5, 5, 5]).unwrap();
    }
    emu.click(Select);
    for _ in 0..12 {
        emu.click(Select);
    }
    emu.expect_text("Too many tries");
    emu.run_for(2000);
    emu.expect_text("Wait 2");
    emu.run_for(29_000);
    emu.expect_text("Enter PIN");
}

#[test]
fn factory_reset() {
    let mut emu = booted();
    emu.rotate(10);
    open_menu(&mut emu, "Factory reset");
    emu.click(Select);
    emu.expect_text("Erase all settings");
    emu.rotate(1);
    emu.click(Select);
    emu.expect_text("Settings erased");
    emu.run_for(2000);
    emu.expect_text("Target 21.5°");
    assert!(
        emu.firmware().app().model().hardware.saves >= 1,
        "saved at once"
    );
}

#[test]
fn menus_return_home_after_a_minute() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    emu.run_for(61_000);
    emu.expect_text("Target 21.5°");
}

#[test]
fn moving_an_interval_up_reorders_the_schedule() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    for _ in 0..2 {
        select_row(&mut emu, "Add interval");
        emu.click(Select);
        emu.click(Mode); // back to the schedule
    }
    // Make the third interval recognisable: 23.5°. Rows: Back, the night
    // interval, interval 2, interval 3, Add interval.
    emu.run_until(3000, |e| e.firmware().app().model().toast.is_none());
    emu.spin(-20);
    emu.rotate(3);
    emu.click(Select);
    emu.expect_text("Interval 3");
    select_row(&mut emu, "Temperature");
    emu.click(Select);
    emu.rotate(5);
    emu.click(Select);
    emu.expect_text("23.5°");
    select_row(&mut emu, "Move up");
    emu.click(Select);
    emu.expect_text("Interval 2");
    let schedule = *emu.firmware().app().model().thermostat.schedule();
    assert_eq!(schedule.len(), 3);
    assert_eq!(schedule.get(1).unwrap().temperature.deci_rounded(), 235);
    assert_eq!(schedule.get(2).unwrap().temperature.deci_rounded(), 230);
    // The second is the first ordinary interval: it cannot move above night.
    assert!(emu.find_text("Move up").is_none());
    check_health(&emu);
}

#[test]
fn a_once_interval_heats_on_its_day_only() {
    let mut emu = booted();
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    select_row(&mut emu, "Repeat");
    emu.click(Select);
    emu.rotate(2);
    emu.expect_text("Once");
    emu.click(Select);
    select_row(&mut emu, "Enabled");
    emu.click(Select);
    emu.hold(Mode, 1000);
    emu.run_for(500);
    // 10:00-14:00 today.
    emu.expect_text("Target 23.0°");
    // Nobody touches it for hours: coarser steps make that quicker.
    emu.poll_cost_ns = 5_000_000;
    emu.run_for(2 * 3_600_000 + 60_000); // 14:01
    emu.expect_text("Target 21.5°");
    // Unplugged overnight (the clock runs on its battery): it does not come
    // back the next day.
    emu.power_cycle(20 * 3_600_000); // tomorrow 10:01
    emu.run_for(60_000);
    assert_eq!(
        emu.rtc_time().map(|t| (t.date().day(), t.hour())),
        Some((22, 10))
    );
    emu.expect_text("Target 21.5°");
    let interval = *emu
        .firmware()
        .app()
        .model()
        .thermostat
        .schedule()
        .get(1)
        .unwrap();
    assert_eq!(interval.repeat, thermo_core::Repeat::Once);
    check_health(&emu);
}
