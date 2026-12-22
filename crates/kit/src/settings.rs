//! Common settings for every game (design §3): display mode, resolution,
//! vsync, volumes and language, set once in the launcher ("for all games").
//!
//! `<home>/settings.json` (or the file named by `WARPZONE_SETTINGS`, which
//! the launcher passes to the games it starts):
//!
//! ```json
//! { "display": "borderless", "resolution": "desktop", "vsync": true,
//!   "volume": { "master": 1.0, "music": 0.8, "effects": 1.0 }, "language": "auto" }
//! ```
//!
//! Volumes are **perceptual** (0 = silent, 1 = full, 0.5 sounds half as loud
//! in every game): turn them into an amplitude with [`gain`], never use them
//! as a linear factor. Unknown keys are kept when the file is written back, so
//! newer launchers can add settings without older games losing them.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How the game window is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    /// A borderless window covering the screen at desktop resolution (default).
    #[default]
    Borderless,
    /// Exclusive fullscreen at [`CommonSettings::resolution`].
    Fullscreen,
    Windowed,
}

/// `"desktop"` or `[width, height]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    #[default]
    Desktop,
    Size(u32, u32),
}

impl Serialize for Resolution {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Resolution::Desktop => s.serialize_str("desktop"),
            Resolution::Size(w, h) => [*w, *h].serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Resolution {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Size([u32; 2]),
            Other(serde::de::IgnoredAny),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Size([w, h]) if w > 0 && h > 0 => Resolution::Size(w, h),
            _ => Resolution::Desktop,
        })
    }
}

/// Perceptual volumes, 0..=1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub effects: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Volumes { master: 1.0, music: 0.8, effects: 1.0 }
    }
}

impl Volumes {
    /// Amplitude factor for music: [`gain`] of master × music.
    pub fn music_gain(&self) -> f32 {
        gain(self.master.clamp(0.0, 1.0) * self.music.clamp(0.0, 1.0))
    }
    /// Amplitude factor for sound effects.
    pub fn effects_gain(&self) -> f32 {
        gain(self.master.clamp(0.0, 1.0) * self.effects.clamp(0.0, 1.0))
    }
}

/// The perceptual volume curve every game uses: amplitude = v² (about
/// -12 dB at 0.5, -40 dB at 0.1), so a slider position sounds the same in
/// every game whatever its audio library.
pub fn gain(volume: f32) -> f32 {
    let v = if volume.is_nan() { 0.0 } else { volume.clamp(0.0, 1.0) };
    v * v
}

/// The inverse of [`gain`]: the slider position for an amplitude factor
/// (to import a game's own old linear volume setting).
pub fn volume_for_gain(gain: f32) -> f32 {
    if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0).sqrt() }
}

/// [`gain`] in decibels (`-inf` at 0).
pub fn gain_db(volume: f32) -> f32 {
    20.0 * gain(volume).log10()
}

/// The common settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommonSettings {
    pub display: DisplayMode,
    pub resolution: Resolution,
    pub vsync: bool,
    pub volume: Volumes,
    /// `"auto"` (the system language) or a language tag (`"de"`, `"pt-BR"`).
    pub language: String,
    /// `"warp_by_default"`: a game started without any Warpzone arguments
    /// (a desktop icon, a Steam shortcut, the launcher's Play) goes straight
    /// into play as with `--warpzone-warp` ([`crate::warp::WarpLaunch::from_env`]).
    #[serde(rename = "warp_by_default", skip_serializing_if = "std::ops::Not::not")]
    pub warp_by_default: bool,
    /// Keys this version does not know, kept on write.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for CommonSettings {
    fn default() -> Self {
        CommonSettings {
            display: DisplayMode::Borderless,
            resolution: Resolution::Desktop,
            vsync: true,
            volume: Volumes::default(),
            language: "auto".into(),
            warp_by_default: false,
            extra: Default::default(),
        }
    }
}

impl CommonSettings {
    /// The language to use: the setting, or `system` when it says `"auto"`.
    pub fn language_or<'a>(&'a self, system: &'a str) -> &'a str {
        if self.language.is_empty() || self.language == "auto" { system } else { &self.language }
    }

    /// Parse leniently: a malformed value falls back to its default instead
    /// of losing every other setting.
    pub fn from_json(text: &str) -> CommonSettings {
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(text) else { return CommonSettings::default() };
        let mut out = CommonSettings::default();
        for (k, v) in map {
            match k.as_str() {
                "display" => out.display = serde_json::from_value(v).unwrap_or_default(),
                "resolution" => out.resolution = serde_json::from_value(v).unwrap_or_default(),
                "vsync" => out.vsync = v.as_bool().unwrap_or(true),
                "volume" => out.volume = serde_json::from_value(v).unwrap_or_default(),
                "language" => out.language = v.as_str().unwrap_or("auto").to_string(),
                "warp_by_default" => out.warp_by_default = v.as_bool().unwrap_or(false),
                _ => {
                    out.extra.insert(k, v);
                }
            }
        }
        out
    }
}

/// Where the common settings live: `WARPZONE_SETTINGS`, else `<home>/settings.json`.
pub fn path() -> PathBuf {
    match std::env::var_os("WARPZONE_SETTINGS").filter(|v| !v.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => warpzone_core::paths::home().join("settings.json"),
    }
}

/// The common settings (defaults when there is no file yet). Read them at
/// start; the launcher changes them only while no game runs.
pub fn common() -> CommonSettings {
    load(&path())
}

pub fn load(path: &std::path::Path) -> CommonSettings {
    std::fs::read_to_string(path).map(|t| CommonSettings::from_json(&t)).unwrap_or_default()
}

/// Write the settings (atomically). Games normally only read them; the
/// launcher writes.
pub fn save(settings: &CommonSettings) -> std::io::Result<()> {
    save_to(&path(), settings)
}

pub fn save_to(path: &std::path::Path, settings: &CommonSettings) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    warpzone_core::paths::write_atomic(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_roundtrip() {
        let d = CommonSettings::default();
        assert_eq!(d.display, DisplayMode::Borderless);
        assert_eq!(d.resolution, Resolution::Desktop);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"resolution\":\"desktop\""), "{json}");
        assert_eq!(CommonSettings::from_json(&json), d);
        let s = CommonSettings::from_json(r#"{"display":"windowed","resolution":[1280,720],"volume":{"music":0.5},"future":{"x":1}}"#);
        assert_eq!(s.display, DisplayMode::Windowed);
        assert_eq!(s.resolution, Resolution::Size(1280, 720));
        assert_eq!(s.volume, Volumes { master: 1.0, music: 0.5, effects: 1.0 });
        let back = serde_json::to_string(&s).unwrap();
        assert!(back.contains("\"future\":{\"x\":1}"), "unknown keys survive: {back}");
    }

    #[test]
    fn malformed_values_fall_back_individually() {
        let s = CommonSettings::from_json(r#"{"display":"huge","resolution":"weird","vsync":false}"#);
        assert_eq!(s.display, DisplayMode::Borderless);
        assert_eq!(s.resolution, Resolution::Desktop);
        assert!(!s.vsync);
        assert_eq!(CommonSettings::from_json("not json"), CommonSettings::default());
        assert!(!CommonSettings::from_json(r#"{"warp_by_default":"yes"}"#).warp_by_default);
        let w = CommonSettings::from_json(r#"{"warp_by_default":true}"#);
        assert!(w.warp_by_default);
        assert!(serde_json::to_string(&w).unwrap().contains("\"warp_by_default\":true"));
        assert!(!serde_json::to_string(&CommonSettings::default()).unwrap().contains("warp_by_default"));
    }

    #[test]
    fn perceptual_curve() {
        assert_eq!(gain(0.0), 0.0);
        assert_eq!(gain(1.0), 1.0);
        assert!((gain(0.5) - 0.25).abs() < 1e-6);
        assert!((gain_db(0.5) + 12.04).abs() < 0.01);
        assert_eq!(gain(2.0), 1.0);
        assert_eq!(gain(f32::NAN), 0.0);
        assert!((volume_for_gain(gain(0.3)) - 0.3).abs() < 1e-6);
        let v = Volumes { master: 0.5, music: 1.0, effects: 0.0 };
        assert!((v.music_gain() - 0.25).abs() < 1e-6);
        assert_eq!(v.effects_gain(), 0.0);
    }

    #[test]
    fn file_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        assert_eq!(load(&p), CommonSettings::default());
        let mut s = CommonSettings::default();
        s.vsync = false;
        save_to(&p, &s).unwrap();
        assert_eq!(load(&p), s);
    }
}
