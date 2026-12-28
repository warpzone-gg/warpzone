//! Game descriptors: one TOML file per game (`games/<id>.toml`).
//!
//! The descriptor is everything the server, the launcher and the website know
//! about a game. The server does not know what a game *does* with rooms, mods
//! or scores; the descriptor only says which features the game uses, what its
//! mod categories are called, how to install and launch it, and which room
//! metadata keys the browser should show. Adding a game — ours or a
//! third-party one — means adding a descriptor; see `docs/descriptors.md`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::text::Text;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GameDescriptor {
    /// Stable id, also the file name (`my-game`).
    pub id: String,
    pub name: String,
    /// One line for cards. Every text of a descriptor is a string (English)
    /// or a map of languages ([`Text`]).
    pub tagline: Text,
    /// A paragraph for the game page (plain text).
    #[serde(default)]
    pub description: Text,
    /// Project page (source repository).
    #[serde(default)]
    pub homepage: Option<String>,
    /// Card artwork (absolute URL or a path under the site's `/static/`).
    #[serde(default)]
    pub art: Option<String>,
    /// Accent colour for cards (`#rrggbb`).
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Integration tier the game currently implements (0–3, `docs/integration.md`).
    #[serde(default)]
    pub tier: u8,
    /// `true` for games not made by this project; shown with a badge.
    #[serde(default)]
    pub third_party: bool,
    /// Development status shown on the card (`preview`, `in development`, ...).
    #[serde(default)]
    pub status: Option<String>,
    /// What the player must bring (original game data, ROM, ...). Shown before
    /// installing.
    #[serde(default)]
    pub requires: Option<Text>,
    /// The game whose files this engine plays, when the engine is not that
    /// game itself (`The Settlers II Gold Edition`): shown under the name, so
    /// a listing never reads as the original game. `name` stays the engine's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<String>,
    /// Hidden from the website and launcher (still served by id).
    #[serde(default)]
    pub hidden: bool,
    /// Players on one machine with their own controllers (couch play); shown
    /// as the controller icon. `None` = not stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_players: Option<u32>,
    #[serde(default)]
    pub install: Option<Install>,
    #[serde(default)]
    pub launch: Option<Launch>,
    #[serde(default)]
    pub rooms: Option<Rooms>,
    #[serde(default)]
    pub mods: Option<Mods>,
    /// `[replays]`: how the game's recordings are named on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replays: Option<Replays>,
    #[serde(default)]
    pub ladder: Vec<LadderQueue>,
    #[serde(default)]
    pub leaderboards: Vec<Leaderboard>,
    /// Season length for this game's ladder: `monthly`, `quarterly` (default)
    /// or `yearly`.
    #[serde(default = "default_season")]
    pub season: String,
    #[serde(default)]
    pub tier0: Option<Tier0>,
    /// Original game data the player must provide; the launcher searches for
    /// it and hands it to the game (`docs/descriptors.md#game-data`).
    #[serde(default)]
    pub data: Vec<DataRequirement>,
    /// "Add to Steam": name and artwork for the non-Steam shortcut.
    #[serde(default)]
    pub steam: Option<SteamShortcut>,
    /// Banner motif for the launcher's procedural tile when there is no
    /// `art`: `arena`, `blocks`, `castle`, `crypt`, `pipes`, `tanks`, `waves`.
    #[serde(default)]
    pub motif: Option<String>,
    /// The game's id on SteamGridDB (`steamgriddb.com/game/<id>`): the
    /// launcher looks up portrait art there at run time and caches it. Only
    /// the id is stored; no artwork is shipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steamgriddb: Option<u64>,
    /// How much of the Warpzone baseline the game supports (`docs/warpzone-game.md`):
    /// icons for what is missing in the launcher and on the website. `None` =
    /// not filled in (no icons). Not the same as the `features()` method,
    /// which lists the server features the game uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<crate::features::Features>,
    /// How the engine was made: optional, checked by [`GameDescriptor::validate`]
    /// when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Provenance>,
    /// What players can earn (`docs/descriptors.md#achievements`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub achievements: Vec<Achievement>,
    /// Launcher-only library tile the server hosts (`GET /games/{id}/tile`):
    /// a short hash of the image, so launchers cache it and notice a new one.
    /// Set by the server when it serves the catalog, never by a descriptor
    /// file (the server drops it from those), and never shown on the website.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<String>,
}

/// `[replays]`: the game's own ending for its recordings (`wuselreplay`);
/// launchers list files with it and with `.wzreplay` (`docs/descriptors.md#replays`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Replays {
    /// One word, lowercase letters and digits, without the dot.
    pub extension: String,
}

/// Whether `ext` may be a game's file ending: one word of 2–24 lowercase ASCII
/// letters and digits, starting with a letter.
pub fn valid_extension(ext: &str) -> bool {
    (2..=24).contains(&ext.len()) && ext.starts_with(|c: char| c.is_ascii_lowercase()) && ext.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// `[provenance]`: how the engine was made (optional).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// `observation`, `fork` or `port` (0.3.98: a new program that takes
    /// over parts of open projects).
    pub method: String,
    /// https link to the repository's `PROVENANCE.md`.
    pub url: String,
    /// SPDX licence id or expression of the engine.
    pub licence: String,
    /// `fork` only: the project it was forked from (https).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// `port` only, and required there: the open projects it takes parts of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
}

/// `[provenance] sources`: one open project a port takes parts of.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// https link to the project.
    pub url: String,
    /// SPDX licence id or expression of the parts taken.
    pub licence: String,
}

/// `[[achievements]]`: one thing a player can earn. Names and descriptions are
/// the game's own text, per language tag.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Achievement {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<u32>,
    /// Not shown before it is earned.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Who earns it: one player, the players who took part, or everybody in the game.
    #[serde(default, skip_serializing_if = "AchievementScope::is_player")]
    pub scope: AchievementScope,
    /// A count to reach ("win 100 matches"): the game reports progress, and
    /// reaching the goal earns it (0.3.92).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<u32>,
    /// Levels of one achievement: entries with the same `series` are its
    /// levels, in the order of their `goal` (0.3.92).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// Our own art: a path in the game's release, or an https URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Language tag → text; `en` is required.
    pub name: BTreeMap<String, String>,
    /// Language tag → text; `en` is required.
    pub description: BTreeMap<String, String>,
}

/// Who earns an achievement (`docs/descriptors.md#achievements`). The game decides
/// whom it unlocks for; this says so to the players, and every one of them earns it
/// on their own account either way.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AchievementScope {
    /// One player's own deed ("shoot down five in three minutes").
    #[default]
    Player,
    /// The players who took part in something: two of four, say.
    Group,
    /// The game as a whole: everybody playing earns it.
    Game,
}

impl AchievementScope {
    pub fn is_player(&self) -> bool {
        *self == AchievementScope::Player
    }
}

/// Most `[[achievements]]` of one game.
pub const MAX_ACHIEVEMENTS: usize = 1000;

/// How the game appears in Steam when the launcher adds it as a non-Steam
/// game. Missing images are rendered from the launcher's tile artwork.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct SteamShortcut {
    /// Name in the Steam library (default: the game's `name`).
    #[serde(default)]
    pub name: Option<String>,
    /// 600×900 portrait capsule (PNG/JPEG URL).
    #[serde(default)]
    pub capsule: Option<String>,
    /// 920×430 wide capsule.
    #[serde(default)]
    pub wide: Option<String>,
    /// 1920×620 hero banner.
    #[serde(default)]
    pub hero: Option<String>,
    /// Transparent logo drawn over the hero.
    #[serde(default)]
    pub logo: Option<String>,
    /// Square icon.
    #[serde(default)]
    pub icon: Option<String>,
}

/// Original data a game needs and how the launcher finds and hands it over.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DataRequirement {
    pub id: String,
    pub label: Text,
    #[serde(default)]
    pub description: Option<Text>,
    /// What identifies a usable source, case-insensitive globs. A plain name
    /// matches a file (`DIABDAT.MPQ`, `setup_the_settlers_2_gold_*.exe`); a
    /// pattern with `/` matches a directory containing that path
    /// (`DATA/IO/IO.DAT` finds the folder holding `DATA`); `./d2exp.mpq`
    /// matches the folder that directly contains the file.
    pub files: Vec<String>,
    /// Folder names under Steam's `steamapps/common`.
    #[serde(default)]
    pub steam: Vec<String>,
    /// Folder names of GOG installs (GOG Galaxy, Heroic, `~/GOG Games`).
    #[serde(default)]
    pub gog: Vec<String>,
    /// Also look in the Downloads folder.
    #[serde(default = "yes")]
    pub downloads: bool,
    /// Also look on mounted discs and images.
    #[serde(default = "yes")]
    pub discs: bool,
    /// Where to buy it.
    #[serde(default)]
    pub buy: Vec<Link>,
    /// Legal free sources (shareware, freeware releases).
    #[serde(default)]
    pub free: Vec<Link>,
    /// Refused by [`GameDescriptor::validate`]: the launcher never downloads the
    /// original. Still read because released servers can send it, and the
    /// client code that handled it has not been removed yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fetch: Vec<Fetch>,
    /// Hand-over: run the game once with these arguments (`{path}` = what was
    /// found) — preferred, the game's own importer validates it.
    #[serde(default)]
    pub import_args: Vec<String>,
    /// Or copy what was found here (`{install}` = the game's install
    /// directory, `~` = home). A directory match copies the directory's contents.
    #[serde(default)]
    pub copy_to: Option<String>,
    /// Which files of a found *folder* are copied — sent to another of the
    /// player's devices, or into `copy_to` (2026-11-07: "copying game files
    /// should know which files to copy"). Case-insensitive paths relative to
    /// the folder, `/`-separated, matched at any depth: `*` within one name,
    /// `**` any number of folders, a folder copies everything in it, `!`
    /// first leaves out, `/` first anchors to the folder, the last matching
    /// line decides. Empty = everything. Always left out unless a line names
    /// them again: [`COPY_SKIP`]; always copied: what `files` and `known`
    /// name, so the copy is found again. See [`DataRequirement::copies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy: Vec<String>,
    /// Path (same placeholders) whose existence means the data is already in
    /// place, so the launcher does not ask again.
    #[serde(default)]
    pub present: Vec<String>,
    /// Nice to have, not needed to play (e.g. a ROM that only adds sound): the
    /// launcher still looks for it and hands it over, but never blocks on it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub optional: bool,
    /// Android: a folder sent from another device arrives as one zip
    /// (Download/Warpzone/<game>/<folder>.zip, `application/zip`) instead of
    /// unpacked, for games that import from a zip the player taps or shares
    /// rather than through a file picker. Launchers before 0.3.6 never see it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub android_zip: bool,
    /// Fingerprints of known-good files. When present, the launcher checks a
    /// found file before anything is downloaded: verified, unknown or wrong.
    #[serde(default)]
    pub known: Vec<KnownFile>,
}

/// Installer and redistributable clutter of store installs that no game reads:
/// never copied unless a descriptor's `copy` names it.
pub const COPY_SKIP: &[&str] = &[
    "!_CommonRedist",
    "!__Installer",
    "!_Redist",
    "!Redist",
    "!DirectX",
    "!vcredist*",
    "!unins*.exe",
    "!unins*.dat",
    "!unins*.msg",
    "!Thumbs.db",
    "!desktop.ini",
    "!.DS_Store",
    "!*.log",
];

/// Whether `pattern` (a `copy` line without its `!`) matches the relative
/// path `rel`; see [`DataRequirement::copy`].
pub fn copy_match(pattern: &str, rel: &str) -> bool {
    fn segs(p: &[String], s: &[String]) -> bool {
        match p.first() {
            // The pattern ended inside the path: it named a folder of it.
            None => true,
            Some(x) if x == "**" => (0..=s.len()).any(|i| segs(&p[1..], &s[i..])),
            Some(x) => !s.is_empty() && glob_match(x, &s[0]) && segs(&p[1..], &s[1..]),
        }
    }
    let split = |t: &str| -> Vec<String> { t.to_lowercase().split(['/', '\\']).filter(|x| !x.is_empty() && *x != ".").map(String::from).collect() };
    let p = split(pattern);
    let s = split(rel);
    if p.is_empty() || s.is_empty() {
        return false;
    }
    if pattern.starts_with('/') {
        return segs(&p, &s);
    }
    (0..s.len()).any(|i| segs(&p, &s[i..]))
}

impl DataRequirement {
    /// Whether the file at `rel` (relative to a found folder) is copied: sent
    /// to another device or into `copy_to`.
    pub fn copies(&self, rel: &str) -> bool {
        let named = self.files.iter().map(|f| f.as_str()).chain(self.known.iter().map(|k| k.file.as_str())).filter(|f| !f.is_empty());
        if named.clone().any(|f| copy_match(f, rel)) {
            return true;
        }
        let mut keep = !self.copy.iter().any(|l| !l.starts_with('!'));
        for line in COPY_SKIP.iter().copied().chain(self.copy.iter().map(|l| l.as_str())) {
            let (exclude, pat) = match line.strip_prefix('!') {
                Some(p) => (true, p),
                None => (false, line),
            };
            if copy_match(pat, rel) {
                keep = !exclude;
            }
        }
        keep
    }
}

/// A known-good file: for a file match the file itself (`file` empty), for a
/// directory match the file at `file` inside it. Size is compared first, so
/// large files are only hashed when the size already fits.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KnownFile {
    /// What this fingerprint is ("World, Rev A (v1.1)", "GOG installer 2.0").
    pub label: String,
    #[serde(default)]
    pub file: String,
    pub size: u64,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// `false` for versions the game does not accept (shown as "wrong version").
    #[serde(default = "yes")]
    pub supported: bool,
}

/// One file `[[data]] fetch` named (refused now, see [`DataRequirement::fetch`]).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fetch {
    /// Where it comes from, shown to the player ("DOS Games Archive").
    pub label: String,
    /// https URL of the file itself (redirects are followed).
    pub url: String,
    /// Saved under this name (`sh_dos.zip`).
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// Why it may be downloaded: the licence, quoted or named. Shown to the player.
    pub license: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub label: String,
    pub url: String,
}

fn yes() -> bool {
    true
}

fn default_accent() -> String {
    "#7c5cff".into()
}

fn default_season() -> String {
    "quarterly".into()
}

/// Where releases come from.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// `owner/repo` on GitHub. Optional when `hosted`, and then unused.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub github: String,
    /// The releases live on the Warpzone server itself (`wz publish`), not on
    /// GitHub: clients trust the hash that server states.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hosted: bool,
    /// Offer prereleases when there is no full release yet.
    #[serde(default)]
    pub prerelease: bool,
    /// Platform → asset name pattern (`*` matches anything, e.g.
    /// `s25coop-*-linux-x86_64.tar.gz`). Platforms: `linux`, `appimage`
    /// (self-contained Linux build), `windows`, `deck`, `portmaster`,
    /// `android` (an APK; the Android launcher installs it, and
    /// `launch.exec.android` names its package), `macos` (one build for
    /// Apple Silicon and Intel, normally universal).
    pub assets: BTreeMap<String, String>,
    /// Name of the checksum file in the release (`SHA256SUMS`), if any.
    #[serde(default)]
    pub checksums: Option<String>,
    /// minisign public key; when set, the launcher requires `<asset>.minisig`.
    #[serde(default)]
    pub minisign_key: Option<String>,
    /// How the asset is installed: `extract` (tar.gz/zip, default) or `file`.
    #[serde(default = "default_unpack")]
    pub unpack: String,
}

fn default_unpack() -> String {
    "extract".into()
}

/// How the launcher starts the game. Paths are relative to the install
/// directory; `*` in a path segment matches one directory (release archives
/// often contain a versioned top-level folder).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    /// Platform → executable.
    #[serde(default)]
    pub exec: BTreeMap<String, String>,
    /// Extra arguments for a plain start.
    #[serde(default)]
    pub args: Vec<String>,
    /// Arguments to join a room; `{room}` is replaced (tier ≥ 1).
    #[serde(default)]
    pub join: Vec<String>,
    /// Arguments to open the game's host screen (tier ≥ 2).
    #[serde(default)]
    pub host: Vec<String>,
    /// Arguments that run the game's own first-start data import, if it has one.
    #[serde(default)]
    pub import: Vec<String>,
    /// Package names the game's Android app had before `exec.android`: the
    /// Android launcher tells a player who still has one (0.3.97).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub android_earlier: Vec<String>,
}

/// Most devices a descriptor may ask for in one room. A server allows at most
/// its own `limits.max_room_players` (64 unless its operator raises it): a
/// room is a star around the host, which sends to every guest itself.
pub const MAX_ROOM_PLAYERS: u32 = 256;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rooms {
    pub max_players: u32,
    /// Presets name a room (`"Alex's 2v2"`) instead of free text.
    #[serde(default)]
    pub presets: Vec<Preset>,
    /// Metadata keys the browser shows, in order.
    #[serde(default)]
    pub display: Vec<DisplayField>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub label: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DisplayField {
    pub key: String,
    pub label: Text,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Mods {
    pub categories: Vec<Category>,
    /// Largest archive accepted, in MiB.
    #[serde(default = "default_mod_mb")]
    pub max_size_mb: u32,
    /// Whether mods can contain code (scripts, DLLs). Shown as a warning.
    #[serde(default)]
    pub contains_code: bool,
    /// How the client stores a mod: `archive` (keep the file, default) or
    /// `extract` (unpack into the version directory).
    #[serde(default = "default_mod_install")]
    pub install: String,
    /// Tier-0 games: category → directory (relative to the game's data
    /// directory) the launcher links active mods into.
    #[serde(default)]
    pub mounts: BTreeMap<String, String>,
    /// The game reads `<home>/mods/<game>/active.lock.json` itself and loads
    /// the active set (any tier): mods count as usable now. Left out of
    /// the JSON when off, for clients that refuse unknown keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loads_active: bool,
}

fn default_mod_mb() -> u32 {
    50
}

fn default_mod_install() -> String {
    "archive".into()
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Category {
    pub id: String,
    pub label: Text,
    #[serde(default)]
    pub description: Option<Text>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LadderQueue {
    pub id: String,
    pub title: Text,
    /// Number of teams per match (2 for 1v1 and 2v2, N for free-for-all).
    pub teams: u32,
    /// Players per team.
    #[serde(default = "one")]
    pub team_size: u32,
}

fn one() -> u32 {
    1
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Leaderboard {
    pub id: String,
    pub title: Text,
    /// `time` (milliseconds, lower wins), `score` (higher wins) or `count`
    /// (a plain number, lower wins: moves, attempts).
    pub kind: String,
    /// Also keep per-season boards (all-time is always kept).
    #[serde(default)]
    pub seasonal: bool,
    /// A family: one board per key, `<id>.<key>` (key: 1–48 of
    /// `a-z 0-9 _ - .`), made on its first score — per level, per track.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub per_key: bool,
}

impl Leaderboard {
    /// `time` and `count`: the smaller value is the better one.
    pub fn lower_wins(&self) -> bool {
        self.kind != "score"
    }
}

/// Integration tier 0: the launcher runs the lobby, tunnels the game's own
/// traffic over Warpzone and starts the game on every machine.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tier0 {
    /// `udp` or `tcp`.
    pub transport: String,
    /// The port the game itself uses on every machine.
    pub game_port: u16,
    /// Settings the host picks in the launcher before Start.
    #[serde(default)]
    pub settings: Vec<Tier0Setting>,
    /// Files written before the game starts. Key = path relative to the game's
    /// data directory; value = template (`docs/descriptors.md#templates`).
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// Arguments for the staged start.
    #[serde(default)]
    pub args: Vec<String>,
    /// For games that restart themselves (a new process per mission): seconds
    /// the tunnel and room stay up after the launched process exits, renewed
    /// while the game port keeps sending. 0 = the session ends with the process.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub relaunch_linger: u32,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tier0Setting {
    pub key: String,
    pub label: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub default: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum DescriptorError {
    #[error("{0}")]
    Invalid(String),
}

impl GameDescriptor {
    /// Consistency checks beyond what serde enforces.
    pub fn validate(&self) -> Result<(), DescriptorError> {
        use crate::names::{valid_game_id, valid_slug};
        let bad = |m: String| Err(DescriptorError::Invalid(format!("{}: {m}", self.id)));
        if !valid_game_id(&self.id) {
            return bad("invalid id".into());
        }
        if self.tier > 3 {
            return bad("tier must be 0..=3".into());
        }
        if self.local_players.is_some_and(|n| n == 0 || n > 64) {
            return bad("local_players must be 1..=64".into());
        }
        if !matches!(self.season.as_str(), "monthly" | "quarterly" | "yearly") {
            return bad(format!("unknown season length {}", self.season));
        }
        if let Some(i) = &self.install {
            for p in i.assets.keys() {
                if !matches!(p.as_str(), "linux" | "appimage" | "windows" | "deck" | "portmaster" | "android" | "macos") {
                    return bad(format!("unknown platform {p}"));
                }
            }
            if !i.hosted && !i.github.contains('/') {
                return bad("install.github must be owner/repo (or install.hosted = true)".into());
            }
        }
        for p in self.launch.iter().flat_map(|l| &l.android_earlier) {
            let part = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !p.contains('.') || !p.split('.').all(part) || self.launch.as_ref().and_then(|l| l.exec.get("android")) == Some(p) {
                return bad(format!("launch.android_earlier: {p} is not an earlier package name"));
            }
        }
        if let Some(r) = &self.rooms {
            if r.max_players < 2 || r.max_players > MAX_ROOM_PLAYERS {
                return bad(format!("rooms.max_players must be 2..={MAX_ROOM_PLAYERS}"));
            }
            for p in &r.presets {
                if !valid_slug(&p.id) {
                    return bad(format!("bad preset id {}", p.id));
                }
            }
        }
        if let Some(m) = &self.mods {
            if m.categories.is_empty() {
                return bad("mods needs at least one category".into());
            }
            for c in &m.categories {
                if !valid_slug(&c.id) {
                    return bad(format!("bad category id {}", c.id));
                }
            }
            if !matches!(m.install.as_str(), "archive" | "extract") {
                return bad("mods.install must be archive or extract".into());
            }
        }
        for q in &self.ladder {
            if !valid_slug(&q.id) || q.teams < 2 || q.team_size < 1 || q.teams * q.team_size > 16 {
                return bad(format!("bad ladder queue {}", q.id));
            }
        }
        for b in &self.leaderboards {
            if !valid_slug(&b.id) || !matches!(b.kind.as_str(), "time" | "score" | "count") {
                return bad(format!("bad leaderboard {}", b.id));
            }
            if b.per_key
                && let Some(o) = self.leaderboards.iter().find(|o| o.id.len() > b.id.len() && o.id.starts_with(&b.id) && o.id.as_bytes()[b.id.len()] == b'.')
            {
                return bad(format!("leaderboard {} is inside the per_key family {}", o.id, b.id));
            }
        }
        if let Some(d) = self.leaderboards.iter().enumerate().find(|(i, b)| self.leaderboards[..*i].iter().any(|o| o.id == b.id)) {
            return bad(format!("leaderboard {} declared twice", d.1.id));
        }
        if let Some(t) = &self.tier0
            && !matches!(t.transport.as_str(), "udp" | "tcp")
        {
            return bad("tier0.transport must be udp or tcp".into());
        }
        if let Some(t) = &self.tier0
            && t.relaunch_linger > 3600
        {
            return bad("tier0.relaunch_linger is at most 3600 seconds".into());
        }
        if self.plays.as_deref().is_some_and(|p| p.trim().is_empty() || p.chars().count() > 120) {
            return bad("plays names a game in 1 to 120 characters".into());
        }
        for d in &self.data {
            if !valid_slug(&d.id) || d.files.is_empty() {
                return bad(format!("data {}: needs an id and file patterns", d.id));
            }
            for l in d.buy.iter().chain(d.free.iter()) {
                if !l.url.starts_with("https://") {
                    return bad(format!("data {}: links must be https", d.id));
                }
            }
            if let Some(l) = d.copy.iter().find(|l| {
                let p = l.trim_start_matches('!');
                p.trim_matches('/').is_empty() || p.split(['/', '\\']).any(|s| s == "..")
            }) {
                return bad(format!("data {}: copy line {l:?} names no path inside the folder", d.id));
            }
            if !d.fetch.is_empty() {
                return bad(format!("data {}: fetch is not allowed, the launcher never downloads the original", d.id));
            }
        }
        if let Some(f) = &self.features {
            f.validate().map_err(|e| DescriptorError::Invalid(format!("{}: {e}", self.id)))?;
        }
        if let Some(e) = self.texts().into_iter().find_map(|(field, t)| crate::text::check(&field, t)) {
            return bad(e);
        }
        if let Some(r) = &self.replays {
            if !valid_extension(&r.extension) {
                return bad(format!("replays.extension {:?} must be one word of lowercase letters and digits, without the dot", r.extension));
            }
        }
        self.validate_provenance().map_err(|e| DescriptorError::Invalid(format!("{}: {e}", self.id)))?;
        self.validate_achievements().map_err(|e| DescriptorError::Invalid(format!("{}: {e}", self.id)))
    }

    /// The ending this game's recordings are written with (without the dot):
    /// `[replays] extension`, else `wzreplay`.
    pub fn replay_extension(&self) -> &str {
        self.replays.as_ref().map_or(crate::replay::EXTENSION, |r| r.extension.as_str())
    }

    /// Every text that can come in several languages, with where it is.
    pub fn texts(&self) -> Vec<(String, &Text)> {
        let mut v: Vec<(String, &Text)> = vec![("tagline".into(), &self.tagline), ("description".into(), &self.description)];
        v.extend(self.requires.iter().map(|t| ("requires".into(), t)));
        for d in &self.data {
            v.push((format!("data {}: label", d.id), &d.label));
            v.extend(d.description.iter().map(|t| (format!("data {}: description", d.id), t)));
        }
        for f in self.rooms.iter().flat_map(|r| &r.display) {
            v.push((format!("rooms.display {}: label", f.key), &f.label));
        }
        for q in &self.ladder {
            v.push((format!("ladder {}: title", q.id), &q.title));
        }
        for b in &self.leaderboards {
            v.push((format!("leaderboard {}: title", b.id), &b.title));
        }
        for c in self.mods.iter().flat_map(|m| &m.categories) {
            v.push((format!("mods category {}: label", c.id), &c.label));
            v.extend(c.description.iter().map(|t| (format!("mods category {}: description", c.id), t)));
        }
        v
    }

    fn validate_provenance(&self) -> Result<(), String> {
        // Optional; one that is given is still checked.
        let Some(p) = self.provenance.as_ref() else { return Ok(()) };
        if !p.url.starts_with("https://") || !p.url.ends_with("/PROVENANCE.md") {
            return Err("provenance.url must be an https link to the repository's PROVENANCE.md".into());
        }
        let spdx = |l: &str| !l.is_empty() && l.len() <= 64 && l.chars().all(|c| c.is_ascii_alphanumeric() || " .-+()".contains(c));
        if !spdx(&p.licence) {
            return Err("provenance.licence must be an SPDX id".into());
        }
        for s in &p.sources {
            if !s.url.starts_with("https://") {
                return Err(format!("provenance.sources: {} is not an https link", s.url));
            }
            if !spdx(&s.licence) {
                return Err(format!("provenance.sources: the licence of {} must be an SPDX id", s.url));
            }
        }
        if p.method != "port" && !p.sources.is_empty() {
            return Err("provenance.sources is only for method = \"port\"".into());
        }
        match (p.method.as_str(), &p.upstream) {
            ("fork", Some(u)) if u.starts_with("https://") => Ok(()),
            ("fork", _) => Err("provenance: a fork needs an https upstream".into()),
            ("observation" | "port", Some(_)) => Err("provenance.upstream is only for method = \"fork\"".into()),
            ("observation", None) => Ok(()),
            ("port", None) if p.sources.is_empty() => Err("provenance: a port lists its sources (url and licence)".into()),
            ("port", None) => Ok(()),
            (m, _) => Err(format!("provenance.method must be observation, fork or port, not {m}")),
        }
    }

    fn validate_achievements(&self) -> Result<(), String> {
        if self.achievements.len() > MAX_ACHIEVEMENTS {
            return Err(format!("at most {MAX_ACHIEVEMENTS} achievements"));
        }
        let mut seen = std::collections::HashSet::new();
        for a in &self.achievements {
            if !crate::names::valid_slug(&a.id) {
                return Err(format!("bad achievement id {}", a.id));
            }
            if !seen.insert(a.id.as_str()) {
                return Err(format!("achievement {} is listed twice", a.id));
            }
            for (field, texts, max) in [("name", &a.name, 100), ("description", &a.description, 400)] {
                if !texts.contains_key("en") {
                    return Err(format!("achievement {}: {field} needs en", a.id));
                }
                for (lang, text) in texts {
                    if !crate::names::valid_language_tag(lang) {
                        return Err(format!("achievement {}: {lang} is not a language tag", a.id));
                    }
                    if text.trim().is_empty() || text.chars().count() > max {
                        return Err(format!("achievement {}: {field}.{lang} is 1 to {max} characters", a.id));
                    }
                }
            }
            if a.goal == Some(0) {
                return Err(format!("achievement {}: goal is at least 1", a.id));
            }
            if a.series.as_deref().is_some_and(|s| !crate::names::valid_slug(s)) {
                return Err(format!("achievement {}: series is an id like the achievement's", a.id));
            }
            if let Some(i) = &a.icon {
                let path = !i.is_empty() && i.len() <= 200 && !i.contains(':') && !i.contains("..") && !i.starts_with('/');
                if !path && !i.starts_with("https://") {
                    return Err(format!("achievement {}: icon is a relative path or an https URL", a.id));
                }
            }
        }
        Ok(())
    }

    /// The baseline checklist (`[features]`) as verdicts; empty without one.
    /// Touch input is expected when the game has an Android build.
    pub fn checklist(&self) -> Vec<crate::features::Line> {
        let android = self.install.as_ref().is_some_and(|i| i.assets.contains_key("android"));
        self.features.as_ref().map(|f| f.checklist(android)).unwrap_or_default()
    }

    /// Baseline features marked unsupported: one icon each on tiles and cards.
    pub fn unsupported_features(&self) -> Vec<&'static crate::features::Baseline> {
        self.checklist().into_iter().filter(|l| l.status == crate::features::Status::No).map(|l| l.feature).collect()
    }

    /// Features this game uses, for badges and `ServerInfo`-style listings.
    pub fn features(&self) -> Vec<&'static str> {
        let mut f = Vec::new();
        if self.rooms.is_some() {
            f.push("online");
        }
        if !self.ladder.is_empty() {
            f.push("ranked");
        }
        if !self.leaderboards.is_empty() {
            f.push("leaderboards");
        }
        if self.mods.is_some() {
            f.push("mods");
        }
        f
    }

    /// What the game can do today, for icons: (players online, mods usable,
    /// ranked usable). Online needs tier 2+ (or a launcher lobby), mods tier 3
    /// (or tier-0 mounts, or `[mods] loads_active`), ranked tier 2+. Declared-but-not-yet-supported
    /// features come back as `planned`.
    pub fn capabilities(&self) -> Capabilities {
        let online_now = self.tier >= 2 || self.tier0.is_some();
        let mods_now = self.tier >= 3
            || self.mods.as_ref().is_some_and(|m| m.loads_active || (self.tier0.is_some() && !m.mounts.is_empty()));
        Capabilities {
            local_players: self.local_players,
            online_players: self.rooms.as_ref().map(|r| r.max_players),
            online_now,
            mods: self.mods.is_some(),
            mods_now,
            ladder: !self.ladder.is_empty(),
            ladder_now: self.tier >= 2,
        }
    }

    pub fn preset_label(&self, id: &str) -> Option<&str> {
        self.rooms.as_ref()?.presets.iter().find(|p| p.id == id).map(|p| p.label.as_str())
    }
}

/// See [`GameDescriptor::capabilities`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capabilities {
    pub local_players: Option<u32>,
    pub online_players: Option<u32>,
    pub online_now: bool,
    pub mods: bool,
    pub mods_now: bool,
    pub ladder: bool,
    pub ladder_now: bool,
}

/// Glob match with `*` only (asset patterns, executable paths).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            match rest.strip_prefix(part) {
                Some(r) => rest = r,
                None => return false,
            }
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            match rest.find(part) {
                Some(p) => rest = &rest[p + part.len()..],
                None => return false,
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_game_files_knows_which_files_to_copy() {
        let mut d: DataRequirement = toml::from_str("id = \"jk2\"\nlabel = \"JK2\"\nfiles = [\"base/assets0.pk3\"]").unwrap();
        // Everything, minus store clutter.
        assert!(d.copies("base/assets1.pk3"));
        assert!(d.copies("jk2sp.exe"));
        assert!(!d.copies("_CommonRedist/vcredist/2010/vcredist_x86.exe"));
        assert!(!d.copies("unins000.exe"));
        assert!(!d.copies("base/qconsole.LOG"));
        // A list: only what it names, at any depth and in any case.
        d.copy = vec!["base/assets*.pk3".into(), "*.cfg".into(), "!base/jk2config.cfg".into()];
        assert!(d.copies("base/assets1.pk3"));
        assert!(d.copies("GameData/BASE/Assets2.PK3"), "found one folder higher, other case");
        assert!(d.copies("base/autoexec.cfg"));
        assert!(!d.copies("base/jk2config.cfg"), "the last matching line decides");
        assert!(!d.copies("jk2sp.exe"));
        assert!(!d.copies("base/mp/assetsmv.pk3"), "* stays within one name");
        assert!(d.copies("base/assets0.pk3"), "what identifies the data is always copied");
        // Folders, **, anchors; a list can bring clutter back.
        d.copy = vec!["/Data".into(), "Movies/**/*.bik".into(), "DirectX".into()];
        assert!(d.copies("data/a/b/c.bin"));
        assert!(!d.copies("x/data/c.bin"), "/ anchors");
        assert!(d.copies("Movies/intro.bik") && d.copies("movies/en/a/b.bik"));
        assert!(d.copies("DirectX/dxsetup.exe"));
        // Validation refuses lines that leave the folder.
        for bad in ["..", "!../x", "/", "!"] {
            let t = format!("[[data]]\nid = \"d\"\nlabel = \"D\"\nfiles = [\"x\"]\ncopy = [{bad:?}]");
            assert!(check(&valid(&t)).is_err(), "{bad}");
        }
        assert!(check(&valid("[[data]]\nid = \"d\"\nlabel = \"D\"\nfiles = [\"x\"]\ncopy = [\"base/*.pk3\"]")).is_ok());
    }

    #[test]
    fn globs() {
        assert!(glob_match("s25coop-*-linux-x86_64.tar.gz", "s25coop-0.1.19-linux-x86_64.tar.gz"));
        assert!(!glob_match("s25coop-*-linux-x86_64.tar.gz", "s25coop-0.1.19-windows-x64.zip"));
        assert!(glob_match("SHA256SUMS", "SHA256SUMS"));
        assert!(glob_match("*", "anything"));
    }

    /// A descriptor that passes validation, with `extra` after its top-level keys
    /// (`[provenance]` comes last, so `extra` cannot land inside it).
    fn valid(extra: &str) -> String {
        format!(
            "id = \"demo\"\nname = \"Demo\"\ntagline = \"A demo\"\n{extra}\n[provenance]\nmethod = \"observation\"\nurl = \"https://github.com/o/r/blob/main/PROVENANCE.md\"\nlicence = \"MIT OR Apache-2.0\"\n"
        )
    }

    fn check(src: &str) -> Result<(), String> {
        toml::from_str::<GameDescriptor>(src).map_err(|e| e.to_string())?.validate().map_err(|e| e.to_string())
    }

    #[test]
    fn earlier_android_packages_are_package_names() {
        let bare = "id = \"demo\"\nname = \"Demo\"\ntagline = \"A demo\"\n[launch]\nexec = { android = \"io.e.demo\" }\n";
        let with = |s: &str| check(&format!("{bare}android_earlier = [{s}]\n"));
        with("\"gg.e.demo_old\"").unwrap();
        assert!(with("\"io.e.demo\"").is_err(), "the current package is not an earlier one");
        assert!(with("\"demo\"").is_err());
        assert!(with("\"gg.e.1demo\"").is_err());
        assert!(with("\"gg.e..demo\"").is_err());
    }

    #[test]
    fn a_game_may_name_the_ending_of_its_recordings() {
        let bare: GameDescriptor = toml::from_str(&valid("")).unwrap();
        assert_eq!(bare.replay_extension(), "wzreplay");
        let own: GameDescriptor = toml::from_str(&valid("[replays]\nextension = \"wuselreplay\"")).unwrap();
        assert_eq!(own.replay_extension(), "wuselreplay");
        assert!(check(&valid("[replays]\nextension = \"wuselreplay\"")).is_ok());
        for bad in [".wuselreplay", "Wusel", "a", "wusel replay", "9lives", "wusel.replay"] {
            assert!(check(&valid(&format!("[replays]\nextension = {bad:?}"))).is_err(), "{bad}");
        }
    }

    #[test]
    fn provenance_is_optional_and_checked() {
        check(&valid("")).unwrap();
        let bare = "id = \"demo\"\nname = \"Demo\"\ntagline = \"A demo\"\n";
        check(bare).unwrap();
        // Clients still read a descriptor from a server that has none.
        assert!(toml::from_str::<GameDescriptor>(bare).unwrap().provenance.is_none());
        let with = |s: &str| check(&format!("{bare}[provenance]\n{s}\n"));
        let url = "url = \"https://e.org/PROVENANCE.md\"\nlicence = \"MIT\"";
        with(&format!("method = \"fork\"\nupstream = \"https://e.org/up\"\n{url}")).unwrap();
        assert!(with(&format!("method = \"fork\"\n{url}")).unwrap_err().contains("upstream"));
        assert!(with(&format!("method = \"observation\"\nupstream = \"https://e.org/up\"\n{url}")).is_err());
        assert!(with(&format!("method = \"decompilation\"\n{url}")).unwrap_err().contains("observation, fork or port"));
        // A port (0.3.98) lists the open projects it takes parts of, and only a port does.
        let src = "sources = [{ url = \"https://e.org/a\", licence = \"GPL-2.0-or-later\" }, { url = \"https://e.org/b\", licence = \"MIT\" }]";
        with(&format!("method = \"port\"\n{url}\n{src}")).unwrap();
        assert!(with(&format!("method = \"port\"\n{url}")).unwrap_err().contains("sources"));
        assert!(with(&format!("method = \"port\"\n{url}\nsources = []")).unwrap_err().contains("sources"));
        assert!(with(&format!("method = \"observation\"\n{url}\n{src}")).unwrap_err().contains("only for method = \"port\""));
        assert!(with(&format!("method = \"fork\"\nupstream = \"https://e.org/up\"\n{url}\n{src}")).is_err());
        assert!(with(&format!("method = \"port\"\nupstream = \"https://e.org/up\"\n{url}\n{src}")).is_err());
        assert!(with(&format!("method = \"port\"\n{url}\nsources = [{{ url = \"http://e.org/a\", licence = \"MIT\" }}]")).is_err());
        assert!(with(&format!("method = \"port\"\n{url}\nsources = [{{ url = \"https://e.org/a\", licence = \"no, licence\" }}]")).is_err());
        assert!(with(&format!("method = \"port\"\n{url}\nsources = [{{ url = \"https://e.org/a\" }}]")).is_err(), "licence is required");
        // Without sources nothing new is serialized, so older clients read it as before.
        let obs: GameDescriptor = toml::from_str(&format!("{bare}[provenance]\nmethod = \"observation\"\n{url}\n")).unwrap();
        assert!(!serde_json::to_string(&obs).unwrap().contains("sources"));
        assert!(with("method = \"observation\"\nurl = \"http://e.org/PROVENANCE.md\"\nlicence = \"MIT\"").is_err());
        assert!(with("method = \"observation\"\nurl = \"https://e.org/README.md\"\nlicence = \"MIT\"").is_err());
        assert!(with("method = \"observation\"\nurl = \"https://e.org/PROVENANCE.md\"\nlicence = \"not, a licence\"").is_err());
        assert!(with("method = \"observation\"\nlicence = \"MIT\"").is_err(), "url is required");
    }

    #[test]
    fn data_fetch_is_refused() {
        let plain = valid("[[data]]\nid = \"rom\"\nlabel = \"ROM\"\nfiles = [\"x.bin\"]");
        check(&plain).unwrap();
        let fetch = valid(
            "[[data]]\nid = \"rom\"\nlabel = \"ROM\"\nfiles = [\"x.bin\"]\nfetch = [{ label = \"x\", url = \"https://e.org/x\", file = \"x\", size = 1, sha256 = \"00\", license = \"free\" }]",
        );
        assert!(check(&fetch).unwrap_err().contains("never downloads the original"));
    }

    #[test]
    fn texts_come_in_languages() {
        let src = "id = \"demo\"\nname = \"Demo\"\ntagline = { en = \"A demo\", de = \"Eine Demo\" }\ndescription = \"\"\"Plain\nEnglish\"\"\"\n[[data]]\nid = \"files\"\nlabel = { en = \"Files\", zh-Hans = \"文件\" }\nfiles = [\"x\"]\n[[ladder]]\nid = \"duel\"\ntitle = { en = \"Duel\", fr = \"Duel\" }\nteams = 2\n";
        let d: GameDescriptor = toml::from_str(src).unwrap();
        d.validate().unwrap();
        assert_eq!((d.tagline.get("de"), d.tagline.get("ru"), &*d.description), ("Eine Demo", "A demo", "Plain\nEnglish"));
        assert_eq!((d.data[0].label.get("zh-Hans"), d.data[0].label.get("zh-Hant")), ("文件", "Files"));
        // English only stays a plain string for everybody.
        let json = serde_json::to_value(&d).unwrap();
        assert_eq!((&json["description"], &json["tagline"]["de"]), (&serde_json::json!("Plain\nEnglish"), &serde_json::json!("Eine Demo")));
        let no_en: GameDescriptor = toml::from_str(&src.replace("en = \"A demo\", ", "")).unwrap();
        assert!(no_en.validate().unwrap_err().to_string().contains("tagline needs en"));
        let bad_tag: GameDescriptor = toml::from_str(&src.replace("fr = ", "\"not a tag!\" = ")).unwrap();
        assert!(bad_tag.validate().unwrap_err().to_string().contains("is not a language tag"));
        assert!(toml::from_str::<GameDescriptor>(&src.replace("{ en = \"A demo\", de = \"Eine Demo\" }", "3")).is_err());
    }

    #[test]
    fn achievements_are_checked() {
        let a = |rest: &str| valid(&format!("[[achievements]]\nid = \"first\"\n{rest}"));
        let names = "name = { en = \"First\", de = \"Erster\", zh-Hans = \"第一\" }\ndescription = { en = \"Do it\" }";
        check(&a(names)).unwrap();
        let d: GameDescriptor = toml::from_str(&a(&format!("points = 10\nhidden = true\nicon = \"art/first.png\"\n{names}"))).unwrap();
        d.validate().unwrap();
        assert_eq!((d.achievements[0].points, d.achievements[0].hidden), (Some(10), true));
        assert_eq!(d.achievements[0].scope, AchievementScope::Player, "one player by default");
        for (text, scope) in [("player", AchievementScope::Player), ("group", AchievementScope::Group), ("game", AchievementScope::Game)] {
            let d: GameDescriptor = toml::from_str(&a(&format!("scope = \"{text}\"\n{names}"))).unwrap();
            d.validate().unwrap();
            assert_eq!(d.achievements[0].scope, scope);
            let json = serde_json::to_string(&d).unwrap();
            assert_eq!(json.contains("scope"), scope != AchievementScope::Player, "{json}");
        }
        assert!(check(&a(&format!("scope = \"team\"\n{names}"))).is_err());
        assert!(check(&a("name = { de = \"Erster\" }\ndescription = { en = \"x\" }")).unwrap_err().contains("needs en"));
        assert!(check(&a("name = { en = \"x\" }\ndescription = { de = \"y\" }")).unwrap_err().contains("needs en"));
        assert!(check(&a("name = { en = \" \" }\ndescription = { en = \"x\" }")).is_err());
        assert!(check(&a("name = { en = \"x\", english = \"y\" }\ndescription = { en = \"x\" }")).is_err());
        assert!(check(&a(&format!("icon = \"d2d-*/art/first.png\"\n{names}"))).is_ok(), "a glob like [launch] exec");
        assert!(check(&a(&format!("icon = \"../other/first.png\"\n{names}"))).is_err());
        assert!(check(&a(&format!("icon = \"http://e.org/first.png\"\n{names}"))).is_err());
        assert!(check(&a(&format!("colour = \"red\"\n{names}"))).is_err(), "typos are caught");
        let twice = valid(&format!("[[achievements]]\nid = \"a\"\n{names}\n[[achievements]]\nid = \"a\"\n{names}"));
        assert!(check(&twice).unwrap_err().contains("twice"));
        let bad_id = valid(&format!("[[achievements]]\nid = \"Not Valid\"\n{names}"));
        assert!(check(&bad_id).is_err());
    }

    /// New fields stay out of the JSON of a game that does not use them.
    #[test]
    fn new_fields_are_not_serialized_when_unused() {
        let d: GameDescriptor = toml::from_str("id = \"demo\"\nname = \"Demo\"\ntagline = \"A demo\"\n").unwrap();
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("provenance") && !json.contains("achievements"), "{json}");
    }

    #[test]
    fn parses_minimal_and_full() {
        let d: GameDescriptor = toml::from_str(
            r#"
            id = "demo"
            name = "Demo"
            tagline = "A demo"
            tier = 3
            [provenance]
            method = "observation"
            url = "https://e.org/PROVENANCE.md"
            licence = "MIT"
            [install]
            github = "o/r"
            assets = { linux = "demo-*-linux.tar.gz" }
            [rooms]
            max_players = 4
            presets = [{ id = "ffa", label = "Free for all" }]
            [mods]
            categories = [{ id = "level", label = "Levels" }]
            [[ladder]]
            id = "1v1"
            title = "1 vs 1"
            teams = 2
            [[leaderboards]]
            id = "any"
            title = "Any%"
            kind = "time"
            "#,
        )
        .unwrap();
        d.validate().unwrap();
        assert_eq!(d.features(), vec!["online", "ranked", "leaderboards", "mods"]);
        assert_eq!(d.preset_label("ffa"), Some("Free for all"));
    }

    #[test]
    fn leaderboard_families() {
        let lb = |extra: &str| valid(&format!("[[leaderboards]]\nid = \"moves\"\ntitle = \"Moves\"\nkind = \"count\"\nper_key = true\n{extra}"));
        let d: GameDescriptor = toml::from_str(&lb("")).unwrap();
        d.validate().unwrap();
        assert!(d.leaderboards[0].per_key && d.leaderboards[0].lower_wins());
        let inside: GameDescriptor = toml::from_str(&lb("[[leaderboards]]\nid = \"moves.w1\"\ntitle = \"W1\"\nkind = \"score\"\n")).unwrap();
        assert!(inside.validate().is_err(), "a board inside a family is ambiguous");
        let twice: GameDescriptor = toml::from_str(&lb("[[leaderboards]]\nid = \"moves\"\ntitle = \"M\"\nkind = \"score\"\n")).unwrap();
        assert!(twice.validate().is_err());
        let side: GameDescriptor = toml::from_str(&lb("[[leaderboards]]\nid = \"movesx\"\ntitle = \"M\"\nkind = \"score\"\n")).unwrap();
        side.validate().unwrap();
        assert!(crate::names::valid_board_key("w1.l3") && !crate::names::valid_board_key("") && !crate::names::valid_board_key(&"a".repeat(49)));
    }

    #[test]
    fn hosted_releases_need_no_repository() {
        let src = |install: &str| valid(&format!("[install]\n{install}\nassets = {{ linux = \"g-*.tar.gz\", android = \"g-*.apk\" }}\n"));
        let hosted: GameDescriptor = toml::from_str(&src("hosted = true")).unwrap();
        hosted.validate().unwrap();
        let i = hosted.install.as_ref().unwrap();
        assert!(i.hosted && i.github.is_empty());
        let json = serde_json::to_value(&hosted).unwrap();
        assert_eq!(json["install"]["hosted"], true);
        assert!(json["install"].get("github").is_none());
        assert!(serde_json::from_value::<GameDescriptor>(json).unwrap().install.unwrap().hosted);

        let plain: GameDescriptor = toml::from_str(&src("github = \"o/r\"")).unwrap();
        plain.validate().unwrap();
        assert!(serde_json::to_value(&plain).unwrap()["install"].get("hosted").is_none(), "older clients refuse keys they do not know");
        let neither: GameDescriptor = toml::from_str(&src("prerelease = true")).unwrap();
        assert!(neither.validate().is_err());
    }

    #[test]
    fn plays_is_optional_and_checked() {
        let d = |src: &str| -> GameDescriptor { toml::from_str(&format!("id = \"demo\"\nname = \"G\"\ntagline = \"t\"\n{src}")).unwrap() };
        let none = d("");
        none.validate().unwrap();
        assert!(serde_json::to_value(&none).unwrap().get("plays").is_none(), "older clients refuse keys they do not know");
        let some = d("plays = \"Some Game Gold Edition\"");
        some.validate().unwrap();
        assert_eq!(some.plays.as_deref(), Some("Some Game Gold Edition"));
        assert!(d("plays = \" \"").validate().is_err());
    }

    #[test]
    fn mods_now_for_tier3_mounts_or_loads_active() {
        let d = |src: &str| -> GameDescriptor { toml::from_str(&format!("id = \"g\"\nname = \"G\"\ntagline = \"t\"\n{src}")).unwrap() };
        let cats = "categories = [{ id = \"m\", label = \"M\" }]";
        let t0 = "tier = 0\n[tier0]\ntransport = \"udp\"\ngame_port = 1\n";
        assert!(!d(&format!("tier = 0\n[mods]\n{cats}\n")).capabilities().mods_now);
        assert!(d(&format!("tier = 3\n[mods]\n{cats}\n")).capabilities().mods_now);
        assert!(!d(&format!("{t0}[mods]\n{cats}\n")).capabilities().mods_now);
        assert!(d(&format!("{t0}[mods]\n{cats}\nmounts = {{ m = \"x\" }}\n")).capabilities().mods_now);
        let own = d(&format!("tier = 0\n[mods]\n{cats}\ninstall = \"extract\"\nloads_active = true\n"));
        assert!(own.capabilities().mods_now);
        assert!(serde_json::to_string(&own).unwrap().contains("loads_active"));
        assert!(!serde_json::to_string(&d(&format!("tier = 0\n[mods]\n{cats}\n"))).unwrap().contains("loads_active"));
    }

    #[test]
    fn relaunch_linger_is_optional_and_not_serialized_when_off() {
        let src = |extra: &str| valid(&format!("tier = 0\n[tier0]\ntransport = \"udp\"\ngame_port = 1234\n{extra}"));
        let off: GameDescriptor = toml::from_str(&src("")).unwrap();
        assert_eq!(off.tier0.as_ref().unwrap().relaunch_linger, 0);
        // Launchers before 0.1.2 reject unknown fields: leave it out unless set.
        assert!(!serde_json::to_string(&off).unwrap().contains("relaunch_linger"));
        let on: GameDescriptor = toml::from_str(&src("relaunch_linger = 120")).unwrap();
        on.validate().unwrap();
        assert_eq!(on.tier0.unwrap().relaunch_linger, 120);
        let long: GameDescriptor = toml::from_str(&src("relaunch_linger = 7200")).unwrap();
        assert!(long.validate().is_err());
    }

    /// Every descriptor the project ships parses, validates and is named by its id
    /// (the server skips one that does not, which drops the game from the site).
    /// There may be none: `games/` can be empty, and git does not keep it then.
    #[test]
    fn shipped_descriptors_are_valid() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../games");
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "toml") {
                continue;
            }
            let d: GameDescriptor = toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            d.validate().unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert_eq!(p.file_stem().unwrap(), d.id.as_str(), "{}", p.display());
        }
    }
}
