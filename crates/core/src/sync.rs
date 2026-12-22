//! Sync of settings, progress and savegames to the player's account (the flow
//! games implement is in `docs/integration.md#sync`).
//!
//! Every (local account, game) has a [`Store`]: a local cache that always
//! works, online or not, and a **journal** of writes waiting for the server.
//!
//! ```text
//! <home>/accounts/<id>/sync/<game>/kv.json        the cache: values, their server revisions, cloud saves
//! <home>/accounts/<id>/sync/<game>/journal.json   approved writes not on the server yet
//! <home>/accounts/<id>/sync/<game>/blobs/<name>   local copies of savegames
//! ```
//!
//! Three kinds of writes:
//!
//! * [`Store::set`] — **progress**: stays a local change until the player
//!   agrees to upload ([`Store::upload`] after "Upload your progress?", or
//!   automatically once they chose "Always").
//! * [`Store::set_queued`] — **settings**: queued at once. Reserved keys
//!   (`_wz.prefs`, `_wz.warp`, `_wz.player`) always are.
//! * [`Store::put_blob`] — **savegames**: a local copy now, uploaded like
//!   progress; listed with the cloud's copies by [`Store::saves`].
//!
//! The journal is flushed by [`Store::flush`] (and by `fetch`/`upload`)
//! whenever a game or the launcher runs and the server is reachable — there
//! is no daemon. The launcher calls [`flush_all`] for every account and game,
//! which sends the achievement journals ([`crate::achievements`]) as well.
//!
//! [`Store::fetch`] (while the game loads) flushes, then downloads what changed
//! on the server. Remote values that would replace different local ones are
//! not applied: they are reported as [`Pending`] for the player to decide
//! ([`Store::resolve`]: use remote, keep local, newest) — unless the player
//! chose "always" (`_wz.prefs.download`), then the newer one wins by itself.
//!
//! Every method takes the store's lock file for its short read-modify-write,
//! so a game and the launcher can use the same store at the same time;
//! network calls happen outside the lock.

use crate::accounts::Accounts;
use crate::achievements::Store as AchievementStore;
use crate::api::Api;
use crate::lockfile::{Lock, SHORT_STALE, SHORT_WAIT};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use warpzone_protocol::sync::{self as proto, Ask, BlobMeta, KvBatch, KvWrite, Prefs, SyncBlob, SyncEntry, WriteStatus};

pub use warpzone_protocol::sync::{KEY_PLAYER, KEY_PREFS, KEY_WARP};

/// A flush that holds its lock longer than this died (uploads of the largest
/// blobs on slow lines take minutes).
const FLUSH_STALE: Duration = Duration::from_secs(15 * 60);

fn now() -> i64 {
    warpzone_protocol::now()
}

fn other(m: impl Into<String>) -> Error {
    Error::Other(m.into())
}

/// This machine's name as other devices show it ("Use the newer progress
/// from *steamdeck*?"): `WARPZONE_DEVICE_NAME`, else the host name.
pub fn device_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(read_device_name).clone()
}

fn read_device_name() -> String {
    let from_env = |k: &str| std::env::var(k).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let name = from_env("WARPZONE_DEVICE_NAME")
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
        .or_else(|| from_env("COMPUTERNAME"))
        .or_else(|| from_env("HOSTNAME"))
        .unwrap_or_else(|| std::env::consts::OS.to_string());
    name.chars().filter(|c| !c.is_control()).take(proto::MAX_DEVICE_CHARS).collect()
}

// ---------------------------------------------------------------- files

/// `kv.json`.
#[derive(Serialize, Deserialize, Default, Debug)]
struct Cache {
    /// Highest server revision fetched (`since` of the next fetch).
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    entries: BTreeMap<String, Entry>,
    #[serde(default)]
    blobs: BTreeMap<String, Blob>,
    #[serde(default)]
    last_fetch: Option<i64>,
    #[serde(default)]
    last_upload: Option<i64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Entry {
    /// The local view (`null`: deleted).
    value: Value,
    /// The server revision the local value is based on (0: never there).
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    /// Changed here and not approved for upload yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    changed: bool,
    /// A newer server value, waiting for the player's decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remote: Option<SyncEntry>,
    /// Why the server refused the last upload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
struct Blob {
    /// The copy in `blobs/<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    local: Option<LocalBlob>,
    /// The server revision the local copy is based on (0: none).
    #[serde(default)]
    base_rev: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    changed: bool,
    /// Uploading found a newer cloud copy: the player decides.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    conflict: bool,
    /// The server's copy as of the last fetch or upload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cloud: Option<SyncBlob>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct LocalBlob {
    sha256: String,
    size: u64,
    meta: BlobMeta,
}

/// `journal.json`: approved writes, oldest first. Ids are never reused, so a
/// flush can tell an op it sent from one that replaced it meanwhile.
#[derive(Serialize, Deserialize, Default, Debug)]
struct Journal {
    #[serde(default)]
    next: u64,
    #[serde(default)]
    ops: Vec<Op>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Op {
    Set {
        id: u64,
        key: String,
        value: Value,
        base_rev: u64,
        updated_at: i64,
        #[serde(default)]
        force: bool,
    },
    /// Upload the current local copy of a blob.
    PutBlob {
        id: u64,
        name: String,
        #[serde(default)]
        force: bool,
    },
    DeleteBlob {
        id: u64,
        name: String,
        #[serde(default)]
        force: bool,
    },
}

impl Op {
    fn id(&self) -> u64 {
        match self {
            Op::Set { id, .. } | Op::PutBlob { id, .. } | Op::DeleteBlob { id, .. } => *id,
        }
    }

    fn is_key(&self, k: &str) -> bool {
        matches!(self, Op::Set { key, .. } if key == k)
    }

    fn is_blob(&self, n: &str) -> bool {
        matches!(self, Op::PutBlob { name, .. } | Op::DeleteBlob { name, .. } if name == n)
    }
}

impl Journal {
    fn next_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn has_key(&self, k: &str) -> bool {
        self.ops.iter().any(|o| o.is_key(k))
    }

    fn has_blob(&self, n: &str) -> bool {
        self.ops.iter().any(|o| o.is_blob(n))
    }

    /// Queue `e`'s value for `key`, replacing a queued older value (with a
    /// new id: a flush in flight must not take the newer value for sent).
    fn queue_set(&mut self, key: &str, e: &Entry, force: bool) {
        let base_rev = self.ops.iter().find_map(|o| match o {
            Op::Set { key: k, base_rev, .. } if k == key => Some(*base_rev),
            _ => None,
        });
        let force = force || self.ops.iter().any(|o| matches!(o, Op::Set { key: k, force: true, .. } if k == key));
        self.ops.retain(|o| !o.is_key(key));
        let id = self.next_id();
        self.ops.push(Op::Set { id, key: key.into(), value: e.value.clone(), base_rev: base_rev.unwrap_or(e.rev), updated_at: e.updated_at, force });
    }

    fn rebase_key(&mut self, key: &str, rev: u64) {
        for o in &mut self.ops {
            if let Op::Set { key: k, base_rev, .. } = o
                && k == key
            {
                *base_rev = rev;
            }
        }
    }

    fn queue_blob(&mut self, name: &str, delete: bool, force: bool) {
        self.ops.retain(|o| !o.is_blob(name));
        let id = self.next_id();
        self.ops.push(if delete { Op::DeleteBlob { id, name: name.into(), force } } else { Op::PutBlob { id, name: name.into(), force } });
    }
}

fn prefs_of(c: &Cache) -> Prefs {
    c.entries.get(KEY_PREFS).and_then(|e| serde_json::from_value(e.value.clone()).ok()).unwrap_or_default()
}

// ---------------------------------------------------------------- reports

/// How to settle remote values that differ from local ones.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Replace the local values with the server's.
    UseRemote,
    /// Keep the local values; they replace the server's at the next upload.
    KeepLocal,
    /// Per key, the one changed last (`updated_at`) wins.
    Newest,
}

/// A remote value waiting for the player's decision.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Pending {
    pub key: String,
    pub local_updated_at: i64,
    pub remote_updated_at: i64,
    pub remote_device: Option<String>,
    /// The local value changed too since the last sync (a real conflict),
    /// rather than just being older.
    pub conflict: bool,
    /// The remote side deleted the key.
    pub remote_deleted: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Rejected {
    pub key: String,
    pub message: String,
}

/// What a flush did.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct FlushReport {
    /// Writes the server took.
    pub pushed: usize,
    /// Keys and blob names the server had newer versions of: see
    /// [`Store::status`] / [`Store::saves`] and let the player decide.
    pub conflicts: Vec<String>,
    /// Writes the server refused (too large, over quota); kept as local
    /// changes.
    pub rejected: Vec<Rejected>,
    /// Writes still queued.
    pub remaining: usize,
    /// The server was not reachable.
    pub offline: bool,
    /// Another program is flushing this store right now.
    pub busy: bool,
    /// Why the flush stopped early (offline, no username yet, ...).
    pub error: Option<String>,
}

/// Where a savegame is.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SaveState {
    /// Only here (never uploaded, or deleted from the cloud).
    Local,
    /// Only in the cloud: download it to play ([`Store::download_blob`]).
    Cloud,
    /// The same here and in the cloud.
    Synced,
    /// Changed here since the last upload.
    LocalNewer,
    /// Changed in the cloud (another device) since this copy.
    CloudNewer,
    /// Changed on both sides: ask the player ([`Store::resolve_save`]).
    Conflict,
}

/// A savegame for the game's load screen: local and cloud saves in one list.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SaveInfo {
    pub name: String,
    pub state: SaveState,
    /// The local copy's description if there is one, else the cloud's.
    pub meta: BlobMeta,
    pub size: u64,
    /// Path of the local copy.
    pub local: Option<PathBuf>,
    pub cloud: Option<SyncBlob>,
    /// Queued for upload (or cloud deletion).
    pub queued: bool,
    pub error: Option<String>,
}

/// What [`Store::fetch`] found.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FetchReport {
    pub rev: u64,
    /// The journal flush that ran first.
    pub flushed: FlushReport,
    /// Keys updated from the server without asking (nothing local to
    /// replace, reserved keys, or the player chose "always").
    pub applied: Vec<String>,
    /// Remote values that would replace different local ones: ask "Use the
    /// newer progress from <device>?" and call [`Store::resolve`].
    pub pending: Vec<Pending>,
    pub saves: Vec<SaveInfo>,
    pub prefs: Prefs,
}

impl FetchReport {
    pub fn needs_prompt(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The most recent pending remote change (for the prompt's "from
    /// <device>, <time>").
    pub fn newest_pending(&self) -> Option<&Pending> {
        self.pending.iter().max_by_key(|p| p.remote_updated_at)
    }
}

/// The state of a store.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Status {
    pub account: String,
    pub game: String,
    pub rev: u64,
    /// Keys and blob names changed here, not approved for upload yet.
    pub changed: Vec<String>,
    /// Writes queued for the server.
    pub queued: usize,
    pub pending: Vec<Pending>,
    pub saves: Vec<SaveInfo>,
    pub prefs: Prefs,
    pub last_fetch: Option<i64>,
    pub last_upload: Option<i64>,
}

// ---------------------------------------------------------------- the store

/// The sync cache of one local account for one game. Cheap to create; holds
/// no file open.
#[derive(Clone, Debug)]
pub struct Store {
    accounts: Accounts,
    account: String,
    game: String,
    dir: PathBuf,
}

impl Store {
    /// The store of local account `account` (see [`Accounts`]) for `game`.
    pub fn open(accounts: &Accounts, account: &str, game: &str) -> Result<Store> {
        if !warpzone_protocol::names::valid_game_id(game) {
            return Err(other(format!("{game:?} is not a game id")));
        }
        accounts.get(account)?;
        Ok(Store { accounts: accounts.clone(), account: account.into(), game: game.into(), dir: accounts.dir(account).join("sync").join(game) })
    }

    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn game(&self) -> &str {
        &self.game
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn blob_file(&self, name: &str) -> PathBuf {
        self.dir.join("blobs").join(name)
    }

    fn load<T: serde::de::DeserializeOwned + Default>(&self, file: &str) -> Result<T> {
        self.load_raw(file).map(|(v, _)| v)
    }

    /// The parsed file and its bytes (empty if it does not exist).
    fn load_raw<T: serde::de::DeserializeOwned + Default>(&self, file: &str) -> Result<(T, Vec<u8>)> {
        match std::fs::read(self.dir.join(file)) {
            Ok(b) => Ok((serde_json::from_slice(&b).map_err(|e| other(format!("{}: {e}", self.dir.join(file).display())))?, b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((T::default(), Vec::new())),
            Err(e) => Err(e.into()),
        }
    }

    /// Run `f` on the cache and journal under the store's lock and write
    /// back what changed.
    fn with<T>(&self, f: impl FnOnce(&mut Cache, &mut Journal) -> Result<T>) -> Result<T> {
        let _l = Lock::acquire(&self.dir.join(".lock"), SHORT_WAIT, SHORT_STALE)?;
        let (mut c, c_was): (Cache, _) = self.load_raw("kv.json")?;
        let (mut j, j_was): (Journal, _) = self.load_raw("journal.json")?;
        let player_was = c.entries.get(KEY_PLAYER).map(|e| e.value.clone());
        let r = f(&mut c, &mut j)?;
        let player = c.entries.get(KEY_PLAYER).map(|e| e.value.clone());
        if player != player_was {
            // `_wz.player` is the settings file's synced twin: keep the file in
            // step, under this lock so two programs cannot interleave.
            self.mirror_player(&player.unwrap_or(Value::Null))?;
        }
        let c_now = serde_json::to_vec(&c).expect("serialisable");
        if c_now != c_was {
            crate::paths::write_atomic(&self.dir.join("kv.json"), &c_now)?;
        }
        let j_now = serde_json::to_vec_pretty(&j).expect("serialisable");
        if j_now != j_was {
            crate::paths::write_atomic(&self.dir.join("journal.json"), &j_now)?;
        }
        Ok(r)
    }

    fn read<T>(&self, f: impl FnOnce(&Cache, &Journal) -> T) -> Result<T> {
        let _l = Lock::acquire(&self.dir.join(".lock"), SHORT_WAIT, SHORT_STALE)?;
        let c: Cache = self.load("kv.json")?;
        let j: Journal = self.load("journal.json")?;
        Ok(f(&c, &j))
    }

    // ------------------------------------------------------------ values

    /// The local value of `key` (with local changes), `None` if unset.
    pub fn get(&self, key: &str) -> Result<Option<Value>> {
        self.read(|c, _| c.entries.get(key).map(|e| e.value.clone()).filter(|v| !v.is_null()))
    }

    /// Every local value (reserved keys included).
    pub fn entries(&self) -> Result<BTreeMap<String, Value>> {
        self.read(|c, _| c.entries.iter().filter(|(_, e)| !e.value.is_null()).map(|(k, e)| (k.clone(), e.value.clone())).collect())
    }

    /// Change progress: a local change, uploaded once the player agrees
    /// ([`Store::upload`]) — or queued at once if they chose "always" or
    /// `key` is reserved. `Value::Null` deletes the key.
    pub fn set(&self, key: &str, value: Value) -> Result<()> {
        self.write(key, value, false)
    }

    /// Change a setting: queued for upload at once.
    pub fn set_queued(&self, key: &str, value: Value) -> Result<()> {
        self.write(key, value, true)
    }

    fn write(&self, key: &str, value: Value, queue: bool) -> Result<()> {
        if !proto::valid_key(key) {
            return Err(other(format!("{key:?} is not a sync key (1-128 of A-Z a-z 0-9 . _ - / :)")));
        }
        proto::check_value(key, &value).map_err(other)?;
        let device = device_name();
        self.with(|c, j| {
            let queue = queue || proto::is_reserved(key) || prefs_of(c).upload == Ask::Always;
            let e = c.entries.entry(key.to_string()).or_insert_with(|| Entry {
                value: Value::Null,
                rev: 0,
                updated_at: 0,
                device: None,
                changed: false,
                remote: None,
                error: None,
            });
            if e.value == value {
                return Ok(());
            }
            if value.is_null() && e.rev == 0 && !j.has_key(key) {
                // Never reached the server: nothing to delete there.
                c.entries.remove(key);
                return Ok(());
            }
            e.value = value;
            e.updated_at = now();
            e.device = Some(device);
            e.error = None;
            if queue {
                e.changed = false;
                j.queue_set(key, e, false);
            } else if !j.has_key(key) {
                e.changed = true;
            } else {
                // Already approved for upload once: the newer value follows.
                j.queue_set(key, e, false);
            }
            Ok(())
        })
    }

    /// The player's sync answers (`_wz.prefs`), shared by all their machines.
    pub fn prefs(&self) -> Result<Prefs> {
        self.read(|c, _| prefs_of(c))
    }

    pub fn set_prefs(&self, prefs: Prefs) -> Result<()> {
        self.set_queued(KEY_PREFS, serde_json::to_value(prefs).expect("serialisable"))
    }

    /// Something changed here that the player has not agreed to upload yet
    /// (ask "Upload your progress?" on quit).
    pub fn has_local_changes(&self) -> Result<bool> {
        self.read(|c, _| c.entries.values().any(|e| e.changed) || c.blobs.values().any(|b| b.changed))
    }

    pub fn status(&self) -> Result<Status> {
        self.read(|c, j| Status {
            account: self.account.clone(),
            game: self.game.clone(),
            rev: c.rev,
            changed: c
                .entries
                .iter()
                .filter(|(_, e)| e.changed)
                .map(|(k, _)| k.clone())
                .chain(c.blobs.iter().filter(|(_, b)| b.changed).map(|(n, _)| n.clone()))
                .collect(),
            queued: j.ops.len(),
            pending: pending_of(c, j),
            saves: self.saves_of(c, j),
            prefs: prefs_of(c),
            last_fetch: c.last_fetch,
            last_upload: c.last_upload,
        })
    }

    /// Approve every local change for upload (the player said "Upload").
    /// Returns how many were queued.
    pub fn queue_changes(&self) -> Result<usize> {
        self.with(|c, j| {
            let mut n = 0;
            for (k, e) in c.entries.iter_mut().filter(|(_, e)| e.changed && e.error.is_none()) {
                e.changed = false;
                j.queue_set(k, e, false);
                n += 1;
            }
            for (name, b) in c.blobs.iter_mut().filter(|(_, b)| b.changed && !b.conflict && b.error.is_none()) {
                b.changed = false;
                j.queue_blob(name, b.local.is_none(), false);
                n += 1;
            }
            Ok(n)
        })
    }

    /// "Upload your progress?" → Upload: queue every local change and flush.
    /// Offline, the changes stay queued and go with a later flush.
    pub fn upload(&self, api: &Api) -> Result<FlushReport> {
        // Refused writes get another chance when the player asks again.
        self.with(|c, _| {
            c.entries.values_mut().for_each(|e| e.error = None);
            c.blobs.values_mut().for_each(|b| b.error = None);
            Ok(())
        })?;
        self.queue_changes()?;
        self.flush(api)
    }

    /// Upload one savegame now (the player said "upload" after a session)
    /// without approving other local changes.
    pub fn upload_blob(&self, api: &Api, name: &str) -> Result<FlushReport> {
        self.with(|c, j| {
            let b = c.blobs.get_mut(name).ok_or_else(|| other(format!("no save {name}")))?;
            if b.local.is_none() {
                return Err(other(format!("no local copy of {name}")));
            }
            if b.changed || b.error.is_some() {
                b.changed = false;
                b.error = None;
                j.queue_blob(name, false, false);
            }
            Ok(())
        })?;
        self.flush(api)
    }

    /// Settle every pending remote value ([`FetchReport::pending`]).
    pub fn resolve(&self, choice: Choice) -> Result<()> {
        self.resolve_where(choice, |_| true)
    }

    /// Settle the pending remote value of one key.
    pub fn resolve_key(&self, key: &str, choice: Choice) -> Result<()> {
        self.resolve_where(choice, |k| k == key)
    }

    fn resolve_where(&self, choice: Choice, which: impl Fn(&str) -> bool) -> Result<()> {
        self.with(|c, j| {
            let keys: Vec<String> = c.entries.iter().filter(|(k, e)| e.remote.is_some() && which(k)).map(|(k, _)| k.clone()).collect();
            for k in keys {
                let e = c.entries.get_mut(&k).expect("listed");
                let r = e.remote.clone().expect("listed");
                let remote_wins = match choice {
                    Choice::UseRemote => true,
                    Choice::KeepLocal => false,
                    Choice::Newest => r.updated_at >= e.updated_at,
                };
                if remote_wins {
                    apply(e, j, &r);
                } else {
                    rebase(e, j, &k, r.rev);
                    if !j.has_key(&k) {
                        e.changed = true;
                    }
                }
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Store the account's player settings (`Accounts::set_settings`): the
    /// synced value and the settings file, under the store's lock.
    pub(crate) fn set_player(&self, v: Value) -> Result<()> {
        self.write(KEY_PLAYER, v.clone(), true)?;
        let file = self.accounts.settings_path(&self.account, &self.game);
        self.with(|_, _| {
            let on_disk: Option<Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
            if on_disk.as_ref() != Some(&v) {
                self.mirror_player(&v)?;
            }
            Ok(())
        })
    }

    /// `_wz.player` changed: so does the settings file.
    fn mirror_player(&self, v: &Value) -> Result<()> {
        let p = self.accounts.settings_path(&self.account, &self.game);
        if v.is_null() {
            let _ = std::fs::remove_file(p);
            return Ok(());
        }
        crate::paths::write_atomic(&p, &serde_json::to_vec_pretty(v).expect("serialisable"))?;
        Ok(())
    }

    // ------------------------------------------------------------ network

    /// Send the journal to the server. Never fails for being offline (the
    /// report says so); writes stay queued until a flush gets through.
    pub fn flush(&self, api: &Api) -> Result<FlushReport> {
        let mut report = FlushReport::default();
        let Some(flush_lock) = Lock::try_acquire(&self.dir.join(".flush.lock"), FLUSH_STALE)? else {
            report.busy = true;
            report.remaining = self.read(|_, j| j.ops.len())?;
            return Ok(report);
        };
        let device = device_name();
        let mut tried: BTreeSet<u64> = BTreeSet::new();
        // Rounds: a reserved key that lost a conflict on time is queued
        // again (rebased) and goes out in the next round.
        'rounds: for _ in 0..3 {
            let ops: Vec<Op> = self.read(|_, j| j.ops.iter().filter(|o| matches!(o, Op::Set { .. }) && !tried.contains(&o.id())).cloned().collect())?;
            if ops.is_empty() {
                break;
            }
            for chunk in batches(&ops) {
                let batch = KvBatch {
                    entries: chunk
                        .iter()
                        .map(|o| match o {
                            Op::Set { key, value, base_rev, updated_at, force, .. } => {
                                KvWrite { key: key.clone(), value: value.clone(), base_rev: *base_rev, updated_at: *updated_at, force: *force }
                            }
                            _ => unreachable!("only sets"),
                        })
                        .collect(),
                    device: Some(device.clone()),
                };
                let resp = match api.sync_kv(&self.game, &batch) {
                    Ok(r) => r,
                    Err(e) => {
                        stop(&mut report, e);
                        break 'rounds;
                    }
                };
                tried.extend(chunk.iter().map(Op::id));
                self.with(|c, j| {
                    let prefs = prefs_of(c);
                    for (op, res) in chunk.iter().zip(resp.results.iter()) {
                        let Op::Set { id, key, .. } = op else { continue };
                        settle_kv(c, j, *id, key, res, prefs, &mut report);
                    }
                    Ok(())
                })?;
            }
        }
        if report.error.is_none() {
            self.flush_blobs(api, &device, &mut report, &flush_lock)?;
        }
        self.with(|c, j| {
            if report.pushed > 0 {
                c.last_upload = Some(now());
            }
            report.remaining = j.ops.len();
            Ok(())
        })?;
        Ok(report)
    }

    fn flush_blobs(&self, api: &Api, device: &str, report: &mut FlushReport, flush_lock: &Lock) -> Result<()> {
        let ops: Vec<Op> = self.read(|_, j| j.ops.iter().filter(|o| !matches!(o, Op::Set { .. })).cloned().collect())?;
        if ops.is_empty() {
            return Ok(());
        }
        // One small request first: it renews an expired session (a large
        // upload refused for that would only see a broken pipe) and shows
        // conflicts and quota problems before anything big is sent.
        let since = self.read(|c, _| c.rev)?;
        let st = match api.sync_state(&self.game, since) {
            Ok(st) => st,
            Err(e) => {
                stop(report, e);
                return Ok(());
            }
        };
        let ops: Vec<Op> = self.with(|c, j| {
            let mut used = st.usage.blob_bytes;
            for op in &ops {
                let Op::PutBlob { id, name, force } = op else { continue };
                let Some(b) = c.blobs.get_mut(name) else { continue };
                let Some(local) = b.local.clone() else { continue };
                let cloud = st.blobs.iter().find(|x| &x.name == name);
                let refuse = if local.size > st.usage.blob_max {
                    Some(format!("larger than the server takes ({} MB)", st.usage.blob_max / 1024 / 1024))
                } else if used - cloud.map_or(0, |x| x.size).min(used) + local.size > st.usage.blob_quota {
                    Some(format!("over the savegame quota of {} MB", st.usage.blob_quota / 1024 / 1024))
                } else {
                    None
                };
                if let Some(message) = refuse {
                    j.ops.retain(|o| o.id() != *id);
                    b.changed = true;
                    b.error = Some(message.clone());
                    report.rejected.push(Rejected { key: name.clone(), message });
                    continue;
                }
                used = used - cloud.map_or(0, |x| x.size).min(used) + local.size;
                if let Some(x) = cloud
                    && !*force
                    && x.rev != b.base_rev
                    && x.sha256 != local.sha256
                {
                    j.ops.retain(|o| o.id() != *id);
                    b.cloud = Some(x.clone());
                    b.conflict = true;
                    report.conflicts.push(name.clone());
                }
            }
            let left: BTreeSet<u64> = j.ops.iter().map(Op::id).collect();
            Ok(ops.into_iter().filter(|o| left.contains(&o.id())).collect())
        })?;
        for op in ops {
            flush_lock.refresh();
            match &op {
                Op::PutBlob { id, name, force } => {
                    let (local, base_rev) = self.read(|c, _| c.blobs.get(name).map(|b| (b.local.clone(), b.base_rev)).unwrap_or((None, 0)))?;
                    let Some(local) = local else {
                        self.with(|_, j| {
                            j.ops.retain(|o| o.id() != *id);
                            Ok(())
                        })?;
                        continue;
                    };
                    let data = match std::fs::read(self.blob_file(name)) {
                        Ok(d) => d,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            // Deleted behind our back: there is nothing to upload.
                            self.with(|c, j| {
                                j.ops.retain(|o| o.id() != *id);
                                if let Some(b) = c.blobs.get_mut(name) {
                                    b.local = None;
                                    b.changed = false;
                                    if b.cloud.is_none() {
                                        c.blobs.remove(name);
                                    }
                                }
                                Ok(())
                            })?;
                            continue;
                        }
                        Err(e) => return Err(e.into()),
                    };
                    let sha = hex::encode(Sha256::digest(&data));
                    if sha != local.sha256 {
                        // Replaced since it was stored (by `put_blob` racing us, or
                        // by hand): the file is what counts, upload what it holds.
                        self.with(|c, _| {
                            if let Some(l) = c.blobs.get_mut(name).and_then(|b| b.local.as_mut()) {
                                l.sha256 = sha.clone();
                                l.size = data.len() as u64;
                            }
                            Ok(())
                        })?;
                    }
                    match api.sync_put_blob(&self.game, name, &data, &local.meta, base_rev, *force, Some(device)) {
                        Ok(r) => self.with(|c, j| {
                            j.ops.retain(|o| o.id() != *id);
                            let b = c.blobs.entry(name.clone()).or_default();
                            match r.status {
                                WriteStatus::Ok => {
                                    report.pushed += 1;
                                    if let Some(sb) = r.blob {
                                        // A newer local copy saved meanwhile builds on
                                        // this upload, not on what was there before.
                                        b.base_rev = sb.rev;
                                        b.conflict = false;
                                        b.cloud = Some(sb);
                                    }
                                }
                                WriteStatus::Conflict => {
                                    b.cloud = r.blob;
                                    b.conflict = true;
                                    report.conflicts.push(name.clone());
                                }
                                WriteStatus::Rejected => {
                                    b.changed = true;
                                    b.error = Some("refused by the server".into());
                                    report.rejected.push(Rejected { key: name.clone(), message: "refused by the server".into() });
                                }
                            }
                            Ok(())
                        })?,
                        Err(Error::Api { status: 413 | 507 | 400, message, .. }) => self.with(|c, j| {
                            j.ops.retain(|o| o.id() != *id);
                            let b = c.blobs.entry(name.clone()).or_default();
                            b.changed = true;
                            b.error = Some(message.clone());
                            report.rejected.push(Rejected { key: name.clone(), message });
                            Ok(())
                        })?,
                        Err(e) => {
                            stop(report, e);
                            return Ok(());
                        }
                    }
                }
                Op::DeleteBlob { id, name, force } => {
                    let base = self.read(|c, _| c.blobs.get(name).and_then(|b| b.cloud.as_ref().map(|x| x.rev)))?;
                    match api.sync_delete_blob(&self.game, name, if *force { None } else { base }) {
                        Ok(r) => self.with(|c, j| {
                            j.ops.retain(|o| o.id() != *id);
                            let b = c.blobs.entry(name.clone()).or_default();
                            if r.status == WriteStatus::Ok {
                                report.pushed += 1;
                                b.cloud = None;
                                b.base_rev = 0;
                            } else {
                                b.cloud = r.blob;
                                report.conflicts.push(name.clone());
                            }
                            if b.local.is_none() && b.cloud.is_none() {
                                c.blobs.remove(name);
                            }
                            Ok(())
                        })?,
                        Err(Error::Api { status: 404, .. }) => self.with(|c, j| {
                            j.ops.retain(|o| o.id() != *id);
                            if let Some(b) = c.blobs.get_mut(name) {
                                b.cloud = None;
                                b.base_rev = 0;
                                if b.local.is_none() {
                                    c.blobs.remove(name);
                                }
                            }
                            Ok(())
                        })?,
                        Err(e) => {
                            stop(report, e);
                            return Ok(());
                        }
                    }
                }
                Op::Set { .. } => {}
            }
        }
        Ok(())
    }

    /// While the game loads: flush the journal, then download what changed
    /// on the server since the last fetch. Fails only when the server is not
    /// reachable (play on with the local cache) or files cannot be written.
    pub fn fetch(&self, api: &Api) -> Result<FetchReport> {
        let flushed = self.flush(api)?;
        let since = self.read(|c, _| c.rev)?;
        let mut st = api.sync_state(&self.game, since)?;
        if st.rev < since {
            // The server forgot revisions (restored from a backup): start over.
            st = api.sync_state(&self.game, 0)?;
        }
        let report = self.with(|c, j| {
            let mut applied = Vec::new();
            // Reserved keys first: `_wz.prefs` decides how the rest is applied.
            let mut entries = st.entries.clone();
            entries.sort_by_key(|e| !proto::is_reserved(&e.key));
            for s in entries {
                let prefs = prefs_of(c);
                if take_remote(c, j, s.clone(), prefs) {
                    applied.push(s.key);
                }
            }
            let server: BTreeMap<&str, &SyncBlob> = st.blobs.iter().map(|b| (b.name.as_str(), b)).collect();
            let names: Vec<String> = c.blobs.keys().cloned().collect();
            for name in names {
                if server.contains_key(name.as_str()) {
                    continue;
                }
                let queued = j.has_blob(&name);
                let b = c.blobs.get_mut(&name).expect("listed");
                if b.cloud.take().is_some() && !queued {
                    // Deleted in the cloud: the local copy stays, as a local save.
                    b.base_rev = 0;
                    b.conflict = false;
                }
                if b.local.is_none() && !queued {
                    c.blobs.remove(&name);
                }
            }
            for sb in &st.blobs {
                let b = c.blobs.entry(sb.name.clone()).or_default();
                if b.local.as_ref().is_some_and(|l| l.sha256 == sb.sha256) {
                    b.base_rev = sb.rev;
                    b.conflict = false;
                    b.changed = false;
                    j.ops.retain(|o| !matches!(o, Op::PutBlob { name, .. } if name == &sb.name));
                }
                b.cloud = Some(sb.clone());
            }
            c.rev = st.rev;
            c.last_fetch = Some(now());
            Ok(FetchReport { rev: c.rev, flushed, applied, pending: pending_of(c, j), saves: self.saves_of(c, j), prefs: prefs_of(c) })
        })?;
        Ok(report)
    }

    // ------------------------------------------------------------ blobs

    /// Store a savegame here (`blobs/<name>`), uploaded like progress (after
    /// the player agrees, or at once with "always"). `meta.updated_at` 0 =
    /// now.
    pub fn put_blob(&self, name: &str, data: &[u8], mut meta: BlobMeta) -> Result<()> {
        if !proto::valid_blob_name(name) {
            return Err(other(format!("{name:?} is not a save name (1-64 of A-Z a-z 0-9 . _ -)")));
        }
        let meta_len = serde_json::to_vec(&meta).map(|v| v.len()).unwrap_or(0);
        if meta_len > proto::MAX_META_BYTES {
            return Err(other("save description too large"));
        }
        if meta.updated_at == 0 {
            meta.updated_at = now();
        }
        let sha = hex::encode(Sha256::digest(data));
        let tmp = self.dir.join("blobs").join(format!(".put-{}", hex::encode(rand::random::<[u8; 6]>())));
        if let Some(p) = tmp.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&tmp, data)?;
        let r = self.with(|c, j| {
            let always = prefs_of(c).upload == Ask::Always;
            let b = c.blobs.entry(name.to_string()).or_default();
            let local = LocalBlob { sha256: sha.clone(), size: data.len() as u64, meta };
            if b.local.as_ref() == Some(&local) {
                return Ok(false);
            }
            std::fs::rename(&tmp, self.blob_file(name))?;
            b.local = Some(local);
            b.error = None;
            let cloud_rev = b.cloud.as_ref().filter(|x| x.sha256 == sha).map(|x| x.rev);
            if let Some(rev) = cloud_rev {
                b.base_rev = rev;
                b.changed = false;
                j.ops.retain(|o| !o.is_blob(name));
            } else if always || j.has_blob(name) {
                b.changed = false;
                j.queue_blob(name, false, false);
            } else {
                b.changed = true;
            }
            Ok(true)
        });
        if !matches!(r, Ok(true)) {
            let _ = std::fs::remove_file(&tmp);
        }
        r.map(|_| ())
    }

    /// [`Store::put_blob`] from a file.
    pub fn put_blob_file(&self, name: &str, src: &Path, meta: BlobMeta) -> Result<()> {
        self.put_blob(name, &std::fs::read(src)?, meta)
    }

    /// Path of the local copy of a save, if there is one.
    pub fn blob_path(&self, name: &str) -> Result<Option<PathBuf>> {
        let has = self.read(|c, _| c.blobs.get(name).is_some_and(|b| b.local.is_some()))?;
        Ok(has.then(|| self.blob_file(name)))
    }

    /// Delete a save here; with `cloud`, also from the account (queued).
    pub fn delete_blob(&self, name: &str, cloud: bool) -> Result<()> {
        self.with(|c, j| {
            let Some(b) = c.blobs.get_mut(name) else { return Ok(()) };
            if b.local.take().is_some() {
                let _ = std::fs::remove_file(self.blob_file(name));
            }
            b.changed = false;
            b.conflict = false;
            j.ops.retain(|o| !matches!(o, Op::PutBlob { name: n, .. } if n == name));
            if cloud && b.cloud.is_some() {
                j.queue_blob(name, true, false);
            } else if b.cloud.is_none() {
                c.blobs.remove(name);
            }
            Ok(())
        })
    }

    /// Local and cloud saves in one list, newest first.
    pub fn saves(&self) -> Result<Vec<SaveInfo>> {
        self.read(|c, j| self.saves_of(c, j))
    }

    fn saves_of(&self, c: &Cache, j: &Journal) -> Vec<SaveInfo> {
        let mut v: Vec<SaveInfo> = c
            .blobs
            .iter()
            .filter(|(_, b)| b.local.is_some() || b.cloud.is_some())
            .map(|(name, b)| {
                let queued = j.has_blob(name);
                let state = match (&b.local, &b.cloud) {
                    (Some(_), None) => SaveState::Local,
                    (None, _) => SaveState::Cloud,
                    (Some(l), Some(x)) if l.sha256 == x.sha256 => SaveState::Synced,
                    (Some(_), Some(x)) => {
                        let cloud_moved = x.rev != b.base_rev;
                        let local_moved = b.changed || queued;
                        match (b.conflict || (local_moved && cloud_moved), local_moved) {
                            (true, _) => SaveState::Conflict,
                            (false, true) => SaveState::LocalNewer,
                            (false, false) if cloud_moved => SaveState::CloudNewer,
                            (false, false) => SaveState::LocalNewer,
                        }
                    }
                };
                SaveInfo {
                    name: name.clone(),
                    state,
                    meta: b.local.as_ref().map(|l| l.meta.clone()).or_else(|| b.cloud.as_ref().map(|x| x.meta.clone())).unwrap_or_default(),
                    size: b.local.as_ref().map(|l| l.size).or_else(|| b.cloud.as_ref().map(|x| x.size)).unwrap_or(0),
                    local: b.local.as_ref().map(|_| self.blob_file(name)),
                    cloud: b.cloud.clone(),
                    queued,
                    error: b.error.clone(),
                }
            })
            .collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.meta.updated_at));
        v
    }

    /// Download a cloud save into the local copy and return its path. A
    /// different local copy with changes of its own is kept as a conflict
    /// copy (`<name>.conflict-<time>`, listed as a local save).
    pub fn download_blob(&self, api: &Api, name: &str) -> Result<PathBuf> {
        let cloud = self.read(|c, _| c.blobs.get(name).and_then(|b| b.cloud.clone()))?.ok_or_else(|| other(format!("no cloud save {name}")))?;
        let tmp = self.dir.join("blobs").join(format!(".get-{}", hex::encode(rand::random::<[u8; 6]>())));
        if let Err(e) = api.sync_get_blob_sized(&self.game, name, &cloud.sha256, cloud.size, &tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        let dest = self.blob_file(name);
        self.with(|c, j| {
            let queued = j.has_blob(name);
            let b = c.blobs.entry(name.to_string()).or_default();
            if let Some(l) = b.local.clone()
                && l.sha256 != cloud.sha256
                && (b.changed || b.conflict || queued)
            {
                let stem = &name[..name.len().min(36)];
                let mut copy = format!("{stem}.conflict-{}", now());
                let mut n = 1;
                while c.blobs.contains_key(&copy) || self.blob_file(&copy).exists() {
                    n += 1;
                    copy = format!("{stem}.conflict-{}-{n}", now());
                }
                std::fs::rename(&dest, self.blob_file(&copy))?;
                c.blobs.insert(copy, Blob { local: Some(l), changed: true, ..Default::default() });
            }
            let b = c.blobs.entry(name.to_string()).or_default();
            std::fs::rename(&tmp, &dest)?;
            b.local = Some(LocalBlob { sha256: cloud.sha256.clone(), size: cloud.size, meta: cloud.meta.clone() });
            b.base_rev = cloud.rev;
            b.changed = false;
            b.conflict = false;
            b.error = None;
            b.cloud = Some(cloud.clone());
            j.ops.retain(|o| !matches!(o, Op::PutBlob { name: n, .. } if n == name));
            Ok(())
        })?;
        Ok(dest)
    }

    /// Settle a save in [`SaveState::Conflict`] (or any differing pair):
    /// use the cloud's (download; the local one becomes a conflict copy),
    /// keep the local one (it overwrites the cloud's with the next flush), or
    /// the newer of the two.
    pub fn resolve_save(&self, api: &Api, name: &str, choice: Choice) -> Result<()> {
        let (local_t, cloud_t) = self.read(|c, _| {
            let b = c.blobs.get(name);
            (b.and_then(|b| b.local.as_ref().map(|l| l.meta.updated_at)), b.and_then(|b| b.cloud.as_ref().map(|x| x.meta.updated_at.max(x.updated_at))))
        })?;
        let cloud_wins = match choice {
            Choice::UseRemote => true,
            Choice::KeepLocal => false,
            Choice::Newest => cloud_t.unwrap_or(i64::MIN) >= local_t.unwrap_or(i64::MIN),
        };
        if cloud_wins {
            self.download_blob(api, name).map(|_| ())
        } else {
            self.with(|c, j| {
                if let Some(b) = c.blobs.get_mut(name)
                    && b.local.is_some()
                {
                    b.conflict = false;
                    b.changed = false;
                    b.error = None;
                    j.queue_blob(name, false, true);
                }
                Ok(())
            })
        }
    }
}

/// Split queued sets into requests of at most `MAX_BATCH` entries and about
/// 1 MiB (the server takes 4 MiB per request).
fn batches(ops: &[Op]) -> Vec<&[Op]> {
    let mut out = Vec::new();
    let (mut start, mut bytes) = (0, 0usize);
    for (i, o) in ops.iter().enumerate() {
        let size = match o {
            Op::Set { key, value, .. } => key.len() + value.to_string().len() + 64,
            _ => 64,
        };
        if i > start && (i - start >= proto::MAX_BATCH || bytes + size > proto::MAX_KV_BYTES) {
            out.push(&ops[start..i]);
            start = i;
            bytes = 0;
        }
        bytes += size;
    }
    if start < ops.len() {
        out.push(&ops[start..]);
    }
    out
}

/// End a flush: the server is unreachable or refuses this account for now.
pub(crate) fn stop(report: &mut FlushReport, e: Error) {
    report.offline = matches!(e, Error::Network(_));
    report.error = Some(match &e {
        Error::Api { code, .. } if code == "needs_account" => "this account has no username on the server yet".into(),
        e => e.to_string(),
    });
}

/// Apply one result of a KV batch.
fn settle_kv(c: &mut Cache, j: &mut Journal, id: u64, key: &str, res: &proto::KvResult, prefs: Prefs, report: &mut FlushReport) {
    let e = c.entries.entry(key.to_string()).or_insert_with(|| Entry {
        value: Value::Null,
        rev: 0,
        updated_at: 0,
        device: None,
        changed: false,
        remote: None,
        error: None,
    });
    match res.status {
        WriteStatus::Ok => {
            report.pushed += 1;
            j.ops.retain(|o| o.id() != id);
            // A newer local value queued meanwhile now builds on this write.
            e.rev = res.rev;
            j.rebase_key(key, res.rev);
            if e.remote.as_ref().is_some_and(|r| r.rev <= res.rev) {
                e.remote = None;
            }
        }
        WriteStatus::Conflict => {
            let Some(s) = res.server.clone() else {
                j.ops.retain(|o| o.id() != id);
                return;
            };
            if proto::is_reserved(key) || prefs.download == Ask::Always {
                if e.updated_at > s.updated_at {
                    // Ours is newer: build on theirs and send it again, under
                    // a new id (this flush skips ids it has tried).
                    e.rev = s.rev;
                    e.remote = None;
                    j.ops.retain(|o| o.id() != id);
                    if j.has_key(key) {
                        j.rebase_key(key, s.rev);
                    } else {
                        j.queue_set(key, &e.clone(), false);
                    }
                } else {
                    apply(e, j, &s);
                }
            } else {
                j.ops.retain(|o| !o.is_key(key));
                e.changed = true;
                e.remote = Some(s);
                report.conflicts.push(key.to_string());
            }
        }
        WriteStatus::Rejected => {
            j.ops.retain(|o| !o.is_key(key));
            let message = res.message.clone().unwrap_or_else(|| "refused by the server".into());
            e.changed = true;
            e.error = Some(message.clone());
            report.rejected.push(Rejected { key: key.to_string(), message });
        }
    }
}

/// The server value replaces the local one.
fn apply(e: &mut Entry, j: &mut Journal, s: &SyncEntry) {
    e.value = s.value.clone();
    e.rev = s.rev;
    e.updated_at = s.updated_at;
    e.device = s.device.clone();
    e.changed = false;
    e.remote = None;
    e.error = None;
    j.ops.retain(|o| !o.is_key(&s.key));
}

/// The local value stays and now builds on server revision `rev`.
fn rebase(e: &mut Entry, j: &mut Journal, key: &str, rev: u64) {
    e.rev = rev;
    e.remote = None;
    j.rebase_key(key, rev);
}

/// Take one entry from a fetch. Returns whether it was applied (rather
/// than left pending or ignored).
fn take_remote(c: &mut Cache, j: &mut Journal, s: SyncEntry, prefs: Prefs) -> bool {
    let queued = j.has_key(&s.key);
    let Some(e) = c.entries.get_mut(&s.key) else {
        if s.value.is_null() {
            return false;
        }
        let mut e = Entry { value: Value::Null, rev: 0, updated_at: 0, device: None, changed: false, remote: None, error: None };
        apply(&mut e, j, &s);
        c.entries.insert(s.key.clone(), e);
        return true;
    };
    if e.rev >= s.rev || e.remote.as_ref().is_some_and(|r| r.rev >= s.rev) {
        return false;
    }
    let dirty = e.changed || queued;
    if !dirty && (e.value == s.value || e.value.is_null()) {
        // Nothing local to lose.
        let same = e.value == s.value;
        apply(e, j, &s);
        return !same;
    }
    if proto::is_reserved(&s.key) || prefs.download == Ask::Always {
        if dirty && e.updated_at > s.updated_at {
            rebase(e, j, &s.key, s.rev);
            false
        } else {
            apply(e, j, &s);
            true
        }
    } else {
        e.remote = Some(s);
        false
    }
}

fn pending_of(c: &Cache, j: &Journal) -> Vec<Pending> {
    c.entries
        .iter()
        .filter_map(|(k, e)| {
            let r = e.remote.as_ref()?;
            Some(Pending {
                key: k.clone(),
                local_updated_at: e.updated_at,
                remote_updated_at: r.updated_at,
                remote_device: r.device.clone(),
                conflict: e.changed || j.has_key(k),
                remote_deleted: r.value.is_null(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- all stores

/// Games with a sync cache for a local account.
pub fn games_of(accounts: &Accounts, account: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(accounts.dir(account).join("sync"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|g| warpzone_protocol::names::valid_game_id(g))
        .collect();
    v.sort();
    v
}

/// Writes of a local account (all games) not on the server yet: queued, or
/// changed and not approved.
pub fn unsynced_count(accounts: &Accounts, account: &str) -> usize {
    games_of(accounts, account)
        .iter()
        .filter_map(|g| Store::open(accounts, account, g).ok())
        .filter_map(|s| s.status().ok())
        .map(|st| st.queued + st.changed.len())
        .sum()
}

/// Queued writes of every account and game (for a launcher's status line).
pub fn queued_total(accounts: &Accounts) -> usize {
    let Ok(list) = accounts.list() else { return 0 };
    let writes: usize = list
        .iter()
        .flat_map(|a| games_of(accounts, &a.id).into_iter().map(move |g| (a.id.clone(), g)))
        .filter_map(|(a, g)| Store::open(accounts, &a, &g).ok())
        .filter_map(|s| s.read(|_, j| j.ops.len()).ok())
        .sum();
    writes + list.iter().map(|a| crate::achievements::unsynced_count(accounts, &a.id)).sum::<usize>()
}

/// One store's result of [`flush_all`].
#[derive(Debug)]
pub struct FlushOutcome {
    pub account: String,
    pub game: String,
    pub result: Result<FlushReport>,
}

/// Flush the journal of every game of every local account — what the
/// launcher does while it runs (no daemon: call it on start and every few
/// minutes from a background thread; it blocks on the network). Claims
/// pending account names on the way (`Accounts::reconcile`). Accounts
/// registered on another server flush to that one.
pub fn flush_all(accounts: &Accounts, server: &str) -> Vec<FlushOutcome> {
    let _ = accounts.reconcile(server);
    let Ok(list) = accounts.list() else { return Vec::new() };
    let mut out = Vec::new();
    // A server that did not answer is not asked again in this round; other
    // servers (accounts registered elsewhere) still are.
    let mut offline: BTreeSet<String> = BTreeSet::new();
    for a in list {
        let target = a.server.clone().unwrap_or_else(|| server.to_string());
        if offline.contains(&target) {
            continue;
        }
        let games: Vec<String> = games_of(accounts, &a.id)
            .into_iter()
            .filter(|g| Store::open(accounts, &a.id, g).and_then(|s| s.read(|_, j| !j.ops.is_empty())).unwrap_or(false))
            .collect();
        let unlocked: Vec<AchievementStore> = crate::achievements::games_of(accounts, &a.id)
            .iter()
            .filter_map(|g| AchievementStore::open(accounts, &a.id, g).ok())
            .filter(|s| s.queued().is_ok_and(|n| n > 0))
            .collect();
        if games.is_empty() && unlocked.is_empty() {
            continue;
        }
        let api = match accounts.api(&a.id, &target) {
            Ok(api) => api,
            Err(e) => {
                out.push(FlushOutcome { account: a.id.clone(), game: String::new(), result: Err(e) });
                continue;
            }
        };
        let mut reached = true;
        for g in games {
            let result = Store::open(accounts, &a.id, &g).and_then(|s| s.flush(&api));
            let unreachable = result.as_ref().is_ok_and(|r| r.offline);
            out.push(FlushOutcome { account: a.id.clone(), game: g, result });
            if unreachable {
                offline.insert(target.clone());
                reached = false;
                break;
            }
        }
        for s in &unlocked {
            if !reached {
                break;
            }
            let result = s.flush(&api);
            reached = !result.as_ref().is_ok_and(|r| r.offline);
            if !reached {
                offline.insert(target.clone());
            }
            out.push(FlushOutcome { account: a.id.clone(), game: s.game().to_string(), result });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let s = acc.sync("primary", "demo").unwrap();
        (dir, s)
    }

    #[test]
    fn local_changes_and_queue() {
        let (_d, s) = store();
        s.set("progress", json!({"level": 3})).unwrap();
        assert_eq!(s.get("progress").unwrap(), Some(json!({"level": 3})));
        assert!(s.has_local_changes().unwrap());
        assert_eq!(s.status().unwrap().queued, 0);
        s.set_queued("volume", json!(0.5)).unwrap();
        s.set("_wz.warp", json!({"mode": "vs"})).unwrap();
        let st = s.status().unwrap();
        assert_eq!(st.queued, 2, "settings and reserved keys are queued at once");
        assert_eq!(st.changed, ["progress"]);
        assert_eq!(s.queue_changes().unwrap(), 1);
        assert!(!s.has_local_changes().unwrap());
        // A newer value of a queued key replaces it in the journal.
        s.set("progress", json!({"level": 4})).unwrap();
        let j: Journal = s.load("journal.json").unwrap();
        assert_eq!(j.ops.len(), 3);
        assert!(j.ops.iter().any(|o| matches!(o, Op::Set { key, value, .. } if key == "progress" && value == &json!({"level": 4}))));
        // Deleting a key that never reached the server forgets it.
        s.set("scratch", json!(1)).unwrap();
        s.set("scratch", Value::Null).unwrap();
        assert!(!s.entries().unwrap().contains_key("scratch"));
        assert!(s.set("bad key", json!(1)).is_err());
        assert!(s.set("_wz.prefs", json!({"download": "sometimes"})).is_err());
    }

    #[test]
    fn always_upload_queues_progress() {
        let (_d, s) = store();
        s.set_prefs(Prefs { download: Ask::Ask, upload: Ask::Always }).unwrap();
        s.set("progress", json!(1)).unwrap();
        assert!(!s.has_local_changes().unwrap());
        assert_eq!(s.status().unwrap().queued, 2);
    }

    fn remote(key: &str, value: Value, rev: u64, t: i64) -> SyncEntry {
        SyncEntry { key: key.into(), value, rev, updated_at: t, device: Some("deck".into()) }
    }

    #[test]
    fn remote_values_wait_for_the_player() {
        let (_d, s) = store();
        s.set("progress", json!(1)).unwrap();
        s.with(|c, j| {
            // Nothing local: applied. Different local: pending.
            assert!(take_remote(c, j, remote("unlocked", json!(["a"]), 3, 50), Prefs::default()));
            assert!(!take_remote(c, j, remote("progress", json!(2), 4, 60), Prefs::default()));
            Ok(())
        })
        .unwrap();
        assert_eq!(s.get("unlocked").unwrap(), Some(json!(["a"])));
        let st = s.status().unwrap();
        assert_eq!(st.pending.len(), 1);
        assert!(st.pending[0].conflict);
        assert_eq!(st.pending[0].remote_device.as_deref(), Some("deck"));
        s.resolve(Choice::KeepLocal).unwrap();
        let e = s.read(|c, _| c.entries["progress"].clone()).unwrap();
        assert_eq!((e.value, e.rev, e.changed), (json!(1), 4, true));
        s.with(|c, j| {
            assert!(!take_remote(c, j, remote("progress", json!(5), 6, 70), Prefs::default()));
            Ok(())
        })
        .unwrap();
        s.resolve(Choice::UseRemote).unwrap();
        assert_eq!(s.get("progress").unwrap(), Some(json!(5)));
        assert!(!s.has_local_changes().unwrap());
    }

    #[test]
    fn always_download_takes_the_newest() {
        let (_d, s) = store();
        s.set("progress", json!("local")).unwrap();
        let t = s.read(|c, _| c.entries["progress"].updated_at).unwrap();
        let always = Prefs { download: Ask::Always, upload: Ask::Ask };
        s.with(|c, j| {
            assert!(!take_remote(c, j, remote("progress", json!("older"), 2, t - 10), always));
            Ok(())
        })
        .unwrap();
        assert_eq!(s.get("progress").unwrap(), Some(json!("local")));
        s.with(|c, j| {
            assert!(take_remote(c, j, remote("progress", json!("newer"), 3, t + 10), always));
            Ok(())
        })
        .unwrap();
        assert_eq!(s.get("progress").unwrap(), Some(json!("newer")));
    }

    #[test]
    fn saves_list_and_conflict_copies() {
        let (_d, s) = store();
        s.put_blob("slot1", b"save one", BlobMeta { title: Some("Slot 1".into()), ..Default::default() }).unwrap();
        let saves = s.saves().unwrap();
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].state, SaveState::Local);
        assert_eq!(std::fs::read(saves[0].local.as_ref().unwrap()).unwrap(), b"save one");
        assert!(s.put_blob("../x", b"", BlobMeta::default()).is_err());
        s.delete_blob("slot1", false).unwrap();
        assert!(s.saves().unwrap().is_empty());
        assert!(s.blob_path("slot1").unwrap().is_none());
    }

    #[test]
    fn concurrent_writers_lose_nothing() {
        // A game and the launcher (or several games) write the same store.
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        acc.list().unwrap();
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let acc = acc.clone();
                std::thread::spawn(move || {
                    let s = acc.sync("primary", "demo").unwrap();
                    for i in 0..25 {
                        s.set_queued(&format!("t{t}/k{i}"), json!(i)).unwrap();
                        // Real writers pause between writes. Back to back, one
                        // thread re-takes the lock at once while the others
                        // poll every 5 ms, and a busy CI runner starved one past
                        // SHORT_WAIT (2026-12-22).
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        let s = acc.sync("primary", "demo").unwrap();
        assert_eq!(s.entries().unwrap().len(), 100);
        assert_eq!(s.status().unwrap().queued, 100);
        let j: Journal = s.load("journal.json").unwrap();
        let ids: BTreeSet<u64> = j.ops.iter().map(Op::id).collect();
        assert_eq!(ids.len(), 100, "ids are unique");
    }

    #[test]
    fn batches_respect_count_and_size() {
        let op = |i: u64, n: usize| Op::Set { id: i, key: format!("k{i}"), value: json!("x".repeat(n)), base_rev: 0, updated_at: 0, force: false };
        let small: Vec<Op> = (0..600).map(|i| op(i, 1)).collect();
        assert_eq!(batches(&small).iter().map(|b| b.len()).collect::<Vec<_>>(), [256, 256, 88]);
        let big: Vec<Op> = (0..40).map(|i| op(i, 60 * 1024)).collect();
        let b = batches(&big);
        assert!(b.iter().all(|c| c.len() <= 17), "about 1 MiB per request");
        assert_eq!(b.iter().map(|c| c.len()).sum::<usize>(), 40);
    }

    #[test]
    fn player_settings_mirror() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        acc.set_settings("primary", "demo", &json!({"colour": "blue"})).unwrap();
        let s = acc.sync("primary", "demo").unwrap();
        assert_eq!(s.get(KEY_PLAYER).unwrap(), Some(json!({"colour": "blue"})));
        assert_eq!(s.status().unwrap().queued, 1);
        // A newer value from another device lands in the settings file.
        s.with(|c, j| {
            j.ops.clear();
            assert!(take_remote(c, j, remote(KEY_PLAYER, json!({"colour": "green"}), 9, now() + 5), Prefs::default()));
            Ok(())
        })
        .unwrap();
        s.mirror_player(&json!({"colour": "green"})).unwrap();
        assert_eq!(acc.settings("primary", "demo").unwrap(), Some(json!({"colour": "green"})));
    }
}
