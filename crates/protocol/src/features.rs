//! The baseline checklist of a game: descriptor `[features]`.
//!
//! [`docs/warpzone-game.md`](../../../docs/warpzone-game.md) describes what
//! every Warpzone game should offer; a descriptor says how much of it the game
//! does today. The launcher draws an icon on the tile for every feature marked
//! unsupported, the website shows the same icons on its cards and the whole
//! list on the game page — both read the verdicts from [`Features::checklist`]
//! so they can never disagree about what a value means.
//!
//! A missing key means *unknown* (no icon), `"n/a"` means the feature does not
//! apply to this game (no icon), `false` means unsupported (icon).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `true`, `false` or `"n/a"`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(try_from = "Repr", into = "Repr")]
pub enum Support {
    Yes,
    No,
    NotApplicable,
}

/// `coop_campaign`: `false`, `"n/a"`, `"stock"` (several players share the
/// campaign's one faction) or `"enhanced"` (missions adapted to several
/// factions, which includes the stock way).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(try_from = "Repr", into = "Repr")]
pub enum Campaign {
    No,
    NotApplicable,
    Stock,
    Enhanced,
}

/// A list of named options (`["keyboard", "controller"]`); `false` is the
/// empty list, `"n/a"` says the whole feature does not apply.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(try_from = "Repr", into = "Repr")]
pub enum Listed {
    List(Vec<String>),
    NotApplicable,
}

impl Listed {
    pub fn items(&self) -> &[String] {
        match self {
            Listed::List(l) => l,
            Listed::NotApplicable => &[],
        }
    }

    pub fn has(&self, item: &str) -> bool {
        self.items().iter().any(|i| i == item)
    }
}

/// The TOML/JSON shapes the enums above accept.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Repr {
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

const NA: &str = "n/a";

impl TryFrom<Repr> for Support {
    type Error = String;
    fn try_from(r: Repr) -> Result<Self, String> {
        match r {
            Repr::Bool(true) => Ok(Support::Yes),
            Repr::Bool(false) => Ok(Support::No),
            Repr::Text(t) if t == NA => Ok(Support::NotApplicable),
            _ => Err("expected true, false or \"n/a\"".into()),
        }
    }
}

impl From<Support> for Repr {
    fn from(s: Support) -> Repr {
        match s {
            Support::Yes => Repr::Bool(true),
            Support::No => Repr::Bool(false),
            Support::NotApplicable => Repr::Text(NA.into()),
        }
    }
}

impl TryFrom<Repr> for Campaign {
    type Error = String;
    fn try_from(r: Repr) -> Result<Self, String> {
        match r {
            Repr::Bool(false) => Ok(Campaign::No),
            Repr::Text(t) => match t.as_str() {
                NA => Ok(Campaign::NotApplicable),
                "stock" => Ok(Campaign::Stock),
                "enhanced" => Ok(Campaign::Enhanced),
                _ => Err("expected false, \"n/a\", \"stock\" or \"enhanced\"".into()),
            },
            _ => Err("expected false, \"n/a\", \"stock\" or \"enhanced\"".into()),
        }
    }
}

impl From<Campaign> for Repr {
    fn from(c: Campaign) -> Repr {
        match c {
            Campaign::No => Repr::Bool(false),
            Campaign::NotApplicable => Repr::Text(NA.into()),
            Campaign::Stock => Repr::Text("stock".into()),
            Campaign::Enhanced => Repr::Text("enhanced".into()),
        }
    }
}

impl TryFrom<Repr> for Listed {
    type Error = String;
    fn try_from(r: Repr) -> Result<Self, String> {
        match r {
            Repr::List(l) => Ok(Listed::List(l)),
            Repr::Bool(false) => Ok(Listed::List(Vec::new())),
            Repr::Text(t) if t == NA => Ok(Listed::NotApplicable),
            _ => Err("expected a list, false or \"n/a\"".into()),
        }
    }
}

impl From<Listed> for Repr {
    fn from(l: Listed) -> Repr {
        match l {
            Listed::List(l) if l.is_empty() => Repr::Bool(false),
            Listed::List(l) => Repr::List(l),
            Listed::NotApplicable => Repr::Text(NA.into()),
        }
    }
}

/// Descriptor `[features]`. Every key is optional; see the module docs.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Features {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub singleplayer: Option<Support>,
    /// Computer opponents/teammates (`"n/a"`: the game needs none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bots: Option<Support>,
    /// Controllers on one machine (baseline: 12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_players: Option<u32>,
    /// Couch modes of single-player games: `shared`, `split`, `side-by-side`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_modes: Option<Listed>,
    /// Players in one online game (baseline: 16; 0 = no online play).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_players: Option<u32>,
    /// Plays with the original program's own online play (0.3.98: only that).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_native: Option<Support>,
    /// Online play that needs no service at all: the local network or a
    /// typed address (0.3.98).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_direct: Option<Support>,
    /// Several players control one seat/faction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archon: Option<Support>,
    /// Remote viewports as split screen ⇄ only your own view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_toggle: Option<Support>,
    /// Pause on drop, reassign seats, AI takeover, join a running game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resilient: Option<Support>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ladder: Option<Support>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaderboards: Option<Support>,
    /// `keyboard`, `mouse`, `controller`, `touch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Listed>,
    /// Xbox-style controller glyphs, shown when a controller is in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyphs: Option<Support>,
    /// What syncs to the account: `settings`, `progress`, `saves`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<Listed>,
    /// Each controller picks its Warpzone account in the setup screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accounts_per_seat: Option<Support>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coop_campaign: Option<Campaign>,
    /// Headless fast self-play, rated bots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_training: Option<Support>,
    /// Mods through the Warpzone mod archive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mods: Option<Support>,
    /// Everything works offline and syncs later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<Support>,
    /// Warp mode (`--warpzone-warp`), the warp menu, game switching. The
    /// launcher shows its Warp button only for `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<Support>,
    /// The game can be switched to from an *online* warp match: it hosts or
    /// joins the hand-off's room by itself (`--warpzone-handoff` with a room,
    /// or seamless standby with `hosts_room`/`room()`). `false` keeps it out
    /// of the online switch list (2026-11-07: such a game was offered
    /// and refused). Missing = assume yes when `warp` is true. Not a baseline
    /// line of its own (no icon): it refines `warp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp_online: Option<Support>,
    /// Vanilla mode (2026-11-19): started with `--warpzone-vanilla` (or
    /// `WARPZONE_VANILLA=1`) the game looks like the original — no warp UI,
    /// no Warpzone integration, none of the other enhancements. The launcher
    /// shows its *Vanilla* button only for `true`; the Steam tool
    /// "Warpzone (vanilla)" starts every game that way. Not a baseline line
    /// (no icon).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vanilla: Option<Support>,
    /// Uses the launcher-wide display and volume settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub common_settings: Option<Support>,
    /// Linux, Windows and macOS (+ Android, PortMaster where it makes sense)
    /// without one being second-class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platforms_equal: Option<Support>,
    /// Per seat, offline, with the game's own names and icons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub achievements: Option<Support>,
    /// Friend list, friends-only rooms, joining friends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friends: Option<Support>,
    /// Watching live games.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spectators: Option<Support>,
    /// Automatic recording, the viewer, game-specific stats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replays: Option<Support>,
    /// Playing on from any point of a replay with any players or bots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_resume: Option<Support>,
    /// BCP 47 language tags of everything we write ([`LANGUAGES`] are required).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translations: Option<Listed>,
    /// Feature key → why it is missing or partial, shown with the icon.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unsupported_reason: BTreeMap<String, String>,
    /// Keys a newer descriptor has and this version does not know. Clients keep
    /// working with them (no `deny_unknown_fields` here, unlike the rest of the
    /// descriptor, so a key added later never empties an old launcher's
    /// library); [`Features::validate`] rejects them, so `check-games` still
    /// catches typos.
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unknown: BTreeMap<String, serde_json::Value>,
}

/// One baseline feature: its key, a short name and one sentence for players.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Baseline {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
}

const fn b(key: &'static str, label: &'static str, about: &'static str) -> Baseline {
    Baseline { key, label, about }
}

/// Every baseline feature in display order (= `docs/warpzone-game.md`'s checklist).
pub const BASELINE: &[Baseline] = &[
    b("singleplayer", "Single player", "Play alone, unless the game is made for co-op only."),
    b("bots", "Bots", "Computer players wherever the game has opponents or teammates."),
    b("local_players", "Players on one screen", "At least twelve controllers on one machine."),
    b("local_modes", "Couch modes", "Single-player games played together: one shared screen, split screen, or side by side."),
    b("online_players", "Online players", "At least sixteen players online, mixed with local players."),
    b("online_native", "Original online play", "Plays with the original game's own online play."),
    b("online_direct", "Direct play", "Plays over the local network or a typed address, without any service."),
    b("archon", "Archon mode", "Several players control the same faction or character."),
    b("view_toggle", "View toggle", "One button switches between everyone's views and only your own."),
    b("resilient", "Drop-in, drop-out", "A dropped player pauses the game; anyone can take over a seat, hand it to a bot or join a running game."),
    b("ladder", "Ranked ladder", "Ranked matchmaking and seasons through Warpzone."),
    b("leaderboards", "Leaderboards", "Scores and times compared through Warpzone."),
    b("input", "Every input", "Keyboard and mouse, controller, and touch on Android — each polished."),
    b("glyphs", "Controller glyphs", "Proper Xbox-style button glyphs whenever a controller is used."),
    b("accounts_per_seat", "An account per player", "Every controller picks its own Warpzone account, with its own settings."),
    b("sync", "Cloud sync", "Settings, progress and savegames follow the player's account to every device."),
    b("offline", "Works offline", "Everything works without a connection and syncs later."),
    b("coop_campaign", "Co-op campaign", "The campaign played together, locally and online."),
    b("bot_training", "Bot training", "Headless self-play trains bots of many strengths, measured by a rating."),
    b("mods", "Mods", "Mods from the Warpzone mod archive, without touching the game's code."),
    b("warp", "Warp mode", "One button drops everyone straight into the game, and the warp menu switches games."),
    b("common_settings", "Shared settings", "Display mode, resolution and volume set once in the launcher for every game."),
    b("platforms_equal", "Equal on all platforms", "Linux, Windows and macOS (plus Android and handhelds where it makes sense), none second-class."),
    b("achievements", "Achievements", "Every player earns them on their own account, offline too, with the game's own names and icons."),
    b("friends", "Friends", "A friend list, friends-only rooms and joining friends directly."),
    b("spectators", "Spectators", "Watch live games without slowing the players down."),
    b("replays", "Replays", "Games are recorded automatically and can be watched with game-specific stats."),
    b("replay_resume", "Resume from a replay", "Play on from any point of a replay, with any players or bots."),
    b("translations", "Six languages", "Everything we write comes in English, German, French, Spanish, Simplified Chinese and Russian."),
];

/// The baseline entry for `key`.
pub fn baseline(key: &str) -> Option<&'static Baseline> {
    BASELINE.iter().find(|b| b.key == key)
}

/// The short name and the sentence of feature `key` in language `lang` (a
/// language tag; one of [`LANGUAGES`] or something like `de-AT`), for the launcher
/// and the website alike. [`Baseline`] itself stays the English text.
pub fn localized(key: &str, lang: &str) -> (&'static str, &'static str) {
    let en = baseline(key).map(|b| (b.label, b.about)).unwrap_or(("", ""));
    translated(lang).and_then(|l| l.features.iter().find(|f| f.0 == key)).map(|f| (f.1, f.2)).unwrap_or(en)
}

fn translated(lang: &str) -> Option<&'static crate::features_i18n::Lang> {
    let wanted = lang.split('-').next().unwrap_or(lang);
    crate::features_i18n::LANGS.iter().find(|l| l.tag.eq_ignore_ascii_case(lang)).or_else(|| {
        // `de-AT` is German, but Chinese scripts do not stand in for each other.
        crate::features_i18n::LANGS.iter().find(|l| !wanted.eq_ignore_ascii_case("zh") && l.tag.eq_ignore_ascii_case(wanted))
    })
}

pub const LOCAL_MODES: &[&str] = &["shared", "split", "side-by-side"];
pub const INPUTS: &[&str] = &["keyboard", "mouse", "controller", "touch"];
pub const SYNC_KINDS: &[&str] = &["settings", "progress", "saves"];
/// The languages `translations` needs for the baseline. Others are welcome: any
/// well-formed tag is allowed, these are the ones that count.
pub const LANGUAGES: &[&str] = &["en", "de", "fr", "es", "zh-Hans", "ru"];

/// Baseline numbers.
pub const LOCAL_BASELINE: u32 = 12;
pub const ONLINE_BASELINE: u32 = 16;

/// The verdict on one feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Meets the baseline.
    Yes,
    /// Some of it (fewer players, some sync kinds, the stock campaign only).
    /// No icon.
    Partial,
    /// Unsupported: the launcher and the website show an icon.
    No,
    /// Does not apply to this game. No icon.
    NotApplicable,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Yes => "yes",
            Status::Partial => "partial",
            Status::No => "no",
            Status::NotApplicable => "n/a",
        }
    }
}

/// One line of [`Features::checklist`].
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub feature: &'static Baseline,
    pub status: Status,
    /// What the value says in words ("up to 4", "keyboard, controller"),
    /// empty where the status says it all.
    pub detail: String,
    /// `unsupported_reason` for this key.
    pub reason: Option<String>,
}

fn support(s: Option<Support>) -> Option<Status> {
    s.map(|s| match s {
        Support::Yes => Status::Yes,
        Support::No => Status::No,
        Support::NotApplicable => Status::NotApplicable,
    })
}

fn count(n: Option<u32>, baseline: u32) -> Option<(Status, String)> {
    n.map(|n| match n {
        0 | 1 => (Status::No, String::new()),
        n if n >= baseline => (Status::Yes, format!("up to {n}")),
        n => (Status::Partial, format!("up to {n}")),
    })
}

/// A list where every one of `all` counts: all → yes, some → partial, none → no.
fn listed(l: &Option<Listed>, all: &[&str]) -> Option<(Status, String)> {
    l.as_ref().map(|l| match l {
        Listed::NotApplicable => (Status::NotApplicable, String::new()),
        Listed::List(items) => {
            let have = all.iter().filter(|a| items.iter().any(|i| i == *a)).count();
            let status = if have == 0 {
                Status::No
            } else if have == all.len() {
                Status::Yes
            } else {
                Status::Partial
            };
            (status, items.join(", "))
        }
    })
}

impl Line {
    /// [`Line::detail`] in language `lang`: its "up to" and the option names of
    /// lists. What has no translation stays as it is, like language tags.
    pub fn detail_in(&self, lang: &str) -> String {
        let Some(l) = translated(lang) else { return self.detail.clone() };
        if let Some(n) = self.detail.strip_prefix("up to ") {
            return l.up_to.replace("{n}", n);
        }
        let word = |w: &str| l.words.iter().find(|x| x.0 == w).map_or(w.to_string(), |x| x.1.to_string());
        if l.words.iter().any(|x| x.0 == self.detail) {
            return word(&self.detail);
        }
        self.detail.split(", ").map(word).collect::<Vec<_>>().join(", ")
    }
}

impl Features {
    /// The verdict on every key the descriptor states, in [`BASELINE`] order.
    /// `android`: the game has an Android build, so touch input is expected.
    pub fn checklist(&self, android: bool) -> Vec<Line> {
        let mut out = Vec::new();
        for f in BASELINE {
            let plain = |s: Option<Support>| support(s).map(|s| (s, String::new()));
            let v: Option<(Status, String)> = match f.key {
                "singleplayer" => plain(self.singleplayer),
                "bots" => plain(self.bots),
                "local_players" => count(self.local_players, LOCAL_BASELINE),
                "local_modes" => listed(&self.local_modes, LOCAL_MODES),
                "online_players" => count(self.online_players, ONLINE_BASELINE),
                "online_native" => plain(self.online_native),
                "online_direct" => plain(self.online_direct),
                "archon" => plain(self.archon),
                "view_toggle" => plain(self.view_toggle),
                "resilient" => plain(self.resilient),
                "ladder" => plain(self.ladder),
                "leaderboards" => plain(self.leaderboards),
                "input" => self.input.as_ref().map(|l| input_status(l, android)),
                "glyphs" => plain(self.glyphs),
                "accounts_per_seat" => plain(self.accounts_per_seat),
                "sync" => listed(&self.sync, SYNC_KINDS),
                "offline" => plain(self.offline),
                "coop_campaign" => self.coop_campaign.map(|c| match c {
                    Campaign::No => (Status::No, String::new()),
                    Campaign::NotApplicable => (Status::NotApplicable, String::new()),
                    Campaign::Stock => (Status::Partial, "stock campaign".into()),
                    Campaign::Enhanced => (Status::Yes, "adapted for several factions".into()),
                }),
                "bot_training" => plain(self.bot_training),
                "mods" => plain(self.mods),
                "warp" => plain(self.warp),
                "common_settings" => plain(self.common_settings),
                "platforms_equal" => plain(self.platforms_equal),
                "achievements" => plain(self.achievements),
                "friends" => plain(self.friends),
                "spectators" => plain(self.spectators),
                "replays" => plain(self.replays),
                "replay_resume" => plain(self.replay_resume),
                "translations" => listed(&self.translations, LANGUAGES),
                _ => None,
            };
            if let Some((status, detail)) = v {
                out.push(Line { feature: f, status, detail, reason: self.unsupported_reason.get(f.key).cloned() });
            }
        }
        out
    }

    /// The features that get an icon: everything marked unsupported.
    pub fn unsupported(&self, android: bool) -> Vec<&'static Baseline> {
        self.checklist(android).into_iter().filter(|l| l.status == Status::No).map(|l| l.feature).collect()
    }

    /// Whether `key` is stated as fully supported.
    pub fn supports(&self, key: &str) -> bool {
        self.checklist(false).iter().any(|l| l.feature.key == key && l.status == Status::Yes)
    }

    /// Checks beyond what serde enforces (`check-games`, the server's loader).
    pub fn validate(&self) -> Result<(), String> {
        if let Some(k) = self.unknown.keys().next() {
            return Err(format!("features: unknown key {k}"));
        }
        if self.local_players.is_some_and(|n| n == 0 || n > 64) {
            return Err("features.local_players must be 1..=64".into());
        }
        if self.online_players.is_some_and(|n| n > 64) {
            return Err("features.online_players must be 0..=64".into());
        }
        for (key, list, allowed) in [("local_modes", &self.local_modes, LOCAL_MODES), ("input", &self.input, INPUTS), ("sync", &self.sync, SYNC_KINDS)] {
            for item in list.iter().flat_map(|l| l.items()) {
                if !allowed.contains(&item.as_str()) {
                    return Err(format!("features.{key}: unknown value {item} (one of {})", allowed.join(", ")));
                }
            }
        }
        for tag in self.translations.iter().flat_map(|l| l.items()) {
            if !crate::names::valid_language_tag(tag) {
                return Err(format!("features.translations: {tag} is not a language tag such as en or zh-Hans"));
            }
        }
        for (k, why) in &self.unsupported_reason {
            if baseline(k).is_none() {
                return Err(format!("features.unsupported_reason: unknown feature {k}"));
            }
            if why.trim().is_empty() || why.chars().count() > 200 {
                return Err(format!("features.unsupported_reason.{k}: 1 to 200 characters"));
            }
        }
        Ok(())
    }
}

/// Keyboard and controller are the baseline everywhere, touch with an
/// Android build; mouse only where the game uses one, so it is not required.
fn input_status(l: &Listed, android: bool) -> (Status, String) {
    match l {
        Listed::NotApplicable => (Status::NotApplicable, String::new()),
        Listed::List(items) => {
            let has = |i: &str| items.iter().any(|x| x == i);
            let status = if !has("controller") || !has("keyboard") {
                Status::No
            } else if android && !has("touch") {
                Status::Partial
            } else {
                Status::Yes
            };
            (status, items.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_feature_and_nothing_else() {
        assert_eq!(crate::features_i18n::LANGS.iter().map(|l| l.tag).collect::<Vec<_>>(), ["de", "fr", "es", "zh-Hans", "ru"]);
        for l in crate::features_i18n::LANGS {
            assert_eq!(l.features.len(), BASELINE.len(), "{}", l.tag);
            for (f, b) in l.features.iter().zip(BASELINE) {
                assert_eq!(f.0, b.key, "{}", l.tag);
                // Some words are the same in other languages; the sentences never are.
                assert!(!f.1.is_empty() && (f.1 != b.label || matches!(b.key, "bots" | "mods" | "replays" | "translations")), "{}: {}", l.tag, b.key);
                assert_ne!(f.2, b.about, "{}: {}", l.tag, b.key);
            }
            assert!(l.up_to.contains("{n}"), "{}", l.tag);
        }
    }

    #[test]
    fn languages_fall_back_sensibly() {
        assert_eq!(localized("sync", "en").0, "Cloud sync");
        assert_eq!(localized("sync", "pt-BR").0, "Cloud sync", "no such catalog: English");
        assert_eq!(localized("sync", "de-AT"), localized("sync", "de"));
        assert_ne!(localized("sync", "de").0, "Cloud sync");
        assert_eq!(localized("sync", "zh-Hant").0, "Cloud sync", "Simplified does not stand in for Traditional");
        assert_eq!(localized("no-such-feature", "de"), ("", ""));
    }

    #[test]
    fn details_follow_the_language() {
        let f = Features {
            local_players: Some(4),
            input: Some(Listed::List(vec!["keyboard".into(), "controller".into()])),
            translations: Some(Listed::List(vec!["en".into(), "de".into()])),
            coop_campaign: Some(Campaign::Stock),
            ..Default::default()
        };
        let d = |k: &str, lang: &str| f.checklist(false).into_iter().find(|l| l.feature.key == k).unwrap().detail_in(lang);
        assert_eq!(d("local_players", "en"), "up to 4");
        assert!(d("local_players", "de").contains('4') && !d("local_players", "de").contains("up to"));
        assert!(!d("input", "de").contains("keyboard"));
        assert_eq!(d("translations", "de"), "en, de", "language tags stay");
        assert_ne!(d("coop_campaign", "ru"), "stock campaign");
    }

    fn parse(src: &str) -> Features {
        #[derive(Deserialize)]
        struct D {
            features: Features,
        }
        toml::from_str::<D>(&format!("[features]\n{src}")).unwrap().features
    }

    #[test]
    fn design_example_parses_and_round_trips() {
        let f = parse(
            r#"
            singleplayer = true
            bots = true
            local_players = 12
            local_modes = ["shared", "split", "side-by-side"]
            online_players = 16
            online_native = false
            online_direct = true
            archon = true
            view_toggle = "n/a"
            resilient = true
            ladder = true
            leaderboards = false
            input = ["keyboard", "mouse", "controller", "touch"]
            glyphs = true
            sync = ["settings", "progress", "saves"]
            accounts_per_seat = true
            coop_campaign = "n/a"
            bot_training = true
            mods = true
            offline = true
            warp = true
            vanilla = true
            common_settings = true
            platforms_equal = true
            achievements = true
            friends = true
            spectators = "n/a"
            replays = true
            replay_resume = false
            translations = ["en", "de", "fr", "es", "zh-Hans", "ru", "pt-BR"]
            unsupported_reason = { leaderboards = "no scores in the original" }
            "#,
        );
        f.validate().unwrap();
        assert_eq!(f.view_toggle, Some(Support::NotApplicable));
        assert_eq!(f.coop_campaign, Some(Campaign::NotApplicable));
        let json = serde_json::to_string(&f).unwrap();
        assert!(json.contains(r#""view_toggle":"n/a""#) && json.contains(r#""online_native":false"#), "{json}");
        assert_eq!(serde_json::from_str::<Features>(&json).unwrap(), f);
        let no: Vec<_> = f.unsupported(true).iter().map(|b| b.key).collect();
        assert_eq!(no, ["online_native", "leaderboards", "replay_resume"]);
        let lb = f.checklist(true).into_iter().find(|l| l.feature.key == "leaderboards").unwrap();
        assert_eq!(lb.reason.as_deref(), Some("no scores in the original"));
        assert!(f.supports("warp") && f.supports("translations"));
    }

    #[test]
    fn translations_count_the_required_languages() {
        let st = |src: &str| parse(src).checklist(false).into_iter().find(|l| l.feature.key == "translations").map(|l| l.status);
        assert_eq!(st("translations = [\"en\", \"de\", \"fr\", \"es\", \"zh-Hans\", \"ru\"]"), Some(Status::Yes));
        assert_eq!(st("translations = [\"en\", \"de\"]"), Some(Status::Partial));
        assert_eq!(st("translations = [\"pt-BR\"]"), Some(Status::No), "others are welcome but do not count");
        assert_eq!(st("translations = false"), Some(Status::No));
        assert_eq!(st("translations = \"n/a\""), Some(Status::NotApplicable));
        assert_eq!(st(""), None);
        // Traditional Chinese and others validate, misspellings do not.
        parse("translations = [\"en\", \"zh-Hant\", \"pt-BR\"]").validate().unwrap();
        assert!(parse("translations = [\"zh-hans\"]").validate().unwrap_err().contains("zh-hans"));
        assert!(parse("translations = [\"English\"]").validate().is_err());
    }

    #[test]
    fn missing_keys_are_unknown_and_serialize_to_nothing() {
        let f = parse("");
        assert!(f.checklist(false).is_empty());
        assert_eq!(serde_json::to_string(&f).unwrap(), "{}");
        assert!(!f.supports("warp"));
    }

    #[test]
    fn verdicts() {
        let f = parse(
            r#"
            local_players = 4
            online_players = 0
            local_modes = "n/a"
            sync = ["settings"]
            input = ["keyboard", "controller"]
            coop_campaign = "stock"
            mods = false
            "#,
        );
        f.validate().unwrap();
        let st = |k: &str| f.checklist(true).into_iter().find(|l| l.feature.key == k).map(|l| (l.status, l.detail));
        assert_eq!(st("local_players"), Some((Status::Partial, "up to 4".into())));
        assert_eq!(st("online_players").unwrap().0, Status::No);
        assert_eq!(st("local_modes").unwrap().0, Status::NotApplicable);
        assert_eq!(st("sync").unwrap().0, Status::Partial);
        // Android build without touch: partial; no Android build: complete.
        assert_eq!(st("input").unwrap().0, Status::Partial);
        assert_eq!(f.checklist(false).into_iter().find(|l| l.feature.key == "input").unwrap().status, Status::Yes);
        assert_eq!(st("coop_campaign").unwrap().0, Status::Partial);
        assert_eq!(f.unsupported(true).iter().map(|b| b.key).collect::<Vec<_>>(), ["online_players", "mods"]);
        let none = parse("input = [\"mouse\"]\nsync = false");
        assert_eq!(none.unsupported(false).iter().map(|b| b.key).collect::<Vec<_>>(), ["input", "sync"]);
        assert_eq!(serde_json::to_string(&none.sync).unwrap(), "false");
    }

    #[test]
    fn validation_catches_typos_and_bad_values() {
        assert!(parse("warp_mode = true").validate().unwrap_err().contains("unknown key warp_mode"));
        assert!(parse("input = [\"gamepad\"]").validate().is_err());
        assert!(parse("local_modes = [\"splitscreen\"]").validate().is_err());
        assert!(parse("local_players = 0").validate().is_err());
        assert!(parse("online_players = 100").validate().is_err());
        assert!(parse("unsupported_reason = { warpmode = \"x\" }").validate().is_err());
        assert!(parse("unsupported_reason = { warp = \"\" }").validate().is_err());
        #[derive(Deserialize, Debug)]
        #[allow(dead_code)]
        struct D {
            features: Features,
        }
        assert!(toml::from_str::<D>("[features]\nwarp = \"yes\"").is_err());
        assert!(toml::from_str::<D>("[features]\ncoop_campaign = true").is_err());
        assert!(toml::from_str::<D>("[features]\nsync = true").is_err());
    }

    #[test]
    fn newer_keys_do_not_break_older_clients() {
        let f: Features = serde_json::from_str(r#"{"warp":true,"teleport":true}"#).unwrap();
        assert_eq!(f.warp, Some(Support::Yes));
        assert!(f.unknown.contains_key("teleport"));
    }

    #[test]
    fn baseline_matches_the_checklist_keys() {
        let mut all = Features::default();
        all.unsupported_reason = BASELINE.iter().map(|b| (b.key.to_string(), "x".to_string())).collect();
        all.validate().unwrap();
        // Every baseline key is evaluated (a key without a match arm would never show).
        let src: String = BASELINE
            .iter()
            .map(|b| match b.key {
                "local_players" | "online_players" => format!("{} = 2\n", b.key),
                "local_modes" | "input" | "sync" => format!("{} = false\n", b.key),
                _ => format!("{} = false\n", b.key),
            })
            .collect();
        assert_eq!(parse(&src).checklist(false).len(), BASELINE.len());
    }
}
