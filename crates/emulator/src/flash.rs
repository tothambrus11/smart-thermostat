//! NOR flash: erasing sets bytes to 0xFF, writing can only clear bits.
//! Power can be cut after a number of written bytes, to test that saving
//! survives losing power at any moment.

use std::cell::RefCell;
use std::rc::Rc;
use thermo_core::store::Flash;

pub const SECTOR_SIZE: u32 = 4096;

#[derive(Debug)]
struct Inner {
    bytes: Vec<u8>,
    writes_until_power_loss: Option<usize>,
    power_lost: bool,
    erases: u64,
    /// A simulated wear-out: erasing or writing fails.
    broken: bool,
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
            })),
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
        Ok(())
    }
}
