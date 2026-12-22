//! Button and knob input, and the gestures built from it.

/// The two buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The rotary encoder's push button.
    Select,
    /// The separate push button (night mode on the home screen, back in menus).
    Mode,
}

impl Button {
    const fn index(self) -> usize {
        match self {
            Button::Select => 0,
            Button::Mode => 1,
        }
    }
}

/// Debounced input events from the hardware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The knob turned by this many detents (positive = clockwise).
    Rotate(i8),
    Pressed(Button),
    Released(Button),
}

/// A turn of the knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Detents, positive clockwise.
    pub steps: i32,
    /// Whether the knob is being spun quickly.
    pub fast: bool,
}

impl Turn {
    /// The steps, multiplied when spinning quickly: for values with a wide
    /// range. Lists and digits move one per detent.
    pub fn accelerated(self) -> i32 {
        if self.fast {
            self.steps * FAST_TURN_FACTOR
        } else {
            self.steps
        }
    }
}

/// What the screens react to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Turn(Turn),
    /// Pressed and released before the long-press time.
    Click(Button),
    /// Held for the long-press time (fires once, while still held).
    LongPress(Button),
}

/// How long a press must last to count as a long press.
pub const LONG_PRESS_MS: u64 = 800;
/// Detents closer together than this are a fast turn.
pub const FAST_TURN_MS: u64 = 40;
/// Multiplier for fast turns.
pub const FAST_TURN_FACTOR: i32 = 5;

/// Turns raw inputs into gestures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gestures {
    down_since: [Option<u64>; 2],
    long_fired: [bool; 2],
    last_turn_ms: Option<u64>,
}

impl Gestures {
    pub const fn new() -> Gestures {
        Gestures {
            down_since: [None; 2],
            long_fired: [false; 2],
            last_turn_ms: None,
        }
    }

    /// Converts one input event.
    pub fn input(&mut self, input: Input, now_ms: u64) -> Option<Gesture> {
        match input {
            Input::Rotate(0) => None,
            Input::Rotate(steps) => {
                let fast = self
                    .last_turn_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) < FAST_TURN_MS);
                self.last_turn_ms = Some(now_ms);
                let steps = steps as i32;
                Some(Gesture::Turn(Turn { steps, fast }))
            }
            Input::Pressed(b) => {
                self.down_since[b.index()] = Some(now_ms);
                self.long_fired[b.index()] = false;
                None
            }
            Input::Released(b) => {
                let was_down = self.down_since[b.index()].take().is_some();
                (was_down && !self.long_fired[b.index()]).then_some(Gesture::Click(b))
            }
        }
    }

    /// Fires long presses as time passes.
    pub fn tick(&mut self, now_ms: u64) -> Option<Gesture> {
        for b in [Button::Select, Button::Mode] {
            let i = b.index();
            if let Some(since) = self.down_since[i] {
                if !self.long_fired[i] && now_ms.saturating_sub(since) >= LONG_PRESS_MS {
                    self.long_fired[i] = true;
                    return Some(Gesture::LongPress(b));
                }
            }
        }
        None
    }

    /// How long `button` has been held, if it is down.
    pub fn held_ms(&self, button: Button, now_ms: u64) -> Option<u64> {
        self.down_since[button.index()].map(|t| now_ms.saturating_sub(t))
    }

    /// Forgets held buttons, so a press that woke the screen or opened a
    /// screen does not also count there.
    pub fn swallow_current_presses(&mut self) {
        self.long_fired = [true; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_and_long_press() {
        let mut g = Gestures::new();
        assert_eq!(g.input(Input::Pressed(Button::Select), 0), None);
        assert_eq!(
            g.input(Input::Released(Button::Select), 100),
            Some(Gesture::Click(Button::Select))
        );
        g.input(Input::Pressed(Button::Mode), 1000);
        assert_eq!(g.tick(1799), None);
        assert_eq!(g.tick(1800), Some(Gesture::LongPress(Button::Mode)));
        assert_eq!(g.tick(5000), None, "fires once");
        assert_eq!(g.held_ms(Button::Mode, 5000), Some(4000));
        assert_eq!(
            g.input(Input::Released(Button::Mode), 5000),
            None,
            "no click after a long press"
        );
        assert_eq!(g.held_ms(Button::Mode, 5000), None);
    }

    #[test]
    fn release_without_press_is_ignored() {
        let mut g = Gestures::new();
        assert_eq!(g.input(Input::Released(Button::Select), 10), None);
    }

    #[test]
    fn fast_turns_accelerate() {
        let mut g = Gestures::new();
        let turn = |g: Option<Gesture>| match g {
            Some(Gesture::Turn(t)) => (t.steps, t.accelerated()),
            other => panic!("{other:?}"),
        };
        assert_eq!(turn(g.input(Input::Rotate(1), 0)), (1, 1));
        assert_eq!(turn(g.input(Input::Rotate(1), 100)), (1, 1));
        assert_eq!(turn(g.input(Input::Rotate(1), 120)), (1, 5));
        assert_eq!(turn(g.input(Input::Rotate(-1), 130)), (-1, -5));
        assert_eq!(g.input(Input::Rotate(0), 140), None);
    }

    #[test]
    fn swallowed_presses_do_not_click() {
        let mut g = Gestures::new();
        g.input(Input::Pressed(Button::Select), 0);
        g.swallow_current_presses();
        assert_eq!(g.input(Input::Released(Button::Select), 50), None);
        assert_eq!(g.tick(5000), None);
    }
}
