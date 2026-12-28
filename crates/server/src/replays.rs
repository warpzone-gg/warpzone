//! Match replays: `.wzreplay` files players upload (`warpzone_protocol::replay`).
//!
//! The file's chunks are opaque here. What the server takes from a file is its
//! header, and it believes little of it:
//!
//! * **Names live in the database, not in the file.** Participants are stripped
//!   from the stored header and kept in `replay_players`, so deleting an account
//!   only touches that table. Names shown always come from the account: a name in
//!   an upload is never read, because it would be free text shown to other players.
//! * **`ranked` is checked.** Ranked replays are public, so the flag has to name a
//!   finished match the uploader played in; otherwise anybody could publish
//!   anything. Everything else is seen by its players and whoever has a link.
//!
//! * **Map, mode and metadata are the game's** (0.3.94): short one-line names
//!   and the room's metadata, which the room list already shows to everybody.
//!   The winner is the uploader's word, except of a rated ladder match, whose
//!   result names it.
//!
//! Replay ids are 32 hex characters, so `/replays/{id}` can tell them from the
//! leaderboard files at `/replays/{sha256}` (64 hex characters, `crate::boards`).

use crate::auth::{Auth, MaybeAuth};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::body::Body;
use axum::extract::{FromRequestParts, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::io::{BufWriter, Write};
use std::path::{Path as FsPath, PathBuf};
use std::time::Duration;
use warpzone_protocol::api::*;
use warpzone_protocol::now;
use warpzone_protocol::replay::{self, ReplayError, ReplayHeader};

const DAY: Duration = Duration::from_secs(86_400);

fn dir(state: &AppState) -> PathBuf {
    state.cfg.data_dir.join("match-replays")
}

fn file_path(state: &AppState, id: &str) -> PathBuf {
    dir(state).join(format!("{id}.wzreplay"))
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_leaderboard_hash(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

const COLUMNS: &str = "r.id, r.game, r.version, a.username, r.ranked, r.visibility, r.share_token, r.sha256, r.size, r.created, r.duration_ticks, r.parent, r.parent_tick, r.match_id, r.owner,
    r.tick_rate, r.map, r.mode, r.metadata, r.winner, CASE WHEN r.ranked = 1 THEN m.queue END, CASE WHEN r.ranked = 1 THEN m.season END, r.ranked = 1 AND m.state = 'rated'";

/// What [`COLUMNS`] reads from.
const FROM: &str = "replays r JOIN accounts a ON a.id = r.owner LEFT JOIN matches m ON m.id = r.match_id";

/// A replay's row: the info without its players, the owner's account id, and
/// whether it records a rated ladder match (its winner comes from the result).
fn row(r: &rusqlite::Row) -> rusqlite::Result<(ReplayInfo, i64, bool)> {
    let ticks = r.get::<_, i64>(10)? as u64;
    let tick_rate: i64 = r.get(15)?;
    Ok((
        ReplayInfo {
            id: r.get(0)?,
            game: r.get(1)?,
            version: r.get(2)?,
            owner: r.get(3)?,
            ranked: r.get(4)?,
            visibility: r.get(5)?,
            share_token: r.get(6)?,
            sha256: r.get(7)?,
            size: r.get::<_, i64>(8)? as u64,
            created: r.get(9)?,
            duration_ticks: r.get::<_, i64>(10)? as u64,
            parent: r.get(11)?,
            parent_tick: r.get::<_, Option<i64>>(12)?.map(|t| t as u64),
            match_id: r.get(13)?,
            players: Vec::new(),
            winner: r.get::<_, Option<String>>(19)?.and_then(|w| serde_json::from_str(&w).ok()).unwrap_or_default(),
            map: r.get(16)?,
            mode: r.get(17)?,
            queue: r.get(20)?,
            season: r.get(21)?,
            duration_s: (tick_rate > 0).then(|| ticks / tick_rate as u64),
            metadata: r.get::<_, Option<String>>(18)?.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default(),
        },
        r.get(14)?,
        r.get(22)?,
    ))
}

/// The players, and of a rated match the winner from its result: the seats of
/// the accounts placed first.
fn complete(db: &Connection, info: &mut ReplayInfo, rated: bool) -> rusqlite::Result<()> {
    info.players = players(db, &info.id)?;
    if rated && let Some(m) = &info.match_id {
        let report: Option<String> = db.query_row("SELECT report FROM match_reports WHERE match = ?1 LIMIT 1", [m], |r| r.get(0)).optional()?;
        if let Some(first) = report.and_then(|r| serde_json::from_str::<MatchReport>(&r).ok()).and_then(|r| r.placements.into_iter().next()) {
            let mut seats: Vec<u32> = info.players.iter().filter(|p| p.account.is_some_and(|a| first.contains(&a))).map(|p| p.seat).collect();
            seats.dedup();
            info.winner = seats;
        }
    }
    Ok(())
}

fn players(db: &Connection, id: &str) -> rusqlite::Result<Vec<ReplayPlayer>> {
    let mut st = db.prepare(
        "SELECT p.seat, a.id, COALESCE(a.username, p.name, ?2) FROM replay_players p LEFT JOIN accounts a ON a.id = p.account
         WHERE p.replay = ?1 ORDER BY p.seat, p.rowid",
    )?;
    st.query_map(params![id, REPLAY_DELETED_PLAYER], |r| Ok(ReplayPlayer { seat: r.get(0)?, account: r.get(1)?, name: r.get(2)? }))?.collect()
}

fn load(db: &Connection, id: &str) -> rusqlite::Result<Option<(ReplayInfo, i64)>> {
    let Some((mut info, owner, rated)) = db.query_row(&format!("SELECT {COLUMNS} FROM {FROM} WHERE r.id = ?1"), [id], row).optional()? else {
        return Ok(None);
    };
    complete(db, &mut info, rated)?;
    Ok(Some((info, owner)))
}

/// The uploader or somebody who played in it.
fn played(info: &ReplayInfo, owner: i64, account: Option<i64>) -> bool {
    account.is_some_and(|a| a == owner || info.players.iter().any(|p| p.account == Some(a)))
}

/// The replay if the caller may see it; anything else is "no such replay", so
/// nobody learns what exists. Only its players get to see the share token.
fn visible(db: &Connection, id: &str, auth: Option<&Auth>, token: Option<&str>) -> Result<ReplayInfo, ApiError> {
    let hidden = || ApiError::not_found("no such replay");
    if !valid_id(id) {
        return Err(hidden());
    }
    let (mut info, owner) = load(db, id)?.ok_or_else(hidden)?;
    let is_player = played(&info, owner, auth.and_then(|a| a.account.as_ref()).map(|a| a.id));
    let by_token = token.is_some() && token == info.share_token.as_deref();
    if !(info.ranked || is_player || by_token || auth.is_some_and(Auth::is_staff)) {
        return Err(hidden());
    }
    if !is_player {
        info.share_token = None;
    }
    Ok(info)
}

fn stored_bytes(db: &Connection, owner: Option<i64>) -> rusqlite::Result<u64> {
    db.query_row("SELECT IFNULL(SUM(size), 0) FROM replays WHERE ?1 IS NULL OR owner = ?1", [owner], |r| r.get::<_, i64>(0)).map(|n| n as u64)
}

fn over_quota(state: &AppState, db: &Connection, account: i64, size: u64) -> Result<(), ApiError> {
    let limits = &state.cfg.limits;
    if stored_bytes(db, Some(account))? + size > limits.replay_quota_mb * 1024 * 1024 {
        return Err(ApiError::too_large(format!("over your replay quota of {} MB; delete some first", limits.replay_quota_mb)));
    }
    if stored_bytes(db, None)? + size > limits.replay_store_gb * 1024 * 1024 * 1024 {
        return Err(ApiError::new(StatusCode::INSUFFICIENT_STORAGE, "store_full", "the replay store is full; try again later"));
    }
    Ok(())
}

// ---------------------------------------------------------------- upload

struct Hashing<W> {
    inner: W,
    hash: Sha256,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Read and check the header of `from`, and write the file as it will be stored
/// to `to`. Returns the header as uploaded (with the participants), and the
/// stored file's hash and size.
fn strip(from: &FsPath, to: &FsPath) -> Result<(ReplayHeader, String, u64), ApiError> {
    let refused = |e: ReplayError| match e {
        ReplayError::Io(e) => ApiError::from(e),
        e => ApiError::bad(e.to_string()),
    };
    let mut input = std::fs::File::open(from)?;
    let header = replay::read_prefix(&mut input).map_err(refused)?;
    header.validate().map_err(|e| ApiError::bad(format!("replay header: {e}")))?;
    let mut input = std::fs::File::open(from)?;
    let mut out = Hashing { inner: BufWriter::new(std::fs::File::create(to)?), hash: Sha256::new() };
    let (_, size) = replay::rewrite_header(&mut input, &mut out, |h| h.participants.clear()).map_err(refused)?;
    out.flush()?;
    Ok((header, hex::encode(out.hash.finalize()), size))
}

/// The ladder match a ranked replay records: its players, once the uploader is
/// one of them and the match is over. Published sooner, a replay would show a
/// game still being played.
fn ranked_match(db: &Connection, header: &ReplayHeader, owner: i64) -> Result<Option<Vec<i64>>, ApiError> {
    let Some(id) = header.match_id.as_deref().filter(|_| header.ranked) else {
        return if header.ranked || header.match_id.is_some() { Err(ApiError::bad("ranked and match_id go together")) } else { Ok(None) };
    };
    let found: Option<(String, String, String)> =
        db.query_row("SELECT game, state, teams FROM matches WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    let (_, state, teams) = found.filter(|(g, ..)| *g == header.game).ok_or_else(|| ApiError::bad("no such match for this game"))?;
    let accounts: Vec<i64> = serde_json::from_str::<Vec<Vec<i64>>>(&teams).map_err(ApiError::internal)?.into_iter().flatten().collect();
    if !accounts.contains(&owner) {
        return Err(ApiError::forbidden("only its players upload a match"));
    }
    if state == "open" {
        return Err(ApiError::conflict("upload the replay once the match has finished"));
    }
    Ok(Some(accounts))
}

/// Who sits where, as it will be stored: `(seat, account, name)`. Names of
/// accounts come from the account when shown, so only bots and players without
/// an account have one here, and never one from the upload. Outside ranked
/// matches nobody can check who played, so a claimed account is taken at its
/// word, unless that account blocked the uploader.
fn seats(db: &Connection, header: &ReplayHeader, owner: i64, ranked: Option<&[i64]>) -> Result<Vec<(u32, Option<i64>, Option<&'static str>)>, ApiError> {
    let mut out: Vec<(u32, Option<i64>, Option<&'static str>)> = Vec::new();
    for p in &header.participants {
        let bot = header.seats.iter().any(|s| s.seat == p.seat && s.bot);
        let account = match p.account.filter(|_| !bot) {
            Some(a) if ranked.is_some_and(|r| !r.contains(&a)) => return Err(ApiError::bad("a participant did not play in that match")),
            Some(a) if a == owner => Some(a),
            Some(a) => {
                let exists = db.query_row("SELECT 1 FROM accounts WHERE id = ?1", [a], |_| Ok(())).optional()?.is_some();
                (exists && !crate::friends::has_blocked(db, a, owner)?).then_some(a)
            }
            None => None,
        };
        let name = match (account, bot) {
            (Some(_), _) => None,
            (None, true) => Some(REPLAY_BOT),
            (None, false) => Some(REPLAY_GUEST),
        };
        if !out.iter().any(|(s, a, _)| *s == p.seat && account.is_some() && *a == account) {
            out.push((p.seat, account, name));
        }
    }
    if !out.iter().any(|(_, a, _)| *a == Some(owner)) {
        return Err(ApiError::bad("the uploader must be one of the replay's participants"));
    }
    Ok(out)
}

/// The winning seats an upload names (`?winner=0,2`): seats of the header.
fn winner_seats(header: &ReplayHeader, winner: Option<&str>) -> Result<Vec<u32>, ApiError> {
    let Some(w) = winner.filter(|w| !w.is_empty()) else { return Ok(Vec::new()) };
    let mut seats = Vec::new();
    for s in w.split(',') {
        let seat: u32 = s.trim().parse().map_err(|_| ApiError::bad("winner is a list of seats, like 0,2"))?;
        let known = header.seats.iter().any(|x| x.seat == seat) || header.participants.iter().any(|p| p.seat == seat);
        if !known {
            return Err(ApiError::bad(format!("winner: the header has no seat {seat}")));
        }
        if !seats.contains(&seat) {
            seats.push(seat);
        }
    }
    seats.sort_unstable();
    Ok(seats)
}

#[allow(clippy::too_many_arguments)]
fn insert(
    state: &AppState,
    acc: &Account,
    header: &ReplayHeader,
    sha256: &str,
    size: u64,
    duration: u64,
    winner: &[u32],
    stripped: &FsPath,
) -> Result<ReplayInfo, ApiError> {
    let mut db = state.db();
    // A retry of the same upload.
    let again: Option<String> = db.query_row("SELECT id FROM replays WHERE owner = ?1 AND sha256 = ?2", params![acc.id, sha256], |r| r.get(0)).optional()?;
    if let Some(id) = again {
        return load(&db, &id)?.map(|(info, _)| info).ok_or_else(|| ApiError::internal("replay lost"));
    }
    over_quota(state, &db, acc.id, size)?;
    let teams = ranked_match(&db, header, acc.id)?;
    let seats = seats(&db, header, acc.id, teams.as_deref())?;
    let parent_tick = header.parent.as_ref().map(|p| i64::try_from(p.tick).map_err(|_| ApiError::bad("parent tick out of range"))).transpose()?;
    let id = hex::encode(rand::random::<[u8; 16]>());
    let dest = file_path(state, &id);
    std::fs::rename(stripped, &dest)?;
    let stored = (|| -> Result<(), ApiError> {
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO replays (id, game, version, owner, ranked, visibility, sha256, size, created, duration_ticks, parent, parent_tick, match_id,
                                  tick_rate, map, mode, metadata, winner)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                id,
                header.game,
                header.game_version,
                acc.id,
                teams.is_some(),
                if teams.is_some() { "public" } else { "participants" },
                sha256,
                size as i64,
                now(),
                duration.min(i64::MAX as u64) as i64,
                header.parent.as_ref().map(|p| p.replay.as_str()),
                parent_tick,
                header.match_id,
                header.tick_rate,
                header.map,
                header.mode,
                (!header.metadata.is_empty()).then(|| serde_json::to_string(&header.metadata).unwrap_or_default()),
                (!winner.is_empty()).then(|| serde_json::to_string(winner).unwrap_or_default()),
            ],
        )?;
        for (seat, account, name) in &seats {
            tx.execute("INSERT INTO replay_players (replay, seat, account, name) VALUES (?1, ?2, ?3, ?4)", params![id, seat, account, name])?;
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(e) = stored {
        let _ = std::fs::remove_file(&dest);
        return Err(e);
    }
    log::info!("replays: account {} stored {id} for {} ({size} bytes)", acc.id, header.game);
    load(&db, &id)?.map(|(info, _)| info).ok_or_else(|| ApiError::internal("replay lost"))
}

#[derive(serde::Deserialize)]
pub struct UploadQuery {
    /// The header is written before the game ends, so the client says this here.
    #[serde(default)]
    duration_ticks: u64,
    /// The winning seats, comma-separated (0.3.94). A rated ladder match's
    /// replay shows the winner of its result instead.
    winner: Option<String>,
}

/// `POST /games/{game}/replays?duration_ticks=`: body = the file.
pub async fn upload(
    State(state): State<AppState>,
    auth: Auth,
    Path(game): Path<String>,
    Query(q): Query<UploadQuery>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<ReplayInfo> {
    let acc = auth.account()?.clone();
    if acc.username.contains('@') {
        return Err(ApiError::forbidden("replays stay on your home server"));
    }
    state.game(&game)?;
    let limits = &state.cfg.limits;
    let max = limits.max_match_replay_kb * 1024;
    let too_large = || ApiError::too_large(format!("replays are limited to {} KiB", limits.max_match_replay_kb));
    let limit_key = format!("replay:{}", acc.id);
    let declared: Option<u64> = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    // Everything that can fail without the body fails before it is read.
    let early = (|| -> Result<(), ApiError> {
        state.limiter.peek(&limit_key, limits.replays_per_account_per_day, DAY)?;
        if let Some(n) = declared {
            if n > max {
                return Err(too_large());
            }
            over_quota(&state, &state.db(), acc.id, n)?;
        }
        Ok(())
    })();
    if let Err(e) = early {
        crate::sync::drain(body, declared.unwrap_or(0).min(max + 1024 * 1024)).await;
        return Err(e);
    }
    let tmp_dir = dir(&state).join("tmp");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let name = hex::encode(rand::random::<[u8; 8]>());
    let (tmp, stripped) = (tmp_dir.join(&name), tmp_dir.join(format!("{name}.stripped")));
    let stored = async {
        crate::sync::receive(body, &tmp, max).await.map_err(|e| e.unwrap_or_else(too_large))?;
        let (from, to) = (tmp.clone(), stripped.clone());
        let (header, sha256, size) = tokio::task::spawn_blocking(move || strip(&from, &to)).await.map_err(ApiError::internal)??;
        if header.game != game {
            return Err(ApiError::bad("this replay is of another game"));
        }
        let winner = winner_seats(&header, q.winner.as_deref())?;
        insert(&state, &acc, &header, &sha256, size, q.duration_ticks, &winner, &stripped)
    }
    .await;
    let _ = tokio::fs::remove_file(&tmp).await;
    let _ = tokio::fs::remove_file(&stripped).await;
    let info = stored?;
    state.limiter.record(&limit_key);
    Ok(Json(info))
}

// ---------------------------------------------------------------- reading

#[derive(serde::Deserialize, Default)]
pub struct TokenQuery {
    token: Option<String>,
}

/// `GET /replays/{id}`. The leaderboard's `GET /replays/{sha256}` shares this
/// path and goes on working as it always did, with no login looked at: a stale
/// token must not fail it.
pub async fn get(State(state): State<AppState>, Path(id): Path<String>, request: Request) -> Result<Response, ApiError> {
    if is_leaderboard_hash(&id) {
        return crate::boards::replay(State(state), Path(id)).await;
    }
    let (mut parts, _) = request.into_parts();
    let MaybeAuth(auth) = MaybeAuth::from_request_parts(&mut parts, &state).await?;
    let q = Query::<TokenQuery>::try_from_uri(&parts.uri).map(|q| q.0).unwrap_or_default();
    let info = visible(&state.db(), &id, auth.as_ref(), q.token.as_deref())?;
    Ok(Json(info).into_response())
}

/// `GET /replays/{id}/file`
pub async fn file(
    State(state): State<AppState>,
    MaybeAuth(auth): MaybeAuth,
    Path(id): Path<String>,
    Query(q): Query<TokenQuery>,
) -> Result<Response, ApiError> {
    let info = visible(&state.db(), &id, auth.as_ref(), q.token.as_deref())?;
    let file = tokio::fs::File::open(file_path(&state, &info.id)).await.map_err(ApiError::internal)?;
    // Named with the game's own ending (`[replays] extension`), so a saved file
    // opens in the game; stored under `.wzreplay` whatever it is.
    let ext = state.game(&info.game).map_or(replay::EXTENSION.to_string(), |g| g.replay_extension().to_string());
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, info.size)
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.{ext}\"", info.id))
        .header("x-warpzone-sha256", &info.sha256)
        .body(Body::from_stream(tokio_util::io::ReaderStream::new(file)))
        .expect("valid response"))
}

#[derive(serde::Deserialize)]
pub struct ListQuery {
    /// Only replays older than this, for the next page.
    before: Option<i64>,
    limit: Option<u32>,
}

/// `GET /games/{game}/replays?before=&limit=`: the caller's, plus public ranked
/// ones; newest first.
pub async fn list(
    State(state): State<AppState>,
    MaybeAuth(auth): MaybeAuth,
    Path(game): Path<String>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Vec<ReplayInfo>> {
    state.game(&game)?;
    let me = auth.as_ref().and_then(|a| a.account.as_ref()).map(|a| a.id);
    let db = state.db();
    let mut st = db.prepare(&format!(
        "SELECT {COLUMNS} FROM {FROM}
         WHERE r.game = ?1 AND r.created < ?2
           AND (r.ranked = 1 OR r.owner = ?3 OR EXISTS (SELECT 1 FROM replay_players p WHERE p.replay = r.id AND p.account = ?3))
         ORDER BY r.created DESC, r.id LIMIT ?4"
    ))?;
    let rows = st.query_map(params![game, q.before.unwrap_or(i64::MAX), me, q.limit.unwrap_or(100).clamp(1, 200)], row)?.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (mut info, owner, rated) in rows {
        complete(&db, &mut info, rated)?;
        if !played(&info, owner, me) {
            info.share_token = None;
        }
        out.push(info);
    }
    Ok(Json(out))
}

// ---------------------------------------------------------------- changing

/// `POST /replays/{id}/share`: any player of the match, who may also revoke it.
pub async fn share(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(req): Json<ReplayShareRequest>) -> ApiResult<ReplayShare> {
    let acc = auth.account()?;
    let hidden = || ApiError::not_found("no such replay");
    if !valid_id(&id) {
        return Err(hidden());
    }
    let db = state.db();
    let (info, owner) = load(&db, &id)?.ok_or_else(hidden)?;
    if !played(&info, owner, Some(acc.id)) {
        return Err(hidden());
    }
    let token = match (req.revoke, info.share_token) {
        (true, _) => None,
        (false, Some(t)) => Some(t),
        (false, None) => Some(hex::encode(rand::random::<[u8; 16]>())),
    };
    db.execute("UPDATE replays SET share_token = ?1 WHERE id = ?2", params![token, id])?;
    Ok(Json(ReplayShare { token }))
}

/// `DELETE /replays/{id}`: the owner, or a moderator acting on a report.
pub async fn delete(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account.as_ref().map(|a| a.id);
    let hidden = || ApiError::not_found("no such replay");
    if !valid_id(&id) {
        return Err(hidden());
    }
    let db = state.db();
    let (info, owner) = load(&db, &id)?.ok_or_else(hidden)?;
    if !auth.is_moderator() && acc != Some(owner) {
        // Its other players may see it, and hear why they cannot delete it.
        return if played(&info, owner, acc) { Err(ApiError::forbidden("only the uploader deletes a replay")) } else { Err(hidden()) };
    }
    db.execute("DELETE FROM replays WHERE id = ?1", [&id])?;
    drop(db);
    let _ = std::fs::remove_file(file_path(&state, &id));
    Ok(Json(serde_json::json!({ "deleted": id })))
}

/// The game of a replay, for reports.
pub fn game_of(state: &AppState, id: &str) -> Result<Option<String>, ApiError> {
    if !valid_id(id) {
        return Ok(None);
    }
    Ok(state.db().query_row("SELECT game FROM replays WHERE id = ?1", [id], |r| r.get(0)).optional()?)
}

/// Account deletion: the account's own uploads go. Its seats in other people's
/// replays lose their account through the foreign key and show as "deleted
/// player"; nothing of it is in those files.
pub fn purge_account(state: &AppState, account: i64) -> Result<(), ApiError> {
    let ids: Vec<String> = {
        let db = state.db();
        let mut st = db.prepare("SELECT id FROM replays WHERE owner = ?1")?;
        let ids = st.query_map([account], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        drop(st);
        db.execute("DELETE FROM replays WHERE owner = ?1", [account])?;
        ids
    };
    for id in ids {
        let _ = std::fs::remove_file(file_path(state, &id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_ids_can_be_told_from_leaderboard_hashes() {
        let id = hex::encode([0xabu8; 16]);
        assert!(valid_id(&id) && !is_leaderboard_hash(&id));
        let hash = "ab".repeat(32);
        assert!(is_leaderboard_hash(&hash) && !valid_id(&hash));
        assert!(!valid_id(&"AB".repeat(16)), "ids are lower case");
        assert!(!valid_id("../../etc/passwd"));
    }

    fn header(participants: Vec<warpzone_protocol::replay::ReplayParticipant>) -> ReplayHeader {
        use warpzone_protocol::replay::ReplaySeat;
        let seats = (0..3).map(|seat| ReplaySeat { seat, team: None, bot: seat == 2 }).collect();
        ReplayHeader { game: "demo".into(), game_version: "1".into(), build: "b".into(), tick_rate: 60, seats, participants, ..Default::default() }
    }

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let c = crate::db::open(&dir.path().join("t.db")).unwrap();
        c.execute_batch(
            "INSERT INTO accounts (id, username, username_lc, created) VALUES (1, 'Owner', 'owner', 0), (2, 'Other', 'other', 0), (3, 'Blocker', 'blocker', 0);
             INSERT INTO blocks VALUES (3, 1, 0);",
        )
        .unwrap();
        (dir, c)
    }

    #[test]
    fn seats_never_take_a_name_from_the_upload() {
        use warpzone_protocol::replay::ReplayParticipant as P;
        let (_dir, c) = db();
        let p = |seat, account, name: &str| P { seat, account, name: Some(name.to_string()) };
        let h = header(vec![p(0, Some(1), "fake"), p(1, None, "Rude Name"), p(1, Some(99), "x"), p(2, Some(2), "Bot Name")]);
        let s = seats(&c, &h, 1, None).unwrap();
        assert_eq!(s, vec![(0, Some(1), None), (1, None, Some(REPLAY_GUEST)), (1, None, Some(REPLAY_GUEST)), (2, None, Some(REPLAY_BOT))]);
    }

    #[test]
    fn seats_respect_blocks_and_need_the_uploader() {
        use warpzone_protocol::replay::ReplayParticipant as P;
        let (_dir, c) = db();
        let p = |seat, account| P { seat, account: Some(account), name: None };
        let s = seats(&c, &header(vec![p(0, 1), p(1, 3)]), 1, None).unwrap();
        assert_eq!(s[1], (1, None, Some(REPLAY_GUEST)), "an account that blocked the uploader stays out of it");
        assert!(seats(&c, &header(vec![p(0, 2)]), 1, None).unwrap_err().message.contains("uploader"));
        assert!(seats(&c, &header(vec![p(0, 1), p(1, 2)]), 1, Some(&[1])).unwrap_err().message.contains("did not play"));
        seats(&c, &header(vec![p(0, 1), p(1, 2)]), 1, Some(&[1, 2])).unwrap();
    }

    #[test]
    fn ranked_needs_a_finished_match_of_the_uploader() {
        let (_dir, c) = db();
        c.execute_batch(
            "INSERT INTO matches VALUES ('aa11', 'demo', 'q', 's', 'r', 'stock', '[[1],[2]]', 'rated', 0, 0);
             INSERT INTO matches VALUES ('bb22', 'demo', 'q', 's', 'r', 'stock', '[[1],[2]]', 'open', 0, NULL);
             INSERT INTO matches VALUES ('cc33', 'other', 'q', 's', 'r', 'stock', '[[1],[2]]', 'rated', 0, 0);",
        )
        .unwrap();
        let of = |ranked, id: Option<&str>| ReplayHeader { ranked, match_id: id.map(String::from), ..header(vec![]) };
        assert_eq!(ranked_match(&c, &of(false, None), 1).unwrap(), None);
        assert_eq!(ranked_match(&c, &of(true, Some("aa11")), 2).unwrap(), Some(vec![1, 2]));
        assert!(ranked_match(&c, &of(true, None), 1).is_err(), "a flag alone publishes nothing");
        assert!(ranked_match(&c, &of(false, Some("aa11")), 1).is_err());
        assert_eq!(ranked_match(&c, &of(true, Some("aa11")), 3).unwrap_err().status, StatusCode::FORBIDDEN);
        assert_eq!(ranked_match(&c, &of(true, Some("bb22")), 1).unwrap_err().status, StatusCode::CONFLICT);
        assert!(ranked_match(&c, &of(true, Some("cc33")), 1).is_err(), "another game's match");
        assert!(ranked_match(&c, &of(true, Some("dd44")), 1).is_err());
    }
}
