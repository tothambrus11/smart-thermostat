//! A yes/no question before something that cannot be undone.

use super::Nav;
use crate::input::{Button, Gesture};
use crate::lang::Strings;
use crate::model::Model;
use crate::widgets::{self, WIDTH};
use thermo_gfx::fonts::MEDIUM;
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{Color, Frame, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    FactoryReset,
    ResetPin,
    DeleteInterval(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirm {
    action: ConfirmAction,
    yes: bool,
}

impl Confirm {
    /// Opens with "No" selected.
    pub const fn new(action: ConfirmAction) -> Confirm {
        Confirm { action, yes: false }
    }

    /// The title and the question's two lines.
    fn texts(&self, s: &Strings) -> (&'static str, [&'static str; 2]) {
        match self.action {
            ConfirmAction::FactoryReset => (s.factory_reset, s.confirm_factory_reset),
            ConfirmAction::ResetPin => (s.reset_pin, s.confirm_reset_pin),
            ConfirmAction::DeleteInterval(_) => (s.delete, s.confirm_delete),
        }
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        match gesture {
            Gesture::Turn(turn) => {
                if turn.steps % 2 != 0 {
                    self.yes = !self.yes;
                }
                Nav::Stay
            }
            Gesture::Click(Button::Select) if self.yes => self.run(model),
            Gesture::Click(_) => Nav::Pop(1),
            Gesture::LongPress(Button::Mode) => Nav::Home,
            Gesture::LongPress(Button::Select) => Nav::Stay,
        }
    }

    fn run(&self, model: &mut Model) -> Nav {
        match self.action {
            ConfirmAction::FactoryReset => {
                model.thermostat.factory_reset();
                model.save_now = true;
                model.show_toast(model.strings().msg_settings_erased);
                Nav::Home
            }
            ConfirmAction::ResetPin => {
                model.thermostat.settings_mut().reset_pin();
                model.show_toast(model.strings().msg_pin_reset);
                Nav::Pop(1)
            }
            ConfirmAction::DeleteInterval(i) => {
                if model
                    .thermostat
                    .schedule()
                    .get(i)
                    .is_some_and(|x| !x.is_night())
                {
                    let _ = model.thermostat.schedule_mut().remove(i);
                    model.show_toast(model.strings().msg_interval_deleted);
                }
                // Close the question and the deleted interval's page.
                Nav::Pop(2)
            }
        }
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let s = model.strings();
        let (title, [line1, line2]) = self.texts(s);
        widgets::title_bar(f, title);
        draw_text_in(
            f,
            &MEDIUM,
            Rect::new(0, 15, WIDTH, 12),
            line1,
            Align::Center,
            Color::On,
        );
        draw_text_in(
            f,
            &MEDIUM,
            Rect::new(0, 28, WIDTH, 12),
            line2,
            Align::Center,
            Color::On,
        );
        widgets::button(f, Rect::new(14, 46, 44, 16), s.no, !self.yes);
        widgets::button(f, Rect::new(70, 46, 44, 16), s.yes, self.yes);
    }
}
