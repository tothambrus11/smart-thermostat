//! The emulated board: simulated time, the I2C wires and chips, the panel,
//! the relay and the room, shared by the pins the firmware drives.

use crate::devices::{Htu21dModel, RtcModel, Ssd1306Model};
use crate::i2c::{I2cTarget, SlaveEngine};
use crate::panel::{Contact, Panel};
use crate::room::RoomModel;
use std::cell::RefCell;
use std::convert::Infallible;
use std::rc::Rc;

/// How often the room model is integrated.
const ROOM_STEP_NS: u64 = 100_000_000;
/// The ESP8266 hardware watchdog bites after about 1.6 s without a feed (the
/// firmware's loop must never take that long).
pub const WATCHDOG_NS: u64 = 1_600_000_000;

/// One relay switching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayEvent {
    pub at_ns: u64,
    pub on: bool,
}

#[derive(Debug)]
pub struct Hardware {
    pub now_ns: u64,
    // I2C lines: each side pulls low or releases (open drain, pulled up).
    master_sda_low: bool,
    master_scl_low: bool,
    /// When SCL last changed level.
    scl_since_ns: u64,
    /// The shortest time SCL stayed low, and high (bus timing check).
    pub min_scl_low_ns: u64,
    pub min_scl_high_ns: u64,
    /// A fault that holds SDA low (a crashed slave).
    pub sda_stuck_low: bool,
    pub engine: SlaveEngine,
    pub display: Ssd1306Model,
    pub sensor: Htu21dModel,
    pub rtc: RtcModel,
    pub panel: Panel,
    pub room: RoomModel,
    room_synced_ns: u64,
    pub relay: bool,
    pub relay_log: Vec<RelayEvent>,
    pub watchdog_fed_ns: u64,
    /// Longest gap between watchdog feeds.
    pub watchdog_max_gap_ns: u64,
    /// Whether the board is powered (pins do nothing when off).
    pub powered: bool,
}

impl Hardware {
    pub fn new(
        display: Ssd1306Model,
        sensor: Htu21dModel,
        rtc: RtcModel,
        room: RoomModel,
    ) -> Hardware {
        Hardware {
            now_ns: 0,
            master_sda_low: false,
            master_scl_low: false,
            scl_since_ns: 0,
            min_scl_low_ns: u64::MAX,
            min_scl_high_ns: u64::MAX,
            sda_stuck_low: false,
            engine: SlaveEngine::default(),
            display,
            sensor,
            rtc,
            panel: Panel::default(),
            room,
            room_synced_ns: 0,
            relay: false,
            relay_log: Vec::new(),
            watchdog_fed_ns: 0,
            watchdog_max_gap_ns: 0,
            powered: true,
        }
    }

    pub fn sda(&self) -> bool {
        !(self.master_sda_low || self.engine.sda_low || self.sda_stuck_low)
    }

    pub fn scl(&self) -> bool {
        !self.master_scl_low
    }

    /// Moves time forward, keeping the room and sensor in step.
    pub fn advance(&mut self, ns: u64) {
        self.now_ns += ns;
        while self.now_ns - self.room_synced_ns >= ROOM_STEP_NS {
            self.room_synced_ns += ROOM_STEP_NS;
            self.room.step(ROOM_STEP_NS as f64 / 1e9, self.relay);
        }
        self.sensor.temperature = self.room.room;
    }

    fn set_line(&mut self, sda_low: Option<bool>, scl_low: Option<bool>) {
        let before = (self.sda(), self.scl());
        if let Some(v) = sda_low {
            self.master_sda_low = v;
        }
        if let Some(v) = scl_low {
            self.master_scl_low = v;
        }
        let after = (self.sda(), self.scl());
        if before.1 != after.1 {
            let held = self.now_ns - self.scl_since_ns;
            if before.1 {
                self.min_scl_high_ns = self.min_scl_high_ns.min(held);
            } else {
                self.min_scl_low_ns = self.min_scl_low_ns.min(held);
            }
            self.scl_since_ns = self.now_ns;
        }
        if before != after {
            let now = self.now_ns;
            let Hardware {
                engine,
                display,
                sensor,
                rtc,
                ..
            } = self;
            let mut targets: [&mut dyn I2cTarget; 3] = [display, sensor, rtc];
            engine.edge(before, after, &mut targets, now);
        }
    }

    pub fn set_relay(&mut self, on: bool) {
        if on != self.relay {
            self.relay = on;
            self.relay_log.push(RelayEvent {
                at_ns: self.now_ns,
                on,
            });
        }
    }

    pub fn feed_watchdog(&mut self) {
        let gap = self.now_ns - self.watchdog_fed_ns;
        self.watchdog_max_gap_ns = self.watchdog_max_gap_ns.max(gap);
        self.watchdog_fed_ns = self.now_ns;
    }

    /// How long the firmware has gone without feeding the watchdog: the
    /// longest gap so far, or the one still running.
    pub fn watchdog_starved_ns(&self) -> u64 {
        let current = if self.powered {
            self.now_ns - self.watchdog_fed_ns
        } else {
            0
        };
        self.watchdog_max_gap_ns.max(current)
    }

    /// The microcontroller resets (reset button, watchdog) while the chips
    /// stay powered: its pins let go of the lines, wherever a transfer was.
    pub fn mcu_reset(&mut self) {
        let timing = (self.min_scl_low_ns, self.min_scl_high_ns);
        self.set_line(Some(false), Some(false));
        // Cutting a clock pulse short is the reset's doing, not a timing
        // fault of the firmware.
        (self.min_scl_low_ns, self.min_scl_high_ns) = timing;
        self.set_relay(false);
        self.watchdog_fed_ns = self.now_ns;
    }

    /// Board power lost: the master lets go of the lines, the slaves reset.
    pub fn power_off(&mut self) {
        self.powered = false;
        self.master_sda_low = false;
        self.master_scl_low = false;
        self.scl_since_ns = self.now_ns;
        self.engine.reset();
        // The display goes dark with its supply.
        self.display.power_cycle(0);
        self.set_relay(false);
    }
}

/// Shared handle to the board.
pub type Shared = Rc<RefCell<Hardware>>;

/// The board's GPIO pins that the firmware uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinId {
    Sda,
    Scl,
    EncoderA,
    EncoderB,
    Select,
    Mode,
    Relay,
}

/// A GPIO pin of the emulated board.
#[derive(Debug)]
pub struct SimPin {
    hw: Shared,
    id: PinId,
}

impl SimPin {
    pub fn new(hw: Shared, id: PinId) -> SimPin {
        SimPin { hw, id }
    }

    fn read(&self) -> bool {
        let hw = self.hw.borrow();
        let now = hw.now_ns;
        match self.id {
            PinId::Sda => hw.sda(),
            PinId::Scl => hw.scl(),
            PinId::EncoderA => hw.panel.level(Contact::EncoderA, now),
            PinId::EncoderB => hw.panel.level(Contact::EncoderB, now),
            PinId::Select => hw.panel.level(Contact::Select, now),
            PinId::Mode => hw.panel.level(Contact::Mode, now),
            PinId::Relay => hw.relay,
        }
    }

    fn write(&mut self, high: bool) {
        let mut hw = self.hw.borrow_mut();
        if !hw.powered {
            return;
        }
        match self.id {
            PinId::Sda => hw.set_line(Some(!high), None),
            PinId::Scl => hw.set_line(None, Some(!high)),
            PinId::Relay => hw.set_relay(high),
            // Input-only pins: writing does nothing, as with a pin
            // configured as input.
            _ => {}
        }
    }
}

impl embedded_hal::digital::ErrorType for SimPin {
    type Error = Infallible;
}

impl embedded_hal::digital::InputPin for SimPin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.read())
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.read())
    }
}

impl embedded_hal::digital::OutputPin for SimPin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.write(false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.write(true);
        Ok(())
    }
}

/// Busy-waiting: advances simulated time.
#[derive(Debug)]
pub struct SimDelay {
    hw: Shared,
    /// Extra time per call, for the cost of the call itself.
    pub overhead_ns: u32,
}

impl SimDelay {
    pub fn new(hw: Shared) -> SimDelay {
        SimDelay {
            hw,
            overhead_ns: 200,
        }
    }
}

impl embedded_hal::delay::DelayNs for SimDelay {
    fn delay_ns(&mut self, ns: u32) {
        self.hw
            .borrow_mut()
            .advance(ns as u64 + self.overhead_ns as u64);
    }
}

/// The free-running timer; like the chip's, it counts from boot.
#[derive(Debug)]
pub struct SimTimer {
    hw: Shared,
    boot_ns: u64,
}

impl SimTimer {
    pub fn new(hw: Shared) -> SimTimer {
        let boot_ns = hw.borrow().now_ns;
        SimTimer { hw, boot_ns }
    }
}

impl thermo_firmware::Monotonic for SimTimer {
    fn now_ms(&mut self) -> u64 {
        (self.hw.borrow().now_ns - self.boot_ns) / 1_000_000
    }
}

/// The watchdog: records the longest time between feeds.
#[derive(Debug)]
pub struct SimWatchdog {
    hw: Shared,
}

impl SimWatchdog {
    pub fn new(hw: Shared) -> SimWatchdog {
        SimWatchdog { hw }
    }
}

impl thermo_firmware::Watchdog for SimWatchdog {
    fn feed(&mut self) {
        self.hw.borrow_mut().feed_watchdog();
    }
}
