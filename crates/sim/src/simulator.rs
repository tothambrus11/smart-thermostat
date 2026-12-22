//! The simulator's engine: the emulated thermostat, driven by protocol
//! lines and paced against real time. The `thermo-sim` binary feeds it
//! stdin and prints its output; the browser's WebAssembly build calls it
//! from JavaScript.

use crate::protocol::{self, Command};
use thermo_app::{ClockHealth, SensorHealth};
use thermo_drivers::ds3231::Chip;
use thermo_emulator::{Emulator, Options};

/// Simulated time is advanced in slices of at most this much per pass, so
/// commands are handled promptly even when the host is slow.
const MAX_SLICE_MS: u64 = 50;
/// Frames are sent at most this often (real time).
const FRAME_INTERVAL_MS: f64 = 40.0;
const STATE_INTERVAL_MS: f64 = 500.0;
/// Simulated time owed to real time is capped at this much: a host that
/// cannot keep up slows the simulation rather than queueing unbounded work.
const MAX_DEBT_MS: f64 = 1000.0;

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

pub const USAGE: &str =
    "thermo-sim [--start YYYY-MM-DDTHH:MM] [--no-clock] [--speed X] [--room C] [--outside C] [--ds1307]";

/// How the simulation starts.
#[derive(Clone, Copy, Debug)]
pub struct Args {
    pub options: Options,
    pub speed: f64,
}

impl Args {
    /// Parses command-line style arguments (without the program name).
    pub fn parse<'a>(args: impl IntoIterator<Item = &'a str>) -> Result<Args, String> {
        let mut options = Options::default();
        let mut speed = 1.0;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value"));
            match arg {
                "--start" => {
                    let v = value()?;
                    options.start =
                        Some(protocol::parse_datetime(v).ok_or(format!("bad --start {v:?}"))?);
                }
                "--no-clock" => options.start = None,
                "--speed" => speed = value()?.parse().map_err(|_| "bad --speed")?,
                "--room" => options.room = value()?.parse().map_err(|_| "bad --room")?,
                "--outside" => options.outside = value()?.parse().map_err(|_| "bad --outside")?,
                "--ds1307" => {
                    options.rtc_chip = Chip::Ds1307;
                    options.config.rtc_chip = Chip::Ds1307;
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        if !(speed > 0.0 && speed <= 100.0) {
            return Err("--speed: between 0 and 100".into());
        }
        Ok(Args { options, speed })
    }
}

/// What is kept between commands.
#[derive(Debug)]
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

fn apply(emu: &mut Emulator, command: Command, session: &mut Session, out: &mut String) -> bool {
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
            out.push_str(&format!("FIND {} {}\n", emu.shows(&text) as u8, text));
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

/// The emulated thermostat with its session, paced against real time.
#[derive(Debug)]
pub struct Simulator {
    emu: Emulator,
    session: Session,
    /// Simulated milliseconds owed to real time.
    debt_ms: f64,
    /// Real milliseconds since start, as told to [`Simulator::advance`].
    real_ms: f64,
    last_frame: Option<(bool, u8, Vec<u8>)>,
    last_frame_ms: f64,
    last_state_ms: f64,
    out: String,
    running: bool,
}

impl Simulator {
    /// Boots the thermostat; the output starts with `READY`.
    pub fn new(args: Args) -> Simulator {
        let mut sim = Simulator {
            emu: Emulator::new(args.options),
            session: Session {
                speed: args.speed,
                power_on_at_ms: None,
                held: [false; 2],
                input_until_ms: 0,
            },
            debt_ms: 0.0,
            real_ms: 0.0,
            last_frame: None,
            last_frame_ms: -FRAME_INTERVAL_MS,
            last_state_ms: -STATE_INTERVAL_MS,
            out: String::new(),
            running: true,
        };
        sim.out.push_str(concat!(
            "READY thermo-sim ",
            env!("CARGO_PKG_VERSION"),
            "\n"
        ));
        sim
    }

    /// Handles one protocol line, at the current simulated time.
    pub fn input(&mut self, line: &str) {
        match protocol::parse(line) {
            Ok(Some(command)) => {
                let input_before = self.session.input_until_ms;
                if !apply(&mut self.emu, command, &mut self.session, &mut self.out) {
                    self.running = false;
                }
                if self.session.input_until_ms != input_before {
                    // Time owed from before the input would otherwise run at
                    // once, stretching a press that has just begun.
                    self.debt_ms = 0.0;
                }
            }
            Ok(None) => {}
            Err(e) => {
                self.out.push_str("ERROR ");
                self.out.push_str(&e);
                self.out.push('\n');
            }
        }
    }

    /// Whether `quit` has not been received.
    pub fn running(&self) -> bool {
        self.running
    }

    /// Lets `real_elapsed_ms` of real time pass: runs the simulation for its
    /// share (at most one slice per call; call again while [`Simulator::busy`])
    /// and queues the frame and state lines that are due.
    pub fn advance(&mut self, real_elapsed_ms: f64) {
        self.real_ms += real_elapsed_ms.max(0.0);
        let speed = self.session.effective_speed(self.emu.now_ms());
        self.emu.poll_cost_ns = poll_cost_ns(speed);
        self.debt_ms = (self.debt_ms + real_elapsed_ms.max(0.0) * speed).min(MAX_DEBT_MS);
        let slice = (self.debt_ms as u64).min(MAX_SLICE_MS);
        if slice > 0 {
            self.emu.run_for(slice);
            self.debt_ms -= slice as f64;
        }
        if self
            .session
            .power_on_at_ms
            .is_some_and(|at| self.emu.now_ms() >= at)
        {
            self.session.power_on_at_ms = None;
            self.emu.power_on();
        }
        if self.real_ms - self.last_frame_ms >= FRAME_INTERVAL_MS {
            self.send_frame();
        }
        if self.real_ms - self.last_state_ms >= STATE_INTERVAL_MS {
            self.out.push_str(&state_line(&self.emu));
            self.out.push('\n');
            self.last_state_ms = self.real_ms;
        }
    }

    /// Whether simulated time is still owed (call [`Simulator::advance`]
    /// again without waiting).
    pub fn busy(&self) -> bool {
        self.debt_ms >= 1.0
    }

    fn send_frame(&mut self) {
        let hw = self.emu.hardware();
        let lit = hw.powered && hw.display.is_lit();
        let contrast = hw.display.contrast;
        drop(hw);
        let frame = self.emu.screen();
        let bytes: Vec<u8> = frame.pages().iter().flatten().copied().collect();
        let current = (lit, contrast, bytes);
        if self.last_frame.as_ref() != Some(&current) {
            self.out.push_str(&format!(
                "FRAME {} {} {}\n",
                lit as u8,
                contrast,
                protocol::base64(&current.2)
            ));
            self.last_frame = Some(current);
            self.last_frame_ms = self.real_ms;
        }
    }

    /// The output lines produced since the last call.
    pub fn take_output(&mut self) -> String {
        std::mem::take(&mut self.out)
    }

    /// The output produced since [`Simulator::clear_output`], without
    /// taking it.
    pub fn output(&self) -> &str {
        &self.out
    }

    pub fn clear_output(&mut self) {
        self.out.clear();
    }

    pub fn emulator(&self) -> &Emulator {
        &self.emu
    }
}
