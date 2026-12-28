//! Friends, friend requests, blocks and presence.
//!
//! A friendship is symmetric and stored once, `low < high`. Nothing here holds
//! text a player wrote, so there is nothing new to moderate.
//!
//! **Blocking is silent.** A blocked account's request answers exactly as any
//! other: the row is kept so it shows in their own outgoing list, it is just
//! never shown to, or announced to, the account that blocked them. Unblocking
//! deletes such rows, so they cannot surface later.
//!
//! **Presence is memory only.** A client's long poll or a room heartbeat says an
//! account is online, nothing is stored but the `appear_offline` choice, and only
//! friends ever see it. "Away" (0.3.101) is memory only too: it ends when the
//! player says so or when the account goes quiet. `friend_presence` is pushed
//! on changes; [`sweep`] notices accounts that went quiet.
//!
//! Usernames are local in this version: guests of other servers (`name@home`)
//! have no friends. Every response has a `server` field for later.

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, principal_account};
use axum::Json;
use axum::extract::{Path, State};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use warpzone_protocol::api::*;
use warpzone_protocol::names::{self, FRIEND_CODE_LEN};
use warpzone_protocol::now;

/// An account counts as online this long after its last sign of life. A long
/// poll lasts at most 30 s, so this rides out a slow reconnect.
const PRESENCE_TTL: Duration = Duration::from_secs(70);
/// What a room heartbeat says about the game lasts as long as the room would.
const ROOM_GAME_TTL: Duration = crate::rooms::HEARTBEAT_TIMEOUT;
const HOUR: Duration = Duration::from_secs(3600);
/// Blocks and unanswered requests of one account.
const MAX_BLOCKS: i64 = 1000;
const MAX_PENDING: i64 = 200;

fn is_guest(acc: &Account) -> bool {
    acc.username.contains('@')
}

/// The account of the caller, if it can have friends.
fn local(auth: &Auth) -> Result<&Account, ApiError> {
    let acc = auth.account()?;
    if is_guest(acc) {
        return Err(ApiError::forbidden("friends stay on your home server"));
    }
    Ok(acc)
}

fn by_name(db: &Connection, username: &str) -> Result<i64, ApiError> {
    let id: Option<(i64, String)> =
        db.query_row("SELECT id, username FROM accounts WHERE username_lc = ?1", [username.to_ascii_lowercase()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    // Guests look like everybody else here, but cannot be friends.
    id.filter(|(_, name)| !name.contains('@')).map(|(id, _)| id).ok_or_else(|| ApiError::not_found("no such player"))
}

fn pair(a: i64, b: i64) -> (i64, i64) {
    (a.min(b), a.max(b))
}

fn are_friends(db: &Connection, a: i64, b: i64) -> rusqlite::Result<bool> {
    let (low, high) = pair(a, b);
    Ok(db.query_row("SELECT 1 FROM friends WHERE low = ?1 AND high = ?2", [low, high], |_| Ok(())).optional()?.is_some())
}

pub fn has_blocked(db: &Connection, account: i64, other: i64) -> rusqlite::Result<bool> {
    Ok(db.query_row("SELECT 1 FROM blocks WHERE account = ?1 AND blocked = ?2", [account, other], |_| Ok(())).optional()?.is_some())
}

fn friend_count(db: &Connection, account: i64) -> rusqlite::Result<i64> {
    db.query_row("SELECT COUNT(*) FROM friends WHERE low = ?1 OR high = ?1", [account], |r| r.get(0))
}

fn friend_ids(db: &Connection, account: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = db.prepare("SELECT CASE WHEN low = ?1 THEN high ELSE low END FROM friends WHERE low = ?1 OR high = ?1")?;
    st.query_map([account], |r| r.get(0))?.collect()
}

/// The accounts that are friends of `account`, for room listings.
/// A friend of `account` by name: (id, username as written on the server).
pub fn friend_by_name(state: &AppState, account: i64, username: &str) -> Result<(i64, String), ApiError> {
    let db = state.db();
    let id = by_name(&db, username)?;
    if !are_friends(&db, account, id)? || has_blocked(&db, id, account)? {
        return Err(ApiError::forbidden("only friends can be asked into a party"));
    }
    let name: String = db.query_row("SELECT username FROM accounts WHERE id = ?1", [id], |r| r.get(0))?;
    Ok((id, name))
}

/// Any local account by name.
pub fn account_by_name(state: &AppState, username: &str) -> Result<i64, ApiError> {
    by_name(&state.db(), username)
}

pub fn friends_of(state: &AppState, account: i64) -> Result<HashSet<i64>, ApiError> {
    Ok(friend_ids(&state.db(), account)?.into_iter().collect())
}

/// How `host` stands towards `other`, for rooms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relation {
    pub friend: bool,
    /// `host` blocked `other`.
    pub blocked: bool,
}

/// Takes the database lock: call it outside the room lock, which never wraps it.
pub fn relation(state: &AppState, host: i64, other: i64) -> Result<Relation, ApiError> {
    if host == other {
        return Ok(Relation::default());
    }
    let db = state.db();
    Ok(Relation { friend: are_friends(&db, host, other)?, blocked: has_blocked(&db, host, other)? })
}

fn username(db: &Connection, account: i64) -> rusqlite::Result<String> {
    db.query_row("SELECT username FROM accounts WHERE id = ?1", [account], |r| r.get(0))
}

/// Make two accounts friends and clear the requests between them.
fn befriend(state: &AppState, db: &Connection, a: i64, b: i64) -> Result<(), ApiError> {
    let max = state.cfg.limits.max_friends as i64;
    if friend_count(db, a)? >= max || friend_count(db, b)? >= max {
        return Err(ApiError::conflict("that friend list is full"));
    }
    let (low, high) = pair(a, b);
    db.execute("INSERT OR IGNORE INTO friends (low, high, created) VALUES (?1, ?2, ?3)", params![low, high, now()])?;
    forget_requests(db, a, b)?;
    Ok(())
}

fn forget_requests(db: &Connection, a: i64, b: i64) -> rusqlite::Result<usize> {
    db.execute("DELETE FROM friend_requests WHERE (sender = ?1 AND recipient = ?2) OR (sender = ?2 AND recipient = ?1)", [a, b])
}

// ---------------------------------------------------------------- friends

/// `GET /friends`
pub async fn list(State(state): State<AppState>, auth: Auth) -> ApiResult<FriendList> {
    let me = local(&auth)?.id;
    let db = state.db();
    let mut st = db.prepare(
        "SELECT a.id, a.username, f.created, a.created FROM friends f JOIN accounts a ON a.id = CASE WHEN f.low = ?1 THEN f.high ELSE f.low END
         WHERE f.low = ?1 OR f.high = ?1 ORDER BY a.username_lc",
    )?;
    let rows: Vec<(i64, String, i64, i64)> = st.query_map([me], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    drop(st);
    let friends = {
        let presence = state.presence.lock().unwrap();
        rows.into_iter()
            .map(|(id, username, since, account_created)| {
                let shown = presence.shown(id);
                FriendInfo {
                    username,
                    server: None,
                    since,
                    account_created,
                    online: shown.is_some(),
                    away: shown.as_ref().is_some_and(|o| o.away),
                    game: shown.and_then(|o| o.game),
                }
            })
            .collect()
    };
    let request =
        |r: &rusqlite::Row| Ok(FriendRequestInfo { id: r.get(0)?, username: r.get(1)?, server: None, created: r.get(2)?, account_created: r.get(3)? });
    // What a blocked account sent stays in its own outgoing list and out of here.
    let mut st = db.prepare(
        "SELECT r.id, a.username, r.created, a.created FROM friend_requests r JOIN accounts a ON a.id = r.sender
         WHERE r.recipient = ?1 AND NOT EXISTS (SELECT 1 FROM blocks b WHERE b.account = ?1 AND b.blocked = r.sender)
         ORDER BY r.created LIMIT 500",
    )?;
    let incoming = st.query_map([me], request)?.collect::<Result<_, _>>()?;
    drop(st);
    let mut st = db.prepare(
        "SELECT r.id, a.username, r.created, a.created FROM friend_requests r JOIN accounts a ON a.id = r.recipient WHERE r.sender = ?1 ORDER BY r.created",
    )?;
    let outgoing = st.query_map([me], request)?.collect::<Result<_, _>>()?;
    drop(st);
    let mut st = db.prepare("SELECT a.username, b.created FROM blocks b JOIN accounts a ON a.id = b.blocked WHERE b.account = ?1 ORDER BY a.username_lc")?;
    let blocks = st.query_map([me], |r| Ok(BlockedAccount { username: r.get(0)?, server: None, created: r.get(1)? }))?.collect::<Result<_, _>>()?;
    drop(st);
    let appear_offline: bool = db.query_row("SELECT appear_offline FROM accounts WHERE id = ?1", [me], |r| r.get(0))?;
    let away = state.presence.lock().unwrap().seen.get(&me).is_some_and(|e| e.away);
    Ok(Json(FriendList { friends, incoming, outgoing, blocks, appear_offline, away }))
}

/// `POST /friends/requests`
pub async fn request(State(state): State<AppState>, auth: Auth, Json(req): Json<SendFriendRequest>) -> ApiResult<FriendRequestSent> {
    let acc = local(&auth)?.clone();
    // Before the lookup, so that this also limits guessing friend codes.
    state.limiter.check(&format!("friendreq:{}", acc.id), state.cfg.limits.friend_requests_per_hour, HOUR)?;
    let db = state.db();
    let target = match (&req.username, &req.code) {
        (Some(u), None) => by_name(&db, u)?,
        (None, Some(c)) => {
            let code = names::normalize_code(c);
            let id: Option<i64> = if names::is_code(&code, FRIEND_CODE_LEN) {
                db.query_row("SELECT id FROM accounts WHERE friend_code = ?1", [code], |r| r.get(0)).optional()?
            } else {
                None
            };
            id.ok_or_else(|| ApiError::not_found("no player with that code"))?
        }
        _ => return Err(ApiError::bad("send a username or a code")),
    };
    if target == acc.id {
        return Err(ApiError::bad("you cannot befriend yourself"));
    }
    if has_blocked(&db, acc.id, target)? {
        return Err(ApiError::conflict("you blocked this player; unblock them first"));
    }
    if are_friends(&db, acc.id, target)? {
        return Ok(Json(FriendRequestSent { status: "friends".into(), id: None }));
    }
    let silent = has_blocked(&db, target, acc.id)?;
    let theirs: Option<i64> = db.query_row("SELECT id FROM friend_requests WHERE sender = ?1 AND recipient = ?2", [target, acc.id], |r| r.get(0)).optional()?;
    if theirs.is_some() && !silent {
        // They asked first: that is a yes from both sides.
        befriend(&state, &db, acc.id, target)?;
        state.events.push(&principal_account(target), ServerEvent::FriendAccepted { username: acc.username.clone(), server: None });
        return Ok(Json(FriendRequestSent { status: "friends".into(), id: None }));
    }
    let mine: Option<i64> = db.query_row("SELECT id FROM friend_requests WHERE sender = ?1 AND recipient = ?2", [acc.id, target], |r| r.get(0)).optional()?;
    if let Some(id) = mine {
        return Ok(Json(FriendRequestSent { status: "sent".into(), id: Some(id) }));
    }
    let pending: i64 = db.query_row("SELECT COUNT(*) FROM friend_requests WHERE sender = ?1", [acc.id], |r| r.get(0))?;
    if pending >= MAX_PENDING {
        return Err(ApiError::conflict("too many unanswered requests; withdraw some first"));
    }
    if friend_count(&db, acc.id)? >= state.cfg.limits.max_friends as i64 {
        return Err(ApiError::conflict("your friend list is full"));
    }
    db.execute("INSERT INTO friend_requests (sender, recipient, created) VALUES (?1, ?2, ?3)", params![acc.id, target, now()])?;
    let id = db.last_insert_rowid();
    if !silent {
        state.events.push(&principal_account(target), ServerEvent::FriendRequest { id, username: acc.username, server: None });
    }
    Ok(Json(FriendRequestSent { status: "sent".into(), id: Some(id) }))
}

/// `POST /friends/requests/{id}`: the recipient answers; the sender can withdraw
/// with `accept: false`.
pub async fn decide(State(state): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(req): Json<FriendDecision>) -> ApiResult<serde_json::Value> {
    let acc = local(&auth)?.clone();
    let db = state.db();
    let row: Option<(i64, i64)> =
        db.query_row("SELECT sender, recipient FROM friend_requests WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let not_found = || ApiError::not_found("no such request");
    let (sender, recipient) = row.ok_or_else(not_found)?;
    // A request from an account you blocked does not exist as far as you can see.
    if (acc.id != recipient && acc.id != sender) || (acc.id == recipient && has_blocked(&db, recipient, sender)?) {
        return Err(not_found());
    }
    if !req.accept {
        db.execute("DELETE FROM friend_requests WHERE id = ?1", [id])?;
        return Ok(Json(serde_json::json!({ "accepted": false })));
    }
    if acc.id != recipient {
        return Err(ApiError::forbidden("only the other player can accept"));
    }
    befriend(&state, &db, sender, recipient)?;
    state.events.push(&principal_account(sender), ServerEvent::FriendAccepted { username: acc.username, server: None });
    Ok(Json(serde_json::json!({ "accepted": true })))
}

/// `DELETE /friends/{username}`
pub async fn remove(State(state): State<AppState>, auth: Auth, Path(name): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = local(&auth)?;
    let db = state.db();
    let other = by_name(&db, &name)?;
    let (low, high) = pair(acc.id, other);
    if db.execute("DELETE FROM friends WHERE low = ?1 AND high = ?2", [low, high])? == 0 {
        return Err(ApiError::not_found("not your friend"));
    }
    Ok(Json(serde_json::json!({ "removed": name })))
}

// ---------------------------------------------------------------- blocks

/// `PUT /blocks/{username}`: also ends the friendship and every pending request.
pub async fn block(State(state): State<AppState>, auth: Auth, Path(name): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = local(&auth)?;
    let mut db = state.db();
    let other = by_name(&db, &name)?;
    if other == acc.id {
        return Err(ApiError::bad("you cannot block yourself"));
    }
    let blocks: i64 = db.query_row("SELECT COUNT(*) FROM blocks WHERE account = ?1", [acc.id], |r| r.get(0))?;
    if blocks >= MAX_BLOCKS && !has_blocked(&db, acc.id, other)? {
        return Err(ApiError::conflict("too many blocked players"));
    }
    let tx = db.transaction()?;
    tx.execute("INSERT OR IGNORE INTO blocks (account, blocked, created) VALUES (?1, ?2, ?3)", params![acc.id, other, now()])?;
    let (low, high) = pair(acc.id, other);
    tx.execute("DELETE FROM friends WHERE low = ?1 AND high = ?2", [low, high])?;
    forget_requests(&tx, acc.id, other)?;
    tx.commit()?;
    Ok(Json(serde_json::json!({ "blocked": name })))
}

/// `DELETE /blocks/{username}`
pub async fn unblock(State(state): State<AppState>, auth: Auth, Path(name): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = local(&auth)?;
    let mut db = state.db();
    let other = by_name(&db, &name)?;
    let tx = db.transaction()?;
    if tx.execute("DELETE FROM blocks WHERE account = ?1 AND blocked = ?2", [acc.id, other])? == 0 {
        return Err(ApiError::not_found("not blocked"));
    }
    // What they sent meanwhile must not appear out of nowhere.
    tx.execute("DELETE FROM friend_requests WHERE sender = ?1 AND recipient = ?2", [other, acc.id])?;
    tx.commit()?;
    Ok(Json(serde_json::json!({ "unblocked": name })))
}

// ---------------------------------------------------------------- friend codes

fn new_code(db: &Connection, account: i64) -> Result<String, ApiError> {
    for _ in 0..8 {
        let code = names::generate_code(FRIEND_CODE_LEN);
        let taken = db.query_row("SELECT 1 FROM accounts WHERE friend_code = ?1", [&code], |_| Ok(())).optional()?.is_some();
        if !taken {
            db.execute("UPDATE accounts SET friend_code = ?1 WHERE id = ?2", params![code, account])?;
            return Ok(code);
        }
    }
    Err(ApiError::internal("no free friend code"))
}

/// `GET /accounts/me/friend-code`
pub async fn friend_code(State(state): State<AppState>, auth: Auth) -> ApiResult<FriendCode> {
    let acc = local(&auth)?;
    let db = state.db();
    let code: Option<String> = db.query_row("SELECT friend_code FROM accounts WHERE id = ?1", [acc.id], |r| r.get(0))?;
    let code = match code {
        Some(c) => c,
        None => new_code(&db, acc.id)?,
    };
    Ok(Json(FriendCode { code }))
}

/// `POST /accounts/me/friend-code`: a new code; the old one stops working.
pub async fn rotate_code(State(state): State<AppState>, auth: Auth) -> ApiResult<FriendCode> {
    let acc = local(&auth)?;
    state.limiter.check(&format!("friendcode:{}", acc.id), 10, HOUR)?;
    let code = new_code(&state.db(), acc.id)?;
    Ok(Json(FriendCode { code }))
}

// ---------------------------------------------------------------- presence

/// What friends can see of an online account.
#[derive(Clone, Debug, PartialEq)]
struct Online {
    game: Option<String>,
    away: bool,
}

/// What friends can see of an account: `None` offline.
type Shown = Option<Online>;

struct Seen {
    at: Instant,
    /// From `PUT /presence`: stands until changed or the account goes quiet.
    game: Option<String>,
    /// From room heartbeats: stands while they keep coming.
    room_game: Option<(String, Instant)>,
    appear_offline: bool,
    /// Online but away: never stored, gone with this entry.
    away: bool,
    /// What friends were last told.
    told: Shown,
}

impl Seen {
    fn shown(&self) -> Shown {
        if self.appear_offline || self.at.elapsed() >= PRESENCE_TTL {
            return None;
        }
        let room = self.room_game.as_ref().filter(|(_, t)| t.elapsed() < ROOM_GAME_TTL).map(|(g, _)| g.clone());
        Some(Online { game: self.game.clone().or(room), away: self.away })
    }
}

/// Who is online, in memory only.
#[derive(Default)]
pub struct Presence {
    seen: HashMap<i64, Seen>,
}

impl Presence {
    fn shown(&self, account: i64) -> Shown {
        self.seen.get(&account).and_then(Seen::shown)
    }
}

/// Tell `account`'s friends what they should see now.
fn tell_friends(state: &AppState, account: i64, shown: Shown) {
    let found = {
        let db = state.db();
        username(&db, account).and_then(|name| Ok((name, friend_ids(&db, account)?)))
    };
    let (username, friends) = match found {
        Ok(v) => v,
        Err(e) => return log::warn!("presence of {account}: {e}"),
    };
    for f in friends {
        let event = ServerEvent::FriendPresence {
            username: username.clone(),
            server: None,
            online: shown.is_some(),
            game: shown.as_ref().and_then(|o| o.game.clone()),
            away: shown.as_ref().is_some_and(|o| o.away),
        };
        state.events.push(&principal_account(f), event);
    }
}

/// A sign of life from `account`; `update` applies whatever else it said.
fn seen(state: &AppState, account: i64, update: impl FnOnce(&mut Seen)) {
    let known = state.presence.lock().unwrap().seen.contains_key(&account);
    // Read before taking the presence lock, which never wraps the database's.
    let hidden = !known && state.db().query_row("SELECT appear_offline FROM accounts WHERE id = ?1", [account], |r| r.get(0)).unwrap_or(false);
    let change = {
        let mut p = state.presence.lock().unwrap();
        let e =
            p.seen.entry(account).or_insert_with(|| Seen { at: Instant::now(), game: None, room_game: None, appear_offline: hidden, away: false, told: None });
        e.at = Instant::now();
        update(e);
        let shown = e.shown();
        (shown != e.told).then(|| {
            e.told = shown.clone();
            shown
        })
    };
    if let Some(shown) = change {
        tell_friends(state, account, shown);
    }
}

/// A client's long poll: the account is online.
pub fn touch(state: &AppState, account: i64) {
    seen(state, account, |_| {});
}

/// A room heartbeat: its players are online and in `game`.
pub fn touch_room(state: &AppState, game: &str, accounts: &[i64]) {
    for a in accounts {
        seen(state, *a, |e| e.room_game = Some((game.to_string(), Instant::now())));
    }
}

/// `PUT /presence`
pub async fn put_presence(State(state): State<AppState>, auth: Auth, Json(req): Json<PresenceUpdate>) -> ApiResult<serde_json::Value> {
    let acc = local(&auth)?;
    if let Some(g) = &req.game {
        state.game(g)?;
    }
    if let Some(hide) = req.appear_offline {
        state.db().execute("UPDATE accounts SET appear_offline = ?1 WHERE id = ?2", params![hide, acc.id])?;
    }
    seen(&state, acc.id, |e| {
        e.game = req.game.clone();
        if let Some(hide) = req.appear_offline {
            e.appear_offline = hide;
        }
        if let Some(away) = req.away {
            e.away = away;
        }
    });
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Accounts that went quiet and room games that ended: every 10 s.
pub fn sweep(state: &AppState) {
    let mut changed = Vec::new();
    state.presence.lock().unwrap().seen.retain(|account, e| {
        let shown = e.shown();
        if shown != e.told {
            e.told = shown.clone();
            changed.push((*account, shown));
        }
        e.at.elapsed() < PRESENCE_TTL
    });
    for (account, shown) in changed {
        tell_friends(state, account, shown);
    }
}

/// Account deletion: call it while the account still exists, so friends hear it
/// went offline. The rows go with the account (foreign keys).
pub fn purge_account(state: &AppState, account: i64) {
    let was = state.presence.lock().unwrap().seen.remove(&account);
    if was.is_some_and(|e| e.told.is_some()) {
        tell_friends(state, account, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(at: Instant) -> Seen {
        Seen { at, game: None, room_game: None, appear_offline: false, away: false, told: None }
    }

    #[test]
    fn what_friends_see() {
        let on = |game: Option<&str>, away| Some(Online { game: game.map(String::from), away });
        let mut e = seen(Instant::now());
        assert_eq!(e.shown(), on(None, false));
        e.room_game = Some(("demo".into(), Instant::now()));
        assert_eq!(e.shown(), on(Some("demo"), false));
        e.game = Some("other".into());
        assert_eq!(e.shown(), on(Some("other"), false), "what the client says wins");
        e.game = None;
        e.room_game = Some(("demo".into(), Instant::now() - ROOM_GAME_TTL));
        assert_eq!(e.shown(), on(None, false), "the room's heartbeats stopped");
        e.game = Some("other".into());
        e.away = true;
        assert_eq!(e.shown(), on(Some("other"), true), "away is still online");
        e.appear_offline = true;
        assert_eq!(e.shown(), None, "appear offline hides the game and away too");
        let quiet = seen(Instant::now() - PRESENCE_TTL);
        assert_eq!(quiet.shown(), None);
    }

    #[test]
    fn pairs_are_ordered() {
        assert_eq!(pair(7, 3), (3, 7));
        assert_eq!(pair(3, 7), (3, 7));
    }
}
