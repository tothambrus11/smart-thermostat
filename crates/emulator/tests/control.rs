//! The thermostat controlling the simulated room.

mod common;
use common::*;
use thermo_emulator::devices::SensorFault;

/// Simulates long stretches faster: fewer, longer loop iterations.
fn coarse(emu: &mut Emulator) {
    emu.poll_cost_ns = 5_000_000;
}

#[test]
fn keeps_the_room_near_the_target() {
    let mut emu = booted_with(Options {
        room: 17.0,
        outside: 0.0,
        ..Options::default()
    });
    coarse(&mut emu);
    emu.run_for(125_000);
    assert!(emu.relay(), "cold room: heating");
    emu.run_for(3 * 3600 * 1000);
    let mut min: f64 = 100.0;
    let mut max: f64 = -100.0;
    for _ in 0..120 {
        emu.run_for(60_000);
        min = min.min(emu.room());
        max = max.max(emu.room());
    }
    assert!(min > 20.3 && max < 22.8, "room ranged {min:.2}..{max:.2}");
    let log = emu.hardware().relay_log.clone();
    assert!(log.len() >= 4, "the relay cycles: {log:?}");
    // Minimum on and off times hold.
    for pair in log.windows(2) {
        let gap_ms = (pair[1].at_ns - pair[0].at_ns) / 1_000_000;
        let min_ms = if pair[0].on { 60_000 } else { 120_000 };
        assert!(
            gap_ms >= min_ms,
            "relay switched after {gap_ms} ms: {pair:?}"
        );
    }
    check_health(&emu);
}

/// Whether `icon` is drawn in the status bar's icon area.
fn status_icon(emu: &Emulator, icon: &thermo_gfx::image::Image) -> bool {
    use thermo_gfx::Canvas;
    let frame = emu.screen();
    (90..121).any(|x| {
        (0..2).any(|y| {
            (0..icon.height as i32).all(|dy| {
                (0..icon.width as i32)
                    .all(|dx| frame.pixel(x + dx, y + dy) == icon.pixel(dx as u32, dy as u32))
            })
        })
    })
}

#[test]
fn heating_icon_follows_the_relay() {
    let mut emu = booted_with(Options {
        room: 15.0,
        ..Options::default()
    });
    assert!(!emu.relay(), "held off after power-up");
    assert!(
        status_icon(&emu, &thermo_app::icons::FLAME_OUTLINE),
        "waiting:\n{}",
        ascii(&emu.screen())
    );
    emu.run_for(120_000);
    assert!(emu.relay());
    assert!(
        status_icon(&emu, &thermo_app::icons::FLAME),
        "heating:\n{}",
        ascii(&emu.screen())
    );
}

#[test]
fn sensor_failure_turns_the_heating_off() {
    let mut emu = booted_with(Options {
        room: 15.0,
        ..Options::default()
    });
    emu.run_for(120_000);
    assert!(emu.relay());
    emu.hardware_mut().sensor.fault = SensorFault::Disconnected;
    emu.run_for(25_000);
    assert!(emu.relay(), "a short outage is ridden out");
    emu.run_for(10_000);
    assert!(!emu.relay(), "stale reading: heating off");
    emu.expect_text("SENSOR ERROR - heat off");
    emu.hardware_mut().sensor.fault = SensorFault::None;
    emu.run_for(130_000);
    assert!(emu.relay(), "recovers");
    emu.expect_text("Normal");
    check_health(&emu);
}

#[test]
fn corrupted_readings_are_rejected() {
    let mut emu = booted_with(Options {
        room: 15.0,
        ..Options::default()
    });
    // Heating: the room is cold. Readings that were believed would keep it
    // on; rejected ones go stale, and stale readings turn it off.
    emu.run_for(120_000);
    assert!(emu.relay());
    emu.hardware_mut().sensor.fault = SensorFault::BadChecksum;
    emu.run_for(40_000);
    assert!(!emu.relay());
    assert!(emu.firmware().app().model().hardware.sensor_errors > 5);
    assert!(emu.shows("SENSOR ERROR - heat off"));
}

#[test]
fn stuck_conversions_time_out() {
    let mut emu = booted();
    emu.hardware_mut().sensor.fault = SensorFault::Stuck;
    emu.run_for(40_000);
    emu.expect_text("SENSOR ERROR - heat off");
    check_health(&emu);
}

#[test]
fn night_starts_on_schedule() {
    let mut emu = booted_with(Options {
        start: Some(at(2026, 12, 21, 21, 58)),
        ..Options::default()
    });
    emu.expect_text("Target 21.5°");
    emu.run_for(150_000);
    emu.expect_text("Mon 22:00");
    emu.expect_text("Target 18.0°");
    emu.expect_text("Night until 06:00");
}

#[test]
fn a_day_of_schedule() {
    let mut emu = booted_with(Options {
        start: Some(at(2026, 12, 21, 9, 0)),
        ..Options::default()
    });
    {
        let t = &mut emu.firmware_mut().app_mut().model_mut().thermostat;
        let i = t
            .schedule_mut()
            .add(Date::new(2026, 12, 21).unwrap())
            .unwrap();
        t.schedule_mut().get_mut(i).unwrap().enabled = true;
    }
    coarse(&mut emu);
    let target = |emu: &Emulator| {
        emu.firmware()
            .app()
            .model()
            .thermostat
            .status()
            .target
            .deci_rounded()
    };
    emu.run_for(30 * 60_000);
    assert_eq!(target(&emu), 215);
    emu.run_for(31 * 60_000); // 10:01
    assert_eq!(target(&emu), 230);
    emu.run_for(4 * 3_600_000); // 14:01
    assert_eq!(target(&emu), 215);
    emu.run_for(8 * 3_600_000); // 22:01
    assert_eq!(target(&emu), 180);
    check_health(&emu);
}
