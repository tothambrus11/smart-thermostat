//! Proportional 1-bit bitmap fonts.

/// One character of a [`Font`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// The Unicode scalar value.
    pub code: u32,
    /// How far the pen moves after drawing this glyph.
    pub advance: u8,
    /// Where the first ink column is drawn, relative to the pen.
    pub x_offset: i8,
    /// Number of ink columns stored in the bitmap.
    pub width: u8,
    /// Index of the glyph's first column in [`Font::bitmap`].
    pub offset: u16,
}

/// A proportional bitmap font. Every glyph is `height` rows tall; columns are
/// stored one after another, each `ceil(height / 8)` bytes with the least
/// significant bit at the top (the same orientation as the display's pages).
#[derive(Debug)]
pub struct Font {
    /// Rows per line of text, without extra line spacing.
    pub height: u8,
    /// Row of the baseline, from the top of the line.
    pub baseline: u8,
    /// Glyphs sorted by `code`.
    pub glyphs: &'static [Glyph],
    pub bitmap: &'static [u8],
}

impl Font {
    /// Bytes per glyph column.
    pub const fn stride(&self) -> usize {
        (self.height as usize).div_ceil(8)
    }

    /// The glyph for `ch`, if the font has one.
    pub fn glyph(&self, ch: char) -> Option<&Glyph> {
        let code = ch as u32;
        self.glyphs
            .binary_search_by_key(&code, |g| g.code)
            .ok()
            .map(|i| &self.glyphs[i])
    }

    /// The glyph used for `ch`: its own, or '?' for characters the font
    /// lacks. `None` only if the font has neither.
    pub fn glyph_or_fallback(&self, ch: char) -> Option<&Glyph> {
        self.glyph(ch).or_else(|| self.glyph('?'))
    }

    /// Whether the glyph's pixel at (`col`, `row`) is set; `col` counts ink
    /// columns from 0.
    pub fn glyph_pixel(&self, glyph: &Glyph, col: u32, row: u32) -> bool {
        if col >= glyph.width as u32 || row >= self.height as u32 {
            return false;
        }
        let index = glyph.offset as usize + col as usize * self.stride() + row as usize / 8;
        self.bitmap
            .get(index)
            .is_some_and(|b| b & (1 << (row % 8)) != 0)
    }

    /// The width in pixels of `text` drawn in this font.
    pub fn text_width(&self, text: &str) -> i32 {
        text.chars()
            .map(|ch| self.glyph_or_fallback(ch).map_or(0, |g| g.advance as i32))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use crate::fonts;

    #[test]
    fn every_font_has_printable_ascii_sorted() {
        for font in [&fonts::SMALL, &fonts::MEDIUM, &fonts::MEDIUM_BOLD] {
            for c in ' '..='~' {
                assert!(font.glyph(c).is_some(), "missing {c:?}");
            }
            assert!(font.glyph('°').is_some());
            assert!(font.glyphs.windows(2).all(|w| w[0].code < w[1].code));
        }
    }

    #[test]
    fn glyph_bitmaps_stay_inside_the_bitmap() {
        for font in [
            &fonts::SMALL,
            &fonts::MEDIUM,
            &fonts::MEDIUM_BOLD,
            &fonts::LARGE,
        ] {
            for g in font.glyphs {
                let end = g.offset as usize + g.width as usize * font.stride();
                assert!(end <= font.bitmap.len(), "glyph {:#x}", g.code);
                assert!(font.baseline <= font.height);
            }
        }
    }

    #[test]
    fn large_font_has_the_digits() {
        for c in "0123456789.-°C:".chars() {
            assert!(fonts::LARGE.glyph(c).is_some(), "missing {c:?}");
        }
        assert!(fonts::LARGE.glyph('x').is_none());
    }

    #[test]
    fn missing_glyphs_fall_back_to_question_mark() {
        let q = fonts::SMALL.glyph('?').unwrap();
        assert_eq!(fonts::SMALL.glyph_or_fallback('€'), Some(q));
        assert_eq!(fonts::SMALL.text_width("€"), q.advance as i32);
    }

    #[test]
    fn width_is_sum_of_advances() {
        let f = &fonts::MEDIUM;
        let w = f.text_width("Ab");
        assert_eq!(
            w,
            f.glyph('A').unwrap().advance as i32 + f.glyph('b').unwrap().advance as i32
        );
        assert_eq!(f.text_width(""), 0);
    }

    #[test]
    fn letters_have_ink() {
        let f = &fonts::MEDIUM;
        let g = f.glyph('H').unwrap();
        let ink = (0..g.width as u32).flat_map(|c| (0..f.height as u32).map(move |r| (c, r)));
        assert!(ink.filter(|&(c, r)| f.glyph_pixel(g, c, r)).count() > 10);
        assert!(!f.glyph_pixel(g, 99, 0));
    }
}
