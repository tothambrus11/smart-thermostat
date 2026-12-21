//! Frame buffers in the page-major layout of SSD1306-style controllers.

use crate::{Canvas, Color, Rect, Size};

/// A 1-bit frame buffer `W` pixels wide and `PAGES * 8` pixels high.
///
/// Memory is organised like the display's RAM: `PAGES` pages of 8 rows; each
/// byte is one column of a page with the least significant bit at the top.
/// [`MonoFrame::page`] is therefore exactly what the controller expects.
#[derive(Clone, PartialEq, Eq)]
pub struct MonoFrame<const W: usize, const PAGES: usize> {
    pages: [[u8; W]; PAGES],
}

/// The 128×64 frame of the thermostat's display.
pub type Frame = MonoFrame<128, 8>;

impl<const W: usize, const PAGES: usize> MonoFrame<W, PAGES> {
    pub const WIDTH: usize = W;
    pub const HEIGHT: usize = PAGES * 8;

    /// A frame with every pixel off.
    pub const fn new() -> Self {
        MonoFrame {
            pages: [[0; W]; PAGES],
        }
    }

    /// The bytes of one page (8 rows), in display RAM order.
    pub fn page(&self, page: usize) -> &[u8; W] {
        &self.pages[page]
    }

    /// Replaces one page from raw display RAM bytes.
    pub fn set_page(&mut self, page: usize, bytes: &[u8; W]) {
        self.pages[page] = *bytes;
    }

    /// All pages, top to bottom.
    pub fn pages(&self) -> &[[u8; W]; PAGES] {
        &self.pages
    }

    /// Number of lit pixels; handy in tests.
    pub fn lit_pixels(&self) -> u32 {
        self.pages.iter().flatten().map(|b| b.count_ones()).sum()
    }

    /// Whether the given column range of a page differs from `other`.
    pub fn page_differs(&self, other: &Self, page: usize) -> bool {
        self.pages[page] != other.pages[page]
    }

    fn in_bounds(x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < W && (y as usize) < PAGES * 8
    }
}

impl<const W: usize, const PAGES: usize> Default for MonoFrame<W, PAGES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const W: usize, const PAGES: usize> core::fmt::Debug for MonoFrame<W, PAGES> {
    /// Shows the frame as ASCII art, one line per row.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        writeln!(f, "MonoFrame {}x{}", W, PAGES * 8)?;
        for y in 0..(PAGES * 8) as i32 {
            for x in 0..W as i32 {
                f.write_str(if self.pixel(x, y) { "#" } else { "." })?;
            }
            f.write_str("\n")?;
        }
        Ok(())
    }
}

impl<const W: usize, const PAGES: usize> Canvas for MonoFrame<W, PAGES> {
    fn size(&self) -> Size {
        Size::new(W as i32, (PAGES * 8) as i32)
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !Self::in_bounds(x, y) {
            return;
        }
        let byte = &mut self.pages[y as usize / 8][x as usize];
        let mask = 1u8 << (y as usize % 8);
        match color {
            Color::On => *byte |= mask,
            Color::Off => *byte &= !mask,
            Color::Invert => *byte ^= mask,
        }
    }

    fn pixel(&self, x: i32, y: i32) -> bool {
        Self::in_bounds(x, y)
            && self.pages[y as usize / 8][x as usize] & (1 << (y as usize % 8)) != 0
    }

    fn vline(&mut self, x: i32, y: i32, height: i32, color: Color) {
        self.fill_rect(Rect::new(x, y, 1, height), color);
    }

    /// Fills whole bytes at once: one masked operation per column and page.
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        let r = rect.intersection(self.bounds());
        if r.is_empty() {
            return;
        }
        let first_page = r.y as usize / 8;
        let last_page = (r.bottom() as usize - 1) / 8;
        for (page, bytes) in self
            .pages
            .iter_mut()
            .enumerate()
            .take(last_page + 1)
            .skip(first_page)
        {
            let top = (page * 8) as i32;
            let from = (r.y - top).max(0) as u32;
            let to = (r.bottom() - top).min(8) as u32;
            let mask = (((1u16 << to) - 1) as u8) & !(((1u16 << from) - 1) as u8);
            for byte in &mut bytes[r.x as usize..r.right() as usize] {
                match color {
                    Color::On => *byte |= mask,
                    Color::Off => *byte &= !mask,
                    Color::Invert => *byte ^= mask,
                }
            }
        }
    }

    fn hline(&mut self, x: i32, y: i32, width: i32, color: Color) {
        self.fill_rect(Rect::new(x, y, width, 1), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_read_pixels_in_page_layout() {
        let mut f = Frame::new();
        f.set_pixel(3, 9, Color::On);
        assert!(f.pixel(3, 9));
        assert_eq!(f.page(1)[3], 0b0000_0010);
        f.set_pixel(3, 9, Color::Invert);
        assert!(!f.pixel(3, 9));
    }

    #[test]
    fn out_of_bounds_is_ignored() {
        let mut f = Frame::new();
        f.set_pixel(-1, 0, Color::On);
        f.set_pixel(128, 0, Color::On);
        f.set_pixel(0, 64, Color::On);
        assert_eq!(f.lit_pixels(), 0);
        assert!(!f.pixel(-5, -5));
    }

    #[test]
    fn fill_rect_matches_pixelwise_fill() {
        for (x, y, w, h) in [
            (0, 0, 128, 64),
            (3, 5, 10, 1),
            (7, 6, 4, 12),
            (-4, 60, 20, 10),
            (1, 8, 1, 8),
        ] {
            let mut fast = Frame::new();
            fast.fill_rect(Rect::new(x, y, w, h), Color::On);
            let mut slow = Frame::new();
            for yy in y..y + h {
                for xx in x..x + w {
                    slow.set_pixel(xx, yy, Color::On);
                }
            }
            assert_eq!(fast, slow, "rect {x},{y} {w}x{h}");
        }
    }

    #[test]
    fn invert_fill_twice_restores() {
        let mut f = Frame::new();
        f.set_pixel(10, 10, Color::On);
        let before = f.clone();
        f.fill_rect(Rect::new(5, 3, 20, 20), Color::Invert);
        assert!(!f.pixel(10, 10));
        f.fill_rect(Rect::new(5, 3, 20, 20), Color::Invert);
        assert_eq!(f, before);
    }

    #[test]
    fn clear_turns_everything_off() {
        let mut f = Frame::new();
        f.clear(Color::On);
        assert_eq!(f.lit_pixels(), 128 * 64);
        f.clear(Color::Off);
        assert_eq!(f.lit_pixels(), 0);
    }
}
