//! Memory-mapped registers of the ESP8266 that the firmware uses.
//!
//! Addresses and bits are from the ESP8266 Technical Reference and the
//! `esp8266` peripheral access crate's SVD.

use core::ptr::{read_volatile, write_volatile};

/// One 32-bit register.
#[derive(Clone, Copy, Debug)]
pub struct Reg(pub usize);

impl Reg {
    #[inline(always)]
    pub fn read(self) -> u32 {
        // SAFETY: the address is a register of this chip (see the constants).
        unsafe { read_volatile(self.0 as *const u32) }
    }

    #[inline(always)]
    pub fn write(self, value: u32) {
        // SAFETY: as in `read`; writing has no effect beyond the peripheral.
        unsafe { write_volatile(self.0 as *mut u32, value) }
    }

    #[inline(always)]
    pub fn modify(self, f: impl FnOnce(u32) -> u32) {
        self.write(f(self.read()));
    }
}

pub mod gpio {
    use super::Reg;
    const BASE: usize = 0x6000_0300;
    pub const OUT_W1TS: Reg = Reg(BASE + 0x04);
    pub const OUT_W1TC: Reg = Reg(BASE + 0x08);
    pub const ENABLE_W1TS: Reg = Reg(BASE + 0x10);
    pub const ENABLE_W1TC: Reg = Reg(BASE + 0x14);
    pub const IN: Reg = Reg(BASE + 0x18);
    /// GPIO_PINn: bit 2 makes the pad open drain.
    pub const fn pin(n: u8) -> Reg {
        Reg(BASE + 0x28 + 4 * n as usize)
    }
    pub const PIN_OPEN_DRAIN: u32 = 1 << 2;
}

pub mod io_mux {
    use super::Reg;
    /// Bit 7 enables the pad's pull-up, bit 6 its pull-down.
    pub const PULL_UP: u32 = 1 << 7;
    pub const PULL_DOWN: u32 = 1 << 6;
    /// The function number is split over bits 4, 5 and 8.
    pub const FUNCTION_MASK: u32 = 0b1_0011_0000;

    pub const fn function_bits(function: u32) -> u32 {
        ((function & 0b11) << 4) | ((function & 0b100) << 6)
    }

    /// The pad register of a GPIO and the function number that makes the
    /// pad that GPIO; `None` for pins the firmware cannot use (the flash's).
    pub const fn pad(gpio: u8) -> Option<(Reg, u32)> {
        let (offset, function) = match gpio {
            0 => (0x34, 0),
            1 => (0x18, 3),
            2 => (0x38, 0),
            3 => (0x14, 3),
            4 => (0x3C, 0),
            5 => (0x40, 0),
            12 => (0x04, 3),
            13 => (0x08, 3),
            14 => (0x0C, 3),
            15 => (0x10, 3),
            _ => return None,
        };
        Some((Reg(0x6000_0800 + offset), function))
    }
}

pub mod wdt {
    use super::Reg;
    const BASE: usize = 0x6000_0900;
    /// Bit 0 enables it; bits 3 to 5 are set as the SDK sets them.
    pub const CTL: Reg = Reg(BASE);
    /// Stage timeouts: 11 is about 1.68 s.
    pub const STAGE0: Reg = Reg(BASE + 0x04);
    pub const STAGE1: Reg = Reg(BASE + 0x08);
    pub const FEED: Reg = Reg(BASE + 0x14);
    pub const FEED_MAGIC: u32 = 0x73;
}

pub mod pll {
    use super::Reg;
    /// The internal bus to the PLL: block 0-7, address 8-15, data 16-23,
    /// write 24, busy 25.
    pub const I2C: Reg = Reg(0x6000_0D00 + 0x10);
    pub const BLOCK: u32 = 0x67;
}
