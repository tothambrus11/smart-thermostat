//! SSD1306 128×64 OLED controller over I2C.
//!
//! [`Ssd1306::flush`] sends only the parts of the frame that changed since the
//! last successful flush, which keeps a slow (bit-banged) bus free most of
//! the time.

use embedded_hal::i2c::I2c;
use thermo_gfx::Frame;

/// The usual address (SA0 low); 0x3D with SA0 high.
pub const DEFAULT_ADDRESS: u8 = 0x3c;

/// Control byte: a stream of commands follows.
const CONTROL_COMMANDS: u8 = 0x00;
/// Control byte: a stream of display RAM data follows.
const CONTROL_DATA: u8 = 0x40;

/// Which way up the panel is mounted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Normal,
    /// Rotated by 180° (flips both axes).
    UpsideDown,
}

pub mod cmd {
    //! Command bytes from the SSD1306 datasheet.
    pub const DISPLAY_OFF: u8 = 0xae;
    pub const DISPLAY_ON: u8 = 0xaf;
    pub const SET_CLOCK_DIV: u8 = 0xd5;
    pub const SET_MULTIPLEX: u8 = 0xa8;
    pub const SET_DISPLAY_OFFSET: u8 = 0xd3;
    pub const SET_START_LINE_0: u8 = 0x40;
    pub const CHARGE_PUMP: u8 = 0x8d;
    pub const MEMORY_MODE: u8 = 0x20;
    pub const SEG_REMAP_OFF: u8 = 0xa0;
    pub const SEG_REMAP_ON: u8 = 0xa1;
    pub const COM_SCAN_INC: u8 = 0xc0;
    pub const COM_SCAN_DEC: u8 = 0xc8;
    pub const SET_COM_PINS: u8 = 0xda;
    pub const SET_CONTRAST: u8 = 0x81;
    pub const SET_PRECHARGE: u8 = 0xd9;
    pub const SET_VCOM_DETECT: u8 = 0xdb;
    pub const RESUME_FROM_RAM: u8 = 0xa4;
    pub const NORMAL_DISPLAY: u8 = 0xa6;
    pub const INVERT_DISPLAY: u8 = 0xa7;
    pub const DEACTIVATE_SCROLL: u8 = 0x2e;
    pub const COLUMN_ADDRESS: u8 = 0x21;
    pub const PAGE_ADDRESS: u8 = 0x22;
}

/// Driver state: the address, the orientation and a copy of what the panel
/// shows, used to send only changes.
#[derive(Debug)]
pub struct Ssd1306 {
    address: u8,
    orientation: Orientation,
    shown: Frame,
    /// Whether `shown` is known to match the panel's RAM.
    in_sync: bool,
}

impl Ssd1306 {
    pub const fn new(address: u8, orientation: Orientation) -> Ssd1306 {
        Ssd1306 {
            address,
            orientation,
            shown: Frame::new(),
            in_sync: false,
        }
    }

    fn commands<I: I2c>(&self, i2c: &mut I, commands: &[u8]) -> Result<(), I::Error> {
        let mut buf = [0u8; 32];
        buf[0] = CONTROL_COMMANDS;
        let n = commands.len().min(buf.len() - 1);
        buf[1..=n].copy_from_slice(&commands[..n]);
        i2c.write(self.address, &buf[..=n])
    }

    /// The configuration for a 128×64 panel with the internal charge pump,
    /// in this module's orientation.
    fn configuration(&self) -> [u8; 23] {
        let (seg, com) = match self.orientation {
            Orientation::Normal => (cmd::SEG_REMAP_ON, cmd::COM_SCAN_DEC),
            Orientation::UpsideDown => (cmd::SEG_REMAP_OFF, cmd::COM_SCAN_INC),
        };
        [
            cmd::SET_CLOCK_DIV,
            0x80,
            cmd::SET_MULTIPLEX,
            63,
            cmd::SET_DISPLAY_OFFSET,
            0,
            cmd::SET_START_LINE_0,
            cmd::CHARGE_PUMP,
            0x14,
            cmd::MEMORY_MODE,
            0x00, // horizontal addressing
            seg,
            com,
            cmd::SET_COM_PINS,
            0x12,
            cmd::SET_PRECHARGE,
            0xf1,
            cmd::SET_VCOM_DETECT,
            0x40,
            cmd::RESUME_FROM_RAM,
            cmd::NORMAL_DISPLAY,
            cmd::DEACTIVATE_SCROLL,
            cmd::DISPLAY_ON,
        ]
    }

    /// Configures the controller, clears its RAM and turns it on.
    pub fn init<I: I2c>(&mut self, i2c: &mut I) -> Result<(), I::Error> {
        self.in_sync = false;
        // Off, then everything but the final DISPLAY_ON: the panel stays
        // dark until its RAM is cleared.
        let config = self.configuration();
        let mut batch = [cmd::DISPLAY_OFF; 23];
        batch[1..].copy_from_slice(&config[..config.len() - 1]);
        self.commands(i2c, &batch)?;
        let blank = Frame::new();
        self.flush(i2c, &blank)?;
        self.commands(i2c, &[cmd::DISPLAY_ON])
    }

    /// Sends the whole configuration again, without turning the panel off,
    /// and makes the next flush resend the whole frame. Calling this now and
    /// then repairs a controller that was reset by a glitch on its supply,
    /// which a diffing flush would never notice. The contrast must be sent
    /// again afterwards.
    pub fn refresh<I: I2c>(&mut self, i2c: &mut I) -> Result<(), I::Error> {
        self.in_sync = false;
        let config = self.configuration();
        self.commands(i2c, &config)
    }

    /// Sends the changed parts of `frame` to the panel; returns how many
    /// pages were sent. After an error the next flush resends everything.
    pub fn flush<I: I2c>(&mut self, i2c: &mut I, frame: &Frame) -> Result<usize, I::Error> {
        let mut sent = 0;
        for page in 0..8 {
            let new = frame.page(page);
            let old = self.shown.page(page);
            let range = if self.in_sync {
                let first = (0..128).find(|&x| new[x] != old[x]);
                let last = (0..128).rev().find(|&x| new[x] != old[x]);
                match (first, last) {
                    (Some(f), Some(l)) => (f, l),
                    _ => continue,
                }
            } else {
                (0, 127)
            };
            let result = self.send_span(i2c, page, range.0, range.1, &new[range.0..=range.1]);
            if let Err(e) = result {
                self.in_sync = false;
                return Err(e);
            }
            sent += 1;
        }
        self.shown = frame.clone();
        self.in_sync = true;
        Ok(sent)
    }

    fn send_span<I: I2c>(
        &self,
        i2c: &mut I,
        page: usize,
        first: usize,
        last: usize,
        data: &[u8],
    ) -> Result<(), I::Error> {
        self.commands(
            i2c,
            &[
                cmd::COLUMN_ADDRESS,
                first as u8,
                last as u8,
                cmd::PAGE_ADDRESS,
                page as u8,
                page as u8,
            ],
        )?;
        let mut buf = [0u8; 129];
        buf[0] = CONTROL_DATA;
        buf[1..=data.len()].copy_from_slice(data);
        i2c.write(self.address, &buf[..=data.len()])
    }

    /// Sets the contrast (brightness), 0–255.
    pub fn set_contrast<I: I2c>(&mut self, i2c: &mut I, contrast: u8) -> Result<(), I::Error> {
        self.commands(i2c, &[cmd::SET_CONTRAST, contrast])
    }

    /// Turns the panel on or off; its RAM is kept.
    pub fn set_on<I: I2c>(&mut self, i2c: &mut I, on: bool) -> Result<(), I::Error> {
        self.commands(
            i2c,
            &[if on {
                cmd::DISPLAY_ON
            } else {
                cmd::DISPLAY_OFF
            }],
        )
    }

    /// Forces the next flush to resend the whole frame.
    pub fn invalidate(&mut self) {
        self.in_sync = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_hal::i2c::{ErrorKind, ErrorType, Operation};
    use std::vec::Vec;
    use thermo_gfx::{Canvas, Color};

    #[derive(Debug, Default)]
    struct Recorder {
        writes: Vec<(u8, Vec<u8>)>,
        fail_after: Option<usize>,
    }

    impl ErrorType for Recorder {
        type Error = ErrorKind;
    }

    impl I2c for Recorder {
        fn transaction(&mut self, address: u8, ops: &mut [Operation<'_>]) -> Result<(), ErrorKind> {
            if let Some(n) = &mut self.fail_after {
                if *n == 0 {
                    return Err(ErrorKind::Bus);
                }
                *n -= 1;
            }
            for op in ops {
                if let Operation::Write(bytes) = op {
                    self.writes.push((address, bytes.to_vec()));
                }
            }
            Ok(())
        }
    }

    fn data_writes(r: &Recorder) -> usize {
        r.writes
            .iter()
            .filter(|(_, w)| w[0] == CONTROL_DATA)
            .count()
    }

    #[test]
    fn init_sends_configuration_then_clears_and_turns_on() {
        let mut bus = Recorder::default();
        let mut d = Ssd1306::new(DEFAULT_ADDRESS, Orientation::Normal);
        d.init(&mut bus).unwrap();
        assert!(bus.writes.iter().all(|(a, _)| *a == DEFAULT_ADDRESS));
        assert_eq!(bus.writes[0].1[..2], [CONTROL_COMMANDS, cmd::DISPLAY_OFF]);
        assert!(bus.writes[0].1.contains(&cmd::CHARGE_PUMP));
        assert_eq!(data_writes(&bus), 8, "all pages cleared");
        assert_eq!(
            bus.writes.last().unwrap().1,
            [CONTROL_COMMANDS, cmd::DISPLAY_ON]
        );
    }

    #[test]
    fn only_changed_spans_are_sent() {
        let mut bus = Recorder::default();
        let mut d = Ssd1306::new(DEFAULT_ADDRESS, Orientation::Normal);
        d.init(&mut bus).unwrap();
        bus.writes.clear();
        let mut f = Frame::new();
        assert_eq!(d.flush(&mut bus, &f).unwrap(), 0);
        assert!(bus.writes.is_empty());
        f.set_pixel(10, 20, Color::On); // page 2
        f.set_pixel(12, 21, Color::On);
        assert_eq!(d.flush(&mut bus, &f).unwrap(), 1);
        let window = &bus.writes[0].1;
        assert_eq!(
            window,
            &[
                CONTROL_COMMANDS,
                cmd::COLUMN_ADDRESS,
                10,
                12,
                cmd::PAGE_ADDRESS,
                2,
                2
            ]
        );
        assert_eq!(bus.writes[1].1, [CONTROL_DATA, 0x10, 0x00, 0x20]);
    }

    #[test]
    fn a_failed_flush_resends_everything_next_time() {
        let mut bus = Recorder::default();
        let mut d = Ssd1306::new(DEFAULT_ADDRESS, Orientation::Normal);
        d.init(&mut bus).unwrap();
        let mut f = Frame::new();
        f.set_pixel(0, 0, Color::On);
        bus.fail_after = Some(1);
        assert!(d.flush(&mut bus, &f).is_err());
        bus.fail_after = None;
        bus.writes.clear();
        assert_eq!(d.flush(&mut bus, &f).unwrap(), 8);
    }

    #[test]
    fn upside_down_uses_the_other_scan_directions() {
        let mut bus = Recorder::default();
        let mut d = Ssd1306::new(0x3d, Orientation::UpsideDown);
        d.init(&mut bus).unwrap();
        let config = &bus.writes[0].1;
        assert!(config.contains(&cmd::SEG_REMAP_OFF) && config.contains(&cmd::COM_SCAN_INC));
        assert_eq!(bus.writes[0].0, 0x3d);
    }
}
