//! `warpzone-server` — one small daemon for every game: rooms, STUN, NAT
//! punching and relay, ranked ladders, leaderboards, the mod archive and the
//! website.
//!
//! ```text
//! warpzone-server [--config /config/server.toml]
//! warpzone-server check-games <dir>      validate game descriptors and exit
//! warpzone-server known-servers ...       sign or verify known_servers.json (docs/federation.md)
//! warpzone-server --version
//! ```

mod access;
mod accounts;
mod achievements;
mod auth;
mod boards;
mod catalog;
mod config;
mod db;
mod error;
mod faults;
mod federation;
mod feedback;
mod friends;
mod hosted;
mod http;
mod ladder;
mod locale;
mod modstore;
mod party;
mod relay;
mod releases;
mod replays;
mod rooms;
mod site;
mod state;
mod sync;
mod tiles;
mod transfers;
mod web;

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post, put};
use ed25519_dalek::SigningKey;
use error::{ApiError, ApiResult};
use state::{AppState, State as Srv};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use warpzone_protocol::api::*;
use warpzone_protocol::descriptor::GameDescriptor;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Logger(log::LevelFilter);

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= self.0 && (m.target().starts_with("warpzone") || m.level() <= log::Level::Warn)
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{} {:<5} {}", warpzone_protocol::now(), r.level(), r.args());
            if r.level() == log::Level::Error && r.target().starts_with("warpzone") {
                let text = r.args().to_string();
                faults::report(&text, &format!("{} ({})\n{text}", r.target(), r.file().unwrap_or("?")));
            }
        }
    }
    fn flush(&self) {}
}

fn load_key(path: &std::path::Path) -> std::io::Result<SigningKey> {
    if let Ok(text) = std::fs::read_to_string(path)
        && let Ok(seed) = hex::decode(text.trim())
        && let Ok(seed) = <[u8; 32]>::try_from(seed.as_slice())
    {
        return Ok(SigningKey::from_bytes(&seed));
    }
    let seed: [u8; 32] = rand::random();
    std::fs::write(path, hex::encode(seed))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    log::info!("generated a new server key in {}", path.display());
    Ok(SigningKey::from_bytes(&seed))
}

fn udp_public(cfg: &config::Config) -> Vec<String> {
    if !cfg.udp_public.is_empty() {
        return cfg.udp_public.clone();
    }
    let port = cfg.udp_listen.rsplit(':').next().unwrap_or("3478");
    let host = cfg.public_url.split("://").nth(1).unwrap_or(&cfg.public_url).split(['/', ':']).next().unwrap_or("");
    vec![format!("{host}:{port}")]
}

async fn info(State(s): State<AppState>) -> Json<ServerInfo> {
    Json(ServerInfo {
        name: s.cfg.name.clone(),
        version: VERSION.into(),
        server_key: s.server_key_hex.clone(),
        public_url: access::base(&s),
        udp: udp_public(&s.cfg),
        features: [
            "rooms",
            "relay",
            "ladder",
            "leaderboards",
            "mods",
            "feedback",
            "feedback_files",
            "sync",
            "local_players",
            "local_players_update",
            "friends",
            "presence",
            "party",
            "spectators",
            "achievements",
            "achievement_progress",
            "achievement_leaders",
            "replay_details",
            "ladder_trend",
            "spectator_links",
            "replay_links",
            "release_files_elsewhere",
            "replays",
            "rules_lists",
            "texts_i18n",
        ]
        .into_iter()
        .chain(s.cfg.catalog.is_some().then_some("catalog"))
        .chain((s.cfg.publish_token_file.is_some() || !s.cfg.game_publish_tokens.is_empty()).then_some("publish"))
        .chain(s.federation.enabled().then_some("federation"))
        .map(String::from)
        .collect(),
        limits: Limits {
            max_room_players: s.cfg.limits.max_room_players,
            max_metadata_bytes: s.cfg.limits.max_metadata_bytes,
            max_datagram: warpzone_protocol::MAX_DATAGRAM as u32,
            max_mod_mb: s.games.read().unwrap().by_id.values().filter_map(|g| g.mods.as_ref()).map(|m| m.max_size_mb).max().unwrap_or(0),
            max_match_replay_kb: s.cfg.limits.max_match_replay_kb,
            feedback_files: Some(feedback::FILE_LIMITS),
        },
        beta: s.cfg.public_games.as_ref().map(|_| access::beta()),
    })
}

async fn endpoints(State(s): State<AppState>) -> Json<Endpoints> {
    Json(Endpoints { api: access::base(&s), udp: udp_public(&s.cfg) })
}

/// `?lang=`: the texts of a descriptor in that language (English where it
/// has none); the maps of every language come beside them either way.
#[derive(serde::Deserialize)]
struct LangQuery {
    lang: Option<String>,
}

async fn games(State(s): State<AppState>, headers: HeaderMap, Query(q): Query<LangQuery>) -> Json<serde_json::Value> {
    s.reload_games();
    let mut v = serde_json::to_value(s.listed_games()).expect("serialisable");
    tiles::annotate(&s.cfg.games_dir, &mut v);
    warpzone_protocol::text::to_wire(&mut v, q.lang.as_deref());
    Json(for_client(&headers, v))
}

async fn game(State(s): State<AppState>, Path(id): Path<String>, headers: HeaderMap, Query(q): Query<LangQuery>) -> ApiResult<serde_json::Value> {
    let mut v = serde_json::to_value(s.game(&id)?).expect("serialisable");
    tiles::annotate(&s.cfg.games_dir, &mut v);
    warpzone_protocol::text::to_wire(&mut v, q.lang.as_deref());
    Ok(Json(for_client(&headers, v)))
}

/// `GET /renames`: games that got a new id, old → new, for launchers to move
/// their local saves and replays. Only the ones this request may see.
async fn renames(State(s): State<AppState>) -> Json<std::collections::BTreeMap<String, String>> {
    Json(s.cfg.game_renames.iter().filter(|(old, new)| access::visible(&s, old) && access::visible(&s, new)).map(|(o, n)| (o.clone(), n.clone())).collect())
}

/// The client's `warpzone-core` version, if it says.
fn client_version(headers: &HeaderMap) -> Option<semver::Version> {
    let ua = headers.get(axum::http::header::USER_AGENT).and_then(|h| h.to_str().ok()).unwrap_or("");
    ua.strip_prefix("warpzone-core/").and_then(|v| semver::Version::parse(v).ok())
}

/// Clients up to 0.2.0 parse every event of a poll or none, so one they cannot
/// read fails the poll, and every poll after it, until it leaves the queue.
/// The queue is shared by all clients of an account, so an old game would lose
/// its room events to a new launcher's friends. Leave these out for them; `next`
/// still moves past them.
fn for_client_events(headers: &HeaderMap, mut r: EventsResponse) -> EventsResponse {
    if client_version(headers).is_some_and(|v| v < semver::Version::new(0, 2, 1)) {
        r.events.retain(|e| !e.event.unreadable_before_0_2_1());
    }
    r
}

/// Clients read descriptors with `deny_unknown_fields`: one top-level field they
/// do not know empties their whole game list. Strip the fields added since for
/// them (they ignore what they could not use anyway).
fn for_client(headers: &HeaderMap, mut v: serde_json::Value) -> serde_json::Value {
    let Some(version) = client_version(headers) else {
        return v;
    };
    // The list (`/games`): each game on its own, so the steps below that look
    // at one game's fields see them.
    if let serde_json::Value::Array(list) = v {
        return serde_json::Value::Array(list.into_iter().map(|g| for_client(headers, g)).collect());
    }
    let before = |minor: u64, patch: u64| version < semver::Version::new(0, minor, patch);
    // 0.1.2 added local_players, data.optional and tier0.relaunch_linger; 0.1.3
    // data.fetch and steamgriddb; 0.1.12 features (whose own keys are open-ended
    // from then on); 0.2.1 provenance and achievements; 0.3.1 install.hosted;
    // 0.3.6 data.android_zip; 0.3.7 tile; 0.3.28 data.copy; 0.3.35
    // achievements.scope; 0.3.83 plays; 0.3.87 the `<text>_i18n` maps; 0.3.92
    // achievements.goal and .series; 0.3.98 provenance.sources; 0.3.100 replays.
    if !before(3, 100) {
        return v;
    }
    if let Some(g) = v.as_object_mut() {
        g.remove("replays");
    }
    if !before(3, 98) {
        return v;
    }
    if let Some(p) = v.get_mut("provenance").and_then(|p| p.as_object_mut()) {
        p.remove("sources");
    }
    if !before(3, 92) {
        return v;
    }
    if let Some(g) = v.as_object_mut() {
        for a in g.get_mut("achievements").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            if let Some(a) = a.as_object_mut() {
                a.remove("goal");
                a.remove("series");
            }
        }
    }
    if !before(3, 87) {
        return v;
    }
    warpzone_protocol::text::strip(&mut v);
    if !before(3, 83) {
        return v;
    }
    let before_0335 = before(3, 35);
    let before_0328 = before(3, 28);
    let before_037 = before(3, 7);
    let before_036 = before(3, 6);
    let before_031 = before(3, 1);
    let before_021 = before(2, 1);
    let before_012 = before(1, 2);
    let before_013 = before(1, 3);
    let before_0112 = before(1, 12);
    let strip = |g: &mut serde_json::Value| {
        let Some(g) = g.as_object_mut() else { return };
        g.remove("plays");
        if !before_0335 {
            return;
        }
        for a in g.get_mut("achievements").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            if let Some(a) = a.as_object_mut() {
                a.remove("scope");
            }
        }
        if !before_0328 {
            return;
        }
        for d in g.get_mut("data").and_then(|d| d.as_array_mut()).into_iter().flatten() {
            if let Some(d) = d.as_object_mut() {
                d.remove("copy");
            }
        }
        if !before_037 {
            return;
        }
        g.remove("tile");
        if !before_036 {
            return;
        }
        for d in g.get_mut("data").and_then(|d| d.as_array_mut()).into_iter().flatten() {
            if let Some(d) = d.as_object_mut() {
                d.remove("android_zip");
            }
        }
        if !before_031 {
            return;
        }
        // A hosted install is nothing they could use: they would look on GitHub.
        if g.get("install").is_some_and(|i| i.get("hosted").is_some()) {
            g.remove("install");
        }
        if !before_021 {
            return;
        }
        g.remove("provenance");
        g.remove("achievements");
        if before_0112 {
            g.remove("features");
        }
        if before_013 {
            g.remove("steamgriddb");
        }
        if before_012 {
            g.remove("local_players");
            if let Some(t) = g.get_mut("tier0").and_then(|t| t.as_object_mut()) {
                t.remove("relaunch_linger");
            }
        }
        for d in g.get_mut("data").and_then(|d| d.as_array_mut()).into_iter().flatten() {
            if let Some(d) = d.as_object_mut() {
                if before_012 {
                    d.remove("optional");
                }
                if before_013 {
                    d.remove("fetch");
                }
            }
        }
    };
    match &mut v {
        serde_json::Value::Array(list) => list.iter_mut().for_each(strip),
        g => strip(g),
    }
    v
}

#[derive(serde::Deserialize)]
struct PlatformQuery {
    platform: Option<String>,
}

/// The newest release; with `?platform=` (0.3.89) the newest that has a build
/// for that platform when the newest has none (a hosted one's file may come later).
async fn release(State(s): State<AppState>, Path(id): Path<String>, Query(q): Query<PlatformQuery>) -> ApiResult<ReleaseInfo> {
    let key = release_key(&s, &id)?;
    let mut r = s.releases.read().unwrap().get(&key).cloned().ok_or_else(|| ApiError::not_found("no release known yet"))?;
    if let Some(p) = q.platform.as_deref().filter(|p| r.hosted && !hosted::has_platform(&r, p))
        && let Some(older) = hosted::latest_for(&s, &key, p)
    {
        r = older;
    }
    Ok(Json(access::localize_release(&s, r)))
}

fn release_key(s: &AppState, id: &str) -> Result<String, ApiError> {
    match id {
        "launcher" => Ok(releases::launcher_key(s).to_string()),
        "launcher-beta" if access::beta() => Ok(releases::LAUNCHER_BETA.to_string()),
        _ => Ok(s.game(id)?.id),
    }
}

/// One exact version of a hosted game: a replay can need any of them.
async fn release_version(State(s): State<AppState>, Path((id, version)): Path<(String, String)>) -> ApiResult<ReleaseInfo> {
    // The beta launcher's exact versions are no secret (`wz publish` reads
    // them back); its files are (`hosted::download`).
    let key = match id.as_str() {
        "launcher" => releases::LAUNCHER.to_string(),
        "launcher-beta" => releases::LAUNCHER_BETA.to_string(),
        _ => release_key(&s, &id)?,
    };
    hosted::release_of(&s, &key, &version).map(|r| Json(access::localize_release(&s, r)))
}

/// The hosted releases of a game, newest first, with what is kept of each.
async fn release_list(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Vec<warpzone_protocol::api::ReleaseEntry>> {
    let key = match id.as_str() {
        "launcher" => releases::LAUNCHER.to_string(),
        "launcher-beta" => releases::LAUNCHER_BETA.to_string(),
        _ => release_key(&s, &id)?,
    };
    Ok(Json(hosted::list(&s.cfg.data_dir, &key)))
}

/// `?lang=` (0.3.88): `notes` in that language where a release has it,
/// English otherwise; `notes_i18n` comes beside it either way.
fn localize_notes(e: &mut ChangelogEntry, lang: Option<&str>) {
    if let Some(l) = lang {
        e.notes = warpzone_protocol::api::notes_in(&e.notes, &e.notes_i18n, &[l]).to_string();
    }
}

async fn changelog(State(s): State<AppState>, Path(id): Path<String>, Query(q): Query<LangQuery>) -> ApiResult<Vec<ChangelogEntry>> {
    let key = release_key(&s, &id)?;
    let mut list = s.changelogs.read().unwrap().get(&key).cloned().unwrap_or_default();
    list.iter_mut().for_each(|e| localize_notes(e, q.lang.as_deref()));
    Ok(Json(list))
}

#[derive(serde::Deserialize)]
struct UpdatesQuery {
    #[serde(default)]
    current: String,
    #[serde(default)]
    lang: Option<String>,
}

async fn updates(State(s): State<AppState>, Path(id): Path<String>, Query(q): Query<UpdatesQuery>) -> ApiResult<UpdateInfo> {
    let key = release_key(&s, &id)?;
    if q.current.len() > 40 {
        return Err(ApiError::bad("current is a version"));
    }
    let mut u = releases::updates(&s, &key, q.current.trim_start_matches('v'));
    u.latest = u.latest.map(|r| access::localize_release(&s, r));
    u.changes.iter_mut().for_each(|e| localize_notes(e, q.lang.as_deref()));
    if let (Some(l), Some(r)) = (q.lang.as_deref(), u.latest.as_mut()) {
        r.notes = warpzone_protocol::api::notes_in(&r.notes, &r.notes_i18n, &[l]).to_string();
    }
    Ok(Json(u))
}

#[derive(serde::Deserialize)]
struct EventsQuery {
    #[serde(default)]
    after: u64,
    #[serde(default)]
    timeout: Option<u64>,
}

async fn events(State(s): State<AppState>, a: auth::Auth, headers: HeaderMap, Query(q): Query<EventsQuery>) -> Json<EventsResponse> {
    if let Some(acc) = &a.account {
        friends::touch(&s, acc.id);
        party::touch(&s, acc.id);
    }
    let t = Duration::from_secs(q.timeout.unwrap_or(25).min(30));
    Json(for_client_events(&headers, s.events.poll(&a.principal(), q.after, t).await))
}

async fn stats(State(s): State<AppState>) -> Json<serde_json::Value> {
    let (rooms, players) = {
        let r = s.rooms.lock().unwrap();
        (r.by_id.len(), r.by_id.values().map(|x| x.members.len()).sum::<usize>())
    };
    let relay = s.relay.stats.lock().unwrap().clone();
    Json(serde_json::json!({
        "version": VERSION,
        "uptime": s.started.elapsed().as_secs(),
        "rooms": rooms,
        "players_in_rooms": players,
        "relay_channels": s.relay.channel_count(),
        "relay_bytes": relay.forwarded_bytes,
        "relay_dropped": relay.dropped,
        "stun_requests": relay.stun,
    }))
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/info", get(info))
        .route("/stats", get(stats))
        .route("/games", get(games))
        .route("/catalog", get(catalog::status))
        .route("/renames", get(renames))
        .route("/games/{game}", get(game))
        .route("/games/{game}/release", get(release))
        .route("/games/{game}/releases", get(release_list))
        .route("/games/{game}/releases/{version}", get(release_version))
        .route("/games/{game}/changelog", get(changelog))
        .route("/games/{game}/tile", get(tiles::get))
        .route("/games/{game}/updates", get(updates))
        .route("/auth/challenge", post(auth::challenge))
        .route("/auth/login", post(auth::login))
        .route("/accounts", post(accounts::register))
        .route("/accounts/me", get(accounts::me).delete(accounts::delete))
        .route("/accounts/me/link-code", post(accounts::link_code))
        .route("/accounts/link", post(accounts::link))
        .route("/accounts/me/rename", post(accounts::rename))
        .route("/accounts/me/keys", get(accounts::keys))
        .route("/accounts/me/keys/{key}", delete(accounts::remove_key))
        .route("/accounts/me/friend-code", get(friends::friend_code).post(friends::rotate_code))
        .route("/accounts/me/mods", get(modstore::mine))
        .route("/accounts/{username}", get(accounts::profile))
        .route("/accounts/{username}/achievements", get(achievements::list))
        .route("/accounts/me/achievements/showcase", put(achievements::showcase))
        .route("/friends", get(friends::list))
        .route("/friends/requests", post(friends::request))
        .route("/friends/requests/{id}", post(friends::decide))
        .route("/friends/{username}", delete(friends::remove))
        .route("/blocks/{username}", put(friends::block).delete(friends::unblock))
        .route("/presence", put(friends::put_presence))
        .route("/party", get(party::get))
        .route("/party/invite", post(party::invite))
        .route("/party/me", put(party::update))
        .route("/party/start", post(party::start))
        .route("/party/leave", post(party::leave))
        .route("/party/{id}/join", post(party::join))
        .route("/party/{id}/decline", post(party::decline))
        .route("/transfers", get(transfers::list))
        .route("/transfers/wants", get(transfers::wants))
        .route("/transfers/wants/{game}/{data}", put(transfers::want).delete(transfers::unwant))
        .route("/transfers/{id}", put(transfers::put).delete(transfers::delete))
        .route("/rooms", post(rooms::create).get(rooms::list))
        .route("/rooms/{id}", get(rooms::get).delete(rooms::close))
        .route("/rooms/{id}/join", post(rooms::join))
        .route("/rooms/{id}/knocks/{knock}", post(rooms::decide_knock))
        .route("/rooms/{id}/heartbeat", post(rooms::heartbeat))
        .route("/rooms/{id}/candidates", post(rooms::candidates))
        .route("/rooms/{id}/local_players", post(rooms::local_players))
        .route("/rooms/{id}/leave", post(rooms::leave))
        .route("/rooms/{id}/kick", post(rooms::kick))
        .route("/join", post(rooms::join_by_code))
        .route("/events", get(events))
        .route("/ladder/queue", post(ladder::queue_join).get(ladder::queue_status).delete(ladder::queue_leave))
        .route("/matches/{id}", get(ladder::match_info))
        .route("/matches/{id}/report", post(ladder::report))
        .route("/games/{game}/ladder/{queue}", get(ladder::standings))
        .route("/games/{game}/boards/{board}", get(boards::get))
        .route("/games/{game}/boards/{board}/scores", post(boards::submit))
        .route("/games/{game}/boards/{board}/keys", get(boards::get_keys))
        .route("/games/{game}/achievements", post(achievements::unlock))
        .route("/games/{game}/achievements/stats", get(achievements::stats))
        .route("/games/{game}/achievements/leaders", get(achievements::leaders))
        .route("/games/{game}/achievements/{id}/icon", get(hosted::get_achievement_icon))
        // `{id}` is also a leaderboard file's sha256: replays::get tells them apart.
        .route("/replays/{id}", get(replays::get).delete(replays::delete))
        .route("/replays/{id}/file", get(replays::file))
        .route("/replays/{id}/share", post(replays::share))
        // Uploads stream to disk; replays::upload enforces `max_match_replay_kb`.
        .route("/games/{game}/replays", get(replays::list).post(replays::upload).layer(DefaultBodyLimit::disable()))
        .route("/games/{game}/mods", get(modstore::list).post(modstore::upload).layer(DefaultBodyLimit::max(1024 * 1024 * 1024)))
        .route("/games/{game}/mods/resolve", post(modstore::resolve))
        .route("/games/{game}/mods/{name}", get(modstore::detail))
        .route("/games/{game}/mods/{name}/{version}/download", get(modstore::download))
        .route("/games/{game}/mods/{name}/{version}/yank", post(modstore::yank))
        .route("/games/{game}/lockfiles", post(modstore::put_lockfile))
        .route("/games/{game}/lockfiles/{hash}", get(modstore::get_lockfile))
        .route("/reports", post(modstore::report))
        .route("/feedback", post(feedback::submit))
        .route("/feedback/{id}/files", get(feedback::list_files))
        .route(
            "/feedback/{id}/files/{name}",
            get(feedback::get_file).put(feedback::put_file).layer(DefaultBodyLimit::max(feedback::FILE_LIMITS.each as usize + 1024)),
        )
        .route("/moderation/queue", get(modstore::queue))
        .route("/moderation/mods/{game}/{name}/{version}", post(modstore::decide))
        .route("/moderation/feedback", get(feedback::list))
        .route("/moderation/notes", post(modstore::add_note))
        .route("/moderation/reports/{id}/close", post(modstore::close_report))
        .route("/moderation/accounts/{username}/rename", post(accounts::force_rename))
        .route("/moderation/accounts/{username}/names", get(accounts::former_names))
        .route("/sync/{game}", get(sync::get_state))
        .route("/sync/{game}/kv", post(sync::post_kv).layer(DefaultBodyLimit::max(4 * 1024 * 1024)))
        // Blob uploads stream to disk; sync::put_blob enforces `[sync] blob_max_mb`.
        .route("/sync/{game}/blobs/{name}", get(sync::get_blob).put(sync::put_blob).delete(sync::delete_blob).layer(DefaultBodyLimit::disable()))
        // Hosted releases. Uploads stream to disk; hosted::put_asset enforces the limit.
        .route("/releases/{game}/{version}/{asset}", get(hosted::download))
        .route("/publish/{game}/descriptor", put(hosted::put_descriptor).layer(DefaultBodyLimit::disable()))
        .route("/publish/{game}/art", put(hosted::put_art).layer(DefaultBodyLimit::disable()))
        .route("/publish/{game}/achievements/{id}/icon", put(hosted::put_achievement_icon).layer(DefaultBodyLimit::disable()))
        .route("/publish/{game}/tile", put(hosted::put_tile).delete(hosted::delete_tile).layer(DefaultBodyLimit::disable()))
        .route("/publish/{game}/{version}/finalise", post(hosted::finalise))
        .route("/publish/{game}/{version}/external", post(hosted::put_external))
        .route("/publish/{game}/{version}/files-at", post(hosted::files_at))
        .route("/publish/{game}/{version}/notes", put(hosted::put_notes))
        .route("/publish/{game}/{version}/pin", post(hosted::pin))
        .route("/publish/{game}/{version}/{asset}", put(hosted::put_asset).layer(DefaultBodyLimit::disable()))
        .merge(federation::api_router())
        .route_layer(axum::middleware::from_fn(error::with_route))
        .fallback(|| async { ApiError::not_found("no such API route") });
    Router::new()
        .nest(warpzone_protocol::API_PREFIX, api)
        .route("/", get(web::index))
        .route("/games/{id}", get(web::game_page))
        .route("/games/{id}/mods/{name}", get(web::mod_page))
        .route("/join/{id}", get(web::join_page))
        .route("/replay/{id}", get(web::replay_page))
        .route("/download", get(web::download_page))
        .route("/download/{platform}", get(web::download_latest))
        .route("/warpzone-game", get(site::warpzone_game))
        .route("/legal", get(site::legal))
        .route("/beta", get(site::beta_page))
        .route("/for-ai-agents", get(site::for_ai_agents))
        .route("/for-ai-agents.md", get(site::for_ai_agents_md))
        .route("/llms.txt", get(site::llms_txt))
        .route("/static/{file}", get(web::static_file))
        .route("/art/{file}", get(web::art_file))
        .route("/endpoints.json", get(endpoints))
        .route("/healthz", get(|| async { "ok" }))
        .merge(federation::root_router())
        .fallback(web::fallback)
        .layer(axum::middleware::from_fn_with_state(state.clone(), access::layer))
        .with_state(state)
}

/// Periodic housekeeping.
async fn sweeper(state: AppState) {
    let mut every = tokio::time::interval(Duration::from_secs(10));
    let mut n = 0u64;
    loop {
        every.tick().await;
        state.rooms.lock().unwrap().sweep(&state);
        state.relay.sweep(Duration::from_secs(180));
        auth::sweep(&state);
        friends::sweep(&state);
        party::sweep(&state);
        state.transfers.lock().unwrap().sweep();
        n += 1;
        if n.is_multiple_of(6) {
            state.events.sweep();
            state.limiter.sweep();
            state.reload_staff();
            state.reload_beta_key();
            state.reload_games();
        }
        if n.is_multiple_of(FEEDBACK_PRUNE_TICKS) {
            prune_feedback(&state);
        }
    }
}

/// Daily, the first time ten minutes after the start: release files that
/// lie elsewhere and are gone from there (`hosted::check_elsewhere`).
async fn check_elsewhere(state: AppState) {
    tokio::time::sleep(Duration::from_secs(600)).await;
    let mut every = tokio::time::interval(Duration::from_secs(86_400));
    loop {
        every.tick().await;
        let s = state.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || hosted::check_elsewhere(&s)).await {
            log::error!("checking release files elsewhere: {e}");
        }
    }
}

/// Sweeper ticks in a day.
const FEEDBACK_PRUNE_TICKS: u64 = 86_400 / 10;

fn prune_feedback(state: &AppState) {
    let t = warpzone_protocol::now();
    if let Err(e) = feedback::prune(&state.db(), t) {
        log::error!("pruning feedback: {e}");
    }
    feedback::prune_files(&state.cfg.data_dir.join("feedback"), &state.db(), t);
}

fn check_games(dir: &str) -> i32 {
    let mut bad = 0;
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        eprintln!("{dir}: cannot read");
        return 2;
    };
    let mut paths: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
    paths.sort();
    for p in paths {
        n += 1;
        let r = std::fs::read_to_string(&p)
            .map_err(|e| e.to_string())
            .and_then(|t| toml::from_str::<GameDescriptor>(&t).map_err(|e| e.to_string()))
            .and_then(|d| d.validate().map(|_| d).map_err(|e| e.to_string()))
            .and_then(|d| if p.file_stem().is_some_and(|s| s == d.id.as_str()) { Ok(d) } else { Err("id does not match file name".into()) });
        match r {
            Ok(d) => {
                let missing: Vec<&str> = d.unsupported_features().iter().map(|f| f.key).collect();
                let baseline = match &d.features {
                    None => "no [features]".to_string(),
                    Some(_) if missing.is_empty() => "baseline: nothing unsupported".into(),
                    Some(_) => format!("unsupported: {}", missing.join(", ")),
                };
                println!("ok   {} ({}) · {baseline}", d.id, d.features().join(", "))
            }
            Err(e) => {
                bad += 1;
                println!("FAIL {}: {e}", p.display());
            }
        }
    }
    println!("{n} descriptors, {bad} invalid");
    if bad > 0 { 1 } else { 0 }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--version") {
        println!("warpzone-server {VERSION}");
        return;
    }
    if args.get(1).map(String::as_str) == Some("known-servers") {
        std::process::exit(federation::cli(&args[2..]));
    }
    if args.get(1).map(String::as_str) == Some("check-games") {
        std::process::exit(check_games(args.get(2).map(String::as_str).unwrap_or("games")));
    }
    let level = match std::env::var("WARPZONE_LOG").as_deref() {
        Ok("debug") => log::LevelFilter::Debug,
        Ok("warn") => log::LevelFilter::Warn,
        _ => log::LevelFilter::Info,
    };
    let _ = log::set_logger(Box::leak(Box::new(Logger(level))));
    log::set_max_level(level);
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var("WARPZONE_CONFIG").ok())
        .unwrap_or_else(|| "/config/server.toml".into());
    let cfg = match config::Config::load(std::path::Path::new(&path)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config: {e}");
            std::process::exit(2);
        }
    };
    faults::init(cfg.fault_reports.clone(), &cfg.public_url);
    if let Err(e) = std::fs::create_dir_all(&cfg.data_dir) {
        eprintln!("{}: {e}", cfg.data_dir.display());
        faults::report_now("cannot start: data_dir", &format!("{}: {e}", cfg.data_dir.display()));
        std::process::exit(2);
    }
    let key = load_key(&cfg.data_dir.join("server.key")).expect("server key");
    let conn = db::open(&cfg.data_dir.join("warpzone.db")).expect("database");
    let udp = relay::bind_udp(&cfg.udp_listen).unwrap_or_else(|e| {
        eprintln!("udp {}: {e}", cfg.udp_listen);
        faults::report_now("cannot start: udp_listen", &format!("udp {}: {e}", cfg.udp_listen));
        std::process::exit(2);
    });
    let http: SocketAddr = cfg.http_listen.parse().expect("http_listen must be ip:port");
    let state: AppState = Arc::new(Srv::new(cfg, conn, key));
    log::info!("warpzone-server {VERSION}: http {http}, udp {}, key {}", state.cfg.udp_listen, state.server_key_hex);
    prune_feedback(&state);
    hosted::init(&state);
    tokio::spawn(relay::run(state.relay.clone(), udp, state.clone()));
    tokio::spawn(sweeper(state.clone()));
    tokio::spawn(check_elsewhere(state.clone()));
    federation::init(&state);
    tokio::spawn(federation::run(state.clone()));
    tokio::spawn(ladder::run(state.clone()));
    tokio::spawn(releases::run(state.clone()));
    tokio::spawn(catalog::run(state.clone()));
    let listener = tokio::net::TcpListener::bind(http).await.expect("http listener");
    let app = router(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_clients_get_descriptors_they_can_read() {
        let v = serde_json::json!([{ "id": "g", "steamgriddb": 34237, "local_players": 4, "tier0": { "relaunch_linger": 120, "port": 1 }, "data": [{ "id": "rom", "optional": true, "fetch": [] }] }]);
        let ua = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(axum::http::header::USER_AGENT, v.parse().unwrap());
            h
        };
        assert_eq!(for_client(&ua("warpzone-core/0.1.1"), v.clone()), serde_json::json!([{ "id": "g", "tier0": { "port": 1 }, "data": [{ "id": "rom" }] }]));
        assert_eq!(
            for_client(&ua("warpzone-core/0.1.2"), v.clone()),
            serde_json::json!([{ "id": "g", "local_players": 4, "tier0": { "relaunch_linger": 120, "port": 1 }, "data": [{ "id": "rom", "optional": true }] }])
        );
        assert_eq!(for_client(&ua("warpzone-core/0.1.3"), v.clone()), v);
        let with_features = serde_json::json!({ "id": "g", "steamgriddb": 1, "features": { "warp": true } });
        assert_eq!(for_client(&ua("warpzone-core/0.1.11"), with_features.clone()), serde_json::json!({ "id": "g", "steamgriddb": 1 }));
        assert_eq!(for_client(&ua("warpzone-core/0.1.12"), with_features.clone()), with_features);
        assert_eq!(for_client(&ua("warpzone-core/0.2.0"), with_features.clone()), with_features);
        assert_eq!(for_client(&ua("Mozilla/5.0"), with_features.clone()), with_features);
        // Released clients up to 0.2.0 deny unknown top-level fields, so these two
        // would empty their game list.
        let new = serde_json::json!({ "id": "g", "features": { "warp": true }, "provenance": { "method": "fork" }, "achievements": [{ "id": "a" }] });
        assert_eq!(for_client(&ua("warpzone-core/0.2.0"), new.clone()), serde_json::json!({ "id": "g", "features": { "warp": true } }));
        assert_eq!(for_client(&ua("warpzone-core/0.1.11"), new.clone()), serde_json::json!({ "id": "g" }));
        assert_eq!(for_client(&ua("warpzone-core/0.2.1"), new.clone()), new);
        assert_eq!(for_client(&ua("Mozilla/5.0"), new.clone()), new);
        // Released clients up to 0.3.0 need install.github and deny `hosted`.
        let hosted = serde_json::json!({ "id": "g", "provenance": { "method": "fork" }, "install": { "hosted": true, "assets": {} } });
        let github = serde_json::json!({ "id": "g", "provenance": { "method": "fork" }, "install": { "github": "o/r", "assets": {} } });
        assert_eq!(for_client(&ua("warpzone-core/0.3.0"), hosted.clone()), serde_json::json!({ "id": "g", "provenance": { "method": "fork" } }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.0"), github.clone()), github);
        assert_eq!(for_client(&ua("warpzone-core/0.3.1"), hosted.clone()), hosted);
        // data.android_zip arrived with 0.3.6.
        let zip = serde_json::json!({ "id": "g", "data": [{ "id": "d", "android_zip": true }] });
        assert_eq!(for_client(&ua("warpzone-core/0.3.5"), zip.clone()), serde_json::json!({ "id": "g", "data": [{ "id": "d" }] }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.6"), zip.clone()), zip);
        // data.copy arrived with 0.3.28.
        let copy = serde_json::json!({ "id": "g", "data": [{ "id": "d", "copy": ["base/*.pk3"] }] });
        assert_eq!(for_client(&ua("warpzone-core/0.3.27"), copy.clone()), serde_json::json!({ "id": "g", "data": [{ "id": "d" }] }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.28"), copy.clone()), copy);
        // achievements.scope arrived with 0.3.35.
        let scoped = serde_json::json!({ "id": "g", "achievements": [{ "id": "a", "scope": "game" }], "data": [{ "id": "d", "copy": ["x"] }] });
        assert_eq!(
            for_client(&ua("warpzone-core/0.3.34"), scoped.clone()),
            serde_json::json!({ "id": "g", "achievements": [{ "id": "a" }], "data": [{ "id": "d", "copy": ["x"] }] })
        );
        assert_eq!(for_client(&ua("warpzone-core/0.3.35"), scoped.clone()), scoped);
        // achievements.goal and .series arrived with 0.3.92.
        let levels = serde_json::json!({ "id": "g", "achievements": [{ "id": "a", "goal": 10, "series": "wins" }] });
        assert_eq!(for_client(&ua("warpzone-core/0.3.91"), levels.clone()), serde_json::json!({ "id": "g", "achievements": [{ "id": "a" }] }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.92"), levels.clone()), levels);
        // replays (the game's own ending) arrived with 0.3.100.
        let ending = serde_json::json!({ "id": "g", "replays": { "extension": "wuselreplay" } });
        assert_eq!(for_client(&ua("warpzone-core/0.3.99"), ending.clone()), serde_json::json!({ "id": "g" }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.100"), ending.clone()), ending);
        // The list gets the same as one game (before 0.3.100 the steps for
        // 0.3.92 and 0.3.98 missed it).
        let list = serde_json::json!([ending.clone(), levels.clone()]);
        assert_eq!(for_client(&ua("warpzone-core/0.3.91"), list), serde_json::json!([{ "id": "g" }, { "id": "g", "achievements": [{ "id": "a" }] }]));
        // plays arrived with 0.3.83.
        let plays = serde_json::json!({ "id": "g", "plays": "Some Game" });
        assert_eq!(for_client(&ua("warpzone-core/0.3.82"), plays.clone()), serde_json::json!({ "id": "g" }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.83"), plays.clone()), plays);
        // Texts in several languages arrived with 0.3.87; the plain field stays.
        let texts = serde_json::json!({ "id": "g", "tagline": "A game", "tagline_i18n": { "en": "A game", "de": "Ein Spiel" }, "data": [{ "label": "L", "label_i18n": { "en": "L" } }] });
        assert_eq!(for_client(&ua("warpzone-core/0.3.86"), texts.clone()), serde_json::json!({ "id": "g", "tagline": "A game", "data": [{ "label": "L" }] }));
        assert_eq!(for_client(&ua("warpzone-core/0.3.87"), texts.clone()), texts);
    }

    #[test]
    fn old_clients_get_events_they_can_read() {
        let ua = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(axum::http::header::USER_AGENT, v.parse().unwrap());
            h
        };
        let polled = || EventsResponse {
            events: vec![
                EventEnvelope { seq: 1, event: ServerEvent::FriendAccepted { username: "a".into(), server: None } },
                EventEnvelope { seq: 2, event: ServerEvent::RoomClosed { room: "r".into() } },
                EventEnvelope { seq: 3, event: ServerEvent::FriendPresence { username: "a".into(), server: None, online: true, game: None, away: false } },
            ],
            next: 3,
        };
        let old = for_client_events(&ua("warpzone-core/0.2.0"), polled());
        assert_eq!((old.events.len(), old.events[0].seq, old.next), (1, 2, 3), "the cursor still moves past what was left out");
        assert_eq!(for_client_events(&ua("warpzone-core/0.2.1"), polled()).events.len(), 3);
        assert_eq!(for_client_events(&HeaderMap::new(), polled()).events.len(), 3);
    }
}
