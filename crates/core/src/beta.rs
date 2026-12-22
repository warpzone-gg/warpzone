//! The private beta key (2026-12-21). A server with public games shows every
//! other game only to requests that carry its beta key
//! (`X-Warpzone-Beta-Key`). The player enters it once, in the launcher; it
//! is kept in `<home>/beta-key` (mode 0600), so every Warpzone program of
//! this user on this computer sends it — the launcher, `wz` and every game
//! built on this crate. `WARPZONE_BETA_KEY` at run time overrides the file.
//!
//! The key goes only to the default server ([`crate::DEFAULT_SERVER`]), the
//! one `WARPZONE_SERVER` names, and hosts a program adds with
//! [`allow_host`] (the launcher's own server setting): never to GitHub,
//! SteamGridDB or another Warpzone server.

use std::sync::RwLock;

/// The request header.
pub const HEADER: &str = "X-Warpzone-Beta-Key";

static KEY: RwLock<Option<Option<String>>> = RwLock::new(None);
static HOSTS: RwLock<Vec<String>> = RwLock::new(Vec::new());

fn file() -> std::path::PathBuf {
    crate::paths::home().join("beta-key")
}

fn clean(k: &str) -> Option<String> {
    let k = k.trim();
    (!k.is_empty() && k.len() <= 256 && k.bytes().all(|b| b.is_ascii_graphic())).then(|| k.to_string())
}

/// The key this user entered, if any.
pub fn key() -> Option<String> {
    if let Some(k) = std::env::var("WARPZONE_BETA_KEY").ok().as_deref().and_then(clean) {
        return Some(k);
    }
    if let Some(k) = KEY.read().unwrap().clone() {
        return k;
    }
    let k = std::fs::read_to_string(file()).ok().as_deref().and_then(clean);
    *KEY.write().unwrap() = Some(k.clone());
    k
}

/// Keep `key` (or forget it with `None`/empty) for every program of this user.
pub fn set(key: Option<&str>) -> std::io::Result<()> {
    let k = key.and_then(clean);
    match &k {
        Some(k) => {
            crate::paths::write_atomic(&file(), k.as_bytes())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(file(), std::fs::Permissions::from_mode(0o600))?;
            }
        }
        None => match std::fs::remove_file(file()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        },
    }
    *KEY.write().unwrap() = Some(k);
    Ok(())
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = if host.starts_with('[') { host.split(']').next().map(|h| format!("{h}]")) } else { host.split(':').next().map(String::from) };
    host.map(|h| h.to_ascii_lowercase()).filter(|h| !h.is_empty())
}

/// Send the key to the server at `url` too.
pub fn allow_host(url: &str) {
    if let Some(h) = host_of(url) {
        let mut hosts = HOSTS.write().unwrap();
        if !hosts.contains(&h) {
            hosts.push(h);
        }
    }
}

/// Whether requests to `host` get the key.
pub fn for_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let same = |url: &str| host_of(url).is_some_and(|h| h.trim_start_matches('[').trim_end_matches(']') == host);
    same(crate::DEFAULT_SERVER)
        || std::env::var("WARPZONE_SERVER").is_ok_and(|u| same(&u))
        || HOSTS.read().unwrap().iter().any(|h| h.trim_start_matches('[').trim_end_matches(']') == host)
}

/// The middleware of [`crate::http_config`]: the key on every request to a
/// server it is for.
pub(crate) fn add(req: &mut ureq::http::Request<ureq::SendBody>) {
    if req.headers().contains_key(HEADER) || !req.uri().host().is_some_and(for_host) {
        return;
    }
    if let Some(k) = key()
        && let Ok(v) = ureq::http::HeaderValue::from_str(&k)
    {
        req.headers_mut().insert(HEADER, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_read_from_urls() {
        assert_eq!(host_of("https://warpzone.gg/k/abc").as_deref(), Some("warpzone.gg"));
        assert_eq!(host_of("http://127.0.0.1:2998").as_deref(), Some("127.0.0.1"));
        assert_eq!(host_of("http://[::1]:80/x").as_deref(), Some("[::1]"));
        assert_eq!(host_of("nonsense"), None);
        allow_host("https://Play.Example.org:8443/");
        assert!(for_host("play.example.org"));
        assert!(!for_host("github.com"));
    }
}
