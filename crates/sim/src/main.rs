//! The simulator on stdin and stdout, in real time.
//!
//! ```text
//! thermo-sim [--start 2026-12-21T12:00] [--speed 1] [--room 20] [--outside 5] [--ds1307]
//! ```
//!
//! This is what the browser emulator runs inside its Linux VM. See
//! [`thermo_sim::protocol`] for the commands and output.

use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use thermo_sim::{Args, Simulator, USAGE};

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return;
    }
    let args = match Args::parse(args.iter().map(String::as_str)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("thermo-sim: {e}");
            std::process::exit(2);
        }
    };
    let mut sim = Simulator::new(args);
    let input = spawn_reader();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let mut last = Instant::now();
    while sim.running() {
        // Commands first, so they act at the current simulated time.
        while let Ok(line) = input.try_recv() {
            sim.input(&line);
        }
        let now = Instant::now();
        sim.advance(now.duration_since(last).as_secs_f64() * 1000.0);
        last = now;
        let _ = out.write_all(sim.take_output().as_bytes());
        let _ = out.flush();
        if !sim.busy() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let _ = out.write_all(sim.take_output().as_bytes());
    let _ = out.flush();
}
