//! Settings survive power cuts, including cuts in the middle of saving.

mod common;
use common::*;
use thermo_core::Temperature;
use thermo_emulator::flash::SECTOR_SIZE;

fn default_temperature(emu: &Emulator) -> i16 {
    emu.firmware()
        .app()
        .model()
        .thermostat
        .settings()
        .default_temperature
        .deci_rounded()
}

fn set_default(emu: &mut Emulator, deci: i16) {
    emu.firmware_mut()
        .app_mut()
        .model_mut()
        .thermostat
        .settings_mut()
        .default_temperature = Temperature::from_deci(deci);
}

#[test]
fn changes_are_saved_and_restored() {
    let mut emu = booted();
    emu.rotate(-7);
    open_menu(&mut emu, "Schedule");
    emu.click(Select);
    select_row(&mut emu, "Add interval");
    emu.click(Select);
    emu.hold(Mode, 1000);
    emu.click(Mode); // night on
    emu.run_for(6000);
    assert!(emu.firmware().app().model().hardware.saves >= 1);
    emu.power_cycle(500);
    emu.run_for(3000);
    assert_eq!(default_temperature(&emu), 208);
    assert_eq!(emu.firmware().app().model().thermostat.schedule().len(), 2);
    emu.expect_text("Target 18.0°");
    check_health(&emu);
}

#[test]
fn saving_waits_for_the_user_to_finish() {
    let mut emu = booted();
    for _ in 0..5 {
        emu.rotate(1);
        emu.run_for(1000);
    }
    assert_eq!(emu.flash().erases(), 0, "no save while still turning");
    emu.run_for(6000);
    assert_eq!(emu.flash().erases(), 1, "one save for the whole adjustment");
}

#[test]
fn turning_through_the_save_deadline_loses_no_detents() {
    let mut emu = booted();
    let start = default_temperature(&emu);
    // Back and forth for 40 s, past the 30 s deadline for saving: an erase
    // stalls the firmware, which then would miss the knob's steps.
    emu.queue_rotate(1, 80);
    for _ in 0..250 {
        emu.queue_rotate(1, 80);
        emu.queue_rotate(-1, 80);
    }
    emu.run_for(40_500);
    assert_eq!(default_temperature(&emu), start + 1);
    assert_eq!(emu.flash().erases(), 0, "no save while turning");
    emu.run_for(2000);
    assert_eq!(emu.flash().erases(), 1, "saved once the knob rests");
}

#[test]
fn a_power_cut_at_any_point_of_a_save_keeps_old_or_new_settings() {
    let mut emu = booted();
    set_default(&mut emu, 190);
    emu.run_for(6000);
    assert_eq!(emu.flash().erases(), 1);
    let mut old = 190;
    let mut cuts = 0;
    for byte in 0.. {
        let new = if old == 250 { 260 } else { 250 };
        set_default(&mut emu, new);
        emu.flash().cut_power_after(byte);
        emu.run_for(6000);
        let cut = emu.flash().power_lost();
        emu.power_cycle(100);
        emu.run_for(1000);
        let restored = default_temperature(&emu);
        assert!(
            restored == old || restored == new,
            "cut after {byte} bytes: restored {restored}, saved {old} and {new}"
        );
        if !cut {
            assert_eq!(restored, new, "a complete save is kept");
            break;
        }
        cuts += 1;
        old = restored;
        assert!(byte < 2 * SECTOR_SIZE as usize, "save never completes");
    }
    assert!(cuts > 50, "the record is written over many bytes ({cuts})");
    check_health(&emu);
}

#[test]
fn a_failing_flash_is_reported() {
    let mut emu = booted();
    emu.flash().set_broken(true);
    emu.rotate(1);
    emu.run_for(7000);
    emu.expect_text("SAVE FAILED");
    emu.flash().set_broken(false);
    emu.run_for(6000);
    assert!(!emu.shows("SAVE FAILED"));
}

#[test]
fn a_blank_flash_starts_with_defaults() {
    let emu = booted();
    assert_eq!(default_temperature(&emu), 215);
    assert_eq!(emu.firmware().app().model().thermostat.schedule().len(), 1);
}
