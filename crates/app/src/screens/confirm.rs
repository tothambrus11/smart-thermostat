//! A yes/no question before something that cannot be undone.

use super::Nav;
use crate::input::{Button, Gesture};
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

    fn texts(&self) -> (&'static str, &'static str, &'static str) {
        match self.action {
            ConfirmAction::FactoryReset => {
                ("Factory reset", "Erase all settings", "and the schedule?")
            }
            ConfirmAction::ResetPin => ("Reset PIN", "Forget the PIN and", "turn the lock off?"),
            ConfirmAction::DeleteInterval(_) => ("Delete", "Delete this", "interval?"),
        }
    }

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
                model.show_toast("Settings erased");
                Nav::Home
            }
            ConfirmAction::ResetPin => {
                model.thermostat.settings_mut().reset_pin();
                model.show_toast("PIN reset");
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
                    model.show_toast("Interval deleted");
                }
                // Close the question and the deleted interval's page.
                Nav::Pop(2)
            }
        }
    }

    pub fn render(&self, f: &mut Frame, _model: &Model) {
        let (title, line1, line2) = self.texts();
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
        widgets::button(f, Rect::new(14, 46, 44, 16), "No", !self.yes);
        widgets::button(f, Rect::new(70, 46, 44, 16), "Yes", self.yes);
    }
}
