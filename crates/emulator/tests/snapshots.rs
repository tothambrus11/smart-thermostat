//! Pictures of the main screens, compared pixel for pixel. Run with
//! `UPDATE_SNAPSHOTS=1` after an intended change and review the diff.

mod common;
use common::*;

#[test]
fn screens() {
    let mut emu = booted_with(Options {
        room: 19.6,
        ..Options::default()
    });
    assert_snapshot("home", &emu.screen());
    emu.click(Select);
    assert_snapshot("menu", &emu.screen());
    select_row(&mut emu, "Schedule");
    emu.click(Select);
    emu.rotate(1);
    assert_snapshot("schedule", &emu.screen());
    emu.click(Select);
    select_row(&mut emu, "Temperature");
    emu.click(Select);
    assert_snapshot("interval-edit", &emu.screen());
    emu.click(Mode);
    select_row(&mut emu, "Start");
    emu.click(Select);
    assert_snapshot("time-editor", &emu.screen());
    emu.hold(Mode, 1000);
    open_menu(&mut emu, "Clock");
    emu.click(Select);
    assert_snapshot("clock-editor", &emu.screen());
    emu.hold(Mode, 1000);
    open_menu(&mut emu, "Security");
    emu.click(Select);
    select_row(&mut emu, "PIN lock");
    emu.click(Select);
    emu.rotate(4);
    assert_snapshot("pin-entry", &emu.screen());
    emu.hold(Mode, 1000);
    open_menu(&mut emu, "Factory reset");
    emu.click(Select);
    assert_snapshot("confirm", &emu.screen());
}

#[test]
fn screens_in_hungarian() {
    let mut emu = booted_with(Options {
        room: 19.6,
        ..Options::default()
    });
    open_menu(&mut emu, "Language");
    emu.click(Select);
    emu.rotate(1);
    emu.click(Select);
    emu.expect_text("Menü");
    assert_snapshot("hu-menu", &emu.screen());
    emu.hold(Mode, 1000);
    emu.run_for(2000);
    assert_snapshot("hu-home", &emu.screen());
    emu.click(Select);
    select_row(&mut emu, "Ütemezés");
    emu.click(Select);
    emu.rotate(1);
    emu.click(Select);
    assert_snapshot("hu-night", &emu.screen());
    emu.hold(Mode, 1000);
    emu.click(Select);
    select_row(&mut emu, "Gyári beállítás");
    emu.click(Select);
    assert_snapshot("hu-confirm", &emu.screen());
}
