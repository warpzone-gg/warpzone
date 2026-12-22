//! Settings for all games at once: `<home>/settings.json`, written by the
//! launcher's Settings page ("For all games") and read by every game when it
//! starts (Rust games through `warpzone_kit::settings::common()`). The
//! launcher also hands the path to every game it starts as
//! `WARPZONE_SETTINGS`.
//!
//! ```json
//! { "display": "borderless", "resolution": "desktop", "vsync": true,
//!   "volume": { "master": 1.0, "music": 0.8, "effects": 1.0 },
//!   "language": "auto", "warp_by_default": true }
//! ```
//!
//! `warp_by_default` (only written when on): games start in warp mode unless
//! they are told otherwise (`WARPZONE_WARP=0`, any `--warpzone-*` argument).
//!
//! Each player has their own (2026-11-07: no setting is the computer's):
//! `<home>/saves/<save id>/settings.json`. `<home>/settings.json` is always
//! the current player's copy, the file games read; a player switch writes the
//! new player's there (a new player starts from the defaults, the first one
//! ever adopts what the file had).
//!
//! Volumes are perceptual (0..1): every game maps them through the same
//! curve, so 50 % sounds equally loud everywhere. Keys this launcher does not
//! know (written by a newer launcher or a game) survive a save.

use crate::tr::t;
use serde::{Deserialize, Serialize};

/// The environment variable that tells a game where the file is.
pub const ENV: &str = "WARPZONE_SETTINGS";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Display {
    /// A window without decorations covering the screen (the default: fast
    /// to switch away from, no mode change).
    #[default]
    Borderless,
    /// Exclusive fullscreen.
    Fullscreen,
    /// An ordinary window.
    Windowed,
}

impl Display {
    pub const ALL: [Display; 3] = [Display::Borderless, Display::Fullscreen, Display::Windowed];

    pub fn label(self) -> String {
        t(match self {
            Display::Borderless => "lc-display-borderless",
            Display::Fullscreen => "lc-display-fullscreen",
            Display::Windowed => "lc-display-windowed",
        })
    }
}

/// `"desktop"` or `[width, height]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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
        // Anything unexpected means the desktop resolution: a broken value
        // must never keep a game from starting.
        Ok(match serde_json::Value::deserialize(d)? {
            serde_json::Value::Array(v) => match (v.first().and_then(|x| x.as_u64()), v.get(1).and_then(|x| x.as_u64())) {
                (Some(w), Some(h)) if w > 0 && h > 0 && w <= 16384 && h <= 16384 => Resolution::Size(w as u32, h as u32),
                _ => Resolution::Desktop,
            },
            _ => Resolution::Desktop,
        })
    }
}

impl Resolution {
    pub fn label(self) -> String {
        match self {
            Resolution::Desktop => t("lc-resolution-desktop"),
            Resolution::Size(w, h) => format!("{w} × {h}"),
        }
    }
}

/// Resolutions offered besides "Desktop" (common monitor and handheld sizes).
pub const RESOLUTIONS: [(u32, u32); 11] =
    [(1280, 720), (1280, 800), (1366, 768), (1600, 900), (1920, 1080), (1920, 1200), (2560, 1080), (2560, 1440), (2560, 1600), (3440, 1440), (3840, 2160)];

/// The resolutions to offer on a monitor of `screen` pixels (all of them
/// when the size is unknown); the current choice always stays in the list.
pub fn offered(screen: Option<(u32, u32)>, current: Resolution) -> Vec<Resolution> {
    let mut v: Vec<Resolution> = vec![Resolution::Desktop];
    for (w, h) in RESOLUTIONS {
        if screen.is_none_or(|(sw, sh)| w <= sw && h <= sh) {
            v.push(Resolution::Size(w, h));
        }
    }
    if !v.contains(&current) {
        v.push(current);
    }
    v
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Volume {
    pub master: f32,
    pub music: f32,
    pub effects: f32,
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Default for Volume {
    fn default() -> Self {
        Volume { master: 1.0, music: 0.8, effects: 1.0, other: Default::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CommonSettings {
    #[serde(deserialize_with = "lenient")]
    pub display: Display,
    pub resolution: Resolution,
    pub vsync: bool,
    pub volume: Volume,
    /// `"auto"` (the system's language) or a language tag (`"de"`, `"pt-BR"`).
    pub language: String,
    /// Start games in warp mode: a game started without any Warpzone
    /// argument (the launcher's Play, a Steam shortcut, a desktop icon) goes
    /// straight into play (`warpzone_kit::warp::WarpLaunch::from_env`).
    #[serde(skip_serializing_if = "std::ops::Not::not", deserialize_with = "lenient")]
    pub warp_by_default: bool,
    /// Keys of newer launchers and games, kept as they are.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

/// An unknown display mode (a newer launcher's) reads as the default.
fn lenient<'de, D: serde::Deserializer<'de>, T: Default + serde::de::DeserializeOwned>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

impl Default for CommonSettings {
    fn default() -> Self {
        CommonSettings {
            display: Display::Borderless,
            resolution: Resolution::Desktop,
            vsync: true,
            volume: Volume::default(),
            language: "auto".into(),
            warp_by_default: false,
            other: Default::default(),
        }
    }
}

/// Languages offered (tag, name in that language). Games fall back to
/// English for a language they do not have.
pub const LANGUAGES: [(&str, &str); 15] = [
    ("auto", ""),
    ("en", "English"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt-BR", "Português (Brasil)"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("sv", "Svenska"),
    ("cs", "Čeština"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
];

pub fn language_name(tag: &str) -> String {
    if tag == "auto" {
        return t("lc-language-auto");
    }
    LANGUAGES.iter().find(|(t, _)| *t == tag).map(|(_, n)| n.to_string()).unwrap_or_else(|| tag.to_string())
}

pub fn path() -> std::path::PathBuf {
    warpzone_core::paths::home().join("settings.json")
}

/// Player `player`'s (a save id) own copy.
pub fn player_path(player: &str) -> std::path::PathBuf {
    player_path_at(&warpzone_core::paths::home(), player)
}

fn player_path_at(home: &std::path::Path, player: &str) -> std::path::PathBuf {
    home.join("saves").join(player).join("settings.json")
}

/// Whether any player has their own copy yet.
fn any_player_copy(home: &std::path::Path) -> bool {
    std::fs::read_dir(home.join("saves")).map(|d| d.flatten().any(|e| e.path().join("settings.json").is_file())).unwrap_or(false)
}

/// A save id is 16 hex digits; nothing else names a directory here.
fn valid_player(player: &str) -> bool {
    player.len() == 16 && player.bytes().all(|b| b.is_ascii_hexdigit())
}

/// When the file last changed, to notice another program writing it.
pub fn modified() -> Option<std::time::SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

impl CommonSettings {
    pub fn load() -> CommonSettings {
        Self::load_from(&path())
    }

    pub fn load_from(p: &std::path::Path) -> CommonSettings {
        std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<CommonSettings>(&t).ok()).unwrap_or_default().clamped()
    }

    /// Player `player`'s settings (a save id; empty: the file as it is),
    /// written to `<home>/settings.json` as the current ones.
    pub fn load_for(player: &str) -> CommonSettings {
        Self::load_for_at(&warpzone_core::paths::home(), player)
    }

    pub fn load_for_at(home: &std::path::Path, player: &str) -> CommonSettings {
        let cur = home.join("settings.json");
        if !valid_player(player) {
            return Self::load_from(&cur);
        }
        let mine = player_path_at(home, player);
        let s = if mine.is_file() {
            Self::load_from(&mine)
        } else if !any_player_copy(home) {
            Self::load_from(&cur)
        } else {
            CommonSettings::default()
        };
        let _ = s.save_to(&mine);
        if Self::load_from(&cur) != s {
            let _ = s.save_to(&cur);
        }
        s
    }

    /// Save as the current settings and as player `player`'s own.
    pub fn save_for(&self, player: &str) -> std::io::Result<()> {
        self.save_for_at(&warpzone_core::paths::home(), player)
    }

    pub fn save_for_at(&self, home: &std::path::Path, player: &str) -> std::io::Result<()> {
        self.save_to(&home.join("settings.json"))?;
        if valid_player(player) {
            self.save_to(&player_path_at(home, player))?;
        }
        Ok(())
    }

    pub fn save_to(&self, p: &std::path::Path) -> std::io::Result<()> {
        warpzone_core::paths::write_atomic(p, &serde_json::to_vec_pretty(&self.clone().clamped()).unwrap_or_default())
    }

    /// Write the defaults if there is no file yet, so a game started with
    /// `WARPZONE_SETTINGS` always finds one.
    pub fn ensure_file() -> std::path::PathBuf {
        let p = path();
        if !p.exists() {
            let _ = CommonSettings::load().save_to(&p);
        }
        p
    }

    fn clamped(mut self) -> CommonSettings {
        for v in [&mut self.volume.master, &mut self.volume.music, &mut self.volume.effects] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        }
        if self.language.trim().is_empty() {
            self.language = "auto".into();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_borderless_at_the_desktop_resolution() {
        let s = CommonSettings::default();
        assert_eq!((s.display, s.resolution, s.vsync), (Display::Borderless, Resolution::Desktop, true));
        assert_eq!((s.volume.master, s.volume.music, s.volume.effects), (1.0, 0.8, 1.0));
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"display":"borderless","resolution":"desktop","vsync":true,"volume":{"master":1.0,"music":0.8,"effects":1.0},"language":"auto"}"#
        );
        // An empty or missing file: the defaults.
        assert_eq!(serde_json::from_str::<CommonSettings>("{}").unwrap(), s);
    }

    #[test]
    fn reads_the_design_format_and_keeps_unknown_keys() {
        let t = r#"{"display":"windowed","resolution":[1920,1080],"vsync":false,
            "volume":{"master":0.5,"music":0.25,"effects":2.0,"voice":0.7},"language":"de","hdr":true}"#;
        let s: CommonSettings = serde_json::from_str(t).unwrap();
        assert_eq!((s.display, s.resolution, s.vsync), (Display::Windowed, Resolution::Size(1920, 1080), false));
        assert_eq!(s.language, "de");
        let dir = std::env::temp_dir().join(format!("wz-common-{}", std::process::id()));
        let f = dir.join("settings.json");
        s.save_to(&f).unwrap();
        let back = CommonSettings::load_from(&f);
        // Clamped on save, unknown keys kept (top level and in volume).
        assert_eq!(back.volume.effects, 1.0);
        assert_eq!(back.other.get("hdr"), Some(&serde_json::Value::Bool(true)));
        assert_eq!(back.volume.other.get("voice").and_then(|v| v.as_f64()), Some(0.7));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn broken_values_fall_back_instead_of_failing() {
        let s: CommonSettings = serde_json::from_str(r#"{"display":"holographic","resolution":[0,5]}"#).unwrap();
        assert_eq!((s.display, s.resolution), (Display::Borderless, Resolution::Desktop));
        assert_eq!(serde_json::from_str::<CommonSettings>(r#"{"resolution":"4k"}"#).unwrap().resolution, Resolution::Desktop);
        assert!(!serde_json::from_str::<CommonSettings>(r#"{"warp_by_default":"on"}"#).unwrap().warp_by_default);
        let w: CommonSettings = serde_json::from_str(r#"{"warp_by_default":true}"#).unwrap();
        assert!(w.warp_by_default && serde_json::to_string(&w).unwrap().ends_with(r#""warp_by_default":true}"#));
    }

    #[test]
    fn each_player_has_their_own() {
        let home = std::env::temp_dir().join(format!("wz-common-players-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let (mia, sam) = ("00000000000000aa", "00000000000000bb");
        // From before: the first player adopts the file.
        let mut s = CommonSettings { language: "de".into(), ..Default::default() };
        s.save_to(&home.join("settings.json")).unwrap();
        assert_eq!(CommonSettings::load_for_at(&home, mia).language, "de");
        s.volume.music = 0.3;
        s.save_for_at(&home, mia).unwrap();
        // A new player: the defaults, and they are what games now read.
        let mut b = CommonSettings::load_for_at(&home, sam);
        assert_eq!(b, CommonSettings::default());
        assert_eq!(CommonSettings::load_from(&home.join("settings.json")), b);
        b.display = Display::Windowed;
        b.save_for_at(&home, sam).unwrap();
        // Back and forth: each their own.
        let a = CommonSettings::load_for_at(&home, mia);
        assert_eq!((a.language.as_str(), a.volume.music, a.display), ("de", 0.3, Display::Borderless));
        assert_eq!(CommonSettings::load_from(&home.join("settings.json")).language, "de");
        assert_eq!(CommonSettings::load_for_at(&home, sam).display, Display::Windowed);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn offers_only_what_the_screen_can_show() {
        let v = offered(Some((1280, 800)), Resolution::Desktop);
        assert_eq!(v, vec![Resolution::Desktop, Resolution::Size(1280, 720), Resolution::Size(1280, 800)]);
        // The current choice stays even on a smaller screen.
        assert!(offered(Some((1280, 800)), Resolution::Size(1920, 1080)).contains(&Resolution::Size(1920, 1080)));
        assert_eq!(offered(None, Resolution::Desktop).len(), RESOLUTIONS.len() + 1);
    }
}
