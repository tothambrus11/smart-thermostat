//! The simulator's line protocol.
//!
//! Commands, one per line on stdin:
//!
//! | command                    | effect                                    |
//! |----------------------------|-------------------------------------------|
//! | `down select` / `down mode` | presses a button and keeps it down       |
//! | `up select` / `up mode`     | releases it                              |
//! | `rotate <n> [ms]`          | turns the knob by n detents (± = cw/ccw), ms apart (default 100, at least 10) |
//! | `room <°C>`                | sets the room temperature                 |
//! | `outside <°C>`             | sets the outside temperature              |
//! | `speed <x>`                | runs simulated time x times real time     |
//! | `sensor ok\|disconnected\|badcrc\|stuck` | sensor faults                |
//! | `clock ok\|disconnected\|lose` | clock faults; `lose` removes its battery |
//! | `display ok\|disconnected` | unplugs the display                       |
//! | `flash ok\|broken`         | makes saving fail                         |
//! | `power <ms>`               | cuts the power for that long              |
//! | `find <text>`              | answers whether the display shows the text |
//! | `quit`                     | exits                                     |
//!
//! Output lines on stdout:
//!
//! * `FRAME <lit 0|1> <contrast> <base64>`: the display; the 1024 bytes are
//!   the controller's page-major layout as seen on the glass (byte
//!   `page * 128 + x`, bit `y % 8`). Sent when the image changes.
//! * `STATE key=value ...`: relay, room, target, time and health, about
//!   twice a second.
//! * `FIND 1|0 <text>`: the answer to `find`.
//! * `ERROR <message>`: a command that could not be understood.

use thermo_app::Button;
use thermo_emulator::devices::SensorFault;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Down(Button),
    Up(Button),
    /// Detents and the milliseconds between them.
    Rotate(i32, u64),
    Room(f64),
    Outside(f64),
    Speed(f64),
    Sensor(SensorFault),
    ClockConnected(bool),
    ClockLose,
    DisplayConnected(bool),
    FlashBroken(bool),
    Power(u64),
    Find(String),
    Quit,
}

fn button(word: Option<&str>) -> Result<Button, String> {
    match word {
        Some("select") | Some("ok") => Ok(Button::Select),
        Some("mode") => Ok(Button::Mode),
        other => Err(format!("unknown button {other:?}")),
    }
}

fn number<T: std::str::FromStr>(word: Option<&str>) -> Result<T, String> {
    let w = word.ok_or("missing number")?;
    w.parse().map_err(|_| format!("bad number {w:?}"))
}

/// Parses one line. Blank lines and `#` comments are `Ok(None)`.
pub fn parse(line: &str) -> Result<Option<Command>, String> {
    let mut words = line.split_whitespace();
    let Some(verb) = words.next() else {
        return Ok(None);
    };
    if verb == "find" {
        let text = line.trim_start()[4..].trim();
        if text.is_empty() {
            return Err("find: missing text".into());
        }
        return Ok(Some(Command::Find(text.to_string())));
    }
    let arg = words.next();
    let command = match verb {
        v if v.starts_with('#') => return Ok(None),
        "down" => Command::Down(button(arg)?),
        "up" => Command::Up(button(arg)?),
        "rotate" => {
            let n: i32 = number(arg)?;
            if n.abs() > 1000 {
                return Err("rotate: at most 1000 detents".into());
            }
            let ms = match words.next() {
                None => DEFAULT_DETENT_MS,
                // Faster than 10 ms a detent is beyond a hand on a real
                // knob, and beyond what the firmware's sampling resolves.
                w => number::<u64>(w)?.clamp(MIN_DETENT_MS, 1000),
            };
            Command::Rotate(n, ms)
        }
        "room" | "outside" => {
            let t: f64 = number(arg)?;
            if !(-40.0..=60.0).contains(&t) {
                return Err(format!("{verb}: between -40 and 60 °C"));
            }
            if verb == "room" {
                Command::Room(t)
            } else {
                Command::Outside(t)
            }
        }
        "speed" => {
            let x: f64 = number(arg)?;
            if !(0.1..=1000.0).contains(&x) {
                return Err("speed: between 0.1 and 1000".into());
            }
            Command::Speed(x)
        }
        "sensor" => Command::Sensor(match arg {
            Some("ok") => SensorFault::None,
            Some("disconnected") => SensorFault::Disconnected,
            Some("badcrc") => SensorFault::BadChecksum,
            Some("stuck") => SensorFault::Stuck,
            other => return Err(format!("sensor: unknown state {other:?}")),
        }),
        "clock" => match arg {
            Some("ok") => Command::ClockConnected(true),
            Some("disconnected") => Command::ClockConnected(false),
            Some("lose") => Command::ClockLose,
            other => return Err(format!("clock: unknown state {other:?}")),
        },
        "display" => match arg {
            Some("ok") => Command::DisplayConnected(true),
            Some("disconnected") => Command::DisplayConnected(false),
            other => return Err(format!("display: unknown state {other:?}")),
        },
        "flash" => match arg {
            Some("ok") => Command::FlashBroken(false),
            Some("broken") => Command::FlashBroken(true),
            other => return Err(format!("flash: unknown state {other:?}")),
        },
        "power" => {
            let ms: u64 = number(arg)?;
            Command::Power(ms.min(86_400_000))
        }
        "quit" | "exit" if arg.is_none() => Command::Quit,
        "quit" | "exit" => return Err(format!("{verb}: takes no arguments")),
        other => return Err(format!("unknown command {other:?}")),
    };
    if words.next().is_some() {
        return Err(format!("{verb}: too many arguments"));
    }
    Ok(Some(command))
}

/// Slow enough not to count as a fast spin.
pub const DEFAULT_DETENT_MS: u64 = 100;
/// The shortest interval between detents that `rotate` accepts.
pub const MIN_DETENT_MS: u64 = 10;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Parses "2026-12-21T12:00" or "2026-12-21T12:00:30".
pub fn parse_datetime(s: &str) -> Option<thermo_core::DateTime> {
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(str::parse::<u32>);
    let (y, mo, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(str::parse::<u32>);
    let (h, mi) = (t.next()?.ok()?, t.next()?.ok()?);
    let sec = t.next().map_or(Some(0), Result::ok)?;
    let date = thermo_core::Date::new(
        u16::try_from(y).ok()?,
        u8::try_from(mo).ok()?,
        u8::try_from(day).ok()?,
    )?;
    thermo_core::DateTime::new(
        date,
        u8::try_from(h).ok()?,
        u8::try_from(mi).ok()?,
        u8::try_from(sec).ok()?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert_eq!(
            parse("down select"),
            Ok(Some(Command::Down(Button::Select)))
        );
        assert_eq!(parse("  up mode "), Ok(Some(Command::Up(Button::Mode))));
        assert_eq!(
            parse("rotate -3"),
            Ok(Some(Command::Rotate(-3, DEFAULT_DETENT_MS)))
        );
        assert_eq!(parse("room 19.5"), Ok(Some(Command::Room(19.5))));
        assert_eq!(
            parse("sensor badcrc"),
            Ok(Some(Command::Sensor(SensorFault::BadChecksum)))
        );
        assert_eq!(parse("power 5000"), Ok(Some(Command::Power(5000))));
        assert_eq!(
            parse("find Night mode on "),
            Ok(Some(Command::Find("Night mode on".into())))
        );
        assert!(parse("find ").is_err());
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("# comment"), Ok(None));
        assert_eq!(parse("rotate 5 20"), Ok(Some(Command::Rotate(5, 20))));
        assert_eq!(parse("rotate 5 2"), Ok(Some(Command::Rotate(5, 10))));
        assert!(parse("rotate 5 20 1").is_err());
        assert!(parse("rotate").is_err());
        assert!(parse("rotate x").is_err());
        assert!(parse("rotate 99999").is_err());
        assert!(parse("down knob").is_err());
        assert!(parse("room 500").is_err());
        assert!(parse("speed 0").is_err());
        assert!(parse("quit now").is_err());
        assert!(parse("dance").is_err());
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0x00, 0x80]), "/wCA");
    }

    #[test]
    fn parses_start_times() {
        let t = parse_datetime("2026-12-21T07:05").unwrap();
        assert_eq!((t.hour(), t.minute(), t.second()), (7, 5, 0));
        assert_eq!(parse_datetime("2026-12-21T07:05:09").unwrap().second(), 9);
        assert!(parse_datetime("2026-02-30T07:05").is_none());
        assert!(parse_datetime("yesterday").is_none());
    }
}
