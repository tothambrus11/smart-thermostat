//! Reading the emulated screen: finding text rendered in the firmware's
//! fonts, in normal or inverted colours.

use thermo_gfx::font::Font;
use thermo_gfx::fonts::{LARGE, MEDIUM, MEDIUM_BOLD, SMALL};
use thermo_gfx::text::draw_text;
use thermo_gfx::{Canvas, Color, Frame, Point, Size};

/// Where a text was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextMatch {
    pub x: i32,
    pub y: i32,
    /// Dark text on a lit background (a selected row, a title bar).
    pub inverted: bool,
    pub font: &'static str,
}

/// Margin around rendered text, for glyphs that reach past their box.
const MARGIN: i32 = 2;

struct Bitmap {
    width: i32,
    height: i32,
    bits: Vec<bool>,
}

impl Canvas for Bitmap {
    fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            let i = (y * self.width + x) as usize;
            self.bits[i] = color.apply(self.bits[i]);
        }
    }

    fn pixel(&self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x)
            && (0..self.height).contains(&y)
            && self.bits[(y * self.width + x) as usize]
    }
}

/// Finds `text` drawn in `font`. The text's box must show exactly the
/// glyphs: ink where the font has ink, background elsewhere.
pub fn find_text(frame: &Frame, font: &Font, text: &str) -> Option<(i32, i32, bool)> {
    // A font without some of the characters cannot have drawn the text.
    if text.is_empty() || text.chars().any(|ch| font.glyph(ch).is_none()) {
        return None;
    }
    let width = font.text_width(text);
    let height = font.height as i32;
    let mut bitmap = Bitmap {
        width: width + 2 * MARGIN,
        height,
        bits: vec![false; ((width + 2 * MARGIN) * height) as usize],
    };
    draw_text(&mut bitmap, font, Point::new(MARGIN, 0), text, Color::On);
    let mut ink = Vec::new();
    let mut background = Vec::new();
    for y in 0..height {
        for x in 0..bitmap.width {
            if bitmap.pixel(x, y) {
                ink.push((x - MARGIN, y));
            } else if (MARGIN..MARGIN + width).contains(&x) {
                background.push((x - MARGIN, y));
            }
        }
    }
    let size = frame.size();
    for inverted in [false, true] {
        for y in 0..=size.height - height {
            for x in -MARGIN..=size.width - width {
                let lit = !inverted;
                let ok = ink
                    .iter()
                    .all(|&(dx, dy)| frame.pixel(x + dx, y + dy) == lit)
                    && background
                        .iter()
                        .all(|&(dx, dy)| frame.pixel(x + dx, y + dy) != lit);
                if ok {
                    return Some((x, y, inverted));
                }
            }
        }
    }
    None
}

/// Finds `text` in any of the firmware's fonts.
pub fn find(frame: &Frame, text: &str) -> Option<TextMatch> {
    let fonts: [(&'static str, &Font); 4] = [
        ("large", &LARGE),
        ("medium-bold", &MEDIUM_BOLD),
        ("medium", &MEDIUM),
        ("small", &SMALL),
    ];
    fonts.iter().find_map(|&(name, font)| {
        find_text(frame, font, text).map(|(x, y, inverted)| TextMatch {
            x,
            y,
            inverted,
            font: name,
        })
    })
}

/// The frame as ASCII art ('#' lit), one line per row.
pub fn ascii(frame: &Frame) -> String {
    format!("{frame:?}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use thermo_gfx::text::draw_text_in;
    use thermo_gfx::text::Align;
    use thermo_gfx::Rect;

    #[test]
    fn finds_plain_and_inverted_text() {
        let mut f = Frame::new();
        draw_text(&mut f, &MEDIUM, Point::new(10, 20), "Schedule", Color::On);
        f.fill_rect(Rect::new(0, 40, 128, 12), Color::On);
        draw_text_in(
            &mut f,
            &MEDIUM,
            Rect::new(0, 40, 128, 12),
            "Back",
            Align::Left,
            Color::Off,
        );
        assert_eq!(find_text(&f, &MEDIUM, "Schedule"), Some((10, 20, false)));
        assert_eq!(find(&f, "Back").map(|m| m.inverted), Some(true));
        assert_eq!(find(&f, "Schedules"), None);
        assert_eq!(find(&f, "Sched").map(|m| (m.x, m.y)), Some((10, 20)));
        // The large font has digits only: a blank area is not "Back".
        assert_eq!(find_text(&Frame::new(), &LARGE, "Back"), None);
    }
}
