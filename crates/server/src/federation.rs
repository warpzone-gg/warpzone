//! Federation: this server's place among other Warpzone servers. Gossip with
//! dial-back verification, rooms and join codes across servers, guest
//! accounts for players of other servers, and the signed bootstrap list.
//! The design (and what each limit defends against) is `docs/federation.md`.

use crate::auth::{Auth, client_ip};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::{get, post};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};
use warpzone_protocol::api::{Account, MAX_SPECTATOR_DELAY, MAX_SPECTATORS, RoomInfo, Visibility};
use warpzone_protocol::federation::*;
use warpzone_protocol::names;
use warpzone_protocol::now;
use warpzone_protocol::ticket::parse_key;

/// `[federation]` in `server.toml`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct FederationConfig {
    pub enabled: bool,
    /// Servers to start from. Empty: the servers in `known_servers.json`.
    pub seeds: Vec<String>,
    pub gossip_interval_secs: u64,
    /// Random live peers to exchange lists with per round.
    pub fanout: usize,
    /// A peer not reached for this long is no longer listed.
    pub stale_after_secs: u64,
    /// A peer not reached for this long is forgotten.
    pub drop_after_secs: u64,
    pub max_servers: usize,
    pub max_servers_per_ip: usize,
    pub max_new_per_exchange: usize,
    pub verify_per_round: usize,
    pub probe_per_round: usize,
    pub rooms_refresh_secs: u64,
    pub max_rooms_per_server: usize,
    pub exchanges_per_ip_per_minute: u32,
    pub code_lookups_per_peer_per_minute: u32,
    pub guests_per_server_per_day: u32,
    /// New guest accounts per day from all servers together.
    pub guests_per_day: u32,
    pub guests_per_ip_per_day: u32,
    pub guest_ttl_days: u64,
    /// Accept `http://` peers (tests, LANs).
    pub allow_insecure_http: bool,
    /// Accept peers on loopback/private addresses (tests, LANs).
    pub allow_private_addresses: bool,
}

impl Default for FederationConfig {
    fn default() -> Self {
        FederationConfig {
            enabled: false,
            seeds: Vec::new(),
            gossip_interval_secs: 300,
            fanout: 3,
            stale_after_secs: 7200,
            drop_after_secs: 3 * 86_400,
            max_servers: 500,
            max_servers_per_ip: 4,
            max_new_per_exchange: 32,
            verify_per_round: 16,
            probe_per_round: 32,
            rooms_refresh_secs: 30,
            max_rooms_per_server: 200,
            exchanges_per_ip_per_minute: 30,
            code_lookups_per_peer_per_minute: 120,
            guests_per_server_per_day: 1000,
            guests_per_day: 5000,
            guests_per_ip_per_day: 20,
            guest_ttl_days: 180,
            allow_insecure_http: false,
            allow_private_addresses: false,
        }
    }
}

/// Candidates waiting for their dial-back.
const MAX_CANDIDATES: usize = 256;
/// Entries read from one gossiped list.
const MAX_LIST_READ: usize = 1000;
/// A URL whose dial-back failed is not tried again for this long.
const RETRY_FAILED: i64 = 3600;
const MAX_FAILED: usize = 4096;
/// Our own descriptor is signed again after this long.
const RESIGN: Duration = Duration::from_secs(3600);
/// Federated room listings are kept fresh this long after someone asked.
const ROOMS_DEMAND: Duration = Duration::from_secs(600);
const ROOMS_BODY_MAX: u64 = 1024 * 1024;
const LIST_BODY_MAX: u64 = 1024 * 1024;
/// Code lookups to other servers running at once (each player's lookup asks every peer).
const LOOKUPS_AT_ONCE: usize = 32;
/// Candidates one source (a sending address or a peer) may have waiting.
const CANDIDATES_PER_SOURCE: usize = 32;
/// Room lists fetched at once.
const ROOM_FETCHES_AT_ONCE: usize = 8;
/// A peer whose code answers collide with those of this many other servers
/// answers codes it does not have, and is not asked for a day.
const CODE_LIAR_CONFLICTS: usize = 2;

#[derive(Clone, Debug)]
struct Peer {
    url: String,
    key: String,
    token: String,
    descriptor: ServerDescriptor,
    last_ok: i64,
    first_seen: i64,
    /// From `seeds` (or the bootstrap list): exempt from the caps.
    seed: bool,
    ips: Vec<IpAddr>,
}

#[derive(Default)]
struct Peers {
    by_url: BTreeMap<String, Peer>,
    /// (URL, who told us) waiting for their dial-back.
    candidates: VecDeque<(String, String)>,
    failed: HashMap<String, i64>,
}

/// Which peers' code answers collided with whose (a day's worth).
#[derive(Default)]
struct CodeConflicts {
    with: HashMap<String, (std::collections::HashSet<String>, Instant)>,
    banned: HashMap<String, Instant>,
}

#[derive(Default)]
struct RoomCache {
    by_peer: HashMap<String, (Instant, Vec<RoomInfo>)>,
    wanted: Option<Instant>,
}

pub struct Federation {
    pub cfg: FederationConfig,
    /// Normalised `public_url` (`None`: not usable, federation stays off).
    pub self_url: Option<String>,
    key_hex: String,
    me: RwLock<(String, Instant)>,
    peers: Mutex<Peers>,
    rooms: Mutex<RoomCache>,
    refreshed: tokio::sync::Notify,
    wake_rooms: tokio::sync::Notify,
    lookups: std::sync::Arc<tokio::sync::Semaphore>,
    conflicts: Mutex<CodeConflicts>,
    agent: ureq::Agent,
    seeds: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    peers: Vec<SavedPeer>,
}

#[derive(Serialize, Deserialize)]
struct SavedPeer {
    url: String,
    token: String,
    last_ok: i64,
    first_seen: i64,
    #[serde(default)]
    seed: bool,
    #[serde(default)]
    ips: Vec<IpAddr>,
}

impl Federation {
    pub fn new(cfg: &crate::config::Config, key: &SigningKey) -> Federation {
        let fc = cfg.federation.clone();
        // Federated servers are origins (no path): guest names and invites carry host[:port].
        let self_url = normalize_url(&cfg.public_url).filter(|u| is_origin(u));
        if fc.enabled && self_url.is_none() {
            log::error!("federation: public_url {} is not an http(s) origin without a path; federation stays off", cfg.public_url);
        }
        let key_hex = hex::encode(key.verifying_key().to_bytes());
        let seeds: Vec<String> = if fc.seeds.is_empty() {
            let known = embedded_known_servers();
            known
                .servers
                .iter()
                // This server itself (also under an old name) is no seed.
                .filter(|s| !self_url.as_ref().is_some_and(|me| known.find(me).is_some_and(|k| k.url == s.url)))
                .map(|s| s.url.clone())
                .collect()
        } else {
            fc.seeds.iter().filter_map(|s| normalize_url(s)).collect()
        };
        let config = crate::http::http_config()
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(6)))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(format!("warpzone-server/{} (federation)", crate::VERSION))
            .build();
        // Every connection, not only the first check: a peer that points its
        // name at an internal address later (DNS rebinding) gets nowhere.
        let agent = ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::new(),
            PublicOnly { inner: Default::default(), allow_private: fc.allow_private_addresses },
        );
        Federation {
            seeds: seeds.into_iter().filter(|s| Some(s) != self_url.as_ref()).collect(),
            self_url,
            key_hex,
            me: RwLock::new((String::new(), Instant::now())),
            peers: Mutex::new(Peers::default()),
            rooms: Mutex::new(RoomCache::default()),
            refreshed: tokio::sync::Notify::new(),
            lookups: std::sync::Arc::new(tokio::sync::Semaphore::new(LOOKUPS_AT_ONCE)),
            conflicts: Mutex::new(CodeConflicts::default()),
            wake_rooms: tokio::sync::Notify::new(),
            agent,
            cfg: fc,
        }
    }

    pub fn enabled(&self) -> bool {
        self.cfg.enabled && self.self_url.is_some()
    }

    /// `host[:port]` of this server, as it appears in guest names and invites.
    pub fn authority(&self) -> Option<String> {
        self.self_url.as_deref().and_then(authority)
    }

    /// Our descriptor, signed again once an hour.
    fn me(&self, state: &crate::state::State) -> String {
        {
            let m = self.me.read().unwrap();
            if !m.0.is_empty() && m.1.elapsed() < RESIGN {
                return m.0.clone();
            }
        }
        let t = now();
        let d = ServerDescriptor {
            v: 1,
            key: self.key_hex.clone(),
            url: self.self_url.clone().unwrap_or_default(),
            name: truncate(&state.cfg.name, 64),
            version: crate::VERSION.into(),
            udp: crate::udp_public(&state.cfg).into_iter().take(4).collect(),
            features: vec!["rooms".into(), "codes".into(), "guests".into()],
            issued: t,
            expires: t + DESCRIPTOR_TTL,
        };
        let token = d.sign(&state.server_key);
        *self.me.write().unwrap() = (token.clone(), Instant::now());
        token
    }

    fn live(&self, t: i64) -> Vec<Peer> {
        let p = self.peers.lock().unwrap();
        p.by_url.values().filter(|p| t - p.last_ok <= self.cfg.stale_after_secs as i64).cloned().collect()
    }

    fn live_entries(&self, t: i64) -> Vec<PeerEntry> {
        self.live(t).into_iter().take(MAX_LIST_READ).map(|p| PeerEntry { descriptor: p.token, last_ok: p.last_ok }).collect()
    }

    /// A live peer by its key.
    fn live_by_key(&self, key: &str, t: i64) -> Option<Peer> {
        self.live(t).into_iter().find(|p| p.key == key)
    }

    // ------------------------------------------------------------ candidates

    /// Take servers from a gossiped list as candidates (bounded; see the
    /// abuse limits in the design). `source` is who sent the list (an
    /// address group or a peer URL): each source has its own share of the
    /// queue, so one sender cannot crowd out everybody else's news.
    fn ingest<'a>(&self, tokens: impl Iterator<Item = &'a str>, source: &str, t: i64) -> usize {
        let max_new = self.cfg.max_new_per_exchange;
        // Cheap checks under the lock, signatures outside it.
        let picked: Vec<&str> = {
            let p = self.peers.lock().unwrap();
            tokens
                .take(MAX_LIST_READ)
                .filter(|token| {
                    let Some(claim) = peek::<ServerDescriptor>(token) else { return false };
                    !(Some(&claim.url) == self.self_url.as_ref()
                        || claim.key == self.key_hex
                        || p.by_url.get(&claim.url).is_some_and(|k| k.key == claim.key)
                        || p.failed.get(&claim.url).is_some_and(|until| *until > t)
                        || p.candidates.iter().any(|(u, _)| u == &claim.url))
                })
                // Signatures cost CPU: a list full of junk is not read to its end.
                .take(4 * max_new)
                .collect()
        };
        let verified: Vec<String> = picked.into_iter().filter_map(|token| ServerDescriptor::verify(token, t).ok()).map(|d| d.url).take(max_new).collect();
        let mut p = self.peers.lock().unwrap();
        let mut mine = p.candidates.iter().filter(|(_, s)| s == source).count();
        let mut taken = 0;
        for url in verified {
            if mine >= CANDIDATES_PER_SOURCE || p.candidates.len() >= MAX_CANDIDATES {
                break;
            }
            if p.candidates.iter().any(|(u, _)| u == &url) {
                continue;
            }
            p.candidates.push_back((url, source.to_string()));
            mine += 1;
            taken += 1;
        }
        taken
    }

    fn mark_failed(&self, url: &str, t: i64) {
        let mut p = self.peers.lock().unwrap();
        if p.failed.len() >= MAX_FAILED {
            p.failed.retain(|_, until| *until > t);
            if p.failed.len() >= MAX_FAILED {
                return;
            }
        }
        p.failed.insert(url.to_string(), t + RETRY_FAILED);
    }

    // ------------------------------------------------------------ outgoing HTTP

    /// The policy for URLs other servers told us about: https (unless
    /// allowed), public addresses (unless allowed). Returns the addresses.
    fn check_url(&self, url: &str) -> Result<Vec<IpAddr>, String> {
        let n = normalize_url(url).ok_or("not a server URL")?;
        let https = n.starts_with("https://");
        if !https && !self.cfg.allow_insecure_http {
            return Err("only https:// servers".into());
        }
        let auth = authority(&n).ok_or("no host")?;
        let host = authority_host(&auth);
        let port = auth.strip_prefix(&format!("[{host}]")).unwrap_or(auth.strip_prefix(host).unwrap_or(""));
        let port: u16 = port.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(if https { 443 } else { 80 });
        let ips: Vec<IpAddr> = (host, port).to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.map(|a| a.ip()).collect();
        if ips.is_empty() {
            return Err(format!("{host}: no address"));
        }
        if !self.cfg.allow_private_addresses && ips.iter().any(|ip| !is_public(ip)) {
            return Err(format!("{host} is not a public address"));
        }
        Ok(ips)
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str, limit: u64) -> Result<T, String> {
        let mut r = self.agent.get(url).call().map_err(|e| e.to_string())?;
        if r.status().as_u16() != 200 {
            return Err(format!("HTTP {}", r.status().as_u16()));
        }
        let b = r.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| e.to_string())?;
        serde_json::from_slice(&b).map_err(|e| e.to_string())
    }

    fn post_json<B: Serialize, T: serde::de::DeserializeOwned>(&self, url: &str, body: &B, limit: u64) -> Result<T, String> {
        let json = serde_json::to_vec(body).expect("serialisable");
        let mut r = self.agent.post(url).header("Content-Type", "application/json").send(&json[..]).map_err(|e| e.to_string())?;
        let status = r.status().as_u16();
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let b = r.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| e.to_string())?;
        serde_json::from_slice(&b).map_err(|e| e.to_string())
    }

    /// Check a token a server at `url` gave us when we called `url` itself.
    fn answer_from(&self, url: &str, token: &str, t: i64) -> Result<ServerDescriptor, String> {
        let d = ServerDescriptor::verify(token, t).map_err(|e| e.to_string())?;
        if d.url != url {
            return Err(format!("{url} describes itself as {}", d.url));
        }
        if d.key == self.key_hex {
            return Err("that is this server".into());
        }
        Ok(d)
    }

    /// Dial-back: what key does `url` really have?
    fn dial_back(&self, url: &str, policy: bool) -> Result<(ServerDescriptor, String, Vec<IpAddr>), String> {
        let ips = if policy { self.check_url(url)? } else { Vec::new() };
        let r: SelfResponse = self.get_json(&format!("{url}/api/v1/federation/self"), 16 * 1024)?;
        let d = self.answer_from(url, &r.descriptor, now())?;
        Ok((d, r.descriptor, ips))
    }

    /// Add or refresh a verified peer. `false` if a cap kept it out.
    fn admit(&self, d: ServerDescriptor, token: String, ips: Vec<IpAddr>, seed: bool, t: i64) -> bool {
        let stale = self.cfg.stale_after_secs as i64;
        let mut p = self.peers.lock().unwrap();
        p.failed.remove(&d.url);
        if let Some(old) = p.by_url.get_mut(&d.url) {
            old.key = d.key.clone();
            old.token = token;
            old.descriptor = d;
            old.last_ok = t;
            old.seed |= seed;
            if !ips.is_empty() {
                old.ips = ips;
            }
            return true;
        }
        // One key, one server: a key that moved to a new URL replaces the old
        // entry only once that one stopped answering.
        if let Some(other) = p.by_url.values().find(|o| o.key == d.key).map(|o| (o.url.clone(), t - o.last_ok <= stale)) {
            if other.1 {
                return false;
            }
            p.by_url.remove(&other.0);
        }
        if !seed {
            if p.by_url.len() >= self.cfg.max_servers {
                log::debug!("federation: {} not added, {} servers known", d.url, p.by_url.len());
                return false;
            }
            let groups: Vec<String> = ips.iter().map(addr_group).collect();
            let same_ip = p.by_url.values().filter(|o| o.ips.iter().any(|ip| groups.contains(&addr_group(ip)))).count();
            if same_ip >= self.cfg.max_servers_per_ip {
                log::debug!("federation: {} not added, {same_ip} servers on its address already", d.url);
                return false;
            }
        }
        log::info!("federation: new server {} ({})", d.url, d.name);
        let url = d.url.clone();
        p.by_url.insert(url.clone(), Peer { url, key: d.key.clone(), token, descriptor: d, last_ok: t, first_seen: t, seed, ips });
        true
    }

    /// One exchange: send our list, read theirs. Proves the peer alive.
    fn exchange_with(&self, state: &crate::state::State, url: &str, seed: bool) -> Result<(), String> {
        let ips = if seed { Vec::new() } else { self.check_url(url)? };
        let t = now();
        let body = Exchange { descriptor: self.me(state), servers: self.live_entries(t) };
        let r: ServersResponse = self.post_json(&format!("{url}/api/v1/federation/exchange"), &body, LIST_BODY_MAX)?;
        let d = self.answer_from(url, &r.me, t)?;
        self.admit(d, r.me.clone(), ips, seed, t);
        self.ingest(r.servers.iter().map(|e| e.descriptor.as_str()), url, t);
        Ok(())
    }

    // ------------------------------------------------------------ the gossip round

    fn round(&self, state: &crate::state::State) {
        let t = now();
        let stale = self.cfg.stale_after_secs as i64;
        let live: Vec<Peer> = self.live(t);
        // Seeds we have no live entry for, then a few random live peers.
        let mut targets: Vec<(String, bool)> = self.seeds.iter().filter(|s| !live.iter().any(|p| &&p.url == s)).map(|s| (s.clone(), true)).collect();
        let mut pool: Vec<&Peer> = live.iter().collect();
        for _ in 0..self.cfg.fanout.min(pool.len()) {
            let i = rand::random_range(0..pool.len());
            let p = pool.swap_remove(i);
            targets.push((p.url.clone(), p.seed));
        }
        for (url, seed) in &targets {
            if let Err(e) = self.exchange_with(state, url, *seed) {
                log::debug!("federation: exchange with {url}: {e}");
            }
        }
        // Probes: peers we have not reached ourselves for a while.
        let mut due: Vec<Peer> = {
            let p = self.peers.lock().unwrap();
            p.by_url.values().filter(|p| t - p.last_ok > stale / 2 && !targets.iter().any(|(u, _)| u == &p.url)).cloned().collect()
        };
        // Those about to go stale first; long-dead ones must not use up the budget.
        due.sort_by_key(|p| std::cmp::Reverse(p.last_ok));
        for p in due.into_iter().take(self.cfg.probe_per_round) {
            match self.dial_back(&p.url, !p.seed) {
                Ok((d, token, ips)) => {
                    self.admit(d, token, ips, p.seed, now());
                }
                Err(e) => log::debug!("federation: {} unreachable: {e}", p.url),
            }
        }
        // Candidates from gossip.
        for _ in 0..self.cfg.verify_per_round {
            let Some((url, _)) = self.peers.lock().unwrap().candidates.pop_front() else { break };
            match self.dial_back(&url, true) {
                Ok((d, token, ips)) => {
                    if !self.admit(d, token, ips, false, now()) {
                        self.mark_failed(&url, now());
                    }
                }
                Err(e) => {
                    log::debug!("federation: candidate {url}: {e}");
                    self.mark_failed(&url, now());
                }
            }
        }
        // Forget the dead.
        {
            let t = now();
            let mut p = self.peers.lock().unwrap();
            let before = p.by_url.len();
            p.by_url.retain(|_, x| t - x.last_ok <= self.cfg.drop_after_secs as i64);
            if p.by_url.len() < before {
                log::info!("federation: forgot {} unreachable server(s)", before - p.by_url.len());
            }
            p.failed.retain(|_, until| *until > t);
        }
        self.save(state);
    }

    fn file(state: &crate::state::State) -> std::path::PathBuf {
        state.cfg.data_dir.join("federation.json")
    }

    fn save(&self, state: &crate::state::State) {
        let saved = Saved {
            peers: self
                .peers
                .lock()
                .unwrap()
                .by_url
                .values()
                .map(|p| SavedPeer {
                    url: p.url.clone(),
                    token: p.token.clone(),
                    last_ok: p.last_ok,
                    first_seen: p.first_seen,
                    seed: p.seed,
                    ips: p.ips.clone(),
                })
                .collect(),
        };
        let path = Self::file(state);
        let tmp = path.with_extension("json.tmp");
        if let Err(e) = std::fs::write(&tmp, serde_json::to_vec_pretty(&saved).expect("serialisable")).and_then(|_| std::fs::rename(&tmp, &path)) {
            log::warn!("federation: saving {}: {e}", path.display());
        }
    }

    fn load(&self, state: &crate::state::State) {
        let Ok(bytes) = std::fs::read(Self::file(state)) else { return };
        let Ok(saved) = serde_json::from_slice::<Saved>(&bytes) else { return };
        let mut p = self.peers.lock().unwrap();
        for s in saved.peers {
            // Our own file: the descriptor may have expired while we were
            // down; the next probe fetches a fresh one.
            let Some(d) = peek::<ServerDescriptor>(&s.token) else { continue };
            if d.url != s.url || parse_key(&d.key).is_none() {
                continue;
            }
            p.by_url.insert(
                s.url.clone(),
                Peer { url: s.url, key: d.key.clone(), token: s.token, descriptor: d, last_ok: s.last_ok, first_seen: s.first_seen, seed: s.seed, ips: s.ips },
            );
        }
        log::info!("federation: {} known server(s) loaded", p.by_url.len());
    }

    // ------------------------------------------------------------ rooms of other servers

    fn refresh_rooms(&self, state: &crate::state::State) {
        let t = now();
        let live: Vec<Peer> = self.live(t).into_iter().filter(|p| p.descriptor.has("rooms")).collect();
        let every = Duration::from_secs(self.cfg.rooms_refresh_secs);
        let due: Vec<Peer> = {
            let mut c = self.rooms.lock().unwrap();
            c.by_peer.retain(|url, _| live.iter().any(|p| &p.url == url));
            live.into_iter().filter(|p| c.by_peer.get(&p.url).is_none_or(|(at, _)| at.elapsed() >= every)).collect()
        };
        // A few at a time, so one slow peer does not hold up everybody's rooms.
        for chunk in due.chunks(ROOM_FETCHES_AT_ONCE) {
            std::thread::scope(|scope| {
                for p in chunk {
                    scope.spawn(move || {
                        let rooms = match self.get_json::<Vec<RoomInfo>>(&format!("{}/api/v1/rooms", p.url), ROOMS_BODY_MAX) {
                            Ok(v) => v.into_iter().take(self.cfg.max_rooms_per_server).filter_map(|r| sanitize_room(state, &p.url, r)).collect(),
                            Err(e) => {
                                log::debug!("federation: rooms of {}: {e}", p.url);
                                Vec::new()
                            }
                        };
                        self.rooms.lock().unwrap().by_peer.insert(p.url.clone(), (Instant::now(), rooms));
                    });
                }
            });
        }
    }

    fn wants_rooms(&self) -> bool {
        self.rooms.lock().unwrap().wanted.is_some_and(|t| t.elapsed() < ROOMS_DEMAND)
    }

    /// Public rooms of other servers matching `q` (sanitised, cached).
    pub async fn rooms(&self, state: &crate::state::State, q: &crate::rooms::RoomQuery) -> Vec<RoomInfo> {
        if !self.enabled() {
            return Vec::new();
        }
        let t = now();
        let first = {
            let mut c = self.rooms.lock().unwrap();
            let fresh = c.wanted.is_some_and(|w| w.elapsed() < ROOMS_DEMAND);
            c.wanted = Some(Instant::now());
            !fresh || self.live(t).iter().any(|p| p.descriptor.has("rooms") && !c.by_peer.contains_key(&p.url))
        };
        if first {
            // Somebody looks again after a while: wait briefly for a fresh pass.
            let waiting = self.refreshed.notified();
            self.wake_rooms.notify_one();
            let _ = tokio::time::timeout(Duration::from_secs(3), waiting).await;
        }
        // A peer listing the id of one of our rooms (copied from our public
        // list) must not draw joins by that id away from it.
        let ours: std::collections::HashSet<String> = state.rooms.lock().unwrap().by_id.keys().cloned().collect();
        let c = self.rooms.lock().unwrap();
        let mut v: Vec<RoomInfo> = c.by_peer.values().flat_map(|(_, r)| r.iter()).filter(|r| room_matches(q, r) && !ours.contains(&r.id)).cloned().collect();
        v.sort_by_key(|r| std::cmp::Reverse(r.created));
        v.truncate(500);
        v
    }

    // ------------------------------------------------------------ codes

    fn lookup_code_at(&self, state: &crate::state::State, peer: &Peer, code: &str) -> Option<RoomRef> {
        let ts = now();
        let sig = state.server_key.sign(&code_lookup_message(&peer.key, code, ts));
        let body = CodeLookup { from: self.key_hex.clone(), to: peer.key.clone(), code: code.into(), ts, sig: hex::encode(sig.to_bytes()) };
        let r: CodeFound = self.post_json(&format!("{}/api/v1/federation/code", peer.url), &body, 4096).ok()?;
        valid_room_id(&r.room).then(|| RoomRef { server: peer.url.clone(), room: r.room })
    }

    /// Peers not asked for codes (they claimed codes other servers had).
    fn code_banned(&self, url: &str) -> bool {
        let mut c = self.conflicts.lock().unwrap();
        c.banned.retain(|_, until| until.elapsed() < Duration::from_secs(86_400));
        c.banned.contains_key(url)
    }

    /// Several peers claimed the same code. Real servers collide by chance
    /// almost never; one that collides with several different servers
    /// answers codes it does not have (to catch other servers' players).
    fn record_conflict(&self, servers: &[String]) {
        let mut c = self.conflicts.lock().unwrap();
        c.with.retain(|_, (_, since)| since.elapsed() < Duration::from_secs(86_400));
        for s in servers {
            let e = c.with.entry(s.clone()).or_insert_with(|| (Default::default(), Instant::now()));
            e.0.extend(servers.iter().filter(|o| *o != s).cloned());
            if e.0.len() >= CODE_LIAR_CONFLICTS {
                log::warn!("federation: {s} claims join codes that other servers have; not asking it for a day");
                c.banned.insert(s.clone(), Instant::now());
            }
        }
    }
}

/// Resolves like the default resolver, but refuses non-public addresses
/// (unless the operator allowed them): checked on every connection.
#[derive(Debug)]
struct PublicOnly {
    inner: ureq::unversioned::resolver::DefaultResolver,
    allow_private: bool,
}

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = self.inner.resolve(uri, config, timeout)?;
        if !self.allow_private && addrs.iter().any(|a| !is_public(&a.ip())) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addrs)
    }
}

/// The unit the per-address cap counts: an IPv4 address, an IPv6 /64 (what
/// one machine usually gets).
fn addr_group(ip: &IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) if v6.to_ipv4_mapped().is_none() => {
            let s = v6.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(|v4| v4.to_string()).unwrap_or_default(),
        IpAddr::V4(v4) => v4.to_string(),
    }
}

/// At most `max` bytes, cut at a character boundary.
fn truncate(s: &str, max: usize) -> String {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// Whether an address is on the public internet.
pub fn is_public(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(&IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || s[0] == 0x2001 && s[1] == 0x0db8)
        }
    }
}

/// The same filters as for local rooms.
fn room_matches(q: &crate::rooms::RoomQuery, r: &RoomInfo) -> bool {
    q.game.as_ref().is_none_or(|g| &r.game == g)
        && q.language.as_ref().is_none_or(|l| r.audience.languages.is_empty() || r.audience.languages.contains(l))
        && q.skill.is_none_or(|s| r.audience.skill == s)
        && q.style.is_none_or(|s| r.audience.style == s)
        && (!q.has_space || r.players < r.max_players)
        && q.playable(&r.game_version, r.rules.as_deref())
}

/// A room another server listed, made safe to show: nothing it wrote reaches
/// players unchecked, and its players are named as that server's.
fn sanitize_room(state: &crate::state::State, server: &str, mut r: RoomInfo) -> Option<RoomInfo> {
    let auth = authority(server)?;
    let game = state.game(&r.game).ok()?;
    if !valid_room_id(&r.id) || r.visibility != Visibility::Public || r.ranked {
        return None;
    }
    if r.game_version.is_empty() || r.game_version.len() > 40 || r.game_version.chars().any(|c| c.is_control()) {
        return None;
    }
    if r.rules.as_deref().is_some_and(|x| !warpzone_protocol::api::valid_rules(x)) {
        r.rules = None;
    }
    // A plain name is this server's player; a guest keeps the home its
    // server verified. Either way the listing says which server vouches.
    r.host = match r.host.split_once('@') {
        None if names::valid_username(&r.host) => format!("{}@{auth}", r.host),
        Some((name, home)) if names::valid_username(name) && valid_authority(&home.to_ascii_lowercase()) => {
            format!("{name}@{}", home.to_ascii_lowercase())
        }
        _ => return None,
    };
    let label = r.preset.as_deref().and_then(|p| game.preset_label(p)).map(str::to_string);
    if label.is_none() {
        r.preset = None;
    }
    r.name = format!("{}'s {}", r.host, label.as_deref().unwrap_or("game"));
    let cap = game.rooms.as_ref().map(|x| x.max_players).unwrap_or(2).min(state.cfg.limits.max_room_players);
    r.max_players = r.max_players.clamp(2, cap.max(2));
    r.players = r.players.min(r.max_players);
    r.members = Vec::new();
    r.local_players = Vec::new();
    r.spectator_delay_s = r.spectator_delay_s.min(MAX_SPECTATOR_DELAY);
    r.max_spectators = r.max_spectators.min(MAX_SPECTATORS);
    r.spectator_count = r.spectator_count.min(r.max_spectators);
    if r.lockfile.as_ref().is_some_and(|l| l.len() != 64 || !l.bytes().all(|b| b.is_ascii_hexdigit())) {
        r.lockfile = None;
    }
    r.audience.languages.retain(|l| names::valid_language(l));
    r.audience.languages.truncate(5);
    let size: usize = r.metadata.iter().map(|(k, v)| k.len() + v.len()).sum();
    if size > state.cfg.limits.max_metadata_bytes as usize || r.metadata.keys().any(|k| !names::valid_slug(k)) {
        r.metadata.clear();
    }
    for v in r.metadata.values_mut() {
        v.retain(|c| !c.is_control());
    }
    r.created = r.created.clamp(0, now() + CLOCK_SKEW);
    r.server = Some(server.to_string());
    Some(r)
}

// ---------------------------------------------------------------- background task

/// Create the guest table (before the HTTP listener starts).
pub fn init(state: &AppState) {
    if let Err(e) = state.db().execute_batch(
        "CREATE TABLE IF NOT EXISTS federation_guests (
           account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
           home_url TEXT NOT NULL, home_key TEXT NOT NULL, home_account INTEGER NOT NULL,
           home_username TEXT NOT NULL, last_seen INTEGER NOT NULL,
           UNIQUE (home_key, home_account)
         );",
    ) {
        log::error!("federation: guest table: {e}");
    }
    if state.federation.enabled() {
        state.federation.load(state);
    }
}

pub async fn run(state: AppState) {
    if !state.federation.enabled() {
        return;
    }
    log::info!("federation on: {} seed(s), I am {}", state.federation.seeds.len(), state.federation.self_url.as_deref().unwrap_or(""));
    tokio::spawn(rooms_loop(state.clone()));
    let every = state.federation.cfg.gossip_interval_secs.max(1);
    let mut last_sweep = Instant::now() - Duration::from_secs(7200);
    loop {
        let s = state.clone();
        let _ = tokio::task::spawn_blocking(move || s.federation.round(&s)).await;
        if last_sweep.elapsed() > Duration::from_secs(3600) {
            last_sweep = Instant::now();
            sweep_guests(&state);
        }
        // ±10 % jitter, so servers started together do not stay in step.
        let jitter = rand::random_range(0..=every * 200) as i64 - (every * 100) as i64;
        let ms = (every * 1000) as i64 + jitter;
        tokio::time::sleep(Duration::from_millis(ms.max(200) as u64)).await;
    }
}

async fn rooms_loop(state: AppState) {
    loop {
        let wake = state.federation.wake_rooms.notified();
        let _ = tokio::time::timeout(Duration::from_secs(2), wake).await;
        if !state.federation.wants_rooms() {
            continue;
        }
        let s = state.clone();
        let _ = tokio::task::spawn_blocking(move || s.federation.refresh_rooms(&s)).await;
        state.federation.refreshed.notify_waiters();
    }
}

fn sweep_guests(state: &AppState) {
    let cutoff = now() - (state.federation.cfg.guest_ttl_days * 86_400) as i64;
    match state.db().execute("DELETE FROM accounts WHERE id IN (SELECT account FROM federation_guests WHERE last_seen < ?1)", [cutoff]) {
        Ok(0) => {}
        Ok(n) => log::info!("federation: {n} guest account(s) unused for {} days deleted", state.federation.cfg.guest_ttl_days),
        Err(e) => log::warn!("federation: sweeping guests: {e}"),
    }
}

// ---------------------------------------------------------------- routes

/// Routes under `/api/v1`.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/federation/self", get(self_descriptor))
        .route("/federation/servers", get(servers))
        .route("/federation/exchange", post(exchange).layer(DefaultBodyLimit::max(LIST_BODY_MAX as usize)))
        .route("/federation/code", post(code_lookup))
        .route("/federation/resolve", get(resolve))
        .route("/federation/assert", post(assert))
        .route("/federation/guest", post(guest))
}

/// Routes at the root: the signed bootstrap list.
pub fn root_router() -> Router<AppState> {
    Router::new()
        .route("/known_servers.json", get(|| async { ([(header::CONTENT_TYPE, "application/json")], KNOWN_SERVERS_JSON) }))
        .route("/known_servers.json.minisig", get(|| async { ([(header::CONTENT_TYPE, "text/plain")], KNOWN_SERVERS_SIG) }))
}

fn off() -> ApiError {
    ApiError::not_found("federation is off on this server")
}

fn on(state: &AppState) -> Result<&Federation, ApiError> {
    if state.federation.enabled() { Ok(&state.federation) } else { Err(off()) }
}

async fn self_descriptor(State(state): State<AppState>) -> ApiResult<SelfResponse> {
    let f = on(&state)?;
    Ok(Json(SelfResponse { descriptor: f.me(&state) }))
}

async fn servers(State(state): State<AppState>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap) -> ApiResult<ServersResponse> {
    let f = on(&state)?;
    let ip = client_ip(&state, &headers, peer);
    state.limiter.check(&format!("fedlist:{ip}"), 120, Duration::from_secs(60))?;
    Ok(Json(ServersResponse { me: f.me(&state), servers: f.live_entries(now()) }))
}

async fn exchange(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<Exchange>,
) -> ApiResult<ServersResponse> {
    let f = on(&state)?;
    let ip = client_ip(&state, &headers, peer);
    state.limiter.check(&format!("fedx:{ip}"), f.cfg.exchanges_per_ip_per_minute, Duration::from_secs(60))?;
    let t = now();
    // The sender itself first: a new server becomes known by one exchange.
    f.ingest(std::iter::once(req.descriptor.as_str()).chain(req.servers.iter().map(|e| e.descriptor.as_str())), &addr_group(&ip), t);
    Ok(Json(ServersResponse { me: f.me(&state), servers: f.live_entries(t) }))
}

async fn code_lookup(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<CodeLookup>,
) -> ApiResult<CodeFound> {
    let f = on(&state)?;
    let t = now();
    // Cheap refusals before any signature is checked.
    let ip = client_ip(&state, &headers, peer);
    state.limiter.check(&format!("fedcodeip:{}", addr_group(&ip)), f.cfg.code_lookups_per_peer_per_minute.saturating_mul(2), Duration::from_secs(60))?;
    if !names::is_code(&req.code, names::ROOM_CODE_LEN) {
        return Err(ApiError::bad("a join code is 6 letters and digits"));
    }
    if req.to != f.key_hex || req.ts.abs_diff(t) > CLOCK_SKEW as u64 {
        return Err(ApiError::forbidden("not for this server, or too old"));
    }
    let peer = f.live_by_key(&req.from, t).ok_or_else(|| ApiError::forbidden("unknown server"))?;
    let vk = parse_key(&peer.key).ok_or_else(|| ApiError::forbidden("unknown server"))?;
    let sig: [u8; 64] = hex::decode(&req.sig).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| ApiError::bad("sig must be 64 hex bytes"))?;
    vk.verify(&code_lookup_message(&req.to, &req.code, req.ts), &Signature::from_bytes(&sig)).map_err(|_| ApiError::forbidden("bad signature"))?;
    state.limiter.check(&format!("fedcode:{}", req.from), f.cfg.code_lookups_per_peer_per_minute, Duration::from_secs(60))?;
    let room = state.rooms.lock().unwrap().find_code(&req.code).ok_or_else(|| ApiError::not_found("no room with that code"))?;
    Ok(Json(CodeFound { room }))
}

#[derive(Deserialize)]
struct ResolveQuery {
    code: String,
}

async fn resolve(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<ResolveQuery>,
) -> ApiResult<ResolveResponse> {
    let f = on(&state)?;
    let ip = client_ip(&state, &headers, peer);
    // The same budget as joining by code: federation must not make guessing cheaper.
    state.limiter.check(&format!("guess:{ip}"), state.cfg.limits.code_guesses_per_ip_per_minute, Duration::from_secs(60))?;
    let code = names::normalize_code(&q.code);
    if !names::is_code(&code, names::ROOM_CODE_LEN) {
        return Err(ApiError::bad("a join code is 6 letters and digits"));
    }
    if let Some(room) = state.rooms.lock().unwrap().find_code(&code) {
        return Ok(Json(ResolveResponse { matches: vec![RoomRef { server: f.self_url.clone().unwrap_or_default(), room }] }));
    }
    // Every lookup asks every peer: a server-wide budget on top of the per-address one.
    state.limiter.check("fedresolve", 600, Duration::from_secs(60))?;
    let peers: Vec<Peer> = f.live(now()).into_iter().filter(|p| p.descriptor.has("codes") && !f.code_banned(&p.url)).collect();
    let mut set = tokio::task::JoinSet::new();
    for p in peers {
        let (s, code, permits) = (state.clone(), code.clone(), f.lookups.clone());
        set.spawn(async move {
            let permit = permits.acquire_owned().await.ok()?;
            // The permit goes with the blocking call: it is returned when that
            // ends, not when this task is dropped at the deadline.
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                s.federation.lookup_code_at(&s, &p, &code)
            })
            .await
            .ok()
            .flatten()
        });
    }
    let mut matches = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while let Ok(Some(r)) = tokio::time::timeout_at(deadline, set.join_next()).await {
        if let Ok(Some(m)) = r {
            matches.push(m);
        }
    }
    matches.sort_by(|a, b| a.server.cmp(&b.server));
    if matches.len() > 1 {
        f.record_conflict(&matches.iter().map(|m| m.server.clone()).collect::<Vec<_>>());
    }
    // Several answers are all returned: the client refuses to pick one.
    Ok(Json(ResolveResponse { matches }))
}

async fn assert(State(state): State<AppState>, auth: Auth, Json(req): Json<AssertRequest>) -> ApiResult<AssertResponse> {
    let f = on(&state)?;
    let acc = auth.account()?.clone();
    if !names::valid_username(&acc.username) {
        return Err(ApiError::forbidden("guests are vouched for by their own home server"));
    }
    if parse_key(&req.audience).is_none() || req.audience == f.key_hex {
        return Err(ApiError::bad("audience must be another server's key"));
    }
    state.limiter.check(&format!("fedassert:{}", acc.id), 60, Duration::from_secs(3600))?;
    let t = now();
    let a = GuestAssertion {
        v: 1,
        key: auth.key.clone(),
        account: acc.id,
        username: acc.username,
        home: f.self_url.clone().unwrap_or_default(),
        home_key: f.key_hex.clone(),
        audience: req.audience,
        issued: t,
        expires: t + ASSERTION_TTL,
    };
    Ok(Json(AssertResponse { assertion: a.sign(&state.server_key) }))
}

async fn guest(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<GuestRequest>,
) -> ApiResult<Account> {
    let f = on(&state)?;
    let t = now();
    let a = GuestAssertion::verify(&req.assertion, t).map_err(|e| ApiError::new(StatusCode::FORBIDDEN, "bad_assertion", format!("assertion: {e}")))?;
    if a.audience != f.key_hex {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "bad_assertion", "the assertion is for another server"));
    }
    if a.key != auth.key {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "bad_assertion", "the assertion is for another device"));
    }
    if Some(&a.home) == f.self_url.as_ref() {
        return Err(ApiError::bad("this is your home server"));
    }
    let ip = client_ip(&state, &headers, peer);
    // The home server must really own home_key: a live peer, or a dial-back now.
    let known = f.live(t).into_iter().find(|p| p.url == a.home).map(|p| p.key);
    if known.as_deref() != Some(a.home_key.as_str()) {
        state.limiter.check(&format!("fedverify:{}", addr_group(&ip)), 10, Duration::from_secs(3600))?;
        let home = a.home.clone();
        let s = state.clone();
        let r = tokio::task::spawn_blocking(move || s.federation.dial_back(&home, true)).await.map_err(ApiError::internal)?;
        match r {
            Ok((d, token, ips)) => {
                let key = d.key.clone();
                f.admit(d, token, ips, false, now());
                if key != a.home_key {
                    return Err(ApiError::new(StatusCode::FORBIDDEN, "bad_assertion", "the home server has another key"));
                }
            }
            Err(e) => return Err(ApiError::new(StatusCode::FORBIDDEN, "unknown_server", format!("cannot verify {}: {e}", a.home))),
        }
    }
    let home_auth = authority(&a.home).ok_or_else(|| ApiError::bad("bad home"))?;
    let wanted = format!("{}@{home_auth}", a.username);
    let db = state.db();
    let existing: Option<i64> = db
        .query_row("SELECT account FROM federation_guests WHERE home_key = ?1 AND home_account = ?2", params![a.home_key, a.account], |r| r.get(0))
        .optional()?;
    let id = match existing {
        Some(id) => {
            // The same player again (maybe another device, maybe renamed at home).
            if let Some(acc) = &auth.account
                && acc.id != id
            {
                return Err(ApiError::conflict("this device has another account here"));
            }
            let n: i64 = db.query_row("SELECT COUNT(*) FROM keys WHERE account = ?1", [id], |r| r.get(0))?;
            let has: bool = db.query_row("SELECT COUNT(*) FROM keys WHERE key = ?1", [&auth.key], |r| r.get::<_, i64>(0))? > 0;
            if !has {
                if n >= 10 {
                    return Err(ApiError::conflict("an account can have at most 10 devices"));
                }
                db.execute("INSERT INTO keys (key, account, added) VALUES (?1, ?2, ?3)", params![auth.key, id, t])?;
            }
            // Renamed at home, or the home server moved to another domain.
            let current: String = db.query_row("SELECT username FROM accounts WHERE id = ?1", [id], |r| r.get(0))?;
            let name = free_guest_name(&db, &wanted, &a, &home_auth)?;
            if name != current {
                db.execute("UPDATE accounts SET username = ?1, username_lc = ?2 WHERE id = ?3", params![name, name.to_ascii_lowercase(), id])?;
            }
            db.execute(
                "UPDATE federation_guests SET last_seen = ?1, home_username = ?2, home_url = ?3 WHERE account = ?4",
                params![t, a.username, a.home, id],
            )?;
            id
        }
        None => {
            if auth.account.is_some() {
                return Err(ApiError::conflict("this device has an account here already"));
            }
            let per_home = format!("guests:{}", a.home_key);
            let per_ip = format!("guestip:{}", addr_group(&ip));
            state.limiter.peek(&per_home, f.cfg.guests_per_server_per_day, Duration::from_secs(86_400))?;
            state.limiter.peek(&per_ip, f.cfg.guests_per_ip_per_day, Duration::from_secs(86_400))?;
            state.limiter.peek("guests", f.cfg.guests_per_day, Duration::from_secs(86_400))?;
            let name = free_guest_name(&db, &wanted, &a, &home_auth)?;
            db.execute("INSERT INTO accounts (username, username_lc, created) VALUES (?1, ?2, ?3)", params![name, name.to_ascii_lowercase(), t])?;
            let id = db.last_insert_rowid();
            db.execute("INSERT INTO keys (key, account, added) VALUES (?1, ?2, ?3)", params![auth.key, id, t])?;
            db.execute(
                "INSERT INTO federation_guests (account, home_url, home_key, home_account, home_username, last_seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, a.home, a.home_key, a.account, a.username, t],
            )?;
            state.limiter.record(&per_home);
            state.limiter.record(&per_ip);
            state.limiter.record("guests");
            log::info!("federation: guest account {id} for a player of {}", a.home);
            id
        }
    };
    let acc = db.query_row("SELECT id, username, created FROM accounts WHERE id = ?1", [id], |r| {
        Ok(Account { id: r.get(0)?, username: r.get(1)?, created: r.get(2)? })
    })?;
    Ok(Json(acc))
}

/// `alice@a.example`, or `alice-<home id>@a.example` when another player of
/// that server had the name before (a rename there, or a new server key).
fn free_guest_name(db: &rusqlite::Connection, wanted: &str, a: &GuestAssertion, home_auth: &str) -> Result<String, ApiError> {
    for name in [wanted.to_string(), format!("{}-{}@{home_auth}", a.username, a.account)] {
        let taken: Option<i64> = db.query_row("SELECT id FROM accounts WHERE username_lc = ?1", [name.to_ascii_lowercase()], |r| r.get(0)).optional()?;
        let mine: Option<i64> = db
            .query_row("SELECT account FROM federation_guests WHERE home_key = ?1 AND home_account = ?2", params![a.home_key, a.account], |r| r.get(0))
            .optional()?;
        if taken.is_none() || taken == mine {
            return Ok(name);
        }
    }
    Err(ApiError::conflict("no free guest name"))
}

// ---------------------------------------------------------------- `warpzone-server known-servers`

/// `warpzone-server known-servers keygen|sign|verify ...` — see docs/federation.md.
pub fn cli(args: &[String]) -> i32 {
    let usage = "usage:\n  warpzone-server known-servers keygen <secret-key-file>      (prints the public key file)\n  warpzone-server known-servers sign <secret-key-file> <file>  (prints the .minisig)\n  warpzone-server known-servers verify <public-key-file> <file> <file.minisig>";
    let read = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    let r: Result<String, String> = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["keygen", out] => {
            if std::path::Path::new(out).exists() {
                Err(format!("{out} exists; not overwriting a key"))
            } else {
                let (sk, pk) = minisign::keygen(rand::random(), rand::random());
                std::fs::write(out, sk).map_err(|e| format!("{out}: {e}")).map(|_| {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o600));
                    }
                    pk
                })
            }
        }
        ["sign", key, file] => (|| {
            let sk = String::from_utf8(read(key)?).map_err(|_| "secret key is not text".to_string())?;
            let data = read(file)?;
            let name = std::path::Path::new(file).file_name().and_then(|f| f.to_str()).unwrap_or("file");
            minisign::sign(&sk, &data, &format!("timestamp:{}\tfile:{name}", now())).map_err(|e| e.to_string())
        })(),
        ["verify", pk, file, sig] => (|| {
            let pk = String::from_utf8(read(pk)?).map_err(|_| "public key is not text".to_string())?;
            let sig = String::from_utf8(read(sig)?).map_err(|_| "signature is not text".to_string())?;
            let k = verify_known_servers(&read(file)?, &sig, &pk).map_err(|e| e.to_string())?;
            Ok(format!("ok: serial {}, {} server(s)\n", k.serial, k.servers.len()))
        })(),
        _ => Err(usage.into()),
    };
    match r {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state(dir: &std::path::Path, federation: &str) -> crate::state::State {
        std::fs::create_dir_all(dir.join("games")).unwrap();
        std::fs::write(
            dir.join("games/demo.toml"),
            "id = \"demo\"\nname = \"Demo\"\ntagline = \"t\"\ntier = 3\n[rooms]\nmax_players = 4\npresets = [{ id = \"duel\", label = \"duel\" }]\n[provenance]\nmethod = \"observation\"\nurl = \"https://example.org/demo/PROVENANCE.md\"\nlicence = \"MIT\"\n",
        )
        .unwrap();
        let cfg: crate::config::Config = toml::from_str(&format!(
            "public_url = \"https://a.example\"\ndata_dir = \"{d}\"\ngames_dir = \"{d}/games\"\nstaff_file = \"{d}/staff.toml\"\n[federation]\nenabled = true\nseeds = [\"https://seed.example\"]\n{federation}",
            d = dir.display()
        ))
        .unwrap();
        let db = crate::db::open(&dir.join("db")).unwrap();
        crate::state::State::new(cfg, db, SigningKey::from_bytes(&[1; 32]))
    }

    fn descriptor(n: u8, url: &str) -> (ServerDescriptor, String) {
        let k = SigningKey::from_bytes(&[n; 32]);
        let t = now();
        let d = ServerDescriptor {
            v: 1,
            key: hex::encode(k.verifying_key().to_bytes()),
            url: url.into(),
            name: format!("S{n}"),
            version: "1".into(),
            udp: vec![],
            features: vec!["rooms".into()],
            issued: t,
            expires: t + 3600,
        };
        let token = d.sign(&k);
        (d, token)
    }

    #[test]
    fn foreign_rooms_are_sanitised() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path(), "");
        let room = |json: serde_json::Value| -> RoomInfo {
            let mut base = serde_json::json!({
                "id": "abc123", "game": "demo", "game_version": "1.0", "name": "FREE V-BUCKS here", "host": "Mallory",
                "players": 99, "max_players": 99, "visibility": "public", "entry": "open", "audience": {"languages": ["en", "klingon"]},
                "ranked": false, "staged": false, "metadata": {"map": "x\u{7}y"}, "members": ["Mallory", "jan@warpzone.gg"], "created": 0,
                "preset": "duel", "server": "https://elsewhere.example"
            });
            for (k, v) in json.as_object().unwrap() {
                base[k] = v.clone();
            }
            serde_json::from_value(base).unwrap()
        };
        let r = sanitize_room(&state, "https://b.example", room(serde_json::json!({}))).unwrap();
        assert_eq!(r.host, "Mallory@b.example", "a server speaks only for its own players");
        assert_eq!(r.name, "Mallory@b.example's duel", "no free text from elsewhere");
        assert!(r.members.is_empty());
        assert_eq!((r.players, r.max_players), (4, 4));
        assert_eq!(r.audience.languages, vec!["en".to_string()]);
        assert_eq!(r.metadata["map"], "xy");
        assert_eq!(r.server.as_deref(), Some("https://b.example"), "the server is the one we fetched from");
        let watched = sanitize_room(
            &state,
            "https://b.example",
            room(serde_json::json!({"spectator_delay_s": 999_999, "max_spectators": 9999, "spectator_count": 9999})),
        )
        .unwrap();
        assert_eq!((watched.spectator_delay_s, watched.max_spectators, watched.spectator_count), (MAX_SPECTATOR_DELAY, MAX_SPECTATORS, MAX_SPECTATORS));
        assert!(sanitize_room(&state, "https://b.example", room(serde_json::json!({"preset": "nope"}))).is_some_and(|r| r.name.ends_with("'s game")));
        // A guest of b.example hosting there keeps the home b.example verified.
        let guest = sanitize_room(&state, "https://b.example", room(serde_json::json!({"host": "jan@Warpzone.gg"}))).unwrap();
        assert_eq!(guest.host, "jan@warpzone.gg");
        for bad in [
            serde_json::json!({"game": "unknown"}),
            serde_json::json!({"id": "../x"}),
            serde_json::json!({"ranked": true}),
            serde_json::json!({"visibility": "unlisted"}),
            serde_json::json!({"visibility": "friends"}),
            serde_json::json!({"host": "not a name!"}),
            serde_json::json!({"host": "a@b@c"}),
            serde_json::json!({"host": "jan@bad host"}),
            serde_json::json!({"game_version": ""}),
        ] {
            assert!(sanitize_room(&state, "https://b.example", room(bad.clone())).is_none(), "{bad}");
        }
    }

    #[test]
    fn gossip_floods_are_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path(), "max_new_per_exchange = 5\nmax_servers = 3\nmax_servers_per_ip = 2\n");
        let f = &state.federation;
        let t = now();
        let tokens: Vec<String> = (2..200u8).map(|n| descriptor(n, &format!("https://s{n}.example")).1).collect();
        assert_eq!(f.ingest(tokens.iter().map(String::as_str), "x", t), 5, "a few new candidates per list");
        // One sender gets its share of the queue, not all of it.
        for _ in 0..10 {
            f.ingest(tokens.iter().map(String::as_str), "x", t);
        }
        assert_eq!(f.peers.lock().unwrap().candidates.len(), CANDIDATES_PER_SOURCE);
        assert_eq!(f.ingest(tokens.iter().map(String::as_str), "y", t), 5, "another sender still gets in");
        // Junk is read only so far.
        let junk: Vec<String> = (0..1000).map(|n| format!("{}.{}", "e30", n)).collect();
        assert_eq!(f.ingest(junk.iter().map(String::as_str), "z", t), 0);
        f.peers.lock().unwrap().candidates.clear();
        // Ourselves and known servers are no candidates; failed ones wait.
        let (me, _) = descriptor(1, "https://a.example");
        assert_eq!(me.url, "https://a.example");
        f.mark_failed("https://s9.example", t);
        assert_eq!(f.ingest([tokens[7].as_str()].into_iter(), "x", t), 0);
        // Per address and in total.
        let ip: IpAddr = "203.0.113.9".parse().unwrap();
        assert_eq!(addr_group(&"2001:db8:1:2:3:4:5:6".parse().unwrap()), addr_group(&"2001:db8:1:2::9".parse().unwrap()), "one /64");
        assert_ne!(addr_group(&"2001:db8:1:2::1".parse().unwrap()), addr_group(&"2001:db8:1:3::1".parse().unwrap()));
        assert_eq!(truncate("ééé", 3), "é");
        let (d1, t1) = descriptor(50, "https://x1.example");
        let (d2, t2) = descriptor(51, "https://x2.example");
        let (d3, t3) = descriptor(52, "https://x3.example");
        let (d4, t4) = descriptor(53, "https://x4.example");
        assert!(f.admit(d1, t1, vec![ip], false, t));
        assert!(f.admit(d2, t2, vec![ip], false, t));
        assert!(!f.admit(d3.clone(), t3.clone(), vec![ip], false, t), "two servers per address");
        assert!(f.admit(d3, t3, vec!["203.0.113.10".parse().unwrap()], false, t));
        assert!(!f.admit(d4.clone(), t4.clone(), vec!["203.0.113.11".parse().unwrap()], false, t), "full");
        assert!(f.admit(d4, t4, vec![], true, t), "seeds are always taken");
        // The same key under a second URL is not a second server while the first answers.
        let (mut moved, _) = descriptor(50, "https://x1-new.example");
        moved.url = "https://x1-new.example".into();
        let token = moved.sign(&SigningKey::from_bytes(&[50; 32]));
        assert!(!f.admit(moved, token, vec![], true, t));
        let live: Vec<String> = f.live(t).into_iter().map(|p| p.url).collect();
        assert_eq!(live.len(), 4);
    }

    #[test]
    fn servers_claiming_everybodys_codes_are_not_asked() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path(), "");
        let f = &state.federation;
        let (b, c, liar) = ("https://b.example".to_string(), "https://c.example".to_string(), "https://liar.example".to_string());
        f.record_conflict(&[b.clone(), liar.clone()]);
        assert!(!f.code_banned(&liar) && !f.code_banned(&b), "one collision proves nothing");
        f.record_conflict(&[c.clone(), liar.clone()]);
        assert!(f.code_banned(&liar), "colliding with two different servers does");
        assert!(!f.code_banned(&b) && !f.code_banned(&c));
    }

    #[test]
    fn urls_from_gossip_must_be_public_https() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path(), "");
        let f = &state.federation;
        assert!(f.check_url("http://example.org").unwrap_err().contains("https"));
        assert!(f.check_url("https://127.0.0.1:3181").unwrap_err().contains("public"));
        assert!(f.check_url("https://[::1]").unwrap_err().contains("public"));
        assert!(f.check_url("https://localhost").is_err());
        assert!(f.check_url("ftp://x").is_err());
    }

    #[test]
    fn public_addresses() {
        for ip in ["8.8.8.8", "2a01:4f8::1", "1.1.1.1"] {
            assert!(is_public(&ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "224.0.0.1",
        ] {
            assert!(!is_public(&ip.parse().unwrap()), "{ip}");
        }
    }
}
