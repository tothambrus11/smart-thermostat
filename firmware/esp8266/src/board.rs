//! The Wemos D1 mini's hardware behind the traits the firmware uses:
//! GPIO pins, a millisecond clock and delays from the CPU's cycle counter,
//! the hardware watchdog, and the SPI flash.

use crate::regs::{gpio, io_mux, wdt};
use core::convert::Infallible;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};
use thermo_firmware::{Monotonic, Watchdog};

/// CPU cycles per microsecond once `rt::start` has set up the PLL.
pub const CPU_MHZ: u32 = 80;

/// Wemos D1 mini pin names and their GPIOs.
pub mod pins {
    pub const D1: u8 = 5;
    pub const D2: u8 = 4;
    pub const D4: u8 = 2;
    pub const D5: u8 = 14;
    pub const D6: u8 = 12;
    pub const D7: u8 = 13;
    pub const D8: u8 = 15;
}

/// How a pin is driven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Input with the internal pull-up.
    InputPullUp,
    /// Open drain with the pull-up: high releases the line (I2C).
    OpenDrain,
    /// Push-pull output, starting low.
    Output,
}

/// One GPIO pin, configured once.
#[derive(Debug)]
pub struct Pin {
    mask: u32,
}

impl Pin {
    /// Configures GPIO `gpio`.
    ///
    /// # Panics
    /// If the GPIO is one the firmware cannot use (6 to 11 run the flash).
    pub fn new(gpio: u8, mode: Mode) -> Pin {
        let (pad, function) = io_mux::pad(gpio).expect("a usable GPIO");
        let mask = 1 << gpio;
        let pull = match mode {
            Mode::InputPullUp | Mode::OpenDrain => io_mux::PULL_UP,
            Mode::Output => 0,
        };
        pad.modify(|v| {
            (v & !(io_mux::FUNCTION_MASK | io_mux::PULL_UP | io_mux::PULL_DOWN))
                | io_mux::function_bits(function)
                | pull
        });
        match mode {
            Mode::InputPullUp => {
                gpio::pin(gpio).modify(|v| v & !gpio::PIN_OPEN_DRAIN);
                gpio::ENABLE_W1TC.write(mask);
            }
            Mode::OpenDrain => {
                // Released (high) before the driver is switched on.
                gpio::OUT_W1TS.write(mask);
                gpio::pin(gpio).modify(|v| v | gpio::PIN_OPEN_DRAIN);
                gpio::ENABLE_W1TS.write(mask);
            }
            Mode::Output => {
                gpio::OUT_W1TC.write(mask);
                gpio::pin(gpio).modify(|v| v & !gpio::PIN_OPEN_DRAIN);
                gpio::ENABLE_W1TS.write(mask);
            }
        }
        Pin { mask }
    }
}

impl ErrorType for Pin {
    type Error = Infallible;
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(gpio::IN.read() & self.mask != 0)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(gpio::IN.read() & self.mask == 0)
    }
}

impl OutputPin for Pin {
    fn set_high(&mut self) -> Result<(), Infallible> {
        gpio::OUT_W1TS.write(self.mask);
        Ok(())
    }

    fn set_low(&mut self) -> Result<(), Infallible> {
        gpio::OUT_W1TC.write(self.mask);
        Ok(())
    }
}

/// Drives the relay pin low without its `Pin`, for the panic handler.
pub fn relay_off() {
    gpio::OUT_W1TC.write(1 << pins::D8);
}

#[inline(always)]
fn cycles() -> u32 {
    let c: u32;
    // SAFETY: reads the cycle counter special register; no side effects.
    unsafe { core::arch::asm!("rsr.ccount {0}", out(reg) c, options(nomem, nostack)) };
    c
}

/// Milliseconds since boot, from the 32-bit cycle counter, which wraps
/// every 53.7 s at 80 MHz: it must be read more often than that, which the
/// firmware's main loop does many times a second.
#[derive(Debug)]
pub struct CycleClock {
    last: u32,
    cycles: u64,
}

impl CycleClock {
    pub fn new() -> CycleClock {
        CycleClock {
            last: cycles(),
            cycles: 0,
        }
    }
}

impl Monotonic for CycleClock {
    fn now_ms(&mut self) -> u64 {
        let now = cycles();
        self.cycles += now.wrapping_sub(self.last) as u64;
        self.last = now;
        self.cycles / (CPU_MHZ as u64 * 1000)
    }
}

/// Busy-wait delays from the cycle counter.
#[derive(Debug, Clone, Copy)]
pub struct CycleDelay;

impl DelayNs for CycleDelay {
    fn delay_ns(&mut self, ns: u32) {
        let wait = (ns as u64 * CPU_MHZ as u64).div_ceil(1000);
        // Waits longer than one counter period are done in pieces.
        let mut left = wait;
        while left > 0 {
            let piece = left.min(u32::MAX as u64 / 2) as u32;
            let start = cycles();
            while cycles().wrapping_sub(start) < piece {}
            left -= piece as u64;
        }
    }
}

/// The hardware watchdog: resets the chip about 3.4 s after the last feed.
#[derive(Debug)]
pub struct HardwareWatchdog(());

impl HardwareWatchdog {
    /// Starts the watchdog. Both stages time out after about 1.68 s; the
    /// chip resets at the end of the second.
    pub fn start() -> HardwareWatchdog {
        wdt::CTL.write(1 << 3 | 1 << 4 | 1 << 5);
        wdt::STAGE0.write(11);
        wdt::STAGE1.write(11);
        wdt::FEED.write(wdt::FEED_MAGIC);
        wdt::CTL.modify(|v| v | 1);
        HardwareWatchdog(())
    }
}

impl Watchdog for HardwareWatchdog {
    fn feed(&mut self) {
        wdt::FEED.write(wdt::FEED_MAGIC);
    }
}
