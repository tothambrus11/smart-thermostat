//! The home screen: time, room temperature, set point and what drives it.

use super::{ListScreen, Nav, PinEntry, PinPurpose, Screen};
use crate::format::{self, Text};
use crate::icons;
use crate::input::{Button, Gesture};
use crate::model::{ClockHealth, Model, SensorHealth};
use crate::pages::Page;
use crate::widgets::{self, WIDTH};
use core::fmt::Write;
use thermo_core::{Repeat, TargetSource, ToggleResult};
use thermo_gfx::fonts::{LARGE, MEDIUM, SMALL};
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{Canvas, Color, Frame, Point, Rect};

/// How long the set point stays enlarged after turning the knob.
pub const ADJUST_DISPLAY_MS: u64 = 3000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Home {
    /// When the knob last changed the set point.
    adjusted_at: Option<u64>,
}

impl Home {
    pub const fn new() -> Home {
        Home { adjusted_at: None }
    }

    fn adjusting(&self, now_ms: u64) -> bool {
        self.adjusted_at
            .is_some_and(|t| now_ms.saturating_sub(t) < ADJUST_DISPLAY_MS)
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        let locked = model.needs_pin();
        match gesture {
            Gesture::Turn(turn) => {
                if locked {
                    model.show_toast(model.strings().msg_locked);
                } else {
                    let clock = model.clock;
                    model
                        .thermostat
                        .adjust_current_target(clock, turn.accelerated());
                    self.adjusted_at = Some(model.now_ms);
                }
                Nav::Stay
            }
            Gesture::Click(Button::Select) => {
                if locked {
                    Nav::Push(Screen::Pin(PinEntry::new(PinPurpose::Unlock)))
                } else {
                    Nav::Push(Screen::List(ListScreen::new(Page::Main)))
                }
            }
            Gesture::Click(Button::Mode) => {
                let s = model.strings();
                if locked {
                    model.show_toast(s.msg_locked);
                    return Nav::Stay;
                }
                let clock = model.clock;
                let message = match model.thermostat.toggle_night(clock) {
                    ToggleResult::NightOn => s.msg_night_on,
                    ToggleResult::NightOff => s.msg_night_off,
                    ToggleResult::Disabled if clock.is_none() => s.msg_set_clock_first,
                    ToggleResult::Disabled => s.msg_night_disabled,
                };
                model.show_toast(message);
                Nav::Stay
            }
            Gesture::LongPress(_) => Nav::Stay,
        }
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let status = model.thermostat.status();
        let hw = &model.hardware;
        let s = model.strings();

        // Status bar: clock on the left, state icons on the right.
        let clock = model
            .clock
            .map_or(format::text("--:--"), |now| format::weekday_time(now, s));
        draw_text_in(
            f,
            &SMALL,
            Rect::new(0, 0, 70, 9),
            clock.as_str(),
            Align::Left,
            Color::On,
        );
        let mut x = WIDTH;
        if status.heating {
            x -= 8;
            widgets::icon(f, &icons::FLAME, Point::new(x, 0), Color::On);
        } else if status.demand {
            x -= 8;
            widgets::icon(f, &icons::FLAME_OUTLINE, Point::new(x, 0), Color::On);
        }
        x -= 11;
        let mode_icon = if status.night {
            &icons::MOON
        } else {
            &icons::SUN
        };
        widgets::icon(f, mode_icon, Point::new(x, 0), Color::On);
        if model.thermostat.settings().lock_enabled {
            x -= 10;
            widgets::icon(f, &icons::LOCK, Point::new(x, 1), Color::On);
        }
        f.hline(0, 10, WIDTH, Color::On);

        // Big number: the room temperature, or the set point while adjusting.
        let adjusting = self.adjusting(model.now_ms);
        let mut big = Text::new();
        let shown = if adjusting {
            Some(status_target(model))
        } else {
            status.room
        };
        match shown {
            Some(t) => {
                let _ = write!(big, "{t}°C");
            }
            None => {
                big.push_str("--.-°C");
            }
        }
        draw_text_in(
            f,
            &LARGE,
            Rect::new(0, 13, WIDTH, 19),
            big.as_str(),
            Align::Center,
            Color::On,
        );

        // Second line: the set point, or a label while adjusting.
        let mut line = Text::new();
        if adjusting {
            line.push_str(s.set_target);
        } else {
            let _ = write!(line, "{} {}°", s.target, status_target(model));
        }
        draw_text_in(
            f,
            &MEDIUM,
            Rect::new(0, 35, WIDTH, 12),
            line.as_str(),
            Align::Center,
            Color::On,
        );

        // Bottom line: a warning, or what sets the target.
        let warning = if hw.sensor == SensorHealth::Fault {
            Some(s.sensor_error)
        } else if hw.clock == ClockHealth::Fault {
            Some(s.clock_error)
        } else if hw.clock == ClockHealth::NotSet || model.clock.is_none() {
            Some(s.clock_not_set)
        } else if !hw.storage_ok {
            Some(s.save_failed)
        } else {
            None
        };
        let bottom = Rect::new(0, 54, WIDTH, 10);
        match warning {
            Some(text) => {
                f.fill_rect(bottom, Color::On);
                widgets::icon(f, &icons::WARNING, Point::new(1, 54), Color::Off);
                draw_text_in(
                    f,
                    &SMALL,
                    Rect::new(11, 54, WIDTH - 12, 10),
                    text,
                    Align::Center,
                    Color::Off,
                );
            }
            None => {
                let text = source_text(model, status.source);
                draw_text_in(f, &SMALL, bottom, text.as_str(), Align::Center, Color::On);
            }
        }
    }
}

/// The set point to show: the last computed one.
fn status_target(model: &Model) -> thermo_core::Temperature {
    model.thermostat.status().target
}

/// "Night until 06:00", "Normal", "Interval 2 until 14:00"...
fn source_text(model: &Model, source: TargetSource) -> Text {
    let s = model.strings();
    let mut t = Text::new();
    match source {
        TargetSource::ClockUnset => {
            t.push_str(s.normal_no_clock);
        }
        TargetSource::Default => {
            t.push_str(s.normal);
        }
        TargetSource::Interval(i) => {
            if let Some(interval) = model.thermostat.schedule().get(i) {
                // The end: "06:00", or for a one-off "24.12. 18:00".
                let mut end = Text::new();
                if interval.repeat == Repeat::Once && !interval.is_night() {
                    end.push_str(format::short_date(interval.end_date, s).as_str());
                    end.push_str(" ");
                }
                end.push_str(format::time(interval.end).as_str());
                t = if interval.is_night() {
                    s.until(s.night, end.as_str())
                } else {
                    s.until(s.numbered(s.interval, i as u64 + 1).as_str(), end.as_str())
                };
            }
        }
    }
    t
}
