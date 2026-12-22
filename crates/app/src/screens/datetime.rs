//! Editor for a date and time, or just a time: the clock and interval
//! start and end.

use super::{Nav, Screen};
use crate::format::Text;
use crate::input::{Button, Gesture};
use crate::model::Model;
use crate::widgets::{self, WIDTH};
use core::fmt::Write;
use thermo_core::time::{days_in_month, MAX_YEAR, MIN_YEAR};
use thermo_core::{Date, DateTime, Repeat, TimeOfDay};
use thermo_gfx::fonts::{MEDIUM, MEDIUM_BOLD};
use thermo_gfx::{Frame, Rect};

/// What the editor changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTarget {
    Clock,
    IntervalStart(usize),
    IntervalEnd(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Year,
    Month,
    Day,
    Hour,
    Minute,
}

const WITH_DATE: [Part; 5] = [Part::Year, Part::Month, Part::Day, Part::Hour, Part::Minute];
const TIME_ONLY: [Part; 2] = [Part::Hour, Part::Minute];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeEditor {
    target: EditTarget,
    with_date: bool,
    cursor: usize,
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
}

impl DateTimeEditor {
    /// Opens the editor on the target's current value; `None` if the
    /// target interval does not exist.
    pub fn open(model: &Model, target: EditTarget) -> Option<DateTimeEditor> {
        let (with_date, date, time) = match target {
            EditTarget::Clock => {
                let now = model.clock.unwrap_or(DateTime::at(
                    Date::new(2026, 1, 1).unwrap_or(Date::MIN),
                    TimeOfDay::new(12, 0).unwrap_or(TimeOfDay::MIDNIGHT),
                ));
                (true, now.date(), now.time_of_day())
            }
            EditTarget::IntervalStart(i) | EditTarget::IntervalEnd(i) => {
                let x = model.thermostat.schedule().get(i)?;
                let start = matches!(target, EditTarget::IntervalStart(_));
                let (date, time) = if start {
                    (x.start_date, x.start)
                } else {
                    (x.end_date, x.end)
                };
                (x.repeat == Repeat::Once, date, time)
            }
        };
        Some(DateTimeEditor {
            target,
            with_date,
            cursor: 0,
            year: date.year(),
            month: date.month(),
            day: date.day(),
            hour: time.hour(),
            minute: time.minute(),
        })
    }

    fn parts(&self) -> &'static [Part] {
        if self.with_date {
            &WITH_DATE
        } else {
            &TIME_ONLY
        }
    }

    fn part(&self) -> Part {
        self.parts()[self.cursor.min(self.parts().len() - 1)]
    }

    fn date(&self) -> Date {
        Date::new_clamped(self.year, self.month, self.day)
    }

    fn time(&self) -> TimeOfDay {
        TimeOfDay::new(self.hour, self.minute).unwrap_or(TimeOfDay::MIDNIGHT)
    }

    fn turn(&mut self, steps: i32) {
        fn wrap(value: i32, steps: i32, min: i32, max: i32) -> i32 {
            let n = max - min + 1;
            min + ((value - min + steps) % n + n) % n
        }
        match self.part() {
            Part::Year => {
                self.year =
                    (self.year as i32 + steps).clamp(MIN_YEAR as i32, MAX_YEAR as i32) as u16;
            }
            Part::Month => self.month = wrap(self.month as i32, steps, 1, 12) as u8,
            Part::Day => {
                let max = days_in_month(self.year, self.month) as i32;
                self.day = wrap(self.day as i32, steps, 1, max) as u8;
            }
            Part::Hour => self.hour = wrap(self.hour as i32, steps, 0, 23) as u8,
            Part::Minute => self.minute = wrap(self.minute as i32, steps, 0, 59) as u8,
        }
        // A shorter month or a non-leap year can make the day invalid.
        self.day = self.day.min(days_in_month(self.year, self.month));
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        match gesture {
            Gesture::Turn(turn) => {
                // Minutes have the widest range: spinning speeds them up.
                let steps = if self.part() == Part::Minute {
                    turn.accelerated()
                } else {
                    turn.steps
                };
                self.turn(steps);
                Nav::Stay
            }
            Gesture::Click(Button::Select) => {
                if self.cursor + 1 < self.parts().len() {
                    self.cursor += 1;
                    Nav::Stay
                } else {
                    self.commit(model)
                }
            }
            Gesture::Click(Button::Mode) => {
                if self.cursor == 0 {
                    Nav::Pop(1)
                } else {
                    self.cursor -= 1;
                    Nav::Stay
                }
            }
            Gesture::LongPress(Button::Mode) => Nav::Home,
            Gesture::LongPress(Button::Select) => Nav::Stay,
        }
    }

    fn commit(&mut self, model: &mut Model) -> Nav {
        let date = self.date();
        let time = self.time();
        match self.target {
            EditTarget::Clock => {
                let now = DateTime::at(date, time);
                model.clock = Some(now);
                model.pending_clock = Some(now);
                model.show_toast(model.strings().msg_clock_set);
                Nav::Pop(1)
            }
            EditTarget::IntervalStart(i) | EditTarget::IntervalEnd(i) => {
                let Some(current) = model.thermostat.schedule().get(i).copied() else {
                    return Nav::Pop(1);
                };
                let mut x = current;
                let start = matches!(self.target, EditTarget::IntervalStart(_));
                if start {
                    x.start = time;
                    if self.with_date {
                        x.start_date = date;
                    }
                } else {
                    x.end = time;
                    if self.with_date {
                        x.end_date = date;
                    }
                }
                if x.repeat == Repeat::Once && !x.is_valid() {
                    if start {
                        // Keep the interval valid by moving its end: one hour later.
                        let end = x.start_moment().add_seconds(3600);
                        x.end = end.time_of_day();
                        x.end_date = end.date();
                        model.show_toast(model.strings().msg_end_moved);
                    } else {
                        model.show_toast(model.strings().msg_end_must_be_later);
                        return Nav::Stay;
                    }
                }
                if x != current {
                    if let Some(slot) = model.thermostat.schedule_mut().get_mut(i) {
                        *slot = x;
                    }
                }
                Nav::Pop(1)
            }
        }
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let s = model.strings();
        let title = match self.target {
            EditTarget::Clock => s.set_clock,
            EditTarget::IntervalStart(_) => s.start,
            EditTarget::IntervalEnd(_) => s.end,
        };
        widgets::title_bar(f, title);
        let part = self.part();
        let mut buf = Text::new();

        // Each part is drawn in its own box so the selected one can be
        // highlighted.
        let mut draw_part = |f: &mut Frame, r: Rect, p: Part, value: u32, digits: usize| {
            buf.clear();
            let _ = if digits == 4 {
                write!(buf, "{value:04}")
            } else {
                write!(buf, "{value:02}")
            };
            widgets::field(f, &MEDIUM_BOLD, r, buf.as_str(), p == part);
        };
        let time_y = if self.with_date { 36 } else { 24 };
        if self.with_date {
            let y = 17;
            let x0 = (WIDTH - 84) / 2;
            draw_part(f, Rect::new(x0, y, 32, 14), Part::Year, self.year as u32, 4);
            separator(f, x0 + 32, y, "-");
            draw_part(
                f,
                Rect::new(x0 + 38, y, 20, 14),
                Part::Month,
                self.month as u32,
                2,
            );
            separator(f, x0 + 58, y, "-");
            draw_part(
                f,
                Rect::new(x0 + 64, y, 20, 14),
                Part::Day,
                self.day as u32,
                2,
            );
        }
        let x0 = (WIDTH - 46) / 2;
        draw_part(
            f,
            Rect::new(x0, time_y, 20, 14),
            Part::Hour,
            self.hour as u32,
            2,
        );
        separator(f, x0 + 20, time_y, ":");
        draw_part(
            f,
            Rect::new(x0 + 26, time_y, 20, 14),
            Part::Minute,
            self.minute as u32,
            2,
        );

        if self.with_date {
            let mut day = Text::new();
            day.push_str(s.weekday(self.date().weekday()));
            thermo_gfx::text::draw_text_in(
                f,
                &MEDIUM,
                Rect::new(x0 + 50, time_y, WIDTH - x0 - 50, 14),
                day.as_str(),
                thermo_gfx::text::Align::Left,
                thermo_gfx::Color::On,
            );
        }
        let last = self.cursor + 1 == self.parts().len();
        widgets::hint(
            f,
            if last {
                s.hint_change_save
            } else {
                s.hint_change_next
            },
        );
    }
}

fn separator(f: &mut Frame, x: i32, y: i32, s: &str) {
    thermo_gfx::text::draw_text_in(
        f,
        &MEDIUM_BOLD,
        Rect::new(x, y, 6, 14),
        s,
        thermo_gfx::text::Align::Center,
        thermo_gfx::Color::On,
    );
}

impl From<DateTimeEditor> for Screen {
    fn from(e: DateTimeEditor) -> Screen {
        Screen::DateTime(e)
    }
}
