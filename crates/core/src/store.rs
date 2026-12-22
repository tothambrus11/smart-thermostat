//! Power-fail-safe storage of [`PersistentState`] in two flash sectors.
//!
//! Each save goes to the sector that does *not* hold the newest record, so a
//! power cut during an erase or write can only damage the record being
//! written; the previous one stays intact and is loaded on the next boot.
//! Records carry a sequence number and a CRC (see [`crate::codec`]).

use crate::codec::{self, MAX_RECORD_LEN};
use crate::thermostat::PersistentState;

/// A NOR-flash region of at least two sectors, addressed from 0.
///
/// `write` may only clear bits (as NOR flash does) and is called with an
/// offset and length that are multiples of 4, which the ESP8266's flash
/// routines require.
pub trait Flash {
    type Error: core::fmt::Debug;

    /// Size of one erasable sector in bytes.
    fn sector_size(&self) -> u32;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error>;
    /// Erases the sector starting at `offset` (all bytes become 0xFF).
    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error>;
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error>;
}

/// Why a save failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError<E> {
    Flash(E),
    /// The record read back differs from what was written (worn flash).
    VerifyFailed,
}

impl<E> From<E> for StoreError<E> {
    fn from(e: E) -> Self {
        StoreError::Flash(e)
    }
}

/// Number of slots (sectors) used.
pub const SLOTS: u32 = 2;

/// Two-slot record store on top of a [`Flash`].
#[derive(Debug)]
pub struct Store<F: Flash> {
    flash: F,
    /// The slot holding the newest valid record, if any.
    newest: Option<u32>,
    next_seq: u32,
}

/// Whether sequence number `a` is newer than `b`, tolerating wrap-around.
fn newer(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) > 0
}

impl<F: Flash> Store<F> {
    pub fn new(flash: F) -> Self {
        Store {
            flash,
            newest: None,
            next_seq: 1,
        }
    }

    pub fn flash(&self) -> &F {
        &self.flash
    }

    pub fn flash_mut(&mut self) -> &mut F {
        &mut self.flash
    }

    fn read_slot(&mut self, slot: u32) -> Option<(u32, PersistentState)> {
        let mut buf = [0xffu8; MAX_RECORD_LEN];
        let offset = slot * self.flash.sector_size();
        self.flash.read(offset, &mut buf).ok()?;
        codec::decode(&buf).ok()
    }

    /// Loads the newest valid record. `Ok(None)` means there is none (new
    /// device, or both copies damaged): the caller starts from defaults.
    pub fn load(&mut self) -> Option<PersistentState> {
        let mut best: Option<(u32, u32, PersistentState)> = None;
        for slot in 0..SLOTS {
            if let Some((seq, state)) = self.read_slot(slot) {
                if best.as_ref().is_none_or(|(_, s, _)| newer(seq, *s)) {
                    best = Some((slot, seq, state));
                }
            }
        }
        let (slot, seq, state) = best?;
        self.newest = Some(slot);
        self.next_seq = seq.wrapping_add(1);
        Some(state)
    }

    /// Saves `state` into the slot not holding the newest record, then
    /// reads it back to verify.
    ///
    /// If the newest record no longer reads back as valid (it rotted since
    /// it was written), that damaged slot is reused instead, so the other,
    /// older copy survives until the new record is safely in place.
    pub fn save(&mut self, state: &PersistentState) -> Result<(), StoreError<F::Error>> {
        let slot = match self.newest {
            Some(s) => {
                if self.read_slot(s).is_some() {
                    (s + 1) % SLOTS
                } else {
                    s
                }
            }
            None => 0,
        };
        let mut buf = [0xffu8; MAX_RECORD_LEN];
        let len = codec::encode(state, self.next_seq, &mut buf);
        let padded = len.div_ceil(4) * 4;
        let offset = slot * self.flash.sector_size();
        self.flash.erase_sector(offset)?;
        self.flash.write(offset, &buf[..padded])?;
        let mut check = [0u8; MAX_RECORD_LEN];
        self.flash.read(offset, &mut check[..padded])?;
        if check[..padded] != buf[..padded] {
            return Err(StoreError::VerifyFailed);
        }
        self.newest = Some(slot);
        self.next_seq = self.next_seq.wrapping_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temperature::Temperature;
    use std::vec::Vec;

    const SECTOR: u32 = 4096;

    /// NOR flash model: erase sets 0xFF, write can only clear bits. Can be
    /// told to lose power after a number of byte writes.
    #[derive(Debug)]
    struct NorFlash {
        bytes: Vec<u8>,
        writes_until_power_loss: Option<usize>,
    }

    #[derive(Debug, PartialEq)]
    struct PowerLost;

    impl NorFlash {
        fn new() -> Self {
            NorFlash {
                bytes: std::vec![0xff; (SECTOR * SLOTS) as usize],
                writes_until_power_loss: None,
            }
        }
        fn tick(&mut self) -> Result<(), PowerLost> {
            match &mut self.writes_until_power_loss {
                Some(0) => Err(PowerLost),
                Some(n) => {
                    *n -= 1;
                    Ok(())
                }
                None => Ok(()),
            }
        }
    }

    impl Flash for NorFlash {
        type Error = PowerLost;
        fn sector_size(&self) -> u32 {
            SECTOR
        }
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerLost> {
            let o = offset as usize;
            buf.copy_from_slice(&self.bytes[o..o + buf.len()]);
            Ok(())
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), PowerLost> {
            assert_eq!(offset % SECTOR, 0);
            self.tick()?;
            let o = offset as usize;
            self.bytes[o..o + SECTOR as usize].fill(0xff);
            Ok(())
        }
        fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerLost> {
            assert_eq!(offset % 4, 0);
            assert_eq!(data.len() % 4, 0);
            for (i, &b) in data.iter().enumerate() {
                self.tick()?;
                self.bytes[offset as usize + i] &= b;
            }
            Ok(())
        }
    }

    fn state(deci: i16) -> PersistentState {
        let mut s = PersistentState::default();
        s.settings.default_temperature = Temperature::from_deci(deci);
        s
    }

    #[test]
    fn blank_flash_loads_nothing() {
        let mut store = Store::new(NorFlash::new());
        assert_eq!(store.load(), None);
    }

    #[test]
    fn save_then_load_alternates_slots() {
        let mut store = Store::new(NorFlash::new());
        for t in 150..160 {
            store.save(&state(t)).unwrap();
        }
        let flash = store.flash;
        let mut reopened = Store::new(flash);
        assert_eq!(reopened.load(), Some(state(159)));
        reopened.save(&state(170)).unwrap();
        let mut again = Store::new(reopened.flash);
        assert_eq!(again.load(), Some(state(170)));
    }

    #[test]
    fn power_loss_at_any_point_keeps_old_or_new_state() {
        // Find how many write steps a save takes.
        let mut probe = Store::new(NorFlash::new());
        probe.save(&state(200)).unwrap();
        probe.flash.writes_until_power_loss = Some(usize::MAX);
        probe.save(&state(210)).unwrap();
        let steps = usize::MAX - probe.flash.writes_until_power_loss.unwrap();

        for cut in 0..=steps {
            let mut store = Store::new(NorFlash::new());
            store.save(&state(200)).unwrap();
            store.flash.writes_until_power_loss = Some(cut);
            let result = store.save(&state(210));
            store.flash.writes_until_power_loss = None;
            let mut rebooted = Store::new(store.flash);
            let loaded = rebooted.load();
            if result.is_ok() {
                assert_eq!(loaded, Some(state(210)), "cut {cut}");
            } else {
                assert!(
                    loaded == Some(state(200)) || loaded == Some(state(210)),
                    "cut {cut}: {loaded:?}"
                );
            }
        }
    }

    #[test]
    fn corrupted_newest_falls_back_to_previous() {
        let mut store = Store::new(NorFlash::new());
        store.save(&state(200)).unwrap();
        store.save(&state(220)).unwrap();
        // The second save went to slot 1; damage it.
        store.flash.bytes[SECTOR as usize + 20] ^= 0x01;
        let mut rebooted = Store::new(store.flash);
        assert_eq!(rebooted.load(), Some(state(200)));
        // The next save must not overwrite the good record.
        rebooted.save(&state(230)).unwrap();
        assert_eq!(Store::new(rebooted.flash).load(), Some(state(230)));
    }

    #[test]
    fn a_record_that_rots_during_a_session_spares_the_older_copy() {
        let mut store = Store::new(NorFlash::new());
        store.save(&state(200)).unwrap();
        store.save(&state(220)).unwrap();
        // The newest record (slot 1) rots while the device keeps running.
        store.flash.bytes[SECTOR as usize + 20] ^= 0x01;
        // A save cut off right after its erase must leave a valid copy.
        store.flash.writes_until_power_loss = Some(1);
        assert!(store.save(&state(230)).is_err());
        store.flash.writes_until_power_loss = None;
        assert_eq!(Store::new(store.flash).load(), Some(state(200)));
    }

    #[test]
    fn sequence_numbers_wrap() {
        assert!(newer(0, u32::MAX));
        assert!(newer(5, 3));
        assert!(!newer(3, 5));
        let mut store = Store::new(NorFlash::new());
        store.next_seq = u32::MAX;
        store.save(&state(200)).unwrap();
        store.save(&state(201)).unwrap();
        assert_eq!(Store::new(store.flash).load(), Some(state(201)));
    }

    #[test]
    fn verify_catches_stuck_bits() {
        #[derive(Debug)]
        struct Stuck(NorFlash);
        impl Flash for Stuck {
            type Error = PowerLost;
            fn sector_size(&self) -> u32 {
                SECTOR
            }
            fn read(&mut self, o: u32, b: &mut [u8]) -> Result<(), PowerLost> {
                self.0.read(o, b)?;
                b[0] = 0;
                Ok(())
            }
            fn erase_sector(&mut self, o: u32) -> Result<(), PowerLost> {
                self.0.erase_sector(o)
            }
            fn write(&mut self, o: u32, d: &[u8]) -> Result<(), PowerLost> {
                self.0.write(o, d)
            }
        }
        let mut store = Store::new(Stuck(NorFlash::new()));
        assert_eq!(store.save(&state(200)), Err(StoreError::VerifyFailed));
    }
}
