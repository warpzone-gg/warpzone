//! The glyph drawings: geometry and colours of every [`Glyph`].

use super::PadFamily;
use super::font::{self, TextStyle};
use super::glyphs::{DPadDir, FaceStyle, Glyph, GlyphStyle, Key, MouseButton, PadButton, StickDir};
use super::raster::{Canvas, Rgba, Shape};

const EDGE: Rgba = Rgba::hex(0x16171a);
const BODY: Rgba = Rgba::hex(0x3a3c43);
const BODY_HI: Rgba = Rgba::hex(0x666a75);
const RING: Rgba = Rgba::hex(0x5a5d66);
const LABEL: Rgba = Rgba::hex(0xf4f4f6);
const DIM: Rgba = Rgba::hex(0x80838e);
const WHITE: Rgba = Rgba::hex(0xffffff);
const DARK_LABEL: Rgba = Rgba::hex(0x2a2200);

const XBOX_A: Rgba = Rgba::hex(0x3fae49);
const XBOX_B: Rgba = Rgba::hex(0xe03c31);
const XBOX_X: Rgba = Rgba::hex(0x2d7fe0);
const XBOX_Y: Rgba = Rgba::hex(0xf2b70f);

const PS_CROSS: Rgba = Rgba::hex(0x7ea6e8);
const PS_CIRCLE: Rgba = Rgba::hex(0xf0646b);
const PS_SQUARE: Rgba = Rgba::hex(0xe493d0);
const PS_TRIANGLE: Rgba = Rgba::hex(0x37c5a3);

const KEY_EDGE: Rgba = Rgba::hex(0x5c5f69);
const KEY_SIDE: Rgba = Rgba::hex(0xb4b7c0);
const KEY_TOP: Rgba = Rgba::hex(0xf1f2f5);
const KEY_LABEL: Rgba = Rgba::hex(0x24262b);

const MOUSE_BODY: Rgba = Rgba::hex(0xe4e5ea);
const MOUSE_HI: Rgba = Rgba::hex(0x3d8bff);

/// Geometry helpers for one canvas size.
struct G {
    w: f32,
    h: f32,
    pixel_art: bool,
    /// Inset so anti-aliased edges are not cut off at the image border.
    m: f32,
    shade: f32,
}

impl G {
    /// A stroke/outline width: whole pixels in pixel-art mode, at least one.
    fn line(&self, v: f32) -> f32 {
        if self.pixel_art { v.round().max(1.0) } else { v.max(1.0) }
    }
    fn c(&self, col: Rgba) -> Rgba {
        if self.shade == 1.0 { col } else { col.scale(self.shade) }
    }
    fn cx(&self) -> f32 {
        self.w / 2.0
    }
    fn cy(&self) -> f32 {
        self.h / 2.0
    }
}

/// Text inside a glyph.
fn text(canvas: &mut Canvas, _g: &G, s: &str, cx: f32, cy: f32, cap: f32, max_width: f32, color: Rgba) {
    font::draw(canvas, s, cx, cy, TextStyle { cap, weight: 0.17, max_width }, color);
}

/// A triangle pointing `dir` (0 up, 1 right, 2 down, 3 left) centred on (x, y).
fn arrow(x: f32, y: f32, size: f32, dir: u8) -> Shape {
    let (a, b) = (size, size * 0.85);
    let pts = match dir {
        0 => vec![(x, y - a * 0.6), (x + b, y + a * 0.5), (x - b, y + a * 0.5)],
        1 => vec![(x + a * 0.6, y), (x - a * 0.5, y + b), (x - a * 0.5, y - b)],
        2 => vec![(x, y + a * 0.6), (x - b, y - a * 0.5), (x + b, y - a * 0.5)],
        _ => vec![(x - a * 0.6, y), (x + a * 0.5, y - b), (x + a * 0.5, y + b)],
    };
    Shape::Polygon(pts)
}

/// Which of up, right, down, left a d-pad or stick direction highlights.
fn lit_dpad(d: DPadDir) -> [bool; 4] {
    match d {
        DPadDir::None => [false; 4],
        DPadDir::Up => [true, false, false, false],
        DPadDir::Right => [false, true, false, false],
        DPadDir::Down => [false, false, true, false],
        DPadDir::Left => [false, false, false, true],
        DPadDir::UpDown => [true, false, true, false],
        DPadDir::LeftRight => [false, true, false, true],
        DPadDir::All => [true; 4],
    }
}

fn lit_stick(d: StickDir) -> Option<[bool; 4]> {
    Some(match d {
        StickDir::None | StickDir::Press => return None,
        StickDir::Up => [true, false, false, false],
        StickDir::Right => [false, true, false, false],
        StickDir::Down => [false, false, true, false],
        StickDir::Left => [false, false, false, true],
        StickDir::UpDown => [true, false, true, false],
        StickDir::LeftRight => [false, true, false, true],
        StickDir::All => [true; 4],
    })
}

/// What a keycap shows.
enum KeyFace {
    Text(String),
    Icon(KeyIcon),
}

#[derive(Clone, Copy)]
enum KeyIcon {
    Arrow(u8),
    Enter,
    Backspace,
    Tab,
    Shift,
}

fn key_face(k: &Key) -> KeyFace {
    match k {
        Key::Esc => KeyFace::Text("ESC".into()),
        Key::Enter => KeyFace::Icon(KeyIcon::Enter),
        Key::Space => KeyFace::Text("SPACE".into()),
        Key::Tab => KeyFace::Icon(KeyIcon::Tab),
        Key::Backspace => KeyFace::Icon(KeyIcon::Backspace),
        Key::Shift => KeyFace::Icon(KeyIcon::Shift),
        Key::Ctrl => KeyFace::Text("CTRL".into()),
        Key::Alt => KeyFace::Text("ALT".into()),
        Key::Up => KeyFace::Icon(KeyIcon::Arrow(0)),
        Key::Right => KeyFace::Icon(KeyIcon::Arrow(1)),
        Key::Down => KeyFace::Icon(KeyIcon::Arrow(2)),
        Key::Left => KeyFace::Icon(KeyIcon::Arrow(3)),
        Key::F(n) => KeyFace::Text(format!("F{n}")),
        Key::Char(c) => KeyFace::Text(c.to_uppercase().collect()),
        Key::Label(s) => KeyFace::Text(s.to_uppercase()),
    }
}

fn key_cap_height(label: &str, h: f32) -> f32 {
    if label.chars().count() <= 1 { h * 0.42 } else { h * 0.3 }
}

/// Width of a glyph `h` pixels tall.
pub(crate) fn width(glyph: &Glyph, h: u32, style: &GlyphStyle) -> u32 {
    let hf = h.max(1) as f32;
    let w = match glyph {
        Glyph::Button(PadButton::LeftBumper | PadButton::RightBumper) => hf * 1.5,
        Glyph::Button(PadButton::LeftTrigger | PadButton::RightTrigger) => hf * 1.1,
        Glyph::Button(PadButton::Touchpad) => hf * 1.5,
        Glyph::Mouse(_) => hf * 0.75,
        Glyph::Key(k) => match key_face(k) {
            KeyFace::Icon(KeyIcon::Arrow(_)) => hf,
            KeyFace::Icon(_) => hf * 1.4,
            KeyFace::Text(t) => {
                let min = if matches!(k, Key::Space) { hf * 2.2 } else { hf };
                let label = font::measure(&t, TextStyle { cap: key_cap_height(&t, hf), weight: 0.17, max_width: f32::MAX }, style.pixel_art);
                (label + hf * 0.5).max(min)
            }
        },
        _ => hf,
    };
    (w.round() as u32).max(1)
}

/// Draw a glyph `h` pixels tall into a new canvas.
pub(crate) fn draw(glyph: &Glyph, h: u32, style: &GlyphStyle) -> Canvas {
    let h = h.max(1);
    let w = width(glyph, h, style);
    let mut canvas = Canvas::new(w, h, style.pixel_art);
    let g =
        G { w: w as f32, h: h as f32, pixel_art: style.pixel_art, m: if style.pixel_art { 0.0 } else { 0.5 }, shade: if style.pressed { 0.72 } else { 1.0 } };
    match glyph {
        Glyph::Button(b) => match b {
            PadButton::South | PadButton::East | PadButton::West | PadButton::North => face(&mut canvas, &g, *b, style),
            PadButton::LeftBumper | PadButton::RightBumper => bumper(&mut canvas, &g, *b == PadButton::RightBumper, style.family),
            PadButton::LeftTrigger | PadButton::RightTrigger => trigger(&mut canvas, &g, *b == PadButton::RightTrigger, style.family),
            PadButton::View | PadButton::Menu | PadButton::Guide => small_button(&mut canvas, &g, *b, style.family),
            PadButton::Touchpad => touchpad(&mut canvas, &g),
        },
        Glyph::DPad(d) => dpad(&mut canvas, &g, *d),
        Glyph::Stick { right, dir } => stick(&mut canvas, &g, *right, *dir, style.family),
        Glyph::Key(k) => keycap(&mut canvas, &g, k),
        Glyph::Mouse(b) => mouse(&mut canvas, &g, *b),
    }
    canvas
}

/// A disc with an outline ring: (outer radius, inner radius).
fn disc(canvas: &mut Canvas, g: &G, edge: Rgba, body: Rgba) -> (f32, f32) {
    let r = g.h.min(g.w) / 2.0 - if g.pixel_art { 0.01 } else { g.m };
    let ring = g.line(g.h * 0.075);
    canvas.fill(&Shape::Circle { cx: g.cx(), cy: g.cy(), r }, g.c(edge));
    canvas.fill(&Shape::Circle { cx: g.cx(), cy: g.cy(), r: r - ring }, g.c(body));
    (r, r - ring)
}

fn face(canvas: &mut Canvas, g: &G, b: PadButton, style: &GlyphStyle) {
    match style.family {
        PadFamily::Xbox => {
            let (col, letter) = match b {
                PadButton::South => (XBOX_A, "A"),
                PadButton::East => (XBOX_B, "B"),
                PadButton::West => (XBOX_X, "X"),
                _ => (XBOX_Y, "Y"),
            };
            match style.face {
                FaceStyle::Colored => {
                    let (_, inner) = disc(canvas, g, col.scale(0.55), col);
                    // A soft highlight on the upper half (not in pixel art: it would band).
                    if !g.pixel_art && g.h >= 20.0 {
                        let hl =
                            Shape::Circle { cx: g.cx(), cy: g.cy(), r: inner }.and(Shape::Circle { cx: g.cx(), cy: g.cy() - inner * 0.55, r: inner * 0.85 });
                        canvas.fill_alpha(&hl, WHITE, 0.16);
                    }
                    let fg = if col == XBOX_Y { DARK_LABEL } else { LABEL };
                    text(canvas, g, letter, g.cx(), g.cy(), g.h * 0.5, inner * 1.6, g.c(fg));
                }
                FaceStyle::Dark => {
                    let (_, inner) = disc(canvas, g, EDGE, Rgba::hex(0x25272c));
                    text(canvas, g, letter, g.cx(), g.cy(), g.h * 0.5, inner * 1.6, g.c(col.lighten(0.12)));
                }
            }
        }
        PadFamily::PlayStation => {
            let (_, inner) = disc(canvas, g, EDGE, Rgba::hex(0x25272c));
            let sw = g.line(g.h * 0.085);
            let (cx, cy, k) = (g.cx(), g.cy(), inner * 0.48);
            let (shape, col) = match b {
                PadButton::South => (
                    Shape::Union(vec![Shape::seg((cx - k, cy - k), (cx + k, cy + k), sw / 2.0), Shape::seg((cx + k, cy - k), (cx - k, cy + k), sw / 2.0)]),
                    PS_CROSS,
                ),
                PadButton::East => (Shape::Circle { cx, cy, r: k * 1.05 }.outline(sw), PS_CIRCLE),
                PadButton::West => (Shape::rect(cx - k * 0.95, cy - k * 0.95, cx + k * 0.95, cy + k * 0.95, 0.0).outline(sw), PS_SQUARE),
                _ => (Shape::Polygon(vec![(cx, cy - k * 1.12), (cx + k * 1.15, cy + k * 0.8), (cx - k * 1.15, cy + k * 0.8)]).outline(sw), PS_TRIANGLE),
            };
            canvas.fill(&shape, g.c(col));
        }
        PadFamily::Nintendo => {
            // Positions follow the controller: east A, south B, north X, west Y.
            let letter = match b {
                PadButton::South => "B",
                PadButton::East => "A",
                PadButton::West => "Y",
                _ => "X",
            };
            let (_, inner) = disc(canvas, g, EDGE, BODY);
            text(canvas, g, letter, g.cx(), g.cy(), g.h * 0.5, inner * 1.6, g.c(LABEL));
        }
    }
}

fn shoulder_label(right: bool, family: PadFamily, trigger: bool) -> &'static str {
    match (family, trigger, right) {
        (PadFamily::Xbox, false, false) => "LB",
        (PadFamily::Xbox, false, true) => "RB",
        (PadFamily::Xbox, true, false) => "LT",
        (PadFamily::Xbox, true, true) => "RT",
        (PadFamily::PlayStation, false, false) => "L1",
        (PadFamily::PlayStation, false, true) => "R1",
        (PadFamily::PlayStation, true, false) => "L2",
        (PadFamily::PlayStation, true, true) => "R2",
        (PadFamily::Nintendo, false, false) => "L",
        (PadFamily::Nintendo, false, true) => "R",
        (PadFamily::Nintendo, true, false) => "ZL",
        (PadFamily::Nintendo, true, true) => "ZR",
    }
}

/// An outlined body: the shape in the edge colour, then shrunk by the outline width in the body colour.
fn outlined(canvas: &mut Canvas, g: &G, shape: Shape, edge: Rgba, body: Rgba) {
    let ow = g.line(g.h * 0.07);
    canvas.fill(&shape, g.c(edge));
    canvas.fill(&shape.grow(-ow), g.c(body));
}

fn bumper(canvas: &mut Canvas, g: &G, right: bool, family: PadFamily) {
    let (x0, x1) = (g.m, g.w - g.m);
    let (y0, y1) = ((g.h * 0.17).round(), (g.h * 0.83).round());
    let big = g.h * 0.42;
    let small = g.h * 0.16;
    // The outer top corner is rounder, like the real bumper.
    let r = if right { [small, big, small, small] } else { [big, small, small, small] };
    outlined(canvas, g, Shape::RoundRect { x0, y0, x1, y1, r }, EDGE, BODY);
    text(canvas, g, shoulder_label(right, family, false), g.cx(), (y0 + y1) / 2.0, g.h * 0.36, g.w * 0.7, g.c(LABEL));
}

fn trigger(canvas: &mut Canvas, g: &G, right: bool, family: PadFamily) {
    let (x0, x1, y0, y1) = (g.m, g.w - g.m, g.m, g.h - g.m);
    let top = (x1 - x0) * 0.46;
    let bottom = g.h * 0.14;
    outlined(canvas, g, Shape::RoundRect { x0, y0, x1, y1, r: [top, top, bottom, bottom] }, EDGE, BODY);
    text(canvas, g, shoulder_label(right, family, true), g.cx(), g.h * 0.6, g.h * 0.34, g.w * 0.72, g.c(LABEL));
}

/// An arrow outside a body: dark rim so it reads on light and dark backgrounds alike.
fn rimmed_arrow(canvas: &mut Canvas, g: &G, x: f32, y: f32, size: f32, dir: u8, col: Rgba) {
    let a = arrow(x, y, size, dir);
    canvas.fill(&a.clone().grow(g.line(g.h * 0.04)), g.c(EDGE));
    canvas.fill(&a, g.c(col));
}

fn arrows(canvas: &mut Canvas, g: &G, cx: f32, cy: f32, dist: f32, size: f32, lit: [bool; 4]) {
    let pos = [(cx, cy - dist), (cx + dist, cy), (cx, cy + dist), (cx - dist, cy)];
    for (i, (x, y)) in pos.into_iter().enumerate() {
        rimmed_arrow(canvas, g, x, y, size, i as u8, if lit[i] { WHITE } else { DIM });
    }
}

fn dpad(canvas: &mut Canvas, g: &G, d: DPadDir) {
    let (cx, cy) = (g.cx(), g.cy());
    let half = g.h / 2.0 - if g.pixel_art { 0.01 } else { g.m };
    let arm = (g.h * 0.37 / 2.0).max(1.0);
    let r = arm * 0.35;
    let plus = Shape::Union(vec![Shape::rect(cx - half, cy - arm, cx + half, cy + arm, r), Shape::rect(cx - arm, cy - half, cx + arm, cy + half, r)]);
    outlined(canvas, g, plus, EDGE, BODY);
    let lit = lit_dpad(d);
    let ow = g.line(g.h * 0.07);
    // Lit arms get a lighter body so the direction reads at a glance.
    let arms = [
        Shape::rect(cx - arm + ow, cy - half + ow, cx + arm - ow, cy - arm * 0.6, r),
        Shape::rect(cx + arm * 0.6, cy - arm + ow, cx + half - ow, cy + arm - ow, r),
        Shape::rect(cx - arm + ow, cy + arm * 0.6, cx + arm - ow, cy + half - ow, r),
        Shape::rect(cx - half + ow, cy - arm + ow, cx - arm * 0.6, cy + arm - ow, r),
    ];
    for (i, a) in arms.iter().enumerate() {
        if lit[i] {
            canvas.fill(a, g.c(BODY_HI));
        }
    }
    let dist = half * 0.62;
    let size = arm * 0.62;
    let any = lit.iter().any(|l| *l);
    let pos = [(cx, cy - dist), (cx + dist, cy), (cx, cy + dist), (cx - dist, cy)];
    for (i, (x, y)) in pos.into_iter().enumerate() {
        let col = if lit[i] || !any { WHITE } else { DIM };
        canvas.fill(&arrow(x, y, size, i as u8), g.c(col));
    }
    if g.h >= 18.0 {
        canvas.fill(&Shape::Circle { cx, cy, r: arm * 0.32 }, g.c(EDGE));
    }
}

fn stick(canvas: &mut Canvas, g: &G, right: bool, dir: StickDir, family: PadFamily) {
    let (cx, cy) = (g.cx(), g.cy());
    let full = g.h / 2.0 - if g.pixel_art { 0.01 } else { g.m };
    let lit = lit_stick(dir);
    let press = dir == StickDir::Press;
    let r = if lit.is_some() {
        full * 0.6
    } else if press {
        full * 0.74
    } else {
        full
    };
    if press {
        // A ring around the stick: "press it in".
        let rw = g.line(g.h * 0.06);
        canvas.fill(&Shape::Circle { cx, cy, r: full - rw / 2.0 }.outline(rw), g.c(LABEL));
    }
    outlined(canvas, g, Shape::Circle { cx, cy, r }, EDGE, BODY);
    if r >= 6.0 && lit.is_none() {
        let rw = g.line(g.h * 0.04);
        canvas.fill(&Shape::Circle { cx, cy, r: r * 0.68 }.outline(rw), g.c(RING));
    }
    let side = if right { "R" } else { "L" };
    let label = match (lit.is_some(), press, family) {
        (true, _, _) => side.to_string(),
        (false, true, PadFamily::PlayStation) => format!("{side}3"),
        (false, _, _) => format!("{side}S"),
    };
    let cap = if lit.is_some() { g.h * 0.3 } else { r * 0.8 };
    text(canvas, g, &label, cx, cy, cap, r * 1.5, g.c(LABEL));
    if let Some(lit) = lit {
        arrows(canvas, g, cx, cy, full * 0.82, full * 0.2, lit);
    }
}

fn small_button(canvas: &mut Canvas, g: &G, b: PadButton, family: PadFamily) {
    let (_, inner) = disc(canvas, g, EDGE, BODY);
    let (cx, cy) = (g.cx(), g.cy());
    let sw = g.line(g.h * 0.07);
    let col = g.c(LABEL);
    match (b, family) {
        (PadButton::Guide, _) => {
            // A house: Warpzone draws no vendor logos.
            let k = inner * 0.55;
            let roof = Shape::Polygon(vec![(cx, cy - k), (cx + k, cy - k * 0.05), (cx - k, cy - k * 0.05)]);
            let wall = Shape::rect(cx - k * 0.62, cy - k * 0.2, cx + k * 0.62, cy + k * 0.8, 0.0);
            canvas.fill(&Shape::Union(vec![roof, wall]), col);
            if g.h >= 16.0 {
                canvas.fill(&Shape::rect(cx - k * 0.2, cy + k * 0.25, cx + k * 0.2, cy + k * 0.8, 0.0), g.c(BODY));
            }
        }
        (PadButton::View, PadFamily::Xbox) => {
            // Two overlapping windows.
            let k = inner * 0.36;
            let back = Shape::rect(cx - k * 0.6, cy - k * 1.0, cx + k * 1.2, cy + k * 0.5, k * 0.15);
            let front = Shape::rect(cx - k * 1.2, cy - k * 0.5, cx + k * 0.6, cy + k * 1.0, k * 0.15);
            canvas.fill(&back.outline(sw), col);
            canvas.fill(&front.clone(), g.c(BODY));
            canvas.fill(&front.outline(sw), col);
        }
        (PadButton::Menu, PadFamily::Xbox) | (PadButton::Menu, PadFamily::PlayStation) => {
            let k = inner * 0.5;
            // Whole-pixel lines with at least one pixel between them, or
            // small menus turn into a grey block.
            let sw = if g.h < 40.0 { sw.round().max(1.0) } else { sw };
            let step = (k * 0.55).max(sw + 1.0).round();
            let y0 = if sw as i32 % 2 == 1 { cy.floor() + 0.5 } else { cy.round() };
            let lines: Vec<Shape> = [-1.0, 0.0, 1.0].iter().map(|i| Shape::seg((cx - k, y0 + i * step), (cx + k, y0 + i * step), sw / 2.0)).collect();
            canvas.fill(&Shape::Union(lines), col);
        }
        (PadButton::View, PadFamily::PlayStation) => {
            // Create/Share: a small pill with three rays above.
            let k = inner * 0.5;
            canvas.fill(&Shape::rect(cx - k * 0.32, cy - k * 0.2, cx + k * 0.32, cy + k * 0.95, k * 0.3).outline(sw), col);
            let rays: Vec<Shape> = [(-0.7, -0.55), (0.0, -0.8), (0.7, -0.55)]
                .iter()
                .map(|(dx, dy)| Shape::seg((cx + dx * k * 0.75, cy + dy * k * 0.75), (cx + dx * k, cy + dy * k), sw / 2.0))
                .collect();
            canvas.fill(&Shape::Union(rays), col);
        }
        (PadButton::View, PadFamily::Nintendo) => {
            let k = inner * 0.5;
            canvas.fill(&Shape::seg((cx - k, cy), (cx + k, cy), sw * 0.65), col);
        }
        _ => {
            // Nintendo +.
            let k = inner * 0.5;
            canvas.fill(&Shape::Union(vec![Shape::seg((cx - k, cy), (cx + k, cy), sw * 0.65), Shape::seg((cx, cy - k), (cx, cy + k), sw * 0.65)]), col);
        }
    }
}

fn touchpad(canvas: &mut Canvas, g: &G) {
    let (x0, x1) = (g.m, g.w - g.m);
    let (y0, y1) = ((g.h * 0.2).round(), (g.h * 0.8).round());
    outlined(canvas, g, Shape::RoundRect { x0, y0, x1, y1, r: [g.h * 0.12, g.h * 0.12, g.h * 0.28, g.h * 0.28] }, EDGE, BODY);
    canvas.fill(&Shape::Circle { cx: g.cx(), cy: g.cy(), r: (g.h * 0.09).max(0.8) }, g.c(LABEL));
}

fn keycap(canvas: &mut Canvas, g: &G, k: &Key) {
    let (x0, y0, x1, y1) = (g.m, g.m, g.w - g.m, g.h - g.m);
    let r = g.h * 0.16;
    let ow = g.line(g.h * 0.05);
    let base = Shape::rect(x0, y0, x1, y1, r);
    canvas.fill(&base, g.c(KEY_EDGE));
    canvas.fill(&base.clone().grow(-ow), g.c(KEY_SIDE));
    // The key's top face: thicker side below, as seen from the front.
    let lip = g.line(g.h * 0.1);
    let top = Shape::rect(x0 + ow, y0 + ow, x1 - ow, y1 - ow - lip, (r - ow).max(0.0));
    canvas.fill(&top, g.c(KEY_TOP));
    let (fx, fy) = ((x0 + x1) / 2.0, (y0 + ow + y1 - ow - lip) / 2.0);
    let face_h = y1 - y0 - 2.0 * ow - lip;
    let col = g.c(KEY_LABEL);
    let sw = g.line(g.h * 0.075);
    match key_face(k) {
        KeyFace::Text(t) => {
            let cap = key_cap_height(&t, g.h).min(face_h * 0.7);
            text(canvas, g, &t, fx, fy, cap, (x1 - x0) - 2.0 * ow - g.h * 0.12, col);
        }
        KeyFace::Icon(icon) => {
            let s = face_h * 0.3;
            let shape = match icon {
                KeyIcon::Arrow(d) => {
                    let (dx, dy) = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][d as usize];
                    let tail = (fx - dx * s * 1.1, fy - dy * s * 1.1);
                    Shape::Union(vec![
                        Shape::seg(tail, (fx + dx * s * 0.2, fy + dy * s * 0.2), sw / 2.0),
                        arrow(fx + dx * s * 0.55, fy + dy * s * 0.55, s * 0.75, d),
                    ])
                }
                KeyIcon::Enter => {
                    // ↵: down from the top right, then left to an arrow head.
                    let (r, l, top, mid) = (fx + s * 1.3, fx - s * 1.1, fy - s * 0.9, fy + s * 0.5);
                    Shape::Union(vec![Shape::seg((r, top), (r, mid), sw / 2.0), Shape::seg((r, mid), (l + s * 0.4, mid), sw / 2.0), arrow(l, mid, s * 0.75, 3)])
                }
                KeyIcon::Backspace => {
                    let (l, r) = (fx - s * 1.4, fx + s * 1.4);
                    Shape::Union(vec![Shape::seg((l + s * 0.5, fy), (r, fy), sw / 2.0), arrow(l, fy, s * 0.75, 3)])
                }
                KeyIcon::Tab => {
                    let (l, r) = (fx - s * 1.4, fx + s * 1.2);
                    Shape::Union(vec![
                        Shape::seg((l, fy), (r - s * 0.5, fy), sw / 2.0),
                        arrow(r - s * 0.2, fy, s * 0.75, 1),
                        Shape::seg((r + s * 0.35, fy - s * 0.8), (r + s * 0.35, fy + s * 0.8), sw / 2.0),
                    ])
                }
                KeyIcon::Shift => {
                    let k = s * 1.15;
                    Shape::Polygon(vec![
                        (fx, fy - k),
                        (fx + k, fy),
                        (fx + k * 0.45, fy),
                        (fx + k * 0.45, fy + k),
                        (fx - k * 0.45, fy + k),
                        (fx - k * 0.45, fy),
                        (fx - k, fy),
                    ])
                    .outline(sw)
                }
            };
            canvas.fill(&shape, col);
        }
    }
}

fn mouse(canvas: &mut Canvas, g: &G, b: MouseButton) {
    let full_w = g.w - 2.0 * g.m;
    let full_h = g.h - 2.0 * g.m;
    let scale = if b == MouseButton::Move { 0.62 } else { 1.0 };
    let (cx, cy) = (g.cx(), g.cy());
    let (bw, bh) = (full_w * scale, full_h * scale);
    let (x0, x1, y0, y1) = (cx - bw / 2.0, cx + bw / 2.0, cy - bh / 2.0, cy + bh / 2.0);
    let body = Shape::rect(x0, y0, x1, y1, bw * 0.48);
    let ow = g.line(g.h * 0.05);
    canvas.fill(&body, g.c(KEY_EDGE));
    let inner = body.clone().grow(-ow);
    canvas.fill(&inner, g.c(MOUSE_BODY));
    let split = y0 + bh * 0.42;
    let hl = g.c(MOUSE_HI);
    match b {
        MouseButton::Left => canvas.fill(&inner.clone().and(Shape::rect(x0 - 1.0, y0 - 1.0, cx, split, 0.0)), hl),
        MouseButton::Right => canvas.fill(&inner.clone().and(Shape::rect(cx, y0 - 1.0, x1 + 1.0, split, 0.0)), hl),
        _ => {}
    }
    let lw = g.line(g.h * 0.035);
    canvas.fill(&Shape::Union(vec![Shape::seg((cx, y0), (cx, split), lw / 2.0), Shape::seg((x0, split), (x1, split), lw / 2.0)]), g.c(KEY_EDGE));
    // The wheel.
    let ww = (bw * 0.16).max(1.0);
    let wheel = Shape::rect(cx - ww / 2.0, y0 + bh * 0.1, cx + ww / 2.0, y0 + bh * 0.33, ww / 2.0);
    let wheel_lit = matches!(b, MouseButton::Middle | MouseButton::Wheel);
    canvas.fill(&wheel, if wheel_lit { hl } else { g.c(KEY_EDGE) });
    if b == MouseButton::Wheel && g.h >= 20.0 {
        let s = ww * 0.9;
        canvas.fill(&arrow(cx - bw * 0.27, y0 + bh * 0.15, s, 0), hl);
        canvas.fill(&arrow(cx - bw * 0.27, y0 + bh * 0.3, s, 2), hl);
    }
    if b == MouseButton::Move {
        let s = g.w * 0.1;
        let pos = [(cx, y0 - s * 0.9), (x1 + s * 0.9, cy), (cx, y1 + s * 0.9), (x0 - s * 0.9, cy)];
        for (i, (x, y)) in pos.into_iter().enumerate() {
            rimmed_arrow(canvas, g, x, y, s, i as u8, WHITE);
        }
    }
}
