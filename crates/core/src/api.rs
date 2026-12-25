//! Blocking HTTP client for the Warpzone API. Logs in with the device key on
//! first use and again whenever the server forgets the session (restart,
//! expiry). Every method maps to one route in `docs/api.md`.

use crate::identity::Identity;
use crate::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use warpzone_protocol::api::*;
use warpzone_protocol::descriptor::GameDescriptor;
use warpzone_protocol::mods::{Lockfile, Manifest};
use warpzone_protocol::sync::{BlobMeta, BlobWriteResponse, KvBatch, KvBatchResponse, SyncState};

pub struct Api {
    base: String,
    /// `base` first, then [`crate::FALLBACK_SERVERS`] when `base` is the default
    /// server; `active` is the one requests go to.
    bases: Vec<String>,
    active: std::sync::atomic::AtomicUsize,
    agent: ureq::Agent,
    identity: Arc<Identity>,
    token: Mutex<Option<String>>,
    info: Mutex<Option<ServerInfo>>,
    login: Mutex<Option<LoginResponse>>,
    /// Set for sessions on another server than the player's own: logging in
    /// there makes this device the guest `name@home` (docs/federation.md).
    home: Option<Arc<Api>>,
}

/// How long a replay transfer may take: the agent's 60 s are too short for the
/// largest ones on a slow line.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(20 * 60);

/// How long a transfer of `bytes` may take: the usual 60 s plus 1 s per
/// 128 KiB (1 Mbit/s), so big savegames finish on a slow phone connection
/// (2026-11-20: a 112 MB Horizon world).
pub fn transfer_time(bytes: u64) -> Duration {
    Duration::from_secs(60 + bytes / (128 * 1024))
}

fn net(e: ureq::Error) -> Error {
    Error::Network(e.to_string())
}

/// Why a request failed: `Unreachable` when it never got to the server (no
/// such host, connection refused, TLS), the only case worth trying the
/// server's other name for.
enum SendError {
    Unreachable(Error),
    Failed(Error),
}
use SendError::{Failed, Unreachable};

impl From<ureq::Error> for SendError {
    fn from(e: ureq::Error) -> SendError {
        use std::io::ErrorKind::{ConnectionRefused, HostUnreachable, NetworkUnreachable};
        let unreachable = match &e {
            ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Tls(_) | ureq::Error::Rustls(_) => true,
            ureq::Error::Timeout(t) => matches!(t, ureq::Timeout::Resolve | ureq::Timeout::Connect),
            ureq::Error::Io(io) => matches!(io.kind(), ConnectionRefused | HostUnreachable | NetworkUnreachable),
            _ => false,
        };
        if unreachable { Unreachable(net(e)) } else { Failed(net(e)) }
    }
}

impl From<Error> for SendError {
    fn from(e: Error) -> SendError {
        Failed(e)
    }
}

/// Percent-encode a query value.
pub fn qs(v: &str) -> String {
    let mut o = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

impl Api {
    pub fn new(base: &str, identity: Arc<Identity>) -> Api {
        let fallbacks = if base.trim_end_matches('/') == crate::DEFAULT_SERVER { crate::FALLBACK_SERVERS } else { &[] };
        Api::with_fallbacks(base, fallbacks, identity)
    }

    /// Like [`Api::new`], trying `fallbacks` in order when `base` cannot be reached.
    pub fn with_fallbacks(base: &str, fallbacks: &[&str], identity: Arc<Identity>) -> Api {
        let agent: ureq::Agent = crate::http_config()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .user_agent(format!("warpzone-core/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let base = base.trim_end_matches('/').to_string();
        let bases = std::iter::once(base.clone()).chain(fallbacks.iter().map(|s| s.trim_end_matches('/').to_string())).collect();
        Api { base, bases, active: 0.into(), agent, identity, token: Mutex::new(None), info: Mutex::new(None), login: Mutex::new(None), home: None }
    }

    /// A session on another server for a player whose account is at `home`.
    pub fn with_home(base: &str, identity: Arc<Identity>, home: Arc<Api>) -> Api {
        // Another server is never the default one's alias: no fallbacks.
        Api { home: Some(home), ..Api::with_fallbacks(base, &[], identity) }
    }

    /// The player's own server, for a session made with [`Api::with_home`].
    pub fn home(&self) -> Option<&Arc<Api>> {
        self.home.as_ref()
    }

    pub fn identity_shared(&self) -> Arc<Identity> {
        self.identity.clone()
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    fn url(&self, path: &str) -> String {
        let base = &self.bases[self.active.load(std::sync::atomic::Ordering::Relaxed).min(self.bases.len() - 1)];
        format!("{base}{}{path}", warpzone_protocol::API_PREFIX)
    }

    fn send(&self, method: &str, path: &str, body: Option<(&[u8], &str)>, auth: bool) -> Result<(u16, Vec<u8>)> {
        self.send_ext(method, path, body, &[], auth, 64 * 1024 * 1024)
    }

    /// `send` with extra request headers and a response size limit (sync
    /// blobs: PUT with `X-Sha256`, `X-Meta`, ...).
    fn send_ext(&self, method: &str, path: &str, body: Option<(&[u8], &str)>, headers: &[(&str, String)], auth: bool, limit: u64) -> Result<(u16, Vec<u8>)> {
        self.send_timed(method, path, body, headers, auth, limit, None)
    }

    /// `send_ext` with its own time limit instead of the agent's 60 s.
    fn send_timed(
        &self,
        method: &str,
        path: &str,
        body: Option<(&[u8], &str)>,
        headers: &[(&str, String)],
        auth: bool,
        limit: u64,
        timeout: Option<Duration>,
    ) -> Result<(u16, Vec<u8>)> {
        loop {
            let at = self.active.load(std::sync::atomic::Ordering::Relaxed);
            match self.send_once(method, path, body, headers, auth, limit, timeout) {
                // Nothing reached the server, so even a POST is safe to repeat
                // under the default server's other name (switching for good).
                Err(Unreachable(_)) if at + 1 < self.bases.len() => {
                    let _ = self.active.compare_exchange(at, at + 1, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed);
                }
                Err(Unreachable(e)) => return Err(e),
                Err(Failed(e)) => return Err(e),
                Ok(r) => return Ok(r),
            }
        }
    }

    fn send_once(
        &self,
        method: &str,
        path: &str,
        body: Option<(&[u8], &str)>,
        headers: &[(&str, String)],
        auth: bool,
        limit: u64,
        timeout: Option<Duration>,
    ) -> std::result::Result<(u16, Vec<u8>), SendError> {
        let url = self.url(path);
        let token = if auth { Some(self.token().map_err(SendError::from)?) } else { None };
        let run = |token: &Option<String>| -> std::result::Result<(u16, Vec<u8>), SendError> {
            let mut resp = match method {
                "GET" | "DELETE" => {
                    let mut r = if method == "GET" { self.agent.get(&url) } else { self.agent.delete(&url) };
                    if let Some(t) = token {
                        r = r.header("Authorization", format!("Bearer {t}"));
                    }
                    for (k, v) in headers {
                        r = r.header(*k, v);
                    }
                    r.call().map_err(SendError::from)?
                }
                _ => {
                    let mut r = if method == "PUT" { self.agent.put(&url) } else { self.agent.post(&url) };
                    if timeout.is_some() {
                        r = r.config().timeout_global(timeout).build();
                    }
                    if let Some(t) = token {
                        r = r.header("Authorization", format!("Bearer {t}"));
                    }
                    for (k, v) in headers {
                        r = r.header(*k, v);
                    }
                    match body {
                        Some((b, ct)) => r.header("Content-Type", ct).send(b).map_err(SendError::from)?,
                        None => r.send_empty().map_err(SendError::from)?,
                    }
                }
            };
            let status = resp.status().as_u16();
            let bytes = resp.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| Failed(net(e)))?;
            Ok((status, bytes))
        };
        let (status, bytes) = run(&token)?;
        if status == 401 && auth {
            // Session gone (server restart): log in again once.
            *self.token.lock().unwrap() = None;
            let token = Some(self.token().map_err(SendError::from)?);
            return run(&token);
        }
        Ok((status, bytes))
    }

    fn decode<T: DeserializeOwned>(status: u16, bytes: &[u8]) -> Result<T> {
        if (200..300).contains(&status) {
            serde_json::from_slice(bytes).map_err(|e| Error::Other(format!("bad response: {e}")))
        } else {
            match serde_json::from_slice::<ErrorBody>(bytes) {
                Ok(e) => Err(Error::Api { status, code: e.error, message: e.message, room: e.room }),
                Err(_) => Err(Error::Api { status, code: "http".into(), message: format!("HTTP {status}"), room: None }),
            }
        }
    }

    /// Unauthenticated GET.
    pub fn get_public<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (s, b) = self.send("GET", path, None, false)?;
        Self::decode(s, &b)
    }

    /// Unauthenticated GET of raw bytes (images), at most `limit` of them.
    pub fn get_bytes_public(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let (s, b) = self.send_ext("GET", path, None, &[], false, limit)?;
        if (200..300).contains(&s) { Ok(b) } else { Self::decode::<serde_json::Value>(s, &b).map(|_| Vec::new()) }
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (s, b) = self.send("GET", path, None, true)?;
        Self::decode(s, &b)
    }

    pub fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        let json = serde_json::to_vec(body).expect("serialisable");
        let (s, b) = self.send("POST", path, Some((&json, "application/json")), true)?;
        Self::decode(s, &b)
    }

    fn post_public<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        let json = serde_json::to_vec(body).expect("serialisable");
        let (s, b) = self.send("POST", path, Some((&json, "application/json")), false)?;
        Self::decode(s, &b)
    }

    pub fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        let json = serde_json::to_vec(body).expect("serialisable");
        let (s, b) = self.send("PUT", path, Some((&json, "application/json")), true)?;
        Self::decode(s, &b)
    }

    /// `PUT` without a body.
    pub fn put_empty<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (s, b) = self.send("PUT", path, None, true)?;
        Self::decode(s, &b)
    }

    /// `POST` with a body that is not JSON.
    pub fn post_raw<T: DeserializeOwned>(&self, path: &str, body: &[u8], content_type: &str) -> Result<T> {
        let (s, b) = self.send("POST", path, Some((body, content_type)), true)?;
        Self::decode(s, &b)
    }

    /// `PUT` with a body that is not JSON.
    pub fn put_raw<T: DeserializeOwned>(&self, path: &str, body: &[u8], content_type: &str) -> Result<T> {
        let (s, b) = self.send("PUT", path, Some((body, content_type)), true)?;
        Self::decode(s, &b)
    }

    pub fn delete<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (s, b) = self.send("DELETE", path, None, true)?;
        Self::decode(s, &b)
    }

    // ------------------------------------------------------------ session

    pub fn info(&self) -> Result<ServerInfo> {
        if let Some(i) = self.info.lock().unwrap().clone() {
            return Ok(i);
        }
        let i: ServerInfo = self.get_public("/info")?;
        *self.info.lock().unwrap() = Some(i.clone());
        Ok(i)
    }

    /// `GET /info` again, not the copy from before (whether the beta key
    /// that was just entered counts: [`ServerInfo::beta`]).
    pub fn fresh_info(&self) -> Result<ServerInfo> {
        let i: ServerInfo = self.get_public("/info")?;
        *self.info.lock().unwrap() = Some(i.clone());
        Ok(i)
    }

    /// Log in (challenge → signature → token).
    pub fn login(&self) -> Result<LoginResponse> {
        let info = self.info()?;
        // Before signing anything for a server that is not the player's own:
        // it must prove the key it names (else a hostile server could pass
        // on the home server's challenge and log in there as this player).
        if self.home.is_some() {
            crate::federation::check_server_key(self, &info.server_key)?;
        }
        crate::federation::check_pin(self)?;
        let key = self.identity.public_hex();
        let ch: ChallengeResponse = self.post_public("/auth/challenge", &ChallengeRequest { key: key.clone() })?;
        let sig = self.identity.sign(&login_message(&info.server_key, &ch.nonce));
        let mut resp: LoginResponse = self.post_public("/auth/login", &LoginRequest { key, nonce: ch.nonce, signature: hex::encode(sig) })?;
        *self.token.lock().unwrap() = Some(resp.token.clone());
        // On another server: become (or renew) the guest account there.
        if let Some(home) = &self.home
            && resp.account.as_ref().is_none_or(|a| a.username.contains('@'))
        {
            match crate::federation::guest_login(self, home, &info.server_key) {
                Ok(a) => resp.account = Some(a),
                Err(e) if resp.account.is_none() => return Err(e),
                Err(e) => log::warn!("renewing the guest account at {}: {e}", self.base),
            }
        }
        *self.login.lock().unwrap() = Some(resp.clone());
        Ok(resp)
    }

    fn token(&self) -> Result<String> {
        if let Some(t) = self.token.lock().unwrap().clone() {
            return Ok(t);
        }
        Ok(self.login()?.token)
    }

    /// The account of this device as of the last login (`None` = no username yet).
    pub fn account(&self) -> Option<Account> {
        self.login.lock().unwrap().as_ref().and_then(|l| l.account.clone())
    }

    pub fn roles(&self) -> Vec<String> {
        self.login.lock().unwrap().as_ref().map(|l| l.roles.clone()).unwrap_or_default()
    }

    pub fn register(&self, username: &str) -> Result<Account> {
        let a: Account = self.post("/accounts", &RegisterRequest { username: username.into() })?;
        if let Some(l) = self.login.lock().unwrap().as_mut() {
            l.account = Some(a.clone());
        }
        Ok(a)
    }

    /// Another name for this device's account (ratings, friends and data stay).
    pub fn rename(&self, username: &str) -> Result<Account> {
        let a: Account = self.post("/accounts/me/rename", &RegisterRequest { username: username.into() })?;
        if let Some(l) = self.login.lock().unwrap().as_mut() {
            l.account = Some(a.clone());
        }
        Ok(a)
    }

    pub fn link_code(&self) -> Result<LinkCodeResponse> {
        self.post("/accounts/me/link-code", &serde_json::json!({}))
    }

    pub fn link(&self, code: &str) -> Result<Account> {
        let a: Account = self.post("/accounts/link", &LinkRequest { code: code.into() })?;
        if let Some(l) = self.login.lock().unwrap().as_mut() {
            l.account = Some(a.clone());
        }
        Ok(a)
    }

    pub fn delete_account(&self) -> Result<serde_json::Value> {
        self.delete("/accounts/me")
    }

    /// The device keys of this account.
    pub fn keys(&self) -> Result<Vec<DeviceKey>> {
        self.get("/accounts/me/keys")
    }

    /// Remove another device key from this account.
    pub fn remove_key(&self, key: &str) -> Result<serde_json::Value> {
        self.delete(&format!("/accounts/me/keys/{}", qs(key)))
    }

    pub fn profile(&self, username: &str) -> Result<Profile> {
        self.get_public(&format!("/accounts/{}", qs(username)))
    }

    // ------------------------------------------------------------ catalog

    pub fn games(&self) -> Result<Vec<GameDescriptor>> {
        self.descriptors("/games")
    }

    pub fn game(&self, id: &str) -> Result<GameDescriptor> {
        self.descriptors(&format!("/games/{}", qs(id)))
    }

    /// Descriptors with their texts' languages put back from the `_i18n` maps.
    fn descriptors<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let mut v: serde_json::Value = self.get_public(path)?;
        warpzone_protocol::text::from_wire(&mut v);
        serde_json::from_value(v).map_err(|e| Error::Other(format!("bad response: {e}")))
    }

    /// `id = "launcher"` for the launcher itself. The newest release that has
    /// a build for this platform (0.3.89; an older server ignores `platform`
    /// and answers the newest).
    pub fn release(&self, id: &str) -> Result<ReleaseInfo> {
        self.get_public(&format!("/games/{}/release?platform={}", qs(id), crate::install::platform()))
    }

    /// One exact version of a hosted game (a server only knows hosted ones).
    pub fn release_version(&self, id: &str, version: &str) -> Result<ReleaseInfo> {
        self.get_public(&format!("/games/{}/releases/{}", qs(id), qs(version)))
    }

    /// Every hosted release of a game, newest first, with its rules number and
    /// whether its files are still kept (`GET /games/{id}/releases`).
    pub fn releases(&self, id: &str) -> Result<Vec<warpzone_protocol::api::ReleaseEntry>> {
        self.get_public(&format!("/games/{}/releases", qs(id)))
    }

    /// The newest release of `id` with rules number `rules` whose files can
    /// still be downloaded, if the server keeps one.
    pub fn release_for_rules(&self, id: &str, rules: &str) -> Result<Option<warpzone_protocol::api::ReleaseEntry>> {
        Ok(self.releases(id)?.into_iter().find(|r| r.kept && r.rules.iter().any(|x| x == rules)))
    }

    pub fn changelog(&self, id: &str) -> Result<Vec<ChangelogEntry>> {
        self.get_public(&format!("/games/{}/changelog", qs(id)))
    }

    /// What changed since `current`, and whether an update exists.
    pub fn updates(&self, id: &str, current: &str) -> Result<UpdateInfo> {
        self.get_public(&format!("/games/{}/updates?current={}", qs(id), qs(current)))
    }

    // ------------------------------------------------------------ rooms

    fn rooms_query(game: Option<&str>, has_space: bool, friends: bool) -> String {
        let mut q = String::from("/rooms?");
        if let Some(g) = game {
            q.push_str(&format!("game={}&", qs(g)));
        }
        if has_space {
            q.push_str("has_space=true&");
        }
        if friends {
            q.push_str("friends=true&");
        }
        // Also other servers' rooms (`RoomInfo::server`); old servers ignore it.
        q.push_str("federated=true");
        q
    }

    /// Public rooms. Needs no login, so it also works without an account; for
    /// friends-only rooms as well see [`Api::rooms_with_friends`].
    pub fn rooms(&self, game: Option<&str>, has_space: bool) -> Result<Vec<RoomInfo>> {
        self.get_public(&Self::rooms_query(game, has_space, false))
    }

    /// [`Api::rooms`] plus the friends-only rooms of this account's friends and
    /// its own (`?friends=true`). Needs an account: fails with `needs_account`
    /// for a device that has no username yet. Older servers ignore the parameter.
    pub fn rooms_with_friends(&self, game: Option<&str>, has_space: bool) -> Result<Vec<RoomInfo>> {
        self.get(&Self::rooms_query(game, has_space, true))
    }

    pub fn room(&self, id: &str, secret: Option<&str>) -> Result<RoomInfo> {
        match secret {
            Some(s) => self.get(&format!("/rooms/{}?s={}", qs(id), qs(s))),
            None => self.get(&format!("/rooms/{}", qs(id))),
        }
    }

    pub fn create_room(&self, req: &CreateRoom) -> Result<CreatedRoom> {
        self.post("/rooms", req)
    }

    pub fn join_room(&self, id: &str, req: &JoinRequest) -> Result<JoinResponse> {
        self.post(&format!("/rooms/{}/join", qs(id)), req)
    }

    /// Watch a room (`spectators` allows it): [`Api::join_room`] with the
    /// spectator role. Spectators bring no local players.
    pub fn watch_room(&self, id: &str, code: Option<&str>, invite: Option<&str>, candidates: Vec<String>) -> Result<JoinResponse> {
        let req = JoinRequest { code: code.map(String::from), invite: invite.map(String::from), candidates, role: JoinRole::Spectator, ..Default::default() };
        self.join_room(id, &req)
    }

    pub fn join_code(&self, code: &str, candidates: Vec<String>) -> Result<JoinResponse> {
        self.post("/join", &JoinByCode { code: code.into(), candidates, local_players: Vec::new(), ..Default::default() })
    }

    /// `join_code` with every field (local players).
    pub fn join_by_code(&self, req: &JoinByCode) -> Result<JoinResponse> {
        self.post("/join", req)
    }

    pub fn decide_knock(&self, room: &str, knock: &str, accept: bool) -> Result<serde_json::Value> {
        self.post(&format!("/rooms/{}/knocks/{}", qs(room), qs(knock)), &KnockDecision { accept })
    }

    pub fn heartbeat(&self, room: &str, hb: &Heartbeat) -> Result<RoomInfo> {
        self.post(&format!("/rooms/{}/heartbeat", qs(room)), hb)
    }

    /// Name this device's further local players again in a room it is in
    /// (`local_players_update` servers); replaces the list.
    pub fn update_local_players(&self, room: &str, local_players: Vec<LocalPlayer>) -> Result<RoomInfo> {
        self.post(&format!("/rooms/{}/local_players", qs(room)), &LocalPlayersUpdate { local_players })
    }

    pub fn update_candidates(&self, room: &str, candidates: Vec<String>) -> Result<serde_json::Value> {
        self.post(&format!("/rooms/{}/candidates", qs(room)), &Candidates { candidates })
    }

    pub fn leave_room(&self, room: &str) -> Result<serde_json::Value> {
        self.post(&format!("/rooms/{}/leave", qs(room)), &serde_json::json!({}))
    }

    pub fn close_room(&self, room: &str) -> Result<serde_json::Value> {
        self.delete(&format!("/rooms/{}", qs(room)))
    }

    pub fn kick(&self, room: &str, account: i64, ban: bool) -> Result<serde_json::Value> {
        self.post(&format!("/rooms/{}/kick", qs(room)), &Kick { account, ban })
    }

    /// Long poll; returns after an event or `timeout_s` seconds.
    pub fn events(&self, after: u64, timeout_s: u64) -> Result<EventsResponse> {
        self.get(&format!("/events?after={after}&timeout={timeout_s}"))
    }

    // ------------------------------------------------------------ ladder & boards

    pub fn queue_join(&self, req: &QueueJoin) -> Result<QueueStatus> {
        self.post("/ladder/queue", req)
    }

    pub fn queue_status(&self) -> Result<QueueStatus> {
        self.get("/ladder/queue")
    }

    pub fn queue_leave(&self) -> Result<QueueStatus> {
        self.delete("/ladder/queue")
    }

    pub fn report_match(&self, id: &str, r: &MatchReport) -> Result<MatchInfo> {
        self.post(&format!("/matches/{}/report", qs(id)), r)
    }

    pub fn match_info(&self, id: &str) -> Result<MatchInfo> {
        self.get_public(&format!("/matches/{}", qs(id)))
    }

    pub fn standings(&self, game: &str, queue: &str, season: Option<&str>) -> Result<StandingsResponse> {
        let s = season.map(|s| format!("?season={}", qs(s))).unwrap_or_default();
        self.get_public(&format!("/games/{}/ladder/{}{s}", qs(game), qs(queue)))
    }

    pub fn submit_score(&self, game: &str, board: &str, s: &ScoreSubmit) -> Result<ScoreSubmitted> {
        self.post(&format!("/games/{}/boards/{}/scores", qs(game), qs(board)), s)
    }

    /// Top 100 of a board (`<family>.<key>` in a `per_key` family). Logged in
    /// with a username, `me` holds the own best and rank.
    pub fn board(&self, game: &str, board: &str, ruleset: &str, season: &str) -> Result<BoardResponse> {
        let path = format!("/games/{}/boards/{}?ruleset={}&season={}", qs(game), qs(board), qs(ruleset), qs(season));
        if self.account().is_some() { self.get(&path) } else { self.get_public(&path) }
    }

    /// The boards of a `per_key` family that have scores, most players first.
    pub fn board_keys(&self, game: &str, family: &str, ruleset: &str, season: &str, limit: u32) -> Result<BoardKeys> {
        self.get_public(&format!("/games/{}/boards/{}/keys?ruleset={}&season={}&limit={limit}", qs(game), qs(family), qs(ruleset), qs(season)))
    }

    // ------------------------------------------------------------ mods

    pub fn mods(&self, game: &str, category: Option<&str>, query: Option<&str>) -> Result<Vec<ModSummary>> {
        let mut q = format!("/games/{}/mods?", qs(game));
        if let Some(c) = category {
            q.push_str(&format!("category={}&", qs(c)));
        }
        if let Some(s) = query {
            q.push_str(&format!("q={}", qs(s)));
        }
        self.get_public(&q)
    }

    /// Mod details; authenticated, so authors and staff also see pending versions.
    pub fn mod_detail(&self, game: &str, name: &str) -> Result<ModDetail> {
        self.get(&format!("/games/{}/mods/{}", qs(game), qs(name)))
    }

    /// Authenticated when this identity has an account, so an author's own
    /// pending versions resolve too. A fresh `Api` (the CLI, wz_mods_add) logs
    /// in first to find that out; on another server, or when the login fails,
    /// the resolve goes out anonymously.
    pub fn resolve(&self, game: &str, game_version: &str, mods: Vec<String>) -> Result<Lockfile> {
        let (path, req) = (format!("/games/{}/mods/resolve", qs(game)), ResolveRequest { game_version: game_version.into(), mods });
        if self.home.is_none() && self.login.lock().unwrap().is_none() {
            let _ = self.login();
        }
        if self.account().is_some() { self.post(&path, &req) } else { self.post_public(&path, &req) }
    }

    /// This account's own mods in `game`, every version with its state
    /// (pending, approved, rejected, hidden).
    pub fn my_mods(&self, game: &str) -> Result<Vec<ModDetail>> {
        self.get(&format!("/accounts/me/mods?game={}", qs(game)))
    }

    pub fn lockfile(&self, game: &str, hash: &str) -> Result<Lockfile> {
        self.get_public(&format!("/games/{}/lockfiles/{}", qs(game), qs(hash)))
    }

    pub fn put_lockfile(&self, lock: &Lockfile) -> Result<Lockfile> {
        self.post(&format!("/games/{}/lockfiles", qs(&lock.game)), lock)
    }

    /// Upload a mod version (goes to the moderation queue).
    pub fn upload_mod(&self, game: &str, manifest: &Manifest, archive: &Path) -> Result<Uploaded> {
        let data = std::fs::read(archive)?;
        let boundary = format!("warpzone{}", hex::encode(rand::random::<[u8; 12]>()));
        let filename: String =
            archive.file_name().and_then(|f| f.to_str()).unwrap_or("mod.zip").chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
        let mut body = Vec::with_capacity(data.len() + 1024);
        write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"manifest\"\r\nContent-Type: application/json\r\n\r\n")?;
        body.extend_from_slice(&serde_json::to_vec(manifest).unwrap());
        write!(
            body,
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"archive\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )?;
        body.extend_from_slice(&data);
        write!(body, "\r\n--{boundary}--\r\n")?;
        let ct = format!("multipart/form-data; boundary={boundary}");
        let (s, b) = self.send("POST", &format!("/games/{}/mods", qs(game)), Some((&body, &ct)), true)?;
        Self::decode(s, &b)
    }

    /// Download a mod archive to `dest`, verifying its SHA-256. Returns its size.
    pub fn download_mod(&self, game: &str, name: &str, version: &str, sha256: &str, dest: &Path) -> Result<u64> {
        let url = self.url(&format!("/games/{}/mods/{}/{}/download", qs(game), qs(name), qs(version)));
        let mut req = self.agent.get(&url);
        if let Some(t) = self.token.lock().unwrap().clone() {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let mut resp = req.call().map_err(net)?;
        let status = resp.status().as_u16();
        if status != 200 {
            let b = resp.body_mut().read_to_vec().unwrap_or_default();
            return Self::decode::<serde_json::Value>(status, &b).map(|_| 0);
        }
        download_verified(resp.body_mut().with_config().limit(u64::MAX).reader(), sha256, dest)
    }

    pub fn report(&self, r: &ReportRequest) -> Result<serde_json::Value> {
        self.post("/reports", r)
    }

    /// Needs no account: a crashed game may never have logged in.
    pub fn feedback(&self, r: &FeedbackRequest) -> Result<FeedbackResponse> {
        self.post_public("/feedback", r)
    }

    pub fn feedback_list(&self, game: Option<&str>) -> Result<Vec<FeedbackEntry>> {
        self.get(&game.map(|g| format!("/moderation/feedback?game={}", qs(g))).unwrap_or_else(|| "/moderation/feedback".into()))
    }

    // ------------------------------------------------------------ moderation

    pub fn moderation_queue(&self) -> Result<ModerationQueue> {
        self.get("/moderation/queue")
    }

    pub fn decide(&self, game: &str, name: &str, version: &str, decision: &str, reason: Option<&str>) -> Result<serde_json::Value> {
        self.post(
            &format!("/moderation/mods/{}/{}/{}", qs(game), qs(name), qs(version)),
            &Decision { decision: decision.into(), reason: reason.map(String::from) },
        )
    }

    pub fn note(&self, game: &str, name: &str, version: &str, text: &str) -> Result<serde_json::Value> {
        self.post("/moderation/notes", &NoteRequest { game: game.into(), name: name.into(), version: version.into(), text: text.into() })
    }

    pub fn close_report(&self, id: i64) -> Result<serde_json::Value> {
        self.post(&format!("/moderation/reports/{id}/close"), &serde_json::json!({}))
    }

    // ------------------------------------------------------------ friends

    /// Friends with presence, requests both ways, blocks, `appear_offline`.
    pub fn friends(&self) -> Result<FriendList> {
        self.get("/friends")
    }

    /// Ask to be friends with `username`.
    pub fn friend_request(&self, username: &str) -> Result<FriendRequestSent> {
        self.post("/friends/requests", &SendFriendRequest { username: Some(username.into()), code: None })
    }

    /// Ask to be friends with the owner of a friend code.
    pub fn friend_request_by_code(&self, code: &str) -> Result<FriendRequestSent> {
        self.post("/friends/requests", &SendFriendRequest { username: None, code: Some(code.into()) })
    }

    /// Answer a request: the recipient accepts or declines, the sender can only
    /// withdraw (`accept = false`).
    pub fn answer_friend_request(&self, id: i64, accept: bool) -> Result<serde_json::Value> {
        self.post(&format!("/friends/requests/{id}"), &FriendDecision { accept })
    }

    pub fn remove_friend(&self, username: &str) -> Result<serde_json::Value> {
        self.delete(&format!("/friends/{}", qs(username)))
    }

    /// Block a player. Also ends a friendship and removes pending requests.
    pub fn block(&self, username: &str) -> Result<serde_json::Value> {
        self.put_empty(&format!("/blocks/{}", qs(username)))
    }

    pub fn unblock(&self, username: &str) -> Result<serde_json::Value> {
        self.delete(&format!("/blocks/{}", qs(username)))
    }

    pub fn friend_code(&self) -> Result<FriendCode> {
        self.get("/accounts/me/friend-code")
    }

    /// A new friend code; the old one stops working.
    pub fn rotate_friend_code(&self) -> Result<FriendCode> {
        self.post("/accounts/me/friend-code", &serde_json::json!({}))
    }

    /// Say what friends see. `game: None` means not playing anything.
    pub fn set_presence(&self, update: &PresenceUpdate) -> Result<serde_json::Value> {
        self.put("/presence", update)
    }

    // ------------------------------------------------------------ online party

    /// The caller's online party, if any (2026-11-17).
    pub fn party(&self) -> Result<Option<PartyInfo>> {
        self.get("/party")
    }

    /// Ask a friend into the party (made when there is none).
    pub fn party_invite(&self, username: &str) -> Result<PartyInfo> {
        self.post("/party/invite", &PartyInviteRequest { username: username.into() })
    }

    pub fn party_join(&self, id: &str) -> Result<PartyInfo> {
        self.post(&format!("/party/{id}/join"), &serde_json::json!({}))
    }

    pub fn party_decline(&self, id: &str) -> Result<serde_json::Value> {
        self.post(&format!("/party/{id}/decline"), &serde_json::json!({}))
    }

    /// Leave the party (`None`), or as its leader take `username` out.
    pub fn party_leave(&self, username: Option<&str>) -> Result<serde_json::Value> {
        self.post("/party/leave", &PartyLeave { username: username.map(String::from) })
    }

    /// What this device brings: its players and the games it can play.
    pub fn party_update(&self, u: &PartyUpdate) -> Result<PartyInfo> {
        self.put("/party/me", u)
    }

    /// The leader starts `game`: the next room it hosts for it goes to the others.
    pub fn party_start(&self, s: &PartyStart) -> Result<serde_json::Value> {
        self.post("/party/start", s)
    }

    // ------------------------------------------------------------ achievements

    /// Report an unlock (idempotent, the earliest time wins). Games use
    /// [`crate::achievements::Store`], which also works offline.
    pub fn unlock_achievement(&self, game: &str, unlock: &AchievementUnlock) -> Result<AchievementEntry> {
        self.post(&format!("/games/{}/achievements", qs(game)), unlock)
    }

    /// What a player unlocked; public, like a profile.
    pub fn achievements(&self, username: &str, game: Option<&str>) -> Result<AccountAchievements> {
        let q = game.map(|g| format!("?game={}", qs(g))).unwrap_or_default();
        self.get_public(&format!("/accounts/{}/achievements{q}", qs(username)))
    }

    /// How many players earned each of a game's achievements (rarity); public.
    pub fn achievement_stats(&self, game: &str) -> Result<AchievementStats> {
        self.get_public(&format!("/games/{}/achievements/stats", qs(game)))
    }

    /// The up to five earned achievements this account shows on its profile.
    pub fn set_achievement_showcase(&self, showcase: &AchievementShowcase) -> Result<AchievementShowcase> {
        self.put("/accounts/me/achievements/showcase", showcase)
    }

    // ------------------------------------------------------------ replays

    /// Upload a `.wzreplay` file. `duration_ticks`: a header is written before
    /// the game ends, so the length comes with the upload.
    pub fn upload_replay(&self, game: &str, file: &Path, duration_ticks: u64) -> Result<ReplayInfo> {
        self.upload_replay_won(game, file, duration_ticks, &[])
    }

    /// [`Self::upload_replay`] naming the winning seats (0.3.94), which lists
    /// of replays show. A rated ladder match's replay takes its result instead.
    pub fn upload_replay_won(&self, game: &str, file: &Path, duration_ticks: u64, winner: &[u32]) -> Result<ReplayInfo> {
        let size = std::fs::metadata(file)?.len();
        let max = self.info()?.limits.max_match_replay_kb * 1024;
        if max > 0 && size > max {
            return Err(Error::Other(format!("this replay has {} KiB; the server takes {} KiB", size / 1024, max / 1024)));
        }
        let data = std::fs::read(file)?;
        let mut path = format!("/games/{}/replays?duration_ticks={duration_ticks}", qs(game));
        if !winner.is_empty() {
            path.push_str("&winner=");
            path.push_str(&winner.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
        }
        let (s, b) = self.send_timed("POST", &path, Some((&data, "application/octet-stream")), &[], true, 1024 * 1024, Some(TRANSFER_TIMEOUT))?;
        Self::decode(s, &b)
    }

    /// One page of a game's replays, newest first: this account's plus public
    /// ranked ones. `before`: the `created` of the last one of the page before.
    pub fn replays(&self, game: &str, before: Option<i64>, limit: Option<u32>) -> Result<Vec<ReplayInfo>> {
        let mut q = format!("/games/{}/replays?", qs(game));
        if let Some(b) = before {
            q.push_str(&format!("before={b}&"));
        }
        if let Some(l) = limit {
            q.push_str(&format!("limit={l}"));
        }
        self.get(&q)
    }

    fn replay_query(token: Option<&str>) -> String {
        token.map(|t| format!("?token={}", qs(t))).unwrap_or_default()
    }

    /// A replay's metadata. With a share token no login is needed, and none is
    /// made: a link works for anybody.
    pub fn replay(&self, id: &str, token: Option<&str>) -> Result<ReplayInfo> {
        let path = format!("/replays/{}{}", qs(id), Self::replay_query(token));
        if token.is_some() { self.get_public(&path) } else { self.get(&path) }
    }

    /// Download a replay to `dest`, checking the hash the server states.
    /// Returns its size. Ranked replays and share links need no login.
    pub fn download_replay(&self, id: &str, token: Option<&str>, dest: &Path) -> Result<u64> {
        let url = self.url(&format!("/replays/{}/file{}", qs(id), Self::replay_query(token)));
        let call = |bearer: Option<&str>| {
            let mut r = self.agent.get(&url).config().timeout_global(Some(TRANSFER_TIMEOUT)).build();
            if let Some(t) = bearer {
                r = r.header("Authorization", format!("Bearer {t}"));
            }
            r.call().map_err(net)
        };
        let mut resp = match token {
            Some(_) => call(None)?,
            None => {
                let first = self.token()?;
                let resp = call(Some(&first))?;
                if resp.status().as_u16() == 401 {
                    *self.token.lock().unwrap() = None;
                    call(Some(&self.token()?))?
                } else {
                    resp
                }
            }
        };
        let status = resp.status().as_u16();
        if status != 200 {
            let b = resp.body_mut().read_to_vec().unwrap_or_default();
            return Self::decode::<serde_json::Value>(status, &b).map(|_| 0);
        }
        let want = resp.headers().get("x-warpzone-sha256").and_then(|v| v.to_str().ok()).map(String::from);
        let (hash, size) = copy_hashing(&mut resp.body_mut().with_config().limit(u64::MAX).reader(), dest, &mut |_| {})?;
        if want.is_some_and(|w| !w.eq_ignore_ascii_case(&hash)) {
            let _ = std::fs::remove_file(dest);
            return Err(Error::Other(format!("checksum mismatch for {}", dest.display())));
        }
        Ok(size)
    }

    /// Create the share token of a replay, or return the one it has.
    pub fn share_replay(&self, id: &str) -> Result<ReplayShare> {
        self.post(&format!("/replays/{}/share", qs(id)), &ReplayShareRequest { revoke: false })
    }

    /// Revoke the share token: links with it stop working.
    pub fn unshare_replay(&self, id: &str) -> Result<ReplayShare> {
        self.post(&format!("/replays/{}/share", qs(id)), &ReplayShareRequest { revoke: true })
    }

    /// Delete a replay from the server (its uploader, or a moderator).
    pub fn delete_replay(&self, id: &str) -> Result<serde_json::Value> {
        self.delete(&format!("/replays/{}", qs(id)))
    }

    // ------------------------------------------------------------ sync

    /// Entries changed after `since` and every blob (`warpzone_core::sync`
    /// drives this; games use that).
    pub fn sync_state(&self, game: &str, since: u64) -> Result<SyncState> {
        self.get(&format!("/sync/{}?since={since}", qs(game)))
    }

    pub fn sync_kv(&self, game: &str, batch: &KvBatch) -> Result<KvBatchResponse> {
        self.post(&format!("/sync/{}/kv", qs(game)), batch)
    }

    /// Upload a blob. `base_rev`: the revision of the blob this one replaces
    /// (0 = new); `force` overwrites whatever the server has.
    pub fn sync_put_blob(
        &self,
        game: &str,
        name: &str,
        data: &[u8],
        meta: &BlobMeta,
        base_rev: u64,
        force: bool,
        device: Option<&str>,
    ) -> Result<BlobWriteResponse> {
        use sha2::{Digest, Sha256};
        let meta = warpzone_protocol::sync::ascii_json(&serde_json::to_value(meta).expect("serialisable"));
        let mut headers = vec![
            (warpzone_protocol::sync::HEADER_SHA256, hex::encode(Sha256::digest(data))),
            (warpzone_protocol::sync::HEADER_META, meta),
            (warpzone_protocol::sync::HEADER_BASE_REV, base_rev.to_string()),
        ];
        if force {
            headers.push((warpzone_protocol::sync::HEADER_FORCE, "1".into()));
        }
        if let Some(d) = device.and_then(header_safe) {
            headers.push((warpzone_protocol::sync::HEADER_DEVICE, d));
        }
        let (s, b) = self.send_timed(
            "PUT",
            &format!("/sync/{}/blobs/{}", qs(game), qs(name)),
            Some((data, "application/octet-stream")),
            &headers,
            true,
            1024 * 1024,
            Some(transfer_time(data.len() as u64)),
        )?;
        Self::decode(s, &b)
    }

    /// Download a blob to `dest`, verifying its SHA-256. Returns its size.
    /// Allowed the agent's 60 s; [`Api::sync_get_blob_sized`] for big ones.
    pub fn sync_get_blob(&self, game: &str, name: &str, sha256: &str, dest: &Path) -> Result<u64> {
        self.sync_get_blob_sized(game, name, sha256, 0, dest)
    }

    /// [`Api::sync_get_blob`] with the time a blob of `size` bytes needs
    /// ([`transfer_time`]): a 112 MB world does not arrive in 60 s on a phone.
    pub fn sync_get_blob_sized(&self, game: &str, name: &str, sha256: &str, size: u64, dest: &Path) -> Result<u64> {
        let url = self.url(&format!("/sync/{}/blobs/{}", qs(game), qs(name)));
        let get = |token: &str| {
            self.agent.get(&url).config().timeout_global(Some(transfer_time(size))).build().header("Authorization", format!("Bearer {token}")).call()
        };
        let token = self.token()?;
        let mut resp = get(&token).map_err(net)?;
        if resp.status().as_u16() == 401 {
            *self.token.lock().unwrap() = None;
            let token = self.token()?;
            resp = get(&token).map_err(net)?;
        }
        let status = resp.status().as_u16();
        if status != 200 {
            let b = resp.body_mut().read_to_vec().unwrap_or_default();
            return Self::decode::<serde_json::Value>(status, &b).map(|_| 0);
        }
        download_verified(resp.body_mut().with_config().limit(u64::MAX).reader(), sha256, dest)
    }

    /// Delete a blob. `base_rev`: only if the server still has that
    /// revision (else a conflict); `None` deletes whatever is there.
    pub fn sync_delete_blob(&self, game: &str, name: &str, base_rev: Option<u64>) -> Result<BlobWriteResponse> {
        let headers: Vec<(&str, String)> = base_rev.map(|r| (warpzone_protocol::sync::HEADER_BASE_REV, r.to_string())).into_iter().collect();
        let (s, b) = self.send_ext("DELETE", &format!("/sync/{}/blobs/{}", qs(game), qs(name)), None, &headers, true, 1024 * 1024)?;
        Self::decode(s, &b)
    }

    // ------------------------------------------------------------ plain downloads

    /// GET any URL (release assets, checksum files) into memory, up to `limit` bytes.
    pub fn fetch(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let mut resp = self.agent.get(url).call().map_err(net)?;
        if resp.status().as_u16() != 200 {
            return Err(Error::Network(format!("{url}: HTTP {}", resp.status().as_u16())));
        }
        resp.body_mut().with_config().limit(limit).read_to_vec().map_err(net)
    }

    /// GET any URL into `dest`, verifying `sha256` if given; returns the hash.
    ///
    /// Resumable (2026-12-17): the bytes go to `<dest>.part` first. A broken
    /// connection is picked up again where it stopped (an HTTP range request;
    /// a server that answers with the whole file starts it over), up to
    /// [`RETRIES`] times in a row without progress. A part left by an earlier
    /// attempt (the launcher was closed, the network gone for longer) is
    /// continued too when it was the same URL with the same expected hash
    /// (`<dest>.part.src`); without a hash only within this call. The hash is
    /// checked over the whole file before it is renamed to `dest`.
    pub fn fetch_to(&self, url: &str, sha256: Option<&str>, dest: &Path, progress: &mut dyn FnMut(u64)) -> Result<String> {
        self.fetch_to_waiting(url, sha256, dest, progress, &|n| std::thread::sleep(Duration::from_secs(1 << n.min(4))))
    }

    fn fetch_to_waiting(&self, url: &str, sha256: Option<&str>, dest: &Path, progress: &mut dyn FnMut(u64), wait: &dyn Fn(u32)) -> Result<String> {
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        let part = with_suffix(dest, ".part");
        let src = with_suffix(dest, ".part.src");
        let tag = format!("{url}\n{}", sha256.unwrap_or("").to_ascii_lowercase());
        if sha256.is_none() || std::fs::read_to_string(&src).ok().as_deref() != Some(tag.as_str()) {
            let _ = std::fs::remove_file(&part);
            std::fs::write(&src, &tag)?;
        }
        let mut failures = 0u32;
        loop {
            let before = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            match self.fetch_part(url, &part, progress) {
                Ok(()) => break,
                Err(Error::Network(e)) if failures < RETRIES => {
                    let now = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                    failures = if now > before { 0 } else { failures + 1 };
                    log::info!("{url}: broke off at {now} bytes ({e}); continuing");
                    wait(failures);
                }
                Err(e) => return Err(e),
            }
        }
        let hash = sha256_file(&part)?;
        if let Some(want) = sha256
            && !hash.eq_ignore_ascii_case(want)
        {
            let _ = std::fs::remove_file(&part);
            let _ = std::fs::remove_file(&src);
            return Err(Error::Other(format!("checksum mismatch for {url}")));
        }
        std::fs::rename(&part, dest)?;
        let _ = std::fs::remove_file(&src);
        Ok(hash)
    }

    /// One attempt of [`Api::fetch_to`]: from the end of `part` on, or all of
    /// it when the server ignores the range. Read errors are `Network`.
    fn fetch_part(&self, url: &str, part: &Path, progress: &mut dyn FnMut(u64)) -> Result<()> {
        let have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let mut req = self.download_get(url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let mut resp = req.call().map_err(net)?;
        let status = resp.status().as_u16();
        let from = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split('-').next())
            .and_then(|v| v.parse::<u64>().ok());
        let start = match status {
            206 if have > 0 && from == Some(have) => have,
            200 => 0,
            // The part is not a beginning of this file: start over.
            206 | 416 if have > 0 => {
                std::fs::remove_file(part)?;
                return Err(Error::Network(format!("{url}: HTTP {status} for the rest, starting over")));
            }
            s if s >= 500 => return Err(Error::Network(format!("{url}: HTTP {s}"))),
            s => return Err(Error::Other(format!("{url}: HTTP {s}"))),
        };
        let mut f = if start > 0 { std::fs::OpenOptions::new().append(true).open(part)? } else { std::fs::File::create(part)? };
        let mut r = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = start;
        progress(total);
        loop {
            let n = r.read(&mut buf).map_err(|e| Error::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n])?;
            total += n as u64;
            progress(total);
        }
        f.sync_all()?;
        Ok(())
    }

    /// A GET for a whole file: no limit on how long it takes, but a connection
    /// that sends nothing for [`STALL`] counts as broken (the agent's
    /// 60-second limit covers the whole body and ended every longer download).
    fn download_get(&self, url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.agent.get(url).config().timeout_global(None).timeout_recv_body(None).timeout_per_read(Some(STALL)).build()
    }
}

/// Attempts in a row without a byte of progress before a download gives up.
pub const RETRIES: u32 = 5;
/// Silence after which a download's connection counts as broken.
const STALL: Duration = Duration::from_secs(30);

fn with_suffix(p: &Path, suffix: &str) -> std::path::PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

fn sha256_file(p: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(p)?, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

impl Api {
    /// GET `url` and hand the body to `f` as a stream (no temporary file).
    pub fn stream_url<T>(&self, url: &str, f: &mut dyn FnMut(&mut dyn Read) -> Result<T>) -> Result<T> {
        let mut resp = self.download_get(url).call().map_err(net)?;
        if resp.status().as_u16() != 200 {
            return Err(Error::Network(format!("{url}: HTTP {}", resp.status().as_u16())));
        }
        let mut r = resp.body_mut().with_config().limit(u64::MAX).reader();
        f(&mut r)
    }
}

/// A header value: visible ASCII only (device names are free text).
fn header_safe(s: &str) -> Option<String> {
    let v: String = s.chars().map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { '?' }).collect();
    let v = v.trim().to_string();
    (!v.is_empty()).then_some(v)
}

fn copy_hashing(r: &mut dyn Read, dest: &Path, progress: &mut dyn FnMut(u64)) -> Result<(String, u64)> {
    use sha2::{Digest, Sha256};
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut f = std::fs::File::create(dest)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        f.write_all(&buf[..n])?;
        total += n as u64;
        progress(total);
    }
    f.sync_all()?;
    Ok((hex::encode(h.finalize()), total))
}

fn download_verified(mut r: impl Read, sha256: &str, dest: &Path) -> Result<u64> {
    let (hash, size) = copy_hashing(&mut r, dest, &mut |_| {})?;
    if !hash.eq_ignore_ascii_case(sha256) {
        let _ = std::fs::remove_file(dest);
        return Err(Error::Other(format!("checksum mismatch for {}", dest.display())));
    }
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file server that breaks off after `cut` bytes on the first request
    /// and honours `Range` (unless `ranges` is off); returns the Range headers seen.
    fn flaky_server(body: Vec<u8>, cut: usize, ranges: bool) -> (String, Arc<Mutex<Vec<Option<String>>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/f.bin", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (i, mut c) in l.incoming().flatten().enumerate() {
                let mut buf = [0u8; 4096];
                let n = c.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let range = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("range: bytes=").map(|v| v.trim_end_matches('-').to_string()));
                log.lock().unwrap().push(range.clone());
                let from = range.filter(|_| ranges).and_then(|r| r.parse::<usize>().ok()).unwrap_or(0);
                let rest = &body[from..];
                let status =
                    if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", body.len() - 1, body.len()) } else { "200 OK".into() };
                let _ = c.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len()).as_bytes());
                let send = if i == 0 { &rest[..cut.min(rest.len())] } else { rest };
                let _ = c.write_all(send);
            }
        });
        (url, seen)
    }

    fn sha_of(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(b))
    }

    /// 2026-12-17: a download that broke off continues where it stopped.
    #[test]
    fn a_broken_download_continues_where_it_stopped() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let (url, seen) = flaky_server(body.clone(), 100_000, true);
        let api = Api::new("http://127.0.0.1:1", Arc::new(Identity::generate()));
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f.bin");
        let sha = api.fetch_to_waiting(&url, Some(&sha_of(&body)), &dest, &mut |_| {}, &|_| {}).unwrap();
        assert_eq!(sha, sha_of(&body));
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(*seen.lock().unwrap(), vec![None, Some("100000".to_string())]);
        assert!(!with_suffix(&dest, ".part").exists() && !with_suffix(&dest, ".part.src").exists());
    }

    /// What an earlier attempt left is continued, if it was the same file.
    #[test]
    fn a_part_from_an_earlier_attempt_is_continued() {
        let body: Vec<u8> = (0..50_000u32).map(|i| (i % 253) as u8).collect();
        let sha = sha_of(&body);
        let (url, seen) = flaky_server(body.clone(), usize::MAX, true);
        let api = Api::new("http://127.0.0.1:1", Arc::new(Identity::generate()));
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f.bin");
        std::fs::write(with_suffix(&dest, ".part"), &body[..20_000]).unwrap();
        std::fs::write(with_suffix(&dest, ".part.src"), format!("{url}\n{sha}")).unwrap();
        api.fetch_to_waiting(&url, Some(&sha), &dest, &mut |_| {}, &|_| {}).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(*seen.lock().unwrap(), vec![Some("20000".to_string())]);
        // Another file's part is not.
        let other = dir.path().join("g.bin");
        std::fs::write(with_suffix(&other, ".part"), b"junk").unwrap();
        std::fs::write(with_suffix(&other, ".part.src"), format!("{url}\n{}", "0".repeat(64))).unwrap();
        api.fetch_to_waiting(&url, Some(&sha), &other, &mut |_| {}, &|_| {}).unwrap();
        assert_eq!(seen.lock().unwrap().last().unwrap(), &None);
    }

    /// A server without ranges sends it all again: it starts over, still right.
    #[test]
    fn a_server_without_ranges_starts_over() {
        let body: Vec<u8> = (0..80_000u32).map(|i| (i % 249) as u8).collect();
        let (url, _) = flaky_server(body.clone(), 30_000, false);
        let api = Api::new("http://127.0.0.1:1", Arc::new(Identity::generate()));
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f.bin");
        api.fetch_to_waiting(&url, Some(&sha_of(&body)), &dest, &mut |_| {}, &|_| {}).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body);
    }

    /// The default server's old name takes over when the new one cannot be
    /// reached, and stays in use.
    #[test]
    fn falls_back_when_unreachable() {
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_url = format!("http://{}", dead.local_addr().unwrap());
        drop(dead);
        let live = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let live_url = format!("http://{}", live.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in live.incoming().flatten().take(2) {
                let mut buf = [0u8; 4096];
                let _ = c.read(&mut buf);
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]");
            }
        });
        let api = Api::with_fallbacks(&dead_url, &[&live_url], Arc::new(Identity::generate()));
        assert!(api.games().unwrap().is_empty());
        assert!(api.url("/games").starts_with(&live_url));
        assert!(api.games().unwrap().is_empty());
        assert_eq!(api.base(), dead_url);
        // Without a fallback the error is the plain network error.
        let alone = Api::new(&dead_url, Arc::new(Identity::generate()));
        assert_eq!(alone.games().unwrap_err().code(), "network");
    }
}
