//! Achievements earned on this machine, per local account and game. Every
//! account has a [`Store`]
//! that always works, online or not, and sends what the server has not heard of
//! yet whenever one answers, like the sync journals (`crate::sync`):
//!
//! ```text
//! <home>/accounts/<id>/achievements/<game>/journal.json   what this account earned, and what is sent
//! ```
//!
//! There is no daemon: a game flushes while it runs ([`Store::flush`], which
//! `warpzone_kit::achievements` does for it), and [`crate::sync::flush_all`]
//! sends every account's while the launcher runs.
//!
//! An unlock keeps the time it happened, so one earned offline counts from then:
//! the server keeps the earliest time. It is idempotent, so a flush cut short
//! repeats nothing harmful. The server refuses ids its descriptor does not list.
//! Such an entry stays here and is tried again a day later, because a game can be
//! a step ahead of the catalog of a server.
//!
//! Only the account itself can unlock: the flush signs in with its key.
//!
//! Progress towards an achievement's `goal` (0.3.92) is kept beside the
//! unlocks: the highest value counts, and it goes only to servers with the
//! `achievement_progress` feature (an older one would take it for an unlock).

use crate::accounts::Accounts;
use crate::api::Api;
use crate::lockfile::{Lock, SHORT_STALE, SHORT_WAIT};
use crate::sync::FlushReport;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;
use warpzone_protocol::api::AchievementUnlock;
use warpzone_protocol::names::{valid_game_id, valid_slug};

/// A flush that holds its lock longer than this died.
const FLUSH_STALE: Duration = Duration::from_secs(10 * 60);
/// How long an id the server refused rests before it is tried again.
const RETRY_REFUSED: i64 = 24 * 3600;

/// One achievement of one account, as this machine knows it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Unlocked {
    pub id: String,
    /// When it was earned, Unix seconds.
    pub at: i64,
    /// The server has it.
    pub sent: bool,
    /// Why the server refused it last, if it did.
    pub refused: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Entry {
    at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    sent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused_at: Option<i64>,
}

impl Entry {
    fn due(&self, now: i64) -> bool {
        !self.sent && self.refused_at.is_none_or(|t| now - t >= RETRY_REFUSED)
    }
}

/// Progress towards a goal, as this machine knows it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Progress {
    value: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    sent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused_at: Option<i64>,
}

impl Progress {
    fn due(&self, now: i64) -> bool {
        !self.sent && self.refused_at.is_none_or(|t| now - t >= RETRY_REFUSED)
    }
}

/// `journal.json`.
#[derive(Serialize, Deserialize, Debug, Default)]
struct Journal {
    #[serde(default)]
    unlocked: BTreeMap<String, Entry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    progress: BTreeMap<String, Progress>,
}

/// The achievements of one local account for one game. Cheap to create; holds
/// no file open.
#[derive(Clone, Debug)]
pub struct Store {
    game: String,
    dir: PathBuf,
}

fn other(m: impl Into<String>) -> Error {
    Error::Other(m.into())
}

impl Store {
    /// The store of local account `account` (see [`Accounts`]) for `game`.
    pub fn open(accounts: &Accounts, account: &str, game: &str) -> Result<Store> {
        if !valid_game_id(game) {
            return Err(other(format!("{game:?} is not a game id")));
        }
        accounts.get(account)?;
        Ok(Store { game: game.into(), dir: accounts.dir(account).join("achievements").join(game) })
    }

    pub fn game(&self) -> &str {
        &self.game
    }

    fn file(&self) -> PathBuf {
        self.dir.join("journal.json")
    }

    fn load(&self) -> Result<Journal> {
        match std::fs::read(self.file()) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| other(format!("{}: {e}", self.file().display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Journal::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Run `f` on the journal under the store's lock and write it back.
    fn with<T>(&self, f: impl FnOnce(&mut Journal) -> T) -> Result<T> {
        let _l = Lock::acquire(&self.dir.join(".lock"), SHORT_WAIT, SHORT_STALE)?;
        let mut j = self.load()?;
        let r = f(&mut j);
        crate::paths::write_atomic(&self.file(), &serde_json::to_vec_pretty(&j).expect("serialisable"))?;
        Ok(r)
    }

    fn read<T>(&self, f: impl FnOnce(&Journal) -> T) -> Result<T> {
        let _l = Lock::acquire(&self.dir.join(".lock"), SHORT_WAIT, SHORT_STALE)?;
        Ok(f(&self.load()?))
    }

    /// Earned now. Returns whether it is new on this machine, so a game can show
    /// it once.
    pub fn unlock(&self, id: &str) -> Result<bool> {
        self.unlock_at(id, warpzone_protocol::now())
    }

    /// Earned at `at`, Unix seconds. An earlier time replaces a later one.
    pub fn unlock_at(&self, id: &str, at: i64) -> Result<bool> {
        if !valid_slug(id) {
            return Err(other(format!("{id:?} is not an achievement id")));
        }
        self.with(|j| match j.unlocked.get_mut(id) {
            Some(e) => {
                if at < e.at {
                    e.at = at;
                    e.sent = false;
                }
                false
            }
            None => {
                j.unlocked.insert(id.to_string(), Entry { at, sent: false, refused: None, refused_at: None });
                true
            }
        })
    }

    /// How far the player got towards `id`'s goal: the highest value counts.
    /// With the `goal` (the descriptor's, 0 when unknown) reaching it also
    /// unlocks; returns whether that unlock is new on this machine. The server
    /// unlocks at the goal on its own as well.
    pub fn progress(&self, id: &str, value: u32, goal: u32) -> Result<bool> {
        if !valid_slug(id) {
            return Err(other(format!("{id:?} is not an achievement id")));
        }
        self.with(|j| match j.progress.get_mut(id) {
            Some(p) if p.value >= value => {}
            Some(p) => {
                p.value = value;
                p.sent = false;
            }
            None => {
                j.progress.insert(id.to_string(), Progress { value, sent: false, refused: None, refused_at: None });
            }
        })?;
        if goal > 0 && value >= goal { self.unlock(id) } else { Ok(false) }
    }

    /// The progress recorded here for `id`, 0 without any.
    pub fn progress_of(&self, id: &str) -> Result<u32> {
        self.read(|j| j.progress.get(id).map_or(0, |p| p.value))
    }

    pub fn is_unlocked(&self, id: &str) -> Result<bool> {
        self.read(|j| j.unlocked.contains_key(id))
    }

    /// Everything earned, in id order.
    pub fn list(&self) -> Result<Vec<Unlocked>> {
        self.read(|j| j.unlocked.iter().map(|(id, e)| Unlocked { id: id.clone(), at: e.at, sent: e.sent, refused: e.refused.clone() }).collect())
    }

    /// Unlocks the server has not heard of yet.
    pub fn queued(&self) -> Result<usize> {
        self.read(|j| j.unlocked.values().filter(|e| !e.sent).count() + j.progress.values().filter(|p| !p.sent).count())
    }

    /// Send what is waiting. Never fails for being offline (the report says so):
    /// entries stay until a flush gets through. A server without the
    /// `achievements` feature is treated the same: it may be updated later.
    pub fn flush(&self, api: &Api) -> Result<FlushReport> {
        let mut report = FlushReport::default();
        let Some(_flush) = Lock::try_acquire(&self.dir.join(".flush.lock"), FLUSH_STALE)? else {
            report.busy = true;
            report.remaining = self.queued()?;
            return Ok(report);
        };
        let now = warpzone_protocol::now();
        let (due, progress): (Vec<(String, i64)>, Vec<(String, u32)>) = self.read(|j| {
            (
                j.unlocked.iter().filter(|(_, e)| e.due(now)).map(|(id, e)| (id.clone(), e.at)).collect(),
                j.progress.iter().filter(|(_, p)| p.due(now)).map(|(id, p)| (id.clone(), p.value)).collect(),
            )
        })?;
        if !due.is_empty() || !progress.is_empty() {
            match api.info() {
                Ok(info) if info.features.iter().any(|f| f == "achievements") => {
                    self.send(api, due, now, &mut report)?;
                    // Progress waits for a server that knows it from an unlock.
                    if report.error.is_none() && info.features.iter().any(|f| f == "achievement_progress") {
                        self.send_progress(api, progress, now, &mut report)?;
                    }
                }
                Ok(_) => report.error = Some("this server has no achievements yet".into()),
                Err(e) => crate::sync::stop(&mut report, e),
            }
        }
        report.remaining = self.queued()?;
        Ok(report)
    }

    fn send(&self, api: &Api, due: Vec<(String, i64)>, now: i64, report: &mut FlushReport) -> Result<()> {
        for (id, at) in due {
            match api.unlock_achievement(&self.game, &AchievementUnlock { id: id.clone(), at, progress: None }) {
                Ok(entry) => {
                    self.with(|j| {
                        // An earlier time that came in meanwhile is sent next time.
                        if let Some(e) = j.unlocked.get_mut(&id).filter(|e| e.at >= at) {
                            e.sent = true;
                            e.at = entry.unlocked;
                            e.refused = None;
                            e.refused_at = None;
                        }
                    })?;
                    report.pushed += 1;
                }
                Err(Error::Api { status: 400 | 404, message, .. }) => {
                    self.with(|j| {
                        if let Some(e) = j.unlocked.get_mut(&id) {
                            e.refused = Some(message.clone());
                            e.refused_at = Some(now);
                        }
                    })?;
                    report.rejected.push(crate::sync::Rejected { key: id, message });
                }
                Err(e) => {
                    crate::sync::stop(report, e);
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn send_progress(&self, api: &Api, due: Vec<(String, u32)>, now: i64, report: &mut FlushReport) -> Result<()> {
        for (id, value) in due {
            match api.unlock_achievement(&self.game, &AchievementUnlock { id: id.clone(), at: now, progress: Some(value) }) {
                Ok(entry) => {
                    self.with(|j| {
                        // A higher value that came in meanwhile is sent next time.
                        if let Some(p) = j.progress.get_mut(&id).filter(|p| p.value <= entry.progress.max(value)) {
                            p.sent = true;
                            p.value = entry.progress.max(value);
                            p.refused = None;
                            p.refused_at = None;
                        }
                        // The server's unlock counts here too.
                        if entry.unlocked > 0 && !j.unlocked.contains_key(&id) {
                            j.unlocked.insert(id.clone(), Entry { at: entry.unlocked, sent: true, refused: None, refused_at: None });
                        }
                    })?;
                    report.pushed += 1;
                }
                Err(Error::Api { status: 400 | 404, message, .. }) => {
                    self.with(|j| {
                        if let Some(p) = j.progress.get_mut(&id) {
                            p.refused = Some(message.clone());
                            p.refused_at = Some(now);
                        }
                    })?;
                    report.rejected.push(crate::sync::Rejected { key: id, message });
                }
                Err(e) => {
                    crate::sync::stop(report, e);
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Learn what the server knows of `username` for this game, so that another
    /// machine's unlocks count as earned here. Blocks.
    pub fn pull(&self, api: &Api, username: &str) -> Result<usize> {
        let remote = api.achievements(username, Some(&self.game))?;
        self.with(|j| {
            for a in remote.progress.iter().chain(&remote.achievements).filter(|a| a.progress > 0) {
                match j.progress.get_mut(&a.id) {
                    Some(p) if p.value > a.progress => {}
                    Some(p) => {
                        p.value = a.progress;
                        p.sent = true;
                    }
                    None => {
                        j.progress.insert(a.id.clone(), Progress { value: a.progress, sent: true, refused: None, refused_at: None });
                    }
                }
            }
            let mut new = 0;
            for a in remote.achievements {
                match j.unlocked.get_mut(&a.id) {
                    Some(e) if a.unlocked <= e.at => {
                        e.at = a.unlocked;
                        e.sent = true;
                    }
                    Some(_) => {}
                    None => {
                        j.unlocked.insert(a.id, Entry { at: a.unlocked, sent: true, refused: None, refused_at: None });
                        new += 1;
                    }
                }
            }
            new
        })
    }
}

/// The games of a local account that have achievements here.
pub fn games_of(accounts: &Accounts, account: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(accounts.dir(account).join("achievements"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|g| valid_game_id(g))
        .collect();
    v.sort();
    v
}

/// Unlocks of a local account (all games) not on the server yet.
pub fn unsynced_count(accounts: &Accounts, account: &str) -> usize {
    games_of(accounts, account).iter().filter_map(|g| Store::open(accounts, account, g).ok()).filter_map(|s| s.queued().ok()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Identity;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn store() -> (tempfile::TempDir, Accounts, Store) {
        let dir = tempfile::tempdir().unwrap();
        let accounts = Accounts::at(dir.path());
        let s = Store::open(&accounts, crate::accounts::PRIMARY, "demo").unwrap();
        (dir, accounts, s)
    }

    /// Answers like a server would. What each request said goes into the log.
    struct Fake {
        url: String,
        log: Arc<Mutex<Vec<String>>>,
    }

    fn answer(c: &mut std::net::TcpStream, status: &str, body: &str) {
        let _ = c.write_all(
            format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes(),
        );
    }

    /// A whole request: the head and the body come in separate writes.
    fn read_request(c: &mut std::net::TcpStream) -> String {
        let mut req = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let text = String::from_utf8_lossy(&req).to_string();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let want = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").and_then(|n| n.trim().parse::<usize>().ok()));
                if body.len() >= want.unwrap_or(0) {
                    return text;
                }
            }
            match c.read(&mut buf) {
                Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
                _ => return text,
            }
        }
    }

    fn fake(features: &'static str, respond: impl Fn(&str) -> (&'static str, String) + Send + 'static) -> Fake {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let (log, seen) = (Arc::new(Mutex::new(Vec::new())), url.clone());
        let log2 = log.clone();
        std::thread::spawn(move || {
            let identity = Identity::generate();
            for c in l.incoming().flatten() {
                let mut c = c;
                let req = read_request(&mut c);
                let line = req.lines().next().unwrap_or("").to_string();
                if line.contains("/api/v1/info") {
                    let info = serde_json::json!({ "name": "t", "version": "1", "server_key": identity.public_hex(), "public_url": seen, "udp": [],
                        "features": features.split(',').collect::<Vec<_>>(),
                        "limits": { "max_room_players": 16, "max_metadata_bytes": 1024, "max_datagram": 1100, "max_mod_mb": 1 } });
                    answer(&mut c, "200 OK", &info.to_string());
                } else if line.contains("/auth/challenge") {
                    answer(&mut c, "200 OK", r#"{"nonce":"00","expires_in":60}"#);
                } else if line.contains("/auth/login") {
                    answer(&mut c, "200 OK", r#"{"token":"t","expires_in":60,"account":{"id":1,"username":"Ann","created":0},"roles":[]}"#);
                } else {
                    log2.lock().unwrap().push(req.clone());
                    let (status, body) = respond(&req);
                    answer(&mut c, status, &body);
                }
            }
        });
        Fake { url, log }
    }

    fn api(url: &str) -> Api {
        Api::new(url, Arc::new(Identity::generate()))
    }

    fn accepted(req: &str) -> (&'static str, String) {
        let body = req.split("\r\n\r\n").nth(1).unwrap_or("{}");
        let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        ("200 OK", serde_json::json!({ "game": "demo", "id": v["id"], "unlocked": v["at"].as_i64().unwrap_or(0) - 5 }).to_string())
    }

    #[test]
    fn works_offline_and_flushes_when_a_server_answers() {
        let (_dir, _accounts, s) = store();
        assert!(s.unlock_at("first-win", 1000).unwrap(), "new");
        assert!(!s.unlock_at("first-win", 2000).unwrap(), "only once");
        assert!(s.unlock_at("ten-wins", 1500).unwrap());
        assert_eq!(s.queued().unwrap(), 2);
        assert_eq!(s.list().unwrap()[0].at, 1000, "the first time stands");
        assert!(s.is_unlocked("ten-wins").unwrap() && !s.is_unlocked("other").unwrap());

        // Nobody answers: everything stays, and that is not an error.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_url = format!("http://{}", dead.local_addr().unwrap());
        drop(dead);
        let r = s.flush(&api(&dead_url)).unwrap();
        assert!(r.offline && r.error.is_some(), "{r:?}");
        assert_eq!((r.pushed, r.remaining), (0, 2));

        // A journal survives the process: a new store reads the same file.
        let f = fake("achievements", accepted);
        let r = s.clone().flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.remaining, r.offline), (2, 0, false), "{r:?}");
        let log = f.log.lock().unwrap().clone();
        assert_eq!(log.len(), 2);
        assert!(log[0].starts_with("POST /api/v1/games/demo/achievements"), "{}", log[0]);
        assert!(log.iter().any(|r| r.contains(r#""at":1000"#)), "the time it was earned goes with it: {log:?}");
        // The server's time wins, and nothing is sent twice.
        assert_eq!(s.list().unwrap()[0].at, 995);
        assert!(s.list().unwrap().iter().all(|u| u.sent));
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!(r.pushed, 0);
        assert_eq!(f.log.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_server_without_the_feature_keeps_the_journal() {
        let (_dir, _accounts, s) = store();
        s.unlock("a").unwrap();
        let f = fake("rooms,sync", accepted);
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.remaining), (0, 1), "{r:?}");
        assert!(f.log.lock().unwrap().is_empty(), "no unlock was even tried");
    }

    #[test]
    fn refused_ids_rest_and_other_failures_stop_the_flush() {
        let (_dir, _accounts, s) = store();
        s.unlock_at("unknown", 10).unwrap();
        s.unlock_at("zzz", 11).unwrap();
        let f = fake("achievements", |req| {
            if req.contains(r#""id":"unknown""#) {
                ("404 Not Found", r#"{"error":"not_found","message":"demo has no achievement unknown"}"#.to_string())
            } else {
                accepted(req)
            }
        });
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.rejected.len(), r.remaining), (1, 1, 1), "{r:?}");
        assert!(s.list().unwrap()[0].refused.as_deref().unwrap().contains("no achievement"));
        // It stays earned here, and does not go out again at once.
        assert!(s.is_unlocked("unknown").unwrap());
        s.flush(&api(&f.url)).unwrap();
        assert_eq!(f.log.lock().unwrap().len(), 2);

        // Too many requests: nothing is lost, and the rest is not tried.
        let (_dir, _accounts, s) = store();
        s.unlock("a").unwrap();
        s.unlock("b").unwrap();
        let f = fake("achievements", |_| ("429 Too Many Requests", r#"{"error":"rate_limited","message":"slow down"}"#.to_string()));
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.remaining, r.offline), (0, 2, false), "{r:?}");
        assert_eq!(r.error.as_deref(), Some("slow down"));
        assert_eq!(f.log.lock().unwrap().len(), 1);
    }

    #[test]
    fn an_account_without_a_name_keeps_its_unlocks() {
        let (_dir, _accounts, s) = store();
        s.unlock("a").unwrap();
        let f = fake("achievements", |_| ("403 Forbidden", r#"{"error":"needs_account","message":"choose a username first"}"#.to_string()));
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!(r.remaining, 1);
        assert_eq!(r.error.as_deref(), Some("this account has no username on the server yet"));
    }

    #[test]
    fn journals_are_per_account_and_per_game() {
        let (_dir, accounts, s) = store();
        let b = accounts.create("Robin").unwrap();
        let other = Store::open(&accounts, &b.id, "demo").unwrap();
        let game = Store::open(&accounts, crate::accounts::PRIMARY, "other-game").unwrap();
        s.unlock("a").unwrap();
        assert!(other.unlock("a").unwrap(), "the same id is new for another account");
        assert!(game.unlock("a").unwrap(), "and for another game");
        assert_eq!(games_of(&accounts, crate::accounts::PRIMARY), vec!["demo", "other-game"]);
        assert_eq!(unsynced_count(&accounts, crate::accounts::PRIMARY), 2);
        assert_eq!(unsynced_count(&accounts, &b.id), 1);
        // A local account that goes takes its journal with it, after a warning.
        let check = accounts.remove_check(&b.id, None).unwrap();
        assert_eq!(check.unsynced, 1);
        accounts.remove(&b.id).unwrap();
        assert!(!accounts.dir(&b.id).exists());
    }

    #[test]
    fn what_the_server_knows_counts_here() {
        let (_dir, _accounts, s) = store();
        s.unlock_at("mine", 500).unwrap();
        let f = fake("achievements", |_| {
            (
                "200 OK",
                r#"{"username":"Ann","achievements":[{"game":"demo","id":"mine","unlocked":400},{"game":"demo","id":"elsewhere","unlocked":300}]}"#.to_string(),
            )
        });
        assert_eq!(s.pull(&api(&f.url), "Ann").unwrap(), 1);
        assert!(s.is_unlocked("elsewhere").unwrap());
        assert_eq!(s.queued().unwrap(), 0);
        assert_eq!(s.list().unwrap().iter().find(|u| u.id == "mine").unwrap().at, 400);
    }

    #[test]
    fn progress_counts_up_and_reaches_the_goal() {
        let (_dir, _accounts, s) = store();
        assert!(!s.progress("wins-10", 3, 10).unwrap());
        assert!(!s.progress("wins-10", 2, 10).unwrap(), "lower values do not count");
        assert_eq!(s.progress_of("wins-10").unwrap(), 3);
        assert_eq!(s.queued().unwrap(), 1);
        // Only to a server that knows progress: an older one would unlock.
        let f = fake("achievements", accepted);
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.remaining), (0, 1), "{r:?}");
        assert!(f.log.lock().unwrap().is_empty());
        let f = fake("achievements,achievement_progress", |_| ("200 OK", r#"{"game":"demo","id":"wins-10","unlocked":0,"progress":3}"#.to_string()));
        let r = s.flush(&api(&f.url)).unwrap();
        assert_eq!((r.pushed, r.remaining), (1, 0), "{r:?}");
        assert!(f.log.lock().unwrap()[0].contains(r#""progress":3"#));
        assert!(!s.is_unlocked("wins-10").unwrap());
        // Reaching the goal earns it here at once.
        assert!(s.progress("wins-10", 10, 10).unwrap());
        assert!(s.is_unlocked("wins-10").unwrap());
        assert_eq!(s.queued().unwrap(), 2, "the unlock and the progress");
    }

    #[test]
    fn bad_ids_are_refused() {
        let (_dir, _accounts, s) = store();
        assert!(s.unlock("Not An Id").is_err());
        assert!(Store::open(&Accounts::at("/nonexistent"), "nobody", "demo").is_err());
    }
}
