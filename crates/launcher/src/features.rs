//! The Warpzone baseline (`docs/warpzone-game.md`) as the launcher shows it:
//! a game's descriptor says in `[features]` what it supports, and every
//! baseline feature it marks unsupported gets a small icon on its library
//! tile; the game page lists them all (supported, partly, not supported, not
//! applicable). A descriptor without `[features]` shows nothing — unknown is
//! not the same as unsupported. What a value means is decided once, in
//! `warpzone_protocol::features`, for the launcher and the website alike.
//!
//! The icons are drawn with the painter, like the tile's other overlay
//! icons: no image files, crisp at any interface size, and opaque (a glyph is
//! several overlapping shapes; translucent colours would add up where they
//! cross — see NOTES 2026-10-19).

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};
use warpzone_protocol::descriptor::GameDescriptor;
pub use warpzone_protocol::features::{BASELINE, Baseline, Status, localized};

/// The features a game marks unsupported (its tile badges).
pub fn missing(d: &GameDescriptor) -> Vec<&'static Baseline> {
    d.unsupported_features()
}

/// Does the game say it has warp mode (`[features] warp = true`)? Only those
/// get the ⚡ Warp button and the `--warpzone-warp` argument.
pub fn warps(d: &GameDescriptor) -> bool {
    d.features.as_ref().is_some_and(|f| f.supports("warp"))
}

/// Does the game have vanilla mode (`[features] vanilla = true`, 2026-11-19)?
/// Only those get the *Vanilla* button.
pub fn has_vanilla(d: &GameDescriptor) -> bool {
    d.features.as_ref().is_some_and(|f| f.vanilla == Some(warpzone_protocol::features::Support::Yes))
}

// ------------------------------------------------------------------ icons

/// Draw the icon of baseline feature `key` centred on `c`, `size` points
/// wide, in `col`; `hole` is the colour of the cut-outs (whatever the icon
/// sits on). A key this launcher does not know yet gets a plain dot.
pub fn icon(p: &Painter, c: Pos2, size: f32, key: &str, col: Color32, hole: Color32) {
    // Drawn on an 18-unit grid.
    let u = size / 18.0;
    let v = |x: f32, y: f32| c + Vec2::new(x * u, y * u);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(v(x0, y0), v(x1, y1));
    let cr = |n: f32| CornerRadius::same((n * u).round().clamp(0.0, 255.0) as u8);
    let line = |w: f32, c: Color32| Stroke::new((w * u).max(1.0), c);
    let fill = |r: Rect, k: f32| p.rect_filled(r, cr(k), col);
    let cut = |r: Rect, k: f32| p.rect_filled(r, cr(k), hole);
    let dot = |x: f32, y: f32, rad: f32| p.circle_filled(v(x, y), rad * u, col);
    let pin = |x: f32, y: f32, rad: f32| p.circle_filled(v(x, y), rad * u, hole);
    let poly = |pts: &[(f32, f32)], c: Color32| {
        p.add(egui::Shape::convex_polygon(pts.iter().map(|(x, y)| v(*x, *y)).collect(), c, Stroke::NONE));
    };
    match key {
        "singleplayer" => {
            dot(0.0, -3.6, 3.2);
            p.rect_filled(r(-5.8, 1.2, 5.8, 7.2), CornerRadius { nw: (5.0 * u) as u8, ne: (5.0 * u) as u8, sw: (1.0 * u) as u8, se: (1.0 * u) as u8 }, col);
        }
        "bots" => {
            p.line_segment([v(0.0, -7.6), v(0.0, -4.5)], line(1.4, col));
            dot(0.0, -7.6, 1.5);
            fill(r(-6.0, -5.0, 6.0, 5.6), 2.5);
            fill(r(-7.8, -1.6, -5.0, 2.2), 1.0);
            fill(r(5.0, -1.6, 7.8, 2.2), 1.0);
            pin(-2.6, -0.8, 1.6);
            pin(2.6, -0.8, 1.6);
            cut(r(-2.6, 2.3, 2.6, 3.4), 0.0);
        }
        "local_players" => {
            fill(Rect::from_center_size(v(0.0, -0.5), Vec2::new(15.0 * u, 8.0 * u)), 4.0);
            dot(-5.0, 2.5, 3.2);
            dot(5.0, 2.5, 3.2);
            cut(Rect::from_center_size(v(-4.0, -0.5), Vec2::new(4.0 * u, 1.4 * u)), 0.0);
            cut(Rect::from_center_size(v(-4.0, -0.5), Vec2::new(1.4 * u, 4.0 * u)), 0.0);
            pin(3.3, -1.6, 1.0);
            pin(5.2, 0.3, 1.0);
        }
        "local_modes" => {
            // A screen split in two, a player in each half.
            p.rect_stroke(r(-7.6, -6.0, 7.6, 6.0), cr(1.5), line(1.5, col), egui::StrokeKind::Inside);
            fill(r(-0.7, -6.0, 0.7, 6.0), 0.0);
            dot(-3.8, -1.2, 1.7);
            fill(r(-5.8, 1.0, -1.8, 3.8), 1.2);
            dot(3.8, -1.2, 1.7);
            fill(r(1.8, 1.0, 5.8, 3.8), 1.2);
        }
        "online_players" => {
            let thin = line(1.4, col);
            p.circle_stroke(c, 7.0 * u, thin);
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    v(3.2 * a.cos(), 7.0 * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, thin));
            p.line_segment([v(-7.0, 0.0), v(7.0, 0.0)], thin);
            p.line_segment([v(-5.8, -3.6), v(5.8, -3.6)], line(1.0, col));
            p.line_segment([v(-5.8, 3.6), v(5.8, 3.6)], line(1.0, col));
        }
        "online_native" => {
            // A server: the original's own servers and network code.
            fill(r(-6.5, -7.0, 6.5, -1.2), 1.5);
            fill(r(-6.5, 1.2, 6.5, 7.0), 1.5);
            cut(r(-4.6, -4.7, 0.6, -3.5), 0.0);
            cut(r(-4.6, 3.5, 0.6, 4.7), 0.0);
            pin(3.6, -4.1, 1.2);
            pin(3.6, 4.1, 1.2);
        }
        "online_direct" => {
            // Two machines and the cable between them: no server.
            fill(r(-8.0, -7.0, -1.0, -1.5), 1.2);
            cut(r(-6.6, -5.6, -2.4, -2.9), 0.0);
            fill(r(1.0, 1.5, 8.0, 7.0), 1.2);
            cut(r(2.4, 2.9, 6.6, 5.6), 0.0);
            p.line_segment([v(-4.5, -1.5), v(-4.5, 4.25)], line(1.4, col));
            p.line_segment([v(-4.5, 4.25), v(1.0, 4.25)], line(1.4, col));
        }
        "archon" => {
            // Two players, one body: several people control one faction.
            dot(-3.7, -3.8, 2.6);
            dot(3.7, -3.8, 2.6);
            p.rect_filled(r(-8.0, 0.6, 8.0, 6.8), CornerRadius { nw: (4.0 * u) as u8, ne: (4.0 * u) as u8, sw: (1.0 * u) as u8, se: (1.0 * u) as u8 }, col);
            cut(r(-0.5, 0.6, 0.5, 3.0), 0.0);
        }
        "view_toggle" => {
            // One big view and two small ones: own view or everyone's.
            fill(r(-8.0, -6.0, 1.6, 6.0), 1.5);
            fill(r(3.2, -6.0, 8.0, -0.8), 1.2);
            fill(r(3.2, 0.8, 8.0, 6.0), 1.2);
        }
        "resilient" => {
            // Pause: what a dropped player's game does.
            dot(0.0, 0.0, 7.6);
            cut(r(-2.9, -3.6, -1.0, 3.6), 0.5);
            cut(r(1.0, -3.6, 2.9, 3.6), 0.5);
        }
        "ladder" => {
            let thin = line(1.4, col);
            p.rect_filled(r(-4.5, -7.0, 4.5, 0.5), CornerRadius { nw: (1.0 * u) as u8, ne: (1.0 * u) as u8, sw: (5.0 * u) as u8, se: (5.0 * u) as u8 }, col);
            p.circle_stroke(v(-5.0, -4.2), 2.3 * u, thin);
            p.circle_stroke(v(5.0, -4.2), 2.3 * u, thin);
            fill(r(-1.0, 0.0, 1.0, 4.0), 0.0);
            fill(r(-4.5, 4.0, 4.5, 6.5), 1.0);
        }
        "leaderboards" => {
            // A podium.
            fill(r(-8.0, -1.0, -2.9, 7.0), 0.8);
            fill(r(-2.4, -4.6, 2.4, 7.0), 0.8);
            fill(r(2.9, 1.4, 8.0, 7.0), 0.8);
            dot(0.0, -7.3, 1.6);
        }
        "input" => {
            // A keyboard.
            fill(r(-8.4, -5.0, 8.4, 5.0), 2.0);
            for row in 0..2 {
                for k in 0..4 {
                    let x = -6.4 + k as f32 * 3.6;
                    let y = -3.2 + row as f32 * 2.9;
                    cut(r(x, y, x + 1.8, y + 1.6), 0.0);
                }
            }
            cut(r(-3.6, 2.6, 3.6, 3.6), 0.0);
        }
        "glyphs" => {
            // The A button.
            dot(0.0, 0.0, 7.8);
            let s = line(1.9, hole);
            p.line_segment([v(-3.2, 4.2), v(0.0, -4.4)], s);
            p.line_segment([v(0.0, -4.4), v(3.2, 4.2)], s);
            p.line_segment([v(-1.7, 1.3), v(1.7, 1.3)], line(1.5, hole));
        }
        "accounts_per_seat" => {
            // An ID card.
            fill(r(-8.4, -6.0, 8.4, 6.0), 2.0);
            pin(-3.8, -1.6, 2.1);
            p.rect_filled(r(-6.6, 1.3, -1.0, 4.2), CornerRadius { nw: (2.5 * u) as u8, ne: (2.5 * u) as u8, sw: 0, se: 0 }, hole);
            cut(r(1.2, -2.6, 6.4, -1.4), 0.0);
            cut(r(1.2, 0.4, 6.4, 1.6), 0.0);
            cut(r(1.2, 3.0, 4.6, 4.2), 0.0);
        }
        "sync" => {
            // A cloud with an arrow up.
            dot(-3.8, 1.4, 3.6);
            dot(0.6, -1.4, 4.8);
            dot(4.6, 1.8, 3.2);
            fill(r(-3.8, 1.4, 4.6, 5.0), 0.0);
            let s = line(1.5, hole);
            p.line_segment([v(0.4, 4.0), v(0.4, -2.2)], s);
            p.line_segment([v(-2.0, 0.2), v(0.4, -2.3)], s);
            p.line_segment([v(2.8, 0.2), v(0.4, -2.3)], s);
        }
        "offline" => {
            // An aeroplane: flight mode, no network.
            p.line_segment([v(0.0, -7.4), v(0.0, 5.0)], line(2.4, col));
            dot(0.0, -7.0, 1.2);
            poly(&[(-8.0, 1.6), (-0.6, -3.0), (-0.6, 0.4), (-8.0, 3.4)], col);
            poly(&[(8.0, 1.6), (0.6, -3.0), (0.6, 0.4), (8.0, 3.4)], col);
            poly(&[(-3.6, 7.0), (-0.6, 4.4), (-0.6, 6.0), (-3.6, 7.8)], col);
            poly(&[(3.6, 7.0), (0.6, 4.4), (0.6, 6.0), (3.6, 7.8)], col);
        }
        "coop_campaign" => {
            // A flag.
            fill(r(-6.6, -7.8, -5.0, 7.8), 0.5);
            fill(r(-5.2, -7.2, 6.8, 0.6), 0.0);
            poly(&[(6.9, -7.3), (3.2, -3.3), (6.9, 0.7)], hole);
        }
        "bot_training" => {
            // A dumbbell.
            fill(r(-5.0, -0.8, 5.0, 0.8), 0.0);
            fill(r(-8.2, -3.4, -6.4, 3.4), 0.6);
            fill(r(-6.0, -5.4, -3.8, 5.4), 0.8);
            fill(r(6.4, -3.4, 8.2, 3.4), 0.6);
            fill(r(3.8, -5.4, 6.0, 5.4), 0.8);
        }
        "mods" => {
            fill(Rect::from_center_size(v(-1.0, 1.5), Vec2::new(11.0 * u, 11.0 * u)), 2.0);
            dot(-1.0, -5.0, 2.7);
            dot(5.6, 1.5, 2.7);
            pin(-1.0, 8.0, 2.0);
        }
        "warp" => {
            // A lightning bolt: two triangles crossing.
            poly(&[(2.8, -8.6), (-5.4, 1.2), (1.6, 1.2)], col);
            poly(&[(-2.8, 8.6), (-1.6, -1.2), (5.4, -1.2)], col);
        }
        "common_settings" => {
            // Three sliders.
            for (y, x) in [(-5.0, -3.0), (0.0, 3.2), (5.0, -0.6)] {
                p.line_segment([v(-7.6, y), v(7.6, y)], line(1.5, col));
                dot(x, y, 2.3);
            }
        }
        "platforms_equal" => {
            // A monitor and a phone.
            fill(r(-8.4, -6.6, 4.0, 3.0), 1.5);
            cut(r(-6.9, -5.1, 2.5, 1.5), 0.5);
            fill(r(-3.2, 3.0, -1.2, 5.6), 0.0);
            fill(r(-5.6, 5.4, 1.2, 6.8), 0.6);
            cut(r(2.2, -2.8, 9.4, 8.2), 1.8);
            fill(r(3.4, -1.6, 8.4, 7.2), 1.4);
            cut(r(4.8, 5.2, 7.0, 5.9), 0.0);
        }
        "achievements" => {
            // A star: its centre and five points.
            let at = |n: f32, rad: f32| {
                let a = n / 5.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                (rad * a.cos(), 0.6 + rad * a.sin())
            };
            let inner: Vec<(f32, f32)> = (0..5).map(|i| at(i as f32 + 0.5, 3.6)).collect();
            poly(&inner, col);
            for i in 0..5 {
                poly(&[at(i as f32 - 0.5, 3.6), at(i as f32, 8.4), at(i as f32 + 0.5, 3.6)], col);
            }
        }
        "friends" => {
            // Two people side by side, one a step behind.
            dot(4.4, -3.2, 2.5);
            p.rect_filled(r(1.4, 0.8, 8.4, 6.0), CornerRadius { nw: (3.0 * u) as u8, ne: (3.0 * u) as u8, sw: 0, se: 0 }, col);
            pin(-2.6, -2.6, 4.0);
            pin(-2.6, 3.6, 6.2);
            dot(-2.6, -2.6, 3.0);
            p.rect_filled(r(-8.0, 1.6, 2.8, 7.0), CornerRadius { nw: (4.0 * u) as u8, ne: (4.0 * u) as u8, sw: 0, se: 0 }, col);
        }
        "spectators" => {
            // An eye.
            let lid = |sign: f32| -> Vec<Pos2> {
                (0..=16)
                    .map(|i| {
                        let x = -8.2 + i as f32 / 16.0 * 16.4;
                        v(x, sign * 5.4 * (1.0 - (x / 8.2) * (x / 8.2)))
                    })
                    .collect()
            };
            p.add(egui::Shape::line(lid(-1.0), line(1.5, col)));
            p.add(egui::Shape::line(lid(1.0), line(1.5, col)));
            dot(0.0, 0.0, 3.2);
            pin(0.9, -0.9, 1.0);
        }
        "replays" => {
            // A film frame with a play button.
            fill(r(-8.4, -6.2, 8.4, 6.2), 1.6);
            poly(&[(-2.6, -3.6), (4.2, 0.0), (-2.6, 3.6)], hole);
            for x in [-6.9, 6.0] {
                for y in [-4.8, -1.6, 1.6, 3.6] {
                    cut(r(x, y, x + 0.9, y + 1.2), 0.0);
                }
            }
        }
        "replay_resume" => {
            // A line that branches off at a moment.
            let thin = line(1.6, col);
            p.line_segment([v(-7.6, 5.4), v(7.0, 5.4)], thin);
            p.line_segment([v(-2.0, 5.4), v(2.2, -3.8)], thin);
            p.line_segment([v(2.2, -3.8), v(7.0, -3.8)], thin);
            dot(-2.0, 5.4, 2.0);
            poly(&[(4.8, -7.2), (8.8, -3.8), (4.8, -0.4)], col);
        }
        "translations" => {
            // A Latin A and a Chinese character for "text".
            let s = line(1.5, col);
            p.line_segment([v(-8.2, 6.4), v(-4.6, -6.4)], s);
            p.line_segment([v(-4.6, -6.4), v(-1.0, 6.4)], s);
            p.line_segment([v(-6.9, 2.0), v(-2.3, 2.0)], s);
            p.line_segment([v(4.8, -7.2), v(4.8, -5.2)], s);
            p.line_segment([v(0.8, -4.6), v(8.8, -4.6)], s);
            p.line_segment([v(2.6, -3.4), v(8.0, 6.8)], s);
            p.line_segment([v(7.0, -3.4), v(1.4, 6.8)], s);
        }
        _ => {
            dot(0.0, 0.0, 4.0);
        }
    }
}

/// The colour of unsupported-feature badges.
pub const MISSING: Color32 = Color32::from_rgb(244, 120, 112);
/// What a badge sits on.
pub const CHIP: Color32 = Color32::from_rgb(22, 16, 24);

/// One unsupported-feature badge: the icon in red on a dark chip with a red
/// edge. No strike-through: at tile size it would hide the icon, and the
/// colour already says "missing" (the capability icons beside it are white).
/// Everything opaque, so overlapping shapes never change colour.
pub fn badge(p: &Painter, rect: Rect, key: &str) {
    let s = rect.width();
    let round = CornerRadius::same((s * 0.26) as u8);
    p.rect_filled(rect, round, CHIP);
    p.rect_stroke(rect, round, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
    icon(p, rect.center(), s * 0.8, key, MISSING, CHIP);
}

/// The edge of a badge.
const EDGE: Color32 = Color32::from_rgb(132, 64, 68);

/// Does `key` have an icon of its own (not the fallback dot)?
#[cfg(test)]
fn has_icon(key: &str) -> bool {
    matches!(
        key,
        "singleplayer"
            | "bots"
            | "local_players"
            | "local_modes"
            | "online_players"
            | "online_native"
            | "online_direct"
            | "archon"
            | "view_toggle"
            | "resilient"
            | "ladder"
            | "leaderboards"
            | "input"
            | "glyphs"
            | "accounts_per_seat"
            | "sync"
            | "offline"
            | "coop_campaign"
            | "bot_training"
            | "mods"
            | "warp"
            | "common_settings"
            | "platforms_equal"
            | "achievements"
            | "friends"
            | "spectators"
            | "replays"
            | "replay_resume"
            | "translations"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(features: &str) -> GameDescriptor {
        let t = format!("id = \"g\"\nname = \"G\"\ntagline = \"t\"\n[features]\n{features}");
        toml::from_str(&t).unwrap()
    }

    #[test]
    fn every_baseline_feature_has_an_icon() {
        for b in BASELINE {
            assert!(has_icon(b.key), "{}", b.key);
        }
    }

    #[test]
    fn badges_for_what_is_marked_unsupported() {
        let d = desc("singleplayer = true\nbots = \"n/a\"\nlocal_players = 4\nleaderboards = false\nsync = []\nwarp = true");
        let keys: Vec<&str> = missing(&d).iter().map(|b| b.key).collect();
        // Partly (4 players) and n/a get no badge; false and an empty list do.
        assert_eq!(keys, ["leaderboards", "sync"]);
        assert!(warps(&d));
        // No [features]: unknown, so nothing.
        let none: GameDescriptor = toml::from_str("id = \"g\"\nname = \"G\"\ntagline = \"t\"").unwrap();
        assert!(missing(&none).is_empty() && !warps(&none));
        assert!(!warps(&desc("warp = false")) && !warps(&desc("warp = \"n/a\"")));
    }
}
