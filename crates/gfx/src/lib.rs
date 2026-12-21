//! A small, dependency-free 1-bit graphics library for monochrome displays.
//!
//! * [`Canvas`] is the drawing target. [`MonoFrame`] implements it with the
//!   page-major memory layout of SSD1306-style controllers, so a frame can be
//!   sent to the display without conversion.
//! * [`draw`] has the primitives: lines, rectangles, rounded rectangles,
//!   circles, triangles and images.
//! * [`font`] and [`text`] render proportional bitmap fonts; [`fonts`] has the
//!   fonts used by the thermostat.
//! * [`Clip`] restricts drawing to a rectangle, which widgets use to keep
//!   long text inside their bounds.
#![no_std]

pub mod draw;
pub mod font;
pub mod fonts;
mod frame;
mod geometry;
pub mod image;
pub mod text;

pub use frame::{Frame, MonoFrame};
pub use geometry::{Point, Rect, Size};

/// What a drawing operation does to each pixel it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// Turns the pixel on (lit).
    On,
    /// Turns the pixel off (dark).
    Off,
    /// Flips the pixel.
    Invert,
}

impl Color {
    /// The color that draws the opposite of this one; `Invert` stays `Invert`.
    pub fn inverse(self) -> Color {
        match self {
            Color::On => Color::Off,
            Color::Off => Color::On,
            Color::Invert => Color::Invert,
        }
    }

    /// Applies this color to a pixel's current value.
    pub fn apply(self, current: bool) -> bool {
        match self {
            Color::On => true,
            Color::Off => false,
            Color::Invert => !current,
        }
    }
}

/// A surface that can be drawn on. Coordinates outside the surface are
/// clipped silently, so callers never need to bounds-check.
///
/// Only [`Canvas::size`], [`Canvas::set_pixel`] and [`Canvas::pixel`] must be
/// implemented; the span methods have default implementations that
/// implementors may override with faster ones.
pub trait Canvas {
    /// The size of the surface in pixels.
    fn size(&self) -> Size;

    /// Sets one pixel. Out-of-range coordinates are ignored.
    fn set_pixel(&mut self, x: i32, y: i32, color: Color);

    /// Whether the pixel is lit. Out-of-range coordinates read as off.
    fn pixel(&self, x: i32, y: i32) -> bool;

    /// The whole surface as a rectangle.
    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.size().width, self.size().height)
    }

    /// Draws a horizontal span of `width` pixels starting at (`x`, `y`).
    fn hline(&mut self, x: i32, y: i32, width: i32, color: Color) {
        for i in 0..width.max(0) {
            self.set_pixel(x + i, y, color);
        }
    }

    /// Draws a vertical span of `height` pixels starting at (`x`, `y`).
    fn vline(&mut self, x: i32, y: i32, height: i32, color: Color) {
        for i in 0..height.max(0) {
            self.set_pixel(x, y + i, color);
        }
    }

    /// Fills a rectangle.
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        let r = rect.intersection(self.bounds());
        for y in r.y..r.bottom() {
            self.hline(r.x, y, r.width, color);
        }
    }

    /// Fills the whole surface.
    fn clear(&mut self, color: Color) {
        let b = self.bounds();
        self.fill_rect(b, color);
    }
}

/// A view of a canvas that only lets drawing through inside `clip`.
#[derive(Debug)]
pub struct Clip<'a, C: Canvas + ?Sized> {
    canvas: &'a mut C,
    clip: Rect,
}

impl<'a, C: Canvas + ?Sized> Clip<'a, C> {
    /// Restricts drawing on `canvas` to `clip` (intersected with its bounds).
    pub fn new(canvas: &'a mut C, clip: Rect) -> Self {
        let clip = clip.intersection(canvas.bounds());
        Clip { canvas, clip }
    }
}

impl<C: Canvas + ?Sized> Canvas for Clip<'_, C> {
    fn size(&self) -> Size {
        self.canvas.size()
    }

    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if self.clip.contains(Point::new(x, y)) {
            self.canvas.set_pixel(x, y, color);
        }
    }

    fn pixel(&self, x: i32, y: i32) -> bool {
        self.canvas.pixel(x, y)
    }

    fn bounds(&self) -> Rect {
        self.clip
    }

    fn hline(&mut self, x: i32, y: i32, width: i32, color: Color) {
        if y < self.clip.y || y >= self.clip.bottom() {
            return;
        }
        let x0 = x.max(self.clip.x);
        let x1 = (x + width).min(self.clip.right());
        if x1 > x0 {
            self.canvas.hline(x0, y, x1 - x0, color);
        }
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        let r = rect.intersection(self.clip);
        if !r.is_empty() {
            self.canvas.fill_rect(r, color);
        }
    }
}
