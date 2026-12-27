//! Putting a release on a server that hosts them (`[install] hosted = true`,
//! `wz publish`): the descriptor if one is given, every asset, then `finalise`,
//! which makes it live, and a last look at what the server now states.
//!
//! This takes a token, not an account: it is for build scripts. Anything that
//! did not arrive exactly is an error, so a script stops there.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use warpzone_protocol::api::{ErrorBody, FinaliseRequest, PublishResult, PublishedAsset, ReleaseInfo};

/// Everything about a release besides its files.
#[derive(Debug, Clone, Default)]
pub struct Release {
    pub prerelease: bool,
    /// Display name; empty means the version.
    pub name: String,
    /// Markdown.
    pub notes: String,
    /// The notes in several languages (tag → Markdown, `en` among them); `notes`
    /// is then its English text. [`read_notes`] fills both.
    pub notes_i18n: std::collections::BTreeMap<String, String>,
    /// Rules numbers (`warpzone_protocol::api::valid_rules_list`).
    pub rules: Vec<String>,
    /// Sent first, so the first release of a game can bring its descriptor.
    pub descriptor: Option<PathBuf>,
    /// A JPEG for the website.
    pub art: Option<PathBuf>,
    /// The files lie there, not on the server (0.3.94, `--files-at`): the
    /// address of a GitHub release's files, `<base>/<file name>` each. The
    /// server gets name, size and hash and checks the size there.
    pub files_at: Option<String>,
}

struct Publisher<'a> {
    agent: ureq::Agent,
    base: String,
    token: &'a str,
}

fn net(e: ureq::Error) -> Error {
    Error::Network(e.to_string())
}

impl Publisher<'_> {
    /// Read an answer, turning an error body into [`Error::Api`].
    fn answer(&self, what: &str, mut resp: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
        let status = resp.status().as_u16();
        let body = resp.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().map_err(net)?;
        if (200..300).contains(&status) {
            return Ok(body);
        }
        Err(match serde_json::from_slice::<ErrorBody>(&body) {
            Ok(e) => Error::Api { status, code: e.error, message: format!("{what}: {}", e.message), room: None },
            Err(_) => Error::Network(format!("{what}: HTTP {status}")),
        })
    }

    fn put(&self, what: &str, path: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        let url = format!("{}{path}", self.base);
        let resp = self.agent.put(&url).header("Authorization", format!("Bearer {}", self.token)).send(bytes).map_err(net)?;
        self.answer(what, resp)
    }
}

/// SHA-256 and size of a file, without reading it into memory.
fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(path).map_err(|e| Error::Other(format!("{}: {e}", path.display())))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok((hex::encode(h.finalize()), size));
        }
        h.update(&buf[..n]);
        size += n as u64;
    }
}

/// A path segment of a URL: everything but unreserved characters escaped.
fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'@') { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Upload `assets` as `version` of `game` (`@launcher` for the launcher) and
/// make it live. `log` gets a line per step. Fails if anything differs from what
/// was sent, also after the server took it.
pub fn publish(
    server: &str,
    token: &str,
    game: &str,
    version: &str,
    release: &Release,
    assets: &[PathBuf],
    log: &mut dyn FnMut(&str),
) -> Result<PublishResult> {
    if assets.is_empty() {
        return Err(Error::Other("a release needs at least one asset".into()));
    }
    // Everything that can be wrong locally is wrong before the first byte goes out.
    if let Some(problem) = warpzone_protocol::api::release_notes_problem(&release.notes) {
        return Err(Error::Other(format!("--notes: {problem}")));
    }
    if let Some(problem) = warpzone_protocol::api::notes_i18n_problem(&release.notes_i18n) {
        return Err(Error::Other(format!("--notes: {problem}")));
    }
    let mut files = Vec::new();
    for path in assets {
        let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| Error::Other(format!("{}: not a file name", path.display())))?;
        let (sha256, size) = hash_file(path)?;
        files.push((path, name.to_string(), sha256, size));
    }
    let descriptor = release.descriptor.as_ref().map(|p| std::fs::read(p).map_err(|e| Error::Other(format!("{}: {e}", p.display())))).transpose()?;
    let art = release.art.as_ref().map(|p| std::fs::read(p).map_err(|e| Error::Other(format!("{}: {e}", p.display())))).transpose()?;
    let icons = match (&release.descriptor, &descriptor) {
        (Some(path), Some(bytes)) => achievement_icons(path, bytes, log)?,
        _ => Vec::new(),
    };

    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let base = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base, token };
    let (g, v) = (segment(game), segment(version));

    if let Some(bytes) = descriptor {
        p.put("descriptor", &format!("/publish/{g}/descriptor"), &bytes)?;
        log("descriptor accepted");
    }
    if let Some(bytes) = art {
        p.put("art", &format!("/publish/{g}/art"), &bytes)?;
        log("art accepted");
    }
    for (id, bytes) in &icons {
        p.put(&format!("icon of {id}"), &format!("/publish/{g}/achievements/{}/icon", segment(id)), bytes)?;
    }
    if !icons.is_empty() {
        log(&format!("{} achievement icon(s) accepted", icons.len()));
    }
    for (path, name, sha256, size) in &files {
        match &release.files_at {
            Some(at) => external(&p, &format!("{}/publish/{g}/{v}/external", p.base), at, name, sha256, *size, false, log)?,
            None => upload(&p, &format!("{}/publish/{g}/{v}/{}", p.base, segment(name)), path, name, sha256, *size, log)?,
        }
    }

    let url = format!("{}/publish/{g}/{v}/finalise", p.base);
    let body = FinaliseRequest { notes_i18n: release.notes_i18n.clone(), prerelease: release.prerelease, name: release.name.clone(), notes: release.notes.clone(), rules: release.rules.clone() };
    let resp = p
        .agent
        .post(&url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(serde_json::to_vec(&body).expect("serialisable").as_slice())
        .map_err(net)?;
    let done: PublishResult = serde_json::from_slice(&p.answer("finalise", resp)?).map_err(|e| Error::Other(format!("finalise: {e}")))?;
    check_stated(&done.release, &files)?;

    // The public route, as a player's launcher will see it.
    let public = if game.starts_with('@') { game.trim_start_matches('@').to_string() } else { g };
    let url = format!("{}/games/{public}/releases/{v}", p.base);
    let resp = p.agent.get(&url).call().map_err(net)?;
    let seen: ReleaseInfo = serde_json::from_slice(&p.answer("reading it back", resp)?).map_err(|e| Error::Other(format!("reading it back: {e}")))?;
    check_stated(&seen, &files)?;
    Ok(done)
}

/// Add `assets` to `version` of `game`, already published (`wz publish
/// --add`, 0.3.89): files for platforms that have none in it yet, such as a
/// macOS build made later. Everything else about the release stays; the
/// server refuses a file for a platform that has one. Returns the release as
/// players now see it.
/// `files_at`: as [`Release::files_at`].
pub fn add(server: &str, token: &str, game: &str, version: &str, assets: &[PathBuf], files_at: Option<&str>, log: &mut dyn FnMut(&str)) -> Result<ReleaseInfo> {
    if assets.is_empty() {
        return Err(Error::Other("--add needs at least one asset".into()));
    }
    let mut files = Vec::new();
    for path in assets {
        let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| Error::Other(format!("{}: not a file name", path.display())))?;
        let (sha256, size) = hash_file(path)?;
        files.push((path, name.to_string(), sha256, size));
    }
    // A signature joins only after its file.
    files.sort_by_key(|(_, name, _, _)| name.ends_with(".minisig"));
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let base = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base, token };
    let (g, v) = (segment(game), segment(version));
    for (path, name, sha256, size) in &files {
        match files_at {
            Some(at) => external(&p, &format!("{}/publish/{g}/{v}/external", p.base), at, name, sha256, *size, true, log)?,
            None => upload(&p, &format!("{}/publish/{g}/{v}/{}?add=1", p.base, segment(name)), path, name, sha256, *size, log)?,
        }
    }
    let public = if game.starts_with('@') { game.trim_start_matches('@').to_string() } else { g };
    let url = format!("{}/games/{public}/releases/{v}", p.base);
    let resp = p.agent.get(&url).call().map_err(net)?;
    let seen: ReleaseInfo = serde_json::from_slice(&p.answer("reading it back", resp)?).map_err(|e| Error::Other(format!("reading it back: {e}")))?;
    for (_, name, sha256, size) in files.iter().filter(|(_, name, _, _)| !name.ends_with(".minisig")) {
        let stated = seen.assets.values().find(|a| a.name == *name);
        if !stated.is_some_and(|a| a.size == *size && a.sha256.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(sha256))) {
            return Err(Error::Other(format!("the server does not state {name} as it was sent")));
        }
    }
    Ok(seen)
}

/// One asset, streamed, checked against what the server says it got.
fn upload(p: &Publisher, url: &str, path: &Path, name: &str, sha256: &str, size: u64, log: &mut dyn FnMut(&str)) -> Result<()> {
    let mut file = std::fs::File::open(path).map_err(|e| Error::Other(format!("{}: {e}", path.display())))?;
    log(&format!("uploading {name} ({size} bytes)"));
    let resp = p
        .agent
        .put(url)
        .header("Authorization", format!("Bearer {}", p.token))
        .header("x-warpzone-sha256", sha256)
        .header("Content-Length", size.to_string())
        .header("Content-Type", "application/octet-stream")
        .send(ureq::SendBody::from_reader(&mut file))
        .map_err(net)?;
    let got: PublishedAsset = serde_json::from_slice(&p.answer(name, resp)?).map_err(|e| Error::Other(format!("{name}: {e}")))?;
    if got.size != size || !got.sha256.eq_ignore_ascii_case(sha256) {
        return Err(Error::Other(format!("{name} arrived damaged: the server has {} bytes, sha256 {}", got.size, got.sha256)));
    }
    Ok(())
}

/// One file that lies at `<at>/<name>`, stated by size and hash.
#[allow(clippy::too_many_arguments)]
fn external(p: &Publisher, url: &str, at: &str, name: &str, sha256: &str, size: u64, add: bool, log: &mut dyn FnMut(&str)) -> Result<()> {
    let body = warpzone_protocol::api::ExternalAsset { name: name.to_string(), url: format!("{}/{name}", at.trim_end_matches('/')), size, sha256: sha256.to_string(), add };
    log(&format!("stating {name} ({size} bytes) at {}", body.url));
    let resp = p
        .agent
        .post(url)
        .header("Authorization", format!("Bearer {}", p.token))
        .header("Content-Type", "application/json")
        .send(serde_json::to_vec(&body).expect("serialisable").as_slice())
        .map_err(net)?;
    let got: PublishedAsset = serde_json::from_slice(&p.answer(name, resp)?).map_err(|e| Error::Other(format!("{name}: {e}")))?;
    if got.size != size || !got.sha256.eq_ignore_ascii_case(sha256) {
        return Err(Error::Other(format!("the server states {name} as {} bytes, sha256 {}", got.size, got.sha256)));
    }
    Ok(())
}

/// The files of a published release lie at `base` from now on (0.3.94, `wz
/// release files-at`): the server fetches each from there, checks it against
/// the published hash and deletes its own copy. `names` empty: all of them.
/// A big file takes the server a while; the work goes on if this gives up
/// waiting, and calling again answers with what is done.
pub fn files_at(server: &str, token: &str, game: &str, version: &str, base: &str, names: &[String]) -> Result<warpzone_protocol::api::FilesAtResult> {
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .timeout_global(Some(std::time::Duration::from_secs(45 * 60)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let api = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base: api, token };
    let url = format!("{}/publish/{}/{}/files-at", p.base, segment(game), segment(version));
    let body = serde_json::to_vec(&warpzone_protocol::api::FilesAtRequest { base: base.to_string(), names: names.to_vec() }).expect("serialisable");
    let resp = p
        .agent
        .post(&url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(body.as_slice())
        .map_err(net)?;
    serde_json::from_slice(&p.answer("files-at", resp)?).map_err(|e| Error::Other(format!("files-at: {e}")))
}

/// Largest icon a server takes (`MAX_ICON` there).
const MAX_ICON: u64 = 512 * 1024;

/// The achievement icons to send with a descriptor (2026-11-20): every relative
/// `icon` without a `*` that is a file next to the descriptor (resolved from
/// its folder), as `(id, bytes)`. Launchers fall back to the server's copy when
/// the install folder has none, so an Android-only game shows them too. An icon
/// that is not there is only mentioned: it may ship in the game's packages.
fn achievement_icons(path: &Path, descriptor: &[u8], log: &mut dyn FnMut(&str)) -> Result<Vec<(String, Vec<u8>)>> {
    let bad = |m: String| Error::Other(format!("{}: {m}", path.display()));
    let text = std::str::from_utf8(descriptor).map_err(|_| bad("not UTF-8".into()))?;
    let d: warpzone_protocol::descriptor::GameDescriptor = toml::from_str(text).map_err(|e| bad(e.to_string()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut out = Vec::new();
    for a in &d.achievements {
        let Some(icon) = a.icon.as_deref() else { continue };
        let relative = !icon.starts_with("https://") && !icon.contains('*') && !icon.contains("..") && !icon.starts_with('/') && !icon.contains(':');
        if !relative {
            continue;
        }
        let file = base.join(icon);
        if !file.is_file() {
            log(&format!("achievement {}: {icon} is not next to the descriptor; only installed copies show it", a.id));
            continue;
        }
        let bytes = std::fs::read(&file).map_err(|e| Error::Other(format!("{}: {e}", file.display())))?;
        if bytes.len() as u64 > MAX_ICON {
            return Err(Error::Other(format!("{}: an achievement icon is limited to 512 KiB", file.display())));
        }
        if !(bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xff, 0xd8, 0xff])) {
            return Err(Error::Other(format!("{}: an achievement icon is a PNG or a JPEG", file.display())));
        }
        out.push((a.id.clone(), bytes));
    }
    Ok(out)
}

/// Every asset a platform got must be the file that was sent.
fn check_stated(release: &ReleaseInfo, files: &[(&PathBuf, String, String, u64)]) -> Result<()> {
    for a in release.assets.values() {
        let same = files
            .iter()
            .any(|(_, name, sha256, size)| *name == a.name && a.size == *size && a.sha256.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(sha256)));
        if !same {
            return Err(Error::Other(format!("the server states something else for {}: {} bytes, sha256 {:?}", a.name, a.size, a.sha256)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_segments_cannot_leave_their_place() {
        assert_eq!(segment("@launcher"), "@launcher");
        assert_eq!(segment("game-1.0.tar.gz"), "game-1.0.tar.gz");
        assert_eq!(segment("../x"), "..%2Fx");
        assert_eq!(segment("1.0.0+b"), "1.0.0%2Bb");
    }

    #[test]
    fn a_missing_file_stops_before_anything_is_sent() {
        let good = Release { notes: "Four players can now share one screen, and the menu remembers your last game.".into(), ..Default::default() };
        let e = publish("http://127.0.0.1:9", "t", "g", "1.0.0", &good, &[PathBuf::from("/does/not/exist")], &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("/does/not/exist"), "{e}");
        assert!(publish("http://127.0.0.1:9", "t", "g", "1.0.0", &Release::default(), &[], &mut |_| {}).is_err());
    }
}

/// Replace the notes of `version` of `game` (`@launcher` for the launcher), which
/// is published already: its files stay, players see the new changelog text.
/// Set (`Some(image)`, a PNG or JPEG) or remove (`None`) the launcher-only
/// library tile of `game`: every launcher shows it in place of SteamGridDB's or
/// the generated art (below the player's own choice); the website never does.
/// Returns the tile's hash (`None` after removing).
pub fn set_tile(server: &str, token: &str, game: &str, image: Option<&[u8]>) -> Result<Option<String>> {
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let base = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base, token };
    let path = format!("/publish/{}/tile", segment(game));
    match image {
        Some(bytes) => {
            let body = p.put("tile", &path, bytes)?;
            let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| Error::Other(format!("tile: {e}")))?;
            Ok(v.get("tile").and_then(|t| t.as_str()).map(str::to_string))
        }
        None => {
            let resp = p.agent.delete(&format!("{}{path}", p.base)).header("Authorization", format!("Bearer {token}")).call().map_err(net)?;
            p.answer("tile", resp)?;
            Ok(None)
        }
    }
}

/// Pin a published release (its files stay whatever is published after it)
/// or unpin it.
pub fn pin(server: &str, token: &str, game: &str, version: &str, pinned: bool) -> Result<warpzone_protocol::api::ReleaseEntry> {
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let base = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base, token };
    let url = format!("{}/publish/{}/{}/pin", p.base, segment(game), segment(version));
    let body = serde_json::to_vec(&warpzone_protocol::api::PinRequest { pinned }).expect("serialisable");
    let resp = p
        .agent
        .post(&url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(body.as_slice())
        .map_err(net)?;
    serde_json::from_slice(&p.answer("pin", resp)?).map_err(|e| Error::Other(format!("pin: {e}")))
}

/// Read release notes for `version` from `path` (0.3.88): a Markdown file (one
/// language, English); a JSON file, either `{"en": "…", "de": "…"}` or the
/// same per version, `{"1.2.0": {"en": "…", …}, …}`; or a folder of
/// `<language>.md` files (`en.md`, `de.md`, …). Gives the English text and,
/// when there are several languages, all of them.
pub fn read_notes(path: &Path, version: &str) -> Result<(String, std::collections::BTreeMap<String, String>)> {
    use std::collections::BTreeMap;
    let err = |e: &dyn std::fmt::Display| Error::Other(format!("{}: {e}", path.display()));
    let map: BTreeMap<String, String> = if path.is_dir() {
        let mut m = BTreeMap::new();
        for e in std::fs::read_dir(path).map_err(|e| err(&e))?.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("md")
                && let Some(lang) = p.file_stem().and_then(|s| s.to_str())
            {
                m.insert(lang.to_string(), std::fs::read_to_string(&p).map_err(|e| err(&e))?);
            }
        }
        if m.is_empty() {
            return Err(err(&"no <language>.md files in this folder"));
        }
        m
    } else {
        let text = std::fs::read_to_string(path).map_err(|e| err(&e))?;
        if path.extension().and_then(|x| x.to_str()) != Some("json") {
            return Ok((text, BTreeMap::new()));
        }
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| err(&e))?;
        let langs = match v.get(version) {
            Some(per_version) => per_version.clone(),
            None if v.as_object().is_some_and(|o| o.values().all(|x| x.is_string())) => v,
            None => return Err(err(&format!("no notes for {version} in it"))),
        };
        serde_json::from_value(langs).map_err(|_| err(&"expected {\"en\": \"…\", \"de\": \"…\"} (per version or not)"))?
    };
    if let Some(problem) = warpzone_protocol::api::notes_i18n_problem(&map) {
        return Err(err(&problem));
    }
    let en = map["en"].clone();
    // English alone is no translation: plain notes, as before.
    Ok(if map.len() == 1 { (en, BTreeMap::new()) } else { (en, map) })
}

/// Replace the notes of a published release; with `i18n` (several
/// languages, `en` among them) they are sent as that map.
pub fn set_notes(server: &str, token: &str, game: &str, version: &str, notes: &str, i18n: &std::collections::BTreeMap<String, String>) -> Result<()> {
    if let Some(problem) = warpzone_protocol::api::release_notes_problem(notes) {
        return Err(Error::Other(problem));
    }
    if let Some(problem) = warpzone_protocol::api::notes_i18n_problem(i18n) {
        return Err(Error::Other(problem));
    }
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    let base = format!("{}{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let p = Publisher { agent: config.into(), base, token };
    // A JSON map is the notes in several languages; Markdown is never one.
    let body = if i18n.is_empty() { notes.as_bytes().to_vec() } else { serde_json::to_vec(i18n).map_err(|e| Error::Other(e.to_string()))? };
    p.put("notes", &format!("/publish/{}/{}/notes", segment(game), segment(version)), &body)?;
    Ok(())
}

fn reader(token: &str) -> (ureq::Agent, String) {
    let config = crate::http_config()
        .http_status_as_error(false)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("warpzone-core/{} (publish)", env!("CARGO_PKG_VERSION")))
        .build();
    (config.into(), format!("Bearer {token}"))
}

/// Read a feedback answer up to `limit` bytes, an error body as [`Error::Api`].
fn feedback_answer(what: &str, mut resp: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Vec<u8>> {
    let status = resp.status().as_u16();
    let body = resp.body_mut().with_config().limit(limit).read_to_vec().map_err(net)?;
    if (200..300).contains(&status) {
        return Ok(body);
    }
    Err(match serde_json::from_slice::<ErrorBody>(&body) {
        Ok(e) => Error::Api { status, code: e.error, message: format!("{what}: {}", e.message), room: None },
        Err(_) => Error::Network(format!("{what}: HTTP {status}")),
    })
}

/// The files of feedback report `id` (0.3.98), with a publish token of its game.
pub fn feedback_files(server: &str, token: &str, id: i64) -> Result<Vec<warpzone_protocol::api::FeedbackFile>> {
    let (agent, auth) = reader(token);
    let url = format!("{}{}/feedback/{id}/files", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX);
    let resp = agent.get(&url).header("Authorization", auth).call().map_err(net)?;
    serde_json::from_slice(&feedback_answer("feedback files", resp, 1 << 20)?).map_err(|e| Error::Other(format!("feedback files: {e}")))
}

/// One file of feedback report `id`.
pub fn feedback_file(server: &str, token: &str, id: i64, name: &str) -> Result<Vec<u8>> {
    let (agent, auth) = reader(token);
    let url = format!("{}{}/feedback/{id}/files/{}", server.trim_end_matches('/'), warpzone_protocol::API_PREFIX, segment(name));
    let resp = agent.get(&url).header("Authorization", auth).call().map_err(net)?;
    feedback_answer(name, resp, 64 << 20)
}
