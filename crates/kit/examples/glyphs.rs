//! Render every glyph in every family and style into PNG sheets:
//! `cargo run -p warpzone-kit --example glyphs [out-dir]` (default `scratch/`).

use warpzone_kit::input::glyphs::{FaceStyle, Glyph, GlyphStyle, Image, Key, MouseButton, glyph_width, pad_glyphs, rasterize};
use warpzone_kit::input::{AtlasBuilder, PadFamily};

fn keys() -> Vec<Glyph> {
    let mut v: Vec<Glyph> = [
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
        Key::F(1),
        Key::F(12),
    ]
    .into_iter()
    .map(Glyph::Key)
    .collect();
    v.extend("AWSDQEXYZ019".chars().map(|c| Glyph::Key(Key::Char(c))));
    v.push(Glyph::Key(Key::Label("PgUp".into())));
    v.extend([MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Wheel, MouseButton::Move].map(Glyph::Mouse));
    v
}

/// One row per (size, style): every glyph side by side on a background.
fn sheet(rows: &[(u32, GlyphStyle)], glyphs: &[Glyph], bg: [u8; 4]) -> Image {
    let gap = 6;
    let widths: Vec<u32> = rows.iter().map(|(s, st)| glyphs.iter().map(|g| glyph_width(g, *s, st) + gap).sum::<u32>() + gap).collect();
    let w = *widths.iter().max().unwrap();
    let h = rows.iter().map(|(s, _)| s + gap).sum::<u32>() + gap;
    let mut img = Image::new(w, h);
    for px in img.rgba.chunks_mut(4) {
        px.copy_from_slice(&bg);
    }
    let mut y = gap;
    for (size, style) in rows {
        let mut x = gap;
        for g in glyphs {
            let gi = rasterize(g, *size, style);
            // Blend over the background.
            for gy in 0..gi.height {
                for gx in 0..gi.width {
                    let s = gi.pixel(gx, gy);
                    let i = (((y + gy) * w + x + gx) * 4) as usize;
                    let a = s[3] as u32;
                    for (c, v) in s.iter().take(3).enumerate() {
                        img.rgba[i + c] = ((*v as u32 * a + img.rgba[i + c] as u32 * (255 - a)) / 255) as u8;
                    }
                }
            }
            x += gi.width + gap;
        }
        y += size + gap;
    }
    img
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "scratch".into()));
    std::fs::create_dir_all(&out).unwrap();
    let pad = pad_glyphs();
    let mut rows = Vec::new();
    for family in [PadFamily::Xbox, PadFamily::PlayStation, PadFamily::Nintendo] {
        for size in [16, 24, 32, 48] {
            rows.push((size, GlyphStyle::family(family)));
        }
    }
    rows.push((32, GlyphStyle { face: FaceStyle::Dark, ..Default::default() }));
    rows.push((32, GlyphStyle { pressed: true, ..Default::default() }));
    for size in [8, 12, 16, 21, 32] {
        rows.push((size, GlyphStyle::default().pixel_art(true)));
    }
    rows.push((96, GlyphStyle::default()));
    for (name, bg) in [("dark", [24, 26, 32, 255]), ("light", [236, 236, 240, 255])] {
        let p = out.join(format!("glyphs-pad-{name}.png"));
        std::fs::write(&p, sheet(&rows, &pad, bg).to_png()).unwrap();
        println!("{}", p.display());
    }
    let key_rows: Vec<(u32, GlyphStyle)> = vec![
        (16, GlyphStyle::default()),
        (24, GlyphStyle::default()),
        (40, GlyphStyle::default()),
        (12, GlyphStyle::default().pixel_art(true)),
        (24, GlyphStyle::default().pixel_art(true)),
    ];
    let p = out.join("glyphs-keys.png");
    std::fs::write(&p, sheet(&key_rows, &keys(), [24, 26, 32, 255]).to_png()).unwrap();
    println!("{}", p.display());
    let atlas = AtlasBuilder::new(32, GlyphStyle::default()).add_pad().add_all(keys()).build();
    let p = out.join("glyphs-atlas-32.png");
    std::fs::write(&p, atlas.image.to_png()).unwrap();
    println!("{} ({} glyphs, {}x{})", p.display(), atlas.entries.len(), atlas.image.width, atlas.image.height);
}
