//! The local Warpzone accounts of this computer, for the Players page: one
//! controller, one player, one account (design §1). Every account is its own
//! Ed25519 key; the first one is the device key every Warpzone program has
//! always used (`<home>/identity.key`).
//!
//! The page talks to an [`Accounts`] store ([`Local`]: the core's
//! `accounts` module on the shared home). Every call may block (disk, a lock
//! other Warpzone programs share, the network): call them from a job, never
//! on the UI thread.

use crate::tr::{t, tr};
use std::collections::BTreeMap;
use warpzone_core::accounts::{self as core, Accounts as CoreStore};
use warpzone_core::achievements::{self, Store, Unlocked};
use warpzone_core::api::Api;

/// One account on this computer.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LocalAccount {
    /// `primary` for the device key, else the local id.
    pub id: String,
    /// The name registered on the server.
    pub username: Option<String>,
    /// A name chosen but not registered yet (made offline, or taken).
    pub pending_name: Option<String>,
    /// The pending name was taken: the player has to choose another.
    pub name_conflict: bool,
    /// Unix seconds of the last game played with it (`None`: never).
    pub last_used: Option<i64>,
    /// Its recovery code was shown on this computer.
    pub recovery_shown: bool,
}

impl LocalAccount {
    pub fn primary(&self) -> bool {
        self.id == core::PRIMARY
    }

    /// The name to show.
    pub fn name(&self) -> String {
        self.username.clone().or_else(|| self.pending_name.clone()).unwrap_or_else(|| t("lc-player-no-name"))
    }

    /// Registered with the server (a real account, linkable from other devices).
    pub fn linked(&self) -> bool {
        self.username.is_some()
    }
}

impl From<core::LocalAccount> for LocalAccount {
    fn from(a: core::LocalAccount) -> Self {
        LocalAccount {
            username: a.username,
            pending_name: a.pending_name,
            name_conflict: a.name_conflict,
            last_used: (a.last_used > 0).then_some(a.last_used),
            recovery_shown: a.recovery_shown,
            id: a.id,
        }
    }
}

/// The accounts on this computer. Errors are messages for the player.
pub trait Accounts: Send + Sync {
    /// What is on this computer (no network).
    fn list(&self) -> Result<Vec<LocalAccount>, String>;
    /// Ask the server: names of linked accounts, register pending ones.
    fn refresh(&self) -> Result<Vec<LocalAccount>, String>;
    /// A new account with this name; works offline (registered later).
    fn create(&self, name: &str) -> Result<LocalAccount, String>;
    /// Bring an account from another device here with its link code.
    fn link(&self, code: &str) -> Result<LocalAccount, String>;
    /// Another name for an account that has none yet (or whose name was taken).
    fn rename(&self, id: &str, name: &str) -> Result<LocalAccount, String>;
    /// What removing the account from this computer would lose, if anything
    /// (asks the server how many devices the account has).
    fn remove_warning(&self, id: &str) -> Result<Option<String>, String>;
    /// Forget the account on this computer (its key; the account stays on the server).
    fn remove(&self, id: &str) -> Result<(), String>;
    /// Delete the account on the server, for good (and from this computer).
    fn delete(&self, id: &str) -> Result<(), String>;
    /// How many devices use the account (this one included; online).
    fn devices(&self, id: &str) -> Result<usize, String>;
    /// This device leaves the account; the other devices keep it.
    fn leave(&self, id: &str) -> Result<(), String>;
    /// A code to link another device to this account (online, valid 10 minutes).
    fn link_code(&self, id: &str) -> Result<String, String>;
    /// The account's recovery code (its key, as words).
    fn recovery_code(&self, id: &str) -> Result<String, String>;
    /// The API as this account.
    fn api(&self, id: &str) -> Result<Api, String>;
    /// What this account earned on this computer: of `games`, and of whatever
    /// else its journals have.
    fn achievements(&self, id: &str, games: &[String]) -> Result<BTreeMap<String, Vec<Unlocked>>, String>;
    /// The computer's current player (who games play and save as).
    fn active(&self) -> String;
    /// Make `id` the current player.
    fn set_active(&self, id: &str) -> Result<(), String>;
    /// Where the player's own launcher settings are kept (empty: unknown).
    fn save_id(&self, id: &str) -> String;
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The accounts of the shared Warpzone home (`warpzone_core::accounts`), the
/// same every game and `wz` see.
pub struct Local {
    pub store: CoreStore,
    pub server: String,
}

impl Accounts for Local {
    fn active(&self) -> String {
        self.store.active()
    }

    fn set_active(&self, id: &str) -> Result<(), String> {
        self.store.set_active(id).map_err(err)
    }

    fn save_id(&self, id: &str) -> String {
        self.store.save_id(id).unwrap_or_default()
    }

    fn list(&self) -> Result<Vec<LocalAccount>, String> {
        Ok(self.store.list().map_err(err)?.into_iter().map(LocalAccount::from).collect())
    }

    fn refresh(&self) -> Result<Vec<LocalAccount>, String> {
        for (id, r) in self.store.reconcile(&self.server) {
            if let Err(e) = r {
                log::warn!("account {id}: {e}");
            }
        }
        self.list()
    }

    fn create(&self, name: &str) -> Result<LocalAccount, String> {
        let a = self.store.create(name).map_err(err)?;
        // Claim the name now if the server is there; offline it waits.
        let _ = self.store.register(&a.id, &self.server);
        Ok(self.store.get(&a.id).map_err(err)?.into())
    }

    fn link(&self, code: &str) -> Result<LocalAccount, String> {
        Ok(self.store.link(code.trim(), &self.server).map_err(err)?.into())
    }

    fn rename(&self, id: &str, name: &str) -> Result<LocalAccount, String> {
        if self.store.get(id).map_err(err)?.username.is_some() {
            self.store.rename_registered(id, &self.server, name).map_err(err)?;
            return Ok(self.store.get(id).map_err(err)?.into());
        }
        self.store.rename(id, name).map_err(err)?;
        let _ = self.store.register(id, &self.server);
        Ok(self.store.get(id).map_err(err)?.into())
    }

    fn remove_warning(&self, id: &str) -> Result<Option<String>, String> {
        let c = self.store.remove_check(id, Some(&self.server)).map_err(err)?;
        Ok(remove_warning(&c))
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        // The main account cannot leave this computer (its key is the
        // device's), but an unregistered one drops its name — a taken or a
        // pending one — and is a player without a name again (2026-11-19).
        let a = self.store.get(id).map_err(err)?;
        if a.is_primary() {
            if a.is_registered() {
                return Err(t("lc-remove-primary"));
            }
            return self.store.forget_registration(id).map_err(err);
        }
        self.store.remove(id).map_err(err)
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        self.store.api(id, &self.server).map_err(err)?.delete_account().map_err(err)?;
        // The main account stays on this computer, without a name.
        self.store.deleted(id).map_err(err)
    }

    fn devices(&self, id: &str) -> Result<usize, String> {
        self.store.devices(id, &self.server).map_err(err)
    }

    fn leave(&self, id: &str) -> Result<(), String> {
        self.store.leave(id, &self.server).map_err(err)
    }

    fn link_code(&self, id: &str) -> Result<String, String> {
        self.store.link_code(id, &self.server).map(|c| c.code).map_err(err)
    }

    fn recovery_code(&self, id: &str) -> Result<String, String> {
        self.store.recovery_code(id).map_err(err)
    }

    fn api(&self, id: &str) -> Result<Api, String> {
        self.store.api(id, &self.server).map_err(err)
    }

    fn achievements(&self, id: &str, games: &[String]) -> Result<BTreeMap<String, Vec<Unlocked>>, String> {
        let mut out = BTreeMap::new();
        for g in games.iter().cloned().chain(achievements::games_of(&self.store, id)) {
            if let std::collections::btree_map::Entry::Vacant(e) = out.entry(g) {
                let list = Store::open(&self.store, id, e.key()).and_then(|s| s.list()).map_err(err)?;
                e.insert(list);
            }
        }
        Ok(out)
    }
}

/// What removing an account would lose ([`core::RemoveCheck`]), for the player.
fn remove_warning(c: &core::RemoveCheck) -> Option<String> {
    if c.primary {
        return Some(if c.registered { t("lc-remove-primary") } else { t("lc-remove-primary-name") });
    }
    let mut w = Vec::new();
    if !c.registered {
        w.push(t("lc-remove-unregistered"));
    } else if c.only_key != Some(false) && !c.recovery_shown {
        w.push(t("lc-remove-only-device"));
    }
    if c.unsynced > 0 {
        w.push(tr!("lc-remove-unsynced", count = c.unsynced));
    }
    (!w.is_empty()).then(|| w.join(" "))
}

/// "3 hours ago" for the last time an account played.
pub fn ago(then: Option<i64>, now: i64) -> String {
    let Some(at) = then else { return t("lc-played-never") };
    let s = (now - at).max(0);
    match s {
        0..60 => t("lc-played-now"),
        60..3600 => tr!("lc-played-minutes", count = s / 60),
        3600..86_400 => tr!("lc-played-hours", count = s / 3600),
        86_400..2_592_000 => tr!("lc-played-days", count = s / 86_400),
        _ => tr!("lc-played-months", count = s / 2_592_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_states() {
        let a = LocalAccount { id: "primary".into(), ..Default::default() };
        assert!(a.primary() && !a.linked());
        assert_eq!(a.name(), "Player without a name");
        let b = LocalAccount { id: "k3".into(), pending_name: Some("Mia".into()), ..Default::default() };
        assert_eq!((b.name().as_str(), b.linked(), b.primary()), ("Mia", false, false));
        let c = LocalAccount { username: Some("jan".into()), pending_name: Some("old".into()), ..b };
        assert_eq!((c.name().as_str(), c.linked()), ("jan", true));
    }

    #[test]
    fn last_used_reads_naturally() {
        assert_eq!(ago(None, 100), "never played here");
        assert_eq!(ago(Some(100), 130), "played just now");
        assert_eq!(ago(Some(0), 60), "played 1 minute ago");
        assert_eq!(ago(Some(0), 3 * 3600 + 5), "played 3 hours ago");
        assert_eq!(ago(Some(0), 86_400 * 2), "played 2 days ago");
        assert_eq!(ago(Some(0), 2_592_000 * 5), "played 5 months ago");
        // A clock that went backwards is "just now", not negative.
        assert_eq!(ago(Some(500), 100), "played just now");
    }

    #[test]
    fn accounts_offline_on_a_home_of_their_own() {
        let home = std::env::temp_dir().join(format!("wz-players-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // Nothing listens on port 9: every server call fails, as offline.
        let l = Local { store: CoreStore::at(&home), server: "http://127.0.0.1:9".into() };
        let first = l.list().unwrap();
        assert_eq!(first.len(), 1);
        assert!(first[0].primary() && !first[0].linked());
        // A new account works offline: its name waits to be registered.
        let mia = l.create("Mia").unwrap();
        assert_eq!((mia.name().as_str(), mia.linked(), mia.pending_name.as_deref()), ("Mia", false, Some("Mia")));
        assert_eq!(l.refresh().unwrap().len(), 2);
        assert!(l.create("mia").is_err(), "a name already on this computer");
        // Never registered: removing it loses it, and says so.
        assert!(l.remove_warning(&mia.id).unwrap().is_some_and(|w| w.contains("for good")));
        assert!(!l.list().unwrap()[1].recovery_shown);
        assert!(l.recovery_code(&mia.id).is_ok_and(|c| !c.is_empty()));
        assert!(l.list().unwrap()[1].recovery_shown);
        assert!(l.link_code(&mia.id).is_err() && l.link("ABCDEF").is_err());
        // The main account stays; an unregistered (taken, pending) name is
        // dropped (2026-11-19: it could not be removed at all).
        l.rename("primary", "Kim").unwrap();
        assert!(l.remove_warning("primary").unwrap().is_some_and(|w| w.contains("without a name")));
        l.remove("primary").unwrap();
        let p = l.list().unwrap().into_iter().find(|a| a.primary()).unwrap();
        assert!(p.pending_name.is_none() && !p.name_conflict && !p.linked());
        l.remove(&mia.id).unwrap();
        assert_eq!(l.list().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&home);
    }
}
