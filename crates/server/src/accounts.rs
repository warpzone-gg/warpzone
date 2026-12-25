//! Usernames and devices. An account is a username plus one or more device
//! keys; nothing personal is stored.

use crate::auth::{Auth, client_ip};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::HeaderMap;
use rusqlite::{OptionalExtension, params};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use warpzone_protocol::api::*;
use warpzone_protocol::names::{self, LINK_CODE_LEN};
use warpzone_protocol::now;

pub fn check_username(state: &AppState, name: &str) -> Result<(), ApiError> {
    if !names::valid_username(name) {
        return Err(ApiError::bad("usernames are 3-16 letters, digits, _ or -, starting with a letter or digit"));
    }
    if names::reserved_username(name) {
        return Err(ApiError::bad("that username is reserved"));
    }
    let lower = name.to_ascii_lowercase();
    let staff = state.staff.read().unwrap();
    if staff.staff.blocked_words.iter().any(|w| !w.is_empty() && lower.contains(&w.to_ascii_lowercase())) {
        return Err(ApiError::bad("please choose another username"));
    }
    Ok(())
}

/// How often a player may change their own name (2026-12-24).
pub const RENAME_EVERY: i64 = 30 * 86_400;
/// How long a name given up stays reserved for its account (2026-12-24), so
/// nobody else takes it over while the others still know the player by it.
pub const NAME_RESERVED: i64 = 90 * 86_400;

/// Whether `name` may become the name of `account` (`None`: a new account):
/// nobody else has it, and it is not reserved for another account. A name a
/// moderator took away is not given back to the same account.
pub fn name_free(db: &rusqlite::Connection, name: &str, account: Option<i64>) -> Result<(), ApiError> {
    let lc = name.to_ascii_lowercase();
    let me = account.unwrap_or(0);
    let taken: Option<i64> = db.query_row("SELECT id FROM accounts WHERE username_lc = ?1 AND id != ?2", params![lc, me], |r| r.get(0)).optional()?;
    let reserved: Option<i64> = db
        .query_row("SELECT account FROM former_names WHERE username_lc = ?1 AND account != ?2 AND reserved_until > ?3", params![lc, me, now()], |r| r.get(0))
        .optional()?;
    if taken.is_some() || reserved.is_some() {
        return Err(ApiError::conflict("that username is taken"));
    }
    let forced: Option<i64> =
        db.query_row("SELECT account FROM former_names WHERE username_lc = ?1 AND account = ?2 AND forced = 1", params![lc, me], |r| r.get(0)).optional()?;
    if forced.is_some() {
        return Err(ApiError::conflict("a moderator changed that name; please choose another"));
    }
    Ok(())
}

/// When `account` may change its own name next (Unix time; now or earlier:
/// now). After a moderator changed it, the player chooses one at once.
pub fn next_rename(db: &rusqlite::Connection, account: i64) -> rusqlite::Result<i64> {
    let last: Option<(i64, bool)> = db
        .query_row("SELECT changed, forced FROM former_names WHERE account = ?1 ORDER BY changed DESC, rowid DESC LIMIT 1", [account], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    Ok(match last {
        Some((t, false)) => t + RENAME_EVERY,
        _ => 0,
    })
}

/// Give `account` the name `new`; its old name `old` goes to its former names.
fn set_name(db: &rusqlite::Connection, account: i64, old: &str, new: &str, forced: bool) -> Result<(), ApiError> {
    let t = now();
    // Another spelling of the same name is no new name: nothing to reserve or count.
    if !old.eq_ignore_ascii_case(new) {
        db.execute(
            "INSERT INTO former_names (account, username, username_lc, changed, reserved_until, forced) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![account, old, old.to_ascii_lowercase(), t, t + NAME_RESERVED, forced],
        )?;
    }
    db.execute("UPDATE accounts SET username = ?1, username_lc = ?2 WHERE id = ?3", params![new, new.to_ascii_lowercase(), account])
        .map_err(|_| ApiError::conflict("that username is taken"))?;
    Ok(())
}

pub async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<Account> {
    if let Some(acc) = &auth.account {
        // A retry of a claim whose answer got lost: this key owns the name already.
        if acc.username.eq_ignore_ascii_case(&req.username) {
            return Ok(Json(acc.clone()));
        }
        return Err(ApiError::conflict("this device already has an account"));
    }
    check_username(&state, &req.username)?;
    let ip = client_ip(&state, &headers, peer);
    // Only accounts actually created count: a taken name or a failed attempt
    // must not use up the address's registrations for the day.
    let limit_key = format!("register:{ip}");
    state.limiter.peek(&limit_key, state.cfg.limits.registrations_per_ip_per_day, Duration::from_secs(86_400))?;
    let db = state.db();
    let t = now();
    name_free(&db, &req.username, None)?;
    db.execute("INSERT INTO accounts (username, username_lc, created) VALUES (?1, ?2, ?3)", params![req.username, req.username.to_ascii_lowercase(), t])?;
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO keys (key, account, added) VALUES (?1, ?2, ?3)", params![auth.key, id, t])?;
    state.limiter.record(&limit_key);
    log::info!("account {id} registered");
    Ok(Json(Account { id, username: req.username, created: t }))
}

pub async fn me(State(state): State<AppState>, auth: Auth) -> ApiResult<serde_json::Value> {
    let next = match &auth.account {
        Some(a) => Some(next_rename(&state.db(), a.id)?.max(now())),
        None => None,
    };
    Ok(Json(serde_json::json!({ "key": auth.key, "account": auth.account, "roles": auth.roles, "next_rename": next })))
}

pub async fn profile(State(state): State<AppState>, Path(username): Path<String>) -> ApiResult<Profile> {
    let db = state.db();
    let acc: Option<(i64, String, i64)> = db
        .query_row("SELECT id, username, created FROM accounts WHERE username_lc = ?1", [username.to_ascii_lowercase()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let (id, username, created) = acc.ok_or_else(|| ApiError::not_found("no such player"))?;
    let mut st = db.prepare("SELECT game, queue, season, mu, sigma, games, wins FROM ratings WHERE account = ?1 ORDER BY season DESC")?;
    let ratings = st
        .query_map([id], |r| {
            let (mu, sigma): (f64, f64) = (r.get(3)?, r.get(4)?);
            let games: u32 = r.get(5)?;
            Ok(ProfileRating {
                game: r.get(0)?,
                queue: r.get(1)?,
                season: r.get(2)?,
                rating: crate::ladder::display(mu, sigma),
                games,
                wins: r.get(6)?,
                placing: games < crate::ladder::PLACEMENT_GAMES,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let ratings = ratings.into_iter().filter(|r| crate::access::visible(&state, &r.game)).collect();
    Ok(Json(Profile { username, created, ratings }))
}

pub async fn link_code(State(state): State<AppState>, auth: Auth) -> ApiResult<LinkCodeResponse> {
    let acc = auth.account()?;
    state.limiter.check(&format!("linkcode:{}", acc.id), 10, Duration::from_secs(3600))?;
    let code = names::generate_code(LINK_CODE_LEN);
    state.link_codes.lock().unwrap().insert(code.clone(), (acc.id, Instant::now()));
    Ok(Json(LinkCodeResponse { code, expires_in: 600 }))
}

pub async fn link(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<LinkRequest>,
) -> ApiResult<Account> {
    let ip = client_ip(&state, &headers, peer);
    state.limiter.check(&format!("guess:{ip}"), state.cfg.limits.code_guesses_per_ip_per_minute, Duration::from_secs(60))?;
    if auth.account.is_some() {
        return Err(ApiError::conflict("this device already has an account"));
    }
    let code = names::normalize_code(&req.code);
    let (account, at) = state.link_codes.lock().unwrap().remove(&code).ok_or_else(|| ApiError::not_found("unknown or expired code"))?;
    if at.elapsed() > Duration::from_secs(600) {
        return Err(ApiError::not_found("unknown or expired code"));
    }
    let db = state.db();
    let exists: Option<i64> = db.query_row("SELECT id FROM accounts WHERE id = ?1", [account], |r| r.get(0)).optional()?;
    if exists.is_none() {
        return Err(ApiError::not_found("the player of that code no longer exists"));
    }
    let n: i64 = db.query_row("SELECT COUNT(*) FROM keys WHERE account = ?1", [account], |r| r.get(0))?;
    if n >= 10 {
        return Err(ApiError::conflict("an account can have at most 10 devices"));
    }
    db.execute("INSERT INTO keys (key, account, added) VALUES (?1, ?2, ?3)", params![auth.key, account, now()])?;
    let acc = crate::auth::account_for_key(&db, &auth.key)?.ok_or_else(|| ApiError::internal("link lost"))?;
    Ok(Json(acc))
}

pub async fn keys(State(state): State<AppState>, auth: Auth) -> ApiResult<Vec<DeviceKey>> {
    let acc = auth.account()?;
    let db = state.db();
    let mut st = db.prepare("SELECT key, added FROM keys WHERE account = ?1 ORDER BY added")?;
    let v = st.query_map([acc.id], |r| Ok(DeviceKey { key: r.get(0)?, added: r.get(1)? }))?.collect::<Result<Vec<_>, _>>()?;
    Ok(Json(v))
}

pub async fn remove_key(State(state): State<AppState>, auth: Auth, Path(key): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?;
    let db = state.db();
    if key == auth.key {
        // This device leaves an account other devices keep using; the last
        // device deletes the account instead.
        let n: i64 = db.query_row("SELECT COUNT(*) FROM keys WHERE account = ?1", [acc.id], |r| r.get(0))?;
        if n <= 1 {
            return Err(ApiError::bad("this is the account's only device: delete the account instead"));
        }
    }
    let n = db.execute("DELETE FROM keys WHERE key = ?1 AND account = ?2", params![key, acc.id])?;
    if n == 0 {
        return Err(ApiError::not_found("no such device on this account"));
    }
    drop(db);
    crate::transfers::purge_key(&state, acc.id, &key);
    Ok(Json(serde_json::json!({ "removed": key })))
}

/// Delete the account, its devices, ratings, scores, sync data (settings,
/// progress, savegames), friends, requests, blocks, achievements and the replays
/// it uploaded. In other people's replays its seats become "deleted player".
/// Mods it published stay (other mods may depend on them) but lose their owner.
pub async fn delete(State(state): State<AppState>, auth: Auth) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    // Its link codes die with it.
    state.link_codes.lock().unwrap().retain(|_, (a, _)| *a != acc.id);
    state.rooms.lock().unwrap().remove_account(&state, acc.id);
    crate::friends::purge_account(&state, acc.id);
    crate::party::purge_account(&state, acc.id);
    crate::transfers::purge_account(&state, acc.id);
    crate::replays::purge_account(&state, acc.id)?;
    crate::sync::purge_account(&state, acc.id)?;
    state.db().execute("DELETE FROM feedback WHERE account = ?1", [acc.id])?;
    state.db().execute("DELETE FROM accounts WHERE id = ?1", [acc.id])?;
    log::info!("account {} deleted on request", acc.id);
    Ok(Json(serde_json::json!({ "deleted": acc.username })))
}

/// A further player on a room member's device (design §5).
#[derive(Clone, Debug, PartialEq)]
pub struct LocalMember {
    pub account: i64,
    pub username: String,
    /// When the account was created.
    pub since: i64,
}

/// Check the `local_players` a device sends with a room create or join:
/// each must be signed by a key of the account it names, for this server,
/// this device and recently. The joining account itself and repeats are
/// dropped.
pub fn verify_local_players(state: &AppState, joiner: i64, device_key: &str, list: &[LocalPlayer]) -> Result<Vec<LocalMember>, ApiError> {
    use ed25519_dalek::{Signature, Verifier};
    if list.len() > 16 {
        return Err(ApiError::bad("at most 16 local players per device"));
    }
    let t = now();
    let mut out: Vec<LocalMember> = Vec::new();
    for lp in list {
        // Signed at most a day ago, and not from the future (a few minutes of
        // clock skew aside).
        if t - lp.issued > LOCAL_PLAYER_TTL || lp.issued - t > 300 {
            return Err(ApiError::bad("a local player's signature has expired; sign again"));
        }
        let vk = warpzone_protocol::ticket::parse_key(&lp.key).ok_or_else(|| ApiError::bad("local player key must be a hex Ed25519 public key"))?;
        let sig: [u8; 64] =
            hex::decode(&lp.signature).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| ApiError::bad("local player signature must be 64 hex bytes"))?;
        vk.verify(&local_player_message(&state.server_key_hex, device_key, lp.issued), &Signature::from_bytes(&sig))
            .map_err(|_| ApiError::forbidden("a local player's signature does not verify"))?;
        let acc = crate::auth::account_for_key(&state.db(), &lp.key)?
            .filter(|a| a.id == lp.account_id)
            .ok_or_else(|| ApiError::forbidden("a local player's key does not belong to that account"))?;
        if acc.id != joiner && !out.iter().any(|m| m.account == acc.id) {
            out.push(LocalMember { account: acc.id, username: acc.username, since: acc.created });
        }
    }
    Ok(out)
}

#[derive(serde::Deserialize)]
pub struct Rename {
    pub username: String,
}

/// The player: another name for their own account. Ratings, scores, friends,
/// achievements and synced data belong to the account, not the name, so they
/// stay. Once every [`RENAME_EVERY`] (2026-12-24), so a name cannot be used to
/// dodge or to impersonate; the old name stays reserved for the account for
/// [`NAME_RESERVED`] and in its history for moderators. Another spelling of
/// the same name ("kim" → "Kim") is free.
pub async fn rename(State(state): State<AppState>, auth: Auth, Json(req): Json<Rename>) -> ApiResult<Account> {
    let acc = auth.account()?.clone();
    check_username(&state, &req.username)?;
    if req.username == acc.username {
        return Ok(Json(acc));
    }
    let db = state.db();
    if !req.username.eq_ignore_ascii_case(&acc.username) {
        let next = next_rename(&db, acc.id)?;
        if next > now() {
            let day = crate::web::unix_date(next);
            return Err(ApiError::new(
                axum::http::StatusCode::CONFLICT,
                "rename_wait",
                format!("a name can be changed once every 30 days; next from {day}"),
            ));
        }
    }
    name_free(&db, &req.username, Some(acc.id))?;
    set_name(&db, acc.id, &acc.username, &req.username, false)?;
    log::info!("account {} renamed itself", acc.id);
    Ok(Json(Account { username: req.username, ..acc }))
}

/// Moderator: force a rename (offensive or impersonating names).
pub async fn force_rename(State(state): State<AppState>, auth: Auth, Path(old): Path<String>, Json(req): Json<Rename>) -> ApiResult<serde_json::Value> {
    if !auth.is_moderator() {
        return Err(ApiError::forbidden("moderators only"));
    }
    check_username(&state, &req.username)?;
    let db = state.db();
    let (id, current): (i64, String) = db
        .query_row("SELECT id, username FROM accounts WHERE username_lc = ?1", [old.to_ascii_lowercase()], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| ApiError::not_found("no such player"))?;
    name_free(&db, &req.username, Some(id))?;
    set_name(&db, id, &current, &req.username, true)?;
    Ok(Json(serde_json::json!({ "renamed": old, "to": req.username })))
}

/// Moderator: an account's name now and the names it had, newest first. Found
/// by its name or by one it had (the newest account that had it).
pub async fn former_names(State(state): State<AppState>, auth: Auth, Path(name): Path<String>) -> ApiResult<NameHistory> {
    if !auth.is_moderator() {
        return Err(ApiError::forbidden("moderators only"));
    }
    let db = state.db();
    let lc = name.to_ascii_lowercase();
    let id: i64 = match db.query_row("SELECT id FROM accounts WHERE username_lc = ?1", [&lc], |r| r.get(0)).optional()? {
        Some(id) => id,
        None => db
            .query_row("SELECT account FROM former_names WHERE username_lc = ?1 ORDER BY changed DESC LIMIT 1", [&lc], |r| r.get(0))
            .optional()?
            .ok_or_else(|| ApiError::not_found("no such player"))?,
    };
    let (username, created): (String, i64) = db.query_row("SELECT username, created FROM accounts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut st = db.prepare("SELECT username, changed, reserved_until, forced FROM former_names WHERE account = ?1 ORDER BY changed DESC, rowid DESC")?;
    let former = st
        .query_map([id], |r| Ok(FormerName { username: r.get(0)?, changed: r.get(1)?, reserved_until: r.get(2)?, by_moderator: r.get(3)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(NameHistory { username, created, former }))
}
