//! Achievements: what each account unlocked, per game. Ids are checked against
//! the game's descriptor. Clients report these, offline ones later, so they are
//! not proof of anything, and nothing ranked depends on them.
//!
//! An achievement with a `goal` also keeps the player's progress (0.3.92): a
//! row with `unlocked` 0 until the goal is reached. Rows earned (`unlocked` > 0)
//! may hold a place in the account's showcase (`shown` 1..=5).

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{Path, Query, State};
use rusqlite::{OptionalExtension, params};
use std::time::Duration;
use warpzone_protocol::api::*;
use warpzone_protocol::descriptor::Achievement;
use warpzone_protocol::now;

/// Enough for a journal of a long offline stretch; the rest follows an hour later.
const UNLOCKS_PER_HOUR: u32 = 1000;

/// `POST /games/{game}/achievements`: earned, or progress towards a goal.
pub async fn unlock(State(state): State<AppState>, auth: Auth, Path(game): Path<String>, Json(req): Json<AchievementUnlock>) -> ApiResult<AchievementEntry> {
    let acc = auth.account()?.clone();
    let g = state.game(&game)?;
    let Some(a) = g.achievements.iter().find(|a| a.id == req.id) else {
        return Err(ApiError::not_found(format!("{} has no achievement {}", g.name, req.id)));
    };
    let progress = match (req.progress, a.goal) {
        (Some(_), None) => return Err(ApiError::bad(format!("{} has no goal: unlock it without progress", req.id))),
        (Some(p), Some(_)) => p,
        // Earned outright: as far as the goal.
        (None, goal) => goal.unwrap_or(0),
    };
    state.limiter.check(&format!("achievement:{}", acc.id), UNLOCKS_PER_HOUR, Duration::from_secs(3600))?;
    let t = now();
    let at = if req.at <= 0 { t } else { req.at.min(t) };
    let earned = a.goal.is_none_or(|goal| progress >= goal);
    let db = state.db();
    // The earliest unlock wins, the highest progress wins, and progress alone
    // never takes an unlock back.
    db.execute(
        "INSERT INTO achievements (account, game, id, unlocked, progress) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account, game, id) DO UPDATE SET
           unlocked = CASE WHEN excluded.unlocked = 0 THEN unlocked WHEN unlocked = 0 THEN excluded.unlocked ELSE MIN(unlocked, excluded.unlocked) END,
           progress = MAX(progress, excluded.progress)",
        params![acc.id, game, req.id, if earned { at } else { 0 }, progress],
    )?;
    let (unlocked, progress): (i64, u32) =
        db.query_row("SELECT unlocked, progress FROM achievements WHERE account = ?1 AND game = ?2 AND id = ?3", params![acc.id, game, req.id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    Ok(Json(AchievementEntry { game, id: req.id, unlocked, progress }))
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
    let mut st = db.prepare(
        "SELECT game, id, unlocked, progress, shown FROM achievements WHERE account = ?1 AND (?2 IS NULL OR game = ?2)
         ORDER BY unlocked DESC, game, id",
    )?;
    let rows: Vec<(AchievementEntry, i64)> = st
        .query_map(params![id, q.game], |r| Ok((AchievementEntry { game: r.get(0)?, id: r.get(1)?, unlocked: r.get(2)?, progress: r.get(3)? }, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let mut out = AccountAchievements { username, achievements: vec![], progress: vec![], points: 0, showcase: vec![] };
    let mut shown = vec![];
    for (e, place) in rows {
        let Ok(g) = state.game(&e.game) else { continue };
        if e.unlocked > 0 {
            out.points += g.achievements.iter().find(|a| a.id == e.id).and_then(|a| a.points).unwrap_or(0);
            if place > 0 {
                shown.push((place, AchievementRef { game: e.game.clone(), id: e.id.clone() }));
            }
            out.achievements.push(e);
        } else {
            out.progress.push(e);
        }
    }
    shown.sort_by_key(|(p, _)| *p);
    out.showcase = shown.into_iter().map(|(_, r)| r).collect();
    Ok(Json(out))
}

/// `PUT /accounts/me/achievements/showcase`: the earned achievements the
/// player shows on their profile, in order; an empty list clears it.
pub async fn showcase(State(state): State<AppState>, auth: Auth, Json(req): Json<AchievementShowcase>) -> ApiResult<AchievementShowcase> {
    let acc = auth.account()?.clone();
    if req.achievements.len() > MAX_SHOWCASE {
        return Err(ApiError::bad(format!("at most {MAX_SHOWCASE} achievements in the showcase")));
    }
    for (i, a) in req.achievements.iter().enumerate() {
        if req.achievements[..i].contains(a) {
            return Err(ApiError::bad(format!("{}/{} is listed twice", a.game, a.id)));
        }
    }
    let mut db = state.db();
    let tx = db.transaction()?;
    for a in &req.achievements {
        let earned: Option<i64> = tx
            .query_row("SELECT unlocked FROM achievements WHERE account = ?1 AND game = ?2 AND id = ?3", params![acc.id, a.game, a.id], |r| r.get(0))
            .optional()?;
        if !earned.is_some_and(|t| t > 0) || !crate::access::visible(&state, &a.game) {
            return Err(ApiError::bad(format!("{}/{} is not earned", a.game, a.id)));
        }
    }
    tx.execute("UPDATE achievements SET shown = 0 WHERE account = ?1 AND shown != 0", [acc.id])?;
    for (i, a) in req.achievements.iter().enumerate() {
        tx.execute("UPDATE achievements SET shown = ?4 WHERE account = ?1 AND game = ?2 AND id = ?3", params![acc.id, a.game, a.id, i as i64 + 1])?;
    }
    tx.commit()?;
    Ok(Json(req))
}

/// `GET /games/{game}/achievements/stats`: how many players earned each one.
pub async fn stats(State(state): State<AppState>, Path(game): Path<String>) -> ApiResult<AchievementStats> {
    let g = state.game(&game)?;
    let db = state.db();
    let players: u32 = db.query_row("SELECT COUNT(DISTINCT account) FROM achievements WHERE game = ?1", [&game], |r| r.get(0))?;
    let mut st = db.prepare("SELECT id, COUNT(*) FROM achievements WHERE game = ?1 AND unlocked > 0 GROUP BY id")?;
    let earned = st
        .query_map([&game], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?
        .collect::<Result<std::collections::BTreeMap<_, _>, _>>()?
        .into_iter()
        .filter(|(id, _)| g.achievements.iter().any(|a| &a.id == id))
        .collect();
    Ok(Json(AchievementStats { game, players, earned }))
}

#[derive(serde::Deserialize)]
pub struct LeadersQuery {
    pub limit: Option<u32>,
}

/// `GET /games/{game}/achievements/leaders?limit=` (0.3.94): the players with
/// the most points in the game, for public pages. The same points share a
/// rank; a game whose achievements carry no points ranks by the number
/// earned. Players without an earned achievement are not listed.
pub async fn leaders(State(state): State<AppState>, Path(game): Path<String>, Query(q): Query<LeadersQuery>) -> ApiResult<Vec<AchievementLeader>> {
    let g = state.game(&game)?;
    let db = state.db();
    let mut st = db.prepare("SELECT a.username, x.id FROM achievements x JOIN accounts a ON a.id = x.account WHERE x.game = ?1 AND x.unlocked > 0")?;
    let rows = st.query_map([&game], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(Json(rank_leaders(&g.achievements, rows, q.limit.unwrap_or(100).clamp(1, 500) as usize)))
}

/// `earned`: (username, achievement id) for every earned one.
fn rank_leaders(achievements: &[Achievement], earned: Vec<(String, String)>, limit: usize) -> Vec<AchievementLeader> {
    let by_points = achievements.iter().any(|a| a.points.unwrap_or(0) > 0);
    let mut per: std::collections::HashMap<String, (u32, u32)> = std::collections::HashMap::new();
    for (user, id) in earned {
        // Ids the descriptor no longer has count for nothing.
        let Some(a) = achievements.iter().find(|a| a.id == id) else { continue };
        let e = per.entry(user).or_default();
        e.0 += a.points.unwrap_or(0);
        e.1 += 1;
    }
    let key = |(points, earned): (u32, u32)| if by_points { points } else { earned };
    let mut list: Vec<(String, (u32, u32))> = per.into_iter().collect();
    list.sort_by(|a, b| key(b.1).cmp(&key(a.1)).then(b.1.1.cmp(&a.1.1)).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    let mut out: Vec<AchievementLeader> = Vec::new();
    for (i, (username, (points, earned))) in list.into_iter().take(limit).enumerate() {
        let rank = match out.last() {
            Some(last) if key((last.points, last.earned)) == key((points, earned)) => last.rank,
            _ => i as u32 + 1,
        };
        out.push(AchievementLeader { rank, username, points, earned });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ach(id: &str, points: Option<u32>) -> Achievement {
        serde_json::from_value(serde_json::json!({ "id": id, "name": { "en": id }, "description": { "en": id }, "points": points })).unwrap()
    }

    #[test]
    fn leaders_share_ranks_by_points() {
        let a = [ach("a", Some(10)), ach("b", Some(20)), ach("c", Some(5))];
        let e = |u: &str, id: &str| (u.to_string(), id.to_string());
        let rows = vec![e("Avery", "b"), e("Bert", "a"), e("Bert", "a2"), e("Cleo", "a"), e("Cleo", "c"), e("Dana", "b"), e("Eve", "c")];
        let l = rank_leaders(&a, rows.clone(), 100);
        let got: Vec<(u32, &str, u32, u32)> = l.iter().map(|x| (x.rank, x.username.as_str(), x.points, x.earned)).collect();
        assert_eq!(got, vec![(1, "Avery", 20, 1), (1, "Dana", 20, 1), (3, "Cleo", 15, 2), (4, "Bert", 10, 1), (5, "Eve", 5, 1)]);
        assert_eq!(rank_leaders(&a, rows, 2).len(), 2);
    }

    #[test]
    fn leaders_without_points_rank_by_count() {
        let a = [ach("a", None), ach("b", None)];
        let rows = vec![("X".to_string(), "a".to_string()), ("Y".into(), "a".into()), ("Y".into(), "b".into())];
        let l = rank_leaders(&a, rows, 100);
        assert_eq!((l[0].username.as_str(), l[0].rank, l[0].earned), ("Y", 1, 2));
        assert_eq!((l[1].username.as_str(), l[1].rank), ("X", 2));
    }
}
