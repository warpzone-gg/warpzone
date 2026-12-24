//! Game files from one of a player's devices to another.
//!
//! A device that found the player's own copy of a game's files (a `[[data]]`
//! source) offers it here; the other devices of the same account see the
//! offer and fetch the files straight from that device over the local
//! network, encrypted with the offer's key. The server never sees the files:
//! it keeps offers in memory only (like rooms and presence), shows them to the
//! account that made them and nobody else, and forgets them after
//! [`TTL`] unless the sender renews them.
//!
//! A device that received files earlier and misses some the game's
//! descriptor copies now posts a *want* (2026-12-13); the account's other
//! devices that have the files offer them again by themselves.

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{Path, Query, State};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use warpzone_protocol::api::{TransferOffer, TransferWant};

/// How long an offer stands without being renewed (senders renew every minute).
pub const TTL: Duration = Duration::from_secs(5 * 60);
/// Offers one account may have at a time.
const MAX_PER_ACCOUNT: usize = 8;
/// How long a want stands without being renewed.
pub const WANT_TTL: Duration = Duration::from_secs(24 * 3600);
/// Wants one account may have at a time.
const MAX_WANTS: usize = 16;

struct Want {
    want: TransferWant,
    from: String,
    expires: Instant,
}

struct Entry {
    offer: TransferOffer,
    /// The device key that made it (it does not see its own offers).
    from: String,
    expires: Instant,
}

#[derive(Default)]
pub struct Transfers {
    by_account: HashMap<i64, Vec<Entry>>,
    wants: HashMap<i64, Vec<Want>>,
}

impl Transfers {
    pub fn sweep(&mut self) {
        let now = Instant::now();
        self.by_account.retain(|_, v| {
            v.retain(|e| e.expires > now);
            !v.is_empty()
        });
        self.wants.retain(|_, v| {
            v.retain(|w| w.expires > now);
            !v.is_empty()
        });
    }
}

fn hex_len(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn check(id: &str, o: &TransferOffer) -> Result<(), ApiError> {
    if !(16..=64).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(ApiError::bad("the offer id is 16 to 64 letters, digits, - or _"));
    }
    if o.kind != "file" && o.kind != "zip" {
        return Err(ApiError::bad("kind is \"file\" or \"zip\""));
    }
    let bad_name = o.name.is_empty()
        || o.name.chars().count() > 200
        || o.name.starts_with('.')
        || o.name.chars().any(|c| c == '/' || c == '\\' || c == ':' || c.is_control());
    if bad_name {
        return Err(ApiError::bad("name must be a plain file name"));
    }
    if !hex_len(&o.sha256, 64) || !hex_len(&o.key, 64) {
        return Err(ApiError::bad("sha256 and key are 64 hex digits"));
    }
    if o.addrs.is_empty() || o.addrs.len() > 8 || o.addrs.iter().any(|a| a.parse::<SocketAddr>().is_err()) {
        return Err(ApiError::bad("addrs: 1 to 8 ip:port"));
    }
    if o.label.chars().count() > 200 || o.device.chars().count() > warpzone_protocol::sync::MAX_DEVICE_CHARS {
        return Err(ApiError::bad("label or device name too long"));
    }
    Ok(())
}

/// `PUT /transfers/{id}`: make or renew an offer.
pub async fn put(State(state): State<AppState>, auth: Auth, Path(id): Path<String>, Json(mut offer): Json<TransferOffer>) -> ApiResult<TransferOffer> {
    let acc = auth.account()?;
    state.limiter.check(&format!("transfer:{}", acc.id), 120, Duration::from_secs(3600))?;
    check(&id, &offer)?;
    let desc = state.game(&offer.game)?;
    if !desc.data.iter().any(|d| d.id == offer.data) {
        return Err(ApiError::bad(format!("{} needs no game files called {}", offer.game, offer.data)));
    }
    if offer.label.is_empty() {
        offer.label = desc.data.iter().find(|d| d.id == offer.data).map(|d| d.label.to_string()).unwrap_or_default();
    }
    offer.id = id;
    offer.expires_in = TTL.as_secs();
    let mut t = state.transfers.lock().unwrap();
    t.sweep();
    let list = t.by_account.entry(acc.id).or_default();
    if let Some(e) = list.iter_mut().find(|e| e.offer.id == offer.id) {
        if e.from != auth.key {
            return Err(ApiError::forbidden("another device made this offer"));
        }
        e.offer = offer.clone();
        e.expires = Instant::now() + TTL;
    } else {
        // A new offer of the same files from the same device replaces the old
        // one (a sender that was killed and started again).
        list.retain(|e| !(e.from == auth.key && e.offer.game == offer.game && e.offer.data == offer.data));
        if list.len() >= MAX_PER_ACCOUNT {
            return Err(ApiError::bad(format!("at most {MAX_PER_ACCOUNT} offers at a time: stop one first")));
        }
        list.push(Entry { offer: offer.clone(), from: auth.key.clone(), expires: Instant::now() + TTL });
    }
    Ok(Json(offer))
}

#[derive(serde::Deserialize)]
pub struct ListQuery {
    game: Option<String>,
}

/// `GET /transfers[?game=]`: what the account's other devices offer.
pub async fn list(State(state): State<AppState>, auth: Auth, Query(q): Query<ListQuery>) -> ApiResult<Vec<TransferOffer>> {
    let acc = auth.account()?;
    let mut t = state.transfers.lock().unwrap();
    t.sweep();
    let now = Instant::now();
    let v = t
        .by_account
        .get(&acc.id)
        .map(|l| {
            l.iter()
                .filter(|e| e.from != auth.key && q.game.as_ref().is_none_or(|g| *g == e.offer.game))
                .map(|e| TransferOffer { expires_in: e.expires.saturating_duration_since(now).as_secs(), ..e.offer.clone() })
                .collect()
        })
        .unwrap_or_default();
    Ok(Json(v))
}

/// `DELETE /transfers/{id}`: the sender stops offering.
pub async fn delete(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?;
    let mut t = state.transfers.lock().unwrap();
    let removed = t.by_account.get_mut(&acc.id).map(|l| {
        let n = l.len();
        l.retain(|e| !(e.offer.id == id && e.from == auth.key));
        n != l.len()
    });
    if removed != Some(true) {
        return Err(ApiError::not_found("no such offer from this device"));
    }
    Ok(Json(serde_json::json!({ "removed": id })))
}

/// `PUT /transfers/wants/{game}/{data}`: this device misses files of a
/// requirement it received before; made or renewed.
pub async fn want(
    State(state): State<AppState>,
    auth: Auth,
    Path((game, data)): Path<(String, String)>,
    Json(mut w): Json<TransferWant>,
) -> ApiResult<TransferWant> {
    let acc = auth.account()?;
    state.limiter.check(&format!("transfer-want:{}", acc.id), 120, Duration::from_secs(3600))?;
    let desc = state.game(&game)?;
    if !desc.data.iter().any(|d| d.id == data) {
        return Err(ApiError::bad(format!("{game} needs no game files called {data}")));
    }
    if w.missing.len() > 32 || w.missing.iter().any(|m| m.chars().count() > 200) {
        return Err(ApiError::bad("missing: at most 32 lines of 200 characters"));
    }
    if w.device.chars().count() > warpzone_protocol::sync::MAX_DEVICE_CHARS {
        return Err(ApiError::bad("device name too long"));
    }
    w.game = game;
    w.data = data;
    w.expires_in = WANT_TTL.as_secs();
    let mut t = state.transfers.lock().unwrap();
    t.sweep();
    let list = t.wants.entry(acc.id).or_default();
    list.retain(|e| !(e.from == auth.key && e.want.game == w.game && e.want.data == w.data));
    if list.len() >= MAX_WANTS {
        return Err(ApiError::bad(format!("at most {MAX_WANTS} wants at a time")));
    }
    list.push(Want { want: w.clone(), from: auth.key.clone(), expires: Instant::now() + WANT_TTL });
    Ok(Json(w))
}

/// `GET /transfers/wants`: what the account's other devices miss.
pub async fn wants(State(state): State<AppState>, auth: Auth) -> ApiResult<Vec<TransferWant>> {
    let acc = auth.account()?;
    let mut t = state.transfers.lock().unwrap();
    t.sweep();
    let now = Instant::now();
    let v = t
        .wants
        .get(&acc.id)
        .map(|l| {
            l.iter()
                .filter(|e| e.from != auth.key)
                .map(|e| TransferWant { expires_in: e.expires.saturating_duration_since(now).as_secs(), ..e.want.clone() })
                .collect()
        })
        .unwrap_or_default();
    Ok(Json(v))
}

/// `DELETE /transfers/wants/{game}/{data}`: this device has the files now.
pub async fn unwant(State(state): State<AppState>, auth: Auth, Path((game, data)): Path<(String, String)>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?;
    let mut t = state.transfers.lock().unwrap();
    if let Some(l) = t.wants.get_mut(&acc.id) {
        l.retain(|e| !(e.from == auth.key && e.want.game == game && e.want.data == data));
    }
    Ok(Json(serde_json::json!({ "removed": format!("{game}/{data}") })))
}

/// Account deletion: its offers and wants go too.
pub fn purge_account(state: &AppState, account: i64) {
    let mut t = state.transfers.lock().unwrap();
    t.by_account.remove(&account);
    t.wants.remove(&account);
}

/// A device removed from an account: its offers and wants go.
pub fn purge_key(state: &AppState, account: i64, key: &str) {
    let mut t = state.transfers.lock().unwrap();
    if let Some(l) = t.by_account.get_mut(&account) {
        l.retain(|e| e.from != key);
    }
    if let Some(l) = t.wants.get_mut(&account) {
        l.retain(|e| e.from != key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> TransferOffer {
        TransferOffer {
            id: String::new(),
            game: "g".into(),
            data: "rom".into(),
            label: String::new(),
            name: "game.gb".into(),
            kind: "file".into(),
            size: 3,
            sha256: "a".repeat(64),
            addrs: vec!["192.168.1.5:40000".into()],
            key: "b".repeat(64),
            device: "deck".into(),
            expires_in: 0,
        }
    }

    #[test]
    fn checks_offers() {
        let id = "abcdefghijklmnop";
        assert!(check(id, &offer()).is_ok());
        assert!(check("short", &offer()).is_err());
        assert!(check(id, &TransferOffer { name: "../x".into(), ..offer() }).is_err());
        assert!(check(id, &TransferOffer { name: ".hidden".into(), ..offer() }).is_err());
        assert!(check(id, &TransferOffer { kind: "tar".into(), ..offer() }).is_err());
        assert!(check(id, &TransferOffer { addrs: vec!["nope".into()], ..offer() }).is_err());
        assert!(check(id, &TransferOffer { addrs: vec![], ..offer() }).is_err());
        assert!(check(id, &TransferOffer { key: "zz".into(), ..offer() }).is_err());
        assert!(check(id, &TransferOffer { addrs: vec!["[fe80::1]:5".into()], ..offer() }).is_ok());
    }
}
