//! Button glyphs, rasterised from code at any size.
//!
//! ```
//! use warpzone_kit::input::{Glyph, GlyphStyle, PadButton, rasterize};
//! let img = rasterize(&Glyph::Button(PadButton::South), 32, &GlyphStyle::default());
//! assert_eq!((img.width, img.height), (32, 32));
//! assert_eq!(img.rgba.len(), 32 * 32 * 4);
//! ```

use super::PadFamily;
use serde::{Deserialize, Serialize};

/// A controller button, by position (SDL naming), not by label: `South` is
/// A on Xbox, Cross on PlayStation and B on Nintendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    /// Xbox View, PlayStation Create/Share, Nintendo −.
    View,
    /// Xbox Menu, PlayStation Options, Nintendo +.
    Menu,
    /// The home button (drawn as a house: no vendor logos).
    Guide,
    /// PlayStation touchpad click.
    Touchpad,
}

/// D-pad, with the highlighted direction(s).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DPadDir {
    /// The whole d-pad, nothing highlighted.
    #[default]
    None,
    Up,
    Down,
    Left,
    Right,
    UpDown,
    LeftRight,
    All,
}

/// Analog stick: move in a direction, or press (click).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StickDir {
    /// The stick (any use).
    #[default]
    None,
    Up,
    Down,
    Left,
    Right,
    UpDown,
    LeftRight,
    /// Move in any direction (four arrows).
    All,
    /// Click the stick (L3/R3).
    Press,
}

/// Keyboard keys drawn as keycaps.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Key {
    Esc,
    Enter,
    Space,
    Tab,
    Backspace,
    Shift,
    Ctrl,
    Alt,
    Up,
    Down,
    Left,
    Right,
    /// F1..F24.
    F(u8),
    /// A letter, digit or symbol key.
    Char(char),
    /// Anything else, by its label (`"PgUp"`, `"Del"`).
    Label(String),
}

/// Mouse glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Wheel,
    Move,
}

/// Everything the rasteriser can draw.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Glyph {
    Button(PadButton),
    DPad(DPadDir),
    Stick { right: bool, dir: StickDir },
    Key(Key),
    Mouse(MouseButton),
}

const BUTTON_NAMES: [(PadButton, &str); 12] = [
    (PadButton::South, "south"),
    (PadButton::East, "east"),
    (PadButton::West, "west"),
    (PadButton::North, "north"),
    (PadButton::LeftBumper, "lb"),
    (PadButton::RightBumper, "rb"),
    (PadButton::LeftTrigger, "lt"),
    (PadButton::RightTrigger, "rt"),
    (PadButton::View, "view"),
    (PadButton::Menu, "menu"),
    (PadButton::Guide, "guide"),
    (PadButton::Touchpad, "touchpad"),
];

const DPAD_NAMES: [(DPadDir, &str); 8] = [
    (DPadDir::None, ""),
    (DPadDir::Up, "-up"),
    (DPadDir::Down, "-down"),
    (DPadDir::Left, "-left"),
    (DPadDir::Right, "-right"),
    (DPadDir::UpDown, "-updown"),
    (DPadDir::LeftRight, "-leftright"),
    (DPadDir::All, "-all"),
];

const STICK_NAMES: [(StickDir, &str); 9] = [
    (StickDir::None, ""),
    (StickDir::Up, "-up"),
    (StickDir::Down, "-down"),
    (StickDir::Left, "-left"),
    (StickDir::Right, "-right"),
    (StickDir::UpDown, "-updown"),
    (StickDir::LeftRight, "-leftright"),
    (StickDir::All, "-all"),
    (StickDir::Press, "-press"),
];

const KEY_NAMES: [(Key, &str); 12] = [
    (Key::Esc, "esc"),
    (Key::Enter, "enter"),
    (Key::Space, "space"),
    (Key::Tab, "tab"),
    (Key::Backspace, "backspace"),
    (Key::Shift, "shift"),
    (Key::Ctrl, "ctrl"),
    (Key::Alt, "alt"),
    (Key::Up, "up"),
    (Key::Down, "down"),
    (Key::Left, "left"),
    (Key::Right, "right"),
];

const MOUSE_NAMES: [(MouseButton, &str); 5] =
    [(MouseButton::Left, "left"), (MouseButton::Right, "right"), (MouseButton::Middle, "middle"), (MouseButton::Wheel, "wheel"), (MouseButton::Move, "move")];

impl Glyph {
    /// Parse a glyph name (the C API and config files use them):
    ///
    /// * buttons by position: `south east west north` (also `a b x y`, the
    ///   Xbox labels of those positions), `lb rb lt rt view menu guide touchpad`;
    /// * `dpad`, `dpad-up|down|left|right|updown|leftright|all`;
    /// * `ls`, `rs`, with `-up|down|left|right|updown|leftright|all|press`;
    /// * `key:esc|enter|space|tab|backspace|shift|ctrl|alt|up|down|left|right`,
    ///   `key:f1`..`key:f24`, `key:<one character>`, `key:<any label>`;
    /// * `mouse:left|right|middle|wheel|move`.
    pub fn from_name(name: &str) -> Option<Glyph> {
        if let Some(k) = name.strip_prefix("key:") {
            if k.is_empty() {
                return None;
            }
            let lower = k.to_ascii_lowercase();
            if let Some((key, _)) = KEY_NAMES.iter().find(|(_, n)| *n == lower) {
                return Some(Glyph::Key(key.clone()));
            }
            if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=24).contains(n)) {
                return Some(Glyph::Key(Key::F(n)));
            }
            let mut chars = k.chars();
            return Some(match (chars.next(), chars.next()) {
                (Some(c), None) => Glyph::Key(Key::Char(c)),
                _ => Glyph::Key(Key::Label(k.to_string())),
            });
        }
        let name = name.to_ascii_lowercase();
        if let Some(m) = name.strip_prefix("mouse:") {
            return MOUSE_NAMES.iter().find(|(_, n)| *n == m).map(|(b, _)| Glyph::Mouse(*b));
        }
        let alias = match name.as_str() {
            "a" => "south",
            "b" => "east",
            "x" => "west",
            "y" => "north",
            n => n,
        };
        if let Some((b, _)) = BUTTON_NAMES.iter().find(|(_, n)| *n == alias) {
            return Some(Glyph::Button(*b));
        }
        if let Some(rest) = name.strip_prefix("dpad") {
            return DPAD_NAMES.iter().find(|(_, n)| *n == rest).map(|(d, _)| Glyph::DPad(*d));
        }
        for (prefix, right) in [("ls", false), ("rs", true)] {
            if let Some(rest) = name.strip_prefix(prefix) {
                return STICK_NAMES.iter().find(|(_, n)| *n == rest).map(|(d, _)| Glyph::Stick { right, dir: *d });
            }
        }
        None
    }

    /// The name [`Glyph::from_name`] reads back.
    pub fn name(&self) -> String {
        match self {
            Glyph::Button(b) => BUTTON_NAMES.iter().find(|(x, _)| x == b).map(|(_, n)| n.to_string()).expect("every button is named"),
            Glyph::DPad(d) => format!("dpad{}", DPAD_NAMES.iter().find(|(x, _)| x == d).map(|(_, n)| *n).expect("named")),
            Glyph::Stick { right, dir } => {
                format!("{}{}", if *right { "rs" } else { "ls" }, STICK_NAMES.iter().find(|(x, _)| x == dir).map(|(_, n)| *n).expect("named"))
            }
            Glyph::Key(Key::F(n)) => format!("key:f{n}"),
            Glyph::Key(Key::Char(c)) => format!("key:{c}"),
            Glyph::Key(Key::Label(l)) => format!("key:{l}"),
            Glyph::Key(k) => format!("key:{}", KEY_NAMES.iter().find(|(x, _)| x == k).map(|(_, n)| *n).expect("named")),
            Glyph::Mouse(m) => format!("mouse:{}", MOUSE_NAMES.iter().find(|(x, _)| x == m).map(|(_, n)| *n).expect("named")),
        }
    }
}

/// Face button look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FaceStyle {
    /// Coloured disc with a light letter (Xbox 360 style; the default).
    #[default]
    Colored,
    /// Dark disc with a coloured letter (Xbox One / Series style).
    Dark,
}

/// How glyphs look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GlyphStyle {
    pub family: PadFamily,
    /// No anti-aliasing: every pixel fully on or off (retro games), labels
    /// from a bitmap font at integer scale.
    pub pixel_art: bool,
    pub face: FaceStyle,
    /// Draw the button held down (darker, for "hold" feedback).
    pub pressed: bool,
}

impl GlyphStyle {
    pub fn family(family: PadFamily) -> GlyphStyle {
        GlyphStyle { family, ..Default::default() }
    }
    pub fn pixel_art(mut self, on: bool) -> GlyphStyle {
        self.pixel_art = on;
        self
    }
}

/// Straight-alpha RGBA8 pixels, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Image {
        Image { width, height, rgba: vec![0; (width * height * 4) as usize] }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    /// Copy `src` into this image at (x, y) (no blending).
    pub fn blit(&mut self, src: &Image, x: u32, y: u32) {
        for row in 0..src.height {
            let dy = y + row;
            if dy >= self.height {
                break;
            }
            let w = src.width.min(self.width.saturating_sub(x));
            let s = (row * src.width * 4) as usize;
            let d = ((dy * self.width + x) * 4) as usize;
            self.rgba[d..d + (w * 4) as usize].copy_from_slice(&src.rgba[s..s + (w * 4) as usize]);
        }
    }

    /// SHA-256 of the pixels (with the size), for snapshot tests.
    pub fn hash(&self) -> String {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(self.width.to_le_bytes());
        h.update(self.height.to_le_bytes());
        h.update(&self.rgba);
        hex::encode(h.finalize())
    }

    /// Encode as PNG (uncompressed deflate: no dependency, fine for sheets
    /// and screenshots; games upload [`Image::rgba`] straight to a texture).
    pub fn to_png(&self) -> Vec<u8> {
        png::encode(self.width, self.height, &self.rgba)
    }
}

/// Width of a glyph drawn `height` pixels tall (most glyphs are square;
/// bumpers, triggers, the touchpad, keycaps with long labels and the mouse
/// are not).
pub fn glyph_width(glyph: &Glyph, height: u32, style: &GlyphStyle) -> u32 {
    super::draw::width(glyph, height, style)
}

/// Draw a glyph `size` pixels tall (width: [`glyph_width`]).
pub fn rasterize(glyph: &Glyph, size: u32, style: &GlyphStyle) -> Image {
    let c = super::draw::draw(glyph, size, style);
    Image { width: c.w, height: c.h, rgba: c.into_rgba8() }
}

/// Where a glyph sits in an atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasEntry {
    pub glyph: Glyph,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Many glyphs of one size and style in one image (one texture upload).
#[derive(Clone, Debug)]
pub struct GlyphAtlas {
    pub image: Image,
    pub size: u32,
    pub style: GlyphStyle,
    pub entries: Vec<AtlasEntry>,
}

impl GlyphAtlas {
    pub fn get(&self, glyph: &Glyph) -> Option<&AtlasEntry> {
        self.entries.iter().find(|e| &e.glyph == glyph)
    }
}

/// Builds a [`GlyphAtlas`]: shelf packing into a power-of-two-wide image.
#[derive(Clone, Debug)]
pub struct AtlasBuilder {
    size: u32,
    style: GlyphStyle,
    padding: u32,
    glyphs: Vec<Glyph>,
}

impl AtlasBuilder {
    pub fn new(size: u32, style: GlyphStyle) -> AtlasBuilder {
        AtlasBuilder { size: size.max(1), style, padding: 1, glyphs: Vec::new() }
    }

    /// Empty pixels around each glyph (default 1; use 2+ with mipmaps or
    /// linear filtering at fractional positions).
    pub fn padding(mut self, px: u32) -> AtlasBuilder {
        self.padding = px;
        self
    }

    pub fn add_glyph(mut self, glyph: Glyph) -> AtlasBuilder {
        if !self.glyphs.contains(&glyph) {
            self.glyphs.push(glyph);
        }
        self
    }

    pub fn add_all(mut self, glyphs: impl IntoIterator<Item = Glyph>) -> AtlasBuilder {
        for g in glyphs {
            self = self.add_glyph(g);
        }
        self
    }

    /// Every controller glyph (buttons, d-pad and stick variants).
    pub fn add_pad(self) -> AtlasBuilder {
        self.add_all(pad_glyphs())
    }

    pub fn build(self) -> GlyphAtlas {
        let images: Vec<(Glyph, Image)> = self.glyphs.iter().map(|g| (g.clone(), rasterize(g, self.size, &self.style))).collect();
        let pad = self.padding;
        // Width: enough for about a square layout, rounded up to a power of two.
        let area: u64 = images.iter().map(|(_, i)| ((i.width + pad * 2) as u64) * ((i.height + pad * 2) as u64)).sum();
        let widest = images.iter().map(|(_, i)| i.width + pad * 2).max().unwrap_or(1);
        let width = ((area as f64).sqrt().ceil() as u32).max(widest).next_power_of_two();
        let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
        let mut placed = Vec::new();
        for (g, img) in images {
            let (w, h) = (img.width + pad * 2, img.height + pad * 2);
            if x + w > width {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            placed.push((g, img, x + pad, y + pad));
            x += w;
            shelf = shelf.max(h);
        }
        let height = (y + shelf).max(1);
        let mut image = Image::new(width, height);
        let mut entries = Vec::new();
        for (g, img, px, py) in placed {
            image.blit(&img, px, py);
            entries.push(AtlasEntry { glyph: g, x: px, y: py, w: img.width, h: img.height });
        }
        GlyphAtlas { image, size: self.size, style: self.style, entries }
    }
}

/// Every controller glyph: buttons, every d-pad and stick variant.
pub fn pad_glyphs() -> Vec<Glyph> {
    use PadButton::*;
    let mut v: Vec<Glyph> =
        [South, East, West, North, LeftBumper, RightBumper, LeftTrigger, RightTrigger, View, Menu, Guide, Touchpad].into_iter().map(Glyph::Button).collect();
    for d in [DPadDir::None, DPadDir::Up, DPadDir::Down, DPadDir::Left, DPadDir::Right, DPadDir::UpDown, DPadDir::LeftRight, DPadDir::All] {
        v.push(Glyph::DPad(d));
    }
    for right in [false, true] {
        for dir in [
            StickDir::None,
            StickDir::Up,
            StickDir::Down,
            StickDir::Left,
            StickDir::Right,
            StickDir::UpDown,
            StickDir::LeftRight,
            StickDir::All,
            StickDir::Press,
        ] {
            v.push(Glyph::Stick { right, dir });
        }
    }
    v
}

mod png {
    //! Minimal PNG writer: stored (uncompressed) deflate blocks.

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for b in data {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    pub fn encode(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut raw = Vec::with_capacity((w * 4 + 1) as usize * h as usize);
        for row in rgba.chunks((w * 4).max(1) as usize).take(h as usize) {
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let mut z = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
        for (i, b) in blocks.iter().enumerate() {
            z.push(if i + 1 == blocks.len() { 1 } else { 0 });
            z.extend_from_slice(&(b.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
            z.extend_from_slice(b);
        }
        if blocks.is_empty() {
            z.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for x in &raw {
            a = (a + *x as u32) % 65521;
            b = (b + a) % 65521;
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[cfg(test)]
    #[test]
    fn crc_known_value() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_glyphs() -> Vec<Glyph> {
        let mut v = pad_glyphs();
        for k in [
            Key::Esc,
            Key::Enter,
            Key::Space,
            Key::Tab,
            Key::Backspace,
            Key::Shift,
            Key::Ctrl,
            Key::Alt,
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::F(5),
            Key::Char('w'),
            Key::Label("PgUp".into()),
        ] {
            v.push(Glyph::Key(k));
        }
        for m in [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Wheel, MouseButton::Move] {
            v.push(Glyph::Mouse(m));
        }
        v
    }

    fn styles() -> Vec<(&'static str, GlyphStyle)> {
        vec![
            ("xbox", GlyphStyle::family(PadFamily::Xbox)),
            ("ps", GlyphStyle::family(PadFamily::PlayStation)),
            ("nintendo", GlyphStyle::family(PadFamily::Nintendo)),
            ("dark", GlyphStyle { face: FaceStyle::Dark, ..Default::default() }),
            ("pressed", GlyphStyle { pressed: true, ..Default::default() }),
            ("pixel", GlyphStyle::default().pixel_art(true)),
            ("pixel-ps", GlyphStyle::family(PadFamily::PlayStation).pixel_art(true)),
        ]
    }

    /// One hash over every glyph at several sizes, per style.
    fn sheet_hash(style: &GlyphStyle) -> String {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        for size in [9, 12, 16, 24, 32, 57] {
            for g in all_glyphs() {
                h.update(rasterize(&g, size, style).hash().as_bytes());
            }
        }
        hex::encode(h.finalize())[..16].to_string()
    }

    /// Pixel snapshots: a change to any glyph changes these. When a change
    /// is intended, look at `cargo run -p warpzone-kit --example glyphs`
    /// and update the hashes (`WZ_PRINT_GLYPH_HASHES=1` prints them).
    #[test]
    fn snapshots() {
        let expected: &[(&str, &str)] = &[
            ("xbox", "875f06643fc8a28e"),
            ("ps", "c4feefbc348ececf"),
            ("nintendo", "9a9a52f7b53b4125"),
            ("dark", "d65e9cda66364617"),
            ("pressed", "aad4d2c4b5dba037"),
            ("pixel", "f9b56f81811a598d"),
            ("pixel-ps", "057d63cde4816f05"),
        ];
        let got: Vec<(&str, String)> = styles().into_iter().map(|(n, s)| (n, sheet_hash(&s))).collect();
        if std::env::var_os("WZ_PRINT_GLYPH_HASHES").is_some() {
            for (n, h) in &got {
                println!("(\"{n}\", \"{h}\"),");
            }
        }
        for (n, h) in expected {
            let g = &got.iter().find(|(m, _)| m == n).unwrap().1;
            assert_eq!(g, h, "glyph pixels of style {n} changed");
        }
    }

    #[test]
    fn sizes_and_pixel_art() {
        for (_, st) in styles() {
            for g in all_glyphs() {
                for size in [8, 13, 32] {
                    let img = rasterize(&g, size, &st);
                    assert_eq!(img.height, size);
                    assert_eq!(img.width, glyph_width(&g, size, &st));
                    assert_eq!(img.rgba.len() as u32, img.width * img.height * 4);
                    let opaque = img.rgba.chunks(4).filter(|p| p[3] > 0).count();
                    assert!(opaque as u32 > img.width * img.height / 5, "{g:?} at {size} is almost empty");
                    if st.pixel_art {
                        assert!(img.rgba.chunks(4).all(|p| p[3] == 0 || p[3] == 255), "{g:?} has partial alpha in pixel art");
                    }
                }
            }
        }
    }

    #[test]
    fn face_buttons_look_right() {
        let a = rasterize(&Glyph::Button(PadButton::South), 32, &GlyphStyle::default());
        // Green ring, transparent corners, a light letter in the middle column.
        assert_eq!(a.pixel(0, 0)[3], 0);
        let ring = a.pixel(16, 3);
        assert!(ring[1] > ring[0] && ring[1] > ring[2], "green: {ring:?}");
        let column: Vec<[u8; 4]> = (8..24).map(|y| a.pixel(16, y)).collect();
        assert!(column.iter().any(|p| p[0] > 230 && p[1] > 230 && p[2] > 230), "white letter");
        let b = rasterize(&Glyph::Button(PadButton::East), 32, &GlyphStyle::default());
        let ring = b.pixel(16, 3);
        assert!(ring[0] > ring[1], "red: {ring:?}");
        // Nintendo's south button is B, Xbox's is A: different pixels.
        let n = rasterize(&Glyph::Button(PadButton::South), 32, &GlyphStyle::family(PadFamily::Nintendo));
        assert_ne!(n, a);
    }

    #[test]
    fn keycaps_grow_with_their_label() {
        let st = GlyphStyle::default();
        let w = |k: Key| glyph_width(&Glyph::Key(k), 24, &st);
        assert_eq!(w(Key::Char('A')), 24);
        assert!(w(Key::Ctrl) > 24);
        assert!(w(Key::Space) >= 52);
        assert!(w(Key::Label("PageDown".into())) > w(Key::Ctrl));
    }

    #[test]
    fn atlas_packs_without_overlap() {
        let atlas = AtlasBuilder::new(24, GlyphStyle::default()).add_pad().add_glyph(Glyph::Key(Key::Space)).add_glyph(Glyph::Key(Key::Space)).build();
        assert_eq!(atlas.entries.len(), pad_glyphs().len() + 1);
        assert!(atlas.image.width.is_power_of_two());
        for (i, a) in atlas.entries.iter().enumerate() {
            assert!(a.x + a.w <= atlas.image.width && a.y + a.h <= atlas.image.height);
            for b in &atlas.entries[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        let e = atlas.get(&Glyph::Button(PadButton::North)).unwrap();
        let single = rasterize(&e.glyph, 24, &atlas.style);
        assert_eq!(atlas.image.pixel(e.x + 12, e.y + 12), single.pixel(12, 12));
    }

    #[test]
    fn names_roundtrip() {
        for g in all_glyphs() {
            assert_eq!(Glyph::from_name(&g.name()), Some(g.clone()), "{}", g.name());
        }
        assert_eq!(Glyph::from_name("A"), Some(Glyph::Button(PadButton::South)));
        assert_eq!(Glyph::from_name("key:Q"), Some(Glyph::Key(Key::Char('Q'))));
        assert_eq!(Glyph::from_name("key:ESC"), Some(Glyph::Key(Key::Esc)));
        assert_eq!(Glyph::from_name("key:F11"), Some(Glyph::Key(Key::F(11))));
        assert_eq!(Glyph::from_name("key:F99"), Some(Glyph::Key(Key::Label("F99".into()))));
        assert_eq!(Glyph::from_name("rs-press"), Some(Glyph::Stick { right: true, dir: StickDir::Press }));
        assert_eq!(Glyph::from_name("dpad-sideways"), None);
        assert_eq!(Glyph::from_name("nope"), None);
        assert_eq!(Glyph::from_name("key:"), None);
    }

    #[test]
    fn png_header() {
        let png = rasterize(&Glyph::DPad(DPadDir::Up), 16, &GlyphStyle::default()).to_png();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
    }
}
