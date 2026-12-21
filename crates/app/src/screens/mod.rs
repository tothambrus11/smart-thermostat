//! The screens of the user interface.
//!
//! Each screen reacts to [`Gesture`]s, may change the [`Model`], and tells
//! the [`App`](crate::App) where to go next with a [`Nav`]. Screens are a
//! closed set of plain values, so the navigation stack needs no allocator.

mod confirm;
mod datetime;
mod days;
mod home;
mod list;
mod pin;

pub use confirm::{Confirm, ConfirmAction};
pub use datetime::{DateTimeEditor, EditTarget};
pub use days::DaysEditor;
pub use home::Home;
pub use list::ListScreen;
pub use pin::{PinEntry, PinPurpose};

use crate::input::{Button, Gesture};
use crate::model::Model;
use thermo_gfx::Frame;

/// Where to go after handling a gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Stay,
    /// Opens a screen on top of this one.
    Push(Screen),
    /// Replaces this screen.
    Replace(Screen),
    /// Closes this many screens (never the home screen).
    Pop(u8),
    /// Back to the home screen.
    Home,
}

/// Per-step information for screens beyond the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    pub now_ms: u64,
    /// How long the MODE button has been held, if it is down.
    pub mode_held_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home(Home),
    List(ListScreen),
    DateTime(DateTimeEditor),
    Days(DaysEditor),
    Pin(PinEntry),
    Confirm(Confirm),
}

impl Screen {
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        match self {
            Screen::Home(s) => s.gesture(gesture, model),
            Screen::List(s) => s.gesture(gesture, model),
            Screen::DateTime(s) => s.gesture(gesture, model),
            Screen::Days(s) => s.gesture(gesture, model),
            Screen::Pin(s) => s.gesture(gesture, model),
            Screen::Confirm(s) => s.gesture(gesture, model),
        }
    }

    pub fn tick(&mut self, tick: Tick, model: &mut Model) -> Nav {
        match self {
            Screen::Pin(s) => s.tick(tick, model),
            _ => Nav::Stay,
        }
    }

    pub fn render(&self, frame: &mut Frame, model: &Model) {
        match self {
            Screen::Home(s) => s.render(frame, model),
            Screen::List(s) => s.render(frame, model),
            Screen::DateTime(s) => s.render(frame, model),
            Screen::Days(s) => s.render(frame, model),
            Screen::Pin(s) => s.render(frame, model),
            Screen::Confirm(s) => s.render(frame, model),
        }
    }

    /// The brightness being chosen, so the display can preview it.
    pub fn brightness_preview(&self) -> Option<u8> {
        match self {
            Screen::List(s) => s.brightness_preview(),
            _ => None,
        }
    }
}

/// The common "back" gesture: a click on MODE.
pub(crate) fn is_back(gesture: Gesture) -> bool {
    gesture == Gesture::Click(Button::Mode)
}
