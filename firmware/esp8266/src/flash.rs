//! The settings' two flash sectors, through the chip's ROM routines.
//!
//! The SPI flash both holds the running code (read through the cache) and
//! is written here, so every operation turns the cache off, runs from
//! instruction RAM, and turns it back on. The firmware uses no interrupts,
//! so nothing else can run from flash meanwhile.

use thermo_core::store::Flash;

/// Where the settings live: two 4 KiB sectors below the last 16 KiB of a
/// 4 MiB flash, which the Espressif SDK would use for its own settings.
pub const BASE: u32 = 0x3F_8000;
pub const SECTOR_SIZE: u32 = 4096;
pub const SECTORS: u32 = 2;

/// Words moved per ROM call; buffers are on the stack.
const CHUNK_WORDS: usize = 16;

extern "C" {
    fn Cache_Read_Disable();
    fn Cache_Read_Enable(odd_even: u8, mb_count: u8, no_idea: u8);
    fn SPIEraseSector(sector: u32) -> i32;
    fn SPIRead(address: u32, dst: *mut u32, len: u32) -> i32;
    fn SPIWrite(address: u32, src: *const u32, len: u32) -> i32;
    fn SPIParamCfg(
        device_id: u32,
        chip_size: u32,
        block_size: u32,
        sector_size: u32,
        page_size: u32,
        status_mask: u32,
    ) -> u32;
}

/// The Wemos D1 mini's flash size.
const CHIP_SIZE: u32 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Erase,
    Read,
    Write,
}

/// Runs one ROM flash operation with the cache off. In instruction RAM;
/// calls nothing in flash.
#[inline(never)]
#[link_section = ".rwtext.flash"]
fn with_cache_off(op: Op, address: u32, words: *mut u32, len: u32) -> i32 {
    // SAFETY: the ROM routines take a RAM buffer of `len` bytes, which the
    // callers pass; the cache is off while they drive the SPI bus, and
    // this function runs from RAM.
    unsafe {
        Cache_Read_Disable();
        let result = if op == Op::Erase {
            SPIEraseSector(address / SECTOR_SIZE)
        } else if op == Op::Read {
            SPIRead(address, words, len)
        } else {
            SPIWrite(address, words, len)
        };
        Cache_Read_Enable(0, 0, 1);
        result
    }
}

/// Why a flash operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashError {
    /// Outside the settings' sectors, or misaligned.
    OutOfRange,
    /// The ROM routine failed (1) or timed out (2).
    Rom(i32),
}

/// The settings' sectors, addressed from 0.
#[derive(Debug)]
pub struct SettingsFlash(());

impl SettingsFlash {
    /// Tells the ROM routines the flash's geometry. They refuse addresses
    /// past the chip size they were given, which nothing else sets when the
    /// firmware runs without the Espressif SDK (esptool sets it the same
    /// way before flashing).
    pub fn new() -> SettingsFlash {
        // SAFETY: only fills in the ROM's flash description in RAM.
        unsafe { SPIParamCfg(0, CHIP_SIZE, 64 * 1024, SECTOR_SIZE, 256, 0xFFFF) };
        SettingsFlash(())
    }

    fn check(offset: u32, len: usize) -> Result<u32, FlashError> {
        let end = (offset as u64) + len as u64;
        if end > (SECTOR_SIZE * SECTORS) as u64 {
            return Err(FlashError::OutOfRange);
        }
        Ok(BASE + offset)
    }
}

fn rom(result: i32) -> Result<(), FlashError> {
    match result {
        0 => Ok(()),
        e => Err(FlashError::Rom(e)),
    }
}

impl Flash for SettingsFlash {
    type Error = FlashError;

    fn sector_size(&self) -> u32 {
        SECTOR_SIZE
    }

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), FlashError> {
        let address = Self::check(offset, buf.len())?;
        // The ROM reads whole words from word addresses: read the words
        // covering the range and copy out the bytes asked for.
        let skip = (address % 4) as usize;
        let mut word_address = address - skip as u32;
        let mut done = 0;
        while done < buf.len() {
            let mut words = [0u32; CHUNK_WORDS];
            let lead = if done == 0 { skip } else { 0 };
            let bytes = (CHUNK_WORDS * 4 - lead).min(buf.len() - done);
            let read_len = (lead + bytes).div_ceil(4) * 4;
            rom(with_cache_off(
                Op::Read,
                word_address,
                words.as_mut_ptr(),
                read_len as u32,
            ))?;
            for i in 0..bytes {
                let at = lead + i;
                buf[done + i] = words[at / 4].to_le_bytes()[at % 4];
            }
            done += bytes;
            word_address += read_len as u32;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        if !offset.is_multiple_of(SECTOR_SIZE) {
            return Err(FlashError::OutOfRange);
        }
        let address = Self::check(offset, SECTOR_SIZE as usize)?;
        rom(with_cache_off(Op::Erase, address, core::ptr::null_mut(), 0))
    }

    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
        let address = Self::check(offset, data.len())?;
        if !address.is_multiple_of(4) || !data.len().is_multiple_of(4) {
            return Err(FlashError::OutOfRange);
        }
        for (i, chunk) in data.chunks(CHUNK_WORDS * 4).enumerate() {
            let mut words = [0u32; CHUNK_WORDS];
            for (w, bytes) in words.iter_mut().zip(chunk.chunks(4)) {
                *w = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            }
            let at = address + (i * CHUNK_WORDS * 4) as u32;
            rom(with_cache_off(
                Op::Write,
                at,
                words.as_mut_ptr(),
                chunk.len() as u32,
            ))?;
        }
        Ok(())
    }
}
