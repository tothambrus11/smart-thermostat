//! PIN entry: unlocking the menus, and choosing a new PIN.
//!
//! A forgotten PIN is reset by holding MODE for [`RESET_HOLD_MS`] on the
//! unlock screen: whoever can touch the device may reset it, as with the
//! factory reset, but not by accident.

use super::{ListScreen, Nav, Screen, Tick};
use crate::format;
use crate::input::{Button, Gesture, LONG_PRESS_MS};
use crate::model::{Model, PIN_ATTEMPTS, PIN_LOCKOUT_MS};
use crate::pages::Page;
use crate::widgets::{self, WIDTH};
use thermo_core::Pin;
use thermo_gfx::fonts::{LARGE, MEDIUM_BOLD, SMALL};
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{draw, Color, Frame, Rect};

/// How long MODE must be held on the unlock screen to reset the PIN.
pub const RESET_HOLD_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinPurpose {
    /// Opens the menus.
    Unlock,
    /// First entry of a new PIN; turns the lock on when `enable_lock`.
    NewPin { enable_lock: bool },
    /// Second entry, which must repeat the first.
    ConfirmPin { first: [u8; 4], enable_lock: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinEntry {
    purpose: PinPurpose,
    digits: [u8; 4],
    position: usize,
    /// How long MODE has been held on this screen (for the reset progress
    /// bar): a hold that began before the screen opened counts from then.
    mode_held_ms: u64,
    /// When the screen first ticked.
    opened_ms: Option<u64>,
}

impl PinEntry {
    pub const fn new(purpose: PinPurpose) -> PinEntry {
        PinEntry {
            purpose,
            digits: [0; 4],
            position: 0,
            mode_held_ms: 0,
            opened_ms: None,
        }
    }

    pub fn purpose(&self) -> PinPurpose {
        self.purpose
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        let blocked = self.purpose == PinPurpose::Unlock && model.pin_blocked_for().is_some();
        match gesture {
            Gesture::Turn(_) | Gesture::Click(Button::Select) if blocked => Nav::Stay,
            Gesture::Turn(turn) => {
                let d = &mut self.digits[self.position];
                *d = (*d as i32 + turn.steps).rem_euclid(10) as u8;
                Nav::Stay
            }
            Gesture::Click(Button::Select) => {
                if self.position < 3 {
                    self.position += 1;
                    self.digits[self.position] = 0;
                    Nav::Stay
                } else {
                    self.finish(model)
                }
            }
            Gesture::Click(Button::Mode) => {
                if self.position == 0 {
                    Nav::Pop(1)
                } else {
                    self.digits[self.position] = 0;
                    self.position -= 1;
                    Nav::Stay
                }
            }
            // On the unlock screen a long MODE press may be the start of a
            // PIN reset; elsewhere it goes home, as on every screen.
            Gesture::LongPress(Button::Mode) if self.purpose != PinPurpose::Unlock => Nav::Home,
            Gesture::LongPress(_) => Nav::Stay,
        }
    }

    fn finish(&mut self, model: &mut Model) -> Nav {
        let entered = self.digits;
        self.digits = [0; 4];
        self.position = 0;
        match self.purpose {
            PinPurpose::Unlock => {
                if model.thermostat.settings().pin.matches(&entered) {
                    model.unlocked = true;
                    model.pin_failures = 0;
                    Nav::Replace(Screen::List(ListScreen::new(Page::Main)))
                } else {
                    model.pin_failures = model.pin_failures.saturating_add(1);
                    if model.pin_failures >= PIN_ATTEMPTS {
                        model.pin_failures = 0;
                        model.pin_blocked_until = Some(model.now_ms + PIN_LOCKOUT_MS);
                        model.show_toast(model.strings().msg_too_many_tries);
                    } else {
                        model.show_toast(model.strings().msg_wrong_pin);
                    }
                    Nav::Stay
                }
            }
            PinPurpose::NewPin { enable_lock } => {
                Nav::Replace(Screen::Pin(PinEntry::new(PinPurpose::ConfirmPin {
                    first: entered,
                    enable_lock,
                })))
            }
            PinPurpose::ConfirmPin { first, enable_lock } => {
                if first != entered {
                    model.show_toast(model.strings().msg_pins_differ);
                    return Nav::Replace(Screen::Pin(PinEntry::new(PinPurpose::NewPin {
                        enable_lock,
                    })));
                }
                let Some(pin) = Pin::new(entered) else {
                    return Nav::Pop(1);
                };
                let settings = model.thermostat.settings_mut();
                settings.pin = pin;
                if enable_lock {
                    settings.lock_enabled = true;
                }
                // The user just proved they know it.
                model.unlocked = true;
                let s = model.strings();
                model.show_toast(if enable_lock {
                    s.msg_lock_on
                } else {
                    s.msg_pin_changed
                });
                Nav::Pop(1)
            }
        }
    }

    pub fn tick(&mut self, tick: Tick, model: &mut Model) -> Nav {
        let opened = *self.opened_ms.get_or_insert(tick.now_ms);
        let on_screen = tick.now_ms.saturating_sub(opened);
        self.mode_held_ms = tick.mode_held_ms.unwrap_or(0).min(on_screen);
        if self.purpose == PinPurpose::Unlock && self.mode_held_ms >= RESET_HOLD_MS {
            model.thermostat.settings_mut().reset_pin();
            model.unlocked = true;
            model.pin_failures = 0;
            model.pin_blocked_until = None;
            model.show_toast(model.strings().msg_pin_reset_lock_off);
            return Nav::Replace(Screen::List(ListScreen::new(Page::Main)));
        }
        Nav::Stay
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let s = model.strings();
        let title = match self.purpose {
            PinPurpose::Unlock => s.enter_pin,
            PinPurpose::NewPin { .. } => s.new_pin,
            PinPurpose::ConfirmPin { .. } => s.repeat_pin,
        };
        widgets::title_bar(f, title);

        let resetting = self.purpose == PinPurpose::Unlock && self.mode_held_ms >= LONG_PRESS_MS;
        let blocked = if self.purpose == PinPurpose::Unlock {
            model.pin_blocked_for()
        } else {
            None
        };

        if resetting {
            draw_text_in(
                f,
                &MEDIUM_BOLD,
                Rect::new(0, 17, WIDTH, 12),
                s.keep_holding_mode[0],
                Align::Center,
                Color::On,
            );
            draw_text_in(
                f,
                &SMALL,
                Rect::new(0, 31, WIDTH, 9),
                s.keep_holding_mode[1],
                Align::Center,
                Color::On,
            );
            widgets::progress(
                f,
                Rect::new(14, 44, WIDTH - 28, 10),
                self.mode_held_ms,
                RESET_HOLD_MS,
            );
            return;
        }
        if let Some(ms) = blocked {
            let t = s.wait(ms.div_ceil(1000));
            draw_text_in(
                f,
                &MEDIUM_BOLD,
                Rect::new(0, 20, WIDTH, 12),
                t.as_str(),
                Align::Center,
                Color::On,
            );
            widgets::hint(f, s.hint_hold_mode);
            return;
        }

        let (w, gap, y) = (20, 6, 17);
        let x0 = (WIDTH - (4 * w + 3 * gap)) / 2;
        for (i, &digit) in self.digits.iter().enumerate() {
            let r = Rect::new(x0 + i as i32 * (w + gap), y, w, 24);
            if i == self.position {
                draw::fill_round_rect(f, r, 3, Color::On);
                let mut digit = format::number(digit as u64);
                if digit.is_empty() {
                    digit.push_str("0");
                }
                draw_text_in(f, &LARGE, r, digit.as_str(), Align::Center, Color::Off);
            } else {
                draw::round_rect(f, r, 3, Color::On);
                if i < self.position {
                    draw::fill_circle(
                        f,
                        thermo_gfx::Point::new(r.x + w / 2, r.y + 12),
                        3,
                        Color::On,
                    );
                }
            }
        }
        let hint = match self.purpose {
            PinPurpose::Unlock if model.pin_failures > 0 => {
                s.tries_left((PIN_ATTEMPTS - model.pin_failures) as u64)
            }
            PinPurpose::Unlock => format::text(s.hint_hold_mode),
            _ => format::text(s.hint_digit_next),
        };
        widgets::hint(f, hint.as_str());
    }
}
