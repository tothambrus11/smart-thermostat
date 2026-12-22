//! The application: screens, navigation, idle handling and display power.

use crate::input::{Button, Gesture, Gestures, Input};
use crate::model::{Environment, Model};
use crate::screens::{Home, Nav, Screen, Tick};
use crate::widgets;
use thermo_core::settings::BRIGHTNESS_LEVELS;
use thermo_core::{DateTime, Status, Thermostat};
use thermo_gfx::{Canvas, Color, Frame};

/// Menus close, and the lock re-engages, after this long without input.
pub const IDLE_MS: u64 = 60_000;
/// The deepest the screens nest (home, menu, schedule, interval, editor,
/// question).
pub const STACK_DEPTH: usize = 6;
/// Display contrast for each brightness level, and when dimmed.
pub const CONTRAST_LEVELS: [u8; BRIGHTNESS_LEVELS as usize] = [0x08, 0x40, 0x90, 0xff];
pub const DIMMED_CONTRAST: u8 = 0x00;

#[derive(Clone, Debug)]
pub struct App {
    model: Model,
    gestures: Gestures,
    stack: [Screen; STACK_DEPTH],
    depth: usize,
    last_input_ms: u64,
    /// When `step` last ran: input also advances `model.now_ms`, so the
    /// heating statistics count from here.
    last_step_ms: u64,
    dimmed: bool,
}

impl App {
    pub fn new(thermostat: Thermostat) -> App {
        App {
            model: Model::new(thermostat),
            gestures: Gestures::new(),
            stack: [Screen::Home(Home::new()); STACK_DEPTH],
            depth: 1,
            last_input_ms: 0,
            last_step_ms: 0,
            dimmed: false,
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut Model {
        &mut self.model
    }

    /// The screen on top.
    pub fn screen(&self) -> &Screen {
        &self.stack[self.depth - 1]
    }

    /// How many screens are open (1 = home).
    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmed
    }

    /// One control step: takes in the hardware state, runs the thermostat
    /// and the time-driven parts of the UI. Returns the thermostat status;
    /// its `heating` is the relay state to apply.
    pub fn step(&mut self, env: &Environment) -> Status {
        let elapsed = env.now_ms.saturating_sub(self.last_step_ms);
        self.last_step_ms = self.last_step_ms.max(env.now_ms);
        let was_heating = self.model.thermostat.status().heating;
        self.model.now_ms = self.model.now_ms.max(env.now_ms);
        // A clock time set in the UI wins until the firmware has written it.
        self.model.clock = self.model.pending_clock.or(env.clock);
        self.model.hardware = env.hardware;

        let now = self.model.now_ms;
        let status = self
            .model
            .thermostat
            .update(now, self.model.clock, env.room);
        if was_heating {
            self.model.stats.heating_ms += elapsed;
        }
        if status.heating && !was_heating {
            self.model.stats.heating_cycles += 1;
        }

        if let Some(gesture) = self.gestures.tick(now) {
            if !self.dimmed {
                self.dispatch(gesture);
            }
        }
        let tick = Tick {
            now_ms: now,
            mode_held_ms: self.gestures.held_ms(Button::Mode, now),
        };
        let nav = self.stack[self.depth - 1].tick(tick, &mut self.model);
        self.navigate(nav);

        let idle = now.saturating_sub(self.last_input_ms);
        if idle >= IDLE_MS {
            if self.depth > 1 {
                self.navigate(Nav::Home);
            }
            self.model.unlocked = false;
        }
        if let Some(limit) = self.model.thermostat.settings().dim_timeout.millis() {
            if idle >= limit && self.depth == 1 {
                self.dimmed = true;
            }
        }
        if self.model.toast.is_some_and(|(_, until)| until <= now) {
            self.model.toast = None;
        }
        status
    }

    /// Handles one input event at `now_ms`.
    pub fn input(&mut self, input: Input, now_ms: u64) {
        self.model.now_ms = self.model.now_ms.max(now_ms);
        let now = self.model.now_ms;
        let gesture = self.gestures.input(input, now);
        self.last_input_ms = now;
        if self.dimmed {
            // The first touch only wakes the display.
            self.dimmed = false;
            self.gestures.swallow_current_presses();
            return;
        }
        if let Some(gesture) = gesture {
            self.dispatch(gesture);
        }
    }

    fn dispatch(&mut self, gesture: Gesture) {
        let nav = self.stack[self.depth - 1].gesture(gesture, &mut self.model);
        self.navigate(nav);
    }

    fn navigate(&mut self, nav: Nav) {
        match nav {
            Nav::Stay => {}
            Nav::Push(screen) => {
                if self.depth < STACK_DEPTH {
                    self.depth += 1;
                }
                self.stack[self.depth - 1] = screen;
            }
            Nav::Replace(screen) => {
                // The home screen stays at the bottom.
                if self.depth == 1 {
                    self.depth = 2;
                }
                self.stack[self.depth - 1] = screen;
            }
            Nav::Pop(n) => self.depth = self.depth.saturating_sub(n as usize).max(1),
            Nav::Home => self.depth = 1,
        }
        if nav != Nav::Stay {
            // A press that changed the screen must not also act on the new one.
            self.gestures.swallow_current_presses();
        }
    }

    /// Draws the current screen.
    pub fn render(&self, frame: &mut Frame) {
        frame.clear(Color::Off);
        self.screen().render(frame, &self.model);
        if let Some((text, _)) = &self.model.toast {
            widgets::toast(frame, text.as_str());
        }
    }

    /// The display contrast to use now.
    pub fn contrast(&self) -> u8 {
        if self.dimmed {
            return DIMMED_CONTRAST;
        }
        let level = self
            .screen()
            .brightness_preview()
            .unwrap_or(self.model.thermostat.settings().brightness);
        CONTRAST_LEVELS[(level.clamp(1, BRIGHTNESS_LEVELS) - 1) as usize]
    }

    /// A time the user set, for the firmware to write to the clock chip.
    pub fn take_clock_update(&mut self) -> Option<DateTime> {
        self.model.pending_clock.take()
    }

    /// Whether the firmware should save right away (after a factory reset).
    pub fn take_save_request(&mut self) -> bool {
        core::mem::take(&mut self.model.save_now)
    }
}
