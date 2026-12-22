#!/usr/bin/env python3
"""Generates crates/gfx/src/fonts.rs: 1-bit bitmap fonts rendered from DejaVu.

DejaVu fonts are derived from Bitstream Vera, whose licence allows bitmaps
derived from them to be redistributed (see crates/gfx/FONTS-LICENSE.txt).

Usage: python3 tools/fontgen.py [DEJAVU_DIR] > crates/gfx/src/fonts.rs
Needs Pillow. The output is committed; CI does not run this script.
"""
import sys
from PIL import Image, ImageDraw, ImageFont

DEJAVU = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/dejavu"
ASCII = "".join(chr(c) for c in range(32, 127)) + "\u00b0\u00b1\u00b7"
# The accented letters of Hungarian.
HUNGARIAN = "\u00e1\u00e9\u00ed\u00f3\u00f6\u0151\u00fa\u00fc\u0171\u00c1\u00c9\u00cd\u00d3\u00d6\u0150\u00da\u00dc\u0170"
TEXT = ASCII + HUNGARIAN
# Accented capitals: the letter and its accent.
CAPITALS = {
    "\u00c1": ("A", "acute"), "\u00c9": ("E", "acute"), "\u00cd": ("I", "acute"),
    "\u00d3": ("O", "acute"), "\u00da": ("U", "acute"),
    "\u00d6": ("O", "umlaut"), "\u00dc": ("U", "umlaut"),
    "\u0150": ("O", "double"), "\u0170": ("U", "double"),
}

FONTS = [
    # (rust name, file, pixel size, characters, doc)
    ("SMALL", "DejaVuSans.ttf", 8, TEXT, "Small proportional font for status lines (about 9 px high)."),
    ("MEDIUM", "DejaVuSans.ttf", 11, TEXT, "Proportional font for menus and labels (about 12 px high)."),
    ("MEDIUM_BOLD", "DejaVuSans-Bold.ttf", 11, TEXT, "Bold variant of MEDIUM for titles and emphasis."),
    ("LARGE", "DejaVuSans-Bold.ttf", 26, " -.0123456789:C\u00b0", "Large digits for the set-point on the home screen."),
]

PAD = 8


def render(font, ch):
    """Returns (advance, ink columns as list of sets of y, x offset) for one character."""
    asc, desc = font.getmetrics()
    w = int(font.getlength(ch)) + 2 * PAD + 8
    h = asc + desc + 2 * PAD
    im = Image.new("1", (w, h), 0)
    d = ImageDraw.Draw(im)
    d.fontmode = "1"
    d.text((PAD, PAD), ch, font=font, fill=1)
    px = im.load()
    ink = [(x, y) for x in range(w) for y in range(h) if px[x, y]]
    advance = int(round(font.getlength(ch)))
    return advance, ink


def squash(ink, top, bottom):
    """Drops one row of a letter that repeats the row above it: the one
    nearest the middle, below it on a tie."""
    rows = {y: frozenset(x for x, yy in ink if yy == y) for y in range(top, bottom + 1)}
    repeats = [y for y in range(top + 1, bottom + 1) if rows[y] == rows[y - 1]]
    middle = (top + bottom) / 2
    drop = min(repeats, key=lambda y: (abs(y - middle), -y))
    return [(x, y + 1 if y < drop else y) for x, y in ink if y != drop]


def capital(font, ch, line_top):
    """An accented capital that fits the line: DejaVu's own glyph where it
    does; otherwise the letter one row shorter, a blank row, and a one-row
    accent, as small pixel fonts draw them."""
    advance, ink = render(font, ch)
    if min(y for _, y in ink) >= line_top:
        return advance, ink
    base, accent = CAPITALS[ch]
    _, letter = render(font, base)
    top = min(y for _, y in letter)
    bottom = max(y for _, y in letter)
    x0 = min(x for x, _ in letter)
    x1 = max(x for x, _ in letter)
    width = x1 - x0 + 1
    if accent == "acute":
        middle = x0 + width // 2
        columns = [middle, middle + 1]
    elif accent == "umlaut":
        # DejaVu's own dots.
        columns = sorted({x for x, y in ink if y < top})
    else:
        # Two short strokes, apart from the dots of an umlaut.
        k = max(0, (width - 5) // 2)
        columns = [x0 + k, x0 + k + 1, x1 - k - 1, x1 - k]
    row = top - 1
    assert row >= line_top, (ch, row, line_top)
    return advance, squash(letter, top, bottom) + [(x, row) for x in columns]


def generate(name, path, size, chars, doc):
    font = ImageFont.truetype(f"{DEJAVU}/{path}", size)
    asc, _ = font.getmetrics()
    # The line's height comes from ASCII alone, so adding letters never
    # moves text or makes lines taller.
    ascii_ink = [y for ch in chars if ch in ASCII for _, y in render(font, ch)[1]]
    ymin, ymax = min(ascii_ink), max(ascii_ink) + 1
    rendered = {
        ch: capital(font, ch, ymin) if ch in CAPITALS else render(font, ch) for ch in chars
    }
    for ch, (_, ink) in rendered.items():
        assert all(ymin <= y < ymax for _, y in ink), (name, ch)
    height = ymax - ymin
    baseline = PAD + asc - ymin
    stride = (height + 7) // 8
    glyphs, bitmap = [], []
    for ch in sorted(chars, key=ord):
        advance, ink = rendered[ch]
        if ink:
            x0 = min(x for x, _ in ink)
            x1 = max(x for x, _ in ink) + 1
        else:
            x0 = x1 = PAD
        offset = len(bitmap)
        inkset = set(ink)
        for x in range(x0, x1):
            col = [0] * stride
            for y in range(ymin, ymax):
                if (x, y) in inkset:
                    r = y - ymin
                    col[r // 8] |= 1 << (r % 8)
            bitmap.extend(col)
        glyphs.append((ord(ch), advance, x0 - PAD, x1 - x0, offset))
    out = [f"/// {doc}", f"pub static {name}: Font = Font {{",
           f"    height: {height},", f"    baseline: {baseline},",
           f"    glyphs: &{name}_GLYPHS,", f"    bitmap: &{name}_BITMAP,", "};", ""]
    out.append(f"static {name}_GLYPHS: [Glyph; {len(glyphs)}] = [")
    for code, adv, xo, wid, off in glyphs:
        out.append(f"    Glyph {{ code: 0x{code:04x}, advance: {adv}, x_offset: {xo}, width: {wid}, offset: {off} }},")
    out.append("];")
    out.append("")
    out.append(f"static {name}_BITMAP: [u8; {len(bitmap)}] = [")
    for i in range(0, len(bitmap), 16):
        out.append("    " + ", ".join(f"0x{b:02x}" for b in bitmap[i:i + 16]) + ",")
    out.append("];")
    out.append("")
    return "\n".join(out)


print("// @generated by tools/fontgen.py from the DejaVu fonts. Do not edit by hand.")
print("//! Bitmap fonts rendered from DejaVu Sans (Bitstream Vera licence, see FONTS-LICENSE.txt).")
print()
print("use crate::font::{Font, Glyph};")
print()
for spec in FONTS:
    print(generate(*spec))
