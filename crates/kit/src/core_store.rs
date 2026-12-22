//! The kit's stores on top of `warpzone_core::accounts` and
//! `warpzone_core::sync` (design §1/§2): the real accounts of the Warpzone
//! home, their per-game player settings, and the sync cache with its offline
//! journal and the server.
//!
//! Feature `core-sync` (on once the core library has those modules).

use crate::accounts::{AccountStore, LocalAccount};
use crate::sync::{LocalSave, Pref, RemoteStatus, SaveInfo, SyncBackend, SyncPrefs};
use crate::warp::KvStore;
use serde_json::Value;
use std::path::PathBuf;
use warpzone_core::accounts::Accounts;
use warpzone_core::api::Api;
use warpzone_core::sync::{Choice, SaveState, Store};
use warpzone_protocol::sync::{Ask, BlobMeta, Prefs};

/// The accounts of this machine's Warpzone home.
#[derive(Clone, Debug)]
pub struct HomeAccounts {
    pub accounts: Accounts,
    /// The server accounts are registered on and link codes go to.
    pub server: String,
}

impl HomeAccounts {
    /// The shared home (`WARPZONE_HOME` or the platform default) and server
    /// (`WARPZONE_SERVER` or the default).
    pub fn open() -> HomeAccounts {
        HomeAccounts { accounts: Accounts::open(), server: warpzone_core::server_url() }
    }

    /// The account id on the server of what [`crate::seats::Player::account`]
    /// says, for a replay's header. That is a local id or a server id as text; a
    /// local id of another machine means nothing here, and 8 digits can be one.
    pub fn server_account(&self, account: &str) -> Option<i64> {
        match self.accounts.list().ok()?.into_iter().find(|a| a.id == account) {
            Some(a) => a.account_id,
            None if account.len() == 8 => None,
            None => account.parse().ok(),
        }
    }

    /// The further accounts of the seats on this machine (`machine`), for
    /// [`warpzone_core::client::Client::set_local_players`]: every human
    /// player whose account is a local account registered on this server,
    /// once each, in seat order. Guests and accounts of other servers are
    /// left out (they cannot be proven here); the client's own account may
    /// be among them, the server skips it.
    pub fn local_seats(&self, seats: &crate::seats::Seats, machine: crate::seats::MachineId) -> Vec<warpzone_core::client::LocalSeat> {
        let list = self.accounts.list().unwrap_or_default();
        let mut out: Vec<warpzone_core::client::LocalSeat> = Vec::new();
        for seat in seats.seats() {
            for pid in seat.control.players() {
                let Some(p) = seats.player(*pid).filter(|p| p.machine == machine) else { continue };
                let Some(acc) = p.account.as_deref() else { continue };
                let Some(a) = list.iter().find(|a| a.id == acc || a.account_id.is_some_and(|i| i.to_string() == acc)) else { continue };
                if a.server.as_deref().is_some_and(|s| s.trim_end_matches('/') != self.server.trim_end_matches('/')) {
                    continue;
                }
                let Ok(ls) = self.accounts.local_seat(&a.id) else { continue };
                if !out.iter().any(|o| o.account_id == ls.account_id) {
                    out.push(ls);
                }
            }
        }
        out
    }

    /// [`Self::local_seats`] handed to the client: call it whenever the seats
    /// change (a [`crate::seats::SeatEvent`]), before hosting or joining and
    /// in a room alike — the client names a changed list to a room it is in
    /// (a late join, a seat that picked its account later) and does nothing
    /// when nothing changed.
    pub fn name_local_players(&self, client: &mut warpzone_core::client::Client, seats: &crate::seats::Seats, machine: crate::seats::MachineId) {
        client.set_local_players(self.local_seats(seats, machine));
    }

    /// The account whose save data the game uses on this machine
    /// (2026-11-06: the primary account decides): the first seat's player of
    /// `machine` that has a local account, else the machine's current
    /// player ([`Accounts::active`]).
    pub fn primary_account(&self, seats: &crate::seats::Seats, machine: crate::seats::MachineId) -> String {
        let list = self.accounts.list().unwrap_or_default();
        for seat in seats.seats() {
            for pid in seat.control.players() {
                let Some(acc) = seats.player(*pid).filter(|p| p.machine == machine).and_then(|p| p.account.as_deref()) else { continue };
                if let Some(a) = list.iter().find(|a| a.id == acc) {
                    return a.id.clone();
                }
            }
        }
        self.accounts.active()
    }

    /// The directory where `game` keeps `account`'s progress, savegames and
    /// options ([`Accounts::save_dir`]).
    pub fn save_dir(&self, account: &str, game: &str) -> crate::Result<PathBuf> {
        Ok(self.accounts.save_dir(account, game)?)
    }

    /// The sync flow backend of one account for one game.
    pub fn sync(&self, account: &str, game: &str) -> crate::Result<CoreSync> {
        Ok(CoreSync { store: self.accounts.sync(account, game)?, api: self.accounts.api(account, &self.server)? })
    }
}

/// Follows the primary account's save directory (2026-11-06): every
/// account has its own progress, savegames and options, and switching the
/// primary account in the game switches them.
///
/// ```ignore
/// let mut saves = SaveScope::new("my-game");
/// // at start and after every SeatEvent:
/// if let Some(dir) = saves.follow(&home, &home.primary_account(&seats, my_machine)) {
///     game.save_all();          // to the old directory, if any
///     game.load_from(&dir);     // progress, options, savegame list
/// }
/// ```
#[derive(Debug, Clone)]
pub struct SaveScope {
    game: String,
    current: Option<(String, PathBuf)>,
}

impl SaveScope {
    pub fn new(game: &str) -> SaveScope {
        SaveScope { game: game.to_string(), current: None }
    }

    /// The account and directory in use (`None` before the first `follow`).
    pub fn current(&self) -> Option<(&str, &std::path::Path)> {
        self.current.as_ref().map(|(a, d)| (a.as_str(), d.as_path()))
    }

    /// Use `account`'s save directory: `Some(dir)` the first time and
    /// whenever the account changed (load from it), `None` when it is the
    /// same. It also becomes the machine's current player, so the launcher
    /// and the next game follow.
    pub fn follow(&mut self, home: &HomeAccounts, account: &str) -> Option<PathBuf> {
        if self.current.as_ref().is_some_and(|(a, _)| a == account) {
            return None;
        }
        let dir = home.save_dir(account, &self.game).ok()?;
        if self.current.is_some() {
            let _ = home.accounts.set_active(account);
        }
        self.current = Some((account.to_string(), dir.clone()));
        Some(dir)
    }
}

fn kit_account(a: &warpzone_core::accounts::LocalAccount) -> LocalAccount {
    LocalAccount { id: a.id.clone(), name: a.display_name().to_string(), registered: a.is_registered(), name_conflict: a.name_conflict, last_used: a.last_used }
}

impl AccountStore for HomeAccounts {
    fn accounts(&self) -> Vec<LocalAccount> {
        let mut v: Vec<LocalAccount> = self.accounts.list().unwrap_or_default().iter().map(kit_account).collect();
        v.sort_by(|a, b| b.last_used.cmp(&a.last_used).then(a.id.cmp(&b.id)));
        v
    }

    fn create(&mut self, name: &str) -> crate::Result<LocalAccount> {
        if !crate::accounts::valid_name(name) {
            return Err(crate::Error::Invalid(format!("\"{name}\" is not a valid name")));
        }
        let a = self.accounts.create(name)?;
        // Claim the name in the background: works offline, and a taken name
        // shows up as `name_conflict` the next time the picker lists it.
        let (accounts, server, id) = (self.accounts.clone(), self.server.clone(), a.id.clone());
        std::thread::spawn(move || {
            if let Err(e) = accounts.register(&id, &server) {
                log::info!("registering {id}: {e}");
            }
        });
        Ok(kit_account(&a))
    }

    fn rename(&mut self, id: &str, name: &str) -> crate::Result<LocalAccount> {
        let a = self.accounts.rename(id, name)?;
        let (accounts, server, id) = (self.accounts.clone(), self.server.clone(), a.id.clone());
        std::thread::spawn(move || {
            if let Err(e) = accounts.register(&id, &server) {
                log::info!("registering {id}: {e}");
            }
        });
        Ok(kit_account(&a))
    }

    fn link(&mut self, code: &str) -> crate::Result<LocalAccount> {
        Ok(kit_account(&self.accounts.link(code, &self.server)?))
    }

    fn touch(&mut self, id: &str) {
        let _ = self.accounts.touch(id);
    }

    fn player_settings(&self, id: &str, game: &str) -> Option<Value> {
        self.accounts.settings(id, game).ok().flatten()
    }

    fn set_player_settings(&mut self, id: &str, game: &str, settings: &Value) -> crate::Result<()> {
        Ok(self.accounts.set_settings(id, game, settings)?)
    }
}

/// One account's sync store for one game, with the API session to reach the server.
pub struct CoreSync {
    pub store: Store,
    pub api: Api,
}

fn pref(a: Ask) -> Pref {
    match a {
        Ask::Ask => Pref::Ask,
        Ask::Always => Pref::Always,
    }
}

fn ask(p: Pref) -> Ask {
    match p {
        Pref::Ask => Ask::Ask,
        Pref::Always => Ask::Always,
    }
}

impl SyncBackend for CoreSync {
    fn fetch(&mut self) -> crate::Result<RemoteStatus> {
        let r = self.store.fetch(&self.api)?;
        if r.flushed.offline {
            return Err(crate::Error::Other(r.flushed.error.unwrap_or_else(|| "offline".into())));
        }
        let newest = r.newest_pending();
        Ok(RemoteStatus {
            reachable: true,
            remote_newer: r.needs_prompt(),
            conflict: r.pending.iter().any(|p| p.conflict),
            remote_updated_at: newest.map(|p| p.remote_updated_at),
            remote_device: newest.and_then(|p| p.remote_device.clone()),
            local_updated_at: newest.map(|p| p.local_updated_at),
        })
    }

    fn use_remote(&mut self) -> crate::Result<()> {
        Ok(self.store.resolve(Choice::UseRemote)?)
    }

    fn keep_local(&mut self) -> crate::Result<()> {
        Ok(self.store.resolve(Choice::KeepLocal)?)
    }

    fn use_newest(&mut self) -> crate::Result<()> {
        Ok(self.store.resolve(Choice::Newest)?)
    }

    fn local_changed(&self) -> bool {
        self.store.has_local_changes().unwrap_or(false)
    }

    fn upload(&mut self) -> crate::Result<()> {
        let r = self.store.upload(&self.api)?;
        match r.error {
            // Still queued: a later run flushes it.
            Some(e) if r.offline || r.remaining > 0 => Err(crate::Error::Other(format!("{e} (kept, uploads later)"))),
            _ => Ok(()),
        }
    }

    fn prefs(&self) -> SyncPrefs {
        let p = self.store.prefs().unwrap_or_default();
        SyncPrefs { download: pref(p.download), upload: pref(p.upload) }
    }

    fn set_prefs(&mut self, prefs: SyncPrefs) -> crate::Result<()> {
        Ok(self.store.set_prefs(Prefs { download: ask(prefs.download), upload: ask(prefs.upload) })?)
    }

    fn cloud_saves(&self) -> Vec<SaveInfo> {
        self.store
            .saves()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.cloud.is_some() && matches!(s.state, SaveState::Cloud | SaveState::CloudNewer | SaveState::Synced | SaveState::Conflict))
            .map(|s| SaveInfo {
                title: s.meta.title.clone().unwrap_or_else(|| s.name.clone()),
                updated_at: s.meta.updated_at,
                playtime: s.meta.playtime,
                progress: s.meta.progress.clone(),
                size: s.size,
                name: s.name,
            })
            .collect()
    }

    fn upload_save(&mut self, save: &LocalSave) -> crate::Result<()> {
        let meta = BlobMeta {
            title: Some(save.info.title.clone()),
            playtime: save.info.playtime,
            progress: save.info.progress.clone(),
            updated_at: save.info.updated_at,
            extra: Default::default(),
        };
        self.store.put_blob_file(&save.info.name, &save.path, meta)?;
        self.upload()
    }

    fn download_save(&mut self, name: &str) -> crate::Result<PathBuf> {
        Ok(self.store.download_blob(&self.api, name)?)
    }
}

/// The account's synced key-value data for the game (warp state, `_wz.*`).
/// Values set here are queued for upload at once.
impl KvStore for Store {
    fn get(&self, key: &str) -> Option<Value> {
        Store::get(self, key).ok().flatten()
    }
    fn set(&mut self, key: &str, value: Value) -> crate::Result<()> {
        Ok(self.set_queued(key, value)?)
    }
}

impl KvStore for CoreSync {
    fn get(&self, key: &str) -> Option<Value> {
        KvStore::get(&self.store, key)
    }
    fn set(&mut self, key: &str, value: Value) -> crate::Result<()> {
        KvStore::set(&mut self.store, key, value)
    }
}

#[cfg(test)]
mod save_scope_tests {
    use super::*;

    #[test]
    fn follows_the_primary_account() {
        let dir = tempfile::tempdir().unwrap();
        let home = HomeAccounts { accounts: Accounts::at(dir.path()), server: "http://127.0.0.1:9".into() };
        let b = home.accounts.create("Sam").unwrap();
        let mut s = SaveScope::new("demo");
        let first = s.follow(&home, "primary").expect("first time");
        assert!(s.follow(&home, "primary").is_none(), "same account, nothing to reload");
        let second = s.follow(&home, &b.id).expect("switched");
        assert_ne!(first, second);
        assert_eq!(home.accounts.active(), b.id, "the switch is the machine's current player now");
        assert_eq!(s.current().unwrap().0, b.id);
    }
}
