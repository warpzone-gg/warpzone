//! Sync of settings, progress and savegames per (account, game): the JSON
//! bodies of `/api/v1/sync/...` (`docs/api.md#sync`) and the limits both
//! sides check.
//!
//! The model: every account has, per game, a small key/value store (JSON
//! values) and a set of named blobs (savegames). Every write bumps a revision
//! counter of that (account, game); a client remembers the revision each value
//! was based on and sends it back as `base_rev`. A write whose base is not the
//! server's current revision of that key is a **conflict**: nothing is
//! overwritten, the server answers with its value and the player decides
//! (`docs/integration.md#sync`). `updated_at` is the client's wall clock of the
//! change, shown to players ("newer progress from Steam Deck, 20 minutes
//! ago"); the revision, not the clock, decides what is current.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Largest JSON value of one key (serialised), bytes.
pub const MAX_VALUE_BYTES: usize = 64 * 1024;
/// Largest sum of key and value sizes of one (account, game), bytes.
pub const MAX_KV_BYTES: usize = 1024 * 1024;
/// Most entries in one `POST .../kv` batch.
pub const MAX_BATCH: usize = 256;
/// Largest `X-Meta` of a blob (JSON), bytes.
pub const MAX_META_BYTES: usize = 4 * 1024;
/// Longest device name stored with a write.
pub const MAX_DEVICE_CHARS: usize = 40;

/// Keys starting with this prefix belong to Warpzone itself.
pub const RESERVED_PREFIX: &str = "_wz.";
/// `{"download": "ask"|"always", "upload": "ask"|"always"}` — the player's
/// answers to the sync prompts, shared by all their machines.
pub const KEY_PREFS: &str = "_wz.prefs";
/// Warp mode: what to resume per set of players (design §4).
pub const KEY_WARP: &str = "_wz.warp";
/// Per-account player settings of this game (colour, race, controls),
/// mirrored from `<home>/accounts/<id>/settings/<game>.json`.
pub const KEY_PLAYER: &str = "_wz.player";

/// A key: 1-128 characters of `A-Z a-z 0-9 . _ - / :`. Keys starting with
/// `_wz.` are Warpzone's ([`RESERVED_PREFIX`]); games use any other.
pub fn valid_key(key: &str) -> bool {
    (1..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
}

/// A blob (savegame) name: 1-64 characters of `A-Z a-z 0-9 . _ -`, not
/// starting with a dot (it becomes a file name on every client).
pub fn valid_blob_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn is_reserved(key: &str) -> bool {
    key.starts_with(RESERVED_PREFIX)
}

/// Checks the shape of the reserved values the server understands. Other
/// keys (and other `_wz.` keys) take any JSON.
pub fn check_value(key: &str, value: &Value) -> Result<(), String> {
    if key == KEY_PREFS && !value.is_null() {
        let o = value.as_object().ok_or("_wz.prefs is an object")?;
        for (k, v) in o {
            if !matches!(k.as_str(), "download" | "upload") {
                return Err(format!("_wz.prefs has no field {k}"));
            }
            if !matches!(v.as_str(), Some("ask" | "always")) {
                return Err(format!("_wz.prefs.{k} is \"ask\" or \"always\""));
            }
        }
    }
    let size = serde_json::to_vec(value).map(|v| v.len()).unwrap_or(usize::MAX);
    if size > MAX_VALUE_BYTES {
        return Err(format!("values are limited to {} KiB", MAX_VALUE_BYTES / 1024));
    }
    Ok(())
}

/// How a player answered "use the newer progress?" / "upload your progress?"
/// once and for all (`_wz.prefs`).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    #[default]
    Ask,
    Always,
}

/// The value of `_wz.prefs`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Prefs {
    #[serde(default)]
    pub download: Ask,
    #[serde(default)]
    pub upload: Ask,
}

/// One stored key.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SyncEntry {
    pub key: String,
    /// `null`: the key was deleted (only reported to `since > 0`).
    pub value: Value,
    /// Revision of the write that set it.
    pub rev: u64,
    /// The writer's clock, Unix seconds.
    pub updated_at: i64,
    /// Name of the device that wrote it ("Steam Deck"), if it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// What a client tells about a savegame (`X-Meta`): shown in the game's
/// load screen next to local saves. Unknown fields are kept.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct BlobMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Seconds played.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playtime: Option<u64>,
    /// Free text: "World 3-2, 87 %".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<String>,
    /// The writer's clock, Unix seconds.
    #[serde(default)]
    pub updated_at: i64,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// One stored blob (savegame).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SyncBlob {
    pub name: String,
    pub sha256: String,
    pub size: u64,
    pub meta: BlobMeta,
    pub rev: u64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// Storage used and allowed, bytes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SyncUsage {
    /// Keys and values of this game.
    pub kv_bytes: u64,
    pub kv_limit: u64,
    /// Blobs of all games of the account.
    pub blob_bytes: u64,
    pub blob_quota: u64,
    /// Largest single blob.
    pub blob_max: u64,
}

/// `GET /api/v1/sync/{game}?since={rev}`
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SyncState {
    pub game: String,
    /// Current revision of this (account, game); 0 = nothing stored yet.
    pub rev: u64,
    /// Entries written after `since` (all live entries for `since = 0`).
    pub entries: Vec<SyncEntry>,
    /// Every blob (the list is always complete).
    pub blobs: Vec<SyncBlob>,
    pub usage: SyncUsage,
}

/// One write of a `POST .../kv` batch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KvWrite {
    pub key: String,
    /// `null` deletes the key.
    pub value: Value,
    /// The revision of this key the client's value is based on; 0 = the
    /// client has never seen the key.
    #[serde(default)]
    pub base_rev: u64,
    #[serde(default)]
    pub updated_at: i64,
    /// Overwrite whatever the server has (the player chose "keep mine").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// `POST /api/v1/sync/{game}/kv`
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct KvBatch {
    pub entries: Vec<KvWrite>,
    /// Name of this device, stored with every write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WriteStatus {
    /// Stored (or the server already had exactly this).
    Ok,
    /// The server has a newer value (in `server`); nothing was changed.
    Conflict,
    /// Invalid or over quota (`message`); dropped.
    Rejected,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KvResult {
    pub key: String,
    pub status: WriteStatus,
    /// The key's revision on the server after the batch.
    pub rev: u64,
    /// For conflicts: what the server has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<SyncEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Response to `POST .../kv`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KvBatchResponse {
    /// Revision of this (account, game) after the batch.
    pub rev: u64,
    pub results: Vec<KvResult>,
}

/// Response to `PUT` and `DELETE .../blobs/{name}`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BlobWriteResponse {
    pub status: WriteStatus,
    /// Revision of this (account, game) afterwards.
    pub rev: u64,
    /// After a PUT: the stored blob. After a conflict: the server's blob
    /// (`None` if it was deleted there).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<SyncBlob>,
}

/// Headers of `PUT .../blobs/{name}`.
pub const HEADER_SHA256: &str = "x-sha256";
pub const HEADER_META: &str = "x-meta";
pub const HEADER_BASE_REV: &str = "x-base-rev";
pub const HEADER_FORCE: &str = "x-force";
pub const HEADER_DEVICE: &str = "x-device";

/// JSON with every non-ASCII character escaped (`é`), so it fits in an
/// HTTP header (`X-Meta`) unchanged.
pub fn ascii_json(v: &Value) -> String {
    let text = v.to_string();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_and_names() {
        assert!(valid_key("progress"));
        assert!(valid_key("_wz.prefs"));
        assert!(valid_key("world/3:best-time_v2"));
        assert!(!valid_key(""));
        assert!(!valid_key("a b"));
        assert!(!valid_key(&"k".repeat(129)));
        assert!(valid_blob_name("slot-1.sav"));
        assert!(!valid_blob_name(".hidden"));
        assert!(!valid_blob_name("../x"));
        assert!(!valid_blob_name("a/b"));
    }

    #[test]
    fn reserved_values() {
        assert!(check_value(KEY_PREFS, &json!({"download": "always"})).is_ok());
        assert!(check_value(KEY_PREFS, &json!({"download": "never"})).is_err());
        assert!(check_value(KEY_PREFS, &json!({"colour": "ask"})).is_err());
        assert!(check_value(KEY_PREFS, &json!(3)).is_err());
        assert!(check_value(KEY_PREFS, &Value::Null).is_ok());
        assert!(check_value("x", &json!("y".repeat(MAX_VALUE_BYTES))).is_err());
        let p: Prefs = serde_json::from_value(json!({"upload": "always"})).unwrap();
        assert_eq!(p, Prefs { download: Ask::Ask, upload: Ask::Always });
    }

    #[test]
    fn ascii_meta() {
        let v = json!({"title": "Höhle 🦀", "n": 1});
        let s = ascii_json(&v);
        assert!(s.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap(), v);
        let m: BlobMeta = serde_json::from_str(r#"{"title":"t","updated_at":5,"slot":2}"#).unwrap();
        assert_eq!(m.extra["slot"], json!(2));
        assert_eq!(serde_json::to_value(&m).unwrap()["slot"], json!(2));
    }
}
