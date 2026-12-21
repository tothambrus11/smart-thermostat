//! The interactive simulator: the thermostat's real firmware on emulated
//! hardware, in real time. See [`protocol`] for the commands and output.
//!
//! ```text
//! thermo-sim [--start 2026-12-21T12:00] [--speed 1] [--room 20] [--outside 5] [--ds1307]
//! ```
//!
//! This is what the browser emulator runs inside its Linux VM.

mod protocol;

use protocol::Command;
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use thermo_app::{ClockHealth, SensorHealth};
use thermo_drivers::ds3231::Chip;
use thermo_emulator::{Emulator, Options};

/// Simulated time is advanced in slices of at most this much per pass, so
/// commands are handled promptly even when the host is slow.
const MAX_SLICE_MS: u64 = 50;
/// Frames are sent at most this often (real time).
const FRAME_INTERVAL: Duration = Duration::from_millis(40);
const STATE_INTERVAL: Duration = Duration::from_millis(500);

/// Simulated time one pass of the firmware's main loop takes. The real
/// loop is faster, but 1 ms keeps the knob and buttons exact; when the
/// simulation runs faster than real time, coarser steps keep it affordable
/// (in the browser's VM, 1 ms steps manage about 10 times real time).
fn poll_cost_ns(speed: f64) -> u64 {
    if speed > 2.0 {
        5_000_000
    } else {
        1_000_000
    }
}

/// After the last input, the simulation stays at real speed this long, so
/// the firmware sees the person's timing (presses, holds, turns).
const INPUT_TAIL_MS: u64 = 1500;

struct Args {
    options: Options,
    speed: f64,
}

fn parse_args() -> Result<Args, String> {
    let mut options = Options::default();
    let mut speed = 1.0;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--start" => {
                let v = value()?;
                options.start =
                    Some(protocol::parse_datetime(&v).ok_or(format!("bad --start {v:?}"))?);
            }
            "--no-clock" => options.start = None,
            "--speed" => speed = value()?.parse().map_err(|_| "bad --speed")?,
            "--room" => options.room = value()?.parse().map_err(|_| "bad --room")?,
            "--outside" => options.outside = value()?.parse().map_err(|_| "bad --outside")?,
            "--ds1307" => {
                options.rtc_chip = Chip::Ds1307;
                options.config.rtc_chip = Chip::Ds1307;
            }
            "--help" | "-h" => {
                println!("thermo-sim [--start YYYY-MM-DDTHH:MM] [--no-clock] [--speed X] [--room C] [--outside C] [--ds1307]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Args { options, speed })
}

/// Reads stdin lines on a thread of their own.
fn spawn_reader() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
        let _ = tx.send("quit".into());
    });
    rx
}

/// What the main loop keeps between commands.
struct Session {
    speed: f64,
    /// Simulated time at which a cut power comes back.
    power_on_at_ms: Option<u64>,
    /// Buttons held down (Select, Mode).
    held: [bool; 2],
    /// Until when (simulated) input is in progress.
    input_until_ms: u64,
}

impl Session {
    /// The speed to run at: real time while a person is using the controls,
    /// since a press or a turn takes them real time at any speed.
    fn effective_speed(&self, now_ms: u64) -> f64 {
        if self.held.iter().any(|&h| h) || now_ms < self.input_until_ms {
            self.speed.min(1.0)
        } else {
            self.speed
        }
    }
}

fn held_index(button: thermo_app::Button) -> usize {
    match button {
        thermo_app::Button::Select => 0,
        thermo_app::Button::Mode => 1,
    }
}

fn apply(
    emu: &mut Emulator,
    command: Command,
    session: &mut Session,
    out: &mut impl Write,
) -> bool {
    let input = matches!(
        command,
        Command::Down(_) | Command::Up(_) | Command::Rotate(..)
    );
    match command {
        Command::Down(b) => {
            session.held[held_index(b)] = true;
            emu.queue_down(b);
        }
        Command::Up(b) => {
            session.held[held_index(b)] = false;
            emu.queue_up(b);
        }
        Command::Rotate(n, ms) => emu.queue_rotate(n, ms),
        Command::Room(t) => emu.set_room(t),
        Command::Outside(t) => emu.set_outside(t),
        Command::Speed(x) => session.speed = x,
        Command::Sensor(f) => emu.hardware_mut().sensor.fault = f,
        Command::ClockConnected(c) => emu.hardware_mut().rtc.connected = c,
        Command::ClockLose => emu.hardware_mut().rtc.lose_time(),
        Command::DisplayConnected(c) => {
            let mut hw = emu.hardware_mut();
            if !c {
                // Unplugging also removes its power: it comes back reset.
                let seed = hw.now_ns as u32;
                hw.display.power_cycle(seed);
            }
            hw.display.connected = c;
        }
        Command::FlashBroken(b) => emu.flash().set_broken(b),
        Command::Power(ms) => {
            emu.power_off();
            session.power_on_at_ms = Some(emu.now_ms() + ms);
        }
        Command::Find(text) => {
            let _ = writeln!(out, "FIND {} {}", emu.shows(&text) as u8, text);
        }
        Command::Quit => return false,
    }
    if input {
        let busy_ms = emu.hardware().panel.idle_after() / 1_000_000;
        session.input_until_ms = busy_ms.max(emu.now_ms()) + INPUT_TAIL_MS;
    }
    true
}

fn state_line(emu: &Emulator) -> String {
    if !emu.is_powered() {
        let hw = emu.hardware();
        return format!(
            "STATE power=0 relay=0 room={:.2} radiator={:.1} outside={:.1} uptime=0",
            hw.room.room, hw.room.radiator, hw.room.outside
        );
    }
    let model = emu.firmware().app().model();
    let status = model.thermostat.status();
    let time = emu.rtc_time().map_or("none".to_string(), |t| {
        let d = t.date();
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            d.year(),
            d.month(),
            d.day(),
            t.hour(),
            t.minute(),
            t.second()
        )
    });
    let sensor = match model.hardware.sensor {
        SensorHealth::Starting => "starting",
        SensorHealth::Ok => "ok",
        SensorHealth::Fault => "fault",
    };
    let clock = match model.hardware.clock {
        ClockHealth::Ok => "ok",
        ClockHealth::NotSet => "notset",
        ClockHealth::Fault => "fault",
    };
    let hw = emu.hardware();
    format!(
        "STATE power=1 relay={} room={:.2} radiator={:.1} outside={:.1} target={} night={} time={} sensor={} clock={} saves={} uptime={}",
        hw.relay as u8,
        hw.room.room,
        hw.room.radiator,
        hw.room.outside,
        status.target,
        status.night as u8,
        time,
        sensor,
        clock,
        model.hardware.saves,
        emu.now_ms() / 1000,
    )
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("thermo-sim: {e}");
            std::process::exit(2);
        }
    };
    let mut session = Session {
        speed: args.speed,
        power_on_at_ms: None,
        held: [false; 2],
        input_until_ms: 0,
    };
    let mut emu = Emulator::new(args.options);
    let input = spawn_reader();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let _ = writeln!(out, "READY thermo-sim {}", env!("CARGO_PKG_VERSION"));
    let _ = out.flush();

    let mut last_real = Instant::now();
    let mut sim_debt_ms = 0.0f64;
    let mut last_frame: Option<(bool, u8, Vec<u8>)> = None;
    let mut last_frame_sent = Instant::now() - FRAME_INTERVAL;
    let mut last_state = Instant::now() - STATE_INTERVAL;
    loop {
        // Commands first, so they act at the current simulated time.
        let input_before = session.input_until_ms;
        let mut running = true;
        while let Ok(line) = input.try_recv() {
            match protocol::parse(&line) {
                Ok(Some(c)) => running &= apply(&mut emu, c, &mut session, &mut out),
                Ok(None) => {}
                Err(e) => {
                    let _ = writeln!(out, "ERROR {e}");
                }
            }
        }
        if !running {
            break;
        }
        if session.input_until_ms != input_before {
            // Time owed from before the input would otherwise run at once,
            // stretching a press that has just begun.
            sim_debt_ms = 0.0;
        }

        // Catch simulated time up with real time.
        let now = Instant::now();
        let speed = session.effective_speed(emu.now_ms());
        emu.poll_cost_ns = poll_cost_ns(speed);
        sim_debt_ms += now.duration_since(last_real).as_secs_f64() * 1000.0 * speed;
        last_real = now;
        // A host that cannot keep up slows the simulation rather than
        // queueing unbounded work.
        sim_debt_ms = sim_debt_ms.min(1000.0);
        let slice = (sim_debt_ms as u64).min(MAX_SLICE_MS);
        if slice > 0 {
            emu.run_for(slice);
            sim_debt_ms -= slice as f64;
        }
        if session.power_on_at_ms.is_some_and(|at| emu.now_ms() >= at) {
            session.power_on_at_ms = None;
            emu.power_on();
        }

        if now.duration_since(last_frame_sent) >= FRAME_INTERVAL {
            let hw = emu.hardware();
            let lit = hw.powered && hw.display.is_lit();
            let contrast = hw.display.contrast;
            drop(hw);
            let frame = emu.screen();
            let bytes: Vec<u8> = frame.pages().iter().flatten().copied().collect();
            let current = (lit, contrast, bytes);
            if last_frame.as_ref() != Some(&current) {
                let _ = writeln!(
                    out,
                    "FRAME {} {} {}",
                    lit as u8,
                    contrast,
                    protocol::base64(&current.2)
                );
                last_frame = Some(current);
                last_frame_sent = now;
            }
        }
        if now.duration_since(last_state) >= STATE_INTERVAL {
            let _ = writeln!(out, "{}", state_line(&emu));
            last_state = now;
        }
        let _ = out.flush();
        if sim_debt_ms < 1.0 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
