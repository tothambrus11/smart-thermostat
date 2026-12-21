//! Text layout and rendering, and a fixed-capacity string buffer for
//! formatting without an allocator.

use crate::font::Font;
use crate::{Canvas, Color, Point, Rect};

/// Horizontal alignment of text within a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Draws one character with the top of its line at `at`; returns its advance.
/// Only set glyph pixels are drawn (transparent background).
pub fn draw_char<C: Canvas + ?Sized>(
    c: &mut C,
    font: &Font,
    at: Point,
    ch: char,
    color: Color,
) -> i32 {
    let Some(glyph) = font.glyph_or_fallback(ch) else {
        return 0;
    };
    for col in 0..glyph.width as u32 {
        for row in 0..font.height as u32 {
            if font.glyph_pixel(glyph, col, row) {
                c.set_pixel(
                    at.x + glyph.x_offset as i32 + col as i32,
                    at.y + row as i32,
                    color,
                );
            }
        }
    }
    glyph.advance as i32
}

/// Draws `text` with the top-left of its first line at `at`; returns the x
/// coordinate after the last character.
pub fn draw_text<C: Canvas + ?Sized>(
    c: &mut C,
    font: &Font,
    at: Point,
    text: &str,
    color: Color,
) -> i32 {
    let mut x = at.x;
    for ch in text.chars() {
        x += draw_char(c, font, Point::new(x, at.y), ch, color);
    }
    x
}

/// Draws `text` aligned horizontally inside `area` and centered vertically.
/// Text wider than the box is clipped to it.
pub fn draw_text_in<C: Canvas + ?Sized>(
    c: &mut C,
    font: &Font,
    area: Rect,
    text: &str,
    align: Align,
    color: Color,
) {
    let width = font.text_width(text);
    // Text too wide for the box starts at its left edge and is cut on the right.
    let align = if width > area.width {
        Align::Left
    } else {
        align
    };
    // A glyph may start left of its pen position (the "V" of some fonts):
    // move the text right by that much, so the box does not clip its ink.
    let left_bearing = text
        .chars()
        .next()
        .and_then(|ch| font.glyph_or_fallback(ch))
        .map_or(0, |g| (-(g.x_offset as i32)).max(0));
    let x = match align {
        Align::Left => area.x + left_bearing,
        Align::Center => area.x + (area.width - width) / 2,
        Align::Right => area.right() - width,
    };
    let y = area.y + (area.height - font.height as i32) / 2;
    let mut clipped = crate::Clip::new(c, area);
    draw_text(&mut clipped, font, Point::new(x, y), text, color);
}

/// The longest prefix of `text` (on a character boundary) that fits in
/// `max_width` pixels.
pub fn fit<'a>(font: &Font, text: &'a str, max_width: i32) -> &'a str {
    let mut width = 0;
    for (i, ch) in text.char_indices() {
        width += font.glyph_or_fallback(ch).map_or(0, |g| g.advance as i32);
        if width > max_width {
            return &text[..i];
        }
    }
    text
}

/// A string of at most `N` bytes that implements [`core::fmt::Write`], so
/// `write!` can format into it without allocating. Text beyond the capacity
/// is dropped at a character boundary, never splitting a character.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TextBuf<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> TextBuf<N> {
    pub const fn new() -> Self {
        TextBuf {
            bytes: [0; N],
            len: 0,
        }
    }

    pub fn as_str(&self) -> &str {
        // Only whole UTF-8 characters are ever copied in.
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Appends as much of `s` as fits; returns whether all of it did.
    pub fn push_str(&mut self, s: &str) -> bool {
        for ch in s.chars() {
            let mut tmp = [0u8; 4];
            let encoded = ch.encode_utf8(&mut tmp);
            if self.len + encoded.len() > N {
                return false;
            }
            self.bytes[self.len..self.len + encoded.len()].copy_from_slice(encoded.as_bytes());
            self.len += encoded.len();
        }
        true
    }
}

impl<const N: usize> Default for TextBuf<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> core::fmt::Write for TextBuf<N> {
    /// Never fails: text that does not fit is dropped, which suits a display
    /// that could not show it anyway.
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_str(s);
        Ok(())
    }
}

impl<const N: usize> core::fmt::Debug for TextBuf<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> core::ops::Deref for TextBuf<N> {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fonts, Frame};
    use core::fmt::Write;

    #[test]
    fn draw_text_advances_by_text_width() {
        let mut f = Frame::new();
        let end = draw_text(&mut f, &fonts::MEDIUM, Point::new(3, 0), "Hello", Color::On);
        assert_eq!(end, 3 + fonts::MEDIUM.text_width("Hello"));
        assert!(f.lit_pixels() > 20);
    }

    #[test]
    fn text_on_inverted_background_clears_pixels() {
        let mut f = Frame::new();
        f.fill_rect(Rect::new(0, 0, 60, 12), Color::On);
        let before = f.lit_pixels();
        draw_text(&mut f, &fonts::MEDIUM, Point::new(1, 0), "Menu", Color::Off);
        assert!(f.lit_pixels() < before);
    }

    #[test]
    fn aligned_text_stays_inside_its_box() {
        for align in [Align::Left, Align::Center, Align::Right] {
            let mut f = Frame::new();
            let area = Rect::new(10, 10, 40, 14);
            draw_text_in(
                &mut f,
                &fonts::MEDIUM,
                area,
                "Much too long to fit",
                align,
                Color::On,
            );
            for y in 0..64 {
                for x in 0..128 {
                    if f.pixel(x, y) {
                        assert!(
                            area.contains(Point::new(x, y)),
                            "{align:?} leaked at {x},{y}"
                        );
                    }
                }
            }
            assert!(f.lit_pixels() > 0);
        }
    }

    #[test]
    fn left_aligned_text_keeps_ink_left_of_the_pen() {
        // MEDIUM's "V" starts a column left of its pen position.
        assert!(fonts::MEDIUM.glyph('V').unwrap().x_offset < 0);
        let area = Rect::new(2, 0, 80, 12);
        let mut clipped = Frame::new();
        draw_text_in(
            &mut clipped,
            &fonts::MEDIUM,
            area,
            "Version",
            Align::Left,
            Color::On,
        );
        let mut free = Frame::new();
        draw_text(
            &mut free,
            &fonts::MEDIUM,
            Point::new(5, 0),
            "Version",
            Color::On,
        );
        assert_eq!(clipped.lit_pixels(), free.lit_pixels());
        let leftmost = (0..128).find(|&x| (0..12).any(|y| clipped.pixel(x, y)));
        assert_eq!(leftmost, Some(2));
    }

    #[test]
    fn right_alignment_ends_at_the_right_edge() {
        let mut f = Frame::new();
        draw_text_in(
            &mut f,
            &fonts::MEDIUM,
            Rect::new(0, 0, 100, 12),
            "8",
            Align::Right,
            Color::On,
        );
        let rightmost = (0..128)
            .rev()
            .find(|&x| (0..12).any(|y| f.pixel(x, y)))
            .unwrap();
        assert!((95..100).contains(&rightmost), "{rightmost}");
    }

    #[test]
    fn fit_cuts_at_character_boundaries() {
        let font = &fonts::MEDIUM;
        let s = "°°°°°°°°°°";
        let cut = fit(font, s, 20);
        assert!(font.text_width(cut) <= 20);
        assert!(cut.len() < s.len());
        assert_eq!(fit(font, "abc", 1000), "abc");
        assert_eq!(fit(font, "abc", 0), "");
    }

    #[test]
    fn text_buf_formats_and_truncates_whole_characters() {
        let mut b: TextBuf<5> = TextBuf::new();
        write!(b, "{}°", 21).unwrap();
        assert_eq!(b.as_str(), "21°");
        write!(b, "°").unwrap();
        assert_eq!(b.as_str(), "21°", "a 2-byte char does not fit in 1 byte");
        assert_eq!(b.len(), 4);
        b.clear();
        assert!(b.is_empty());
        assert!(!b.push_str("abcdefg"));
        assert_eq!(&*b, "abcde");
    }
}
