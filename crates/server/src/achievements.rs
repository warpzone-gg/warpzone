//! Achievements: what each account unlocked, per game. Ids are checked against
//! the game's descriptor. Clients report these, offline ones later, so they are
//! not proof of anything, and nothing ranked depends on them.

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{Path, Query, State};
use rusqlite::{OptionalExtension, params};
use std::time::Duration;
use warpzone_protocol::api::*;
use warpzone_protocol::now;

/// Enough for a journal of a long offline stretch; the rest follows an hour later.
const UNLOCKS_PER_HOUR: u32 = 1000;

/// `POST /games/{game}/achievements`
pub async fn unlock(State(state): State<AppState>, auth: Auth, Path(game): Path<String>, Json(req): Json<AchievementUnlock>) -> ApiResult<AchievementEntry> {
    let acc = auth.account()?.clone();
    let g = state.game(&game)?;
    if !g.achievements.iter().any(|a| a.id == req.id) {
        return Err(ApiError::not_found(format!("{} has no achievement {}", g.name, req.id)));
    }
    state.limiter.check(&format!("achievement:{}", acc.id), UNLOCKS_PER_HOUR, Duration::from_secs(3600))?;
    let t = now();
    let at = if req.at <= 0 { t } else { req.at.min(t) };
    let db = state.db();
    db.execute(
        "INSERT INTO achievements (account, game, id, unlocked) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (account, game, id) DO UPDATE SET unlocked = MIN(unlocked, excluded.unlocked)",
        params![acc.id, game, req.id, at],
    )?;
    let unlocked: i64 =
        db.query_row("SELECT unlocked FROM achievements WHERE account = ?1 AND game = ?2 AND id = ?3", params![acc.id, game, req.id], |r| r.get(0))?;
    Ok(Json(AchievementEntry { game, id: req.id, unlocked }))
}

#[derive(serde::Deserialize)]
pub struct ListQuery {
    pub game: Option<String>,
}

/// `GET /accounts/{username}/achievements?game=`: public, like a profile.
pub async fn list(State(state): State<AppState>, Path(username): Path<String>, Query(q): Query<ListQuery>) -> ApiResult<AccountAchievements> {
    let db = state.db();
    let acc: Option<(i64, String)> =
        db.query_row("SELECT id, username FROM accounts WHERE username_lc = ?1", [username.to_ascii_lowercase()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let (id, username) = acc.ok_or_else(|| ApiError::not_found("no such player"))?;
    let mut st = db.prepare("SELECT game, id, unlocked FROM achievements WHERE account = ?1 AND (?2 IS NULL OR game = ?2) ORDER BY unlocked DESC, game, id")?;
    let mut achievements: Vec<AchievementEntry> =
        st.query_map(params![id, q.game], |r| Ok(AchievementEntry { game: r.get(0)?, id: r.get(1)?, unlocked: r.get(2)? }))?.collect::<Result<_, _>>()?;
    achievements.retain(|a| crate::access::visible(&state, &a.game));
    Ok(Json(AccountAchievements { username, achievements }))
}
