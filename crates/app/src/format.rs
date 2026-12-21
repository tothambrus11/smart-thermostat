//! Text formatting into fixed buffers.

use core::fmt::Write;
use thermo_core::{Date, DateTime, Interval, Repeat, Temperature, TimeOfDay};
use thermo_gfx::text::TextBuf;

/// The text buffer used for labels and values.
pub type Text = TextBuf<32>;

pub fn text(s: &str) -> Text {
    let mut t = Text::new();
    t.push_str(s);
    t
}

/// "21.5°".
pub fn temperature(t: Temperature) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "{t}°");
    s
}

/// "+0.3°" / "-1.0°" (always signed).
pub fn signed_temperature(t: Temperature) -> Text {
    let mut s = Text::new();
    if t.deci_rounded() >= 0 {
        s.push_str("+");
    }
    let _ = write!(s, "{t}°");
    s
}

/// "±0.3°".
pub fn band(t: Temperature) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "±{t}°");
    s
}

/// "07:05".
pub fn time(t: TimeOfDay) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "{:02}:{:02}", t.hour(), t.minute());
    s
}

/// "2026-12-24".
pub fn date(d: Date) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "{:04}-{:02}-{:02}", d.year(), d.month(), d.day());
    s
}

/// "24.12." (day and month).
pub fn short_date(d: Date) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "{:02}.{:02}.", d.day(), d.month());
    s
}

/// "Mon 07:05".
pub fn weekday_time(t: DateTime) -> Text {
    let mut s = Text::new();
    let _ = write!(
        s,
        "{} {:02}:{:02}",
        t.weekday().short_name(),
        t.hour(),
        t.minute()
    );
    s
}

/// The time window of an interval: "22:00-06:00", or for a one-off
/// "24.12. 18:00" (its start).
pub fn interval_window(i: &Interval) -> Text {
    let mut s = Text::new();
    match i.repeat {
        Repeat::Daily | Repeat::Weekly => {
            let _ = write!(s, "{}-{}", time(i.start).as_str(), time(i.end).as_str());
        }
        Repeat::Once => {
            let _ = write!(
                s,
                "{} {}",
                short_date(i.start_date).as_str(),
                time(i.start).as_str()
            );
        }
    }
    s
}

/// "1d 02:03" style duration from milliseconds.
pub fn duration(ms: u64) -> Text {
    let mut s = Text::new();
    let minutes = ms / 60_000;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 {
        let _ = write!(s, "{days}d {hours:02}:{mins:02}");
    } else {
        let _ = write!(s, "{hours}:{mins:02}");
    }
    s
}

/// A plain number.
pub fn number(n: u64) -> Text {
    let mut s = Text::new();
    let _ = write!(s, "{n}");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(temperature(Temperature::from_deci(215)).as_str(), "21.5°");
        assert_eq!(
            signed_temperature(Temperature::from_deci(3)).as_str(),
            "+0.3°"
        );
        assert_eq!(
            signed_temperature(Temperature::from_deci(-10)).as_str(),
            "-1.0°"
        );
        assert_eq!(band(Temperature::from_deci(3)).as_str(), "±0.3°");
        assert_eq!(time(TimeOfDay::new(7, 5).unwrap()).as_str(), "07:05");
        assert_eq!(date(Date::new(2026, 12, 4).unwrap()).as_str(), "2026-12-04");
        assert_eq!(duration(0).as_str(), "0:00");
        assert_eq!(duration((26 * 60 + 3) * 60_000).as_str(), "1d 02:03");
        let mut night = Interval::night();
        assert_eq!(interval_window(&night).as_str(), "22:00-06:00");
        night = Interval::custom(Date::new(2026, 12, 24).unwrap());
        night.repeat = Repeat::Once;
        assert_eq!(interval_window(&night).as_str(), "24.12. 10:00");
    }
}
