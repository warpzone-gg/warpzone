//! Other Warpzone servers: the signed list of known servers, finding the
//! server of a room, code or invite, and logging in there as a guest.
//! Design: `docs/federation.md`.
//!
//! [`crate::client::Client`] uses all of this by itself (a join of a room on
//! another server moves the session there and back). Programs that call the
//! HTTP API directly, like the launcher, use [`api_for`] and [`locate_code`].

use crate::api::{Api, qs};
use crate::{Error, Result};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use warpzone_protocol::api::Account;
use warpzone_protocol::federation::{
    AssertRequest, AssertResponse, GuestRequest, KNOWN_SERVERS_PUBKEY, ResolveResponse, ServersResponse, embedded_known_servers, verify_known_servers,
};
pub use warpzone_protocol::federation::{
    KnownServer, KnownServers, RoomRef, ServerDescriptor, authority, normalize_url, parse_code_ref, parse_room_ref, trusted_key_is_dev,
};

/// Where the launcher looks for newer editions of the list.
pub const KNOWN_SERVERS_URL: &str = "https://raw.githubusercontent.com/warpzone-gg/warpzone/main/known_servers.json";

static KNOWN: OnceLock<Mutex<KnownServers>> = OnceLock::new();

fn cache_file() -> std::path::PathBuf {
    crate::paths::home().join("known_servers.json")
}

/// The newest verified edition of `known_servers.json`: the compiled-in one,
/// or a newer one cached by [`refresh_known_servers`].
pub fn known_servers() -> KnownServers {
    KNOWN
        .get_or_init(|| {
            let mut k = embedded_known_servers();
            if !trusted_key_is_dev()
                && let (Ok(json), Ok(sig)) = (std::fs::read(cache_file()), std::fs::read_to_string(cache_file().with_extension("json.minisig")))
                && let Ok(c) = verify_known_servers(&json, &sig, KNOWN_SERVERS_PUBKEY)
                && c.serial > k.serial
            {
                k = c;
            }
            Mutex::new(k)
        })
        .lock()
        .unwrap()
        .clone()
}

/// Take a downloaded edition if it is signed with the compiled-in key and
/// newer than what we have. Returns whether it was taken.
pub fn offer_known_servers(json: &[u8], sig: &str) -> Result<bool> {
    if trusted_key_is_dev() {
        // The development key's secret is public: only the compiled-in list counts.
        return Ok(false);
    }
    let k = verify_known_servers(json, sig, KNOWN_SERVERS_PUBKEY).map_err(|e| Error::Other(format!("known_servers.json: {e}")))?;
    if k.serial <= known_servers().serial {
        return Ok(false);
    }
    crate::paths::write_atomic(&cache_file().with_extension("json.minisig"), sig.as_bytes())?;
    crate::paths::write_atomic(&cache_file(), json)?;
    *KNOWN.get().expect("initialised by known_servers()").lock().unwrap() = k;
    Ok(true)
}

/// Look for a newer signed list (at most once a day): in the repository and
/// at the home server. Best effort; for the launcher, not for games.
pub fn refresh_known_servers(home: &Api) -> Result<bool> {
    if trusted_key_is_dev() || !crate::FEDERATION {
        return Ok(false);
    }
    let stamp = crate::paths::home().join("known_servers.checked");
    if std::fs::metadata(&stamp).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(86_400))) {
        return Ok(false);
    }
    let _ = crate::paths::write_atomic(&stamp, b"");
    let mut taken = false;
    for base in [KNOWN_SERVERS_URL.to_string(), format!("{}/known_servers.json", home.base())] {
        let (Ok(json), Ok(sig)) = (home.fetch(&base, 256 * 1024), home.fetch(&format!("{base}.minisig"), 4096)) else { continue };
        let Ok(sig) = String::from_utf8(sig) else { continue };
        taken |= offer_known_servers(&json, &sig).unwrap_or(false);
    }
    Ok(taken)
}

/// The current URL of a server that may have moved to another domain
/// (`url` itself if the list does not know it as an old name).
pub fn current_url(url: &str) -> String {
    known_servers().current_url(url)
}

/// Whether two server URLs (or a URL and a `host[:port]`) are the same
/// server, also under an old name.
pub fn same_server(a: &str, b: &str) -> bool {
    let auth = |x: &str| authority(x).unwrap_or_else(|| x.trim().to_ascii_lowercase());
    if auth(a) == auth(b) {
        return true;
    }
    let k = known_servers();
    matches!((k.find(a), k.find(b)), (Some(x), Some(y)) if x.url == y.url)
}

// ---------------------------------------------------------------- the home server's peers

static PEERS: OnceLock<Mutex<HashMap<String, (Instant, Vec<ServerDescriptor>)>>> = OnceLock::new();

/// The servers the home server knows (cached for five minutes).
pub fn peers(home: &Api) -> Vec<ServerDescriptor> {
    if !crate::FEDERATION {
        return Vec::new();
    }
    let cache = PEERS.get_or_init(Default::default);
    if let Some((t, v)) = cache.lock().unwrap().get(home.base())
        && t.elapsed() < Duration::from_secs(300)
    {
        return v.clone();
    }
    let v: Vec<ServerDescriptor> = match home.get_public::<ServersResponse>("/federation/servers") {
        Ok(r) => r.servers.iter().filter_map(|e| ServerDescriptor::verify(&e.descriptor, warpzone_protocol::now()).ok()).collect(),
        Err(_) => Vec::new(),
    };
    cache.lock().unwrap().insert(home.base().to_string(), (Instant::now(), v.clone()));
    v
}

/// The URL of the server `auth` (`host[:port]`, or a URL) names: the home
/// server, a server of `known_servers.json`, one the home server knows, else
/// `https://<auth>`.
pub fn resolve_server(home: &Api, auth: &str) -> String {
    if let Some(u) = normalize_url(auth) {
        return if same_server(home.base(), &u) { home.base().to_string() } else { current_url(&u) };
    }
    let auth = auth.trim().to_ascii_lowercase();
    if same_server(home.base(), &auth) {
        return home.base().to_string();
    }
    if let Some(k) = known_servers().find(&auth) {
        return k.url.clone();
    }
    if let Some(d) = peers(home).into_iter().find(|d| authority(&d.url).as_deref() == Some(auth.as_str())) {
        return d.url;
    }
    format!("https://{auth}")
}

// ---------------------------------------------------------------- sessions on other servers

/// An API session on another server that logs in as this device's guest
/// account there (or its own account, if it has one).
pub fn foreign_api(home: &Arc<Api>, url: &str) -> Result<Arc<Api>> {
    // Its key is checked (proof, pin) when it first logs in.
    Ok(Arc::new(Api::with_home(url, home.identity_shared(), home.clone())))
}

/// A server must prove the key its `/info` names: its signed descriptor,
/// fetched from the URL we talk to, names that URL and is signed by that
/// key. Only the holder of the key can make one for its own URL, so a server
/// cannot borrow another server's key to collect login signatures for it.
pub(crate) fn check_server_key(api: &Api, server_key: &str) -> Result<()> {
    let r: warpzone_protocol::federation::SelfResponse = api.get_public("/federation/self")?;
    let d = ServerDescriptor::verify(&r.descriptor, warpzone_protocol::now()).map_err(|e| Error::Other(format!("{}: descriptor: {e}", api.base())))?;
    if normalize_url(api.base()).as_deref() != Some(d.url.as_str()) || !d.key.eq_ignore_ascii_case(server_key) {
        return Err(Error::Api {
            status: 403,
            code: "unproven_server".into(),
            message: format!("{} cannot prove its server key; not logging in there", api.base()),
            room: None,
        });
    }
    Ok(())
}

/// A server pinned in `known_servers.json` must have that key.
pub(crate) fn check_pin(api: &Api) -> Result<()> {
    let known = known_servers();
    let Some(pin) = known.find(api.base()).and_then(|k| k.key.clone()) else { return Ok(()) };
    let info = api.info()?;
    if !info.server_key.eq_ignore_ascii_case(&pin) {
        return Err(Error::Other(format!("{} does not have the key known_servers.json lists for it", api.base())));
    }
    Ok(())
}

/// How to name a listed room for [`crate::client::Client::join`] and
/// `--warpzone-join`: `<server>/<id>` for a room of another server, else its id.
pub fn room_ref(r: &warpzone_protocol::api::RoomInfo) -> String {
    match r.server.as_deref().and_then(authority) {
        Some(server) => format!("{server}/{}", r.id),
        None => r.id.clone(),
    }
}

/// For `room` or `server/room`: the API to use and the bare room id.
pub fn api_for(home: &Arc<Api>, room_ref: &str) -> Result<(Arc<Api>, String)> {
    match parse_room_ref(room_ref) {
        Some((Some(server), room)) => {
            let url = resolve_server(home, &server);
            if same_server(home.base(), &url) { Ok((home.clone(), room)) } else { Ok((foreign_api(home, &url)?, room)) }
        }
        Some((None, room)) => Ok((home.clone(), room)),
        None => Ok((home.clone(), room_ref.to_string())),
    }
}

/// Where a join code lives: `Some` for a room on another server, `None` if
/// nobody (or only the home server) has it. `CODE@server` asks that server.
pub fn locate_code(home: &Api, code: &str) -> Result<Option<RoomRef>> {
    let (code, server) = parse_code_ref(code);
    if let Some(s) = server {
        let url = resolve_server(home, &s);
        return Ok((!same_server(home.base(), &url)).then_some(RoomRef { server: url, room: String::new() }));
    }
    let r: ResolveResponse = match home.get_public(&format!("/federation/resolve?code={}", qs(&code))) {
        Ok(r) => r,
        // An old server or one without federation: only its own rooms.
        Err(Error::Api { status: 404, .. }) => return Ok(None),
        Err(e) => return Err(e),
    };
    let elsewhere: Vec<RoomRef> = r.matches.into_iter().filter(|m| !same_server(home.base(), &m.server) && normalize_url(&m.server).is_some()).collect();
    if elsewhere.len() > 1 {
        // Never pick one silently: a hostile server may claim every code.
        let servers: Vec<String> = elsewhere.iter().filter_map(|m| authority(&m.server)).collect();
        return Err(Error::Api {
            status: 409,
            code: "ambiguous".into(),
            message: format!("several servers have the code {code} ({}); add the server: {code}@<server>", servers.join(", ")),
            room: None,
        });
    }
    Ok(elsewhere.into_iter().next())
}

/// Become (or stay) the guest `name@home` on the server `api` talks to;
/// called by [`Api::login`] for sessions made with [`Api::with_home`].
pub(crate) fn guest_login(api: &Api, home: &Api, server_key: &str) -> Result<Account> {
    let a: AssertResponse = home.post("/federation/assert", &AssertRequest { audience: server_key.to_string() })?;
    api.post("/federation/guest", &GuestRequest { assertion: a.assertion })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Identity;

    #[test]
    fn the_compiled_in_list() {
        let k = known_servers();
        assert!(k.servers.iter().any(|s| s.url == "https://warpzone.gg"));
        assert!(same_server("https://warpzone.gg", "warpzone.gg"));
        assert_eq!(current_url("https://warpzone.gg/"), "https://warpzone.gg");
        assert!(!same_server("https://warpzone.gg", "https://example.org"));
        // While the trusted key is the development key, downloads are ignored.
        if trusted_key_is_dev() {
            assert!(
                !offer_known_servers(warpzone_protocol::federation::KNOWN_SERVERS_JSON.as_bytes(), warpzone_protocol::federation::KNOWN_SERVERS_SIG).unwrap()
            );
        }
    }

    #[test]
    fn resolving_without_network() {
        let home = Api::new("http://127.0.0.1:9", Arc::new(Identity::generate()));
        assert_eq!(resolve_server(&home, "127.0.0.1:9"), "http://127.0.0.1:9");
        assert_eq!(resolve_server(&home, "warpzone.gg"), "https://warpzone.gg");
        assert_eq!(resolve_server(&home, "http://127.0.0.1:9/"), "http://127.0.0.1:9");
        assert_eq!(resolve_server(&home, "b.example:8443"), "https://b.example:8443");
        let (api, room) = api_for(&Arc::new(home), "abc123").unwrap();
        assert_eq!((api.base(), room.as_str()), ("http://127.0.0.1:9", "abc123"));
    }
}
