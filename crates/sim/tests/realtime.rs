//! The simulator binary, driven as the web page drives it: in real time.
//! A person's presses and turns take the same real time whatever the
//! simulation speed, so they must mean the same to the firmware.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Sim {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    state: HashMap<String, String>,
}

impl Sim {
    fn start(speed: &str) -> Sim {
        let mut child = Command::new(env!("CARGO_BIN_EXE_thermo-sim"))
            .args(["--speed", speed])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start thermo-sim");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut sim = Sim {
            child,
            stdin,
            lines,
            state: HashMap::new(),
        };
        sim.wait_for("the sensor", Duration::from_secs(20), |s| {
            s.get("sensor").map(String::as_str) == Some("ok")
        });
        sim
    }

    fn send(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Reads output until a STATE line satisfies `done`.
    fn wait_for(
        &mut self,
        what: &str,
        timeout: Duration,
        done: impl Fn(&HashMap<String, String>) -> bool,
    ) -> HashMap<String, String> {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            let Ok(line) = self.lines.recv_timeout(Duration::from_millis(100)) else {
                continue;
            };
            assert!(!line.starts_with("ERROR"), "{line}");
            if let Some(rest) = line.strip_prefix("STATE ") {
                for pair in rest.split(' ') {
                    if let Some((k, v)) = pair.split_once('=') {
                        self.state.insert(k.into(), v.into());
                    }
                }
                if done(&self.state) {
                    return self.state.clone();
                }
            }
        }
        panic!("timed out waiting for {what}; state {:?}", self.state);
    }

    /// The state after `ms` of real time.
    fn state_after(&mut self, ms: u64) -> HashMap<String, String> {
        let end = Instant::now() + Duration::from_millis(ms);
        self.wait_for("time to pass", Duration::from_millis(ms + 2000), |_| {
            Instant::now() >= end
        })
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_short_press_is_short_at_any_speed() {
    let mut sim = Sim::start("10");
    sim.send("down mode");
    sleep(Duration::from_millis(100));
    sim.send("up mode");
    // A click toggles night mode; a long press would only go home.
    sim.wait_for("night mode", Duration::from_secs(3), |s| {
        s.get("night").map(String::as_str) == Some("1")
    });
}

/// Quick detents, as a mouse wheel or a drag sends them.
fn quick_turn_result(speed: &str) -> String {
    let mut sim = Sim::start(speed);
    let before = sim.state["target"].clone();
    // One write, so a busy host cannot spread the detents out in time
    // (that would change how much the firmware accelerates them).
    sim.send(&["rotate 1 10"; 6].join("\n"));
    let after = sim.state_after(2000)["target"].clone();
    assert_ne!(before, after, "the turns at speed {speed} did nothing");
    after
}

#[test]
fn quick_turns_mean_the_same_at_any_speed() {
    assert_eq!(quick_turn_result("1"), quick_turn_result("10"));
}
