//! Federation: what Warpzone servers exchange, and the signed list of known
//! servers every client and server starts from. Design: `docs/federation.md`.
//!
//! * [`ServerDescriptor`] — a server's self-signed description (key, URL,
//!   UDP endpoints). Self-signed proves nothing about the URL; servers verify
//!   that by fetching the URL themselves ("dial-back").
//! * [`GuestAssertion`] — a home server vouches for one of its players
//!   towards one other server, which then creates the guest `name@home`.
//! * [`code_lookup_message`] — the bytes a server signs to ask a peer for a
//!   join code.
//! * [`KnownServers`] — `known_servers.json`, minisign-signed, compiled in.
//! * [`minisign`] — key generation and (legacy mode) signing compatible with
//!   minisign, so the owner does not need extra tools.
//!
//! All tokens use the ticket format: `base64url(json) "." base64url(sig)`, the
//! signature over a domain string followed by the JSON bytes, so a signature
//! made for one purpose is never valid for another.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ticket::parse_key;

const DESCRIPTOR_DOMAIN: &[u8] = b"warpzone-server-v1\n";
const ASSERTION_DOMAIN: &[u8] = b"warpzone-assert-v1\n";

/// How long a descriptor stays valid after it was signed. Servers re-sign
/// theirs every hour.
pub const DESCRIPTOR_TTL: i64 = 7 * 86_400;
/// How long a guest assertion is valid: just long enough to log in.
pub const ASSERTION_TTL: i64 = 300;
/// Accepted clock difference between servers (descriptors from the future,
/// code lookup timestamps).
pub const CLOCK_SKEW: i64 = 300;
/// Longest token accepted anywhere (descriptors and assertions are < 1 KiB).
pub const MAX_TOKEN: usize = 4096;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FedError {
    #[error("malformed token")]
    Malformed,
    #[error("signature is not valid")]
    BadSignature,
    #[error("token has expired")]
    Expired,
    #[error("{0}")]
    Invalid(String),
}

fn sign_token<T: Serialize>(domain: &[u8], claims: &T, key: &SigningKey) -> String {
    let json = serde_json::to_vec(claims).expect("claims serialise");
    let mut msg = domain.to_vec();
    msg.extend_from_slice(&json);
    format!("{}.{}", B64.encode(&json), B64.encode(key.sign(&msg).to_bytes()))
}

/// The claims of a token, unchecked.
pub fn peek<T: DeserializeOwned>(token: &str) -> Option<T> {
    if token.len() > MAX_TOKEN {
        return None;
    }
    let body = token.split_once('.')?.0;
    serde_json::from_slice(&B64.decode(body).ok()?).ok()
}

fn open_token<T: DeserializeOwned>(domain: &[u8], token: &str, key: &VerifyingKey) -> Result<T, FedError> {
    if token.len() > MAX_TOKEN {
        return Err(FedError::Malformed);
    }
    let (body, sig) = token.split_once('.').ok_or(FedError::Malformed)?;
    let json = B64.decode(body).map_err(|_| FedError::Malformed)?;
    let sig: [u8; 64] = B64.decode(sig).ok().and_then(|s| s.try_into().ok()).ok_or(FedError::Malformed)?;
    let mut msg = domain.to_vec();
    msg.extend_from_slice(&json);
    key.verify(&msg, &Signature::from_bytes(&sig)).map_err(|_| FedError::BadSignature)?;
    serde_json::from_slice(&json).map_err(|_| FedError::Malformed)
}

// ---------------------------------------------------------------- descriptors

/// A server describing itself. `key` is the server key (hex) that also signs
/// its join tickets; `url` its `public_url`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ServerDescriptor {
    pub v: u8,
    pub key: String,
    pub url: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub udp: Vec<String>,
    /// `rooms`, `codes`, `guests`.
    #[serde(default)]
    pub features: Vec<String>,
    pub issued: i64,
    pub expires: i64,
}

impl ServerDescriptor {
    pub fn sign(&self, key: &SigningKey) -> String {
        sign_token(DESCRIPTOR_DOMAIN, self, key)
    }

    /// Check that the token is signed by the key it names, is current, and
    /// is well-formed. Says nothing about whether `url` belongs to that key:
    /// that takes a dial-back.
    pub fn verify(token: &str, now: i64) -> Result<ServerDescriptor, FedError> {
        let claimed: ServerDescriptor = peek(token).ok_or(FedError::Malformed)?;
        let vk = parse_key(&claimed.key).ok_or(FedError::Malformed)?;
        let d: ServerDescriptor = open_token(DESCRIPTOR_DOMAIN, token, &vk)?;
        if d.v != 1 {
            return Err(FedError::Invalid(format!("descriptor version {}", d.v)));
        }
        if d.expires < now {
            return Err(FedError::Expired);
        }
        // Saturating: hostile times must not wrap around into "valid".
        if d.issued > now.saturating_add(CLOCK_SKEW) || d.expires.saturating_sub(d.issued) > DESCRIPTOR_TTL + CLOCK_SKEW {
            return Err(FedError::Invalid("descriptor times are off".into()));
        }
        if !is_origin(&d.url) {
            return Err(FedError::Invalid("descriptor url is not a normalised origin".into()));
        }
        if d.name.len() > 64 || d.version.len() > 40 || d.udp.len() > 4 || d.udp.iter().any(|u| u.len() > 64) || d.features.len() > 16 {
            return Err(FedError::Invalid("descriptor fields too long".into()));
        }
        Ok(d)
    }

    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }
}

// ---------------------------------------------------------------- guest assertions

/// "The holder of device key `key` is my player `username` (account
/// `account`)", signed by the home server for one `audience` server.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GuestAssertion {
    pub v: u8,
    pub key: String,
    pub account: i64,
    pub username: String,
    pub home: String,
    pub home_key: String,
    pub audience: String,
    pub issued: i64,
    pub expires: i64,
}

impl GuestAssertion {
    pub fn sign(&self, home_key: &SigningKey) -> String {
        sign_token(ASSERTION_DOMAIN, self, home_key)
    }

    /// Verify with the key of the server named in `home_key` (the caller
    /// checks separately that this key really is `home`'s).
    pub fn verify(token: &str, now: i64) -> Result<GuestAssertion, FedError> {
        let claimed: GuestAssertion = peek(token).ok_or(FedError::Malformed)?;
        let vk = parse_key(&claimed.home_key).ok_or(FedError::Malformed)?;
        let a: GuestAssertion = open_token(ASSERTION_DOMAIN, token, &vk)?;
        if a.v != 1 {
            return Err(FedError::Invalid(format!("assertion version {}", a.v)));
        }
        if a.expires < now {
            return Err(FedError::Expired);
        }
        if a.issued > now.saturating_add(CLOCK_SKEW) || a.expires.saturating_sub(a.issued) > ASSERTION_TTL {
            return Err(FedError::Invalid("assertion times are off".into()));
        }
        if !crate::names::valid_username(&a.username) {
            return Err(FedError::Invalid("not a username".into()));
        }
        if parse_key(&a.key).is_none() || parse_key(&a.audience).is_none() {
            return Err(FedError::Invalid("bad key".into()));
        }
        if !is_origin(&a.home) {
            return Err(FedError::Invalid("home url is not a normalised origin".into()));
        }
        Ok(a)
    }
}

/// The bytes server `from` signs to ask server `to` (both keys hex) which
/// room has `code`.
pub fn code_lookup_message(to: &str, code: &str, ts: i64) -> Vec<u8> {
    format!("warpzone-fed-code-v1\n{to}\n{code}\n{ts}").into_bytes()
}

// ---------------------------------------------------------------- HTTP bodies

/// `GET /api/v1/federation/self`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SelfResponse {
    pub descriptor: String,
}

/// A server one knows, as passed on in gossip.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PeerEntry {
    /// Its signed descriptor.
    pub descriptor: String,
    /// When the server passing it on last reached it (Unix seconds).
    pub last_ok: i64,
}

/// `GET /api/v1/federation/servers` and the answer to an exchange.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ServersResponse {
    #[serde(rename = "self")]
    pub me: String,
    pub servers: Vec<PeerEntry>,
}

/// `POST /api/v1/federation/exchange`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Exchange {
    pub descriptor: String,
    #[serde(default)]
    pub servers: Vec<PeerEntry>,
}

/// `POST /api/v1/federation/code` (server to server).
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CodeLookup {
    pub from: String,
    pub to: String,
    pub code: String,
    pub ts: i64,
    /// Hex Ed25519 signature by `from` over [`code_lookup_message`].
    pub sig: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CodeFound {
    pub room: String,
}

/// A room somewhere: `server` is its server's URL.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RoomRef {
    pub server: String,
    pub room: String,
}

/// `GET /api/v1/federation/resolve?code=`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ResolveResponse {
    pub matches: Vec<RoomRef>,
}

/// `POST /api/v1/federation/assert`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AssertRequest {
    /// Key of the server the assertion is for.
    pub audience: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AssertResponse {
    pub assertion: String,
}

/// `POST /api/v1/federation/guest`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct GuestRequest {
    pub assertion: String,
}

// ---------------------------------------------------------------- URLs and room refs

/// Normalise a server URL: `http(s)://host[:port][/path]`, scheme and host
/// lower-case, no trailing slash, no user info, query or fragment. `None` for
/// anything else.
pub fn normalize_url(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    if rest.contains(['?', '#', '@', '\\']) || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].trim_end_matches('/')),
        None => (rest, ""),
    };
    let auth = auth.to_ascii_lowercase();
    if !valid_authority(&auth) || path.contains("//") || path.split('/').any(|seg| seg == ".." || seg == ".") || url.len() > 200 {
        return None;
    }
    Some(format!("{scheme}://{auth}{path}"))
}

/// Whether `url` is a normalised origin, `scheme://host[:port]` without a
/// path. Federated servers are identified by their origin: guest names,
/// invites and room references carry only `host[:port]`, so two servers on
/// one host under different paths must not both be able to join.
pub fn is_origin(url: &str) -> bool {
    normalize_url(url).as_deref() == Some(url) && url.split_once("://").is_some_and(|(_, rest)| !rest.contains('/'))
}

/// `host[:port]` of a URL (lower-case).
pub fn authority(url: &str) -> Option<String> {
    let n = normalize_url(url)?;
    let rest = n.split_once("://")?.1;
    Some(rest.split('/').next().unwrap_or(rest).to_string())
}

/// The host of an authority, without port and brackets (`[::1]:80` → `::1`).
pub fn authority_host(auth: &str) -> &str {
    if let Some(r) = auth.strip_prefix('[') {
        return r.split(']').next().unwrap_or(r);
    }
    auth.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(auth, |(h, _)| h)
}

/// `host[:port]`: a DNS name, an IPv4 address or a bracketed IPv6 address,
/// optionally with a port.
pub fn valid_authority(auth: &str) -> bool {
    if auth.is_empty() || auth.len() > 260 {
        return false;
    }
    let (host, port) = if let Some(r) = auth.strip_prefix('[') {
        let Some((h, rest)) = r.split_once(']') else { return false };
        if h.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        let port = match rest.strip_prefix(':') {
            Some(p) => Some(p),
            None if rest.is_empty() => None,
            None => return false,
        };
        (None, port)
    } else {
        match auth.rsplit_once(':') {
            Some((h, p)) => (Some(h), Some(p)),
            None => (Some(auth), None),
        }
    };
    if let Some(p) = port
        && (p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u32>().map_or(true, |n| n == 0 || n > 65535))
    {
        return false;
    }
    match host {
        None => true,
        Some(h) => {
            !h.is_empty()
                && h.len() <= 253
                && h.split('.').all(|l| {
                    !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        }
    }
}

/// Room ids: 1–16 ASCII letters and digits (servers make 10 lower-case ones).
pub fn valid_room_id(id: &str) -> bool {
    (1..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// `room` or `server/room` (server = `host[:port]`) → (server, room).
pub fn parse_room_ref(s: &str) -> Option<(Option<String>, String)> {
    let s = s.trim().trim_end_matches('/');
    match s.rsplit_once('/') {
        Some((server, room)) => {
            let server = server.to_ascii_lowercase();
            (valid_authority(&server) && valid_room_id(room)).then(|| (Some(server), room.to_string()))
        }
        None => valid_room_id(s).then(|| (None, s.to_string())),
    }
}

/// `CODE` or `CODE@server` → (normalised code, server).
pub fn parse_code_ref(s: &str) -> (String, Option<String>) {
    match s.trim().split_once('@') {
        Some((code, server)) if valid_authority(&server.trim().to_ascii_lowercase()) => {
            (crate::names::normalize_code(code), Some(server.trim().to_ascii_lowercase()))
        }
        _ => (crate::names::normalize_code(s), None),
    }
}

// ---------------------------------------------------------------- known_servers.json

/// `known_servers.json` — see `docs/federation.md`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KnownServers {
    pub v: u8,
    /// Grows with every signed edition; clients never accept a lower one.
    pub serial: u64,
    #[serde(default)]
    pub updated: String,
    pub servers: Vec<KnownServer>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KnownServer {
    pub url: String,
    #[serde(default)]
    pub name: String,
    /// Old URLs of this server (it moved): clients configured with one of
    /// them use `url`.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Pinned server key (hex), if any.
    #[serde(default)]
    pub key: Option<String>,
}

impl KnownServers {
    /// The entry whose URL or alias is `url_or_authority` (a URL, or a bare
    /// `host[:port]`).
    pub fn find(&self, url_or_authority: &str) -> Option<&KnownServer> {
        let want_url = normalize_url(url_or_authority);
        let want_auth = want_url.as_deref().and_then(authority).unwrap_or_else(|| url_or_authority.trim().to_ascii_lowercase());
        self.servers.iter().find(|s| {
            std::iter::once(&s.url).chain(s.aliases.iter()).any(|u| match &want_url {
                Some(w) => normalize_url(u).as_ref() == Some(w),
                None => authority(u).as_deref() == Some(want_auth.as_str()),
            })
        })
    }

    /// The current URL of a server that may have moved (`url` itself if the
    /// list does not know it).
    pub fn current_url(&self, url: &str) -> String {
        self.find(url).map(|s| s.url.clone()).unwrap_or_else(|| url.trim_end_matches('/').to_string())
    }

    fn check(&self) -> Result<(), FedError> {
        if self.v != 1 {
            return Err(FedError::Invalid(format!("known_servers version {}", self.v)));
        }
        for s in &self.servers {
            for u in std::iter::once(&s.url).chain(s.aliases.iter()) {
                if normalize_url(u).is_none() {
                    return Err(FedError::Invalid(format!("bad url {u}")));
                }
            }
            if s.key.as_deref().is_some_and(|k| parse_key(k).is_none()) {
                return Err(FedError::Invalid(format!("bad key for {}", s.url)));
            }
        }
        Ok(())
    }
}

/// The list in the repository root, compiled in.
pub const KNOWN_SERVERS_JSON: &str = include_str!("../../../known_servers.json");
/// Its minisign signature.
pub const KNOWN_SERVERS_SIG: &str = include_str!("../../../known_servers.json.minisig");
/// The minisign public key (file contents) every edition must be signed with.
pub const KNOWN_SERVERS_PUBKEY: &str = include_str!("../../../known_servers.pub");
/// The development key (its secret half is public, in `dev/`). While it is
/// the trusted key, clients must not accept downloaded editions.
pub const DEV_KNOWN_SERVERS_PUBKEY: &str = include_str!("../../../dev/known-servers-dev.pub");

/// Whether the compiled-in trusted key is still the development key.
pub fn trusted_key_is_dev() -> bool {
    minisign::key_line(KNOWN_SERVERS_PUBKEY) == minisign::key_line(DEV_KNOWN_SERVERS_PUBKEY)
}

/// Verify an edition of `known_servers.json` against a minisign public key
/// (the `.pub` file contents or just its base64 line).
pub fn verify_known_servers(json: &[u8], sig: &str, pubkey: &str) -> Result<KnownServers, FedError> {
    let pk = minisign_verify::PublicKey::from_base64(minisign::key_line(pubkey)).map_err(|e| FedError::Invalid(format!("public key: {e}")))?;
    let s = minisign_verify::Signature::decode(sig).map_err(|_| FedError::Malformed)?;
    pk.verify(json, &s, true).map_err(|_| FedError::BadSignature)?;
    let k: KnownServers = serde_json::from_slice(json).map_err(|e| FedError::Invalid(format!("known_servers.json: {e}")))?;
    k.check()?;
    Ok(k)
}

/// The compiled-in list (verified; a broken build falls back to an empty list
/// and the tests fail).
pub fn embedded_known_servers() -> KnownServers {
    verify_known_servers(KNOWN_SERVERS_JSON.as_bytes(), KNOWN_SERVERS_SIG, KNOWN_SERVERS_PUBKEY).unwrap_or(KnownServers {
        v: 1,
        serial: 0,
        updated: String::new(),
        servers: Vec::new(),
    })
}

/// minisign-compatible keys and signatures.
///
/// Signatures are minisign's legacy mode (`Ed`: Ed25519 over the file
/// itself), which `minisign -V` and every minisign library verify; files are
/// small, so the prehashed mode buys nothing. The secret key file is this
/// crate's own unencrypted format (`minisign -G` keys are password-protected
/// and need scrypt): keep it offline.
pub mod minisign {
    use super::*;
    use base64::engine::general_purpose::STANDARD;

    const ALG: &[u8; 2] = b"Ed";

    /// The base64 line of a public key file (or the line itself).
    pub fn key_line(pubkey: &str) -> &str {
        pubkey.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("untrusted comment:")).unwrap_or("")
    }

    /// A new key pair: (secret key file, public key file).
    pub fn keygen(seed: [u8; 32], key_id: [u8; 8]) -> (String, String) {
        let pk = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
        let mut sk_bin = ALG.to_vec();
        sk_bin.extend_from_slice(&key_id);
        sk_bin.extend_from_slice(&seed);
        let mut pk_bin = ALG.to_vec();
        pk_bin.extend_from_slice(&key_id);
        pk_bin.extend_from_slice(&pk);
        let id = hex::encode_upper(key_id.iter().rev().copied().collect::<Vec<u8>>());
        (
            format!("untrusted comment: warpzone known-servers secret key {id} (unencrypted, keep offline)\n{}\n", STANDARD.encode(sk_bin)),
            format!("untrusted comment: minisign public key {id}\n{}\n", STANDARD.encode(pk_bin)),
        )
    }

    /// Sign `data` with a secret key file from [`keygen`]; returns the
    /// `.minisig` file.
    pub fn sign(secret_file: &str, data: &[u8], trusted_comment: &str) -> Result<String, FedError> {
        let bin = STANDARD.decode(key_line(secret_file)).map_err(|_| FedError::Malformed)?;
        if bin.len() != 42 || &bin[..2] != ALG {
            return Err(FedError::Malformed);
        }
        let key_id = &bin[2..10];
        let seed: [u8; 32] = bin[10..42].try_into().expect("32 bytes");
        let sk = SigningKey::from_bytes(&seed);
        let sig = sk.sign(data).to_bytes();
        let trusted = trusted_comment.replace(['\n', '\r'], " ");
        let mut global = sig.to_vec();
        global.extend_from_slice(trusted.as_bytes());
        let global_sig = sk.sign(&global).to_bytes();
        let mut sig_bin = ALG.to_vec();
        sig_bin.extend_from_slice(key_id);
        sig_bin.extend_from_slice(&sig);
        Ok(format!(
            "untrusted comment: signature from warpzone known-servers secret key\n{}\ntrusted comment: {trusted}\n{}\n",
            STANDARD.encode(sig_bin),
            STANDARD.encode(global_sig)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> SigningKey {
        SigningKey::from_bytes(&[n; 32])
    }

    fn descriptor(k: &SigningKey, url: &str, now: i64) -> ServerDescriptor {
        ServerDescriptor {
            v: 1,
            key: hex::encode(k.verifying_key().to_bytes()),
            url: url.into(),
            name: "B".into(),
            version: "0.1.12".into(),
            udp: vec!["b.example:3478".into()],
            features: vec!["rooms".into()],
            issued: now,
            expires: now + DESCRIPTOR_TTL,
        }
    }

    #[test]
    fn descriptors_are_self_signed() {
        let k = key(1);
        let d = descriptor(&k, "https://b.example", 1000);
        let t = d.sign(&k);
        assert_eq!(ServerDescriptor::verify(&t, 1000).unwrap(), d);
        assert_eq!(ServerDescriptor::verify(&t, 1000 + DESCRIPTOR_TTL + 1), Err(FedError::Expired));
        // Somebody else's key cannot sign a descriptor naming this key.
        let forged = d.sign(&key(2));
        assert_eq!(ServerDescriptor::verify(&forged, 1000), Err(FedError::BadSignature));
        // A descriptor claiming a key it does not hold.
        let mut other = d.clone();
        other.key = hex::encode(key(3).verifying_key().to_bytes());
        assert_eq!(ServerDescriptor::verify(&other.sign(&k), 1000), Err(FedError::BadSignature));
        // Not normalised, from the future, too long.
        assert!(ServerDescriptor::verify(&descriptor(&k, "https://B.example/", 1000).sign(&k), 1000).is_err());
        assert!(ServerDescriptor::verify(&descriptor(&k, "https://b.example", 5000).sign(&k), 1000).is_err());
        let mut long = descriptor(&k, "https://b.example", 1000);
        long.expires += 30 * 86_400;
        assert!(ServerDescriptor::verify(&long.sign(&k), 1000).is_err());
        let mut wrap = descriptor(&k, "https://b.example", 1000);
        (wrap.issued, wrap.expires) = (i64::MIN + 5, i64::MAX);
        assert!(ServerDescriptor::verify(&wrap.sign(&k), 1000).is_err(), "times that would wrap around");
        assert!(ServerDescriptor::verify(&descriptor(&k, "https://b.example/~mallory", 1000).sign(&k), 1000).is_err(), "origins only");
        assert_eq!(ServerDescriptor::verify(&"x".repeat(MAX_TOKEN + 1), 1000), Err(FedError::Malformed));
    }

    #[test]
    fn assertions() {
        let home = key(1);
        let a = GuestAssertion {
            v: 1,
            key: hex::encode(key(9).verifying_key().to_bytes()),
            account: 7,
            username: "alice".into(),
            home: "https://a.example".into(),
            home_key: hex::encode(home.verifying_key().to_bytes()),
            audience: hex::encode(key(2).verifying_key().to_bytes()),
            issued: 100,
            expires: 100 + ASSERTION_TTL,
        };
        assert_eq!(GuestAssertion::verify(&a.sign(&home), 150).unwrap(), a);
        assert_eq!(GuestAssertion::verify(&a.sign(&home), 100 + ASSERTION_TTL + 1), Err(FedError::Expired));
        assert_eq!(GuestAssertion::verify(&a.sign(&key(5)), 150), Err(FedError::BadSignature));
        // A descriptor signature is never an assertion signature.
        let d = descriptor(&home, "https://a.example", 100).sign(&home);
        assert!(GuestAssertion::verify(&d, 150).is_err());
        let mut bad = a.clone();
        bad.username = "eve@b.example".into();
        assert!(GuestAssertion::verify(&bad.sign(&home), 150).is_err(), "home servers vouch for plain usernames only");
        let mut long = a.clone();
        long.expires = long.issued + 86_400;
        assert!(GuestAssertion::verify(&long.sign(&home), 150).is_err());
        let mut wrap = a.clone();
        (wrap.issued, wrap.expires) = (i64::MIN + 5, i64::MAX);
        assert!(GuestAssertion::verify(&wrap.sign(&home), 150).is_err());
        assert!(is_origin("https://a.example:8443") && !is_origin("https://a.example/x") && !is_origin("https://A.example"));
    }

    #[test]
    fn urls() {
        assert_eq!(normalize_url("HTTPS://Warpzone.GG/").as_deref(), Some("https://warpzone.gg"));
        assert_eq!(normalize_url("http://127.0.0.1:3181").as_deref(), Some("http://127.0.0.1:3181"));
        assert_eq!(normalize_url("https://example.org/wz/").as_deref(), Some("https://example.org/wz"));
        assert_eq!(normalize_url("https://[::1]:8080").as_deref(), Some("https://[::1]:8080"));
        for bad in [
            "ftp://x.org",
            "https://user@x.org",
            "https://x.org?q",
            "https://x.org#f",
            "https://x.org/../y",
            "https://-x.org",
            "https://x.org:0",
            "https://x.org:99999",
            "https://",
            "x.org",
        ] {
            assert_eq!(normalize_url(bad), None, "{bad}");
        }
        assert_eq!(authority("https://example.org:8443/wz").as_deref(), Some("example.org:8443"));
        assert_eq!(authority_host("example.org:8443"), "example.org");
        assert_eq!(authority_host("[::1]:80"), "::1");
        assert_eq!(authority_host("example.org"), "example.org");
    }

    #[test]
    fn room_and_code_refs() {
        assert_eq!(parse_room_ref("abc123"), Some((None, "abc123".into())));
        assert_eq!(parse_room_ref("B.example:3182/abc123"), Some((Some("b.example:3182".into()), "abc123".into())));
        assert_eq!(parse_room_ref("b.example/../x"), None);
        assert_eq!(parse_room_ref("a/b/c"), None);
        assert_eq!(parse_code_ref(" k7qm3x@B.example "), ("K7QM3X".into(), Some("b.example".into())));
        assert_eq!(parse_code_ref("k7q-m3x"), ("K7QM3X".into(), None));
    }

    #[test]
    fn minisign_round_trip_and_known_servers() {
        let (sk, pk) = minisign::keygen([4; 32], [1, 2, 3, 4, 5, 6, 7, 8]);
        let json = br#"{"v":1,"serial":3,"servers":[{"url":"https://a.example","aliases":["https://old.example"]}]}"#;
        let sig = minisign::sign(&sk, json, "timestamp:0\tfile:known_servers.json").unwrap();
        let k = verify_known_servers(json, &sig, &pk).unwrap();
        assert_eq!(k.serial, 3);
        assert_eq!(k.current_url("https://old.example/"), "https://a.example");
        assert_eq!(k.find("old.example").map(|s| s.url.as_str()), Some("https://a.example"));
        assert_eq!(k.current_url("https://other.example"), "https://other.example");
        // Tampered file, other key.
        let mut bad = json.to_vec();
        bad[30] = b'4';
        assert!(verify_known_servers(&bad, &sig, &pk).is_err());
        let (_, other) = minisign::keygen([5; 32], [9; 8]);
        assert!(verify_known_servers(json, &sig, &other).is_err());
    }

    /// The committed file verifies with the committed key (re-sign it after
    /// every edit, see docs/federation.md).
    #[test]
    fn committed_known_servers_verify() {
        let k = verify_known_servers(KNOWN_SERVERS_JSON.as_bytes(), KNOWN_SERVERS_SIG, KNOWN_SERVERS_PUBKEY)
            .expect("known_servers.json is signed with known_servers.pub");
        assert!(!k.servers.is_empty());
        assert_eq!(embedded_known_servers(), k);
    }
}
