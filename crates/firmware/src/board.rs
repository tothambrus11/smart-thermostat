//! A [`Board`] built from pins: the thermostat's wiring, independent of
//! the microcontroller. The ESP8266 build and the emulator both use it and
//! differ only in the pin, timer and watchdog types they plug in.

use crate::inputs::{EncoderDelay, InputScanner};
use crate::Board;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use thermo_app::Input;
use thermo_drivers::bitbang::{BitBangI2c, Timing};
use thermo_drivers::encoder::Detents;

/// A free-running millisecond counter.
pub trait Monotonic {
    fn now_ms(&mut self) -> u64;
}

/// A hardware watchdog.
pub trait Watchdog {
    fn feed(&mut self);
}

/// No watchdog.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoWatchdog;

impl Watchdog for NoWatchdog {
    fn feed(&mut self) {}
}

/// The pins, as wired on the thermostat.
#[derive(Debug)]
pub struct Pins<SDA, SCL, A, B, S, M, R> {
    /// I2C data, open drain.
    pub sda: SDA,
    /// I2C clock, open drain.
    pub scl: SCL,
    /// Rotary encoder contacts, pulled up.
    pub encoder_a: A,
    pub encoder_b: B,
    /// The encoder's push button, active low.
    pub select: S,
    /// The MODE button, active low.
    pub mode: M,
    /// The relay driver input.
    pub relay: R,
}

/// The bit-banged bus with the encoder sampled during its delays.
pub type Bus<SDA, SCL, D, A, B> = BitBangI2c<SDA, SCL, EncoderDelay<D, A, B>>;

/// The thermostat board.
#[derive(Debug)]
pub struct PinBoard<SDA, SCL, D, A, B, S, M, R, C, W> {
    bus: Bus<SDA, SCL, D, A, B>,
    select: S,
    mode: M,
    relay: R,
    relay_active_high: bool,
    clock: C,
    watchdog: W,
}

impl<SDA, SCL, D, A, B, S, M, R, C, W> PinBoard<SDA, SCL, D, A, B, S, M, R, C, W>
where
    SDA: InputPin + OutputPin,
    SCL: InputPin + OutputPin,
    D: DelayNs,
    A: InputPin,
    B: InputPin,
    S: InputPin,
    M: InputPin,
    R: OutputPin,
    C: Monotonic,
    W: Watchdog,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pins: Pins<SDA, SCL, A, B, S, M, R>,
        delay: D,
        timing: Timing,
        detents: Detents,
        relay_active_high: bool,
        clock: C,
        watchdog: W,
    ) -> Self {
        let delay = EncoderDelay::new(
            delay,
            pins.encoder_a,
            pins.encoder_b,
            InputScanner::new(detents),
        );
        let mut board = PinBoard {
            bus: BitBangI2c::new(pins.sda, pins.scl, delay, timing),
            select: pins.select,
            mode: pins.mode,
            relay: pins.relay,
            relay_active_high,
            clock,
            watchdog,
        };
        // A slave left mid-transfer by a reset can hold SDA low.
        let _ = board.bus.recover();
        board.set_relay(false);
        board
    }

    pub fn clock_mut(&mut self) -> &mut C {
        &mut self.clock
    }
}

impl<SDA, SCL, D, A, B, S, M, R, C, W> Board for PinBoard<SDA, SCL, D, A, B, S, M, R, C, W>
where
    SDA: InputPin + OutputPin,
    SCL: InputPin + OutputPin,
    D: DelayNs,
    A: InputPin,
    B: InputPin,
    S: InputPin,
    M: InputPin,
    R: OutputPin,
    C: Monotonic,
    W: Watchdog,
{
    type Bus = Bus<SDA, SCL, D, A, B>;

    fn now_ms(&mut self) -> u64 {
        self.clock.now_ms()
    }

    fn bus(&mut self) -> &mut Self::Bus {
        &mut self.bus
    }

    fn poll_input(&mut self, now_ms: u64) -> Option<Input> {
        let select = self.select.is_low().unwrap_or(false);
        let mode = self.mode.is_low().unwrap_or(false);
        let delay = self.bus.delay_mut();
        delay.sample();
        delay.scanner.buttons(select, mode, now_ms);
        delay.scanner.pop()
    }

    fn set_relay(&mut self, on: bool) {
        let _ = if on == self.relay_active_high {
            self.relay.set_high()
        } else {
            self.relay.set_low()
        };
    }

    fn feed_watchdog(&mut self) {
        self.watchdog.feed();
    }
}
