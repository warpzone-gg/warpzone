//! Public games and the private beta (2026-12-21).
//!
//! With `public_games` set, a request sees only those games unless it holds
//! the beta key: every other game is missing from the game list, the
//! catalogue, game pages, releases and downloads, rooms, leaderboards, mods,
//! sync and the site, as if it did not exist (404). A request holds the key
//! when
//!
//! * it carries `X-Warpzone-Beta-Key: <key>` (launchers and games where the
//!   player entered it; `warpzone_core::beta`),
//! * it carries the cookie `wz_beta=<key>` (the website's `/beta` page), or
//! * the proxy in front says so with `X-Warpzone-View: private` (the access
//!   path `/k/<key>/` that launchers built before 0.3.77 use), trusted only
//!   with `trust_forwarded_for`.
//!
//! Without `public_games` every request sees everything, as before. Tasks
//! that do not run inside a request (background jobs) see everything too.
//!
//! The level is a task-local, set by [`layer`] around every request, so every
//! handler that looks a game up through [`crate::state::State::game`] or
//! lists games through [`crate::state::State::listed_games`] is covered
//! without passing it around. Publishing with the server's main token lifts a
//! request to the beta ([`grant`]).

use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use sha2::{Digest, Sha256};
use std::cell::Cell;

/// The header launchers and games send the key in.
pub const KEY_HEADER: &str = "x-warpzone-beta-key";
/// The website's cookie.
pub const COOKIE: &str = "wz_beta";

struct Access {
    beta: Cell<bool>,
    /// Came through the proxy's access path (launchers built with the key).
    via_path: bool,
    /// Base URL for links in this answer: `public_url`, or the access path
    /// for a request that came through it.
    base: String,
}

tokio::task_local! {
    static ACCESS: Access;
}

/// Whether this request sees every game. Outside a request: yes.
pub fn beta() -> bool {
    ACCESS.try_with(|a| a.beta.get()).unwrap_or(true)
}

/// Whether this request came through the proxy's access path: a launcher
/// built with the key in its default server, which updates from
/// `[launcher_beta]` when there is one.
pub fn via_path() -> bool {
    ACCESS.try_with(|a| a.via_path).unwrap_or(false)
}

/// Let the rest of this request see every game (the main publish token).
pub fn grant() {
    let _ = ACCESS.try_with(|a| a.beta.set(true));
}

/// Whether `id` is a public game (or every game is).
pub fn is_public(state: &crate::state::State, id: &str) -> bool {
    state.cfg.public_games.as_ref().is_none_or(|l| l.iter().any(|g| g == id))
}

/// Whether this request may see game `id`.
pub fn visible(state: &crate::state::State, id: &str) -> bool {
    beta() || is_public(state, id)
}

/// The base URL for links this request gets: through the access path, the
/// same path, so a launcher that only knows that one can follow them.
pub fn base(state: &crate::state::State) -> String {
    ACCESS.try_with(|a| a.base.clone()).unwrap_or_else(|_| state.cfg.public_url.clone())
}

/// `url` as this request should see it: one that starts with `public_url`
/// starts with [`base`] instead.
pub fn localize(state: &crate::state::State, url: &str) -> String {
    let b = base(state);
    match url.strip_prefix(state.cfg.public_url.as_str()) {
        Some(rest) if b != state.cfg.public_url => format!("{b}{rest}"),
        _ => url.to_string(),
    }
}

/// [`localize`] for every asset of a release.
pub fn localize_release(state: &crate::state::State, mut r: warpzone_protocol::api::ReleaseInfo) -> warpzone_protocol::api::ReleaseInfo {
    for a in r.assets.values_mut() {
        a.url = localize(state, &a.url);
    }
    r
}

/// Equal, in the same time wherever they differ.
pub fn same(a: &str, b: &str) -> bool {
    let (x, y) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    std::hint::black_box(x.iter().zip(y.iter()).fold(0u8, |acc, (p, q)| acc | (p ^ q))) == 0
}

/// The beta key from `beta_key_file` (at least 16 characters, else none).
pub fn read_key(cfg: &crate::config::Config) -> Option<String> {
    let file = cfg.beta_key_file.as_ref()?;
    match std::fs::read_to_string(file) {
        Ok(t) if t.trim().len() >= 16 => Some(t.trim().to_string()),
        Ok(_) => {
            log::error!("{}: shorter than 16 characters; nobody gets into the beta with a key", file.display());
            None
        }
        Err(e) => {
            log::error!("{}: {e}; nobody gets into the beta with a key", file.display());
            None
        }
    }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// Whether `headers` hold the key.
pub fn has_key(state: &crate::state::State, headers: &HeaderMap) -> bool {
    let Some(key) = state.beta_key.read().unwrap().clone() else { return false };
    let given = headers.get(KEY_HEADER).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty());
    let given = given.or_else(|| cookie(headers, COOKIE).map(str::trim));
    given.is_some_and(|g| same(g, &key))
}

/// What the proxy in front says (trusted only with `trust_forwarded_for`).
fn proxy_private(state: &crate::state::State, headers: &HeaderMap) -> bool {
    state.cfg.trust_forwarded_for && headers.get(crate::locale::VIEW_HEADER).is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"private"))
}

/// Around every request: decide what it sees.
pub async fn layer(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let via_path = proxy_private(&state, headers);
    let beta = state.cfg.public_games.is_none() || via_path || has_key(&state, headers);
    let mut base = state.cfg.public_url.clone();
    if via_path && let (Some(prefix), Some(key)) = (&state.cfg.beta_path, state.beta_key.read().unwrap().as_ref()) {
        base = format!("{}{prefix}{key}", state.cfg.public_url.trim_end_matches('/'));
    }
    ACCESS.scope(Access { beta: Cell::new(beta), via_path, base }, next.run(req)).await
}
