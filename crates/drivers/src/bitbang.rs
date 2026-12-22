//! A software I2C master on two open-drain GPIO pins. The ESP8266 has no
//! I2C hardware, so this is how the board talks to its peripherals.
//!
//! Each pin must behave as open drain: `set_low` drives the line low,
//! `set_high` releases it (an external or internal pull-up raises it), and
//! `is_high` reads the actual line level. Clock stretching by slaves is
//! honoured up to a timeout; a slave holding SDA low is freed with the
//! standard nine-clock recovery (see [`BitBangI2c::recover`]).
//!
//! The delay is a parameter, so a board can do useful work in it (the
//! thermostat samples its rotary encoder there, so no steps are lost while a
//! frame is sent to the display).

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::i2c::{self, ErrorKind, ErrorType, NoAcknowledgeSource, Operation};

/// Errors of the bit-banged bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitBangError {
    NoAcknowledge(NoAcknowledgeSource),
    /// SDA was low when this master released it: another device is driving
    /// the bus (or it is stuck).
    ArbitrationLoss,
    /// SCL stayed low longer than the clock-stretching limit.
    Timeout,
    /// A pin operation failed.
    Pin,
}

impl i2c::Error for BitBangError {
    fn kind(&self) -> ErrorKind {
        match *self {
            BitBangError::NoAcknowledge(s) => ErrorKind::NoAcknowledge(s),
            BitBangError::ArbitrationLoss => ErrorKind::ArbitrationLoss,
            BitBangError::Timeout | BitBangError::Pin => ErrorKind::Bus,
        }
    }
}

type Result<T> = core::result::Result<T, BitBangError>;

/// Bus timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Half an SCL period in nanoseconds: the shortest time SCL is low or
    /// high (2500 ≈ 200 kHz before overhead).
    pub half_period_ns: u32,
    /// How long a slave may stretch the clock, in microseconds.
    pub stretch_timeout_us: u32,
}

impl Timing {
    /// Fast mode (up to 400 kHz parts): SCL low and high at least 2.5 µs
    /// each, above the 1.3 µs and 0.6 µs minimums.
    pub const FAST: Timing = Timing {
        half_period_ns: 2500,
        stretch_timeout_us: 2000,
    };
    /// Standard mode (100 kHz parts such as the DS1307): SCL low and high
    /// at least 5 µs each, above the 4.7 µs and 4.0 µs minimums.
    pub const STANDARD: Timing = Timing {
        half_period_ns: 5000,
        stretch_timeout_us: 2000,
    };
}

impl Default for Timing {
    fn default() -> Self {
        Timing::FAST
    }
}

/// The bit-banged I2C master.
#[derive(Debug)]
pub struct BitBangI2c<SDA, SCL, D> {
    sda: SDA,
    scl: SCL,
    delay: D,
    timing: Timing,
}

impl<SDA, SCL, D> BitBangI2c<SDA, SCL, D>
where
    SDA: InputPin + OutputPin,
    SCL: InputPin + OutputPin,
    D: DelayNs,
{
    /// Takes the pins (released) and the delay provider.
    pub fn new(sda: SDA, scl: SCL, delay: D, timing: Timing) -> Self {
        let mut bus = BitBangI2c {
            sda,
            scl,
            delay,
            timing,
        };
        let _ = bus.sda.set_high();
        let _ = bus.scl.set_high();
        bus
    }

    /// Gives the pins and delay back.
    pub fn release(self) -> (SDA, SCL, D) {
        (self.sda, self.scl, self.delay)
    }

    /// The delay provider, e.g. to reach state kept in it.
    pub fn delay_mut(&mut self) -> &mut D {
        &mut self.delay
    }

    fn half(&mut self) {
        self.delay.delay_ns(self.timing.half_period_ns);
    }

    fn sda_high(&mut self) -> Result<()> {
        self.sda.set_high().map_err(|_| BitBangError::Pin)
    }

    fn sda_low(&mut self) -> Result<()> {
        self.sda.set_low().map_err(|_| BitBangError::Pin)
    }

    fn sda_is_high(&mut self) -> Result<bool> {
        self.sda.is_high().map_err(|_| BitBangError::Pin)
    }

    fn scl_low(&mut self) -> Result<()> {
        self.scl.set_low().map_err(|_| BitBangError::Pin)
    }

    /// Releases SCL and waits until it is actually high (clock stretching).
    fn scl_high(&mut self) -> Result<()> {
        self.scl.set_high().map_err(|_| BitBangError::Pin)?;
        let mut waited_us = 0;
        while !self.scl.is_high().map_err(|_| BitBangError::Pin)? {
            if waited_us >= self.timing.stretch_timeout_us {
                return Err(BitBangError::Timeout);
            }
            self.delay.delay_us(1);
            waited_us += 1;
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        self.sda_high()?;
        // For a repeated START, SCL has just gone low: keep it low for the
        // minimum low time before raising it.
        self.half();
        self.scl_high()?;
        self.half();
        if !self.sda_is_high()? {
            return Err(BitBangError::ArbitrationLoss);
        }
        self.sda_low()?;
        self.half();
        self.scl_low()?;
        self.half();
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        self.sda_low()?;
        self.half();
        self.scl_high()?;
        self.half();
        self.sda_high()?;
        self.half();
        if !self.sda_is_high()? {
            return Err(BitBangError::ArbitrationLoss);
        }
        Ok(())
    }

    fn write_bit(&mut self, bit: bool) -> Result<()> {
        if bit {
            self.sda_high()?;
        } else {
            self.sda_low()?;
        }
        self.half();
        self.scl_high()?;
        self.half();
        if bit && !self.sda_is_high()? {
            return Err(BitBangError::ArbitrationLoss);
        }
        self.scl_low()
    }

    fn read_bit(&mut self) -> Result<bool> {
        self.sda_high()?;
        self.half();
        self.scl_high()?;
        self.half();
        let bit = self.sda_is_high()?;
        self.scl_low()?;
        Ok(bit)
    }

    /// Sends a byte; returns whether the slave acknowledged it.
    fn write_byte(&mut self, byte: u8) -> Result<bool> {
        for i in (0..8).rev() {
            self.write_bit(byte & (1 << i) != 0)?;
        }
        Ok(!self.read_bit()?)
    }

    fn read_byte(&mut self, ack: bool) -> Result<u8> {
        let mut byte = 0;
        for _ in 0..8 {
            byte = (byte << 1) | self.read_bit()? as u8;
        }
        self.write_bit(!ack)?;
        Ok(byte)
    }

    /// Frees a bus that a slave left mid-transfer (after a reset of this
    /// chip, say): clocks SCL until SDA is released (at most nine times),
    /// then sends START and STOP, which reset every slave's interface.
    ///
    /// SDA being high is not enough on its own: a slave sending a '1' also
    /// leaves it high, and would drive the next bit as soon as SCL falls.
    /// So the START and STOP are made while SCL stays high.
    pub fn recover(&mut self) -> Result<()> {
        self.sda_high()?;
        for _ in 0..9 {
            self.scl_high()?;
            self.half();
            if self.sda_is_high()? {
                self.sda_low()?;
                self.half();
                self.sda_high()?;
                self.half();
                return if self.sda_is_high()? {
                    Ok(())
                } else {
                    Err(BitBangError::ArbitrationLoss)
                };
            }
            self.scl_low()?;
            self.half();
        }
        self.scl_high()?;
        Err(BitBangError::ArbitrationLoss)
    }

    fn run(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<()> {
        let mut previous_was_read: Option<bool> = None;
        for index in 0..operations.len() {
            let next_is_read = operations
                .get(index + 1)
                .map(|o| matches!(o, Operation::Read(_)));
            let op = &mut operations[index];
            let is_read = matches!(op, Operation::Read(_));
            if previous_was_read != Some(is_read) {
                self.start()?;
                if !self.write_byte((address << 1) | is_read as u8)? {
                    return Err(BitBangError::NoAcknowledge(NoAcknowledgeSource::Address));
                }
            }
            // A read NACKs its last byte unless the next operation is a read
            // that continues it (adjacent reads are one transfer): the NACK
            // tells the slave to let go of SDA before the STOP or new START.
            match op {
                Operation::Write(bytes) => {
                    for &b in bytes.iter() {
                        if !self.write_byte(b)? {
                            return Err(BitBangError::NoAcknowledge(NoAcknowledgeSource::Data));
                        }
                    }
                }
                Operation::Read(buf) => {
                    let n = buf.len();
                    for (i, slot) in buf.iter_mut().enumerate() {
                        let last_of_run = i + 1 == n && next_is_read != Some(true);
                        *slot = self.read_byte(!last_of_run)?;
                    }
                }
            }
            previous_was_read = Some(is_read);
        }
        Ok(())
    }
}

impl<SDA, SCL, D> ErrorType for BitBangI2c<SDA, SCL, D> {
    type Error = BitBangError;
}

impl<SDA, SCL, D> i2c::I2c for BitBangI2c<SDA, SCL, D>
where
    SDA: InputPin + OutputPin,
    SCL: InputPin + OutputPin,
    D: DelayNs,
{
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<()> {
        let result = self.run(address, operations);
        let stopped = self.stop();
        match (result, stopped) {
            (Err(e), _) => {
                if e == BitBangError::ArbitrationLoss {
                    let _ = self.recover();
                }
                Err(e)
            }
            (Ok(()), Err(e)) => Err(e),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
}
