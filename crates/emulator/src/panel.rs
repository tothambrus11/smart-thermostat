//! The front panel: the MODE button and the rotary encoder with its push
//! button, as contact levels over time, including contact bounce.
//!
//! Gestures are scheduled as level changes at future instants; the pins
//! read whatever level is in effect at the current simulated time.

use thermo_app::Button;

/// Contact bounce on each transition lasts up to this long.
pub const BOUNCE_NS: u64 = 1_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    EncoderA,
    EncoderB,
    Select,
    Mode,
}

impl Contact {
    fn index(self) -> usize {
        match self {
            Contact::EncoderA => 0,
            Contact::EncoderB => 1,
            Contact::Select => 2,
            Contact::Mode => 3,
        }
    }

    pub fn for_button(button: Button) -> Contact {
        match button {
            Button::Select => Contact::Select,
            Button::Mode => Contact::Mode,
        }
    }
}

/// Level changes of one contact (`true` = open/high), sorted by time.
#[derive(Clone, Debug, Default)]
struct Track {
    events: Vec<(u64, bool)>,
}

impl Track {
    fn level_at(&self, now: u64) -> bool {
        // Contacts rest open (pulled up).
        let idx = self.events.partition_point(|&(t, _)| t <= now);
        if idx == 0 {
            true
        } else {
            self.events[idx - 1].1
        }
    }

    /// The level after every scheduled change.
    fn final_level(&self) -> bool {
        self.events.last().is_none_or(|&(_, l)| l)
    }

    fn push(&mut self, t: u64, level: bool) {
        let idx = self.events.partition_point(|&(et, _)| et <= t);
        self.events.insert(idx, (t, level));
    }

    fn forget_before(&mut self, now: u64) {
        let idx = self.events.partition_point(|&(t, _)| t <= now);
        if idx > 1 {
            self.events.drain(..idx - 1);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Panel {
    tracks: [Track; 4],
    rng: u32,
    /// Whether transitions bounce.
    pub bounce: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            tracks: Default::default(),
            rng: 0x1234_5678,
            bounce: true,
        }
    }
}

impl Panel {
    fn random(&mut self, below: u64) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as u64 % below.max(1)
    }

    pub fn level(&self, contact: Contact, now: u64) -> bool {
        self.tracks[contact.index()].level_at(now)
    }

    /// Schedules `contact` to settle at `level` at time `t`, with bounce
    /// before it settles.
    fn transition(&mut self, contact: Contact, t: u64, level: bool) {
        if self.bounce {
            let flips = self.random(4) as usize * 2;
            let mut at = t;
            for i in 0..flips {
                let l = if i % 2 == 0 { level } else { !level };
                self.tracks[contact.index()].push(at, l);
                // At most six flips of at most BOUNCE_NS / 6 each.
                at += 50_000 + self.random(BOUNCE_NS / 6 - 50_000);
            }
            self.tracks[contact.index()].push(at.max(t), level);
        } else {
            self.tracks[contact.index()].push(t, level);
        }
    }

    /// Presses `button` at `t` and releases it `hold_ns` later.
    pub fn press(&mut self, button: Button, t: u64, hold_ns: u64) {
        let c = Contact::for_button(button);
        self.transition(c, t, false);
        self.transition(c, t + hold_ns, true);
    }

    /// Holds `button` down from `t` until [`Panel::release`].
    pub fn push_down(&mut self, button: Button, t: u64) {
        self.transition(Contact::for_button(button), t, false);
    }

    pub fn release(&mut self, button: Button, t: u64) {
        self.transition(Contact::for_button(button), t, true);
    }

    /// Turns the knob by `detents` (positive = clockwise) starting at `t`,
    /// one detent per `detent_ns`. Returns when the last detent settles.
    pub fn rotate(&mut self, detents: i32, t: u64, detent_ns: u64) -> u64 {
        // Clockwise: 11 -> 01 -> 00 -> 10 -> 11 (A leads).
        let forward = [(false, true), (false, false), (true, false), (true, true)];
        let quarter = detent_ns / 4;
        let mut at = t;
        for _ in 0..detents.unsigned_abs() {
            let steps: [(bool, bool); 4] = if detents > 0 {
                forward
            } else {
                [(true, false), (false, false), (false, true), (true, true)]
            };
            let mut prev = (true, true);
            for (a, b) in steps {
                if a != prev.0 {
                    self.transition(Contact::EncoderA, at, a);
                }
                if b != prev.1 {
                    self.transition(Contact::EncoderB, at, b);
                }
                prev = (a, b);
                at += quarter;
            }
        }
        at
    }

    /// When every scheduled change has happened and settled.
    pub fn idle_after(&self) -> u64 {
        self.tracks
            .iter()
            .filter_map(|t| t.events.last().map(|&(t, _)| t))
            .max()
            .unwrap_or(0)
            + BOUNCE_NS
    }

    /// Whether every contact is (scheduled to end up) open.
    pub fn all_released(&self) -> bool {
        self.tracks.iter().all(Track::final_level)
    }

    /// Drops history that can no longer be read.
    pub fn compact(&mut self, now: u64) {
        for t in &mut self.tracks {
            t.forget_before(now);
        }
    }
}
