//! 1-bit images (icons).

/// A 1-bit image stored row by row, each row padded to whole bytes, most
/// significant bit first (the layout of the classic XBM/"Adafruit" bitmaps
/// but MSB-first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u8,
    pub height: u8,
    pub data: &'static [u8],
}

impl Image {
    /// Bytes per row.
    pub const fn stride(&self) -> usize {
        (self.width as usize).div_ceil(8)
    }

    /// Whether the pixel at (`x`, `y`) is set. Out-of-range reads as unset.
    pub fn pixel(&self, x: u32, y: u32) -> bool {
        if x >= self.width as u32 || y >= self.height as u32 {
            return false;
        }
        let byte = self
            .data
            .get(y as usize * self.stride() + x as usize / 8)
            .copied()
            .unwrap_or(0);
        byte & (0x80 >> (x % 8)) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_msb_first_rows() {
        static DATA: [u8; 4] = [0b1000_0000, 0b0100_0000, 0b0000_0000, 0b1000_0000];
        let img = Image {
            width: 10,
            height: 2,
            data: &DATA,
        };
        assert_eq!(img.stride(), 2);
        assert!(img.pixel(0, 0));
        assert!(img.pixel(9, 0));
        assert!(!img.pixel(1, 0));
        assert!(img.pixel(8, 1));
        assert!(!img.pixel(10, 0));
        assert!(!img.pixel(0, 2));
    }
}
