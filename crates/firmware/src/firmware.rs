//! The main loop.

use embedded_hal::i2c::I2c;
use thermo_app::{App, ClockHealth, Environment, HardwareStatus, Input, SensorHealth};
use thermo_core::store::{Flash, Store};
use thermo_core::{CycleLimits, DateTime, Temperature, Thermostat};
use thermo_drivers::ds3231::{Chip, Rtc, RtcError};
use thermo_drivers::htu21d::{Htu21d, Poll};
use thermo_drivers::ssd1306::{Orientation, Ssd1306, DEFAULT_ADDRESS};
use thermo_gfx::Frame;

/// What a target provides to the firmware.
pub trait Board {
    /// The I2C bus shared by the display, the sensor and the clock.
    type Bus: I2c;

    /// Milliseconds since start-up; must never go backwards.
    fn now_ms(&mut self) -> u64;

    fn bus(&mut self) -> &mut Self::Bus;

    /// The next debounced input event, if any. Called with the current time
    /// so the board can sample its pins first.
    fn poll_input(&mut self, now_ms: u64) -> Option<Input>;

    /// Switches the heating relay.
    fn set_relay(&mut self, on: bool);

    /// Called once per loop iteration.
    fn feed_watchdog(&mut self) {}
}

/// How often things happen. The defaults suit the real hardware; tests may
/// shorten them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Clock chip reads.
    pub rtc_period_ms: u64,
    /// Temperature measurements.
    pub sensor_period_ms: u64,
    /// Without a good reading for this long, the sensor counts as failed
    /// and the heating turns off.
    pub sensor_stale_ms: u64,
    /// Display refreshes.
    pub frame_period_ms: u64,
    /// A change is saved once nothing else has changed for this long...
    pub save_delay_ms: u64,
    /// ...or at the latest this long after the first unsaved change.
    pub save_max_delay_ms: u64,
    /// Saving stalls the firmware (erasing takes 45-400 ms), during which
    /// the knob is not watched: it waits until the controls have been
    /// still this long. Once `save_max_delay_ms` has passed twice over, it
    /// goes ahead regardless.
    pub save_quiet_ms: u64,
    /// Wait after a failed save, or a failed display or sensor reset.
    pub retry_ms: u64,
    /// The display's configuration and whole image are sent again this
    /// often, in case the controller was reset by a supply glitch.
    pub display_refresh_ms: u64,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            rtc_period_ms: 1000,
            sensor_period_ms: 2000,
            sensor_stale_ms: 30_000,
            frame_period_ms: 50,
            save_delay_ms: 5000,
            save_max_delay_ms: 30_000,
            save_quiet_ms: 1000,
            retry_ms: 5000,
            display_refresh_ms: 10_000,
        }
    }
}

/// Clock failures in a row before the clock counts as faulty.
const RTC_FAILURE_LIMIT: u32 = 3;
/// Readings outside this range are treated as sensor errors.
const PLAUSIBLE_MIN: Temperature = Temperature::from_deci(-300);
const PLAUSIBLE_MAX: Temperature = Temperature::from_deci(800);

/// Installation settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub limits: CycleLimits,
    pub rtc_chip: Chip,
    pub display_address: u8,
    pub orientation: Orientation,
    pub timing: Timing,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            limits: CycleLimits::default(),
            rtc_chip: Chip::Ds3231,
            display_address: DEFAULT_ADDRESS,
            orientation: Orientation::Normal,
            timing: Timing::default(),
        }
    }
}

#[derive(Debug)]
struct ClockState {
    rtc: Rtc,
    /// The last good reading and when it was taken.
    last_good: Option<(DateTime, u64)>,
    failures: u32,
    health: ClockHealth,
    next_read_ms: u64,
    /// The user set a time that the chip has not stored yet. While set,
    /// the chip is written, not read: what it holds is stale or half
    /// written.
    write_pending: bool,
}

impl ClockState {
    /// The current time, extrapolated from the last good reading.
    fn now(&self, now_ms: u64) -> Option<DateTime> {
        self.last_good
            .map(|(t, at)| t.add_seconds((now_ms.saturating_sub(at) / 1000) as i64))
    }
}

#[derive(Debug)]
struct SensorState {
    driver: Htu21d,
    /// The last good reading and when it was taken.
    last: Option<(Temperature, u64)>,
    errors: u32,
    next_start_ms: u64,
}

#[derive(Debug)]
struct DisplayState {
    driver: Ssd1306,
    ready: bool,
    retry_at_ms: u64,
    next_frame_ms: u64,
    next_refresh_ms: u64,
    contrast: Option<u8>,
}

#[derive(Debug)]
struct SaveState {
    /// First unsaved change, and the latest one.
    dirty: Option<(u64, u64)>,
    seen_revision: u32,
    retry_at_ms: u64,
    ok: bool,
    saves: u32,
    /// When the controls were last used.
    last_input_ms: u64,
}

/// The firmware: application, drivers and schedules.
#[derive(Debug)]
pub struct Firmware<B: Board, F: Flash> {
    board: B,
    store: Store<F>,
    app: App,
    config: Config,
    clock: ClockState,
    sensor: SensorState,
    display: DisplayState,
    save: SaveState,
    frame: Frame,
    relay: bool,
}

impl<B: Board, F: Flash> Firmware<B, F> {
    /// Starts up: turns the relay off, loads the saved state and
    /// initialises the peripherals. Peripherals that fail are retried later.
    pub fn new(mut board: B, flash: F, config: Config) -> Self {
        board.set_relay(false);
        let mut store = Store::new(flash);
        let state = store.load().unwrap_or_default();
        let app = App::new(Thermostat::new(state, config.limits));
        let revision = app.model().thermostat.revision();
        let now = board.now_ms();
        let mut fw = Firmware {
            board,
            store,
            app,
            config,
            clock: ClockState {
                rtc: Rtc::new(config.rtc_chip),
                last_good: None,
                failures: 0,
                health: ClockHealth::Ok,
                next_read_ms: now,
                write_pending: false,
            },
            sensor: SensorState {
                driver: Htu21d::new(),
                last: None,
                errors: 0,
                next_start_ms: now + 20,
            },
            display: DisplayState {
                driver: Ssd1306::new(config.display_address, config.orientation),
                ready: false,
                retry_at_ms: now,
                next_frame_ms: now,
                next_refresh_ms: now,
                contrast: None,
            },
            save: SaveState {
                dirty: None,
                seen_revision: revision,
                retry_at_ms: 0,
                ok: true,
                saves: 0,
                last_input_ms: 0,
            },
            frame: Frame::new(),
            relay: false,
        };
        let _ = fw.clock.rtc.init(fw.board.bus());
        // The sensor needs 15 ms after a reset; the first measurement starts
        // later than that.
        let _ = fw.sensor.driver.reset(fw.board.bus());
        fw.init_display(now);
        fw
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn board(&self) -> &B {
        &self.board
    }

    pub fn board_mut(&mut self) -> &mut B {
        &mut self.board
    }

    pub fn store(&self) -> &Store<F> {
        &self.store
    }

    /// The last frame drawn.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn relay(&self) -> bool {
        self.relay
    }

    /// One iteration of the main loop. Never blocks for long; call it
    /// continuously.
    pub fn poll(&mut self) {
        self.board.feed_watchdog();
        let now = self.board.now_ms();

        while let Some(input) = self.board.poll_input(now) {
            self.app.input(input, now);
            self.save.last_input_ms = now;
        }

        self.poll_clock(now);
        self.poll_sensor(now);

        let env = Environment {
            now_ms: now,
            clock: self.clock.now(now),
            room: self.room(now),
            hardware: self.hardware(now),
        };
        let status = self.app.step(&env);
        if status.heating != self.relay {
            self.relay = status.heating;
        }
        // Applied every time, so a glitch on the pin cannot persist.
        self.board.set_relay(self.relay);

        if let Some(time) = self.app.take_clock_update() {
            self.write_clock(time, now);
        }
        self.poll_save(now);
        self.poll_display(now);
    }

    fn poll_clock(&mut self, now: u64) {
        if now < self.clock.next_read_ms {
            return;
        }
        self.clock.next_read_ms = now + self.config.timing.rtc_period_ms;
        if self.clock.write_pending {
            self.store_clock(now);
            return;
        }
        match self.clock.rtc.now(self.board.bus()) {
            Ok(time) => {
                self.clock.last_good = Some((time, now));
                self.clock.failures = 0;
                self.clock.health = ClockHealth::Ok;
            }
            Err(RtcError::NotSet | RtcError::Invalid) => {
                // The chip lost its time. Keep running on the time we had,
                // if any, until the user sets it again.
                self.clock.failures = 0;
                self.clock.health = ClockHealth::NotSet;
            }
            Err(RtcError::Bus) => self.clock_failed(),
        }
    }

    fn clock_failed(&mut self) {
        self.clock.failures += 1;
        if self.clock.failures >= RTC_FAILURE_LIMIT {
            self.clock.health = ClockHealth::Fault;
        }
    }

    fn write_clock(&mut self, time: DateTime, now: u64) {
        // Keep the new time even if the chip cannot store it yet: the
        // thermostat runs on the extrapolated time, and the write is retried
        // on every clock poll until it succeeds.
        self.clock.last_good = Some((time, now));
        self.clock.write_pending = true;
        self.clock.next_read_ms = now + self.config.timing.rtc_period_ms;
        if !self.store_clock(now) {
            let model = self.app.model_mut();
            model.show_toast(model.strings().msg_clock_chip_error);
        }
    }

    /// Writes the current time to the chip; returns whether that worked.
    fn store_clock(&mut self, now: u64) -> bool {
        let Some(time) = self.clock.now(now) else {
            self.clock.write_pending = false;
            return true;
        };
        match self.clock.rtc.set(self.board.bus(), &time) {
            Ok(()) => {
                // Restart the extrapolation where the chip's seconds start.
                self.clock.last_good = Some((time, now));
                self.clock.write_pending = false;
                self.clock.failures = 0;
                self.clock.health = ClockHealth::Ok;
                true
            }
            Err(_) => {
                self.clock_failed();
                false
            }
        }
    }

    fn poll_sensor(&mut self, now: u64) {
        if self.sensor.driver.is_measuring() {
            match self.sensor.driver.poll(self.board.bus(), now) {
                Poll::Done(Ok(t)) if (PLAUSIBLE_MIN..=PLAUSIBLE_MAX).contains(&t) => {
                    self.sensor.last = Some((t, now));
                }
                Poll::Done(_) => {
                    self.sensor.errors = self.sensor.errors.saturating_add(1);
                    // A confused sensor may need a reset.
                    let _ = self.sensor.driver.reset(self.board.bus());
                    self.sensor.next_start_ms = self.sensor.next_start_ms.max(now + 20);
                }
                Poll::Pending | Poll::Idle => {}
            }
        } else if now >= self.sensor.next_start_ms {
            self.sensor.next_start_ms = now + self.config.timing.sensor_period_ms;
            if self.sensor.driver.start(self.board.bus(), now).is_err() {
                self.sensor.errors = self.sensor.errors.saturating_add(1);
            }
        }
    }

    /// The latest reading, unless it is too old.
    fn room(&self, now: u64) -> Option<Temperature> {
        self.sensor
            .last
            .filter(|&(_, at)| now.saturating_sub(at) < self.config.timing.sensor_stale_ms)
            .map(|(t, _)| t)
    }

    fn hardware(&self, now: u64) -> HardwareStatus {
        let sensor = match (self.room(now), self.sensor.last) {
            (Some(_), _) => SensorHealth::Ok,
            (None, None) if now < self.config.timing.sensor_stale_ms => SensorHealth::Starting,
            (None, _) => SensorHealth::Fault,
        };
        HardwareStatus {
            sensor,
            sensor_errors: self.sensor.errors,
            clock: self.clock.health,
            storage_ok: self.save.ok,
            saves: self.save.saves,
        }
    }

    fn poll_save(&mut self, now: u64) {
        let revision = self.app.model().thermostat.revision();
        let timing = self.config.timing;
        if revision != self.save.seen_revision {
            self.save.seen_revision = revision;
            let first = self.save.dirty.map_or(now, |(first, _)| first);
            self.save.dirty = Some((first, now));
        }
        let forced = self.app.take_save_request();
        if forced {
            self.save.dirty.get_or_insert((now, now));
        }
        let Some((first, last)) = self.save.dirty else {
            return;
        };
        let quiet = now.saturating_sub(self.save.last_input_ms) >= timing.save_quiet_ms;
        let deadline = now.saturating_sub(first);
        let due = forced
            || deadline >= timing.save_max_delay_ms * 2
            || (quiet
                && (now.saturating_sub(last) >= timing.save_delay_ms
                    || deadline >= timing.save_max_delay_ms));
        if due && (forced || now >= self.save.retry_at_ms) {
            self.poll_save_now(now);
        }
    }

    fn poll_save_now(&mut self, now: u64) {
        let state = self.app.model().thermostat.persistent_state();
        match self.store.save(&state) {
            Ok(()) => {
                // Changes made since this snapshot are caught by the
                // revision check on the next poll.
                self.save.dirty = None;
                self.save.ok = true;
                self.save.saves = self.save.saves.saturating_add(1);
            }
            Err(_) => {
                self.save.ok = false;
                self.save.retry_at_ms = now + self.config.timing.retry_ms;
            }
        }
    }

    fn init_display(&mut self, now: u64) {
        self.display.ready = self.display.driver.init(self.board.bus()).is_ok();
        self.display.contrast = None;
        self.display.next_refresh_ms = now + self.config.timing.display_refresh_ms;
        if !self.display.ready {
            self.display.retry_at_ms = now + self.config.timing.retry_ms;
        }
    }

    fn poll_display(&mut self, now: u64) {
        if now < self.display.next_frame_ms {
            return;
        }
        self.display.next_frame_ms = now + self.config.timing.frame_period_ms;
        if !self.display.ready {
            if now < self.display.retry_at_ms {
                return;
            }
            self.init_display(now);
            if !self.display.ready {
                return;
            }
        }
        self.app.render(&mut self.frame);
        let mut ok = true;
        if now >= self.display.next_refresh_ms {
            self.display.next_refresh_ms = now + self.config.timing.display_refresh_ms;
            ok = self.display.driver.refresh(self.board.bus()).is_ok();
            self.display.contrast = None;
        }
        let contrast = self.app.contrast();
        if ok && self.display.contrast != Some(contrast) {
            ok = self
                .display
                .driver
                .set_contrast(self.board.bus(), contrast)
                .is_ok();
            if ok {
                self.display.contrast = Some(contrast);
            }
        }
        if ok {
            ok = self
                .display
                .driver
                .flush(self.board.bus(), &self.frame)
                .is_ok();
        }
        if !ok {
            // Reinitialise: the display may have lost power.
            self.display.ready = false;
            self.display.retry_at_ms = now;
        }
    }
}
