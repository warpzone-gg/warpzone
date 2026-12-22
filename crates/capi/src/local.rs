//! `wz_accounts_*` and `wz_sync_*`: local accounts per seat and the sync of
//! settings, progress and savegames (`include/warpzone.h`, section "accounts
//! on this machine" and "sync"). JSON in, JSON out, with the shapes of
//! `warpzone_core::{accounts, sync}`; strings the library returns are freed
//! with `wz_string_free`.
//!
//! These calls work on the shared home directory (`WARPZONE_HOME`, set by
//! `wz_create` when `wz_config.home` is given). Calls that talk to the
//! server block (up to the network timeouts): make them from a loading
//! screen or a thread of your own.

use crate::{WzClient, s, set_error};
use serde::Serialize;
use serde_json::{Value, json};
use std::ffi::{CString, c_char, c_int};
use warpzone_core::accounts::{Accounts, PRIMARY, RegisterOutcome};
use warpzone_core::sync::{Choice, Store};
use warpzone_protocol::sync::{BlobMeta, Prefs};

pub(crate) fn text_out(t: String) -> *mut c_char {
    CString::new(t.replace('\0', " ")).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
}

pub(crate) fn json_out<T: Serialize>(r: warpzone_core::Result<T>) -> *mut c_char {
    match r {
        Ok(v) => text_out(serde_json::to_string(&v).expect("serialisable")),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

pub(crate) fn int_out(r: warpzone_core::Result<()>) -> c_int {
    match r {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

pub(crate) fn need<'a>(p: *const c_char, what: &str) -> warpzone_core::Result<&'a str> {
    unsafe { s(p) }.ok_or_else(|| warpzone_core::Error::Other(format!("{what} is required")))
}

pub(crate) fn account_or_primary<'a>(p: *const c_char) -> &'a str {
    unsafe { s(p) }.unwrap_or(PRIMARY)
}

pub(crate) fn server_or_default(p: *const c_char) -> String {
    unsafe { s(p) }.map(String::from).unwrap_or_else(warpzone_core::server_url)
}

fn outcome(r: RegisterOutcome) -> Value {
    match r {
        RegisterOutcome::Registered(a) => json!({ "outcome": "registered", "account": a }),
        RegisterOutcome::Existing(a) => json!({ "outcome": "existing", "account": a }),
        RegisterOutcome::NameTaken => json!({ "outcome": "name_taken" }),
        RegisterOutcome::NameRejected(m) => json!({ "outcome": "name_rejected", "message": m }),
        RegisterOutcome::Offline(m) => json!({ "outcome": "offline", "message": m }),
        RegisterOutcome::NoName => json!({ "outcome": "no_name" }),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_string_free(p: *mut c_char) {
    if !p.is_null() {
        drop(unsafe { CString::from_raw(p) });
    }
}

// ---------------------------------------------------------------- accounts

#[unsafe(no_mangle)]
pub extern "C" fn wz_accounts_list() -> *mut c_char {
    json_out(Accounts::open().list())
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_accounts_count() -> c_int {
    match Accounts::open().list() {
        Ok(l) => l.len() as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_accounts_get(index: c_int) -> *mut c_char {
    json_out(Accounts::open().list().and_then(|l| {
        usize::try_from(index).ok().and_then(|i| l.into_iter().nth(i)).ok_or_else(|| warpzone_core::Error::Other(format!("no account at index {index}")))
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_create(name: *const c_char) -> *mut c_char {
    json_out(need(name, "name").and_then(|n| Accounts::open().create(n)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_rename(id: *const c_char, name: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|id| need(name, "name").and_then(|n| Accounts::open().rename(id, n))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_register(id: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|id| Accounts::open().register(id, &server_or_default(server))).map(outcome))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_reconcile(server: *const c_char) -> *mut c_char {
    let list: Vec<Value> = Accounts::open()
        .reconcile(&server_or_default(server))
        .into_iter()
        .map(|(id, r)| {
            let mut v = match r {
                Ok(o) => outcome(o),
                Err(e) => json!({ "outcome": "error", "message": e.to_string() }),
            };
            v["id"] = json!(id);
            v
        })
        .collect();
    json_out(Ok(list))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_link(code: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(code, "code").and_then(|c| Accounts::open().link(c, &server_or_default(server))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_link_code(id: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|id| Accounts::open().link_code(id, &server_or_default(server))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_recovery_code(id: *const c_char) -> *mut c_char {
    match need(id, "id").and_then(|id| Accounts::open().recovery_code(id)) {
        Ok(c) => text_out(c),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_remove_check(id: *const c_char, server: *const c_char) -> *mut c_char {
    let server = unsafe { s(server) };
    json_out(need(id, "id").and_then(|id| Accounts::open().remove_check(id, server)).map(|c| {
        let mut v = serde_json::to_value(&c).expect("serialisable");
        v["warning"] = json!(c.warning());
        v
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_remove(id: *const c_char) -> c_int {
    int_out(need(id, "id").and_then(|id| Accounts::open().remove(id)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_touch(id: *const c_char) -> c_int {
    int_out(need(id, "id").and_then(|id| Accounts::open().touch(id)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_settings(id: *const c_char, game: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|id| need(game, "game").and_then(|g| Accounts::open().settings(id, g))).map(|v| v.unwrap_or(Value::Null)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_set_settings(id: *const c_char, game: *const c_char, settings_json: *const c_char) -> c_int {
    int_out((|| {
        let v: Value = serde_json::from_str(need(settings_json, "settings")?).map_err(|e| warpzone_core::Error::Other(format!("settings: {e}")))?;
        Accounts::open().set_settings(need(id, "id")?, need(game, "game")?, &v)
    })())
}

/// The machine's current player (`"primary"` or a local id): who a game
/// plays and saves as when no seat chose an account.
#[unsafe(no_mangle)]
pub extern "C" fn wz_accounts_active() -> *mut c_char {
    text_out(Accounts::open().active())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_set_active(id: *const c_char) -> c_int {
    int_out(need(id, "id").and_then(|id| Accounts::open().set_active(id)))
}

/// The directory where `game` keeps account `id`'s save data (NULL: the
/// current player), created.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_save_dir(id: *const c_char, game: *const c_char) -> *mut c_char {
    let a = Accounts::open();
    let id = unsafe { s(id) }.map(String::from).unwrap_or_else(|| a.active());
    match need(game, "game").and_then(|g| a.save_dir(&id, g)) {
        Ok(p) => text_out(p.to_string_lossy().into_owned()),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

/// Copy the saves of an older version (one directory for everybody) to
/// the first account that asks: 1 copied, 0 nothing to do, -1 error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_accounts_adopt_legacy_saves(id: *const c_char, game: *const c_char, legacy_dir: *const c_char) -> c_int {
    let r = (|| {
        let a = Accounts::open();
        let id = unsafe { s(id) }.map(String::from).unwrap_or_else(|| a.active());
        a.adopt_legacy_saves(&id, need(game, "game")?, std::path::Path::new(need(legacy_dir, "legacy_dir")?))
    })();
    match r {
        Ok(b) => b as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// The further local accounts playing on this client's device.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_set_local_players(c: *mut WzClient, ids_json: *const c_char) -> c_int {
    let Some(c) = (unsafe { c.as_mut() }) else { return -1 };
    int_out((|| {
        let ids: Vec<String> = match unsafe { s(ids_json) } {
            Some(t) => serde_json::from_str(t).map_err(|e| warpzone_core::Error::Other(format!("ids: {e}")))?,
            None => Vec::new(),
        };
        let accounts = Accounts::open();
        let seats = ids.iter().map(|id| accounts.local_seat(id)).collect::<warpzone_core::Result<Vec<_>>>()?;
        c.inner.set_local_players(seats);
        Ok(())
    })())
}

// ---------------------------------------------------------------- sync

fn store(account: *const c_char, game: *const c_char) -> warpzone_core::Result<Store> {
    Accounts::open().sync(account_or_primary(account), need(game, "game")?)
}

pub(crate) fn api_for(account: *const c_char, server: *const c_char) -> warpzone_core::Result<warpzone_core::api::Api> {
    let accounts = Accounts::open();
    let id = account_or_primary(account);
    let server = match unsafe { s(server) } {
        Some(s) => s.to_string(),
        None => accounts.get(id)?.server.unwrap_or_else(warpzone_core::server_url),
    };
    accounts.api(id, &server)
}

fn choice(p: *const c_char) -> warpzone_core::Result<Choice> {
    match unsafe { s(p) } {
        Some("use_remote" | "remote") => Ok(Choice::UseRemote),
        Some("keep_local" | "local") => Ok(Choice::KeepLocal),
        Some("newest") => Ok(Choice::Newest),
        other => Err(warpzone_core::Error::Other(format!("choice must be use_remote, keep_local or newest, not {other:?}"))),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_fetch(account: *const c_char, game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.fetch(&api_for(account, server)?)).map(|r| {
        let mut v = serde_json::to_value(&r).expect("serialisable");
        v["needs_prompt"] = json!(r.needs_prompt());
        v["newest_pending"] = json!(r.newest_pending());
        v
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_resolve(account: *const c_char, game: *const c_char, choice_name: *const c_char, key: *const c_char) -> c_int {
    int_out((|| {
        let st = store(account, game)?;
        let c = choice(choice_name)?;
        match unsafe { s(key) } {
            Some(k) => st.resolve_key(k, c),
            None => st.resolve(c),
        }
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_get(account: *const c_char, game: *const c_char, key: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.get(need(key, "key")?)).map(|v| v.unwrap_or(Value::Null)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_set(account: *const c_char, game: *const c_char, key: *const c_char, value_json: *const c_char, queue: c_int) -> c_int {
    int_out((|| {
        let st = store(account, game)?;
        let v: Value = serde_json::from_str(need(value_json, "value")?).map_err(|e| warpzone_core::Error::Other(format!("value: {e}")))?;
        if queue != 0 { st.set_queued(need(key, "key")?, v) } else { st.set(need(key, "key")?, v) }
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_has_local_changes(account: *const c_char, game: *const c_char) -> c_int {
    match store(account, game).and_then(|st| st.has_local_changes()) {
        Ok(b) => b as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_upload(account: *const c_char, game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.upload(&api_for(account, server)?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_flush(account: *const c_char, game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.flush(&api_for(account, server)?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_flush_all(server: *const c_char) -> *mut c_char {
    let list: Vec<Value> = warpzone_core::sync::flush_all(&Accounts::open(), &server_or_default(server))
        .into_iter()
        .map(|o| match o.result {
            Ok(r) => json!({ "account": o.account, "game": o.game, "report": r }),
            Err(e) => json!({ "account": o.account, "game": o.game, "error": e.to_string() }),
        })
        .collect();
    json_out(Ok(list))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_status(account: *const c_char, game: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.status()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_set_prefs(account: *const c_char, game: *const c_char, prefs_json: *const c_char) -> c_int {
    int_out((|| {
        let p: Prefs = serde_json::from_str(need(prefs_json, "prefs")?).map_err(|e| warpzone_core::Error::Other(format!("prefs: {e}")))?;
        store(account, game)?.set_prefs(p)
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_saves(account: *const c_char, game: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.saves()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_put_blob(
    account: *const c_char,
    game: *const c_char,
    name: *const c_char,
    path: *const c_char,
    meta_json: *const c_char,
) -> c_int {
    int_out((|| {
        let meta: BlobMeta = match unsafe { s(meta_json) } {
            Some(t) => serde_json::from_str(t).map_err(|e| warpzone_core::Error::Other(format!("meta: {e}")))?,
            None => BlobMeta::default(),
        };
        store(account, game)?.put_blob_file(need(name, "name")?, std::path::Path::new(need(path, "path")?), meta)
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_upload_blob(account: *const c_char, game: *const c_char, name: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.upload_blob(&api_for(account, server)?, need(name, "name")?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_download_blob(account: *const c_char, game: *const c_char, name: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(store(account, game).and_then(|st| st.download_blob(&api_for(account, server)?, need(name, "name")?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_resolve_save(
    account: *const c_char,
    game: *const c_char,
    name: *const c_char,
    choice_name: *const c_char,
    server: *const c_char,
) -> c_int {
    int_out((|| store(account, game)?.resolve_save(&api_for(account, server)?, need(name, "name")?, choice(choice_name)?))())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_sync_delete_blob(account: *const c_char, game: *const c_char, name: *const c_char, cloud: c_int) -> c_int {
    int_out((|| store(account, game)?.delete_blob(need(name, "name")?, cloud != 0))())
}
