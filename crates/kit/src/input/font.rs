//! Fonts for glyph labels, both drawn from code:
//!
//! * a **stroke font** (upper case, digits, a few symbols) for anti-aliased
//!   glyphs at any size: polylines, arcs and quadratic curves on a 10-unit
//!   cap height, stroked with round caps and hinted to the pixel grid at
//!   small sizes;
//! * **bitmap fonts** (5×7 and 3×5) for pixel-art glyphs, scaled by whole
//!   numbers only.
//!
//! Arcs use a sine/cosine made of basic arithmetic, so the pixels are the
//! same on every platform (the glyph snapshot tests rely on it).

use super::raster::{Canvas, Rgba, Shape};
use std::sync::OnceLock;

/// sin and cos of `deg` degrees from +, −, ×, ÷ only (no libm), accurate
/// to ~1e-12 — plenty for glyph outlines, identical everywhere.
pub(crate) fn sin_cos(deg: f64) -> (f64, f64) {
    let mut d = deg % 360.0;
    if d < 0.0 {
        d += 360.0;
    }
    // Reduce to [0, 45] with symmetries.
    let (q, r) = ((d / 90.0) as i32, d % 90.0);
    let (flip, r) = if r > 45.0 { (true, 90.0 - r) } else { (false, r) };
    let x = r * std::f64::consts::PI / 180.0;
    let x2 = x * x;
    let mut s = x;
    let mut c = 1.0;
    let mut ts = x;
    let mut tc = 1.0;
    for k in 1..12 {
        let k = k as f64;
        ts *= -x2 / ((2.0 * k) * (2.0 * k + 1.0));
        tc *= -x2 / ((2.0 * k - 1.0) * (2.0 * k));
        s += ts;
        c += tc;
    }
    let (s, c) = if flip { (c, s) } else { (s, c) };
    match q {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// One stroke-font glyph: polylines in font units (x right, y down, cap
/// height 0..10) and its width.
pub(crate) struct StrokeGlyph {
    pub width: f32,
    pub lines: Vec<Vec<(f32, f32)>>,
}

/// (char, width, path). Path commands: `M x,y` move, `L x,y` line,
/// `Q cx,cy x,y` quadratic curve, `A cx,cy,rx,ry,from,to` elliptic arc
/// (degrees; 0 = right, 90 = down), continuing the current line.
const STROKES: &[(char, f32, &str)] = &[
    ('A', 6.0, "M0,10 L3,0 L6,10 M1.1,6.6 L4.9,6.6"),
    ('B', 6.0, "M0,5 L3.5,5 A3.5,2.5,2.3,2.5,90,-90 L0,0 L0,10 L3.7,10 A3.7,7.5,2.3,2.5,90,-90"),
    ('C', 6.0, "A3.2,5,3.2,5,-42,-318"),
    ('D', 6.0, "M0,0 L0,10 L2.4,10 A2.4,5,3.6,5,90,-90 L0,0"),
    ('E', 5.6, "M5.6,0 L0,0 L0,10 L5.6,10 M0,5 L4.4,5"),
    ('F', 5.6, "M5.6,0 L0,0 L0,10 M0,5 L4.4,5"),
    ('G', 6.4, "A3.2,5,3.2,5,-42,-360 L3.6,5"),
    ('H', 6.0, "M0,0 L0,10 M6,0 L6,10 M0,5 L6,5"),
    ('I', 4.0, "M0,0 L4,0 M2,0 L2,10 M0,10 L4,10"),
    ('J', 5.0, "M5,0 L5,7.5 A2.5,7.5,2.5,2.5,0,180"),
    ('K', 6.0, "M0,0 L0,10 M6,0 L0,6.2 M2.1,4.2 L6,10"),
    ('L', 5.6, "M0,0 L0,10 L5.6,10"),
    ('M', 7.0, "M0,10 L0,0 L3.5,6.5 L7,0 L7,10"),
    ('N', 6.0, "M0,10 L0,0 L6,10 L6,0"),
    ('O', 6.6, "A3.3,5,3.3,5,0,360"),
    ('P', 6.0, "M0,10 L0,0 L3.4,0 A3.4,2.75,2.6,2.75,-90,90 L0,5.5"),
    ('Q', 6.6, "A3.3,5,3.3,5,0,360 M4,7.2 L6.6,10.4"),
    ('R', 6.0, "M0,10 L0,0 L3.4,0 A3.4,2.75,2.6,2.75,-90,90 L0,5.5 M3,5.5 L6,10"),
    ('S', 6.0, "A3,2.6,2.7,2.55,-15,-270 A3,7.45,3,2.55,-90,165"),
    ('T', 6.0, "M0,0 L6,0 M3,0 L3,10"),
    ('U', 6.0, "M0,0 L0,7 A3,7,3,3,180,0 L6,0"),
    ('V', 6.0, "M0,0 L3,10 L6,0"),
    ('W', 8.0, "M0,0 L1.9,10 L4,3.2 L6.1,10 L8,0"),
    ('X', 6.0, "M0,0 L6,10 M6,0 L0,10"),
    ('Y', 6.0, "M0,0 L3,5.2 L6,0 M3,5.2 L3,10"),
    ('Z', 6.0, "M0,0 L6,0 L0,10 L6,10"),
    ('0', 5.6, "A2.8,5,2.8,5,0,360"),
    ('1', 4.4, "M0.4,2 L2.6,0 L2.6,10 M0.2,10 L4.4,10"),
    ('2', 6.0, "A3,3,3,3,-165,15 L0,10 L6,10"),
    ('3', 6.0, "A3,2.6,2.8,2.6,-160,90 A3,7.4,3,2.6,-90,160"),
    ('4', 6.0, "M4.6,10 L4.6,0 L0,7 L6,7"),
    ('5', 6.0, "M5.6,0 L0.6,0 L0.3,4.7 A2.9,6.9,3,3.1,-140,150"),
    ('6', 6.0, "M5.2,0.4 Q0.6,0 0.1,6.9 A3,6.9,2.9,3.1,180,540"),
    ('7', 6.0, "M0,0 L6,0 L2.2,10"),
    ('8', 6.0, "A3,2.55,2.6,2.55,0,360 M6,7.45 A3,7.45,3,2.55,0,360"),
    ('9', 6.0, "A3,3.1,2.9,3.1,0,360 Q5.4,9.9 0.8,9.6"),
    ('+', 6.0, "M0.5,5 L5.5,5 M3,2.5 L3,7.5"),
    ('-', 4.0, "M0,5 L4,5"),
    ('.', 0.6, "M0.3,9.7 L0.3,10"),
    (',', 1.2, "M1,9 L0.2,11.2"),
    (':', 0.6, "M0.3,3 L0.3,3.3 M0.3,9.7 L0.3,10"),
    ('/', 5.0, "M5,0 L0,10"),
    ('!', 0.6, "M0.3,0 L0.3,6.8 M0.3,9.7 L0.3,10"),
    ('?', 5.6, "A2.8,2.8,2.8,2.8,-165,60 L2.8,6.6 M2.8,9.7 L2.8,10"),
    ('\'', 0.6, "M0.3,0 L0.3,3"),
    ('(', 2.6, "A4.4,5,4,6.4,-128,-232"),
    (')', 2.6, "A-1.8,5,4,6.4,-52,52"),
    ('<', 5.0, "M5,1.6 L0,5 L5,8.4"),
    ('>', 5.0, "M0,1.6 L5,5 L0,8.4"),
    ('=', 5.6, "M0,3.4 L5.6,3.4 M0,6.6 L5.6,6.6"),
    ('_', 6.0, "M0,10.6 L6,10.6"),
    ('*', 5.0, "M2.5,0.5 L2.5,5.5 M0.3,1.7 L4.7,4.3 M0.3,4.3 L4.7,1.7"),
    ('#', 6.0, "M2,0.6 L1.2,9.4 M4.8,0.6 L4,9.4 M0.2,3.4 L6,3.4 M0,6.6 L5.8,6.6"),
    ('[', 2.4, "M2.4,-0.4 L0,-0.4 L0,10.4 L2.4,10.4"),
    (']', 2.4, "M0,-0.4 L2.4,-0.4 L2.4,10.4 L0,10.4"),
    (' ', 3.0, ""),
];

fn parse(path: &str) -> Vec<Vec<(f32, f32)>> {
    let mut lines: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let nums = |s: &str| -> Vec<f64> { s.split(',').map(|v| v.parse::<f64>().expect("font number")).collect() };
    let mut it = path.split_whitespace();
    let flush = |cur: &mut Vec<(f64, f64)>, lines: &mut Vec<Vec<(f32, f32)>>| {
        if !cur.is_empty() {
            lines.push(cur.drain(..).map(|(x, y)| (x as f32, y as f32)).collect());
        }
    };
    while let Some(tok) = it.next() {
        let (cmd, rest) = tok.split_at(1);
        match cmd {
            "M" => {
                flush(&mut cur, &mut lines);
                let v = nums(rest);
                cur.push((v[0], v[1]));
            }
            "L" => {
                let v = nums(rest);
                cur.push((v[0], v[1]));
            }
            "Q" => {
                let c = nums(rest);
                let e = nums(it.next().expect("quadratic end point"));
                let (x0, y0) = *cur.last().expect("Q needs a start point");
                let n = 12;
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let u = 1.0 - t;
                    cur.push((u * u * x0 + 2.0 * u * t * c[0] + t * t * e[0], u * u * y0 + 2.0 * u * t * c[1] + t * t * e[1]));
                }
            }
            "A" => {
                let v = nums(rest);
                let (cx, cy, rx, ry, a0, a1) = (v[0], v[1], v[2], v[3], v[4], v[5]);
                // About one point per 10 degrees.
                let n = (((a1 - a0).abs() / 10.0).ceil() as usize).max(2);
                for i in 0..=n {
                    let a = a0 + (a1 - a0) * i as f64 / n as f64;
                    let (s, c) = sin_cos(a);
                    cur.push((cx + rx * c, cy + ry * s));
                }
            }
            _ => panic!("font command {cmd}"),
        }
    }
    flush(&mut cur, &mut lines);
    lines
}

fn strokes() -> &'static Vec<(char, StrokeGlyph)> {
    static FONT: OnceLock<Vec<(char, StrokeGlyph)>> = OnceLock::new();
    FONT.get_or_init(|| STROKES.iter().map(|(c, w, p)| (*c, StrokeGlyph { width: *w, lines: parse(p) })).collect())
}

fn stroke_glyph(c: char) -> &'static StrokeGlyph {
    let c = c.to_ascii_uppercase();
    let f = strokes();
    f.iter().find(|(k, _)| *k == c).or_else(|| f.iter().find(|(k, _)| *k == '?')).map(|(_, g)| g).expect("font has '?'")
}

/// 5×7 bitmap font: rows top to bottom, bit 4 = leftmost column.
const BITMAP_5X7: &[(char, [u8; 7])] = &[
    ('A', [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('B', [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e]),
    ('C', [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e]),
    ('D', [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e]),
    ('E', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f]),
    ('F', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10]),
    ('G', [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f]),
    ('H', [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('I', [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('J', [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c]),
    ('K', [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11]),
    ('L', [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f]),
    ('M', [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11]),
    ('N', [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11]),
    ('O', [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('P', [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10]),
    ('Q', [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d]),
    ('R', [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11]),
    ('S', [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e]),
    ('T', [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04]),
    ('U', [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('V', [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04]),
    ('W', [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a]),
    ('X', [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11]),
    ('Y', [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04]),
    ('Z', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f]),
    ('0', [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e]),
    ('1', [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('2', [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f]),
    ('3', [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e]),
    ('4', [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02]),
    ('5', [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e]),
    ('6', [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e]),
    ('7', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e]),
    ('9', [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c]),
    ('+', [0x00, 0x04, 0x04, 0x1f, 0x04, 0x04, 0x00]),
    ('-', [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00]),
    ('.', [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c]),
    (',', [0x00, 0x00, 0x00, 0x00, 0x0c, 0x04, 0x08]),
    (':', [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00]),
    ('/', [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x00]),
    ('!', [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04]),
    ('?', [0x0e, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04]),
    ('\'', [0x04, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00]),
    ('(', [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02]),
    (')', [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08]),
    ('<', [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02]),
    ('>', [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08]),
    ('=', [0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00]),
    ('_', [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f]),
    ('*', [0x00, 0x04, 0x15, 0x0e, 0x15, 0x04, 0x00]),
    ('#', [0x0a, 0x0a, 0x1f, 0x0a, 0x1f, 0x0a, 0x0a]),
    ('[', [0x0e, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0e]),
    (']', [0x0e, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0e]),
    (' ', [0, 0, 0, 0, 0, 0, 0]),
];

/// 3×5 bitmap font: rows top to bottom, bit 2 = leftmost column.
const BITMAP_3X5: &[(char, [u8; 5])] = &[
    ('A', [2, 5, 7, 5, 5]),
    ('B', [6, 5, 6, 5, 6]),
    ('C', [3, 4, 4, 4, 3]),
    ('D', [6, 5, 5, 5, 6]),
    ('E', [7, 4, 6, 4, 7]),
    ('F', [7, 4, 6, 4, 4]),
    ('G', [3, 4, 5, 5, 3]),
    ('H', [5, 5, 7, 5, 5]),
    ('I', [7, 2, 2, 2, 7]),
    ('J', [1, 1, 1, 5, 2]),
    ('K', [5, 5, 6, 5, 5]),
    ('L', [4, 4, 4, 4, 7]),
    ('M', [5, 7, 7, 5, 5]),
    ('N', [6, 5, 5, 5, 5]),
    ('O', [2, 5, 5, 5, 2]),
    ('P', [6, 5, 6, 4, 4]),
    ('Q', [2, 5, 5, 6, 3]),
    ('R', [6, 5, 6, 5, 5]),
    ('S', [3, 4, 2, 1, 6]),
    ('T', [7, 2, 2, 2, 2]),
    ('U', [5, 5, 5, 5, 7]),
    ('V', [5, 5, 5, 5, 2]),
    ('W', [5, 5, 7, 7, 5]),
    ('X', [5, 5, 2, 5, 5]),
    ('Y', [5, 5, 2, 2, 2]),
    ('Z', [7, 1, 2, 4, 7]),
    ('0', [7, 5, 5, 5, 7]),
    ('1', [2, 6, 2, 2, 7]),
    ('2', [6, 1, 2, 4, 7]),
    ('3', [6, 1, 2, 1, 6]),
    ('4', [5, 5, 7, 1, 1]),
    ('5', [7, 4, 6, 1, 6]),
    ('6', [3, 4, 7, 5, 7]),
    ('7', [7, 1, 2, 2, 2]),
    ('8', [7, 5, 7, 5, 7]),
    ('9', [7, 5, 7, 1, 6]),
    ('+', [0, 2, 7, 2, 0]),
    ('-', [0, 0, 7, 0, 0]),
    ('.', [0, 0, 0, 0, 2]),
    (',', [0, 0, 0, 2, 4]),
    (':', [0, 2, 0, 2, 0]),
    ('/', [1, 1, 2, 4, 4]),
    ('!', [2, 2, 2, 0, 2]),
    ('?', [6, 1, 2, 0, 2]),
    ('\'', [2, 2, 0, 0, 0]),
    ('(', [2, 4, 4, 4, 2]),
    (')', [2, 1, 1, 1, 2]),
    ('<', [1, 2, 4, 2, 1]),
    ('>', [4, 2, 1, 2, 4]),
    ('=', [0, 7, 0, 7, 0]),
    ('_', [0, 0, 0, 0, 7]),
    ('*', [0, 5, 2, 5, 0]),
    ('#', [5, 7, 5, 7, 5]),
    ('[', [6, 4, 4, 4, 6]),
    (']', [3, 1, 1, 1, 3]),
    (' ', [0, 0, 0, 0, 0]),
];

/// A bitmap font: width, height and the rows of each character.
struct Bitmap {
    w: i32,
    h: i32,
    rows: fn(char) -> Vec<u8>,
}

fn rows_5x7(c: char) -> Vec<u8> {
    let c = c.to_ascii_uppercase();
    BITMAP_5X7.iter().find(|(k, _)| *k == c).or_else(|| BITMAP_5X7.iter().find(|(k, _)| *k == '?')).map(|(_, r)| r.to_vec()).expect("'?'")
}

fn rows_3x5(c: char) -> Vec<u8> {
    let c = c.to_ascii_uppercase();
    BITMAP_3X5.iter().find(|(k, _)| *k == c).or_else(|| BITMAP_3X5.iter().find(|(k, _)| *k == '?')).map(|(_, r)| r.to_vec()).expect("'?'")
}

const FONT_5X7: Bitmap = Bitmap { w: 5, h: 7, rows: rows_5x7 };
const FONT_3X5: Bitmap = Bitmap { w: 3, h: 5, rows: rows_3x5 };

/// How a label is set: the stroke font (anti-aliased) or a bitmap font.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextStyle {
    /// Wanted cap height in pixels.
    pub cap: f32,
    /// Stroke width as a fraction of the cap height (stroke font).
    pub weight: f32,
    /// Narrowest the text may be (it shrinks to fit).
    pub max_width: f32,
}

enum Setting {
    Stroke { cap: f32, sw: f32, unit: f32, gap: f32, hint: bool },
    Bitmap { font: &'static Bitmap, scale: i32 },
}

/// Cap height below which labels use the bitmap fonts even when anti-aliased.
const SMALL_CAP: f32 = 10.5;

fn stroke_width_units(text: &str, gap_units: f32) -> f32 {
    let n = text.chars().count();
    text.chars().map(|c| stroke_glyph(c).width).sum::<f32>() + gap_units * n.saturating_sub(1) as f32
}

fn choose(text: &str, style: TextStyle, pixel_art: bool) -> Setting {
    let n = text.chars().count().max(1) as i32;
    // Below ~11 px a stroke font cannot stay crisp: hand-drawn pixels win,
    // in anti-aliased glyphs too.
    if pixel_art || style.cap < SMALL_CAP {
        // The 5×7 font from a cap height of about 7 pixels, else 3×5; the
        // largest whole scale that fits.
        let fonts: &[&'static Bitmap] = if style.cap >= 6.5 { &[&FONT_5X7, &FONT_3X5] } else { &[&FONT_3X5] };
        for font in fonts {
            let mut scale = ((style.cap / font.h as f32 + 0.15).floor() as i32).max(1);
            while scale >= 1 {
                if ((n * (font.w + 1) - 1) * scale) as f32 <= style.max_width {
                    return Setting::Bitmap { font, scale };
                }
                scale -= 1;
            }
        }
        return Setting::Bitmap { font: &FONT_3X5, scale: 1 };
    }
    let mut cap = style.cap;
    loop {
        let hint = cap < 24.0;
        let mut sw = (cap * style.weight).max(1.0);
        if hint {
            sw = sw.round().max(1.0);
        }
        let unit = cap / 10.0;
        // Letter gap: one stroke plus some air.
        let gap = (sw + cap * 0.12) / unit;
        let width = stroke_width_units(text, gap) * unit + sw;
        if width <= style.max_width || cap <= 4.0 {
            return Setting::Stroke { cap, sw, unit, gap, hint };
        }
        cap *= (style.max_width / width).clamp(0.5, 0.97);
    }
}

/// Width in pixels the text will take.
pub(crate) fn measure(text: &str, style: TextStyle, pixel_art: bool) -> f32 {
    match choose(text, TextStyle { max_width: f32::MAX, ..style }, pixel_art) {
        Setting::Stroke { sw, unit, gap, .. } => stroke_width_units(text, gap) * unit + sw,
        Setting::Bitmap { font, scale } => ((text.chars().count() as i32 * (font.w + 1) - 1) * scale) as f32,
    }
}

/// Draw `text` centred on (cx, cy).
pub(crate) fn draw(canvas: &mut Canvas, text: &str, cx: f32, cy: f32, style: TextStyle, color: Rgba) {
    if text.is_empty() {
        return;
    }
    match choose(text, style, canvas.pixel_art) {
        Setting::Bitmap { font, scale } => {
            let n = text.chars().count() as i32;
            let w = (n * (font.w + 1) - 1) * scale;
            let h = font.h * scale;
            let x0 = (cx - w as f32 / 2.0).round() as i32;
            let y0 = (cy - h as f32 / 2.0).round() as i32;
            for (i, c) in text.chars().enumerate() {
                let rows = (font.rows)(c);
                let gx = x0 + i as i32 * (font.w + 1) * scale;
                for (ry, bits) in rows.iter().enumerate() {
                    for col in 0..font.w {
                        if bits & (1 << (font.w - 1 - col)) != 0 {
                            for dy in 0..scale {
                                for dx in 0..scale {
                                    canvas.set_pixel(gx + col * scale + dx, y0 + ry as i32 * scale + dy, color);
                                }
                            }
                        }
                    }
                }
            }
        }
        Setting::Stroke { cap, sw, unit, gap, hint } => {
            let width = stroke_width_units(text, gap) * unit;
            let mut x = cx - width / 2.0;
            let mut y = cy - cap / 2.0;
            // Snap so that straight strokes cover whole pixels: odd widths
            // centre on pixel centres, even widths on pixel edges.
            let snap = |v: f32| -> f32 { if (sw.round() as i32) % 2 == 1 { (v - 0.5).round() + 0.5 } else { v.round() } };
            if hint {
                x = x.round();
                y = y.round();
            }
            let mut segs = Vec::new();
            for c in text.chars() {
                let g = stroke_glyph(c);
                for line in &g.lines {
                    let pts: Vec<(f32, f32)> = line
                        .iter()
                        .map(|(px, py)| {
                            let (gx, gy) = (x + px * unit, y + py * unit);
                            if hint { (snap(gx), snap(gy)) } else { (gx, gy) }
                        })
                        .collect();
                    if pts.len() == 1 {
                        segs.push(Shape::seg(pts[0], pts[0], sw / 2.0));
                    }
                    for p in pts.windows(2) {
                        segs.push(Shape::seg(p[0], p[1], sw / 2.0));
                    }
                }
                x += (g.width + gap) * unit;
            }
            canvas.fill(&Shape::Union(segs), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trig_is_accurate() {
        for d in [-400.0, -90.0, 0.0, 10.0, 44.9, 45.0, 45.1, 90.0, 133.0, 180.0, 270.0, 359.0, 721.0] {
            let (s, c) = sin_cos(d);
            let r = d.to_radians();
            assert!((s - r.sin()).abs() < 1e-9 && (c - r.cos()).abs() < 1e-9, "{d}: {s} {c}");
        }
    }

    #[test]
    fn every_glyph_parses_and_fits() {
        for (c, w, _) in STROKES {
            let g = stroke_glyph(*c);
            for l in &g.lines {
                for (x, y) in l {
                    assert!(*x >= -2.0 && *x <= w + 0.8 && *y >= -0.6 && *y <= 11.4, "{c}: ({x},{y})");
                }
            }
        }
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars() {
            assert!(STROKES.iter().any(|(k, _, _)| *k == c));
            assert!(BITMAP_5X7.iter().any(|(k, _)| *k == c));
            assert!(BITMAP_3X5.iter().any(|(k, _)| *k == c));
        }
        for (c, rows) in BITMAP_5X7 {
            assert!(rows.iter().all(|r| *r < 32), "{c}");
        }
    }

    #[test]
    fn shrinks_to_fit() {
        let st = TextStyle { cap: 20.0, weight: 0.16, max_width: 30.0 };
        assert!(measure("SPACE", st, false) > 30.0);
        let Setting::Stroke { cap, .. } = choose("SPACE", st, false) else { panic!() };
        assert!(cap < 20.0);
        let Setting::Bitmap { font, scale } = choose("A", TextStyle { cap: 14.0, weight: 0.0, max_width: 99.0 }, true) else { panic!() };
        assert_eq!((font.h, scale), (7, 2));
        let Setting::Bitmap { font, .. } = choose("LB", TextStyle { cap: 6.0, weight: 0.0, max_width: 99.0 }, true) else { panic!() };
        assert_eq!(font.h, 5);
    }
}
