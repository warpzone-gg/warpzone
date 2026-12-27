//! Releases kept on this server, for games whose descriptor says
//! `[install] hosted = true` (and the launcher, with `hosted` in `[launcher]`):
//! a private LAN instance needs no GitHub at all.
//!
//! ```text
//! data_dir/releases/<game>/<version>/release.json   what is known about it
//! data_dir/releases/<game>/<version>/<asset>        the files of the newest only
//! data_dir/releases/@launcher/...                   the launcher's own
//! data_dir/releases/.tmp/                           uploads in progress
//! ```
//!
//! Only the newest release keeps its files (2026-11-24, the request: "immer
//! nur die neueste Version vom Launcher und allen Spielen verfügbar …, damit
//! nicht so viel Platz verbraucht wird. Das Change Log muss aber weiterhin
//! mindestens die letzten 10 Releases abdecken"): [`prune`] deletes the
//! assets of every older one and keeps its `release.json`, so its notes stay
//! in the changelog. Kept as well: every pinned release (`wz release pin`), and
//! the newest release of each rules number (`wz publish --rules`) within
//! `limits.kept_releases_mb_per_game`, so a room, a replay or a season of an
//! older build with other rules can still fetch it, and per platform the newest
//! release that has a build for it. A finalised release still cannot change,
//! except that a platform it has no file for may get one later (`wz publish
//! --add`, 0.3.89). Publishing takes a Bearer token
//! (`publish_token_file`) and no account: it is for build scripts, not players.
//! Uploads stream to disk. The server may be a small machine, and nothing here
//! holds a whole asset in memory or assumes 64-bit `usize`.
//!
//! A file may also lie elsewhere (0.3.94, the request: "When releases are on
//! github, warpzone shouldn't host them itself"): `wz publish --files-at`
//! states its name, size and hash and the address of a GitHub release
//! (`release_files_at`), and the server keeps only that. Players download it
//! from there, old launchers by a redirect, and the hash is checked as
//! always. Such files take no space, so [`prune`] keeps them; a file gone
//! from there ([`check_elsewhere`], daily) is dropped like a pruned one.
//! `wz release files-at` moves the files of a published release there.

use crate::auth::client_ip;
use crate::error::{ApiError, ApiResult};
use crate::releases::{LAUNCHER, LAUNCHER_BETA};
use crate::state::{AppState, State as Srv};
use axum::Json;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use warpzone_protocol::api::{
    AssetInfo, ChangelogEntry, ExternalAsset, FilesAtRequest, FilesAtResult, FinaliseRequest, PinRequest, PublishResult, PublishedAsset, ReleaseEntry, ReleaseInfo,
};
use warpzone_protocol::descriptor::{Install, glob_match};
use warpzone_protocol::mods::parse_version;
use warpzone_protocol::names::valid_game_id;

/// Largest asset.
pub const MAX_ASSET: u64 = 1024 * 1024 * 1024;
const MAX_DESCRIPTOR: usize = 256 * 1024;
const MAX_ART: usize = 4 * 1024 * 1024;
const MAX_NOTES: usize = 20_000;
/// Releases in a changelog, as for a game on GitHub.
const HISTORY: usize = 10;
/// A token shorter than this is a mistake, not a secret.
const MIN_TOKEN: usize = 16;
/// Wrong tokens one address may try per minute.
const BAD_TOKENS_PER_MINUTE: u32 = 10;
/// Header carrying the uploader's own hash of an asset.
pub const HEADER_SHA256: &str = "x-warpzone-sha256";
const META: &str = "release.json";

/// `release.json`.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
struct Stored {
    #[serde(default)]
    name: String,
    #[serde(default)]
    notes: String,
    /// The notes in several languages (0.3.88), `en` among them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    notes_i18n: BTreeMap<String, String>,
    #[serde(default)]
    prerelease: bool,
    /// RFC 3339, set when finalised.
    #[serde(default)]
    published: String,
    /// Live, and from here on unchangeable.
    #[serde(default)]
    finalised: bool,
    #[serde(default)]
    assets: BTreeMap<String, StoredAsset>,
    /// Its files are gone ([`prune`]): only the notes are left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pruned: bool,
    /// The rules numbers it was published with (one string before 0.3.86).
    #[serde(default, with = "warpzone_protocol::api::rules_list", skip_serializing_if = "Vec::is_empty")]
    rules: Vec<String>,
    /// Kept whatever is published after it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pinned: bool,
}

impl Stored {
    /// Bytes on this server.
    fn bytes(&self) -> u64 {
        self.assets.values().filter(|a| a.url.is_none()).map(|a| a.size).sum()
    }

    fn elsewhere(&self) -> u32 {
        self.assets.values().filter(|a| a.url.is_some()).count() as u32
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct StoredAsset {
    size: u64,
    sha256: String,
    /// Where it lies instead of here (0.3.94).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

fn root(data_dir: &FsPath) -> PathBuf {
    data_dir.join("releases")
}

fn release_dir(data_dir: &FsPath, key: &str, version: &str) -> PathBuf {
    root(data_dir).join(key).join(version)
}

/// The cache key and directory name of `game` in a URL. Nothing else reaches a path.
fn key_of(game: &str) -> Result<String, ApiError> {
    if game == "launcher" || game == LAUNCHER {
        return Ok(LAUNCHER.to_string());
    }
    if game == "launcher-beta" || game == LAUNCHER_BETA {
        return Ok(LAUNCHER_BETA.to_string());
    }
    if valid_game_id(game) { Ok(game.to_string()) } else { Err(ApiError::bad("not a game id")) }
}

/// One path component holding a version: `1.2.3`, `1.2.3-preview.4`.
fn valid_version(v: &str) -> bool {
    v.len() <= 64
        && !v.starts_with(['.', '-', '+'])
        && !v.contains("..")
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
        && parse_version(v).is_ok()
}

/// One path component holding a file name.
fn valid_asset(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains("..")
        && name != META
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
}

fn read_stored(dir: &FsPath) -> Option<Stored> {
    serde_json::from_slice(&std::fs::read(dir.join(META)).ok()?).ok()
}

/// Atomic and flushed: this is the record of what a release holds.
fn write_stored(dir: &FsPath, s: &Stored) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = dir.join(format!("{META}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(s).expect("serialisable"))?;
    f.sync_all()?;
    std::fs::rename(&tmp, dir.join(META))
}

/// `2026-11-01T12:30:05Z`.
fn rfc3339(t: i64) -> String {
    let (date, secs) = (crate::web::unix_date(t), t.rem_euclid(86_400));
    format!("{date}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

fn release_info(public_url: &str, key: &str, version: &str, install: &Install, s: &Stored) -> ReleaseInfo {
    let segment = key.trim_start_matches('@');
    let url = |name: &str| format!("{public_url}{}/releases/{segment}/{version}/{name}", warpzone_protocol::API_PREFIX);
    let mut assets = BTreeMap::new();
    for (platform, pattern) in &install.assets {
        if let Some((name, a)) = s.assets.iter().find(|(n, _)| glob_match(pattern, n)) {
            let url = a.url.clone().unwrap_or_else(|| url(name));
            assets.insert(platform.clone(), AssetInfo { name: name.clone(), url, size: a.size, sha256: Some(a.sha256.clone()) });
        }
    }
    ReleaseInfo {
        notes_i18n: s.notes_i18n.clone(),
        version: version.to_string(),
        name: if s.name.is_empty() { version.to_string() } else { s.name.clone() },
        published: s.published.clone(),
        prerelease: s.prerelease,
        page: String::new(),
        assets,
        checksums: None,
        notes: s.notes.clone(),
        hosted: true,
        rules: s.rules.clone(),
    }
}

/// Every finalised release of `key`, newest first, with what is kept of it.
pub fn list(data_dir: &FsPath, key: &str) -> Vec<ReleaseEntry> {
    versions(data_dir, key)
        .into_iter()
        .map(|(_, v, s)| ReleaseEntry {
            version: v,
            published: s.published.clone(),
            prerelease: s.prerelease,
            rules: s.rules.clone(),
            pinned: s.pinned,
            kept: !s.pruned,
            bytes: if s.pruned { 0 } else { s.bytes() },
            elsewhere: s.elsewhere(),
        })
        .collect()
}

/// Every finalised version under `key`, newest first.
fn versions(data_dir: &FsPath, key: &str) -> Vec<(semver::Version, String, Stored)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root(data_dir).join(key)).into_iter().flatten().flatten() {
        let Some(v) = e.file_name().to_str().map(str::to_string) else { continue };
        let Ok(parsed) = parse_version(&v) else { continue };
        if let Some(s) = read_stored(&e.path()).filter(|s| s.finalised) {
            out.push((parsed, v, s));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

/// The newest release and the changelog, as `releases::fetch` gives them from
/// GitHub. Prereleases count when the descriptor allows them.
pub fn load(data_dir: &FsPath, public_url: &str, key: &str, install: &Install) -> (Option<ReleaseInfo>, Vec<ChangelogEntry>) {
    let list: Vec<_> = versions(data_dir, key).into_iter().filter(|(_, _, s)| install.prerelease || !s.prerelease).collect();
    let latest = list.first().map(|(_, v, s)| release_info(public_url, key, v, install, s));
    let history = list
        .iter()
        .take(HISTORY)
        .map(|(_, v, s)| ChangelogEntry {
            notes_i18n: s.notes_i18n.clone(),
            version: v.clone(),
            name: if s.name.is_empty() { v.clone() } else { s.name.clone() },
            published: s.published.clone(),
            prerelease: s.prerelease,
            page: String::new(),
            notes: s.notes.clone(),
        })
        .collect();
    (latest, history)
}

/// The versions of `list` (newest first) whose files stay: the newest, the
/// one [`load`] serves (the newest stable when prereleases do not count), the
/// pinned ones, and the newest release of every other rules number in any
/// release's list as long as those together fit in `budget` bytes (newer
/// ones first).
fn kept(list: &[(semver::Version, String, Stored)], install: &Install, budget: u64) -> std::collections::HashSet<String> {
    let mut keep = std::collections::HashSet::new();
    keep.extend(list.first().map(|(_, v, _)| v.clone()));
    keep.extend(list.iter().find(|(_, _, s)| install.prerelease || !s.prerelease).map(|(_, v, _)| v.clone()));
    keep.extend(list.iter().filter(|(_, _, s)| s.pinned && !s.pruned).map(|(_, v, _)| v.clone()));
    // Files elsewhere take no space here: every such release stays installable.
    keep.extend(list.iter().filter(|(_, _, s)| !s.pruned && !s.assets.is_empty() && s.bytes() == 0).map(|(_, v, _)| v.clone()));
    // A platform the newest has no build for is offered the newest that has one (0.3.89).
    for pattern in install.assets.values() {
        let has = |s: &Stored| !s.pruned && s.assets.keys().any(|n| glob_match(pattern, n));
        keep.extend(list.iter().find(|(_, _, s)| (install.prerelease || !s.prerelease) && has(s)).map(|(_, v, _)| v.clone()));
    }
    let mut rules_done: std::collections::HashSet<&str> =
        list.iter().filter(|(_, v, _)| keep.contains(v)).flat_map(|(_, _, s)| s.rules.iter().map(String::as_str)).collect();
    let mut used = 0u64;
    for (_, v, s) in list {
        if s.pruned || s.rules.iter().all(|r| rules_done.contains(r.as_str())) {
            continue;
        }
        rules_done.extend(s.rules.iter().map(String::as_str));
        used = used.saturating_add(s.bytes());
        if used > budget {
            break;
        }
        keep.insert(v.clone());
    }
    keep
}

/// Delete the files of every finalised release of `key` that is not [`kept`];
/// their `release.json` stays, notes and all, for the changelog.
/// Unfinished uploads are left alone. Returns the bytes freed.
pub fn prune(data_dir: &FsPath, key: &str, install: &Install, budget: u64) -> u64 {
    let list = versions(data_dir, key);
    let keep = kept(&list, install, budget);
    let mut freed = 0;
    for (_, v, s) in &list {
        if s.pruned || keep.contains(v) {
            continue;
        }
        let dir = release_dir(data_dir, key, v);
        let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut s) = read_stored(&dir).filter(|s| s.finalised && !s.pruned) else { continue };
        // Files elsewhere stay listed; the release is pruned when none is left.
        let (elsewhere, assets): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut s.assets).into_iter().partition(|(_, a)| a.url.is_some());
        s.pruned = elsewhere.is_empty();
        s.assets = elsewhere;
        // The record first: a download that finds no entry is a plain 404.
        if let Err(e) = write_stored(&dir, &s) {
            log::error!("{}: {e}", dir.display());
            continue;
        }
        for name in assets.keys() {
            let path = dir.join(name);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            match std::fs::remove_file(&path) {
                Ok(()) => freed += size,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log::error!("{}: {e}", path.display()),
            }
        }
        log::info!("pruned {key} {v}: only its notes are kept");
    }
    freed
}

/// The hosted `Install` behind `key`, if it has one.
fn install_of(state: &Srv, key: &str) -> Option<Install> {
    let i = match key {
        LAUNCHER => state.cfg.launcher.clone(),
        LAUNCHER_BETA => state.cfg.launcher_beta.clone(),
        _ => state.game(key).ok()?.install,
    };
    i.filter(|i| i.hosted)
}

fn hosted_install(state: &Srv, key: &str) -> Result<Install, ApiError> {
    install_of(state, key).ok_or_else(|| {
        if key == LAUNCHER || key == LAUNCHER_BETA {
            ApiError::conflict(format!("[{}] of this server is not hosted", key.trim_start_matches('@').replace('-', "_")))
        } else if state.game(key).is_err() {
            ApiError::not_found(format!("no game {key}: publish its descriptor first"))
        } else {
            ApiError::conflict(format!("{key} is not a hosted game: its descriptor needs [install] hosted = true"))
        }
    })
}

/// Put what `data_dir` holds for `key` into the caches the API serves.
fn refresh(state: &Srv, key: &str) {
    let Some(install) = install_of(state, key) else { return };
    prune(&state.cfg.data_dir, key, &install, state.cfg.limits.kept_releases_mb_per_game.saturating_mul(1024 * 1024));
    let (latest, history) = load(&state.cfg.data_dir, &state.cfg.public_url, key, &install);
    let mut cache = state.releases.write().unwrap();
    match latest {
        Some(info) => cache.insert(key.to_string(), info),
        None => cache.remove(key),
    };
    state.changelogs.write().unwrap().insert(key.to_string(), history);
}

/// At start: drop uploads a previous run left unfinished.
pub fn init(state: &Srv) {
    let tmp = root(&state.cfg.data_dir).join(".tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    if (state.cfg.publish_token_file.is_some() || !state.cfg.game_publish_tokens.is_empty())
        && let Err(e) = std::fs::create_dir_all(&tmp)
    {
        log::error!("{}: {e}", tmp.display());
    }
}

/// The newest release of `key` that has a build for `platform` (the Deck
/// takes Linux's), for a launcher on a platform the newest release has no
/// file for (`GET /games/{game}/release?platform=`, 0.3.89).
pub fn latest_for(state: &Srv, key: &str, platform: &str) -> Option<ReleaseInfo> {
    let install = install_of(state, key)?;
    versions(&state.cfg.data_dir, key)
        .into_iter()
        .filter(|(_, _, s)| (install.prerelease || !s.prerelease) && !s.pruned)
        .map(|(_, v, s)| release_info(&state.cfg.public_url, key, &v, &install, &s))
        .find(|r| has_platform(r, platform))
}

/// Whether `r` has a file for `platform`, as a launcher picks it.
pub fn has_platform(r: &ReleaseInfo, platform: &str) -> bool {
    r.assets.contains_key(platform) || (platform == "deck" && r.assets.contains_key("linux"))
}

/// `GET /games/{game}/releases/{version}`: an exact version, whatever is
/// newest and whatever the descriptor says of prereleases.
pub fn release_of(state: &Srv, key: &str, version: &str) -> Result<ReleaseInfo, ApiError> {
    let missing = || ApiError::not_found(format!("no hosted release {version}"));
    let install = install_of(state, key).ok_or_else(missing)?;
    if !valid_version(version) {
        return Err(missing());
    }
    let s = read_stored(&release_dir(&state.cfg.data_dir, key, version)).filter(|s| s.finalised).ok_or_else(missing)?;
    Ok(release_info(&state.cfg.public_url, key, version, &install, &s))
}

// ---------------------------------------------------------------- authorisation

/// Equal or not, in the same time wherever they differ: both are hashed first,
/// so neither the position of a difference nor the length leaks.
fn same_token(a: &[u8], b: &[u8]) -> bool {
    let (x, y) = (Sha256::digest(a), Sha256::digest(b));
    std::hint::black_box(x.iter().zip(y.iter()).fold(0u8, |acc, (p, q)| acc | (p ^ q))) == 0
}

/// The main token (`publish_token_file`) publishes everything and lifts the
/// request into the beta; a game's own token (`game_publish_tokens`,
/// 2026-12-21: for a public game's CI) publishes only `game`.
pub(crate) async fn authorise(state: &AppState, headers: &HeaderMap, peer: SocketAddr, game: &str) -> Result<(), ApiError> {
    let off = || ApiError::not_found("publishing is off on this server");
    let main = match &state.cfg.publish_token_file {
        Some(file) => match tokio::fs::read_to_string(file).await {
            Ok(t) if t.trim().len() >= MIN_TOKEN => Some(t.trim().to_string()),
            Ok(_) => {
                log::warn!("{}: shorter than {MIN_TOKEN} characters; publishing with it is off", file.display());
                None
            }
            Err(e) => {
                log::warn!("{}: {e}; publishing with it is off", file.display());
                None
            }
        },
        None => None,
    };
    if main.is_none() && state.cfg.game_publish_tokens.is_empty() {
        return Err(off());
    }
    let limit = format!("publish:{}", client_ip(state, headers, peer));
    state.limiter.peek(&limit, BAD_TOKENS_PER_MINUTE, Duration::from_secs(60))?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if main.as_ref().is_some_and(|t| same_token(given.as_bytes(), t.as_bytes())) {
        crate::access::grant();
        return Ok(());
    }
    if given.len() >= MIN_TOKEN
        && let Some(hash) = state.cfg.game_publish_tokens.get(game)
        && same_token(token_hash(given).as_bytes(), hash.trim().to_ascii_lowercase().as_bytes())
    {
        return Ok(());
    }
    state.limiter.record(&limit);
    Err(ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized", "wrong publish token"))
}

/// How `game_publish_tokens` holds a token: `sha256:<hex>`.
pub fn token_hash(token: &str) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(token.trim().as_bytes())))
}

// ---------------------------------------------------------------- publishing

/// Every change to `release.json` goes through this, so an upload ending
/// during `finalise` cannot get lost or slip into a finished release.
fn stored_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}

/// `PUT /publish/{game}/{version}/{asset}`: streams to disk, hashing on the way,
/// and replaces an earlier upload of the same name until the release is finalised.
pub async fn put_asset(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version, asset)): Path<(String, String, String)>,
    Query(q): Query<AddQuery>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<PublishedAsset> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad(format!("{version:?} is not a version: it must be semver, like 1.2.3 or 1.2.3-preview.4")));
    }
    if !valid_asset(&asset) {
        return Err(ApiError::bad(format!("{asset:?} is not an asset name")));
    }
    let install = hosted_install(&state, &key)?;
    let add = q.add.as_deref().is_some_and(|v| v != "0" && v != "false");
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    match read_stored(&dir) {
        Some(s) if add => may_add(&key, &version, &install, &s, &asset)?,
        Some(s) if s.finalised => return Err(finished(&key, &version)),
        _ if add => return Err(ApiError::not_found(format!("{key} {version} is not published: publish it first, --add only adds to a published version"))),
        _ => {}
    }
    let too_large = || ApiError::too_large(format!("an asset is limited to {} MiB", MAX_ASSET / (1024 * 1024)));
    let declared: Option<u64> = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    if declared.is_some_and(|n| n > MAX_ASSET) {
        return Err(too_large());
    }
    let tmp_dir = root(&state.cfg.data_dir).join(".tmp");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let tmp = tmp_dir.join(hex::encode(rand::random::<[u8; 8]>()));
    let stored = async {
        let (sha256, size) = crate::sync::receive(body, &tmp, MAX_ASSET).await.map_err(|e| e.unwrap_or_else(too_large))?;
        if let Some(want) = headers.get(HEADER_SHA256).and_then(|v| v.to_str().ok())
            && !want.eq_ignore_ascii_case(&sha256)
        {
            return Err(ApiError::bad(format!("{asset} arrived damaged: its hash is not the one sent along")));
        }
        // On the disk before anything says it is, whatever happens to the power.
        tokio::fs::File::open(&tmp).await?.sync_all().await?;
        let (from, dir, name, entry, k) = (tmp.clone(), dir.clone(), asset.clone(), StoredAsset { size, sha256, url: None }, key.clone());
        let (version, install) = (version.clone(), install.clone());
        let answer = PublishedAsset { name: name.clone(), size: entry.size, sha256: entry.sha256.clone() };
        tokio::task::spawn_blocking(move || -> Result<(), ApiError> {
            let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
            std::fs::create_dir_all(&dir)?;
            let mut s = read_stored(&dir).unwrap_or_default();
            if add {
                // Checked again: another upload may have come first.
                may_add(&k, &version, &install, &s, &name)?;
            } else if s.finalised {
                return Err(finished(&k, &version));
            }
            std::fs::rename(&from, dir.join(&name))?;
            s.assets.insert(name.clone(), entry);
            write_stored(&dir, &s)?;
            if add {
                log::info!("added {name} to {k} {version}");
            }
            Ok(())
        })
        .await
        .map_err(ApiError::internal)??;
        if add {
            refresh(&state, &key);
        }
        Ok(answer)
    }
    .await;
    let _ = tokio::fs::remove_file(&tmp).await;
    stored.map(Json)
}

#[derive(Deserialize, Default)]
pub struct AddQuery {
    add: Option<String>,
}

/// Whether `asset` may join the published release `s` (`?add=1`,
/// `wz publish --add`, 0.3.89): a platform's build that comes later than the
/// others (a macOS build made elsewhere). Only for a platform of the
/// descriptor that has no file yet (and then its `.minisig`), so every file
/// that is there stays the one players and replays already have; notes, rules
/// and name stay too.
fn may_add(key: &str, version: &str, install: &Install, s: &Stored, asset: &str) -> Result<(), ApiError> {
    if !s.finalised {
        return Err(ApiError::conflict(format!("{key} {version} is not published yet: upload its files without --add and finalise it")));
    }
    if s.pruned {
        return Err(ApiError::conflict(format!("{key} {version} has no files any more; only its notes are kept. Publish a new version")));
    }
    if s.assets.contains_key(asset) {
        return Err(ApiError::conflict(format!("{asset} is already part of {key} {version} and stays as it is")));
    }
    // The signature of a file it holds (`minisign_key`), sent after the file.
    if let Some(signed) = asset.strip_suffix(".minisig")
        && s.assets.contains_key(signed)
    {
        return Ok(());
    }
    let platforms: Vec<&str> = install.assets.iter().filter(|(_, pattern)| glob_match(pattern, asset)).map(|(p, _)| p.as_str()).collect();
    if platforms.is_empty() {
        return Err(ApiError::bad(format!("{asset} matches no platform of the descriptor; only a platform's file can be added")));
    }
    for p in &platforms {
        if let Some(name) = s.assets.keys().find(|n| glob_match(&install.assets[*p], n)) {
            return Err(finished_platform(key, version, p, name));
        }
    }
    Ok(())
}

fn finished_platform(key: &str, version: &str, platform: &str, name: &str) -> ApiError {
    ApiError::conflict(format!("{key} {version} has a {platform} build already ({name}) and it stays as it is: replays need the exact build"))
}

fn finished(key: &str, version: &str) -> ApiError {
    ApiError::conflict(format!("{key} {version} is already published and stays as it is: replays need the exact build. Publish a new version"))
}

// ---------------------------------------------------------------- files elsewhere

/// Whether `url` may hold the file `name` of a release: under a prefix of
/// `release_files_at`, ending in `/<name>`; under GitHub only a release's
/// download address (`https://github.com/<owner>/<repo>/releases/download/<tag>/<name>`).
fn elsewhere_ok(prefixes: &[String], url: &str, name: &str) -> Result<(), ApiError> {
    let bad = |why: &str| ApiError::bad(format!("{url}: {why}"));
    if url.len() > 512 || url.contains("..") || url.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || matches!(b, b'?' | b'#' | b'\\')) {
        return Err(bad("not a plain address"));
    }
    if !url.ends_with(&format!("/{name}")) {
        return Err(bad(&format!("the address must end in /{name}")));
    }
    let Some(prefix) = prefixes.iter().find(|p| url.starts_with(p.as_str())) else {
        return Err(bad(&format!("files may only lie under {}", prefixes.join(", "))));
    };
    if prefix.starts_with("https://github.com/") {
        let parts: Vec<&str> = url["https://github.com/".len()..].split('/').collect();
        let plain = |p: &&str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'));
        if parts.len() != 6 || parts[2] != "releases" || parts[3] != "download" || !parts.iter().all(plain) {
            return Err(bad("not the address of a GitHub release's file (https://github.com/<owner>/<repo>/releases/download/<tag>/<file>)"));
        }
    }
    Ok(())
}

fn elsewhere_agent(timeout: Duration) -> ureq::Agent {
    crate::http::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout))
        .user_agent(format!("warpzone-server/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// What an address answers about a file.
#[derive(Debug, PartialEq)]
enum Remote {
    Size(u64),
    /// 404 or 410: it is not there (any more).
    Gone,
    /// Anything else; nothing to conclude from it.
    Unknown(String),
}

/// The size of the file at `url`, following redirects: a `HEAD`, or the first
/// byte when that does not say.
fn remote_size(url: &str) -> Remote {
    let agent = elsewhere_agent(Duration::from_secs(60));
    match agent.head(url).call() {
        Ok(r) if r.status().as_u16() == 404 || r.status().as_u16() == 410 => return Remote::Gone,
        Ok(r) if r.status().is_success() => {
            if let Some(n) = r.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()) {
                return Remote::Size(n);
            }
        }
        _ => {}
    }
    match agent.get(url).header("Range", "bytes=0-0").call() {
        Ok(r) if r.status().as_u16() == 404 || r.status().as_u16() == 410 => Remote::Gone,
        Ok(r) if r.status().as_u16() == 206 => r
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|n| n.parse().ok())
            .map_or_else(|| Remote::Unknown("no size in the answer".into()), Remote::Size),
        Ok(r) if r.status().is_success() => r
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .map_or_else(|| Remote::Unknown("no size in the answer".into()), Remote::Size),
        Ok(r) => Remote::Unknown(format!("HTTP {}", r.status().as_u16())),
        Err(e) => Remote::Unknown(e.to_string()),
    }
}

/// SHA-256 and size of the file at `url`, streamed.
fn remote_hash(url: &str) -> Result<(String, u64), String> {
    use std::io::Read;
    let mut r = elsewhere_agent(Duration::from_secs(30 * 60)).get(url).call().map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status().as_u16()));
    }
    let mut body = r.body_mut().with_config().limit(u64::MAX).reader();
    let (mut h, mut size, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024]);
    loop {
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok((hex::encode(h.finalize()), size));
        }
        h.update(&buf[..n]);
        size += n as u64;
    }
}

fn valid_sha256(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `POST /publish/{game}/{version}/external` (0.3.94, `wz publish
/// --files-at`): a file of the release that lies elsewhere. Like an upload
/// otherwise: it replaces one of the same name until the release is
/// finalised, and `add` adds it to a published one.
pub async fn put_external(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<ExternalAsset>,
) -> ApiResult<PublishedAsset> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad(format!("{version:?} is not a version: it must be semver, like 1.2.3 or 1.2.3-preview.4")));
    }
    if !valid_asset(&req.name) {
        return Err(ApiError::bad(format!("{:?} is not an asset name", req.name)));
    }
    let sha256 = req.sha256.to_ascii_lowercase();
    if !valid_sha256(&sha256) {
        return Err(ApiError::bad("sha256 is 64 hex characters"));
    }
    let install = hosted_install(&state, &key)?;
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    match read_stored(&dir) {
        Some(s) if req.add => may_add(&key, &version, &install, &s, &req.name)?,
        Some(s) if s.finalised => return Err(finished(&key, &version)),
        _ if req.add => return Err(ApiError::not_found(format!("{key} {version} is not published: publish it first, --add only adds to a published version"))),
        _ => {}
    }
    elsewhere_ok(&state.cfg.release_files_at, &req.url, &req.name)?;
    let url = req.url.clone();
    match tokio::task::spawn_blocking(move || remote_size(&url)).await.map_err(ApiError::internal)? {
        Remote::Size(n) if n == req.size => {}
        Remote::Size(n) => return Err(ApiError::bad(format!("{} has {n} bytes there, not {}", req.url, req.size))),
        Remote::Gone => return Err(ApiError::bad(format!("{} is not there (404)", req.url))),
        Remote::Unknown(e) => return Err(ApiError::bad(format!("{}: {e}", req.url))),
    }
    let (k, add, name) = (key.clone(), req.add, req.name.clone());
    let entry = StoredAsset { size: req.size, sha256: sha256.clone(), url: Some(req.url.clone()) };
    tokio::task::spawn_blocking(move || -> Result<(), ApiError> {
        let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(&dir)?;
        let mut s = read_stored(&dir).unwrap_or_default();
        if add {
            may_add(&k, &version, &install, &s, &name)?;
        } else if s.finalised {
            return Err(finished(&k, &version));
        }
        // An earlier upload of the same name, replaced.
        let _ = std::fs::remove_file(dir.join(&name));
        s.assets.insert(name.clone(), entry);
        write_stored(&dir, &s)?;
        log::info!("{k} {version}: {name} lies elsewhere");
        Ok(())
    })
    .await
    .map_err(ApiError::internal)??;
    if req.add {
        refresh(&state, &key);
    }
    Ok(Json(PublishedAsset { name: req.name, size: req.size, sha256 }))
}

/// `POST /publish/{game}/{version}/files-at` (0.3.94, `wz release files-at`):
/// the files of a published release lie at `base` from now on. Each is
/// fetched from there and must have the published hash; then the server's
/// own copy goes. The work goes on when the caller hangs up (a big file
/// takes a while): calling again answers with what is done.
pub async fn files_at(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<FilesAtRequest>,
) -> ApiResult<FilesAtResult> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad("not a version"));
    }
    hosted_install(&state, &key)?;
    let base = req.base.trim_end_matches('/').to_string();
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    let s = read_stored(&dir).filter(|s| s.finalised).ok_or_else(|| ApiError::not_found(format!("{key} {version} is not published")))?;
    let names: Vec<String> = if req.names.is_empty() { s.assets.keys().cloned().collect() } else { req.names.clone() };
    if names.is_empty() {
        return Err(ApiError::conflict(format!("{key} {version} has no files any more; only its notes are kept")));
    }
    let mut todo = Vec::new();
    let mut out = FilesAtResult::default();
    for name in &names {
        let a = s.assets.get(name).ok_or_else(|| ApiError::not_found(format!("{key} {version} has no file {name}")))?;
        let url = format!("{base}/{name}");
        elsewhere_ok(&state.cfg.release_files_at, &url, name)?;
        match &a.url {
            Some(u) if *u == url => out.moved.push(name.clone()),
            _ => todo.push((name.clone(), url, a.clone())),
        }
    }
    let job = {
        let (state, key, version) = (state.clone(), key.clone(), version.clone());
        tokio::task::spawn_blocking(move || -> Result<FilesAtResult, ApiError> {
            let mut checked = Vec::new();
            for (name, url, a) in todo {
                let (sha256, size) = remote_hash(&url).map_err(|e| ApiError::bad(format!("{url}: {e}")))?;
                if size != a.size || sha256 != a.sha256 {
                    return Err(ApiError::conflict(format!("{url} is not the published {name}: {size} bytes, sha256 {sha256}")));
                }
                checked.push((name, url));
            }
            let dir = release_dir(&state.cfg.data_dir, &key, &version);
            let mut done = FilesAtResult::default();
            {
                let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
                let mut s = read_stored(&dir).ok_or_else(|| ApiError::not_found("gone"))?;
                for (name, url) in &checked {
                    if let Some(a) = s.assets.get_mut(name) {
                        a.url = Some(url.clone());
                    }
                }
                // The record first: a download that finds the address never misses the file.
                write_stored(&dir, &s)?;
                for (name, _) in &checked {
                    let path = dir.join(name);
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&path).is_ok() {
                        done.freed += size;
                    }
                    done.moved.push(name.clone());
                }
            }
            refresh(&state, &key);
            log::info!("{key} {version}: {} file(s) now lie elsewhere, {} bytes freed", done.moved.len(), done.freed);
            Ok(done)
        })
    };
    let done = job.await.map_err(ApiError::internal)??;
    out.moved.extend(done.moved);
    out.freed = done.freed;
    Ok(Json(out))
}

/// Daily: a file elsewhere that is gone from there (404 or 410) is dropped,
/// as [`prune`] drops a file here; a release left without files keeps only
/// its notes.
pub fn check_elsewhere(state: &Srv) {
    let keys: Vec<String> = std::fs::read_dir(root(&state.cfg.data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|k| !k.starts_with('.'))
        .collect();
    for key in keys {
        let mut changed = false;
        for (_, v, s) in versions(&state.cfg.data_dir, &key) {
            for (name, a) in &s.assets {
                let Some(url) = &a.url else { continue };
                if remote_size(url) != Remote::Gone {
                    continue;
                }
                let dir = release_dir(&state.cfg.data_dir, &key, &v);
                let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
                let Some(mut now) = read_stored(&dir) else { continue };
                now.assets.remove(name);
                now.pruned = now.assets.is_empty();
                if let Err(e) = write_stored(&dir, &now) {
                    log::error!("{}: {e}", dir.display());
                    continue;
                }
                log::warn!("{key} {v}: {url} is gone; {name} is no longer offered");
                changed = true;
            }
        }
        if changed {
            refresh(state, &key);
        }
    }
}

/// `POST /publish/{game}/{version}/finalise`: the release goes live. It needs an
/// asset for at least one platform of the descriptor.
pub async fn finalise(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<FinaliseRequest>,
) -> ApiResult<PublishResult> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad("not a version"));
    }
    let install = hosted_install(&state, &key)?;
    let (notes, notes_i18n) = notes_of(req.notes.clone(), req.notes_i18n.clone())?;
    if !warpzone_protocol::api::valid_rules_list(&req.rules) {
        return Err(ApiError::bad(warpzone_protocol::api::RULES_FORMAT));
    }
    let is_prerelease = req.prerelease || parse_version(&version).is_ok_and(|v| !v.pre.is_empty());
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    let s = {
        let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
        let mut s = read_stored(&dir).ok_or_else(|| ApiError::not_found(format!("nothing was uploaded for {key} {version}")))?;
        if s.finalised {
            return Err(finished(&key, &version));
        }
        for (name, a) in s.assets.iter().filter(|(_, a)| a.url.is_none()) {
            if !std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == a.size) {
                return Err(ApiError::internal(format!("{}: not the size that was uploaded", dir.join(name).display())));
            }
        }
        if !install.assets.values().any(|pattern| s.assets.keys().any(|n| glob_match(pattern, n))) {
            let names: Vec<&str> = s.assets.keys().map(String::as_str).collect();
            return Err(ApiError::bad(format!("no asset matches a platform of the descriptor (uploaded: {})", names.join(", "))));
        }
        s.name = req.name.chars().take(200).collect();
        (s.notes, s.notes_i18n) = (notes, notes_i18n);
        s.prerelease = is_prerelease;
        s.published = rfc3339(warpzone_protocol::now());
        s.finalised = true;
        s.rules = req.rules.clone();
        write_stored(&dir, &s)?;
        s
    };
    refresh(&state, &key);
    let latest = state.releases.read().unwrap().get(&key).map(|r| r.version.clone());
    let release = release_info(&state.cfg.public_url, &key, &version, &install, &s);
    log::info!("published {key} {version} ({} assets)", s.assets.len());
    Ok(Json(PublishResult { release, latest }))
}

/// `POST /publish/{game}/{version}/pin`: keep a release's files whatever is
/// published after it, or let them go again. A release whose files are gone
/// cannot be pinned: publish it again under a new version.
pub async fn pin(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version)): Path<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<PinRequest>,
) -> ApiResult<ReleaseEntry> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad("not a version"));
    }
    hosted_install(&state, &key)?;
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    {
        let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
        let mut s = read_stored(&dir).filter(|s| s.finalised).ok_or_else(|| ApiError::not_found(format!("no hosted release {version}")))?;
        if req.pinned && s.pruned {
            return Err(ApiError::conflict(format!("{key} {version} has no files any more; only its notes are kept")));
        }
        s.pinned = req.pinned;
        write_stored(&dir, &s)?;
    }
    refresh(&state, &key);
    list(&state.cfg.data_dir, &key).into_iter().find(|e| e.version == version).map(Json).ok_or_else(|| ApiError::not_found("gone"))
}

/// `PUT /publish/{game}/{version}/notes`: new notes for a published release. Its
/// files and hashes stay as they are; only the changelog text changes.
pub async fn put_notes(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, version)): Path<(String, String)>,
    headers: HeaderMap,
    body: String,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = key_of(&game)?;
    if !valid_version(&version) {
        return Err(ApiError::bad("not a version"));
    }
    hosted_install(&state, &key)?;
    // A JSON object of languages is the notes in several of them (0.3.88);
    // Markdown never parses as one.
    let (notes, notes_i18n) = match serde_json::from_str::<BTreeMap<String, String>>(body.trim()) {
        Ok(map) => notes_of(String::new(), map)?,
        Err(_) => notes_of(body, BTreeMap::new())?,
    };
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    {
        let _guard = stored_lock().lock().unwrap_or_else(|e| e.into_inner());
        let mut s = read_stored(&dir).filter(|s| s.finalised).ok_or_else(|| ApiError::not_found(format!("{key} {version} is not published")))?;
        (s.notes, s.notes_i18n) = (notes, notes_i18n);
        write_stored(&dir, &s)?;
    }
    refresh(&state, &key);
    log::info!("new notes for {key} {version}");
    Ok(Json(serde_json::json!({ "game": key, "version": version, "notes": "updated" })))
}

/// Checked notes as they are stored: the English text, and every language
/// when there are several (`notes` may then be left out: it is `en`'s).
fn notes_of(notes: String, i18n: BTreeMap<String, String>) -> Result<(String, BTreeMap<String, String>), ApiError> {
    if let Some(problem) = warpzone_protocol::api::notes_i18n_problem(&i18n) {
        return Err(ApiError::bad(problem));
    }
    let notes = i18n.get("en").cloned().unwrap_or(notes);
    if let Some(problem) = warpzone_protocol::api::release_notes_problem(&notes) {
        return Err(ApiError::bad(problem));
    }
    let cut = |t: &String| t.chars().take(MAX_NOTES).collect::<String>();
    let i18n = if i18n.len() > 1 { i18n.iter().map(|(k, v)| (k.clone(), cut(v))).collect() } else { BTreeMap::new() };
    Ok((cut(&notes), i18n))
}

/// The id a descriptor or its art may be stored under.
fn game_key(game: &str) -> Result<String, ApiError> {
    Some(game).filter(|g| *g != "launcher" && *g != "launcher-beta" && valid_game_id(g)).map(str::to_string).ok_or_else(|| ApiError::bad("not a game id"))
}

fn write_atomic(path: &FsPath, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("publishing");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

/// `PUT /publish/{game}/descriptor`: validated exactly like the catalog, written
/// to `games_dir` and live at once.
pub async fn put_descriptor(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(game): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = game_key(&game)?;
    let bytes = axum::body::to_bytes(body, MAX_DESCRIPTOR).await.map_err(|_| ApiError::too_large("a descriptor is limited to 256 KiB"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ApiError::bad("a descriptor is UTF-8 text"))?;
    let d = crate::catalog::check_descriptor(&key, text).map_err(ApiError::bad)?;
    if !d.install.as_ref().is_some_and(|i| i.hosted) {
        return Err(ApiError::bad("only a hosted game is published here: [install] hosted = true"));
    }
    write_atomic(&state.cfg.games_dir.join(format!("{key}.toml")), &bytes)?;
    state.reload_games_now();
    refresh(&state, &key);
    Ok(Json(serde_json::json!({ "game": key, "name": d.name })))
}

/// `PUT /publish/{game}/art`: the website's banner, `games_dir/art/<game>.jpg`.
pub async fn put_art(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(game): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = game_key(&game)?;
    hosted_install(&state, &key)?;
    let bytes = axum::body::to_bytes(body, MAX_ART).await.map_err(|_| ApiError::too_large("art is limited to 4 MiB"))?;
    if !bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(ApiError::bad("art is a JPEG"));
    }
    write_atomic(&state.cfg.games_dir.join("art").join(format!("{key}.jpg")), &bytes)?;
    Ok(Json(serde_json::json!({ "game": key, "size": bytes.len() })))
}

/// Largest achievement icon (they are shown at 64×64).
const MAX_ICON: usize = 512 * 1024;

/// Where `PUT /publish/{game}/achievements/{id}/icon` keeps an icon.
pub fn achievement_icon_path(games_dir: &FsPath, game: &str, id: &str) -> PathBuf {
    games_dir.join("achievement-icons").join(game).join(format!("{id}.img"))
}

/// `PUT /publish/{game}/achievements/{id}/icon` (2026-11-20): an achievement's
/// picture (PNG or JPEG) for games whose install folder a launcher cannot read,
/// such as an Android-only game. `wz publish --descriptor` sends every relative
/// `icon` it finds next to the descriptor, after the descriptor itself, so the
/// id must be one the game's descriptor lists.
pub async fn put_achievement_icon(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((game, id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = game_key(&game)?;
    let d = state.game(&key)?;
    if !d.achievements.iter().any(|a| a.id == id) {
        return Err(ApiError::not_found(format!("{key} has no achievement {id}")));
    }
    let bytes = axum::body::to_bytes(body, MAX_ICON).await.map_err(|_| ApiError::too_large("an achievement icon is limited to 512 KiB"))?;
    if crate::tiles::content_type(&bytes).is_none() {
        return Err(ApiError::bad("an achievement icon is a PNG or a JPEG"));
    }
    write_atomic(&achievement_icon_path(&state.cfg.games_dir, &key, &id), &bytes)?;
    Ok(Json(serde_json::json!({ "game": key, "achievement": id, "size": bytes.len() })))
}

/// `GET /api/v1/games/{game}/achievements/{id}/icon`: what was uploaded above.
pub async fn get_achievement_icon(State(state): State<AppState>, Path((game, id)): Path<(String, String)>) -> Result<Response, ApiError> {
    let d = state.game(&game)?;
    if !d.achievements.iter().any(|a| a.id == id) {
        return Err(ApiError::not_found("no such achievement"));
    }
    let bytes = tokio::fs::read(achievement_icon_path(&state.cfg.games_dir, &d.id, &id)).await.map_err(|_| ApiError::not_found("no icon"))?;
    let ct = crate::tiles::content_type(&bytes).ok_or_else(|| ApiError::not_found("no icon"))?;
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "public, max-age=3600")], bytes).into_response())
}

/// `PUT /publish/{game}/tile`: the launcher's library tile for every player
/// (PNG or JPEG, portrait), `games_dir/tiles/<game>.img`. Only the launchers
/// see it (`tile` in the API's catalog, `GET /games/{game}/tile`); the website
/// never shows it.
pub async fn put_tile(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(game): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = game_key(&game)?;
    state.game(&key)?;
    let bytes = axum::body::to_bytes(body, MAX_ART).await.map_err(|_| ApiError::too_large("a tile is limited to 4 MiB"))?;
    if crate::tiles::content_type(&bytes).is_none() {
        return Err(ApiError::bad("a tile is a PNG or a JPEG"));
    }
    write_atomic(&crate::tiles::path(&state.cfg.games_dir, &key), &bytes)?;
    log::info!("new launcher tile for {key}");
    Ok(Json(serde_json::json!({ "game": key, "size": bytes.len(), "tile": crate::tiles::hash(&state.cfg.games_dir, &key) })))
}

/// `DELETE /publish/{game}/tile`: back to SteamGridDB or the generated tile.
pub async fn delete_tile(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(game): Path<String>,
    headers: HeaderMap,
) -> ApiResult<serde_json::Value> {
    authorise(&state, &headers, peer, &game).await?;
    let key = game_key(&game)?;
    let removed = std::fs::remove_file(crate::tiles::path(&state.cfg.games_dir, &key)).is_ok();
    Ok(Json(serde_json::json!({ "game": key, "removed": removed })))
}

// ---------------------------------------------------------------- downloading

/// `bytes=` against a file of `size`: `Ok(None)` serves the whole file (no
/// range, or a form this route does not do), `Err` is a 416.
fn parse_range(value: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = value.strip_prefix("bytes=") else { return Ok(None) };
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((from, to)) = spec.trim().split_once('-') else { return Ok(None) };
    let (start, end) = if from.is_empty() {
        let Ok(last) = to.parse::<u64>() else { return Ok(None) };
        if last == 0 || size == 0 {
            return Err(());
        }
        (size.saturating_sub(last), size - 1)
    } else {
        let Ok(start) = from.parse::<u64>() else { return Ok(None) };
        let end = if to.is_empty() {
            u64::MAX
        } else {
            match to.parse::<u64>() {
                Ok(e) if e >= start => e,
                _ => return Ok(None),
            }
        };
        if start >= size {
            return Err(());
        }
        (start, end.min(size - 1))
    };
    Ok(Some((start, end)))
}

fn content_type(asset: &str) -> &'static str {
    if asset.ends_with(".apk") {
        // Browsers offer to install it only with this type.
        "application/vnd.android.package-archive"
    } else if asset.ends_with(".gz") || asset.ends_with(".tgz") {
        "application/gzip"
    } else if asset.ends_with(".zip") {
        "application/zip"
    } else {
        "application/octet-stream"
    }
}

/// `GET /releases/{game}/{version}/{asset}`, public, with single ranges. Only what a
/// finalised release lists is served, so the names on disk are not a question.
pub async fn download(
    State(state): State<AppState>,
    Path((game, version, asset)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let missing = || ApiError::not_found("no such file");
    let key = key_of(&game).map_err(|_| missing())?;
    if !valid_version(&version) || !valid_asset(&asset) {
        return Err(missing());
    }
    // A beta game's files, and the beta launcher's, only with the key (2026-12-21).
    let allowed = match key.as_str() {
        LAUNCHER => crate::access::beta() || state.cfg.launcher_public_since.as_deref().is_none_or(|since| !crate::releases::newer(since, &version)),
        LAUNCHER_BETA => crate::access::beta(),
        k => crate::access::visible(&state, k),
    };
    if !allowed {
        return Err(missing());
    }
    let dir = release_dir(&state.cfg.data_dir, &key, &version);
    let stored = read_stored(&dir).filter(|s| s.finalised).ok_or_else(missing)?;
    let entry = stored.assets.get(&asset).ok_or_else(missing)?;
    // Launchers from 0.3.94 go there themselves (`AssetInfo::url`); older ones follow.
    if let Some(url) = &entry.url {
        return Ok((StatusCode::FOUND, [(header::LOCATION, url.clone()), (header::CACHE_CONTROL, "public, max-age=3600".to_string())]).into_response());
    }
    let mut file = tokio::fs::File::open(dir.join(&asset)).await.map_err(|_| missing())?;
    let size = file.metadata().await?.len();
    let etag = format!("\"{}\"", entry.sha256);
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    // `If-Range` naming another state of the file means the whole file. These never change.
    let same = headers.get(header::IF_RANGE).and_then(|v| v.to_str().ok()).is_none_or(|v| v == etag);
    let range = match range.filter(|_| same).map(|r| parse_range(r, size)).transpose() {
        Ok(r) => r.flatten(),
        Err(()) => {
            return Ok((StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{size}"))]).into_response());
        }
    };
    let (start, len) = range.map_or((0, size), |(a, b)| (a, b - a + 1));
    if start > 0 {
        file.seek(SeekFrom::Start(start)).await?;
    }
    let mut r = Response::builder()
        .status(if range.is_some() { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header(header::CONTENT_TYPE, content_type(&asset))
        .header(header::CONTENT_LENGTH, len)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag)
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{asset}\""))
        .header(HEADER_SHA256, entry.sha256.as_str());
    if let Some((a, b)) = range {
        r = r.header(header::CONTENT_RANGE, format!("bytes {a}-{b}/{size}"));
    }
    let stream = tokio_util::io::ReaderStream::with_capacity(file.take(len), 64 * 1024);
    Ok(r.body(Body::from_stream(stream)).expect("valid response"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_but_plain_names_reaches_a_path() {
        for v in ["1.2.3", "0.0.1-preview.2", "1.0.0+build.5", "1.2"] {
            assert!(valid_version(v), "{v}");
        }
        for v in ["", "..", "../..", "1.0/../..", "a/b", "1.0\\x", ".1.0", "1.0.0\0", "latest", "1.0..0", &"1".repeat(65)] {
            assert!(!valid_version(v), "{v:?}");
        }
        for a in ["game-1.0-linux-x86_64.tar.gz", "game.apk", "game.apk.minisig", "a_b+c"] {
            assert!(valid_asset(a), "{a}");
        }
        for a in ["", ".", "..", ".hidden", "a/b", "a\\b", "a..b", "release.json", "a b", "é", &"a".repeat(129)] {
            assert!(!valid_asset(a), "{a:?}");
        }
        assert_eq!(key_of("launcher").unwrap(), "@launcher");
        assert_eq!(key_of("@launcher").unwrap(), "@launcher");
        assert_eq!(key_of("my-game").unwrap(), "my-game");
        for g in ["..", ".tmp", "a/b", "A", "", "@other", "../x"] {
            assert!(key_of(g).is_err(), "{g:?}");
        }
        assert!(game_key("launcher").is_err() && game_key("@launcher").is_err());
    }

    #[test]
    fn files_elsewhere_only_in_github_releases() {
        let gh = vec!["https://github.com/".to_string()];
        let ok = |u: &str| elsewhere_ok(&gh, u, "game-1.0.apk").is_ok();
        assert!(ok("https://github.com/o/r/releases/download/v1.0/game-1.0.apk"));
        assert!(ok("https://github.com/some-org/some_repo/releases/download/v0.5.2534+wz/game-1.0.apk"));
        for u in [
            "https://github.com/o/r/releases/download/v1.0/other.apk",
            "https://github.com/o/r/raw/main/game-1.0.apk",
            "https://github.com/o/r/releases/download/v1/x/game-1.0.apk",
            "https://github.com/o/r/releases/download/../game-1.0.apk",
            "https://github.com/o/r/releases/download/v1.0/game-1.0.apk?x=1",
            "http://github.com/o/r/releases/download/v1.0/game-1.0.apk",
            "https://github.com.evil.org/o/r/releases/download/v1.0/game-1.0.apk",
            "https://example.org/o/r/releases/download/v1.0/game-1.0.apk",
        ] {
            assert!(!ok(u), "{u}");
        }
    }

    #[test]
    fn tokens_compare_whole() {
        assert!(same_token(b"a-long-enough-token", b"a-long-enough-token"));
        assert!(!same_token(b"a-long-enough-token", b"a-long-enough-toke"));
        assert!(!same_token(b"", b"a-long-enough-token"));
    }

    #[test]
    fn ranges() {
        let r = |v: &str, size| parse_range(v, size);
        assert_eq!(r("bytes=0-0", 10), Ok(Some((0, 0))));
        assert_eq!(r("bytes=2-5", 10), Ok(Some((2, 5))));
        assert_eq!(r("bytes=2-", 10), Ok(Some((2, 9))));
        assert_eq!(r("bytes=-3", 10), Ok(Some((7, 9))));
        assert_eq!(r("bytes=-30", 10), Ok(Some((0, 9))));
        assert_eq!(r("bytes=5-1000", 10), Ok(Some((5, 9))));
        assert_eq!(r("bytes=10-", 10), Err(()));
        assert_eq!(r("bytes=-0", 10), Err(()));
        assert_eq!(r("bytes=0-", 0), Err(()));
        // Not forms this route does: the whole file.
        assert_eq!(r("bytes=0-1,3-4", 10), Ok(None));
        assert_eq!(r("bytes=5-2", 10), Ok(None));
        assert_eq!(r("items=1-2", 10), Ok(None));
        assert_eq!(r("bytes=x-", 10), Ok(None));
        // Files of more than 4 GiB stay exact on 32-bit machines too.
        let big = 6 * 1024 * 1024 * 1024u64;
        assert_eq!(r("bytes=5368709120-", big), Ok(Some((5_368_709_120, big - 1))));
    }

    fn install(prerelease: bool) -> Install {
        Install {
            github: String::new(),
            hosted: true,
            prerelease,
            assets: [("linux".to_string(), "g-*-linux.tar.gz".to_string()), ("android".to_string(), "g-*.apk".to_string())].into(),
            checksums: None,
            minisign_key: None,
            unpack: "extract".into(),
        }
    }

    fn publish(data: &FsPath, version: &str, prerelease: bool, finalised: bool) {
        let dir = release_dir(data, "g", version);
        std::fs::create_dir_all(&dir).unwrap();
        let assets = [(format!("g-{version}-linux.tar.gz"), StoredAsset { size: 3, sha256: "ab".repeat(32), url: None })].into();
        write_stored(&dir, &Stored { prerelease, finalised, assets, published: "2026-11-01T00:00:00Z".into(), ..Default::default() }).unwrap();
    }

    #[test]
    fn the_newest_by_version_prereleases_when_allowed() {
        let dir = tempfile::tempdir().unwrap();
        for (v, pre, done) in [
            ("0.9.0", false, true),
            ("0.10.0", false, true),
            ("0.11.0-preview.1", true, true),
            ("0.11.0-preview.10", true, true),
            ("0.11.0-preview.2", true, true),
            ("0.12.0", false, false),
        ] {
            publish(dir.path(), v, pre, done);
        }
        // Not a version: ignored.
        std::fs::create_dir_all(root(dir.path()).join("g/nonsense")).unwrap();
        let (full, log) = load(dir.path(), "http://s", "g", &install(false));
        assert_eq!(full.unwrap().version, "0.10.0");
        assert_eq!(log.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.9.0"]);
        let (any, log) = load(dir.path(), "http://s", "g", &install(true));
        let any = any.unwrap();
        assert_eq!(any.version, "0.11.0-preview.10");
        assert!(any.hosted && any.prerelease);
        assert_eq!(log[1].version, "0.11.0-preview.2");
        let a = &any.assets["linux"];
        assert_eq!(a.url, "http://s/api/v1/releases/g/0.11.0-preview.10/g-0.11.0-preview.10-linux.tar.gz");
        assert_eq!(a.sha256.as_deref(), Some("ab".repeat(32).as_str()));
        assert!(!any.assets.contains_key("android"));
    }

    #[test]
    fn only_the_newest_keeps_its_files_and_every_note_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = |v: &str| release_dir(dir.path(), "g", v).join(format!("g-{v}-linux.tar.gz"));
        for (v, pre, done) in [("0.9.0", false, true), ("0.10.0", false, true), ("0.11.0-preview.1", true, true), ("0.12.0", false, false)] {
            publish(dir.path(), v, pre, done);
            std::fs::write(file(v), b"abc").unwrap();
        }
        // Prereleases do not count: the newest stable is served, the newest
        // prerelease stays for testers, the upload in progress is untouched.
        assert_eq!(prune(dir.path(), "g", &install(false), 0), 3);
        assert!(!file("0.9.0").exists() && file("0.10.0").exists() && file("0.11.0-preview.1").exists() && file("0.12.0").exists());
        let (full, log) = load(dir.path(), "http://s", "g", &install(false));
        assert_eq!(full.unwrap().version, "0.10.0");
        assert_eq!(log.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["0.10.0", "0.9.0"]);
        let old = read_stored(&release_dir(dir.path(), "g", "0.9.0")).unwrap();
        assert!(old.pruned && old.finalised && old.assets.is_empty());
        assert!(release_info("http://s", "g", "0.9.0", &install(false), &old).assets.is_empty());
        // With prereleases the stable one goes too; a second run frees nothing.
        assert_eq!(prune(dir.path(), "g", &install(true), 0), 3);
        assert!(!file("0.10.0").exists() && file("0.11.0-preview.1").exists());
        assert_eq!(prune(dir.path(), "g", &install(true), 0), 0);
        assert_eq!(load(dir.path(), "http://s", "g", &install(true)).1.len(), 3);
    }

    #[test]
    fn a_release_stays_while_it_is_the_newest_of_any_rules_number_in_its_list() {
        let dir = tempfile::tempdir().unwrap();
        let file = |v: &str| release_dir(dir.path(), "g", v).join(format!("g-{v}-linux.tar.gz"));
        let set = |v: &str, rules: &[&str]| {
            let d = release_dir(dir.path(), "g", v);
            let mut s = read_stored(&d).unwrap();
            s.rules = rules.iter().map(|r| r.to_string()).collect();
            write_stored(&d, &s).unwrap();
        };
        for v in ["1.0.0", "1.1.0", "1.2.0", "1.3.0"] {
            publish(dir.path(), v, false, true);
            std::fs::write(file(v), b"abc").unwrap();
        }
        // Five games in one release; one game's rules change in each later one.
        set("1.0.0", &["s1", "s2", "s3", "s4", "w"]);
        set("1.1.0", &["s1", "s2", "s3", "s4", "w2"]);
        set("1.2.0", &["s1b", "s2", "s3", "s4", "w2"]);
        set("1.3.0", &["s1b", "s2", "s3", "s4", "w2"]);
        // 1.3 newest; 1.1 is the newest with s1, 1.0 the only one with w; 1.2 adds nothing.
        assert_eq!(prune(dir.path(), "g", &install(false), 1 << 20), 3);
        let left: Vec<&str> = ["1.0.0", "1.1.0", "1.2.0", "1.3.0"].into_iter().filter(|v| file(v).exists()).collect();
        assert_eq!(left, ["1.0.0", "1.1.0", "1.3.0"]);
        assert_eq!(list(dir.path(), "g")[0].rules, ["s1b", "s2", "s3", "s4", "w2"]);
        // A release.json from 0.3.85 holds one string.
        let d = release_dir(dir.path(), "g", "1.0.0");
        let mut j: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("release.json")).unwrap()).unwrap();
        j["rules"] = "old".into();
        std::fs::write(d.join("release.json"), j.to_string()).unwrap();
        assert_eq!(read_stored(&d).unwrap().rules, ["old"]);
    }

    #[test]
    fn the_newest_of_each_rules_number_and_pinned_ones_stay() {
        let dir = tempfile::tempdir().unwrap();
        let file = |v: &str| release_dir(dir.path(), "g", v).join(format!("g-{v}-linux.tar.gz"));
        let set = |v: &str, rules: Option<&str>, pinned: bool| {
            let d = release_dir(dir.path(), "g", v);
            let mut s = read_stored(&d).unwrap();
            s.rules = rules.map(String::from).into_iter().collect();
            s.pinned = pinned;
            write_stored(&d, &s).unwrap();
        };
        for v in ["1.0.0", "1.1.0", "1.2.0", "1.3.0", "1.4.0", "1.5.0"] {
            publish(dir.path(), v, false, true);
            std::fs::write(file(v), b"abc").unwrap();
        }
        // Rules 1: 1.0-1.1, rules 2: 1.2-1.3, rules 3: 1.4-1.5 (newest); 1.0 pinned.
        set("1.0.0", Some("1"), true);
        set("1.1.0", Some("1"), false);
        set("1.2.0", Some("2"), false);
        set("1.3.0", Some("2"), false);
        set("1.4.0", Some("3"), false);
        set("1.5.0", Some("3"), false);
        // Room for one more release of 3 bytes: rules 2's newest, not rules 1's.
        assert_eq!(prune(dir.path(), "g", &install(false), 3), 9);
        let left: Vec<&str> = ["1.0.0", "1.1.0", "1.2.0", "1.3.0", "1.4.0", "1.5.0"].into_iter().filter(|v| file(v).exists()).collect();
        assert_eq!(left, ["1.0.0", "1.3.0", "1.5.0"]);
        let l = list(dir.path(), "g");
        assert_eq!(l[0].version, "1.5.0");
        assert!(l.iter().find(|e| e.version == "1.0.0").is_some_and(|e| e.pinned && e.kept && e.bytes == 3));
        assert!(l.iter().find(|e| e.version == "1.1.0").is_some_and(|e| !e.kept && e.bytes == 0));
        assert_eq!(release_info("http://s", "g", "1.3.0", &install(false), &read_stored(&release_dir(dir.path(), "g", "1.3.0")).unwrap()).rules, ["2"]);
        // Unpinned, it goes; with no budget the rules-2 one goes too.
        set("1.0.0", Some("1"), false);
        assert_eq!(prune(dir.path(), "g", &install(false), 0), 6);
        assert!(!file("1.0.0").exists() && !file("1.3.0").exists() && file("1.5.0").exists());
    }

    #[test]
    fn publishing_time_reads_like_github() {
        assert_eq!(rfc3339(1_792_152_000), "2026-10-16T12:00:00Z");
        assert_eq!(rfc3339(1_792_152_000 + 3661), "2026-10-16T13:01:01Z");
    }
}
