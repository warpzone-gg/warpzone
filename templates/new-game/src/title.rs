//! The title screen, drawn from nothing but code and our own fonts. No file from
//! any other game belongs here, or anywhere in this repository.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use warpzone_kit::i18n::{self, Arg};

const LATIN: &[u8] = include_bytes!("../assets/fonts/RussoOne-Regular.ttf");
const CHINESE: &[u8] = include_bytes!("../assets/fonts/NotoSansSC-Subset.otf");

const ACCENT: u32 = 0x7c_5c_ff;

/// `0xRRGGBB`, the format of the frame.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 255) as f32, ((b >> shift) & 255) as f32);
        ((x + (y - x) * t) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Text centred at height `y`, each letter from whichever font has it.
fn text(frame: &mut [u32], w: usize, h: usize, s: &str, size: f32, y: f32, colour: u32) {
    let (latin, chinese) = (FontRef::try_from_slice(LATIN).expect("font"), FontRef::try_from_slice(CHINESE).expect("font"));
    // Fluent's direction marks are not letters.
    let chars: Vec<char> = s.chars().filter(|c| !matches!(c, '\u{2068}' | '\u{2069}')).collect();
    let pick = |c: char| if latin.glyph_id(c).0 != 0 { &latin } else { &chinese };
    let width: f32 = chars.iter().map(|c| pick(*c).as_scaled(PxScale::from(size)).h_advance(pick(*c).glyph_id(*c))).sum();
    let mut x = (w as f32 - width) / 2.0;
    for c in chars {
        let font = pick(c);
        let id = font.glyph_id(c);
        if let Some(outline) = font.outline_glyph(id.with_scale_and_position(size, point(x, y))) {
            let b = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let p = &mut frame[py as usize * w + px as usize];
                    *p = mix(*p, colour, coverage.min(1.0));
                }
            });
        }
        x += font.as_scaled(PxScale::from(size)).h_advance(id);
    }
}

/// One frame of `w` × `h`, each pixel `0xRRGGBB`.
pub fn draw(frame: &mut [u32], w: usize, h: usize) {
    if w == 0 || h == 0 || frame.len() < w * h {
        return;
    }
    for (i, p) in frame.iter_mut().enumerate().take(w * h) {
        let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
        let stripe = if (x * 12.0 + y * 7.0).fract() < 0.5 { 0.04 } else { 0.0 };
        *p = mix(mix(0x10_10_1c, 0x24_18_48, (x + y) / 2.0), ACCENT, stripe);
    }
    let unit = (h.min(w) as f32 / 12.0).max(14.0);
    let middle = h as f32 / 2.0;
    text(frame, w, h, &i18n::text("game-title"), unit * 1.6, middle - unit * 0.6, 0xff_ff_ff);
    text(frame, w, h, &i18n::text("game-subtitle"), unit * 0.6, middle + unit * 0.6, mix(ACCENT, 0xff_ff_ff, 0.5));
    let version = i18n::format("game-version", &[("version", Arg::from(env!("CARGO_PKG_VERSION")))]);
    text(frame, w, h, &version, unit * 0.45, middle + unit * 1.6, 0xb0_b0_c0);
    text(frame, w, h, &i18n::text("game-quit-hint"), unit * 0.4, h as f32 - unit * 0.8, 0x80_80_90);
}

/// The title screen as a plain picture file.
pub fn write_ppm(path: &std::path::Path, w: usize, h: usize) -> std::io::Result<()> {
    let mut frame = vec![0u32; w * h];
    draw(&mut frame, w, h);
    let mut bytes = format!("P6\n{w} {h}\n255\n").into_bytes();
    bytes.extend(frame.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_screen_has_text_on_it() {
        crate::setup_languages();
        let (w, h) = (640, 360);
        let mut frame = vec![0u32; w * h];
        draw(&mut frame, w, h);
        assert!(frame.contains(&0xff_ff_ff), "the title in white");
        draw(&mut frame[..10], w, h);
    }

    #[test]
    fn every_language_has_every_key() {
        let keys = |ftl: &str| ftl.lines().filter_map(|l| l.split_once(" = ").map(|k| k.0.to_string())).collect::<Vec<_>>();
        let english = keys(crate::CATALOGS[0].1);
        for (lang, ftl) in crate::CATALOGS {
            assert_eq!(keys(ftl), english, "{lang}");
        }
    }

    #[test]
    fn the_fonts_have_every_letter_of_every_language() {
        let (latin, chinese) = (FontRef::try_from_slice(LATIN).unwrap(), FontRef::try_from_slice(CHINESE).unwrap());
        for (lang, ftl) in crate::CATALOGS {
            for c in ftl.lines().filter_map(|l| l.split_once(" = ")).flat_map(|(_, v)| v.chars()) {
                assert!(latin.glyph_id(c).0 != 0 || chinese.glyph_id(c).0 != 0, "{lang}: {c}");
            }
        }
    }
}
