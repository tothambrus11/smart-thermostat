//! Drawing helpers shared by the screens.

use thermo_gfx::draw;
use thermo_gfx::fonts::{MEDIUM, MEDIUM_BOLD, SMALL};
use thermo_gfx::image::Image;
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{Canvas, Color, Point, Rect};

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;
/// Height of the inverted title bar of menus and editors.
pub const TITLE_HEIGHT: i32 = 12;

/// An inverted title bar across the top.
pub fn title_bar<C: Canvas + ?Sized>(c: &mut C, title: &str) {
    c.fill_rect(Rect::new(0, 0, WIDTH, TITLE_HEIGHT), Color::On);
    draw_text_in(
        c,
        &MEDIUM_BOLD,
        Rect::new(2, 0, WIDTH - 4, TITLE_HEIGHT),
        title,
        Align::Center,
        Color::Off,
    );
}

/// A one-line hint along the bottom edge.
pub fn hint<C: Canvas + ?Sized>(c: &mut C, text: &str) {
    draw_text_in(
        c,
        &SMALL,
        Rect::new(0, HEIGHT - 9, WIDTH, 9),
        text,
        Align::Center,
        Color::On,
    );
}

/// A message box over whatever is on screen.
pub fn toast<C: Canvas + ?Sized>(c: &mut C, text: &str) {
    let width = (MEDIUM.text_width(text) + 12).min(WIDTH - 2);
    let r = Rect::new((WIDTH - width) / 2, HEIGHT - 22, width, 18);
    draw::fill_round_rect(c, r, 3, Color::Off);
    draw::round_rect(c, r, 3, Color::On);
    draw::round_rect(c, r.inset(1), 2, Color::On);
    draw_text_in(c, &MEDIUM, r.inset(3), text, Align::Center, Color::On);
}

/// A horizontal bar filled `done` / `total`.
pub fn progress<C: Canvas + ?Sized>(c: &mut C, r: Rect, done: u64, total: u64) {
    draw::rect(c, r, Color::On);
    let inner = r.inset(2);
    let filled = (inner.width as u64 * done.min(total))
        .checked_div(total)
        .map_or(inner.width, |w| w as i32);
    c.fill_rect(Rect::new(inner.x, inner.y, filled, inner.height), Color::On);
}

/// A push button; the selected one is filled.
pub fn button<C: Canvas + ?Sized>(c: &mut C, r: Rect, label: &str, selected: bool) {
    if selected {
        draw::fill_round_rect(c, r, 3, Color::On);
        draw_text_in(c, &MEDIUM_BOLD, r, label, Align::Center, Color::Off);
    } else {
        draw::round_rect(c, r, 3, Color::On);
        draw_text_in(c, &MEDIUM, r, label, Align::Center, Color::On);
    }
}

/// An icon with its top-left corner at `at`.
pub fn icon<C: Canvas + ?Sized>(c: &mut C, image: &Image, at: Point, color: Color) {
    draw::image(c, image, at, color);
}

/// Text in `font` drawn into `r` with a filled background when `highlight`.
pub fn field<C: Canvas + ?Sized>(
    c: &mut C,
    font: &thermo_gfx::font::Font,
    r: Rect,
    text: &str,
    highlight: bool,
) {
    if highlight {
        c.fill_rect(r, Color::On);
        draw_text_in(c, font, r, text, Align::Center, Color::Off);
    } else {
        draw_text_in(c, font, r, text, Align::Center, Color::On);
    }
}
