//! Launcher-only library tiles: `games_dir/tiles/<game>.img`, uploaded with
//! `PUT /publish/{game}/tile` (`wz tile`). The API's catalog names them by
//! hash (`tile`), `GET /games/{game}/tile` serves them; the website never
//! links them, and they are not under `/art/`.

use crate::error::ApiError;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

pub fn path(games_dir: &FsPath, game: &str) -> PathBuf {
    games_dir.join("tiles").join(format!("{game}.img"))
}

/// The MIME type of a PNG or JPEG, `None` for anything else.
pub fn content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else {
        None
    }
}

type Hashes = HashMap<PathBuf, (SystemTime, u64, String)>;

fn hashes() -> &'static Mutex<Hashes> {
    static H: std::sync::OnceLock<Mutex<Hashes>> = std::sync::OnceLock::new();
    H.get_or_init(Default::default)
}

/// The tile's short hash, if the game has one (hashed again only when the
/// file changed).
pub fn hash(games_dir: &FsPath, game: &str) -> Option<String> {
    let p = path(games_dir, game);
    let m = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
    let stamp = (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len());
    let mut h = hashes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, l, v)) = h.get(&p)
        && (*t, *l) == stamp
    {
        return Some(v.clone());
    }
    let bytes = std::fs::read(&p).ok()?;
    let v = hex::encode(&Sha256::digest(&bytes)[..8]);
    h.insert(p, (stamp.0, stamp.1, v.clone()));
    Some(v)
}

/// Set `tile` on a served descriptor (or each of a list) from the files,
/// dropping whatever a descriptor file said.
pub fn annotate(games_dir: &FsPath, v: &mut serde_json::Value) {
    let one = |g: &mut serde_json::Value| {
        let Some(o) = g.as_object_mut() else { return };
        o.remove("tile");
        if let Some(id) = o.get("id").and_then(|i| i.as_str()).map(str::to_string)
            && let Some(h) = hash(games_dir, &id)
        {
            o.insert("tile".into(), h.into());
        }
    };
    match v {
        serde_json::Value::Array(list) => list.iter_mut().for_each(one),
        g => one(g),
    }
}

/// `GET /api/v1/games/{game}/tile`.
pub async fn get(State(state): State<AppState>, Path(game): Path<String>) -> Result<Response, ApiError> {
    let key = state.game(&game)?.id;
    let bytes = tokio::fs::read(path(&state.cfg.games_dir, &key)).await.map_err(|_| ApiError::not_found("no tile"))?;
    let ct = content_type(&bytes).ok_or_else(|| ApiError::not_found("no tile"))?;
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "public, max-age=3600")], bytes).into_response())
}
