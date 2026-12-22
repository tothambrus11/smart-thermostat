//! A bit-level I2C bus: open-drain lines and a slave-side protocol engine
//! that turns line edges into byte-level calls on the attached targets.
//!
//! The firmware's bit-banged master drives these lines through
//! [`crate::hardware::SimPin`]s, so the emulator checks the master's protocol
//! (START, STOP, acknowledges, repeated starts) as a real bus would.

/// A device on the bus, at byte level.
pub trait I2cTarget {
    /// Whether the device answers at `address` (7-bit).
    fn responds_to(&self, address: u8) -> bool;
    /// Addressed after a START; returns whether it acknowledges.
    fn start(&mut self, read: bool, now_ns: u64) -> bool;
    /// A byte written by the master; returns whether it acknowledges.
    fn write(&mut self, byte: u8, now_ns: u64) -> bool;
    /// The next byte for the master to read.
    fn read(&mut self, now_ns: u64) -> u8;
    /// STOP, or a repeated START addressed to another device.
    fn stop(&mut self, now_ns: u64);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Not addressed: waiting for START.
    Idle,
    /// Receiving the address byte or a data byte.
    Receive { address: bool, bits: u8, byte: u8 },
    /// Driving (or not) the acknowledge bit; `read` says what follows.
    AckOut { read: bool },
    /// Sending a byte; `bits` have been clocked out.
    Transmit { bits: u8, byte: u8 },
    /// Waiting for the master's acknowledge of a sent byte.
    AckIn,
}

/// Protocol violations seen on the bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusViolation {
    /// START or STOP while a slave was in the middle of sending a byte.
    InterruptedTransmit,
    /// START or STOP while a slave was acknowledging (holding SDA low).
    InterruptedAcknowledge,
}

/// The slave side of the bus.
#[derive(Clone, Debug)]
pub struct SlaveEngine {
    phase: Phase,
    /// Which target is addressed.
    selected: Option<usize>,
    /// Whether a target is pulling SDA low.
    pub sda_low: bool,
    /// Whether the master acknowledged the last byte it read.
    master_ack: bool,
    pub violations: Vec<BusViolation>,
    pub starts: u64,
    pub stops: u64,
}

impl Default for SlaveEngine {
    fn default() -> Self {
        SlaveEngine {
            phase: Phase::Idle,
            selected: None,
            sda_low: false,
            master_ack: false,
            violations: Vec::new(),
            starts: 0,
            stops: 0,
        }
    }
}

impl SlaveEngine {
    /// Resets the slave state (power cycle).
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.selected = None;
        self.sda_low = false;
    }

    fn deselect(&mut self, targets: &mut [&mut dyn I2cTarget], now: u64) {
        if let Some(i) = self.selected.take() {
            targets[i].stop(now);
        }
    }

    /// Reacts to a change of the bus lines (levels after wired-AND).
    pub fn edge(
        &mut self,
        before: (bool, bool),
        after: (bool, bool),
        targets: &mut [&mut dyn I2cTarget],
        now: u64,
    ) {
        let (sda0, scl0) = before;
        let (sda1, scl1) = after;
        if scl0 && scl1 && sda0 != sda1 {
            match self.phase {
                Phase::Transmit { bits: 1..=7, .. } => {
                    self.violations.push(BusViolation::InterruptedTransmit)
                }
                Phase::AckOut { .. } => self.violations.push(BusViolation::InterruptedAcknowledge),
                _ => {}
            }
            if !sda1 {
                // START (or repeated START).
                self.deselect(targets, now);
                self.starts += 1;
                self.sda_low = false;
                self.phase = Phase::Receive {
                    address: true,
                    bits: 0,
                    byte: 0,
                };
            } else {
                // STOP.
                self.deselect(targets, now);
                self.stops += 1;
                self.sda_low = false;
                self.phase = Phase::Idle;
            }
            return;
        }
        if !scl0 && scl1 {
            self.clock_rise(sda1);
        } else if scl0 && !scl1 {
            self.clock_fall(targets, now);
        }
    }

    fn clock_rise(&mut self, sda: bool) {
        match &mut self.phase {
            Phase::Receive { bits, byte, .. } if *bits < 8 => {
                *byte = (*byte << 1) | sda as u8;
                *bits += 1;
            }
            Phase::Transmit { bits, .. } => *bits += 1,
            Phase::AckIn => self.master_ack = !sda,
            _ => {}
        }
    }

    fn clock_fall(&mut self, targets: &mut [&mut dyn I2cTarget], now: u64) {
        match self.phase {
            Phase::Receive {
                address,
                bits: 8,
                byte,
            } => {
                if address {
                    let addr = byte >> 1;
                    let read = byte & 1 != 0;
                    self.selected = targets.iter().position(|t| t.responds_to(addr));
                    let ack = match self.selected {
                        Some(i) => targets[i].start(read, now),
                        None => false,
                    };
                    if ack {
                        self.sda_low = true;
                        self.phase = Phase::AckOut { read };
                    } else {
                        self.selected = None;
                        self.phase = Phase::Idle;
                    }
                } else {
                    let ack = match self.selected {
                        Some(i) => targets[i].write(byte, now),
                        None => false,
                    };
                    self.sda_low = ack;
                    self.phase = Phase::AckOut { read: false };
                }
            }
            Phase::AckOut { read } => {
                self.sda_low = false;
                if read {
                    self.begin_byte(targets, now);
                } else {
                    self.phase = Phase::Receive {
                        address: false,
                        bits: 0,
                        byte: 0,
                    };
                }
            }
            Phase::Transmit { bits, byte } => {
                if bits >= 8 {
                    self.sda_low = false;
                    self.phase = Phase::AckIn;
                } else {
                    self.sda_low = byte & (0x80 >> bits) == 0;
                }
            }
            Phase::AckIn => {
                if self.master_ack {
                    self.begin_byte(targets, now);
                } else {
                    // NACK: the master ends the transfer; wait for STOP.
                    self.sda_low = false;
                    self.phase = Phase::Idle;
                }
            }
            Phase::Idle | Phase::Receive { .. } => {}
        }
    }

    fn begin_byte(&mut self, targets: &mut [&mut dyn I2cTarget], now: u64) {
        let byte = match self.selected {
            Some(i) => targets[i].read(now),
            None => 0xff,
        };
        self.sda_low = byte & 0x80 == 0;
        self.phase = Phase::Transmit { bits: 0, byte };
    }
}
