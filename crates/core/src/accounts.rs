//! Local accounts: one controller, one player, one account (player view in
//! `docs/players.md`).
//!
//! A machine holds any number of Warpzone accounts, each its own Ed25519
//! device key and each an ordinary account on the server (link codes,
//! recovery codes, everything). The key that every Warpzone program used
//! before, `<home>/identity.key`, is the **primary** account; further ones
//! live under `<home>/accounts/<id>/`.
//!
//! ```text
//! <home>/identity.key                         the primary account
//! <home>/accounts/index.json                  [LocalAccount, ...]
//! <home>/accounts/<id>/identity.key           a further account
//! <home>/accounts/<id>/settings/<game>.json   its player settings for a game (synced as `_wz.player`)
//! <home>/accounts/<id>/sync/<game>/           its sync cache (`crate::sync`)
//! <home>/accounts/<id>/achievements/<game>/   its achievements (`crate::achievements`)
//! <home>/accounts/known.json                  names of primary keys that were replaced, for when they come back
//! ```
//!
//! On Android the launcher's players arrive with every start
//! ([`Accounts::adopt_roster`]): its current player is the primary, its
//! others are further accounts marked `from_launcher`.
//!
//! (The primary account's settings and sync cache are under
//! `<home>/accounts/primary/`. When the primary key is replaced — `wz
//! restore`, an Android game adopting the launcher's player — that directory
//! goes to `<home>/accounts/shelf/<save id of the old key>/` and the new
//! key's comes back from there, so two players never share it.)
//!
//! **Save data** of a game is per account too (2026-11-06): every game
//! keeps its progress, savegames and own options in
//! [`Accounts::save_dir`] — `<home>/saves/<save id>/<game>/`, the save id
//! being the first 16 hex digits of the account's public key, so it follows
//! the key and not the local id. The machine's **current player**
//! ([`Accounts::active`], `<home>/accounts/active`) is the account a game
//! plays and saves as when nobody chose one (seat 1); the launcher's player
//! switch and a game's own seat-1 choice set it.
//!
//! Accounts are created **offline**: a new key and the chosen name as
//! `pending_name`; [`Accounts::register`] / [`Accounts::reconcile`] claim the
//! name as soon as a server is reachable. A taken name stays local and sets
//! `name_conflict`, so the game asks for another one the next time the
//! account is shown. Every call here is safe while other Warpzone programs
//! (the launcher, other games) use the same home: changes to `index.json` hold
//! a lock file.
//!
//! ```no_run
//! use warpzone_core::accounts::Accounts;
//! let accounts = Accounts::open();
//! let me = accounts.create("Alex").unwrap();          // works offline
//! let _ = accounts.reconcile(&warpzone_core::server_url()); // when online
//! let cfg = accounts.client_config(&me.id, "my-game", "1.0.0").unwrap();
//! let client = warpzone_core::client::Client::new(cfg).unwrap(); // plays as Alex
//! # drop(client);
//! ```

use crate::api::Api;
use crate::identity::Identity;
use crate::lockfile::{Lock, SHORT_STALE, SHORT_WAIT};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use warpzone_protocol::api::{Account, LinkCodeResponse, LocalPlayer, local_player_message};
use warpzone_protocol::names;

/// Local id of the account whose key is `<home>/identity.key`.
pub const PRIMARY: &str = "primary";

/// One account on this machine (an entry of `index.json`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LocalAccount {
    /// `primary` or 8 hex digits; stable for the life of the account on this
    /// machine, never shown to players.
    pub id: String,
    /// Key file, relative to the home directory.
    pub key: String,
    /// The registered username (on `server`), once known.
    #[serde(default)]
    pub username: Option<String>,
    pub created: i64,
    /// When a game last played as this account (for sorting pickers).
    #[serde(default)]
    pub last_used: i64,
    /// The name chosen while not registered yet (offline, or taken).
    #[serde(default)]
    pub pending_name: Option<String>,
    /// `pending_name` was taken or refused: ask the player for another.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub name_conflict: bool,
    /// Server account id, once registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<i64>,
    /// The server `username`/`account_id` belong to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The device key (hex public key).
    #[serde(default)]
    pub public_key: String,
    /// The player has seen this account's recovery code on this machine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recovery_shown: bool,
    /// A player of the Android launcher, mirrored here by
    /// [`Accounts::adopt_roster`]: it goes again when the launcher no longer
    /// has it (accounts the game made itself never do).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_launcher: bool,
}

/// One player of the launcher's roster ([`Accounts::adopt_roster`], the
/// `warpzone.players` extra of the Android launcher).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct RosterPlayer {
    /// The key (hex seed), as in `warpzone.identity`.
    pub seed: String,
    /// Its username on the server, when the launcher knows it.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub account_id: Option<i64>,
    /// The server the name is on (`None`: not known; the next
    /// [`Accounts::reconcile`] asks).
    #[serde(default)]
    pub server: Option<String>,
}

/// What a key was registered as, kept while the key is away (the primary
/// replaced by another player's): `<home>/accounts/known.json`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Known {
    username: String,
    #[serde(default)]
    account_id: Option<i64>,
    #[serde(default)]
    server: Option<String>,
}

/// Where an account stands with the server.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    /// Has its username.
    Registered,
    /// Name chosen, not claimed yet (offline so far).
    Pending,
    /// The chosen name is taken or not allowed: ask for another.
    NameConflict,
    /// No name at all (a primary key that never registered).
    Unnamed,
}

impl LocalAccount {
    pub fn is_primary(&self) -> bool {
        self.id == PRIMARY
    }

    pub fn state(&self) -> AccountState {
        match (&self.username, &self.pending_name) {
            (Some(_), _) => AccountState::Registered,
            (None, Some(_)) if self.name_conflict => AccountState::NameConflict,
            (None, Some(_)) => AccountState::Pending,
            (None, None) => AccountState::Unnamed,
        }
    }

    pub fn is_registered(&self) -> bool {
        self.username.is_some()
    }

    /// What to show: the username, else the chosen name, else "Player".
    pub fn display_name(&self) -> &str {
        self.username.as_deref().or(self.pending_name.as_deref()).unwrap_or("Player")
    }
}

/// Result of trying to claim an account's name.
#[derive(Debug, Clone, PartialEq)]
pub enum RegisterOutcome {
    /// Claimed just now.
    Registered(Account),
    /// The key already had an account (the primary of an older install,
    /// or registered by another program meanwhile).
    Existing(Account),
    /// The name is taken: `name_conflict` is set, ask for another.
    NameTaken,
    /// The server refused the name (rules, blocked words): `name_conflict`
    /// is set; the message says why.
    NameRejected(String),
    /// Server not reachable (or busy): try again later.
    Offline(String),
    /// Nothing to claim: no name chosen yet.
    NoName,
}

/// What removing an account from this machine would lose.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RemoveCheck {
    /// The primary account cannot be removed.
    pub primary: bool,
    pub registered: bool,
    /// This is the account's only device key: removing it loses the
    /// account unless its recovery code was written down. `None` = unknown
    /// (offline, or not registered — then it is lost for sure).
    pub only_key: Option<bool>,
    pub recovery_shown: bool,
    /// Sync writes and achievements of this account not on the server yet
    /// (all games).
    pub unsynced: usize,
}

impl RemoveCheck {
    /// A warning to show before removing, if any.
    pub fn warning(&self) -> Option<String> {
        if self.primary {
            return Some("The main account of this device cannot be removed.".into());
        }
        let mut w = Vec::new();
        if !self.registered {
            w.push("This account has no username on the server yet: removing it deletes it for good.".to_string());
        } else if self.only_key != Some(false) && !self.recovery_shown {
            w.push(
                "This may be the account's only device and its recovery code was never shown here: write the code down first, or the account is lost."
                    .to_string(),
            );
        }
        if self.unsynced > 0 {
            w.push(format!("{} change(s) of this account are not uploaded yet and will be lost.", self.unsynced));
        }
        (!w.is_empty()).then(|| w.join(" "))
    }
}

/// The accounts of one Warpzone home directory.
#[derive(Clone, Debug)]
pub struct Accounts {
    home: PathBuf,
}

fn now() -> i64 {
    warpzone_protocol::now()
}

fn norm_server(s: &str) -> String {
    s.trim_end_matches('/').to_string()
}

fn other(m: impl Into<String>) -> Error {
    Error::Other(m.into())
}

impl Accounts {
    /// The accounts of the shared home directory ([`crate::paths::home`]).
    pub fn open() -> Accounts {
        Accounts { home: crate::paths::home() }
    }

    /// The accounts of another home directory (tests, portable installs).
    pub fn at(home: impl Into<PathBuf>) -> Accounts {
        Accounts { home: home.into() }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    fn index_path(&self) -> PathBuf {
        self.home.join("accounts").join("index.json")
    }

    /// Directory of an account's settings and sync cache.
    pub fn dir(&self, id: &str) -> PathBuf {
        self.home.join("accounts").join(id)
    }

    /// File of an account's player settings for `game`.
    pub fn settings_path(&self, id: &str, game: &str) -> PathBuf {
        self.dir(id).join("settings").join(format!("{game}.json"))
    }

    fn key_path(&self, a: &LocalAccount) -> PathBuf {
        self.home.join(&a.key)
    }

    /// Read `index.json` and bring it up to date with the key files on disk
    /// (primary entry, keys a crash left without entry, keys replaced by
    /// `wz restore`). Returns the list and whether it changed.
    fn load(&self) -> Result<(Vec<LocalAccount>, bool)> {
        let mut list: Vec<LocalAccount> = match std::fs::read(self.index_path()) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| other(format!("{}: {e}", self.index_path().display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        let mut changed = false;
        if !list.iter().any(|a| a.is_primary()) {
            let created = std::fs::metadata(self.home.join("identity.key"))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or_else(now);
            list.insert(0, blank(PRIMARY, "identity.key", created));
            changed = true;
        }
        // Keys written by `create`/`link` of a process that died before it
        // updated the index.
        if let Ok(rd) = std::fs::read_dir(self.home.join("accounts")) {
            let mut orphans: Vec<String> = rd
                .flatten()
                .filter(|e| e.path().join("identity.key").is_file())
                .filter_map(|e| e.file_name().to_str().map(String::from))
                .filter(|id| id != PRIMARY && check_id(id).is_ok() && !list.iter().any(|a| &a.id == id))
                .collect();
            orphans.sort();
            for id in orphans {
                list.push(blank(&id, &format!("accounts/{id}/identity.key"), now()));
                changed = true;
            }
        }
        let mut keep = Vec::with_capacity(list.len());
        for mut a in list {
            let path = self.key_path(&a);
            let identity = if a.is_primary() {
                Identity::load_or_create(&path)?
            } else {
                match load_existing(&path)? {
                    Some(i) => i,
                    None => {
                        // Key file gone (removed by hand): so is the account.
                        changed = true;
                        continue;
                    }
                }
            };
            let pk = identity.public_hex();
            if a.public_key != pk {
                if a.is_primary() && !a.public_key.is_empty() {
                    self.remember_known(&a);
                    self.shelve_primary(&a.public_key, &pk);
                }
                if !a.public_key.is_empty() {
                    // A different key now (`wz restore`, Android adopting the
                    // launcher's key): what we knew about the old one is wrong.
                    a.username = None;
                    a.account_id = None;
                    a.server = None;
                    a.recovery_shown = false;
                }
                if a.is_primary()
                    && let Some(k) = self.known().remove(&pk)
                {
                    // A key that was here before (players switched back and
                    // forth on Android): its name, also offline.
                    a.username = Some(k.username);
                    a.account_id = k.account_id;
                    a.server = k.server;
                    a.pending_name = None;
                    a.name_conflict = false;
                }
                a.public_key = pk;
                changed = true;
            }
            keep.push(a);
        }
        Ok((keep, changed))
    }

    fn save(&self, list: &[LocalAccount]) -> Result<()> {
        crate::paths::write_atomic(&self.index_path(), &serde_json::to_vec_pretty(list).expect("serialisable"))?;
        Ok(())
    }

    fn lock(&self) -> Result<Lock> {
        Ok(Lock::acquire(&self.home.join("accounts").join("index.lock"), SHORT_WAIT, SHORT_STALE)?)
    }

    /// Change the index under its lock.
    fn update<T>(&self, f: impl FnOnce(&mut Vec<LocalAccount>) -> Result<T>) -> Result<T> {
        let _l = self.lock()?;
        let (mut list, _) = self.load()?;
        let r = f(&mut list)?;
        self.save(&list)?;
        Ok(r)
    }

    /// Every account on this machine: the primary first, then in the order
    /// they were added. (Pickers may sort by `last_used`.)
    pub fn list(&self) -> Result<Vec<LocalAccount>> {
        let _l = self.lock()?;
        let (list, changed) = self.load()?;
        if changed {
            self.save(&list)?;
        }
        Ok(list)
    }

    pub fn get(&self, id: &str) -> Result<LocalAccount> {
        self.list()?.into_iter().find(|a| a.id == id).ok_or_else(|| other(format!("no local account {id}")))
    }

    /// The key of an account, to sign in as it (`Api::new`, `client::Config`).
    pub fn identity(&self, id: &str) -> Result<Arc<Identity>> {
        let a = self.get(id)?;
        Ok(Arc::new(Identity::load_or_create(&self.key_path(&a))?))
    }

    /// An API client signed in as this account.
    pub fn api(&self, id: &str, server: &str) -> Result<Api> {
        Ok(Api::new(server, self.identity(id)?))
    }

    /// A game session ([`crate::client::Client::new`]) as this account, on
    /// the default server.
    pub fn client_config(&self, id: &str, game: &str, game_version: &str) -> Result<crate::client::Config> {
        let mut cfg = crate::client::Config::new(game, game_version);
        cfg.identity = Some(self.identity(id)?);
        Ok(cfg)
    }

    fn check_new_name(list: &[LocalAccount], name: &str, except: Option<&str>) -> Result<()> {
        if !names::valid_username(name) {
            return Err(other("names are 3-16 letters, digits, _ or -, starting with a letter or digit"));
        }
        if names::reserved_username(name) {
            return Err(other("that name is reserved"));
        }
        let lower = name.to_ascii_lowercase();
        if list.iter().filter(|a| Some(a.id.as_str()) != except).any(|a| a.display_name().to_ascii_lowercase() == lower) {
            return Err(other("an account on this machine already has that name"));
        }
        Ok(())
    }

    /// A new account on this machine, offline: a new key, `name` as
    /// `pending_name`. Claim the name with [`Accounts::register`] (or
    /// [`Accounts::reconcile`]) whenever the server is reachable.
    pub fn create(&self, name: &str) -> Result<LocalAccount> {
        let name = name.trim();
        self.update(|list| {
            Self::check_new_name(list, name, None)?;
            let id = loop {
                let id = hex::encode(rand::random::<[u8; 4]>());
                if !list.iter().any(|a| a.id == id) && !self.dir(&id).exists() {
                    break id;
                }
            };
            let identity = Identity::generate();
            let mut a = blank(&id, &format!("accounts/{id}/identity.key"), now());
            identity.save(&self.key_path(&a))?;
            a.public_key = identity.public_hex();
            a.pending_name = Some(name.to_string());
            a.last_used = a.created;
            list.push(a.clone());
            Ok(a)
        })
    }

    /// Another name for an account whose name is registered on `server`
    /// already: asks the server (needs to be online; a few times a day).
    pub fn rename_registered(&self, id: &str, server: &str, name: &str) -> Result<Account> {
        let acc = self.api(id, server)?.rename(name.trim())?;
        self.set_registered(id, server, &acc)?;
        Ok(acc)
    }

    /// Choose another name for an account that has not claimed one yet
    /// (offline, or after a conflict). A registered name is changed with
    /// [`Accounts::rename_registered`].
    pub fn rename(&self, id: &str, name: &str) -> Result<LocalAccount> {
        let name = name.trim();
        self.update(|list| {
            Self::check_new_name(list, name, Some(id))?;
            let a = list.iter_mut().find(|a| a.id == id).ok_or_else(|| other(format!("no local account {id}")))?;
            if a.username.is_some() {
                return Err(other("this account's name is registered already"));
            }
            a.pending_name = Some(name.to_string());
            a.name_conflict = false;
            Ok(a.clone())
        })
    }

    fn set_registered(&self, id: &str, server: &str, acc: &Account) -> Result<()> {
        self.update(|list| {
            if let Some(a) = list.iter_mut().find(|a| a.id == id) {
                a.username = Some(acc.username.clone());
                a.account_id = Some(acc.id);
                a.server = Some(norm_server(server));
                a.pending_name = None;
                a.name_conflict = false;
            }
            Ok(())
        })
    }

    /// The server no longer knows this key as the account's: forget the name
    /// here (the key stays, so the account can choose a new name).
    pub fn forget_registration(&self, id: &str) -> Result<()> {
        self.update(|list| {
            if let Some(a) = list.iter_mut().find(|a| a.id == id) {
                a.username = None;
                a.account_id = None;
                a.server = None;
                a.pending_name = None;
                a.name_conflict = false;
            }
            Ok(())
        })
    }

    /// How many devices (keys) the account has on `server`, this one included.
    pub fn devices(&self, id: &str, server: &str) -> Result<usize> {
        Ok(self.api(id, server)?.keys()?.len())
    }

    /// This device leaves the account (the others keep it): its key is taken
    /// off the account on the server; the main account stays here without a
    /// name, any other is removed from this machine.
    pub fn leave(&self, id: &str, server: &str) -> Result<()> {
        let api = self.api(id, server)?;
        api.remove_key(&api.identity().public_hex())?;
        if id == PRIMARY {
            self.forget_registration(id)
        } else {
            self.remove(id)
        }
    }

    /// The account was deleted on the server: forget it here too (the main
    /// account stays, without a name).
    pub fn deleted(&self, id: &str) -> Result<()> {
        if id == PRIMARY {
            self.forget_registration(id)
        } else {
            self.remove(id)
        }
    }

    fn set_conflict(&self, id: &str) -> Result<()> {
        self.update(|list| {
            if let Some(a) = list.iter_mut().find(|a| a.id == id) {
                a.name_conflict = true;
            }
            Ok(())
        })
    }

    /// Log in as the account and claim its pending name if it has none yet.
    /// Network trouble is an outcome ([`RegisterOutcome::Offline`]), not an
    /// error.
    pub fn register(&self, id: &str, server: &str) -> Result<RegisterOutcome> {
        let a = self.get(id)?;
        let api = Api::new(server, Arc::new(Identity::load_or_create(&self.key_path(&a))?));
        let login = match api.login() {
            Ok(l) => l,
            Err(e @ (Error::Network(_) | Error::Api { .. })) => return Ok(RegisterOutcome::Offline(e.to_string())),
            Err(e) => return Err(e),
        };
        if let Some(acc) = login.account {
            self.set_registered(id, server, &acc)?;
            return Ok(RegisterOutcome::Existing(acc));
        }
        if a.username.is_some() && a.server.as_deref() == Some(norm_server(server).as_str()) {
            // Deleted (here or on another device), or this device left it.
            self.forget_registration(id)?;
            return Ok(RegisterOutcome::NoName);
        }
        let Some(name) = a.pending_name.clone() else { return Ok(RegisterOutcome::NoName) };
        if a.name_conflict {
            // Same name again would fail again; the player picks another.
            return Ok(RegisterOutcome::NameTaken);
        }
        match api.register(&name) {
            Ok(acc) => {
                self.set_registered(id, server, &acc)?;
                Ok(RegisterOutcome::Registered(acc))
            }
            Err(Error::Api { status: 409, .. }) => {
                // The claim may have arrived while its answer got lost (or an
                // older server refuses a repeat): ask who this key is now.
                if let Ok(Some(acc)) = api.login().map(|l| l.account) {
                    self.set_registered(id, server, &acc)?;
                    return Ok(RegisterOutcome::Registered(acc));
                }
                self.set_conflict(id)?;
                Ok(RegisterOutcome::NameTaken)
            }
            Err(Error::Api { status: 400, message, .. }) => {
                self.set_conflict(id)?;
                Ok(RegisterOutcome::NameRejected(message))
            }
            Err(e @ (Error::Network(_) | Error::Api { .. })) => Ok(RegisterOutcome::Offline(e.to_string())),
            Err(e) => Err(e),
        }
    }

    /// Bring every account up to date with `server`: claim pending names,
    /// learn the names of keys registered elsewhere (an older install's
    /// primary key). Accounts already registered there are skipped (no
    /// network). Call it when a game or the launcher starts and is online.
    pub fn reconcile(&self, server: &str) -> Vec<(String, Result<RegisterOutcome>)> {
        let list = match self.list() {
            Ok(l) => l,
            Err(e) => return vec![(String::new(), Err(e))],
        };
        let server = norm_server(server);
        let mut out = Vec::new();
        for a in list {
            let done = a.username.is_some() && a.server.as_deref() == Some(server.as_str());
            if done || (a.name_conflict && a.username.is_none()) {
                continue;
            }
            let r = self.register(&a.id, &server);
            let offline = matches!(r, Ok(RegisterOutcome::Offline(_)));
            out.push((a.id, r));
            if offline {
                break;
            }
        }
        out
    }

    /// Redeem a link code made on another device: this machine gets a new
    /// key for that account (a new local account). Needs the server. If the
    /// account is on this machine already, that one is returned and the new
    /// key is removed again.
    pub fn link(&self, code: &str, server: &str) -> Result<LocalAccount> {
        let identity = Arc::new(Identity::generate());
        let api = Api::new(server, identity.clone());
        let acc = api.link(code)?;
        let server = norm_server(server);
        if let Some(existing) = self.list()?.into_iter().find(|a| a.account_id == Some(acc.id) && a.server.as_deref() == Some(server.as_str())) {
            if let Ok(eapi) = self.api(&existing.id, &server) {
                let _ = eapi.remove_key(&identity.public_hex());
            }
            self.touch(&existing.id)?;
            return self.get(&existing.id);
        }
        self.update(|list| {
            let id = loop {
                let id = hex::encode(rand::random::<[u8; 4]>());
                if !list.iter().any(|a| a.id == id) && !self.dir(&id).exists() {
                    break id;
                }
            };
            let mut a = blank(&id, &format!("accounts/{id}/identity.key"), now());
            identity.save(&self.key_path(&a))?;
            a.public_key = identity.public_hex();
            a.username = Some(acc.username.clone());
            a.account_id = Some(acc.id);
            a.server = Some(server.clone());
            a.last_used = a.created;
            list.push(a.clone());
            Ok(a)
        })
    }

    /// A code to add another device to this account (valid 10 minutes).
    pub fn link_code(&self, id: &str, server: &str) -> Result<LinkCodeResponse> {
        self.api(id, server)?.link_code()
    }

    /// The account's recovery code (whoever has it *is* this player — show
    /// it only on request). Remembers that it was shown.
    pub fn recovery_code(&self, id: &str) -> Result<String> {
        let code = self.identity(id)?.recovery_code();
        self.update(|list| {
            if let Some(a) = list.iter_mut().find(|a| a.id == id) {
                a.recovery_shown = true;
            }
            Ok(())
        })?;
        Ok(code)
    }

    /// What removing would lose; `server` asks it how many devices the
    /// account has (`None`: do not ask).
    pub fn remove_check(&self, id: &str, server: Option<&str>) -> Result<RemoveCheck> {
        let a = self.get(id)?;
        let only_key = match (server, a.is_registered()) {
            (Some(s), true) => self.api(id, s).and_then(|api| api.keys()).ok().map(|k| k.len() <= 1),
            _ => None,
        };
        let unsynced = crate::sync::unsynced_count(self, id) + crate::achievements::unsynced_count(self, id);
        Ok(RemoveCheck { primary: a.is_primary(), registered: a.is_registered(), only_key, recovery_shown: a.recovery_shown, unsynced })
    }

    /// Remove an account from this machine: its key, settings and sync
    /// cache. The account itself stays on the server (other devices, the
    /// recovery code). Show [`RemoveCheck::warning`] first.
    pub fn remove(&self, id: &str) -> Result<()> {
        if id == PRIMARY {
            return Err(other("the main account of this device cannot be removed"));
        }
        self.update(|list| {
            let i = list.iter().position(|a| a.id == id).ok_or_else(|| other(format!("no local account {id}")))?;
            let a = list.remove(i);
            // The key first: a half-removed account must not come back as an orphan.
            match std::fs::remove_file(self.key_path(&a)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            Ok(())
        })?;
        let _ = std::fs::remove_dir_all(self.dir(id));
        // Its controllers ask "Wer spielt?" again (docs/warp-menu.md §4).
        let mut c = crate::controllers::Controllers::open_at(&self.home().join("controllers.json"));
        if !c.of_account(id).is_empty() {
            c.forget_account(id);
            let _ = c.save();
        }
        Ok(())
    }

    /// Mark the account as just used (pickers show recent accounts first).
    pub fn touch(&self, id: &str) -> Result<()> {
        self.update(|list| {
            let a = list.iter_mut().find(|a| a.id == id).ok_or_else(|| other(format!("no local account {id}")))?;
            a.last_used = now();
            Ok(())
        })
    }

    /// The account's player settings for `game` (colour, race, controls —
    /// whatever the game stores), `None` if it never stored any.
    pub fn settings(&self, id: &str, game: &str) -> Result<Option<Value>> {
        check_game(game)?;
        check_id(id)?;
        match std::fs::read(self.settings_path(id, game)) {
            Ok(b) => Ok(Some(serde_json::from_slice(&b).map_err(|e| other(format!("settings of {id} for {game}: {e}")))?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Store the account's player settings for `game`; they sync to the
    /// account (`_wz.player`) with the next flush.
    pub fn set_settings(&self, id: &str, game: &str, settings: &Value) -> Result<()> {
        check_game(game)?;
        warpzone_protocol::sync::check_value(warpzone_protocol::sync::KEY_PLAYER, settings).map_err(other)?;
        self.sync(id, game)?.set_player(settings.clone())
    }

    /// The sync store of this account for `game`.
    pub fn sync(&self, id: &str, game: &str) -> Result<crate::sync::Store> {
        crate::sync::Store::open(self, id, game)
    }

    /// The name of an account's save directory: the first 16 hex digits of
    /// its public key (stable for the key, also when Android swaps the
    /// primary key for the launcher's player).
    pub fn save_id(&self, id: &str) -> Result<String> {
        Ok(save_id_of(&self.identity(id)?.public_hex()))
    }

    /// Where `game` keeps the save data of account `id` — progress,
    /// savegames, its own options: `<home>/saves/<save id>/<game>/`
    /// (created). Each account has its own; a game switches to the new
    /// directory when seat 1 changes its account.
    pub fn save_dir(&self, id: &str, game: &str) -> Result<PathBuf> {
        check_game(game)?;
        let dir = self.home.join("saves").join(self.save_id(id)?).join(game);
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Save data a game kept before it had one directory per account: the
    /// first account that asks gets a **copy** of `legacy` (only when its own
    /// directory is still empty); later accounts start fresh. The original
    /// stays where it is. Returns whether it copied.
    pub fn adopt_legacy_saves(&self, id: &str, game: &str, legacy: &Path) -> Result<bool> {
        check_game(game)?;
        let marker = self.home.join("saves").join(".legacy").join(game);
        if marker.exists() || !legacy.is_dir() {
            return Ok(false);
        }
        let dir = self.save_dir(id, game)?;
        let empty = std::fs::read_dir(&dir)?.next().is_none();
        let had = std::fs::read_dir(legacy)?.next().is_some();
        if empty && had {
            copy_tree(legacy, &dir)?;
        }
        crate::paths::write_atomic(&marker, self.save_id(id)?.as_bytes())?;
        Ok(empty && had)
    }

    /// The machine's current player: the account games play and save as
    /// when no seat chose one (`<home>/accounts/active`), else the primary.
    pub fn active(&self) -> String {
        let id = std::fs::read_to_string(self.home.join("accounts").join("active")).unwrap_or_default();
        let id = id.trim();
        if id != PRIMARY && check_id(id).is_ok() && self.key_path(&blank(id, &format!("accounts/{id}/identity.key"), 0)).is_file() {
            id.to_string()
        } else {
            PRIMARY.to_string()
        }
    }

    /// Make `id` the machine's current player (the launcher's player switch,
    /// a game whose seat 1 picked another account).
    pub fn set_active(&self, id: &str) -> Result<()> {
        check_id(id)?;
        self.get(id)?;
        crate::paths::write_atomic(&self.home.join("accounts").join("active"), id.as_bytes())?;
        Ok(())
    }

    fn known_path(&self) -> PathBuf {
        self.home.join("accounts").join("known.json")
    }

    fn known(&self) -> std::collections::BTreeMap<String, Known> {
        std::fs::read(self.known_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// The primary key `a` is about to be replaced: keep its name for when it
    /// comes back.
    fn remember_known(&self, a: &LocalAccount) {
        let Some(username) = a.username.clone() else { return };
        let mut k = self.known();
        k.insert(a.public_key.clone(), Known { username, account_id: a.account_id, server: a.server.clone() });
        let _ = crate::paths::write_atomic(&self.known_path(), &serde_json::to_vec_pretty(&k).expect("serialisable"));
    }

    /// A client logged in with the key `public_hex` on `server` as `acc`:
    /// the account of this home with that key gets the name, so every
    /// program shows the same player even when only the game asked the
    /// server (an Android game that adopted the launcher's key). Returns
    /// whether anything changed. Does nothing for a key that is no account
    /// here, and never creates a home.
    pub fn note_login(&self, public_hex: &str, server: &str, acc: &Account) -> Result<bool> {
        let Ok(b) = std::fs::read(self.index_path()) else { return Ok(false) };
        let list: Vec<LocalAccount> = serde_json::from_slice(&b).unwrap_or_default();
        let server = norm_server(server);
        let same = |a: &LocalAccount| {
            a.username.as_deref() == Some(acc.username.as_str()) && a.account_id == Some(acc.id) && a.server.as_deref() == Some(server.as_str())
        };
        match list.iter().find(|a| a.public_key.eq_ignore_ascii_case(public_hex)) {
            Some(a) if !same(a) => {}
            _ => return Ok(false),
        }
        self.update(|list| {
            let Some(a) = list.iter_mut().find(|a| a.public_key.eq_ignore_ascii_case(public_hex)) else { return Ok(false) };
            a.username = Some(acc.username.clone());
            a.account_id = Some(acc.id);
            a.server = Some(server.clone());
            a.pending_name = None;
            a.name_conflict = false;
            Ok(true)
        })
    }

    /// The Android launcher's players, the first being its current one
    /// (2026-11-07: games show the same accounts as the launcher). The
    /// first becomes the primary account ([`crate::launch::adopt_identity`]),
    /// the others are mirrored as further accounts (`from_launcher`), each
    /// with the name the launcher knows; mirrored accounts the launcher no
    /// longer has go. Accounts the game made itself stay. Returns whether
    /// the primary key changed (then recreate the client).
    pub fn adopt_roster(&self, players: &[RosterPlayer]) -> Result<bool> {
        let Some(first) = players.first() else { return Ok(false) };
        let changed = crate::launch::adopt_identity_at(&self.home.join("identity.key"), &first.seed)?;
        let parse = |seed: &str| -> Option<Identity> {
            let b: [u8; 32] = hex::decode(seed.trim()).ok()?.try_into().ok()?;
            Some(Identity::from_seed(b))
        };
        let current = parse(&first.seed).map(|i| i.public_hex()).unwrap_or_default();
        let mut others: Vec<(Identity, &RosterPlayer)> = Vec::new();
        for p in &players[1..] {
            if let Some(i) = parse(&p.seed)
                && i.public_hex() != current
                && !others.iter().any(|(o, _)| o.public_hex() == i.public_hex())
            {
                others.push((i, p));
            }
        }
        let apply = |a: &mut LocalAccount, p: &RosterPlayer| {
            let Some(name) = p.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else { return };
            if a.username.as_deref() != Some(name) {
                a.username = Some(name.to_string());
                a.account_id = None;
                a.server = None;
            }
            if p.account_id.is_some() {
                a.account_id = p.account_id;
            }
            if let Some(s) = &p.server {
                a.server = Some(norm_server(s));
            }
            a.pending_name = None;
            a.name_conflict = false;
        };
        let gone = self.update(|list| {
            let mut gone = Vec::new();
            list.retain(|a| {
                let keep = a.is_primary() || !a.from_launcher || others.iter().any(|(i, _)| i.public_hex() == a.public_key);
                if !keep {
                    gone.push(a.clone());
                }
                keep
            });
            if let Some(a) = list.iter_mut().find(|a| a.is_primary()) {
                apply(a, first);
            }
            for (ident, p) in &others {
                let pk = ident.public_hex();
                if let Some(a) = list.iter_mut().find(|a| a.public_key == pk) {
                    apply(a, p);
                    continue;
                }
                let id = loop {
                    let id = hex::encode(rand::random::<[u8; 4]>());
                    if !list.iter().any(|a| a.id == id) && !self.dir(&id).exists() {
                        break id;
                    }
                };
                // Its settings, sync cache and achievements from when it was
                // this game's primary account.
                let shelved = self.home.join("accounts").join("shelf").join(save_id_of(&pk));
                if shelved.is_dir() {
                    let _ = std::fs::rename(&shelved, self.dir(&id));
                }
                let mut a = blank(&id, &format!("accounts/{id}/identity.key"), now());
                ident.save(&self.key_path(&a))?;
                a.public_key = pk;
                a.from_launcher = true;
                apply(&mut a, p);
                list.push(a);
            }
            Ok(gone)
        })?;
        // Their directories wait on the shelf (or are the primary's now, when
        // the launcher's current player is that key), like a replaced
        // primary's: unsynced achievements are not lost.
        for a in gone {
            let _ = std::fs::remove_file(self.key_path(&a));
            let from = self.dir(&a.id);
            let _ = std::fs::remove_file(from.join("identity.key"));
            if !from.is_dir() {
                continue;
            }
            let to = if a.public_key == current && !self.dir(PRIMARY).exists() {
                self.dir(PRIMARY)
            } else {
                let shelf = self.home.join("accounts").join("shelf");
                let _ = std::fs::create_dir_all(&shelf);
                let to = shelf.join(save_id_of(&a.public_key));
                let _ = std::fs::remove_dir_all(&to);
                to
            };
            if std::fs::rename(&from, &to).is_err() {
                let _ = std::fs::remove_dir_all(&from);
            }
        }
        Ok(changed)
    }

    /// The primary key was replaced: its directory (sync cache, settings,
    /// achievements) belongs to the old key; bring back the new key's.
    fn shelve_primary(&self, old_pk: &str, new_pk: &str) {
        let accounts = self.home.join("accounts");
        let shelf = accounts.join("shelf");
        let cur = accounts.join(PRIMARY);
        let _ = std::fs::create_dir_all(&shelf);
        if cur.exists() {
            let to = shelf.join(save_id_of(old_pk));
            let _ = std::fs::remove_dir_all(&to);
            let _ = std::fs::rename(&cur, &to);
        }
        let back = shelf.join(save_id_of(new_pk));
        if back.is_dir() {
            let _ = std::fs::rename(&back, &cur);
        }
    }

    /// This account as a further local player of a game session
    /// ([`crate::client::Client::set_local_players`]). Needs the account to
    /// be registered.
    pub fn local_seat(&self, id: &str) -> Result<crate::client::LocalSeat> {
        let a = self.get(id)?;
        let account_id = a.account_id.ok_or_else(|| other(format!("{} has no username on the server yet", a.display_name())))?;
        Ok(crate::client::LocalSeat { account_id, identity: self.identity(id)? })
    }

    /// Proof that this account plays on the device with key `device_key`
    /// (`LocalPlayer` of a room join). `server_key` is the server's
    /// (`/api/v1/info`). Needs the account to be registered.
    pub fn local_player(&self, id: &str, server_key: &str, device_key: &str) -> Result<LocalPlayer> {
        let a = self.get(id)?;
        let account_id = a.account_id.ok_or_else(|| other(format!("{} has no username on the server yet", a.display_name())))?;
        Ok(sign_local_player(&*self.identity(id)?, account_id, server_key, device_key, now()))
    }
}

/// The signature behind [`LocalPlayer`].
pub fn sign_local_player(identity: &Identity, account_id: i64, server_key: &str, device_key: &str, issued: i64) -> LocalPlayer {
    let sig = identity.sign(&local_player_message(server_key, device_key, issued));
    LocalPlayer { account_id, key: identity.public_hex(), issued, signature: hex::encode(sig) }
}

fn load_existing(path: &Path) -> Result<Option<Identity>> {
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(Identity::load_or_create(path)?))
}

/// Save id of a public key ([`Accounts::save_id`]).
pub fn save_id_of(public_hex: &str) -> String {
    public_hex.chars().take(16).collect::<String>().to_ascii_lowercase()
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = e.file_type()?;
        let dest = to.join(e.file_name());
        if t.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else if t.is_file() {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

/// Local ids become directory names: `primary` or the 8 hex digits
/// `create`/`link` make (index entries from older or hand-made files that
/// are anything else are never used as paths).
fn check_id(id: &str) -> Result<()> {
    if id == PRIMARY || (id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())) { Ok(()) } else { Err(other(format!("{id:?} is not a local account id"))) }
}

fn check_game(game: &str) -> Result<()> {
    if names::valid_game_id(game) { Ok(()) } else { Err(other(format!("{game:?} is not a game id"))) }
}

fn blank(id: &str, key: &str, created: i64) -> LocalAccount {
    LocalAccount {
        id: id.into(),
        key: key.into(),
        username: None,
        created,
        last_used: 0,
        pending_name: None,
        name_conflict: false,
        account_id: None,
        server: None,
        public_key: String::new(),
        recovery_shown: false,
        from_launcher: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_is_the_old_identity() {
        let dir = tempfile::tempdir().unwrap();
        let old = Identity::load_or_create(&dir.path().join("identity.key")).unwrap();
        let acc = Accounts::at(dir.path());
        let list = acc.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, PRIMARY);
        assert_eq!(list[0].public_key, old.public_hex());
        assert_eq!(list[0].state(), AccountState::Unnamed);
        assert!(dir.path().join("accounts/index.json").is_file());
        assert_eq!(acc.identity(PRIMARY).unwrap().public_hex(), old.public_hex());
    }

    #[test]
    fn save_dirs_are_per_account_and_follow_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let p = acc.save_dir(PRIMARY, "demo").unwrap();
        let b = acc.create("Sam").unwrap();
        let q = acc.save_dir(&b.id, "demo").unwrap();
        assert_ne!(p, q);
        assert!(p.is_dir() && q.is_dir());
        assert!(acc.save_dir(&b.id, "../x").is_err());
        // The current player.
        assert_eq!(acc.active(), PRIMARY);
        acc.set_active(&b.id).unwrap();
        assert_eq!(acc.active(), b.id);
        assert!(acc.set_active("deadbeef").is_err());
        acc.remove(&b.id).unwrap();
        assert_eq!(acc.active(), PRIMARY, "a removed account is nobody's current player");
        // Legacy saves: the first account gets a copy, once.
        let legacy = dir.path().join("old-saves");
        std::fs::create_dir_all(legacy.join("slot")).unwrap();
        std::fs::write(legacy.join("slot/1.sav"), b"world 3").unwrap();
        assert!(acc.adopt_legacy_saves(PRIMARY, "demo", &legacy).unwrap());
        assert_eq!(std::fs::read(p.join("slot/1.sav")).unwrap(), b"world 3");
        let c = acc.create("Robin").unwrap();
        assert!(!acc.adopt_legacy_saves(&c.id, "demo", &legacy).unwrap());
        assert!(legacy.join("slot/1.sav").is_file(), "the original stays");
        // Android adopting another player's key: the primary's sync cache
        // and save dir change with it, and come back with the old key.
        acc.set_settings(PRIMARY, "demo", &serde_json::json!({"colour": "red"})).unwrap();
        let key = dir.path().join("identity.key");
        let first = std::fs::read_to_string(&key).unwrap();
        let other: [u8; 32] = rand::random();
        crate::launch::adopt_identity_at(&key, &hex::encode(other)).unwrap();
        assert_eq!(acc.settings(PRIMARY, "demo").unwrap(), None, "the new player does not see the old one's settings");
        assert_ne!(acc.save_dir(PRIMARY, "demo").unwrap(), p);
        crate::launch::adopt_identity_at(&key, first.trim()).unwrap();
        assert_eq!(acc.settings(PRIMARY, "demo").unwrap(), Some(serde_json::json!({"colour": "red"})));
        assert_eq!(acc.save_dir(PRIMARY, "demo").unwrap(), p);
    }

    #[test]
    fn games_show_the_launchers_players() {
        // 2026-11-07: an Android game's accounts are the launcher's players,
        // with their names, also offline.
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let own = acc.create("Gamer").unwrap(); // made in the game itself
        let seeds: Vec<[u8; 32]> = (0..3).map(|_| rand::random()).collect();
        let seed = |i: &Identity| hex::encode(seeds.iter().find(|s| Identity::from_seed(**s).public_hex() == i.public_hex()).unwrap());
        let (a, b, c) = (Identity::from_seed(seeds[0]), Identity::from_seed(seeds[1]), Identity::from_seed(seeds[2]));
        let p = |i: &Identity, n: &str, id: i64| RosterPlayer { seed: seed(i), name: Some(n.into()), account_id: Some(id), server: Some("https://wz.test/".into()) };
        assert!(acc.adopt_roster(&[p(&a, "Ann", 1), p(&b, "Ben", 2)]).unwrap());
        let names = |acc: &Accounts| acc.list().unwrap().iter().map(|a| a.display_name().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&acc), ["Ann", "Gamer", "Ben"]);
        let prim = acc.get(PRIMARY).unwrap();
        assert_eq!((prim.public_key.as_str(), prim.account_id, prim.server.as_deref()), (a.public_hex().as_str(), Some(1), Some("https://wz.test")));
        assert!(acc.get(PRIMARY).unwrap().is_registered());
        let ben = acc.list().unwrap().into_iter().find(|x| x.username.as_deref() == Some("Ben")).unwrap();
        assert!(ben.from_launcher);
        assert_eq!(acc.identity(&ben.id).unwrap().public_hex(), b.public_hex());
        acc.set_settings(&ben.id, "demo", &serde_json::json!({"hat": 1})).unwrap();
        // Same roster again: nothing changes.
        assert!(!acc.adopt_roster(&[p(&a, "Ann", 1), p(&b, "Ben", 2)]).unwrap());
        assert_eq!(names(&acc), ["Ann", "Gamer", "Ben"]);
        // The launcher switched to Ben and added Cid; Ann waits on its shelf.
        acc.set_settings(PRIMARY, "demo", &serde_json::json!({"hat": 0})).unwrap();
        assert!(acc.adopt_roster(&[p(&b, "Ben", 2), p(&a, "Ann", 1), p(&c, "Cid", 3)]).unwrap());
        assert_eq!(names(&acc), ["Ben", "Gamer", "Ann", "Cid"]);
        assert_eq!(acc.settings(PRIMARY, "demo").unwrap(), Some(serde_json::json!({"hat": 1})), "Ben's settings came along");
        let ann = acc.list().unwrap().into_iter().find(|x| x.username.as_deref() == Some("Ann")).unwrap();
        assert_eq!(acc.settings(&ann.id, "demo").unwrap(), Some(serde_json::json!({"hat": 0})), "and Ann's");
        // The launcher forgot Cid and Ann: they go, the game's own account stays.
        assert!(!acc.adopt_roster(&[p(&b, "Ben", 2)]).unwrap());
        assert_eq!(names(&acc), ["Ben", "Gamer"]);
        assert!(acc.get(&own.id).is_ok());
        // A roster without names (an older launcher's, offline): a key that
        // was the primary here before keeps the name it had then.
        assert!(acc.adopt_roster(&[RosterPlayer { seed: seed(&a), ..Default::default() }]).unwrap());
        assert_eq!(acc.get(PRIMARY).unwrap().username.as_deref(), Some("Ann"), "her name came back from when she was the primary");
        assert!(acc.adopt_roster(&[RosterPlayer { seed: seed(&b), ..Default::default() }]).unwrap());
        assert_eq!(acc.get(PRIMARY).unwrap().username.as_deref(), Some("Ben"), "and Ben's");
    }

    #[test]
    fn a_login_names_the_account() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let pk = acc.get(PRIMARY).unwrap().public_key;
        let who = Account { id: 9, username: "Kim".into(), created: 0 };
        assert!(acc.note_login(&pk, "https://wz.test/", &who).unwrap());
        assert_eq!(acc.get(PRIMARY).unwrap().display_name(), "Kim");
        assert!(!acc.note_login(&pk, "https://wz.test", &who).unwrap(), "known already");
        assert!(!acc.note_login(&Identity::generate().public_hex(), "https://wz.test", &who).unwrap(), "not a key of this home");
        let empty = tempfile::tempdir().unwrap();
        assert!(!Accounts::at(empty.path()).note_login(&pk, "https://wz.test", &who).unwrap());
        assert!(!empty.path().join("identity.key").exists(), "no home made for it");
    }

    #[test]
    fn create_rename_remove_offline() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let a = acc.create("Alex").unwrap();
        assert_eq!(a.state(), AccountState::Pending);
        assert_eq!(a.display_name(), "Alex");
        assert!(acc.create("alex").is_err(), "names are unique on a machine");
        assert!(acc.create("x").is_err(), "invalid name");
        let b = acc.create("Sam").unwrap();
        assert_ne!(a.public_key, b.public_key);
        assert_eq!(acc.list().unwrap().iter().map(|a| a.display_name().to_string()).collect::<Vec<_>>(), ["Player", "Alex", "Sam"]);
        assert_eq!(acc.rename(&b.id, "Robin").unwrap().pending_name.as_deref(), Some("Robin"));
        acc.set_settings(&b.id, "demo", &serde_json::json!({"colour": "red"})).unwrap();
        assert_eq!(acc.settings(&b.id, "demo").unwrap(), Some(serde_json::json!({"colour": "red"})));
        assert_eq!(acc.settings(&a.id, "demo").unwrap(), None);
        assert!(acc.settings(&a.id, "../x").is_err());
        let check = acc.remove_check(&b.id, None).unwrap();
        assert!(check.warning().unwrap().contains("no username"));
        acc.remove(&b.id).unwrap();
        assert!(!acc.dir(&b.id).exists());
        assert_eq!(acc.list().unwrap().len(), 2);
        assert!(acc.remove(PRIMARY).is_err());
    }

    #[test]
    fn orphaned_and_replaced_keys() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let a = acc.create("Alex").unwrap();
        // A crash after writing the key but before the index.
        Identity::generate().save(&dir.path().join("accounts/0badf00d/identity.key")).unwrap();
        let list = acc.list().unwrap();
        assert!(list.iter().any(|x| x.id == "0badf00d"));
        // `wz restore` replaced the primary key: the old name is forgotten.
        acc.update(|l| {
            l[0].username = Some("Old".into());
            Ok(())
        })
        .unwrap();
        Identity::generate().save(&dir.path().join("identity.key")).unwrap();
        assert_eq!(acc.get(PRIMARY).unwrap().username, None);
        // A key deleted by hand takes its entry with it.
        std::fs::remove_file(dir.path().join(&a.key)).unwrap();
        assert!(acc.get(&a.id).is_err());
    }

    #[test]
    fn concurrent_creates_all_land_in_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let acc = Accounts::at(dir.path());
        let threads: Vec<_> = (0..6)
            .map(|i| {
                let acc = acc.clone();
                std::thread::spawn(move || acc.create(&format!("Player{i}")).unwrap())
            })
            .collect();
        let made: Vec<LocalAccount> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let list = acc.list().unwrap();
        assert_eq!(list.len(), 7);
        assert!(made.iter().all(|m| list.iter().any(|a| a.id == m.id && a.public_key == m.public_key)));
    }

    #[test]
    fn local_player_signature_verifies() {
        use ed25519_dalek::Verifier;
        let id = Identity::generate();
        let lp = sign_local_player(&id, 7, "srv", "dev", 100);
        let vk = warpzone_protocol::ticket::parse_key(&lp.key).unwrap();
        let sig: [u8; 64] = hex::decode(&lp.signature).unwrap().try_into().unwrap();
        assert!(vk.verify(&local_player_message("srv", "dev", 100), &ed25519_dalek::Signature::from_bytes(&sig)).is_ok());
    }
}
