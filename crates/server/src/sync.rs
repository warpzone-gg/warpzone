//! Sync of settings, progress and savegames per (account, game):
//! `/api/v1/sync/...` (`docs/api.md#sync`, types and limits in
//! `warpzone_protocol::sync`).
//!
//! Key/value entries live in SQLite; savegame blobs are files,
//! content-addressed like mod archives but in their own directory
//! (`<data_dir>/sync-blobs/`), so the mod archive's cleanup never touches a
//! savegame and vice versa. Every write bumps the revision of its (account,
//! game); a write based on an older revision than the server's is a conflict
//! and changes nothing.

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::body::{Body, HttpBody};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use warpzone_protocol::now;
use warpzone_protocol::sync::{
    self as proto, BlobMeta, BlobWriteResponse, KvBatch, KvBatchResponse, KvResult, SyncBlob, SyncEntry, SyncState, SyncUsage, WriteStatus,
};

pub fn blob_path(state: &AppState, sha: &str) -> PathBuf {
    state.cfg.data_dir.join("sync-blobs").join(&sha[..2]).join(sha)
}

/// Only games the server knows: an unknown id would be free storage.
fn check_game(state: &AppState, game: &str) -> Result<(), ApiError> {
    if !warpzone_protocol::names::valid_game_id(game) {
        return Err(ApiError::not_found(format!("no game {game}")));
    }
    state.game(game).map(|_| ())
}

fn device(d: Option<&str>) -> Option<String> {
    let d: String = d?.chars().filter(|c| !c.is_control()).take(proto::MAX_DEVICE_CHARS).collect();
    let d = d.trim().to_string();
    (!d.is_empty()).then_some(d)
}

/// The writer's clock is only shown to players; keep it plausible.
fn clamp_time(t: i64) -> i64 {
    let n = now();
    if t <= 0 || t > n + 86_400 { n } else { t }
}

fn head(db: &Connection, account: i64, game: &str) -> rusqlite::Result<u64> {
    Ok(db.query_row("SELECT rev FROM sync_heads WHERE account = ?1 AND game = ?2", params![account, game], |r| r.get::<_, i64>(0)).optional()?.unwrap_or(0)
        as u64)
}

fn set_head(db: &Connection, account: i64, game: &str, rev: u64) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO sync_heads (account, game, rev) VALUES (?1, ?2, ?3) ON CONFLICT (account, game) DO UPDATE SET rev = excluded.rev",
        params![account, game, rev as i64],
    )?;
    Ok(())
}

fn kv_bytes(db: &Connection, account: i64, game: &str) -> rusqlite::Result<u64> {
    db.query_row(
        "SELECT IFNULL(SUM(length(CAST(key AS BLOB)) + IFNULL(length(CAST(value AS BLOB)), 0)), 0) FROM sync_kv WHERE account = ?1 AND game = ?2 AND value IS NOT NULL",
        params![account, game],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n as u64)
}

fn blob_bytes(db: &Connection, account: i64) -> rusqlite::Result<u64> {
    db.query_row("SELECT IFNULL(SUM(size), 0) FROM sync_blobs WHERE account = ?1", [account], |r| r.get::<_, i64>(0)).map(|n| n as u64)
}

fn usage(state: &AppState, db: &Connection, account: i64, game: &str) -> rusqlite::Result<SyncUsage> {
    Ok(SyncUsage {
        kv_bytes: kv_bytes(db, account, game)?,
        kv_limit: proto::MAX_KV_BYTES as u64,
        blob_bytes: blob_bytes(db, account)?,
        blob_quota: state.cfg.sync.blob_quota_mb * 1024 * 1024,
        blob_max: state.cfg.sync.blob_max_mb * 1024 * 1024,
    })
}

fn entry(db: &Connection, account: i64, game: &str, key: &str) -> rusqlite::Result<Option<SyncEntry>> {
    db.query_row("SELECT value, rev, updated_at, device FROM sync_kv WHERE account = ?1 AND game = ?2 AND key = ?3", params![account, game, key], |r| {
        let v: Option<String> = r.get(0)?;
        Ok(SyncEntry {
            key: key.to_string(),
            value: v.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(Value::Null),
            rev: r.get::<_, i64>(1)? as u64,
            updated_at: r.get(2)?,
            device: r.get(3)?,
        })
    })
    .optional()
}

fn blob_row(r: &rusqlite::Row) -> rusqlite::Result<SyncBlob> {
    Ok(SyncBlob {
        name: r.get(0)?,
        sha256: r.get(1)?,
        size: r.get::<_, i64>(2)? as u64,
        meta: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
        rev: r.get::<_, i64>(4)? as u64,
        updated_at: r.get(5)?,
        device: r.get(6)?,
    })
}

const BLOB_COLS: &str = "name, sha256, size, meta, rev, updated_at, device";

fn blob(db: &Connection, account: i64, game: &str, name: &str) -> rusqlite::Result<Option<SyncBlob>> {
    db.query_row(&format!("SELECT {BLOB_COLS} FROM sync_blobs WHERE account = ?1 AND game = ?2 AND name = ?3"), params![account, game, name], blob_row)
        .optional()
}

/// Delete blob files no row points at any more. Holds the database lock
/// while it checks and deletes: an upload of the same content stores its row
/// under that lock too, so it never ends up pointing at a deleted file.
fn drop_unreferenced(state: &AppState, shas: &[String]) {
    let db = state.db();
    for sha in shas {
        let used: bool = db.query_row("SELECT 1 FROM sync_blobs WHERE sha256 = ?1 LIMIT 1", [sha], |_| Ok(())).optional().ok().flatten().is_some();
        if !used {
            let _ = std::fs::remove_file(blob_path(state, sha));
        }
    }
}

/// Account deletion: every sync row goes with the account (foreign keys);
/// this removes the blob files only it used.
pub fn purge_account(state: &AppState, account: i64) -> Result<(), ApiError> {
    let shas: Vec<String> = {
        let db = state.db();
        let mut st = db.prepare("SELECT DISTINCT sha256 FROM sync_blobs WHERE account = ?1")?;
        let v = st.query_map([account], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        drop(st);
        db.execute("DELETE FROM sync_blobs WHERE account = ?1", [account])?;
        db.execute("DELETE FROM sync_kv WHERE account = ?1", [account])?;
        db.execute("DELETE FROM sync_heads WHERE account = ?1", [account])?;
        v
    };
    drop_unreferenced(state, &shas);
    Ok(())
}

/// Deletions remembered per (account, game). A device that was away for
/// longer than this many deletions keeps an old key it should have dropped
/// (harmless: the next write of it is an ordinary change).
const TOMBSTONES: i64 = 1000;

fn limit_writes(state: &AppState, account: i64) -> Result<(), ApiError> {
    state.limiter.check(&format!("sync:{account}"), state.cfg.sync.writes_per_minute, Duration::from_secs(60))
}

// ---------------------------------------------------------------- routes

#[derive(serde::Deserialize)]
pub struct Since {
    #[serde(default)]
    pub since: u64,
}

/// `GET /sync/{game}?since=rev`
pub async fn get_state(State(state): State<AppState>, auth: Auth, Path(game): Path<String>, Query(q): Query<Since>) -> ApiResult<SyncState> {
    let acc = auth.account()?.clone();
    check_game(&state, &game)?;
    let db = state.db();
    let rev = head(&db, acc.id, &game)?;
    let mut st = db.prepare(
        "SELECT key, value, rev, updated_at, device FROM sync_kv
         WHERE account = ?1 AND game = ?2 AND rev > ?3 AND (?3 > 0 OR value IS NOT NULL) ORDER BY rev, key",
    )?;
    let entries = st
        .query_map(params![acc.id, game, q.since as i64], |r| {
            let v: Option<String> = r.get(1)?;
            Ok(SyncEntry {
                key: r.get(0)?,
                value: v.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(Value::Null),
                rev: r.get::<_, i64>(2)? as u64,
                updated_at: r.get(3)?,
                device: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(st);
    let mut st = db.prepare(&format!("SELECT {BLOB_COLS} FROM sync_blobs WHERE account = ?1 AND game = ?2 ORDER BY name"))?;
    let blobs = st.query_map(params![acc.id, game], blob_row)?.collect::<Result<Vec<_>, _>>()?;
    drop(st);
    let usage = usage(&state, &db, acc.id, &game)?;
    Ok(Json(SyncState { game, rev, entries, blobs, usage }))
}

/// `POST /sync/{game}/kv`: every entry is stored, a conflict or rejected on
/// its own; all stored ones share one new revision.
pub async fn post_kv(State(state): State<AppState>, auth: Auth, Path(game): Path<String>, Json(batch): Json<KvBatch>) -> ApiResult<KvBatchResponse> {
    let acc = auth.account()?.clone();
    check_game(&state, &game)?;
    if batch.entries.len() > proto::MAX_BATCH {
        return Err(ApiError::bad(format!("at most {} entries per batch", proto::MAX_BATCH)));
    }
    limit_writes(&state, acc.id)?;
    let dev = device(batch.device.as_deref());
    let mut db = state.db();
    let tx = db.transaction()?;
    let current = head(&tx, acc.id, &game)?;
    let new_rev = current + 1;
    let mut wrote = false;
    let mut total = kv_bytes(&tx, acc.id, &game)? as i64;
    let mut results = Vec::with_capacity(batch.entries.len());
    for w in batch.entries {
        let reject = |key: String, message: String| KvResult { key, status: WriteStatus::Rejected, rev: 0, server: None, message: Some(message) };
        if !proto::valid_key(&w.key) {
            results.push(reject(w.key, "keys are 1-128 of A-Z a-z 0-9 . _ - / :".into()));
            continue;
        }
        if let Err(m) = proto::check_value(&w.key, &w.value) {
            results.push(reject(w.key, m));
            continue;
        }
        let old = entry(&tx, acc.id, &game, &w.key)?;
        if let Some(o) = &old {
            if o.value == w.value {
                // A retry, or another device wrote the same: nothing to do.
                results.push(KvResult { key: w.key, status: WriteStatus::Ok, rev: o.rev, server: None, message: None });
                continue;
            }
            let deleted_and_new = o.value.is_null() && w.base_rev == 0;
            if !w.force && o.rev != w.base_rev && !deleted_and_new {
                results.push(KvResult { key: w.key, status: WriteStatus::Conflict, rev: o.rev, server: Some(o.clone()), message: None });
                continue;
            }
        } else if w.value.is_null() {
            results.push(KvResult { key: w.key, status: WriteStatus::Ok, rev: 0, server: None, message: None });
            continue;
        }
        let text = (!w.value.is_null()).then(|| w.value.to_string());
        let old_size = old.as_ref().filter(|o| !o.value.is_null()).map(|o| (o.key.len() + o.value.to_string().len()) as i64).unwrap_or(0);
        let new_size = text.as_ref().map(|t| (w.key.len() + t.len()) as i64).unwrap_or(0);
        if new_size > old_size && total + new_size - old_size > proto::MAX_KV_BYTES as i64 {
            results.push(reject(w.key, format!("the sync data of a game is limited to {} KiB", proto::MAX_KV_BYTES / 1024)));
            continue;
        }
        tx.execute(
            "INSERT INTO sync_kv (account, game, key, value, rev, updated_at, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (account, game, key) DO UPDATE SET value = excluded.value, rev = excluded.rev, updated_at = excluded.updated_at, device = excluded.device",
            params![acc.id, game, w.key, text, new_rev as i64, clamp_time(w.updated_at), dev],
        )?;
        total += new_size - old_size;
        wrote = true;
        results.push(KvResult { key: w.key, status: WriteStatus::Ok, rev: new_rev, server: None, message: None });
    }
    let rev = if wrote {
        set_head(&tx, acc.id, &game, new_rev)?;
        // Deleted keys are kept so other devices learn of the deletion, but
        // not without end: only the newest TOMBSTONES of a game.
        tx.execute(
            "DELETE FROM sync_kv WHERE account = ?1 AND game = ?2 AND value IS NULL AND key NOT IN
               (SELECT key FROM sync_kv WHERE account = ?1 AND game = ?2 AND value IS NULL ORDER BY rev DESC LIMIT ?3)",
            params![acc.id, game, TOMBSTONES],
        )?;
        new_rev
    } else {
        current
    };
    tx.commit()?;
    Ok(Json(KvBatchResponse { rev, results }))
}

fn header_str<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| std::str::from_utf8(v.as_bytes()).ok())
}

/// `PUT /sync/{game}/blobs/{name}`: body = the bytes.
pub async fn put_blob(
    State(state): State<AppState>,
    auth: Auth,
    Path((game, name)): Path<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<BlobWriteResponse> {
    let acc = auth.account()?.clone();
    check_game(&state, &game)?;
    if !proto::valid_blob_name(&name) {
        return Err(ApiError::bad("blob names are 1-64 of A-Z a-z 0-9 . _ - (not starting with a dot)"));
    }
    let sha = header_str(&headers, proto::HEADER_SHA256).map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::bad("X-Sha256 (hex SHA-256 of the body) is required"));
    }
    let meta: BlobMeta = match header_str(&headers, proto::HEADER_META) {
        Some(m) if m.len() > proto::MAX_META_BYTES => return Err(ApiError::bad(format!("X-Meta is limited to {} bytes", proto::MAX_META_BYTES))),
        Some(m) => serde_json::from_str(m).map_err(|e| ApiError::bad(format!("X-Meta: {e}")))?,
        None => BlobMeta::default(),
    };
    let base_rev: u64 = match header_str(&headers, proto::HEADER_BASE_REV) {
        Some(v) => v.trim().parse().map_err(|_| ApiError::bad("X-Base-Rev is a number"))?,
        None => 0,
    };
    let force = matches!(header_str(&headers, proto::HEADER_FORCE).map(str::trim), Some("1" | "true"));
    let dev = device(header_str(&headers, proto::HEADER_DEVICE));
    let max = state.cfg.sync.blob_max_mb * 1024 * 1024;
    let quota = state.cfg.sync.blob_quota_mb * 1024 * 1024;
    let declared: Option<u64> = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    // Everything that can fail without the body fails before it is read.
    let conflict_with = |db: &Connection| -> Result<Option<BlobWriteResponse>, ApiError> {
        let old = blob(db, acc.id, &game, &name)?;
        if let Some(o) = &old
            && !force
            && o.rev != base_rev
        {
            // The same bytes from a client that missed the last revision (a
            // retry, another device): nothing to store, nothing to decide.
            let status = if o.sha256 == sha { WriteStatus::Ok } else { WriteStatus::Conflict };
            return Ok(Some(BlobWriteResponse { status, rev: head(db, acc.id, &game)?, blob: old }));
        }
        Ok(None)
    };
    let over_quota = |db: &Connection, size: u64| -> Result<bool, ApiError> {
        let others: i64 = db.query_row(
            "SELECT IFNULL(SUM(size), 0) FROM sync_blobs WHERE account = ?1 AND NOT (game = ?2 AND name = ?3)",
            params![acc.id, game, name],
            |r| r.get(0),
        )?;
        Ok(others as u64 + size > quota)
    };
    let quota_error = || ApiError::too_large(format!("over your savegame quota of {} MB", state.cfg.sync.blob_quota_mb));
    let early: Option<Result<BlobWriteResponse, ApiError>> = (|| {
        let db = state.db();
        if let Some(c) = conflict_with(&db)? {
            return Ok(Some(Ok(c)));
        }
        if let Some(n) = declared {
            if n > max {
                return Ok(Some(Err(ApiError::too_large(format!("savegames are limited to {} MB", state.cfg.sync.blob_max_mb)))));
            }
            if over_quota(&db, n)? {
                return Ok(Some(Err(quota_error())));
            }
        }
        Ok::<_, ApiError>(None)
    })()?;
    if let Some(answer) = early {
        // Read what the client sends anyway: a client still writing its body
        // when the connection closes sees a broken pipe instead of the answer.
        drain(body, declared.unwrap_or(0).min(max + 1024 * 1024)).await;
        return answer.map(Json);
    }
    state.limiter.check(&format!("syncblob:{}", acc.id), state.cfg.sync.blob_uploads_per_hour, Duration::from_secs(3600))?;
    limit_writes(&state, acc.id)?;
    let tmp_dir = state.cfg.data_dir.join("sync-blobs").join("tmp");
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let tmp = tmp_dir.join(hex::encode(rand::random::<[u8; 8]>()));
    let received = receive(body, &tmp, max).await;
    let (got_sha, size) = match received {
        Ok(v) => v,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.unwrap_or_else(|| ApiError::too_large(format!("savegames are limited to {} MB", state.cfg.sync.blob_max_mb))));
        }
    };
    if got_sha != sha {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError::bad("X-Sha256 does not match the body"));
    }
    let stored = (|| -> Result<(BlobWriteResponse, Option<String>), ApiError> {
        let mut db = state.db();
        // Again under the lock: another upload may have finished meanwhile.
        if let Some(c) = conflict_with(&db)? {
            return Ok((c, None));
        }
        if over_quota(&db, size)? {
            return Err(quota_error());
        }
        let dest = blob_path(&state, &sha);
        std::fs::create_dir_all(dest.parent().expect("has a parent"))?;
        if dest.exists() {
            std::fs::remove_file(&tmp)?;
        } else {
            std::fs::rename(&tmp, &dest)?;
        }
        let tx = db.transaction()?;
        let old_sha = blob(&tx, acc.id, &game, &name)?.map(|b| b.sha256).filter(|s| *s != sha);
        let rev = head(&tx, acc.id, &game)? + 1;
        let t = clamp_time(if meta.updated_at > 0 { meta.updated_at } else { now() });
        tx.execute(
            "INSERT INTO sync_blobs (account, game, name, sha256, size, meta, rev, updated_at, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (account, game, name) DO UPDATE SET sha256 = excluded.sha256, size = excluded.size, meta = excluded.meta, rev = excluded.rev,
               updated_at = excluded.updated_at, device = excluded.device",
            params![acc.id, game, name, sha, size as i64, serde_json::to_string(&meta).expect("serialisable"), rev as i64, t, dev],
        )?;
        set_head(&tx, acc.id, &game, rev)?;
        let b = blob(&tx, acc.id, &game, &name)?;
        tx.commit()?;
        Ok((BlobWriteResponse { status: WriteStatus::Ok, rev, blob: b }, old_sha))
    })();
    let _ = std::fs::remove_file(&tmp);
    let (resp, old_sha) = stored?;
    if let Some(old) = old_sha {
        drop_unreferenced(&state, &[old]);
    }
    if resp.status == WriteStatus::Ok {
        log::info!("sync: account {} stored {game}/{name} ({size} bytes)", acc.id);
    }
    Ok(Json(resp))
}

/// Read and discard up to `limit` bytes of a body we answer without.
pub(crate) async fn drain(mut body: Body, limit: u64) {
    let mut n = 0u64;
    while n <= limit {
        match std::future::poll_fn(|cx| std::pin::Pin::new(&mut body).poll_frame(cx)).await {
            Some(Ok(frame)) => n += frame.into_data().map(|d| d.len() as u64).unwrap_or(0),
            _ => return,
        }
    }
}

/// Stream the body into `tmp`, hashing; `Err(None)` when it exceeds `max`.
pub(crate) async fn receive(mut body: Body, tmp: &std::path::Path, max: u64) -> Result<(String, u64), Option<ApiError>> {
    let mut f = tokio::fs::File::create(tmp).await.map_err(|e| Some(e.into()))?;
    let mut h = Sha256::new();
    let mut size = 0u64;
    while let Some(frame) = std::future::poll_fn(|cx| std::pin::Pin::new(&mut body).poll_frame(cx)).await {
        let frame = frame.map_err(|e| Some(ApiError::bad(format!("upload interrupted: {e}"))))?;
        let Ok(chunk) = frame.into_data() else { continue };
        size += chunk.len() as u64;
        if size > max {
            return Err(None);
        }
        h.update(&chunk);
        f.write_all(&chunk).await.map_err(|e| Some(e.into()))?;
    }
    f.flush().await.map_err(|e| Some(e.into()))?;
    Ok((hex::encode(h.finalize()), size))
}

/// `GET /sync/{game}/blobs/{name}`
pub async fn get_blob(State(state): State<AppState>, auth: Auth, Path((game, name)): Path<(String, String)>) -> Result<Response, ApiError> {
    let acc = auth.account()?.clone();
    check_game(&state, &game)?;
    let b = blob(&state.db(), acc.id, &game, &name)?.ok_or_else(|| ApiError::not_found("no such savegame"))?;
    let file = tokio::fs::File::open(blob_path(&state, &b.sha256)).await.map_err(ApiError::internal)?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, b.size)
        .header("x-warpzone-sha256", &b.sha256)
        .body(Body::from_stream(tokio_util::io::ReaderStream::new(file)))
        .expect("valid response"))
}

/// `DELETE /sync/{game}/blobs/{name}` (`X-Base-Rev`: only that revision).
pub async fn delete_blob(
    State(state): State<AppState>,
    auth: Auth,
    Path((game, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<BlobWriteResponse> {
    let acc = auth.account()?.clone();
    check_game(&state, &game)?;
    limit_writes(&state, acc.id)?;
    let base_rev: Option<u64> = match header_str(&headers, proto::HEADER_BASE_REV) {
        Some(v) => Some(v.trim().parse().map_err(|_| ApiError::bad("X-Base-Rev is a number"))?),
        None => None,
    };
    let (resp, sha) = {
        let mut db = state.db();
        let tx = db.transaction()?;
        let old = blob(&tx, acc.id, &game, &name)?.ok_or_else(|| ApiError::not_found("no such savegame"))?;
        if base_rev.is_some_and(|r| r != old.rev) {
            let rev = head(&tx, acc.id, &game)?;
            return Ok(Json(BlobWriteResponse { status: WriteStatus::Conflict, rev, blob: Some(old) }));
        }
        tx.execute("DELETE FROM sync_blobs WHERE account = ?1 AND game = ?2 AND name = ?3", params![acc.id, game, name])?;
        let rev = head(&tx, acc.id, &game)? + 1;
        set_head(&tx, acc.id, &game, rev)?;
        tx.commit()?;
        (BlobWriteResponse { status: WriteStatus::Ok, rev, blob: None }, old.sha256)
    };
    drop_unreferenced(&state, &[sha]);
    Ok(Json(resp))
}
