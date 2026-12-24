//! Leaderboards for non-PvP records (speedrun times, high scores). A board is
//! (game, board, ruleset); each player keeps their best entry, all-time and —
//! for seasonal boards — per season. A `per_key` descriptor entry is a family:
//! its boards are `<id>.<key>` (per level, per track), made on their first score.

use crate::auth::{Auth, MaybeAuth};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::Response;
use base64::Engine;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use warpzone_protocol::api::*;
use warpzone_protocol::descriptor::{GameDescriptor, Leaderboard};
use warpzone_protocol::now;

/// The descriptor entry of board `id` and, in a `per_key` family, its key.
/// A family's bare id is not a board (404, like an unknown one).
pub fn board<'a, 'i>(g: &'a GameDescriptor, id: &'i str) -> Result<(&'a Leaderboard, Option<&'i str>), ApiError> {
    for b in &g.leaderboards {
        if !b.per_key && b.id == id {
            return Ok((b, None));
        }
        if b.per_key
            && let Some(k) = id.strip_prefix(b.id.as_str()).and_then(|r| r.strip_prefix('.'))
            && warpzone_protocol::names::valid_board_key(k)
        {
            return Ok((b, Some(k)));
        }
    }
    Err(ApiError::not_found("no such leaderboard"))
}

fn family<'a>(g: &'a GameDescriptor, id: &str) -> Result<&'a Leaderboard, ApiError> {
    g.leaderboards.iter().find(|b| b.per_key && b.id == id).ok_or_else(|| ApiError::not_found("no such leaderboard family"))
}

fn check_ruleset(r: &str) -> Result<(), ApiError> {
    if r == "stock" || (r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit())) {
        Ok(())
    } else {
        Err(ApiError::bad("ruleset is `stock` or a lockfile hash"))
    }
}

pub async fn submit(
    State(state): State<AppState>,
    auth: Auth,
    Path((game, board_id)): Path<(String, String)>,
    Json(req): Json<ScoreSubmit>,
) -> ApiResult<ScoreSubmitted> {
    let acc = auth.account()?.clone();
    let g = state.game(&game)?;
    let b = board(&g, &board_id)?.0.clone();
    check_ruleset(&req.ruleset)?;
    // A family game submits a score per level finished: a wider budget.
    let per_hour = if b.per_key { 600 } else { 120 };
    state.limiter.check(&format!("score:{}", acc.id), per_hour, std::time::Duration::from_secs(3600))?;
    if b.kind == "time" && req.value <= 0 {
        return Err(ApiError::bad("times must be positive milliseconds"));
    }
    if b.kind == "count" && req.value < 0 {
        return Err(ApiError::bad("counts are 0 or more"));
    }
    if let Some(data) = &req.replay {
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| ApiError::bad("replay is not base64"))?;
        if bytes.len() as u64 > state.cfg.limits.max_replay_kb * 1024 {
            return Err(ApiError::too_large("replay too large"));
        }
        let hash = hex::encode(Sha256::digest(&bytes));
        if req.replay_hash.as_deref() != Some(hash.as_str()) {
            return Err(ApiError::bad("replay_hash must be the sha256 of the replay"));
        }
        let dir = state.cfg.data_dir.join("replays");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(&hash);
        if !path.exists() {
            std::fs::write(&path, &bytes)?;
        }
    }
    if let Some(h) = &req.replay_hash
        && (h.len() != 64 || !h.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(ApiError::bad("replay_hash must be sha256 hex"));
    }
    let lower_wins = b.lower_wins();
    let mut seasons = vec!["all".to_string()];
    if b.seasonal {
        seasons.push(crate::ladder::season_id(now(), &g.season));
    }
    let db = state.db();
    let mut improved = false;
    for s in &seasons {
        let old: Option<i64> = db
            .query_row(
                "SELECT value FROM scores WHERE game=?1 AND board=?2 AND ruleset=?3 AND season=?4 AND account=?5",
                params![game, board_id, req.ruleset, s, acc.id],
                |r| r.get(0),
            )
            .optional()?;
        let better = old.is_none_or(|o| if lower_wins { req.value < o } else { req.value > o });
        if better {
            db.execute(
                "INSERT OR REPLACE INTO scores (game, board, ruleset, season, account, value, replay_hash, submitted) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![game, board_id, req.ruleset, s, acc.id, req.value, req.replay_hash, now()],
            )?;
            if s == "all" {
                improved = true;
            }
        }
    }
    let best: i64 = db.query_row(
        "SELECT value FROM scores WHERE game=?1 AND board=?2 AND ruleset=?3 AND season='all' AND account=?4",
        params![game, board_id, req.ruleset, acc.id],
        |r| r.get(0),
    )?;
    let rank = rank_of(&db, &game, &board_id, &req.ruleset, "all", lower_wins, best)?;
    Ok(Json(ScoreSubmitted { best, rank, improved }))
}

/// 1 + the number of players strictly better than `value`.
fn rank_of(db: &rusqlite::Connection, game: &str, board: &str, ruleset: &str, season: &str, lower_wins: bool, value: i64) -> Result<u32, ApiError> {
    let cmp = if lower_wins { "<" } else { ">" };
    let better: u32 = db.query_row(
        &format!("SELECT COUNT(*) FROM scores WHERE game=?1 AND board=?2 AND ruleset=?3 AND season=?4 AND value {cmp} ?5"),
        params![game, board, ruleset, season, value],
        |r| r.get(0),
    )?;
    Ok(better + 1)
}

#[derive(serde::Deserialize)]
pub struct BoardQuery {
    pub ruleset: Option<String>,
    pub season: Option<String>,
}

pub fn top(state: &AppState, g: &GameDescriptor, board_id: &str, ruleset: &str, season: &str, limit: u32) -> Result<BoardResponse, ApiError> {
    top_for(state, g, board_id, ruleset, season, limit, None)
}

/// [`top`] plus `me`: account `me`'s own best and rank on the board.
pub fn top_for(
    state: &AppState,
    g: &GameDescriptor,
    board_id: &str,
    ruleset: &str,
    season: &str,
    limit: u32,
    me: Option<i64>,
) -> Result<BoardResponse, ApiError> {
    let (b, key) = board(g, board_id)?;
    check_ruleset(ruleset)?;
    let order = if b.lower_wins() { "ASC" } else { "DESC" };
    let db = state.db();
    let mut st = db.prepare(&format!(
        "SELECT a.username, s.value, s.replay_hash, s.submitted FROM scores s JOIN accounts a ON a.id = s.account
         WHERE s.game=?1 AND s.board=?2 AND s.ruleset=?3 AND s.season=?4 ORDER BY s.value {order}, s.submitted ASC LIMIT ?5"
    ))?;
    let entries = st
        .query_map(params![g.id, board_id, ruleset, season, limit], |r| {
            Ok(BoardEntry { rank: 0, username: r.get(0)?, value: r.get(1)?, replay_hash: r.get(2)?, submitted: r.get(3)? })
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .enumerate()
        .map(|(i, mut e)| {
            e.rank = i as u32 + 1;
            e
        })
        .collect();
    drop(st);
    let me = match me {
        Some(acc) => db
            .query_row(
                "SELECT a.username, s.value, s.replay_hash, s.submitted FROM scores s JOIN accounts a ON a.id = s.account
                 WHERE s.game=?1 AND s.board=?2 AND s.ruleset=?3 AND s.season=?4 AND s.account=?5",
                params![g.id, board_id, ruleset, season, acc],
                |r| Ok(BoardEntry { rank: 0, username: r.get(0)?, value: r.get(1)?, replay_hash: r.get(2)?, submitted: r.get(3)? }),
            )
            .optional()?
            .map(|mut e| -> Result<BoardEntry, ApiError> {
                e.rank = rank_of(&db, &g.id, board_id, ruleset, season, b.lower_wins(), e.value)?;
                Ok(e)
            })
            .transpose()?,
        None => None,
    };
    Ok(BoardResponse {
        game: g.id.clone(),
        board: board_id.into(),
        title: b.title.to_string(),
        kind: b.kind.clone(),
        ruleset: ruleset.into(),
        season: season.into(),
        entries,
        key: key.map(String::from),
        me,
    })
}

pub async fn get(
    State(state): State<AppState>,
    MaybeAuth(auth): MaybeAuth,
    Path((game, board_id)): Path<(String, String)>,
    Query(q): Query<BoardQuery>,
) -> ApiResult<BoardResponse> {
    let g = state.game(&game)?;
    let ruleset = q.ruleset.unwrap_or_else(|| "stock".into());
    let season = q.season.unwrap_or_else(|| "all".into());
    let me = auth.and_then(|a| a.account.map(|acc| acc.id));
    top_for(&state, &g, &board_id, &ruleset, &season, 100, me).map(Json)
}

#[derive(serde::Deserialize)]
pub struct KeysQuery {
    pub ruleset: Option<String>,
    pub season: Option<String>,
    pub limit: Option<u32>,
}

/// The boards of family `family_id` that have scores, most players first
/// (then the most recently improved).
pub fn keys(state: &AppState, g: &GameDescriptor, family_id: &str, ruleset: &str, season: &str, limit: u32) -> Result<BoardKeys, ApiError> {
    let b = family(g, family_id)?;
    check_ruleset(ruleset)?;
    // `<id>.` up to (not including) `<id>/`: '/' follows '.' in ASCII, and
    // keys have no '/', so this is exactly the family's boards, by index.
    let lo = format!("{family_id}.");
    let hi = format!("{family_id}/");
    let db = state.db();
    let mut st = db.prepare(
        "SELECT board, COUNT(*), MAX(submitted) FROM scores WHERE game=?1 AND board > ?2 AND board < ?3 AND ruleset=?4 AND season=?5
         GROUP BY board ORDER BY 2 DESC, 3 DESC, board ASC LIMIT ?6",
    )?;
    let keys = st
        .query_map(params![g.id, lo, hi, ruleset, season, limit], |r| {
            let board: String = r.get(0)?;
            Ok(BoardKey { key: board[lo.len()..].to_string(), players: r.get(1)?, last: r.get(2)? })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(BoardKeys {
        game: g.id.clone(),
        board: family_id.into(),
        title: b.title.to_string(),
        kind: b.kind.clone(),
        ruleset: ruleset.into(),
        season: season.into(),
        keys,
    })
}

pub async fn get_keys(State(state): State<AppState>, Path((game, family_id)): Path<(String, String)>, Query(q): Query<KeysQuery>) -> ApiResult<BoardKeys> {
    let g = state.game(&game)?;
    let ruleset = q.ruleset.unwrap_or_else(|| "stock".into());
    let season = q.season.unwrap_or_else(|| "all".into());
    keys(&state, &g, &family_id, &ruleset, &season, q.limit.unwrap_or(100).clamp(1, 1000)).map(Json)
}

pub async fn replay(State(state): State<AppState>, Path(hash): Path<String>) -> Result<Response, ApiError> {
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::not_found("no such replay"));
    }
    let bytes = tokio::fs::read(state.cfg.data_dir.join("replays").join(&hash)).await.map_err(|_| ApiError::not_found("no such replay"))?;
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{hash}.replay\""))
        .body(Body::from(bytes))
        .unwrap())
}
