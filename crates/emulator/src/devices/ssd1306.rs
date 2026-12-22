//! SSD1306 OLED controller with a 128×64 panel.
//!
//! Models what the firmware relies on: the command set with its argument
//! counts, the control byte (Co and D/C bits), horizontal and page
//! addressing with column and page windows, segment remap and COM scan
//! direction, multiplex ratio, display on/off, inversion, contrast and the
//! charge pump (without which the panel stays dark). RAM starts with
//! garbage, as on the real chip, so a driver that does not clear it shows
//! noise. Unknown commands are recorded as errors.

use crate::i2c::I2cTarget;
use thermo_gfx::Frame;

const WIDTH: usize = 128;
const PAGES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Addressing {
    Horizontal,
    Vertical,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stream {
    /// Expecting a control byte.
    Control,
    Commands {
        continuous: bool,
    },
    Data {
        continuous: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Ssd1306Model {
    address: u8,
    pub connected: bool,
    ram: [[u8; WIDTH]; PAGES],
    pub display_on: bool,
    pub charge_pump: bool,
    pub contrast: u8,
    pub inverted: bool,
    pub entire_on: bool,
    pub segment_remap: bool,
    pub com_scan_dec: bool,
    pub multiplex: u8,
    pub display_offset: u8,
    pub start_line: u8,
    addressing: Addressing,
    col_start: u8,
    col_end: u8,
    page_start: u8,
    page_end: u8,
    col: u8,
    page: u8,
    stream: Stream,
    /// A command waiting for its arguments.
    pending: Vec<u8>,
    /// Commands the model does not know, and other misuse.
    pub errors: Vec<String>,
    /// Data bytes written since power-up (to measure bus traffic).
    pub data_bytes: u64,
}

/// Arguments each multi-byte command takes.
fn argument_count(command: u8) -> Option<usize> {
    Some(match command {
        0x81 | 0x8d | 0x20 | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb => 1,
        0x21 | 0x22 => 2,
        0x26 | 0x27 => 6,
        0x29 | 0x2a => 5,
        0xa3 => 2,
        0xae | 0xaf | 0xa0 | 0xa1 | 0xc0 | 0xc8 | 0xa4 | 0xa5 | 0xa6 | 0xa7 | 0x2e | 0x2f
        | 0xe3 => 0,
        0x00..=0x1f | 0x40..=0x7f | 0xb0..=0xb7 => 0,
        _ => return None,
    })
}

impl Ssd1306Model {
    /// A controller at `address` in its power-on state, with RAM full of
    /// pseudo-random noise derived from `seed`.
    pub fn new(address: u8, seed: u32) -> Ssd1306Model {
        let mut ram = [[0u8; WIDTH]; PAGES];
        let mut x = seed | 1;
        for page in ram.iter_mut() {
            for byte in page.iter_mut() {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                *byte = x as u8;
            }
        }
        Ssd1306Model {
            address,
            connected: true,
            ram,
            display_on: false,
            charge_pump: false,
            contrast: 0x7f,
            inverted: false,
            entire_on: false,
            segment_remap: false,
            com_scan_dec: false,
            multiplex: 63,
            display_offset: 0,
            start_line: 0,
            addressing: Addressing::Page,
            col_start: 0,
            col_end: 127,
            page_start: 0,
            page_end: 7,
            col: 0,
            page: 0,
            stream: Stream::Control,
            pending: Vec::new(),
            errors: Vec::new(),
            data_bytes: 0,
        }
    }

    /// Power loss: back to the reset state (RAM keeps its noise).
    pub fn power_cycle(&mut self, seed: u32) {
        let connected = self.connected;
        *self = Ssd1306Model::new(self.address, seed);
        self.connected = connected;
    }

    /// Whether the panel emits light.
    pub fn is_lit(&self) -> bool {
        self.display_on && self.charge_pump
    }

    /// The image on the glass, oriented as the module is mounted (the
    /// firmware's "normal" orientation shows RAM as written). Dark when
    /// the panel is off.
    pub fn visible(&self) -> Frame {
        let mut frame = Frame::new();
        if !self.is_lit() {
            return frame;
        }
        let rows = self.multiplex as usize + 1;
        for y in 0..64usize {
            // Physical row y is driven by COM y; with descending scan COM
            // y shows display row (63 - y) of the RAM, mirrored back here.
            let row = if self.com_scan_dec { y } else { 63 - y };
            for x in 0..WIDTH {
                let on = if row >= rows {
                    false
                } else if self.entire_on {
                    true
                } else {
                    let ram_row =
                        (row + self.start_line as usize + self.display_offset as usize) % 64;
                    let col = if self.segment_remap { x } else { WIDTH - 1 - x };
                    self.ram[ram_row / 8][col] & (1 << (ram_row % 8)) != 0
                };
                if on != self.inverted {
                    let mut page = *frame.page(y / 8);
                    page[x] |= 1 << (y % 8);
                    frame.set_page(y / 8, &page);
                }
            }
        }
        frame
    }

    fn command(&mut self, cmd: &[u8]) {
        let c = cmd[0];
        match c {
            0xae => self.display_on = false,
            0xaf => {
                if !self.charge_pump {
                    self.errors.push("display on without charge pump".into());
                }
                self.display_on = true
            }
            0x81 => self.contrast = cmd[1],
            0x8d => self.charge_pump = cmd[1] & 0x04 != 0,
            0x20 => {
                self.addressing = match cmd[1] & 3 {
                    0 => Addressing::Horizontal,
                    1 => Addressing::Vertical,
                    2 => Addressing::Page,
                    _ => {
                        self.errors.push("invalid addressing mode".into());
                        self.addressing
                    }
                }
            }
            0x21 => {
                self.col_start = cmd[1] & 0x7f;
                self.col_end = cmd[2] & 0x7f;
                self.col = self.col_start;
            }
            0x22 => {
                self.page_start = cmd[1] & 7;
                self.page_end = cmd[2] & 7;
                self.page = self.page_start;
            }
            0xa0 => self.segment_remap = false,
            0xa1 => self.segment_remap = true,
            0xc0 => self.com_scan_dec = false,
            0xc8 => self.com_scan_dec = true,
            0xa4 => self.entire_on = false,
            0xa5 => self.entire_on = true,
            0xa6 => self.inverted = false,
            0xa7 => self.inverted = true,
            0xa8 => {
                if cmd[1] < 15 {
                    self.errors.push("invalid multiplex ratio".into());
                } else {
                    self.multiplex = cmd[1] & 0x3f;
                }
            }
            0xd3 => self.display_offset = cmd[1] & 0x3f,
            0x40..=0x7f => self.start_line = c & 0x3f,
            0xb0..=0xb7 => self.page = c & 7,
            0x00..=0x0f => self.col = (self.col & 0xf0) | (c & 0x0f),
            0x10..=0x1f => self.col = (self.col & 0x0f) | ((c & 0x07) << 4),
            // Timing, pre-charge, VCOMH, COM pins, scrolling, NOP: accepted.
            _ => {}
        }
    }

    fn data(&mut self, byte: u8) {
        self.data_bytes += 1;
        self.ram[self.page as usize & 7][self.col as usize & 0x7f] = byte;
        match self.addressing {
            Addressing::Horizontal => {
                if self.col >= self.col_end {
                    self.col = self.col_start;
                    self.page = if self.page >= self.page_end {
                        self.page_start
                    } else {
                        self.page + 1
                    };
                } else {
                    self.col += 1;
                }
            }
            Addressing::Vertical => {
                if self.page >= self.page_end {
                    self.page = self.page_start;
                    self.col = if self.col >= self.col_end {
                        self.col_start
                    } else {
                        self.col + 1
                    };
                } else {
                    self.page += 1;
                }
            }
            Addressing::Page => {
                if self.col < 127 {
                    self.col += 1;
                } else {
                    self.col = 0;
                }
            }
        }
    }

    fn command_byte(&mut self, byte: u8) {
        self.pending.push(byte);
        match argument_count(self.pending[0]) {
            Some(n) if self.pending.len() > n => {
                let cmd = std::mem::take(&mut self.pending);
                self.command(&cmd);
            }
            Some(_) => {}
            None => {
                self.errors
                    .push(format!("unknown command {:#04x}", self.pending[0]));
                self.pending.clear();
            }
        }
    }
}

impl I2cTarget for Ssd1306Model {
    fn responds_to(&self, address: u8) -> bool {
        self.connected && address == self.address
    }

    fn start(&mut self, read: bool, _now: u64) -> bool {
        self.stream = Stream::Control;
        if read {
            // Status reads are not used by the firmware.
            self.errors.push("read from display".into());
        }
        true
    }

    fn write(&mut self, byte: u8, _now: u64) -> bool {
        match self.stream {
            Stream::Control => {
                let continuous = byte & 0x80 == 0;
                if byte & 0x3f != 0 {
                    self.errors.push(format!("bad control byte {byte:#04x}"));
                }
                self.stream = if byte & 0x40 != 0 {
                    Stream::Data { continuous }
                } else {
                    Stream::Commands { continuous }
                };
            }
            Stream::Commands { continuous } => {
                self.command_byte(byte);
                if !continuous {
                    self.stream = Stream::Control;
                }
            }
            Stream::Data { continuous } => {
                self.data(byte);
                if !continuous {
                    self.stream = Stream::Control;
                }
            }
        }
        true
    }

    fn read(&mut self, _now: u64) -> u8 {
        if self.is_lit() {
            0x00
        } else {
            0x40
        }
    }

    fn stop(&mut self, _now: u64) {
        if !self.pending.is_empty() {
            self.errors
                .push(format!("incomplete command {:02x?}", self.pending));
            self.pending.clear();
        }
        self.stream = Stream::Control;
    }
}
