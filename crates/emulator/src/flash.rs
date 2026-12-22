//! NOR flash: erasing sets bytes to 0xFF, writing can only clear bits.
//! Power can be cut after a number of written bytes, to test that saving
//! survives losing power at any moment.

use crate::hardware::Shared;
use std::cell::RefCell;
use std::rc::Rc;
use thermo_core::store::Flash;

pub const SECTOR_SIZE: u32 = 4096;

/// How long erasing a sector takes (typical for the D1 mini's 4 MB parts;
/// the maximum is about 400 ms). The firmware does nothing else meanwhile.
pub const ERASE_NS: u64 = 45_000_000;
/// How long programming takes, per byte (0.7 ms per 256-byte page).
pub const WRITE_NS_PER_BYTE: u64 = 2_700;

#[derive(Debug)]
struct Inner {
    bytes: Vec<u8>,
    writes_until_power_loss: Option<usize>,
    power_lost: bool,
    erases: u64,
    /// A simulated wear-out: erasing or writing fails.
    broken: bool,
    /// The board whose time erasing and writing take.
    clock: Option<Shared>,
}

/// Flash memory shared between the running firmware and the test, so it
/// survives a simulated power cycle.
#[derive(Clone, Debug)]
pub struct SimFlash {
    inner: Rc<RefCell<Inner>>,
}

/// Why a flash operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashError {
    OutOfRange,
    Misaligned,
    /// The supply failed during the operation.
    PowerLost,
    Broken,
}

impl SimFlash {
    pub fn new(sectors: u32) -> SimFlash {
        SimFlash {
            inner: Rc::new(RefCell::new(Inner {
                bytes: vec![0xff; (sectors * SECTOR_SIZE) as usize],
                writes_until_power_loss: None,
                power_lost: false,
                erases: 0,
                broken: false,
                clock: None,
            })),
        }
    }

    /// Makes erasing and writing take time on `hw`'s clock, as they do on
    /// the chip, where the firmware stalls meanwhile.
    pub fn attach_clock(&self, hw: Shared) {
        self.inner.borrow_mut().clock = Some(hw);
    }

    fn take_time(i: &Inner, ns: u64) {
        if let Some(hw) = &i.clock {
            hw.borrow_mut().advance(ns);
        }
    }

    /// Cuts the power after `bytes` more bytes have been written (erasing a
    /// sector counts as one byte and is lost entirely if power fails
    /// before it).
    pub fn cut_power_after(&self, bytes: usize) {
        self.inner.borrow_mut().writes_until_power_loss = Some(bytes);
    }

    /// Whether a cut scheduled by [`SimFlash::cut_power_after`] happened.
    pub fn power_lost(&self) -> bool {
        self.inner.borrow().power_lost
    }

    /// Power is back (after a simulated reboot).
    pub fn restore_power(&self) {
        let mut i = self.inner.borrow_mut();
        i.power_lost = false;
        i.writes_until_power_loss = None;
    }

    pub fn set_broken(&self, broken: bool) {
        self.inner.borrow_mut().broken = broken;
    }

    pub fn erases(&self) -> u64 {
        self.inner.borrow().erases
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.inner.borrow().bytes.clone()
    }

    fn spend(i: &mut Inner) -> Result<(), FlashError> {
        if i.power_lost {
            return Err(FlashError::PowerLost);
        }
        if let Some(n) = &mut i.writes_until_power_loss {
            if *n == 0 {
                i.power_lost = true;
                return Err(FlashError::PowerLost);
            }
            *n -= 1;
        }
        Ok(())
    }
}

impl Flash for SimFlash {
    type Error = FlashError;

    fn sector_size(&self) -> u32 {
        SECTOR_SIZE
    }

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), FlashError> {
        let i = self.inner.borrow();
        let start = offset as usize;
        let src = i
            .bytes
            .get(start..start + buf.len())
            .ok_or(FlashError::OutOfRange)?;
        buf.copy_from_slice(src);
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        let mut i = self.inner.borrow_mut();
        if offset % SECTOR_SIZE != 0 {
            return Err(FlashError::Misaligned);
        }
        if i.broken {
            return Err(FlashError::Broken);
        }
        Self::spend(&mut i)?;
        let start = offset as usize;
        let sector = i
            .bytes
            .get_mut(start..start + SECTOR_SIZE as usize)
            .ok_or(FlashError::OutOfRange)?;
        sector.fill(0xff);
        i.erases += 1;
        Self::take_time(&i, ERASE_NS);
        Ok(())
    }

    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
        let mut i = self.inner.borrow_mut();
        // The ESP8266 writes whole 32-bit words.
        if offset % 4 != 0 || data.len() % 4 != 0 {
            return Err(FlashError::Misaligned);
        }
        if i.broken {
            return Err(FlashError::Broken);
        }
        let start = offset as usize;
        if start + data.len() > i.bytes.len() {
            return Err(FlashError::OutOfRange);
        }
        for (k, &b) in data.iter().enumerate() {
            Self::spend(&mut i)?;
            i.bytes[start + k] &= b;
        }
        Self::take_time(&i, data.len() as u64 * WRITE_NS_PER_BYTE);
        Ok(())
    }
}
