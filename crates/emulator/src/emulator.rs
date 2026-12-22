//! The emulated thermostat: the real firmware running on the emulated
//! board, with controls for tests and the interactive simulator.

use crate::devices::{Htu21dModel, RtcModel, Ssd1306Model};
use crate::flash::SimFlash;
use crate::hardware::{Hardware, PinId, Shared, SimDelay, SimPin, SimTimer, SimWatchdog};
use crate::room::RoomModel;
use crate::screen::{self, TextMatch};
use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;
use thermo_app::Button;
use thermo_core::DateTime;
use thermo_drivers::ds3231::Chip;
use thermo_drivers::encoder::Detents;
use thermo_firmware::{Config, Firmware, PinBoard, Pins};
use thermo_gfx::Frame;

/// The board as the firmware sees it.
pub type EmuBoard = PinBoard<
    SimPin,
    SimPin,
    SimDelay,
    SimPin,
    SimPin,
    SimPin,
    SimPin,
    SimPin,
    SimTimer,
    SimWatchdog,
>;
pub type EmuFirmware = Firmware<EmuBoard, SimFlash>;

const MS: u64 = 1_000_000;

/// How the emulated thermostat starts.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The clock chip's time at start, `None` for a clock that lost its time.
    pub start: Option<DateTime>,
    pub room: f64,
    pub outside: f64,
    pub rtc_chip: Chip,
    pub config: Config,
    /// Seeds the display's power-on noise.
    pub seed: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            start: DateTime::new(
                thermo_core::Date::new(2026, 12, 21).unwrap_or(thermo_core::Date::MIN),
                12,
                0,
                0,
            ),
            room: 20.0,
            outside: 5.0,
            rtc_chip: Chip::Ds3231,
            config: Config::default(),
            seed: 0x5eed,
        }
    }
}

/// The emulated thermostat.
#[derive(Debug)]
pub struct Emulator {
    hw: Shared,
    flash: SimFlash,
    options: Options,
    firmware: Option<EmuFirmware>,
    /// Simulated CPU time of one main-loop iteration besides bus traffic.
    pub poll_cost_ns: u64,
    /// How long one detent takes when turning the knob.
    pub detent_ns: u64,
    boots: u32,
    /// When knob turns queued by [`Emulator::queue_rotate`] end.
    rotation_busy_until_ns: u64,
    /// When each button was last pressed by [`Emulator::queue_down`]
    /// (Select, Mode).
    queued_press_ns: [u64; 2],
}

/// The shortest press [`Emulator::queue_up`] makes: a finger cannot press
/// a button for less, and a key tap on the web page sends both at once.
pub const MIN_PRESS_MS: u64 = 60;

fn button_index(button: Button) -> usize {
    match button {
        Button::Select => 0,
        Button::Mode => 1,
    }
}

impl Emulator {
    pub fn new(options: Options) -> Emulator {
        let hw = Hardware::new(
            Ssd1306Model::new(options.config.display_address, options.seed),
            Htu21dModel::new(options.room),
            RtcModel::new(options.rtc_chip, options.start, 0),
            RoomModel::new(options.room, options.outside),
        );
        let hw = Rc::new(RefCell::new(hw));
        let flash = SimFlash::new(2);
        flash.attach_clock(hw.clone());
        let mut emu = Emulator {
            hw,
            flash,
            options,
            firmware: None,
            poll_cost_ns: 500_000,
            detent_ns: 80 * MS,
            boots: 0,
            rotation_busy_until_ns: 0,
            queued_press_ns: [0; 2],
        };
        emu.boot();
        emu
    }

    fn boot(&mut self) {
        let hw = &self.hw;
        let pin = |id| SimPin::new(hw.clone(), id);
        let pins = Pins {
            sda: pin(PinId::Sda),
            scl: pin(PinId::Scl),
            encoder_a: pin(PinId::EncoderA),
            encoder_b: pin(PinId::EncoderB),
            select: pin(PinId::Select),
            mode: pin(PinId::Mode),
            relay: pin(PinId::Relay),
        };
        let board = PinBoard::new(
            pins,
            SimDelay::new(hw.clone()),
            self.options.config.rtc_chip.bus_timing(),
            Detents::OnePerCycle,
            true,
            SimTimer::new(hw.clone()),
            SimWatchdog::new(hw.clone()),
        );
        self.hw.borrow_mut().feed_watchdog();
        self.firmware = Some(Firmware::new(
            board,
            self.flash.clone(),
            self.options.config,
        ));
        self.boots += 1;
    }

    /// Cuts the power for `off_ms` and boots again. The clock keeps time on
    /// its battery and the flash keeps its contents; everything else
    /// starts over.
    pub fn power_cycle(&mut self, off_ms: u64) {
        self.power_off();
        self.hw.borrow_mut().advance(off_ms * MS);
        self.power_on();
    }

    /// Cuts the power: the firmware stops, the relay drops out and the
    /// display goes dark. Time still passes with [`Emulator::step`].
    pub fn power_off(&mut self) {
        self.firmware = None;
        self.hw.borrow_mut().power_off();
    }

    /// Restores the power after [`Emulator::power_off`]: the chips reset
    /// (the clock keeps time on its battery) and the firmware boots.
    pub fn power_on(&mut self) {
        if self.is_powered() {
            return;
        }
        {
            let mut hw = self.hw.borrow_mut();
            let now = hw.now_ns;
            let seed = self.options.seed.wrapping_add(self.boots);
            hw.display.power_cycle(seed);
            hw.sensor.power_cycle(now);
            hw.powered = true;
            hw.watchdog_fed_ns = now;
        }
        self.flash.restore_power();
        self.boot();
    }

    /// Resets the microcontroller (its reset button, or the watchdog) at
    /// this instant. The chips keep their power and their state, so one
    /// may be left mid-transfer.
    pub fn reset_mcu(&mut self) {
        self.firmware = None;
        self.hw.borrow_mut().mcu_reset();
        self.boot();
    }

    /// A probe on one of the board's pins, to drive or read it from a test
    /// as another device on the line would.
    pub fn probe(&self, id: PinId) -> SimPin {
        SimPin::new(self.hw.clone(), id)
    }

    /// A delay that advances the emulated time, for driving probes.
    pub fn probe_delay(&self) -> SimDelay {
        SimDelay::new(self.hw.clone())
    }

    pub fn is_powered(&self) -> bool {
        self.firmware.is_some()
    }

    pub fn boots(&self) -> u32 {
        self.boots
    }

    pub fn firmware(&self) -> &EmuFirmware {
        self.firmware.as_ref().expect("the board is powered")
    }

    pub fn firmware_mut(&mut self) -> &mut EmuFirmware {
        self.firmware.as_mut().expect("the board is powered")
    }

    pub fn hardware(&self) -> Ref<'_, Hardware> {
        self.hw.borrow()
    }

    pub fn hardware_mut(&mut self) -> RefMut<'_, Hardware> {
        self.hw.borrow_mut()
    }

    pub fn flash(&self) -> &SimFlash {
        &self.flash
    }

    pub fn now_ns(&self) -> u64 {
        self.hw.borrow().now_ns
    }

    pub fn now_ms(&self) -> u64 {
        self.now_ns() / MS
    }

    /// One main-loop iteration.
    pub fn step(&mut self) {
        if let Some(firmware) = self.firmware.as_mut() {
            firmware.poll();
        }
        self.hw.borrow_mut().advance(self.poll_cost_ns);
    }

    /// Runs the firmware for `ms` of simulated time.
    pub fn run_for(&mut self, ms: u64) {
        let end = self.now_ns() + ms * MS;
        while self.now_ns() < end {
            self.step();
        }
        let now = self.now_ns();
        self.hw.borrow_mut().panel.compact(now);
    }

    /// Runs until `done` holds or `timeout_ms` pass; returns whether it held.
    pub fn run_until(&mut self, timeout_ms: u64, mut done: impl FnMut(&Emulator) -> bool) -> bool {
        let end = self.now_ns() + timeout_ms * MS;
        while self.now_ns() < end {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    fn settle(&mut self, extra_ms: u64) {
        let idle = self.hw.borrow().panel.idle_after();
        let now = self.now_ns();
        self.run_for(idle.saturating_sub(now) / MS + extra_ms);
    }

    /// Presses and releases `button` (held for 120 ms), and lets the
    /// firmware react.
    pub fn click(&mut self, button: Button) {
        self.hold(button, 120);
    }

    /// Holds `button` for `ms`, then releases it.
    pub fn hold(&mut self, button: Button, ms: u64) {
        let start = self.now_ns() + MS;
        self.hw.borrow_mut().panel.press(button, start, ms * MS);
        self.settle(150);
    }

    /// Presses `button` and keeps it down.
    pub fn push_down(&mut self, button: Button) {
        let start = self.now_ns() + MS;
        self.hw.borrow_mut().panel.push_down(button, start);
    }

    pub fn release(&mut self, button: Button) {
        let start = self.now_ns() + MS;
        self.hw.borrow_mut().panel.release(button, start);
        self.settle(150);
    }

    /// Turns the knob by `detents` at a leisurely pace.
    pub fn rotate(&mut self, detents: i32) {
        let start = self.now_ns() + MS;
        let detent_ns = self.detent_ns;
        self.hw.borrow_mut().panel.rotate(detents, start, detent_ns);
        self.settle(150);
    }

    /// Spins the knob quickly (the firmware accelerates).
    pub fn spin(&mut self, detents: i32) {
        let start = self.now_ns() + MS;
        self.hw.borrow_mut().panel.rotate(detents, start, 12 * MS);
        self.settle(150);
    }

    /// Presses `button` without running the firmware (for interactive use).
    pub fn queue_down(&mut self, button: Button) {
        let start = self.now_ns() + MS;
        self.queued_press_ns[button_index(button)] = start;
        self.hw.borrow_mut().panel.push_down(button, start);
    }

    /// Releases `button` without running the firmware, at least
    /// `MIN_PRESS_MS` after [`Emulator::queue_down`] pressed it.
    pub fn queue_up(&mut self, button: Button) {
        let pressed = self.queued_press_ns[button_index(button)];
        let start = (self.now_ns() + MS).max(pressed + MIN_PRESS_MS * MS);
        self.hw.borrow_mut().panel.release(button, start);
    }

    /// Queues knob turns after any still in progress, `detent_ms` apart,
    /// without running the firmware.
    pub fn queue_rotate(&mut self, detents: i32, detent_ms: u64) {
        let start = (self.now_ns() + MS).max(self.rotation_busy_until_ns);
        let end = self
            .hw
            .borrow_mut()
            .panel
            .rotate(detents, start, detent_ms * MS);
        self.rotation_busy_until_ns = end;
    }

    /// What the display shows now.
    pub fn screen(&self) -> Frame {
        self.hw.borrow().display.visible()
    }

    /// Finds `text` on the display.
    pub fn find_text(&self, text: &str) -> Option<TextMatch> {
        screen::find(&self.screen(), text)
    }

    pub fn shows(&self, text: &str) -> bool {
        self.find_text(text).is_some()
    }

    /// Panics, with the screen, unless `text` is on the display.
    #[track_caller]
    pub fn expect_text(&self, text: &str) -> TextMatch {
        match self.find_text(text) {
            Some(m) => m,
            None => panic!(
                "{text:?} is not on the screen:\n{}",
                screen::ascii(&self.screen())
            ),
        }
    }

    /// Panics, with the screen, unless `text` is shown highlighted (the
    /// selected row).
    #[track_caller]
    pub fn expect_selected(&self, text: &str) {
        let m = self.expect_text(text);
        assert!(
            m.inverted,
            "{text:?} is not highlighted ({m:?}):\n{}",
            screen::ascii(&self.screen())
        );
    }

    pub fn relay(&self) -> bool {
        self.hw.borrow().relay
    }

    pub fn room(&self) -> f64 {
        self.hw.borrow().room.room
    }

    pub fn set_room(&mut self, celsius: f64) {
        let mut hw = self.hw.borrow_mut();
        hw.room.room = celsius;
        hw.room.radiator = celsius;
        hw.sensor.temperature = celsius;
    }

    pub fn set_outside(&mut self, celsius: f64) {
        self.hw.borrow_mut().room.outside = celsius;
    }

    /// The time on the clock chip.
    pub fn rtc_time(&self) -> Option<DateTime> {
        let hw = self.hw.borrow();
        hw.rtc.time(hw.now_ns)
    }
}
