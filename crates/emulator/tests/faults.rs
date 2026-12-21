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
    // Its NACKs told the firmware, which initialises it again.
    emu.run_for(11_000);
    emu.expect_text("Target 21.5°");
    check_health(&emu);
}

#[test]
fn a_display_that_reset_silently_is_repaired_by_the_refresh() {
    let mut emu = booted();
    // A glitch on its supply resets it without any failed transfer.
    emu.hardware_mut().display.power_cycle(7);
    emu.run_for(500);
    assert!(!emu.hardware().display.is_lit());
    emu.run_for(10_500);
    assert!(emu.hardware().display.is_lit());
    emu.expect_text("Target 21.5°");
}

/// Starts reading the clock chip's hours register (12 h = 0x12) by hand and
/// stops after three bits, so the chip is left sending a '1' with a '0'
/// next, and SCL low.
fn leave_the_clock_chip_mid_read(emu: &Emulator) {
    use embedded_hal::delay::DelayNs;
    use embedded_hal::digital::{InputPin, OutputPin};
    use thermo_emulator::hardware::PinId;

    let mut sda = emu.probe(PinId::Sda);
    let mut scl = emu.probe(PinId::Scl);
    let mut delay = emu.probe_delay();
    let mut wait = || delay.delay_us(5);
    let clock = |scl: &mut thermo_emulator::hardware::SimPin, wait: &mut dyn FnMut()| {
        scl.set_high().unwrap();
        wait();
        scl.set_low().unwrap();
        wait();
    };
    let start = |sda: &mut thermo_emulator::hardware::SimPin,
                 scl: &mut thermo_emulator::hardware::SimPin,
                 wait: &mut dyn FnMut()| {
        sda.set_high().unwrap();
        wait();
        scl.set_high().unwrap();
        wait();
        sda.set_low().unwrap();
        wait();
        scl.set_low().unwrap();
        wait();
    };
    let send = |sda: &mut thermo_emulator::hardware::SimPin,
                scl: &mut thermo_emulator::hardware::SimPin,
                wait: &mut dyn FnMut(),
                byte: u8| {
        for i in (0..=8).rev() {
            // Bit 0 of the loop is the acknowledge slot: SDA released.
            let high = i == 0 || byte & (1 << (i - 1)) != 0;
            if high {
                sda.set_high().unwrap();
            } else {
                sda.set_low().unwrap();
            }
            wait();
            clock(scl, wait);
        }
    };
    start(&mut sda, &mut scl, &mut wait);
    send(&mut sda, &mut scl, &mut wait, 0x68 << 1);
    send(&mut sda, &mut scl, &mut wait, 0x02);
    start(&mut sda, &mut scl, &mut wait);
    send(&mut sda, &mut scl, &mut wait, 0x68 << 1 | 1);
    for _ in 0..3 {
        clock(&mut scl, &mut wait);
    }
    assert!(sda.is_high().unwrap(), "the chip sends a '1'");
}

#[test]
fn recovery_frees_a_bus_left_mid_read() {
    use thermo_drivers::bitbang::{BitBangI2c, Timing};
    use thermo_emulator::hardware::PinId;
    use thermo_emulator::i2c::BusViolation;

    let mut emu = booted();
    leave_the_clock_chip_mid_read(&emu);
    // A master that knows nothing of the transfer, as after a reset.
    let mut bus = BitBangI2c::new(
        emu.probe(PinId::Sda),
        emu.probe(PinId::Scl),
        emu.probe_delay(),
        Timing::FAST,
    );
    assert_eq!(bus.recover(), Ok(()));
    assert!(emu.hardware().sda() && emu.hardware().scl());
    // Recovery cuts the chip's byte short, which is its purpose.
    let violations = std::mem::take(&mut emu.hardware_mut().engine.violations);
    assert_eq!(violations, [BusViolation::InterruptedTransmit]);
    emu.run_for(2000);
    check_health(&emu);
}

#[test]
fn a_reset_mid_read_is_recovered_from() {
    let mut emu = booted();
    leave_the_clock_chip_mid_read(&emu);
    let drawn = emu.hardware().display.data_bytes;
    emu.reset_mcu();
    emu.hardware_mut().engine.violations.clear();
    emu.run_for(50);
    // The display keeps its picture through the reset: check that it
    // receives a new one.
    assert!(
        emu.hardware().display.data_bytes > drawn,
        "display unreachable"
    );
    emu.run_for(3000);
    emu.expect_text("Mon 12:00");
    assert!(!emu.shows("CLOCK ERROR"));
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
    emu.power_off();
    assert!(!emu.shows("Target"), "the screen goes dark");
    emu.run_for(1000);
    let boot = emu.now_ns();
    emu.power_on();
    emu.run_for(125_000);
    assert!(emu.relay());
    // The relay stayed off for the minimum off time after boot: the
    // firmware never switched it on earlier, even briefly.
    let first_on = emu
        .hardware()
        .relay_log
        .iter()
        .find(|e| e.on && e.at_ns >= boot)
        .map(|e| e.at_ns)
        .unwrap();
    assert!(
        first_on - boot >= 120_000_000_000,
        "on {} ms after boot",
        (first_on - boot) / 1_000_000
    );
}
