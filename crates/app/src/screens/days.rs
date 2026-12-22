//! Editor for the weekdays of a weekly interval.

use super::Nav;
use crate::input::{Button, Gesture};
use crate::model::Model;
use crate::widgets::{self, WIDTH};
use thermo_core::{Weekday, WeekdaySet};
use thermo_gfx::fonts::MEDIUM_BOLD;
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{draw, Color, Frame, Point, Rect};

/// Cursor positions: the seven days, then "OK".
const OK: usize = 7;
const BOX: i32 = 15;
const GAP: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaysEditor {
    index: usize,
    days: WeekdaySet,
    cursor: usize,
}

impl DaysEditor {
    pub fn new(index: usize, days: WeekdaySet) -> DaysEditor {
        DaysEditor {
            index,
            days,
            cursor: 0,
        }
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        match gesture {
            Gesture::Turn(turn) => {
                self.cursor = (self.cursor as i32 + turn.steps).clamp(0, OK as i32) as usize;
                Nav::Stay
            }
            Gesture::Click(Button::Select) if self.cursor == OK => {
                if self.days.is_empty() {
                    model.show_toast(model.strings().msg_pick_a_day);
                    return Nav::Stay;
                }
                let unchanged =
                    model.thermostat.schedule().get(self.index).map(|x| x.days) == Some(self.days);
                if !unchanged {
                    if let Some(x) = model.thermostat.schedule_mut().get_mut(self.index) {
                        x.days = self.days;
                    }
                }
                Nav::Pop(1)
            }
            Gesture::Click(Button::Select) => {
                self.days = self.days.toggled(Weekday::from_index(self.cursor as u8));
                Nav::Stay
            }
            Gesture::Click(Button::Mode) => Nav::Pop(1),
            Gesture::LongPress(Button::Mode) => Nav::Home,
            Gesture::LongPress(Button::Select) => Nav::Stay,
        }
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let s = model.strings();
        widgets::title_bar(f, s.days);
        let total = 7 * BOX + 6 * GAP;
        let x0 = (WIDTH - total) / 2;
        let y = 17;
        for day in Weekday::ALL {
            let i = day.index() as i32;
            let r = Rect::new(x0 + i * (BOX + GAP), y, BOX, BOX);
            let letter = s.weekday_letter(day);
            if self.days.contains(day) {
                draw::fill_round_rect(f, r, 2, Color::On);
                draw_text_in(f, &MEDIUM_BOLD, r, letter, Align::Center, Color::Off);
            } else {
                draw::round_rect(f, r, 2, Color::On);
                draw_text_in(f, &MEDIUM_BOLD, r, letter, Align::Center, Color::On);
            }
            if self.cursor == i as usize {
                // A caret under the selected day.
                let cx = r.x + BOX / 2;
                draw::fill_triangle(
                    f,
                    Point::new(cx, y + BOX + 2),
                    Point::new(cx - 3, y + BOX + 5),
                    Point::new(cx + 3, y + BOX + 5),
                    Color::On,
                );
            }
        }
        let ok = Rect::new(WIDTH - 34, 40, 32, 14);
        widgets::button(f, ok, s.ok_button, self.cursor == OK);
        let name = if self.cursor < OK {
            s.weekday(Weekday::from_index(self.cursor as u8))
        } else {
            ""
        };
        draw_text_in(
            f,
            &MEDIUM_BOLD,
            Rect::new(2, 40, 40, 14),
            name,
            Align::Left,
            Color::On,
        );
        widgets::hint(f, s.hint_day_on_off);
    }
}
