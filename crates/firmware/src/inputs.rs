//! Turning pin levels into input events.

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::InputPin;
use thermo_app::{Button, Input};
use thermo_drivers::button::{Debouncer, Edge};
use thermo_drivers::encoder::{Detents, QuadratureDecoder};

/// Events buffered between two [`InputScanner::pop`] calls.
pub const QUEUE_LEN: usize = 16;

/// Decodes the encoder and debounces the buttons, and queues the result.
///
/// The encoder can be sampled more often than the buttons (for example
/// during long bus transfers, see [`EncoderDelay`]), so it has its own entry
/// point that needs no time stamp.
#[derive(Clone, Copy, Debug)]
pub struct InputScanner {
    decoder: QuadratureDecoder,
    select: Debouncer,
    mode: Debouncer,
    /// Detents not yet queued.
    steps: i32,
    queue: [Input; QUEUE_LEN],
    head: usize,
    len: usize,
}

impl InputScanner {
    pub const fn new(detents: Detents) -> InputScanner {
        InputScanner {
            decoder: QuadratureDecoder::new(detents),
            select: Debouncer::new(),
            mode: Debouncer::new(),
            steps: 0,
            queue: [Input::Rotate(0); QUEUE_LEN],
            head: 0,
            len: 0,
        }
    }

    /// Feeds the encoder's A and B levels.
    pub fn encoder(&mut self, a: bool, b: bool) {
        self.steps += self.decoder.update(a, b) as i32;
    }

    /// Feeds the buttons (`true` = pressed).
    pub fn buttons(&mut self, select: bool, mode: bool, now_ms: u64) {
        for (button, pressed) in [(Button::Select, select), (Button::Mode, mode)] {
            let debouncer = match button {
                Button::Select => &mut self.select,
                Button::Mode => &mut self.mode,
            };
            if let Some(edge) = debouncer.update(pressed, now_ms) {
                // Keep turns and presses in order.
                self.flush_steps();
                self.push(match edge {
                    Edge::Pressed => Input::Pressed(button),
                    Edge::Released => Input::Released(button),
                });
            }
        }
    }

    fn flush_steps(&mut self) {
        while self.steps != 0 {
            let chunk = self.steps.clamp(i8::MIN as i32, i8::MAX as i32);
            self.steps -= chunk;
            self.push(Input::Rotate(chunk as i8));
        }
    }

    fn push(&mut self, input: Input) {
        if self.len == QUEUE_LEN {
            // Full: drop the oldest event rather than the newest.
            self.head = (self.head + 1) % QUEUE_LEN;
            self.len -= 1;
        }
        self.queue[(self.head + self.len) % QUEUE_LEN] = input;
        self.len += 1;
    }

    /// The next event, oldest first.
    pub fn pop(&mut self) -> Option<Input> {
        if self.len == 0 {
            self.flush_steps();
        }
        if self.len == 0 {
            return None;
        }
        let input = self.queue[self.head];
        self.head = (self.head + 1) % QUEUE_LEN;
        self.len -= 1;
        Some(input)
    }
}

/// The four input pins. Buttons are active low (closed to ground, with
/// pull-ups), as on the thermostat's board.
#[derive(Debug)]
pub struct InputPins<A, B, S, M> {
    pub encoder_a: A,
    pub encoder_b: B,
    pub select: S,
    pub mode: M,
}

impl<A: InputPin, B: InputPin, S: InputPin, M: InputPin> InputPins<A, B, S, M> {
    /// Samples the encoder only.
    pub fn scan_encoder(&mut self, scanner: &mut InputScanner) {
        // A pin that cannot be read keeps its last level: report it high.
        let a = self.encoder_a.is_high().unwrap_or(true);
        let b = self.encoder_b.is_high().unwrap_or(true);
        scanner.encoder(a, b);
    }

    /// Samples every pin.
    pub fn scan(&mut self, scanner: &mut InputScanner, now_ms: u64) {
        self.scan_encoder(scanner);
        let select = self.select.is_low().unwrap_or(false);
        let mode = self.mode.is_low().unwrap_or(false);
        scanner.buttons(select, mode, now_ms);
    }
}

/// A delay that samples the encoder while it waits, so no detent is lost
/// while the CPU is busy bit-banging a display update. Use it as the delay
/// of the bit-banged I2C bus.
#[derive(Debug)]
pub struct EncoderDelay<D, A, B> {
    pub delay: D,
    pub encoder_a: A,
    pub encoder_b: B,
    pub scanner: InputScanner,
}

impl<D: DelayNs, A: InputPin, B: InputPin> EncoderDelay<D, A, B> {
    pub fn new(delay: D, encoder_a: A, encoder_b: B, scanner: InputScanner) -> Self {
        EncoderDelay {
            delay,
            encoder_a,
            encoder_b,
            scanner,
        }
    }

    /// Samples the encoder now.
    pub fn sample(&mut self) {
        let a = self.encoder_a.is_high().unwrap_or(true);
        let b = self.encoder_b.is_high().unwrap_or(true);
        self.scanner.encoder(a, b);
    }
}

impl<D: DelayNs, A: InputPin, B: InputPin> DelayNs for EncoderDelay<D, A, B> {
    fn delay_ns(&mut self, ns: u32) {
        self.sample();
        self.delay.delay_ns(ns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Levels for one detent clockwise (11 → 01 → 00 → 10 → 11).
    const CW: [(bool, bool); 4] = [(false, true), (false, false), (true, false), (true, true)];

    #[test]
    fn turns_are_merged_and_ordered_with_presses() {
        let mut s = InputScanner::new(Detents::OnePerCycle);
        s.encoder(true, true);
        for _ in 0..2 {
            for (a, b) in CW {
                s.encoder(a, b);
            }
        }
        s.buttons(true, false, 0);
        s.buttons(true, false, 25);
        for (a, b) in CW
            .iter()
            .rev()
            .skip(1)
            .chain(core::iter::once(&(true, true)))
        {
            s.encoder(*a, *b);
        }
        assert_eq!(s.pop(), Some(Input::Rotate(2)));
        assert_eq!(s.pop(), Some(Input::Pressed(Button::Select)));
        assert_eq!(s.pop(), Some(Input::Rotate(-1)));
        assert_eq!(s.pop(), None);
    }

    #[test]
    fn a_full_queue_drops_the_oldest() {
        let mut s = InputScanner::new(Detents::OnePerCycle);
        let mut now = 0;
        for _ in 0..QUEUE_LEN {
            s.buttons(true, false, now);
            now += 30;
            s.buttons(true, false, now);
            s.buttons(false, false, now);
            now += 30;
            s.buttons(false, false, now);
        }
        let mut n = 0;
        while s.pop().is_some() {
            n += 1;
        }
        assert_eq!(n, QUEUE_LEN);
    }

    #[test]
    fn huge_turns_are_split() {
        let mut s = InputScanner::new(Detents::OnePerCycle);
        s.encoder(true, true);
        for _ in 0..200 {
            for (a, b) in CW {
                s.encoder(a, b);
            }
        }
        assert_eq!(s.pop(), Some(Input::Rotate(127)));
        assert_eq!(s.pop(), Some(Input::Rotate(73)));
    }
}
