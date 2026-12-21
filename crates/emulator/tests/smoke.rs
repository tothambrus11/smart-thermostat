mod common;
use common::*;

#[test]
fn boots_to_the_home_screen() {
    let emu = booted();
    emu.expect_text("Mon 12:00");
    emu.expect_text("20.0°C");
    emu.expect_text("Target 21.5°");
    emu.expect_text("Normal");
}
