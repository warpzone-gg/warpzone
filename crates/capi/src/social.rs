//! `wz_friends_*`, `wz_presence_set` and `wz_achievement*`
//! (`include/warpzone.h`, section "friends and achievements"). JSON out, with the
//! shapes of `docs/api.md`; strings are freed with `wz_string_free`. Calls marked
//! BLOCKS in the header talk to the server: make them from a loading screen or a
//! thread of your own. `wz_achievement_unlock` never does.

use crate::local::{account_or_primary, api_for, int_out, json_out, need};
use crate::{s, set_error};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::sync::{Arc, Mutex, OnceLock};
use warpzone_core::accounts::Accounts;
use warpzone_core::achievements::Store;
use warpzone_kit::achievements::Achievements;
use warpzone_protocol::api::PresenceUpdate;

/// One sender per game for the life of the program: unlocks go out in the
/// background, and C has nothing to hold on to.
fn achievements(game: &str) -> Arc<Achievements> {
    static ALL: OnceLock<Mutex<HashMap<String, Arc<Achievements>>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    all.entry(game.to_string()).or_insert_with(|| Arc::new(Achievements::open(game))).clone()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_unlock(game: *const c_char, account: *const c_char, id: *const c_char) -> c_int {
    let (Some(game), Some(id)) = (unsafe { s(game) }, unsafe { s(id) }) else {
        set_error("game and id are required");
        return -1;
    };
    match achievements(game).unlock(account_or_primary(account), id) {
        Ok(new) => new as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_unlock_seat(
    game: *const c_char,
    seats: *const crate::kit::WzSeats,
    seat: u32,
    machine: u16,
    id: *const c_char,
) -> c_int {
    let (Some(game), Some(id), Some(seats)) = (unsafe { s(game) }, unsafe { s(id) }, unsafe { seats.as_ref() }) else {
        set_error("game, seats and id are required");
        return -1;
    };
    match achievements(game).unlock_seat(&seats.seats, seat, machine, id) {
        Ok(n) => n as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// `which`: `count` seat ids; NULL with 0 is no seat.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_unlock_seats(
    game: *const c_char,
    seats: *const crate::kit::WzSeats,
    which: *const u32,
    count: usize,
    machine: u16,
    id: *const c_char,
) -> c_int {
    let (Some(game), Some(id), Some(seats)) = (unsafe { s(game) }, unsafe { s(id) }, unsafe { seats.as_ref() }) else {
        set_error("game, seats and id are required");
        return -1;
    };
    if which.is_null() && count > 0 {
        set_error("which is NULL");
        return -1;
    }
    let which: &[u32] = if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(which, count) } };
    match achievements(game).unlock_seats(&seats.seats, which, machine, id) {
        Ok(n) => n as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_unlock_game(game: *const c_char, seats: *const crate::kit::WzSeats, machine: u16, id: *const c_char) -> c_int {
    let (Some(game), Some(id), Some(seats)) = (unsafe { s(game) }, unsafe { s(id) }, unsafe { seats.as_ref() }) else {
        set_error("game, seats and id are required");
        return -1;
    };
    match achievements(game).unlock_game(&seats.seats, machine, id) {
        Ok(n) => n as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_progress(game: *const c_char, account: *const c_char, id: *const c_char, value: u32, goal: u32) -> c_int {
    let (Some(game), Some(id)) = (unsafe { s(game) }, unsafe { s(id) }) else {
        set_error("game and id are required");
        return -1;
    };
    match achievements(game).progress(account_or_primary(account), id, value, goal) {
        Ok(new) => new as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_progress_seat(
    game: *const c_char,
    seats: *const crate::kit::WzSeats,
    seat: u32,
    machine: u16,
    id: *const c_char,
    value: u32,
    goal: u32,
) -> c_int {
    let (Some(game), Some(id), Some(seats)) = (unsafe { s(game) }, unsafe { s(id) }, unsafe { seats.as_ref() }) else {
        set_error("game, seats and id are required");
        return -1;
    };
    match achievements(game).progress_seat(&seats.seats, seat, machine, id, value, goal) {
        Ok(n) => n as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// The progress this machine knows, 0 without any, -1 on error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievement_progress_get(game: *const c_char, account: *const c_char, id: *const c_char) -> i64 {
    let (Some(game), Some(id)) = (unsafe { s(game) }, unsafe { s(id) }) else {
        set_error("game and id are required");
        return -1;
    };
    match achievements(game).progress_of(account_or_primary(account), id) {
        Ok(v) => v as i64,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_mute(game: *const c_char, muted: c_int) {
    if let Some(g) = unsafe { s(game) } {
        achievements(g).set_muted(muted != 0);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_list(game: *const c_char, account: *const c_char) -> *mut c_char {
    json_out(need(game, "game").and_then(|g| achievements(g).list(account_or_primary(account)).map_err(|e| warpzone_core::Error::Other(e.to_string()))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_flush(game: *const c_char, server: *const c_char) -> c_int {
    let Some(game) = (unsafe { s(game) }) else {
        set_error("game is required");
        return -1;
    };
    let accounts = Accounts::open();
    let list = match accounts.list() {
        Ok(l) => l,
        Err(e) => {
            set_error(e.to_string());
            return -1;
        }
    };
    let mut left = 0;
    for a in list {
        let Ok(store) = Store::open(&accounts, &a.id, game) else { continue };
        if store.queued().unwrap_or(0) == 0 {
            continue;
        }
        let target = unsafe { s(server) }.map(String::from).or(a.server).unwrap_or_else(warpzone_core::server_url);
        left += match accounts.api(&a.id, &target).and_then(|api| store.flush(&api)) {
            Ok(r) => r.remaining,
            Err(_) => store.queued().unwrap_or(0),
        };
    }
    left as c_int
}

/// At quit: let the background send finish, for up to `timeout_ms`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_shutdown(game: *const c_char, timeout_ms: u32) -> c_int {
    let Some(game) = (unsafe { s(game) }) else {
        set_error("game is required");
        return -1;
    };
    achievements(game).shutdown(std::time::Duration::from_millis(timeout_ms.into())) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_of(username: *const c_char, game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(username, "username").and_then(|u| api_for(std::ptr::null(), server)?.achievements(u, unsafe { s(game) })))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_achievements_stats(game: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(game, "game").and_then(|g| api_for(std::ptr::null(), server)?.achievement_stats(g)))
}

// ---------------------------------------------------------------- friends

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_list(account: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(api_for(account, server).and_then(|a| a.friends()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_request(account: *const c_char, username: *const c_char, code: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| {
        let api = api_for(account, server)?;
        match (unsafe { s(username) }, unsafe { s(code) }) {
            (Some(u), None) => api.friend_request(u),
            (None, Some(c)) => api.friend_request_by_code(c),
            _ => Err(warpzone_core::Error::Other("give a username or a code".into())),
        }
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_answer(account: *const c_char, id: i64, accept: c_int, server: *const c_char) -> c_int {
    int_out(api_for(account, server).and_then(|a| a.answer_friend_request(id, accept != 0)).map(drop))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_remove(account: *const c_char, username: *const c_char, server: *const c_char) -> c_int {
    int_out(need(username, "username").and_then(|u| api_for(account, server)?.remove_friend(u)).map(drop))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_block(account: *const c_char, username: *const c_char, server: *const c_char) -> c_int {
    int_out(need(username, "username").and_then(|u| api_for(account, server)?.block(u)).map(drop))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_unblock(account: *const c_char, username: *const c_char, server: *const c_char) -> c_int {
    int_out(need(username, "username").and_then(|u| api_for(account, server)?.unblock(u)).map(drop))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_friends_code(account: *const c_char, rotate: c_int, server: *const c_char) -> *mut c_char {
    json_out(api_for(account, server).and_then(|a| if rotate != 0 { a.rotate_friend_code() } else { a.friend_code() }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_presence_set(account: *const c_char, game: *const c_char, appear_offline: c_int, server: *const c_char) -> c_int {
    let update =
        PresenceUpdate { appear_offline: (appear_offline >= 0).then_some(appear_offline != 0), away: None, game: unsafe { s(game) }.map(String::from) };
    int_out(api_for(account, server).and_then(|a| a.set_presence(&update)).map(drop))
}

/// Replays on the server, here because they are also just routes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replays_list(account: *const c_char, game: *const c_char, before: i64, limit: u32, server: *const c_char) -> *mut c_char {
    json_out(need(game, "game").and_then(|g| api_for(account, server)?.replays(g, (before > 0).then_some(before), (limit > 0).then_some(limit))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_upload(account: *const c_char, game: *const c_char, path: *const c_char, server: *const c_char) -> *mut c_char {
    json_out((|| {
        let path = std::path::Path::new(need(path, "path")?);
        let duration = warpzone_kit::replay::ReplayReader::open(path).map_err(|e| warpzone_core::Error::Other(e.to_string()))?.duration_ticks();
        api_for(account, server)?.upload_replay(need(game, "game")?, path, duration)
    })())
}

/// `winner`: `n` winning seats (0.3.94); NULL with 0 for none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_upload_won(
    account: *const c_char,
    game: *const c_char,
    path: *const c_char,
    winner: *const u32,
    n: usize,
    server: *const c_char,
) -> *mut c_char {
    json_out((|| {
        let path = std::path::Path::new(need(path, "path")?);
        let winner: &[u32] = if winner.is_null() || n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(winner, n.min(256)) } };
        let duration = warpzone_kit::replay::ReplayReader::open(path).map_err(|e| warpzone_core::Error::Other(e.to_string()))?.duration_ticks();
        api_for(account, server)?.upload_replay_won(need(game, "game")?, path, duration, winner)
    })())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_info_remote(account: *const c_char, id: *const c_char, token: *const c_char, server: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|i| api_for(account, server)?.replay(i, unsafe { s(token) })))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_download(
    account: *const c_char,
    id: *const c_char,
    token: *const c_char,
    dest: *const c_char,
    server: *const c_char,
) -> c_int {
    int_out((|| api_for(account, server)?.download_replay(need(id, "id")?, unsafe { s(token) }, std::path::Path::new(need(dest, "dest")?)).map(drop))())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_share(account: *const c_char, id: *const c_char, revoke: c_int, server: *const c_char) -> *mut c_char {
    json_out(need(id, "id").and_then(|i| {
        let api = api_for(account, server)?;
        if revoke != 0 { api.unshare_replay(i) } else { api.share_replay(i) }
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_delete(account: *const c_char, id: *const c_char, server: *const c_char) -> c_int {
    int_out(need(id, "id").and_then(|i| api_for(account, server)?.delete_replay(i)).map(drop))
}

/// `{"key": "text", "n": 3}` as what `i18n::format` takes.
pub(crate) fn fluent_args(json: Option<&str>) -> Result<Vec<(String, Value)>, String> {
    match json {
        None => Ok(Vec::new()),
        Some(t) => match serde_json::from_str::<Value>(t) {
            Ok(Value::Object(m)) => Ok(m.into_iter().collect()),
            _ => Err(json!({ "error": "args must be a JSON object" }).to_string()),
        },
    }
}
