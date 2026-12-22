//! Quadrature decoding for mechanical rotary encoders (KY-040 and similar).
//!
//! The decoder follows the Gray-code sequence of the two contacts and counts
//! valid transitions; bounce adds and removes counts that cancel out. A detent
//! is reported when the contacts come back to a rest position having moved
//! at least half a cycle, so a single missed transition does not lose a
//! step, and impossible jumps (both contacts changing at once) are ignored.
//!
//! Turning so that contact A falls while B is high counts as +1.

/// How many rest positions an encoder has per quadrature cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Detents {
    /// One detent per cycle, resting with both contacts open (high), as the
    /// KY-040.
    #[default]
    OnePerCycle,
    /// Two detents per cycle, resting at both-open and both-closed.
    TwoPerCycle,
}

/// Contact state as a 2-bit number: A is bit 1, B is bit 0.
fn code(a: bool, b: bool) -> u8 {
    ((a as u8) << 1) | b as u8
}

/// Direction of a transition from `prev` to `next`: +1, −1, or 0 for no
/// change or an invalid jump.
fn direction(prev: u8, next: u8) -> i8 {
    // Forward sequence: 11 -> 01 -> 00 -> 10 -> 11.
    match (prev, next) {
        (0b11, 0b01) | (0b01, 0b00) | (0b00, 0b10) | (0b10, 0b11) => 1,
        (0b01, 0b11) | (0b00, 0b01) | (0b10, 0b00) | (0b11, 0b10) => -1,
        _ => 0,
    }
}

/// The decoder state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuadratureDecoder {
    detents: Detents,
    last: u8,
    /// Net valid transitions since the last rest position.
    travel: i8,
}

impl QuadratureDecoder {
    /// A decoder that assumes the contacts start at rest (both open).
    pub const fn new(detents: Detents) -> QuadratureDecoder {
        QuadratureDecoder {
            detents,
            last: 0b11,
            travel: 0,
        }
    }

    fn is_rest(&self, c: u8) -> bool {
        match self.detents {
            Detents::OnePerCycle => c == 0b11,
            Detents::TwoPerCycle => c == 0b11 || c == 0b00,
        }
    }

    /// Feeds one sample of the contacts (`true` = high/open). Returns the
    /// detents completed by this sample: +1, −1 or 0.
    pub fn update(&mut self, a: bool, b: bool) -> i8 {
        let c = code(a, b);
        if c == self.last {
            return 0;
        }
        self.travel = self.travel.saturating_add(direction(self.last, c));
        self.last = c;
        if !self.is_rest(c) {
            return 0;
        }
        let half_cycle = match self.detents {
            Detents::OnePerCycle => 2,
            Detents::TwoPerCycle => 1,
        };
        let step = if self.travel >= half_cycle {
            1
        } else if self.travel <= -half_cycle {
            -1
        } else {
            0
        };
        self.travel = 0;
        step
    }
}

impl Default for QuadratureDecoder {
    fn default() -> Self {
        QuadratureDecoder::new(Detents::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORWARD: [(bool, bool); 4] = [(false, true), (false, false), (true, false), (true, true)];

    fn feed(d: &mut QuadratureDecoder, seq: &[(bool, bool)]) -> i32 {
        seq.iter().map(|&(a, b)| d.update(a, b) as i32).sum()
    }

    fn backward() -> [(bool, bool); 4] {
        [(true, false), (false, false), (false, true), (true, true)]
    }

    #[test]
    fn one_detent_each_way() {
        let mut d = QuadratureDecoder::default();
        assert_eq!(feed(&mut d, &FORWARD), 1);
        assert_eq!(feed(&mut d, &backward()), -1);
    }

    #[test]
    fn many_detents() {
        let mut d = QuadratureDecoder::default();
        let mut total = 0;
        for _ in 0..25 {
            total += feed(&mut d, &FORWARD);
        }
        assert_eq!(total, 25);
    }

    #[test]
    fn contact_bounce_cancels_out() {
        let mut d = QuadratureDecoder::default();
        let bouncy = [
            (false, true),
            (true, true), // A bounces back
            (false, true),
            (false, false),
            (false, true), // B bounces
            (false, false),
            (true, false),
            (true, true),
        ];
        assert_eq!(feed(&mut d, &bouncy), 1);
    }

    #[test]
    fn going_halfway_and_back_is_nothing() {
        let mut d = QuadratureDecoder::default();
        let seq = [(false, true), (false, false), (false, true), (true, true)];
        assert_eq!(feed(&mut d, &seq), 0);
    }

    #[test]
    fn one_missed_transition_still_counts() {
        let mut d = QuadratureDecoder::default();
        // The 00 sample was missed: 01 -> 10 is an invalid jump.
        let seq = [(false, true), (true, false), (true, true)];
        assert_eq!(feed(&mut d, &seq), 1);
    }

    #[test]
    fn repeated_samples_change_nothing() {
        let mut d = QuadratureDecoder::default();
        for _ in 0..10 {
            assert_eq!(d.update(true, true), 0);
        }
    }

    #[test]
    fn two_detents_per_cycle() {
        let mut d = QuadratureDecoder::new(Detents::TwoPerCycle);
        assert_eq!(feed(&mut d, &FORWARD), 2);
        assert_eq!(feed(&mut d, &backward()), -2);
    }
}
