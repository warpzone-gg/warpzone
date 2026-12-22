//! `wz_mods_*`: the mod archive from inside a game (2026-11-29, for in-game
//! map and scenario catalogs): list, details, add to or take out of the
//! active set, and the installed active set offline (`include/warpzone.h`,
//! section "mods from inside a game"), and publish to it: upload and the
//! player's own mods with their moderation state (2026-12-07). JSON out with the shapes of
//! `docs/api.md` / `warpzone_core::modstore`; strings are freed with
//! `wz_string_free`, NULL + `wz_last_error` on failure. All but
//! `wz_mods_active` BLOCK on the network.

use crate::local::{api_for, json_out, need};
use crate::s;
use serde_json::{Value, json};
use std::ffi::{c_char, c_int};
use std::path::{Path, PathBuf};
use warpzone_core::modstore::ModStore;
use warpzone_protocol::mods::{Lockfile, Manifest};

fn set_json(lock: Option<Lockfile>, paths: Vec<PathBuf>) -> Value {
    json!({ "lockfile": lock, "paths": paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>() })
}

/// `[ModSummary]`. category, query and server may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mods_list(game: *const c_char, category: *const c_char, query: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| api_for(std::ptr::null(), server)?.mods(need(game, "game")?, unsafe { s(category) }, unsafe { s(query) }))())
}

/// `ModDetail`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mod_detail(game: *const c_char, name: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| api_for(std::ptr::null(), server)?.mod_detail(need(game, "game")?, need(name, "name")?))())
}

unsafe fn change(game: *const c_char, game_version: *const c_char, name: *const c_char, extract: c_int, server: *const c_char, add: bool) -> *mut c_char {
    json_out((|| {
        let api = api_for(std::ptr::null(), server)?;
        let store = ModStore::new(need(game, "game")?, extract != 0);
        let (lock, paths) = store.change(&api, need(game_version, "game_version")?, need(name, "name")?, add)?;
        Ok(set_json(lock, paths))
    })())
}

/// Resolve the active set plus `name`, install and activate it: `{"lockfile","paths"}`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mods_add(
    game: *const c_char,
    game_version: *const c_char,
    name: *const c_char,
    extract: c_int,
    server: *const c_char,
) -> *mut c_char {
    unsafe { change(game, game_version, name, extract, server, true) }
}

/// The same without `name`; `{"lockfile": null, "paths": []}` once no mod is left.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mods_remove(
    game: *const c_char,
    game_version: *const c_char,
    name: *const c_char,
    extract: c_int,
    server: *const c_char,
) -> *mut c_char {
    unsafe { change(game, game_version, name, extract, server, false) }
}

/// The installed active set, offline: `{"lockfile","paths"}` (`null`, `[]`
/// without mods). Fails when the lockfile does not verify or a mod in it is
/// missing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mods_active(game: *const c_char) -> *mut c_char {
    json_out((|| {
        let store = ModStore::new(need(game, "game")?, false);
        match store.active() {
            Some(l) => {
                let paths = store.paths(&l)?;
                Ok(set_json(Some(l), paths))
            }
            None => Ok(set_json(None, Vec::new())),
        }
    })())
}

/// Upload a mod version as the local identity (it goes to the moderation
/// queue): `{"name","version","sha256","state"}`. `manifest_json` is the
/// `warpzone-mod.json` text, checked here before anything is sent.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mod_upload(game: *const c_char, manifest_json: *const c_char, archive_path: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| {
        let m: Manifest = serde_json::from_str(need(manifest_json, "manifest_json")?).map_err(|e| warpzone_core::Error::Other(format!("manifest: {e}")))?;
        m.check().map_err(|e| warpzone_core::Error::Other(e.to_string()))?;
        let archive = Path::new(need(archive_path, "archive_path")?);
        api_for(std::ptr::null(), server)?.upload_mod(need(game, "game")?, &m, archive)
    })())
}

/// The local identity's own mods in `game`, every version with its state:
/// `[ModDetail]`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_mods_mine(game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| api_for(std::ptr::null(), server)?.my_mods(need(game, "game")?))())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{CStr, CString};

    #[test]
    fn no_active_set_is_an_empty_one_and_a_missing_game_an_error() {
        // A game nobody has: whichever home the tests run with has no set.
        let g = CString::new("nogame-mods-test").unwrap();
        let p = unsafe { wz_mods_active(g.as_ptr()) };
        assert!(!p.is_null());
        let v: Value = serde_json::from_str(&unsafe { CStr::from_ptr(p) }.to_string_lossy()).unwrap();
        assert_eq!(v, json!({ "lockfile": null, "paths": [] }));
        unsafe { crate::local::wz_string_free(p) };
        assert!(unsafe { wz_mods_active(std::ptr::null()) }.is_null());
        assert!(unsafe { CStr::from_ptr(crate::wz_last_error()) }.to_string_lossy().contains("game"));
    }

    #[test]
    fn an_upload_with_a_bad_manifest_fails_before_the_network() {
        let (g, a) = (CString::new("demo").unwrap(), CString::new("/nonexistent.zip").unwrap());
        let bad = CString::new("{\"name\": \"x\"}").unwrap();
        assert!(unsafe { wz_mod_upload(g.as_ptr(), bad.as_ptr(), a.as_ptr(), std::ptr::null()) }.is_null());
        assert!(unsafe { CStr::from_ptr(crate::wz_last_error()) }.to_string_lossy().contains("manifest"));
        assert!(unsafe { wz_mod_upload(g.as_ptr(), std::ptr::null(), a.as_ptr(), std::ptr::null()) }.is_null());
    }
}
