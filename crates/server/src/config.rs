//! `server.toml` — see `deploy/config/server.toml` for a commented example and
//! `docs/self-hosting.md` for every option.

use serde::Deserialize;
use std::path::PathBuf;
use warpzone_protocol::descriptor::Install;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Display name of the instance.
    #[serde(default = "default_name")]
    pub name: String,
    /// Public base URL, without trailing slash.
    pub public_url: String,
    /// HTTP listener (put a TLS reverse proxy in front of it).
    #[serde(default = "default_http")]
    pub http_listen: String,
    /// UDP listener for STUN, punching and relay. `[::]:3478` is dual-stack.
    #[serde(default = "default_udp")]
    pub udp_listen: String,
    /// Public UDP addresses clients should use (one per address family).
    /// Empty: derived from `public_url`'s host and the UDP port.
    #[serde(default)]
    pub udp_public: Vec<String>,
    /// Database, server key, mod archives and replays.
    pub data_dir: PathBuf,
    /// Directory of game descriptors (`<id>.toml`), re-read on change.
    pub games_dir: PathBuf,
    /// Staff keys (`moderators`, `reviewers`), re-read on change.
    pub staff_file: PathBuf,
    /// File with the Bearer token of `/api/v1/publish`, re-read on every
    /// request. Without it, publishing hosted releases is off.
    #[serde(default)]
    pub publish_token_file: Option<PathBuf>,
    /// Optional URL that gets a plain-text POST for every mod submission and
    /// report (a push-notification topic works).
    #[serde(default)]
    pub notify_url: Option<String>,
    /// Use `X-Forwarded-For` for the client address (only behind a proxy you
    /// control).
    #[serde(default)]
    pub trust_forwarded_for: bool,
    /// Releases of the launcher, for the website's download buttons and the
    /// launcher's own updates; `hosted = true` serves them from this server.
    #[serde(default)]
    pub launcher: Option<Install>,
    /// A second channel of the launcher (2026-12-21), `wz publish
    /// @launcher-beta`: builds with the beta key in their default server. A
    /// request through the access path (`beta_path`) gets these instead of
    /// `launcher`, so launchers built that way keep updating to such builds;
    /// nobody without the key sees them.
    #[serde(default)]
    pub launcher_beta: Option<Install>,
    /// The first `launcher` version without the beta key: older ones (built
    /// with it, from the private years) are downloaded only with the key.
    #[serde(default)]
    pub launcher_public_since: Option<String>,
    /// Where the website links for documentation and source.
    #[serde(default = "default_source")]
    pub source_url: String,
    /// Optional legal/contact page of your own, linked from every page footer
    /// instead of the built-in `/legal`.
    #[serde(default)]
    pub legal_url: Option<String>,
    /// Contact address shown on the built-in `/legal`, linked from every footer.
    #[serde(default)]
    pub legal_email: Option<String>,
    /// The public games (2026-12-21): without the beta key a request sees
    /// only these (`crate::access`), and the public start page lists them.
    /// Unset: every game is public.
    #[serde(default)]
    pub public_games: Option<Vec<String>>,
    /// File with the beta key that unlocks every other game (header
    /// `X-Warpzone-Beta-Key`, cookie `wz_beta`), re-read every minute.
    #[serde(default)]
    pub beta_key_file: Option<PathBuf>,
    /// The proxy also serves the beta under `<public_url><beta_path><key>/`
    /// (e.g. `"/k/"`) and says so with `X-Warpzone-View: private`: links in
    /// answers to such requests keep that path.
    #[serde(default)]
    pub beta_path: Option<String>,
    /// Publish tokens that may publish only their own game, for a game's own
    /// CI: game id → `sha256:<hex>` of the token (`wz publish-token`).
    #[serde(default)]
    pub game_publish_tokens: std::collections::BTreeMap<String, String>,
    /// Games that got a new id: old id → new id. Once the new id's
    /// descriptor is there, the players' data moves over (`db::rename_game`)
    /// and launchers move their local saves (`GET /api/v1/renames`).
    #[serde(default)]
    pub game_renames: std::collections::BTreeMap<String, String>,
    /// Where a hosted release's files may lie instead of on this server
    /// (0.3.94, `wz publish --files-at`): URL prefixes. Under
    /// `https://github.com/` only a release's download addresses.
    #[serde(default = "default_files_at")]
    pub release_files_at: Vec<String>,
    #[serde(default)]
    pub limits: LimitsConfig,
    /// Optional: the server's own faults (500s, failed background jobs,
    /// panics) as JSON POSTs.
    #[serde(default)]
    pub fault_reports: Option<FaultReports>,
    /// Player feedback (`POST /api/v1/feedback`): always stored; with `url`
    /// also passed on.
    #[serde(default)]
    pub feedback: FeedbackConfig,
    /// Game descriptors fetched from GitHub and merged with `games_dir`.
    #[serde(default)]
    pub catalog: Option<crate::catalog::CatalogConfig>,
    /// Settings, progress and savegame sync (`/api/v1/sync`).
    #[serde(default)]
    pub sync: SyncConfig,
    /// Working together with other Warpzone servers (docs/federation.md).
    #[serde(default)]
    pub federation: crate::federation::FederationConfig,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct SyncConfig {
    /// Savegames (blobs) of all games of one account, MB.
    pub blob_quota_mb: u64,
    /// One savegame, MB.
    pub blob_max_mb: u64,
    /// Sync writes (key/value batches, blob uploads and deletions) per
    /// account and minute.
    pub writes_per_minute: u32,
    /// Blob uploads per account and hour.
    pub blob_uploads_per_hour: u32,
}

impl Default for SyncConfig {
    fn default() -> Self {
        SyncConfig { blob_quota_mb: 64, blob_max_mb: 32, writes_per_minute: 60, blob_uploads_per_hour: 60 }
    }
}

/// The JSON field of a forwarded report (`[feedback]`, `[fault_reports]`)
/// that carries its project: the name the existing receivers expect.
pub const PROJECT_FIELD: &str = "lane";

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct FeedbackConfig {
    /// Gets a JSON POST per new report with the project ([`PROJECT_FIELD`]),
    /// `kind` (`bug` for crashes and problems, `feature` for ideas), `title`,
    /// `detail` and `source`: the same shape as `[fault_reports]`.
    pub url: Option<String>,
    /// The project of Warpzone's own reports.
    #[serde(alias = "lane")]
    pub project: String,
    /// Game id → project, for receivers that sort by project. Games without
    /// an entry use their id as the project.
    #[serde(alias = "lanes")]
    pub projects: std::collections::BTreeMap<String, String>,
    /// Reports one address may send per hour.
    pub per_ip_per_hour: u32,
    /// Reports passed on per hour for the whole server; the rest are kept.
    pub forward_per_hour: u32,
    /// Seconds a new report waits before it is passed on, so the files the
    /// game sends right after it are named (0.3.98).
    pub forward_after_s: u64,
}

impl Default for FeedbackConfig {
    fn default() -> Self {
        FeedbackConfig { url: None, project: default_project(), projects: Default::default(), per_ip_per_hour: 10, forward_per_hour: 30, forward_after_s: 90 }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct FaultReports {
    /// Gets a JSON POST per fault: the project ([`PROJECT_FIELD`]),
    /// `"kind": "bug"`, `title`, `detail` and `source`.
    pub url: String,
    /// The project passed on, for receivers that sort reports.
    #[serde(default = "default_project", alias = "lane")]
    pub project: String,
}

fn default_project() -> String {
    "warpzone".into()
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct LimitsConfig {
    pub max_room_players: u32,
    pub max_metadata_bytes: u32,
    pub rooms_per_account: u32,
    /// Total size of all stored mod archives, GiB.
    pub mod_store_gb: u64,
    /// Relay bandwidth per channel and direction, kbit/s.
    pub relay_kbps: u64,
    /// Relay bandwidth for the whole server, Mbit/s.
    pub relay_total_mbps: u64,
    pub registrations_per_ip_per_day: u32,
    pub logins_per_ip_per_minute: u32,
    pub code_guesses_per_ip_per_minute: u32,
    pub uploads_per_account_per_day: u32,
    pub reports_per_account_per_day: u32,
    /// Largest leaderboard replay, KiB.
    pub max_replay_kb: u64,
    /// Largest match replay (`.wzreplay`), KiB.
    pub max_match_replay_kb: u64,
    /// Match replays one account may keep on the server, MB.
    pub replay_quota_mb: u64,
    /// Match replay uploads per account and day.
    pub replays_per_account_per_day: u32,
    /// All match replays together, GiB.
    pub replay_store_gb: u64,
    /// Friends of one account.
    pub max_friends: u32,
    /// Friend requests one account may send per hour.
    pub friend_requests_per_hour: u32,
    /// Files of older hosted releases kept per game for their rules number
    /// (the newest release of each), MB; the oldest go first. The newest
    /// release and pinned ones do not count against it.
    pub kept_releases_mb_per_game: u64,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        LimitsConfig {
            max_room_players: 64,
            max_metadata_bytes: 1024,
            rooms_per_account: 3,
            mod_store_gb: 10,
            relay_kbps: 2000,
            relay_total_mbps: 100,
            registrations_per_ip_per_day: 5,
            logins_per_ip_per_minute: 30,
            code_guesses_per_ip_per_minute: 10,
            uploads_per_account_per_day: 10,
            reports_per_account_per_day: 20,
            max_replay_kb: 512,
            max_match_replay_kb: 20_480,
            replay_quota_mb: 512,
            replays_per_account_per_day: 50,
            replay_store_gb: 10,
            max_friends: 200,
            friend_requests_per_hour: 20,
            kept_releases_mb_per_game: 2048,
        }
    }
}

fn default_name() -> String {
    "Warpzone".into()
}

fn default_http() -> String {
    "127.0.0.1:2998".into()
}

fn default_udp() -> String {
    "[::]:3478".into()
}

fn default_files_at() -> Vec<String> {
    vec!["https://github.com/".into()]
}

fn default_source() -> String {
    "https://github.com/warpzone-gg/warpzone".into()
}

impl Config {
    pub fn load(path: &std::path::Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut c: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        c.public_url = c.public_url.trim_end_matches('/').to_string();
        // Relative paths are relative to the config file.
        let base = path.parent().unwrap_or(std::path::Path::new("."));
        for p in [&mut c.data_dir, &mut c.games_dir, &mut c.staff_file].into_iter().chain(c.publish_token_file.as_mut()).chain(c.beta_key_file.as_mut()) {
            if p.is_relative() {
                *p = base.join(&*p);
            }
        }
        Ok(c)
    }
}

/// `staff.toml`: who may moderate. Keys are device public keys (hex).
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Staff {
    /// Approve/reject mods, close reports, rename accounts.
    #[serde(default)]
    pub moderators: Vec<String>,
    /// Read the queue and add notes (e.g. an automated pre-review).
    #[serde(default)]
    pub reviewers: Vec<String>,
    /// Substrings no username may contain (case-insensitive). Kept in this
    /// private file rather than in the source tree.
    #[serde(default)]
    pub blocked_words: Vec<String>,
}

#[cfg(test)]
mod tests {
    /// The feedback keys' older names still work.
    #[test]
    fn feedback_keys_keep_their_older_names() {
        let f = super::PROJECT_FIELD;
        let new: super::FeedbackConfig = toml::from_str("project = \"p\"\nprojects = { demo = \"d\" }").unwrap();
        let old: super::FeedbackConfig = toml::from_str(&format!("{f} = \"p\"\n{f}s = {{ demo = \"d\" }}")).unwrap();
        assert_eq!((new.project.as_str(), new.projects["demo"].as_str()), ("p", "d"));
        assert_eq!((old.project.as_str(), old.projects["demo"].as_str()), ("p", "d"));
        let r: super::FaultReports = toml::from_str(&format!("url = \"u\"\n{f} = \"x\"")).unwrap();
        assert_eq!(r.project, "x");
    }

    /// warpzone.gg's own config (deploy/private/, not in every checkout)
    /// parses, and its public games are only ones made public (2026-12-21).
    #[test]
    fn the_live_config_parses() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/private/server.toml");
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let text = text.replace("@PUBLIC_URL@", "https://warpzone.gg");
        let c: super::Config = toml::from_str(&text).unwrap();
        let public = c.public_games.unwrap();
        const MADE_PUBLIC: &[&str] = &[
            "wusel-engine",
            "s25coop",
            "opents-coop",
            "diablo-splitscreen",
            "diablo2-couch",
            "gtetrinet-ng",
            "vera20k",
            "jedi-outcast",
            "horizon",
            "command-conquer-generals",
            "quake-iii-arena",
            "transport-tycoon-deluxe",
        ];
        assert!(!public.is_empty() && public.iter().all(|g| MADE_PUBLIC.contains(&g.as_str())), "{public:?}");
        assert!(c.game_publish_tokens.keys().all(|g| public.contains(g)));
        assert!(c.game_publish_tokens.values().all(|h| h.starts_with("sha256:") && h.len() == 71));
    }
}
