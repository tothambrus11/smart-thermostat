//! Drawing primitives. Every function clips to the canvas.

use crate::image::Image;
use crate::{Canvas, Color, Point, Rect};

/// Draws a straight line from `a` to `b` (inclusive) with Bresenham's
/// algorithm.
pub fn line<C: Canvas + ?Sized>(c: &mut C, a: Point, b: Point, color: Color) {
    if a.y == b.y {
        let x0 = a.x.min(b.x);
        c.hline(x0, a.y, (a.x - b.x).abs() + 1, color);
        return;
    }
    if a.x == b.x {
        let y0 = a.y.min(b.y);
        c.vline(a.x, y0, (a.y - b.y).abs() + 1, color);
        return;
    }
    let dx = (b.x - a.x).abs();
    let dy = -(b.y - a.y).abs();
    let sx = if a.x < b.x { 1 } else { -1 };
    let sy = if a.y < b.y { 1 } else { -1 };
    let mut err = dx + dy;
    let (mut x, mut y) = (a.x, a.y);
    loop {
        c.set_pixel(x, y, color);
        if x == b.x && y == b.y {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Draws the one-pixel outline of a rectangle.
pub fn rect<C: Canvas + ?Sized>(c: &mut C, r: Rect, color: Color) {
    if r.is_empty() {
        return;
    }
    c.hline(r.x, r.y, r.width, color);
    if r.height > 1 {
        c.hline(r.x, r.bottom() - 1, r.width, color);
    }
    if r.height > 2 {
        c.vline(r.x, r.y + 1, r.height - 2, color);
        if r.width > 1 {
            c.vline(r.right() - 1, r.y + 1, r.height - 2, color);
        }
    }
}

/// Draws a dotted horizontal line: every other pixel, starting at `x`.
pub fn dotted_hline<C: Canvas + ?Sized>(c: &mut C, x: i32, y: i32, width: i32, color: Color) {
    let mut i = 0;
    while i < width {
        c.set_pixel(x + i, y, color);
        i += 2;
    }
}

/// The horizontal extent of a rounded corner of `radius` at row `dy` from the
/// corner's tangent row (0 = the outermost row).
fn corner_inset(radius: i32, dy: i32) -> i32 {
    // Distance from the corner circle's center row.
    let ry = radius - dy;
    let mut x = 0;
    while (x + 1) * (x + 1) + ry * ry <= radius * radius + radius {
        x += 1;
    }
    radius - x
}

/// Fills a rectangle with rounded corners of `radius` pixels.
pub fn fill_round_rect<C: Canvas + ?Sized>(c: &mut C, r: Rect, radius: i32, color: Color) {
    if r.is_empty() {
        return;
    }
    let radius = radius.clamp(0, r.width.min(r.height) / 2);
    for dy in 0..r.height {
        let from_edge = dy.min(r.height - 1 - dy);
        let inset = if from_edge < radius {
            corner_inset(radius, from_edge)
        } else {
            0
        };
        c.hline(r.x + inset, r.y + dy, r.width - 2 * inset, color);
    }
}

/// Whether (`x`, `y`) is inside a rounded rectangle (`radius` already clamped).
fn in_round_rect(r: Rect, radius: i32, x: i32, y: i32) -> bool {
    if !r.contains(Point::new(x, y)) {
        return false;
    }
    let dy = y - r.y;
    let from_edge = dy.min(r.height - 1 - dy);
    let inset = if from_edge < radius {
        corner_inset(radius, from_edge)
    } else {
        0
    };
    x >= r.x + inset && x < r.right() - inset
}

/// Draws the outline of a rectangle with rounded corners: the pixels of the
/// filled shape that touch its outside.
pub fn round_rect<C: Canvas + ?Sized>(c: &mut C, r: Rect, radius: i32, color: Color) {
    if r.is_empty() {
        return;
    }
    let radius = radius.clamp(0, r.width.min(r.height) / 2);
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let inside = |x, y| in_round_rect(r, radius, x, y);
            if inside(x, y)
                && !(inside(x - 1, y) && inside(x + 1, y) && inside(x, y - 1) && inside(x, y + 1))
            {
                c.set_pixel(x, y, color);
            }
        }
    }
}

/// Draws the outline of a circle with the midpoint algorithm.
pub fn circle<C: Canvas + ?Sized>(c: &mut C, center: Point, radius: i32, color: Color) {
    if radius < 0 {
        return;
    }
    let (mut x, mut y, mut err) = (radius, 0, 1 - radius);
    while x >= y {
        let points = [
            (x, y),
            (y, x),
            (-y, x),
            (-x, y),
            (-x, -y),
            (-y, -x),
            (y, -x),
            (x, -y),
        ];
        for (i, &(px, py)) in points.iter().enumerate() {
            // On the axes and diagonals several octants share a pixel; draw it
            // once so that `Color::Invert` does not cancel itself out.
            if points[..i].contains(&(px, py)) {
                continue;
            }
            c.set_pixel(center.x + px, center.y + py, color);
        }
        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

/// Fills a circle.
pub fn fill_circle<C: Canvas + ?Sized>(c: &mut C, center: Point, radius: i32, color: Color) {
    if radius < 0 {
        return;
    }
    for dy in -radius..=radius {
        let mut dx = 0;
        while (dx + 1) * (dx + 1) + dy * dy <= radius * radius + radius {
            dx += 1;
        }
        c.hline(center.x - dx, center.y + dy, 2 * dx + 1, color);
    }
}

/// Fills a triangle given its three corners (scanline algorithm).
pub fn fill_triangle<C: Canvas + ?Sized>(c: &mut C, a: Point, b: Point, d: Point, color: Color) {
    let mut v = [a, b, d];
    v.sort_unstable_by_key(|p| p.y);
    let [p0, p1, p2] = v;
    if p0.y == p2.y {
        let x0 = p0.x.min(p1.x).min(p2.x);
        let x1 = p0.x.max(p1.x).max(p2.x);
        c.hline(x0, p0.y, x1 - x0 + 1, color);
        return;
    }
    // x on the edge from `p` to `q` at row `y`, rounded to nearest.
    let edge = |p: Point, q: Point, y: i32| -> i32 {
        if q.y == p.y {
            return p.x;
        }
        let num = (q.x - p.x) * (y - p.y);
        let den = q.y - p.y;
        p.x + (2 * num + den.signum() * den) / (2 * den)
    };
    for y in p0.y..=p2.y {
        let xa = edge(p0, p2, y);
        let xb = if y < p1.y {
            edge(p0, p1, y)
        } else {
            edge(p1, p2, y)
        };
        let (l, r) = if xa < xb { (xa, xb) } else { (xb, xa) };
        c.hline(l, y, r - l + 1, color);
    }
}

/// Draws an image with its top-left corner at `at`. Set image pixels are
/// drawn with `color`; unset pixels are left alone (transparent).
pub fn image<C: Canvas + ?Sized>(c: &mut C, img: &Image, at: Point, color: Color) {
    for y in 0..img.height as u32 {
        for x in 0..img.width as u32 {
            if img.pixel(x, y) {
                c.set_pixel(at.x + x as i32, at.y + y as i32, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;

    fn lit(f: &Frame) -> u32 {
        f.lit_pixels()
    }

    #[test]
    fn line_endpoints_are_inclusive_in_every_direction() {
        for (a, b) in [
            ((0, 0), (10, 3)),
            ((10, 3), (0, 0)),
            ((5, 0), (5, 9)),
            ((0, 9), (9, 0)),
            ((3, 3), (3, 3)),
        ] {
            let mut f = Frame::new();
            line(
                &mut f,
                Point::new(a.0, a.1),
                Point::new(b.0, b.1),
                Color::On,
            );
            assert!(f.pixel(a.0, a.1) && f.pixel(b.0, b.1), "{a:?}->{b:?}");
        }
    }

    #[test]
    fn diagonal_line_has_one_pixel_per_column() {
        let mut f = Frame::new();
        line(&mut f, Point::new(0, 0), Point::new(7, 7), Color::On);
        assert_eq!(lit(&f), 8);
        for i in 0..8 {
            assert!(f.pixel(i, i));
        }
    }

    #[test]
    fn rect_outline_pixel_count() {
        let mut f = Frame::new();
        rect(&mut f, Rect::new(2, 2, 10, 5), Color::On);
        assert_eq!(lit(&f), 2 * 10 + 2 * 3);
        assert!(!f.pixel(5, 4));
    }

    #[test]
    fn degenerate_rects_do_not_panic() {
        let mut f = Frame::new();
        rect(&mut f, Rect::new(0, 0, 1, 1), Color::On);
        assert_eq!(lit(&f), 1);
        rect(&mut f, Rect::new(0, 0, 0, 5), Color::On);
        fill_round_rect(&mut f, Rect::new(10, 10, 1, 1), 4, Color::On);
        round_rect(&mut f, Rect::new(20, 10, 2, 2), 4, Color::On);
        fill_round_rect(&mut f, Rect::new(-50, -50, 300, 300), 4, Color::Off);
        assert_eq!(lit(&f), 0);
    }

    #[test]
    fn fill_round_rect_cuts_corners_only() {
        let mut f = Frame::new();
        fill_round_rect(&mut f, Rect::new(0, 0, 20, 10), 3, Color::On);
        assert!(!f.pixel(0, 0));
        assert!(!f.pixel(19, 9));
        assert!(f.pixel(10, 0));
        assert!(f.pixel(0, 5));
        assert!(f.pixel(10, 5));
    }

    #[test]
    fn round_rect_outline_is_symmetric_and_hollow() {
        let mut f = Frame::new();
        round_rect(&mut f, Rect::new(0, 0, 30, 14), 4, Color::On);
        assert!(!f.pixel(15, 7));
        for y in 0..14 {
            for x in 0..30 {
                assert_eq!(f.pixel(x, y), f.pixel(29 - x, y), "x-symmetry at {x},{y}");
                assert_eq!(f.pixel(x, y), f.pixel(x, 13 - y), "y-symmetry at {x},{y}");
            }
        }
        // Every row of the outline has a pixel at its left edge.
        for y in 0..14 {
            assert!((0..15).any(|x| f.pixel(x, y)), "row {y} empty");
        }
    }

    #[test]
    fn circle_is_symmetric() {
        let mut f = Frame::new();
        circle(&mut f, Point::new(20, 20), 7, Color::On);
        for dy in -8..=8 {
            for dx in -8..=8 {
                assert_eq!(f.pixel(20 + dx, 20 + dy), f.pixel(20 - dx, 20 + dy));
                assert_eq!(f.pixel(20 + dx, 20 + dy), f.pixel(20 + dy, 20 + dx));
            }
        }
        assert!(f.pixel(27, 20) && f.pixel(20, 13));
        assert!(!f.pixel(20, 20));
    }

    #[test]
    fn invert_circle_twice_restores() {
        let mut f = Frame::new();
        circle(&mut f, Point::new(20, 20), 5, Color::Invert);
        let once = f.lit_pixels();
        let mut g = Frame::new();
        circle(&mut g, Point::new(20, 20), 5, Color::On);
        assert_eq!(once, g.lit_pixels());
        circle(&mut f, Point::new(20, 20), 5, Color::Invert);
        assert_eq!(f.lit_pixels(), 0);
    }

    #[test]
    fn fill_circle_contains_outline() {
        let mut outline = Frame::new();
        circle(&mut outline, Point::new(30, 30), 9, Color::On);
        let mut filled = Frame::new();
        fill_circle(&mut filled, Point::new(30, 30), 9, Color::On);
        for y in 0..64 {
            for x in 0..128 {
                if outline.pixel(x, y) {
                    assert!(filled.pixel(x, y), "{x},{y}");
                }
            }
        }
        assert!(filled.pixel(30, 30));
    }

    #[test]
    fn fill_triangle_covers_its_corners_and_is_convex() {
        let (a, b, d) = (Point::new(0, 10), Point::new(10, 0), Point::new(20, 10));
        let mut f = Frame::new();
        fill_triangle(&mut f, a, b, d, Color::On);
        for p in [a, b, d] {
            assert!(f.pixel(p.x, p.y));
        }
        // Each row is one contiguous run.
        for y in 0..=10 {
            let xs: [i32; 2] = [
                (0..128).find(|&x| f.pixel(x, y)).unwrap(),
                (0..128).rev().find(|&x| f.pixel(x, y)).unwrap(),
            ];
            assert!((xs[0]..=xs[1]).all(|x| f.pixel(x, y)));
        }
        assert_eq!((0..128).filter(|&x| f.pixel(x, 10)).count(), 21);
    }

    #[test]
    fn flat_triangle_is_a_line() {
        let mut f = Frame::new();
        fill_triangle(
            &mut f,
            Point::new(5, 3),
            Point::new(1, 3),
            Point::new(9, 3),
            Color::On,
        );
        assert_eq!(f.lit_pixels(), 9);
    }

    #[test]
    fn image_is_transparent() {
        static DATA: [u8; 2] = [0b1010_0000, 0b0101_0000];
        let img = Image {
            width: 4,
            height: 2,
            data: &DATA,
        };
        let mut f = Frame::new();
        f.fill_rect(Rect::new(0, 0, 4, 2), Color::On);
        image(&mut f, &img, Point::new(0, 0), Color::Off);
        assert!(!f.pixel(0, 0) && f.pixel(1, 0) && !f.pixel(2, 0) && f.pixel(3, 0));
        assert!(f.pixel(0, 1) && !f.pixel(1, 1));
    }
}
