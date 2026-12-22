//! The game catalog from GitHub (`[catalog]` in `server.toml`).
//!
//! Game descriptors and their art live in a repository (`warpzone-gg/warpzone`,
//! directory `games/`), and games that keep their descriptor in their own
//! repository are listed one file each. The server fetches them every few
//! minutes, validates them exactly like the local `games_dir`, and serves them
//! merged with it — so a descriptor committed to the repository is live within
//! minutes, without a deploy.
//!
//! * The directory comes as the branch's tarball from `codeload.github.com`
//!   with `If-None-Match`, so an unchanged branch costs one tiny request and
//!   none of the 60 anonymous API calls per hour the release checks need.
//! * Single files come from `raw.githubusercontent.com`, also conditional.
//! * What was accepted is kept under `data_dir/catalog/`, so a restart without
//!   GitHub still has the catalog, and a broken or unreachable source keeps
//!   the last good copy.
//! * Precedence: the local `games_dir` wins over single files, which win over
//!   the directory. A local file is how an operator overrides or pins a game.

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;
use warpzone_protocol::descriptor::GameDescriptor;

/// `[catalog]`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct CatalogConfig {
    /// `owner/repo` holding the descriptor directory.
    #[serde(default = "default_repo")]
    pub github: String,
    #[serde(default = "default_branch")]
    pub branch: String,
    /// Directory in the repository: `<id>.toml` and `art/<id>.jpg`.
    #[serde(default = "default_path")]
    pub path: String,
    #[serde(default = "default_refresh")]
    pub refresh_minutes: u64,
    /// Descriptors in other repositories, one file each, from their default
    /// branch: `"owner/repo/path/to/<id>.toml"`.
    #[serde(default)]
    pub files: Vec<String>,
    /// Optional file holding a GitHub token (private repositories, higher limits).
    #[serde(default)]
    pub token_file: Option<PathBuf>,
}

fn default_repo() -> String {
    "warpzone-gg/warpzone".into()
}
fn default_branch() -> String {
    "main".into()
}
fn default_path() -> String {
    "games".into()
}
fn default_refresh() -> u64 {
    5
}

/// Largest tarball read (the whole repository comes along).
const MAX_TARBALL: u64 = 128 * 1024 * 1024;
const MAX_DESCRIPTOR: u64 = 256 * 1024;
const MAX_ART: u64 = 4 * 1024 * 1024;
const MAX_GAMES: usize = 1000;

/// Where requests go (tests point these at a local server).
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub codeload: String,
    pub raw: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints { codeload: "https://codeload.github.com".into(), raw: "https://raw.githubusercontent.com".into() }
    }
}

/// `GET /api/v1/catalog` and `data_dir/catalog/state.json`.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// `owner/repo@branch:path`.
    pub source: String,
    /// Commit of the directory snapshot in use (short), if known.
    pub commit: Option<String>,
    pub checked: Option<i64>,
    /// Last time something new was accepted.
    pub updated: Option<i64>,
    /// Why the last check failed (the previous snapshot stays in use).
    pub error: Option<String>,
    /// Games from the directory snapshot.
    pub games: Vec<String>,
    /// Files in the snapshot that were not accepted, with the reason.
    pub rejected: BTreeMap<String, String>,
    pub files: Vec<FileStatus>,
    /// GitHub's ETag of the tarball in use (a public value).
    pub etag: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct FileStatus {
    pub source: String,
    pub game: Option<String>,
    pub error: Option<String>,
    pub etag: Option<String>,
}

/// Cache layout under `data_dir/catalog`.
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn new(data_dir: &Path) -> Cache {
        Cache { root: data_dir.join("catalog") }
    }
    /// Accepted descriptors of the directory, with `art/`.
    pub fn dir(&self) -> PathBuf {
        self.root.join("games")
    }
    /// Accepted single-file descriptors.
    pub fn files(&self) -> PathBuf {
        self.root.join("files")
    }
    fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }
    pub fn load_status(&self) -> Status {
        std::fs::read(self.state_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save_status(&self, s: &Status) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let tmp = self.root.join("state.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(s).expect("serialisable"))?;
        std::fs::rename(tmp, self.state_file())
    }
}

/// Parse and validate one descriptor named `<stem>.toml`.
pub fn check_descriptor(stem: &str, text: &str) -> Result<GameDescriptor, String> {
    let d = toml::from_str::<GameDescriptor>(text).map_err(|e| e.to_string())?;
    d.validate().map_err(|e| e.to_string())?;
    if d.id != stem {
        return Err(format!("id {} does not match the file name", d.id));
    }
    Ok(d)
}

/// Every valid descriptor in `dir` (`<id>.toml`), invalid ones logged and skipped.
pub fn load_dir(dir: &Path) -> BTreeMap<String, GameDescriptor> {
    let mut by_id = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return by_id };
    let mut paths: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
    paths.sort();
    for p in paths {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| check_descriptor(stem, &t)) {
            Ok(d) => {
                by_id.insert(d.id.clone(), d);
            }
            Err(e) => log::warn!("{}: {e}, skipped", p.display()),
        }
    }
    by_id
}

/// Where a served descriptor came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Local,
    File,
    Catalog,
}

/// The merged game list: catalog directory, then single files, then the
/// local directory, each replacing what came before by id.
pub fn merged(local: &Path, cache: Option<&Cache>) -> (BTreeMap<String, GameDescriptor>, BTreeMap<String, Origin>) {
    let mut games = BTreeMap::new();
    let mut origin = BTreeMap::new();
    let mut layers = Vec::new();
    if let Some(c) = cache {
        layers.push((c.dir(), Origin::Catalog));
        layers.push((c.files(), Origin::File));
    }
    layers.push((local.to_path_buf(), Origin::Local));
    for (dir, o) in layers {
        for (id, d) in load_dir(&dir) {
            origin.insert(id.clone(), o);
            games.insert(id, d);
        }
    }
    (games, origin)
}

/// The art file for `/art/<file>`: local first, then the catalog's.
pub fn art_path(local: &Path, cache: Option<&Cache>, file: &str) -> Option<PathBuf> {
    std::iter::once(local.join("art").join(file)).chain(cache.map(|c| c.dir().join("art").join(file))).find(|p| p.is_file())
}

fn agent() -> ureq::Agent {
    crate::http::http_config()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .user_agent(format!("warpzone-server/{} (catalog)", crate::VERSION))
        .build()
        .into()
}

fn valid_stem(s: &str) -> bool {
    warpzone_protocol::names::valid_game_id(s)
}

/// What a tarball's directory holds.
#[derive(Default, Debug)]
pub struct Snapshot {
    pub commit: Option<String>,
    pub descriptors: BTreeMap<String, String>,
    pub art: BTreeMap<String, Vec<u8>>,
    pub rejected: BTreeMap<String, String>,
}

/// Read `path/<id>.toml` and `path/art/<id>.jpg` out of a GitHub tarball
/// (`<owner>-<repo>-<sha>/...`). Only regular files; everything else is ignored.
pub fn read_tarball(r: impl Read, path: &str) -> Result<Snapshot, String> {
    let path = path.trim_matches('/');
    let mut snap = Snapshot::default();
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(r));
    for e in ar.entries().map_err(|e| format!("tarball: {e}"))? {
        let mut e = e.map_err(|e| format!("tarball: {e}"))?;
        if e.header().entry_type().is_pax_global_extensions() && e.header().size().is_ok_and(|s| s < 4096) {
            // GitHub puts the commit id there: `52 comment=<sha>`.
            let mut text = String::new();
            let _ = e.read_to_string(&mut text);
            if let Some(c) = text.split("comment=").nth(1) {
                let sha: String = c.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                if sha.len() >= 7 {
                    snap.commit = Some(sha);
                }
            }
            continue;
        }
        if !e.header().entry_type().is_file() {
            continue;
        }
        let full = e.path().map_err(|e| format!("tarball: {e}"))?.to_string_lossy().into_owned();
        let Some((top, rel)) = full.split_once('/') else { continue };
        if snap.commit.is_none() {
            snap.commit = top.rsplit('-').next().filter(|s| s.len() >= 7 && s.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_string);
        }
        let Some(rel) = rel.strip_prefix(path).and_then(|r| r.strip_prefix('/')) else { continue };
        let size = e.header().size().unwrap_or(u64::MAX);
        if let Some(name) = rel.strip_suffix(".toml").filter(|n| !n.contains('/')) {
            if !valid_stem(name) {
                snap.rejected.insert(rel.to_string(), "file name is not a game id".into());
                continue;
            }
            if size > MAX_DESCRIPTOR {
                snap.rejected.insert(rel.to_string(), "larger than 256 KiB".into());
                continue;
            }
            let mut text = String::new();
            if e.read_to_string(&mut text).is_err() {
                snap.rejected.insert(rel.to_string(), "not UTF-8".into());
                continue;
            }
            snap.descriptors.insert(name.to_string(), text);
        } else if let Some(name) = rel.strip_prefix("art/").and_then(|n| n.strip_suffix(".jpg")).filter(|n| !n.contains('/')) {
            if !valid_stem(name) || size > MAX_ART {
                snap.rejected.insert(rel.to_string(), "art must be art/<id>.jpg up to 4 MiB".into());
                continue;
            }
            let mut b = Vec::new();
            e.read_to_end(&mut b).map_err(|e| format!("tarball: {e}"))?;
            if !b.starts_with(&[0xff, 0xd8, 0xff]) {
                snap.rejected.insert(rel.to_string(), "not a JPEG".into());
                continue;
            }
            snap.art.insert(name.to_string(), b);
        }
        if snap.descriptors.len() > MAX_GAMES {
            return Err(format!("more than {MAX_GAMES} descriptors"));
        }
    }
    Ok(snap)
}

/// Validate a snapshot and replace the cached directory with what passed.
/// Art without an accepted descriptor is dropped.
fn install_snapshot(cache: &Cache, snap: Snapshot, status: &mut Status) -> std::io::Result<()> {
    let tmp = cache.root.join("games.new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("art"))?;
    let mut rejected = snap.rejected;
    let mut games = Vec::new();
    for (stem, text) in &snap.descriptors {
        match check_descriptor(stem, text) {
            Ok(_) => {
                std::fs::write(tmp.join(format!("{stem}.toml")), text)?;
                games.push(stem.clone());
            }
            Err(e) => {
                rejected.insert(format!("{stem}.toml"), e);
            }
        }
    }
    for (stem, bytes) in &snap.art {
        if games.contains(stem) {
            std::fs::write(tmp.join("art").join(format!("{stem}.jpg")), bytes)?;
        }
    }
    let old = cache.root.join("games.old");
    let _ = std::fs::remove_dir_all(&old);
    if cache.dir().exists() {
        std::fs::rename(cache.dir(), &old)?;
    }
    std::fs::rename(&tmp, cache.dir())?;
    let _ = std::fs::remove_dir_all(&old);
    status.games = games;
    status.rejected = rejected;
    status.commit = snap.commit;
    Ok(())
}

fn with_token(req: ureq::RequestBuilder<ureq::typestate::WithoutBody>, token: Option<&str>) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    match token {
        Some(t) => req.header("Authorization", format!("Bearer {t}")),
        None => req,
    }
}

/// One refresh of everything. Returns whether the cache changed.
pub fn refresh(cfg: &CatalogConfig, cache: &Cache, ep: &Endpoints) -> bool {
    let mut status = cache.load_status();
    let token = cfg.token_file.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let agent = agent();
    let mut changed = false;
    let source = format!("{}@{}:{}", cfg.github, cfg.branch, cfg.path.trim_matches('/'));
    if status.source != source {
        // Another repository or path: start over rather than trust the old ETag.
        status = Status { source, files: std::mem::take(&mut status.files), ..Default::default() };
    }
    status.checked = Some(warpzone_protocol::now());

    // The directory.
    let url = format!("{}/{}/tar.gz/refs/heads/{}", ep.codeload, cfg.github, cfg.branch);
    let mut req = with_token(agent.get(&url), token.as_deref());
    if let Some(e) = status.etag.as_ref().filter(|_| cache.dir().is_dir()) {
        req = req.header("If-None-Match", e);
    }
    match req.call() {
        Ok(resp) if resp.status() == 304 => status.error = None,
        Ok(mut resp) if resp.status() == 200 => {
            let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
            let body = resp.body_mut().with_config().limit(MAX_TARBALL).reader();
            match read_tarball(body, &cfg.path) {
                Ok(snap) if snap.descriptors.is_empty() => {
                    // An empty or missing directory is far more likely a wrong path or a
                    // broken push than the wish to remove every game: keep the old copy.
                    status.error = Some(format!("no descriptors in {}/ (keeping the previous snapshot)", cfg.path));
                }
                Ok(snap) => match install_snapshot(cache, snap, &mut status) {
                    Ok(()) => {
                        status.etag = etag;
                        status.error = None;
                        status.updated = status.checked;
                        changed = true;
                        log::info!("catalog: {} games from {} ({})", status.games.len(), status.source, status.commit.as_deref().unwrap_or("?"));
                    }
                    Err(e) => status.error = Some(format!("writing the cache: {e}")),
                },
                Err(e) => status.error = Some(e),
            }
        }
        Ok(resp) => status.error = Some(format!("{url}: HTTP {}", resp.status())),
        Err(e) => status.error = Some(format!("{url}: {e}")),
    }
    if let Some(e) = &status.error {
        log::warn!("catalog: {e}");
    }

    // Single files.
    let old_files = std::mem::take(&mut status.files);
    let mut files = Vec::new();
    for src in &cfg.files {
        let prev = old_files.iter().find(|f| &f.source == src).cloned().unwrap_or(FileStatus { source: src.clone(), ..Default::default() });
        let (f, ch) = refresh_file(&agent, ep, token.as_deref(), cache, prev);
        changed |= ch;
        files.push(f);
    }
    // Drop what a removed source or a renamed game left behind.
    let keep: Vec<String> = files.iter().filter_map(|f| f.game.clone()).collect();
    if let Ok(rd) = std::fs::read_dir(cache.files()) {
        for e in rd.flatten() {
            let stem = e.path().file_stem().and_then(|s| s.to_str()).map(str::to_string).unwrap_or_default();
            if !keep.contains(&stem) {
                let _ = std::fs::remove_file(e.path());
                changed = true;
            }
        }
    }
    status.files = files;
    if let Err(e) = cache.save_status(&status) {
        log::warn!("catalog: saving its state: {e}");
    }
    changed
}

fn refresh_file(agent: &ureq::Agent, ep: &Endpoints, token: Option<&str>, cache: &Cache, mut f: FileStatus) -> (FileStatus, bool) {
    let parts: Vec<&str> = f.source.splitn(3, '/').collect();
    let stem = f.source.rsplit('/').next().and_then(|n| n.strip_suffix(".toml")).unwrap_or("").to_string();
    if parts.len() != 3 || !valid_stem(&stem) || f.source.contains("..") {
        f.error = Some("expected owner/repo/path/<id>.toml".into());
        return (f, false);
    }
    let url = format!("{}/{}/{}/HEAD/{}", ep.raw, parts[0], parts[1], parts[2]);
    let target = cache.files().join(format!("{stem}.toml"));
    let mut req = with_token(agent.get(&url), token);
    if let Some(e) = f.etag.as_ref().filter(|_| target.is_file()) {
        req = req.header("If-None-Match", e);
    }
    match req.call() {
        Ok(resp) if resp.status() == 304 => f.error = None,
        Ok(mut resp) if resp.status() == 200 => {
            let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
            let text = match resp.body_mut().with_config().limit(MAX_DESCRIPTOR).read_to_string() {
                Ok(t) => t,
                Err(e) => {
                    f.error = Some(e.to_string());
                    return (f, false);
                }
            };
            match check_descriptor(&stem, &text) {
                Ok(_) => {
                    let unchanged = std::fs::read_to_string(&target).is_ok_and(|old| old == text);
                    let written = unchanged || std::fs::create_dir_all(cache.files()).and_then(|_| std::fs::write(&target, &text)).is_ok();
                    f.error = (!written).then(|| "writing the cache failed".to_string());
                    f.game = Some(stem);
                    f.etag = etag;
                    return (f, written && !unchanged);
                }
                // Keep the last good copy, if any.
                Err(e) => f.error = Some(e),
            }
        }
        Ok(resp) if resp.status() == 404 => {
            // Gone from the repository: so is the game.
            f.error = Some("not found".into());
            f.game = None;
            f.etag = None;
        }
        Ok(resp) => f.error = Some(format!("HTTP {}", resp.status())),
        Err(e) => f.error = Some(e.to_string()),
    }
    (f, false)
}

/// The background job: refresh, then reload the games when anything changed.
pub async fn run(state: AppState) {
    let Some(cfg) = state.cfg.catalog.clone() else { return };
    let every = Duration::from_secs(cfg.refresh_minutes.max(1) * 60);
    loop {
        let (c, k) = (cfg.clone(), Cache::new(&state.cfg.data_dir));
        let changed = tokio::task::spawn_blocking(move || refresh(&c, &k, &Endpoints::default())).await.unwrap_or(false);
        if changed {
            state.reload_games_now();
        }
        tokio::time::sleep(every).await;
    }
}

/// `GET /api/v1/catalog`: where the games come from and what was rejected.
pub async fn status(axum::extract::State(state): axum::extract::State<AppState>) -> axum::Json<serde_json::Value> {
    let mut origin = state.games.read().unwrap().origin.clone();
    origin.retain(|id, _| crate::access::visible(&state, id));
    let catalog = state.cfg.catalog.as_ref().map(|_| Cache::new(&state.cfg.data_dir).load_status());
    axum::Json(serde_json::json!({ "catalog": catalog, "origin": origin }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROVENANCE: &str = "[provenance]\nmethod = \"observation\"\nurl = \"https://example.org/demo/PROVENANCE.md\"\nlicence = \"MIT\"\n";
    const DEMO: &str = concat!(
        "id = \"demo\"\nname = \"Demo\"\ntagline = \"From GitHub\"\n",
        "[provenance]\nmethod = \"observation\"\nurl = \"https://example.org/demo/PROVENANCE.md\"\nlicence = \"MIT\"\n"
    );

    #[test]
    fn a_descriptor_without_provenance_is_taken() {
        let bare = "id = \"demo\"\nname = \"Demo\"\ntagline = \"t\"\n";
        check_descriptor("demo", bare).unwrap();
        check_descriptor("demo", DEMO).unwrap();
    }

    fn tarball(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        let pax = format!("52 comment={}\n", "fedcba98".repeat(5));
        let mut h = tar::Header::new_ustar();
        h.set_entry_type(tar::EntryType::XGlobalHeader);
        h.set_size(pax.len() as u64);
        h.set_cksum();
        b.append_data(&mut h, "pax_global_header", pax.as_bytes()).unwrap();
        for (path, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, format!("warpzone-gg-warpzone-0123abc/{path}"), *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn reads_only_the_directory() {
        let jpg: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];
        let t = tarball(&[
            ("games/demo.toml", DEMO.as_bytes()),
            ("games/art/demo.jpg", jpg),
            ("games/art/fake.jpg", b"<svg>"),
            ("games/Bad Name.toml", b"x"),
            ("games/sub/deep.toml", b"x"),
            ("docs/other.toml", b"x"),
            ("README.md", b"x"),
        ]);
        let s = read_tarball(&t[..], "games").unwrap();
        assert_eq!(s.commit, Some("fedcba98".repeat(5)));
        assert_eq!(s.descriptors.keys().collect::<Vec<_>>(), ["demo"]);
        assert_eq!(s.art.keys().collect::<Vec<_>>(), ["demo"]);
        assert_eq!(s.rejected.keys().collect::<Vec<_>>(), ["Bad Name.toml", "art/fake.jpg"]);
    }

    #[test]
    fn local_wins_over_files_over_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path());
        let local = dir.path().join("local");
        for (d, tag) in [(cache.dir(), "catalog"), (cache.files(), "file"), (local.clone(), "local")] {
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(format!("{tag}-only.toml")), format!("id = \"{tag}-only\"\nname = \"x\"\ntagline = \"{tag}\"\n{PROVENANCE}")).unwrap();
            std::fs::write(d.join("both.toml"), format!("id = \"both\"\nname = \"x\"\ntagline = \"{tag}\"\n{PROVENANCE}")).unwrap();
        }
        // Invalid in the local directory: skipped, so the catalog's copy stays.
        std::fs::write(local.join("catalog-only.toml"), "id = \"catalog-only\"\nname = 3").unwrap();
        let (games, origin) = merged(&local, Some(&cache));
        assert_eq!(games["both"].tagline, "local");
        assert_eq!(games["catalog-only"].tagline, "catalog");
        assert_eq!(origin["file-only"], Origin::File);
        assert_eq!(origin["both"], Origin::Local);
        assert_eq!(games.len(), 4);
    }

    /// A tiny HTTP server answering from a table, honouring If-None-Match.
    fn serve(routes: Vec<(String, String, Vec<u8>)>) -> String {
        use std::io::Write;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut buf = vec![0u8; 8192];
                let n = c.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                let inm = req.lines().find_map(|l| l.strip_prefix("If-None-Match: ").or_else(|| l.strip_prefix("if-none-match: "))).map(str::trim);
                let resp = match routes.iter().find(|(p, _, _)| *p == path) {
                    Some((_, etag, _)) if inm == Some(etag.as_str()) => {
                        "HTTP/1.1 304 Not Modified\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_bytes().to_vec()
                    }
                    Some((_, etag, body)) => {
                        let mut r = format!("HTTP/1.1 200 OK\r\nETag: {etag}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
                        r.extend_from_slice(body);
                        r
                    }
                    None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                };
                let _ = c.write_all(&resp);
            }
        });
        url
    }

    #[test]
    fn refresh_fetches_validates_and_keeps_the_last_good_copy() {
        let good = tarball(&[("games/demo.toml", DEMO.as_bytes()), ("games/broken.toml", b"id = \"broken\"\nname = 1\n")]);
        let other = format!("id = \"other\"\nname = \"Other\"\ntagline = \"In its own repo\"\n{PROVENANCE}");
        let url = serve(vec![
            ("/o/r/tar.gz/refs/heads/main".into(), "\"t1\"".into(), good),
            ("/o/game/HEAD/packaging/other.toml".into(), "\"f1\"".into(), other.as_bytes().to_vec()),
        ]);
        let ep = Endpoints { codeload: url.clone(), raw: url.clone() };
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path());
        let cfg = CatalogConfig {
            github: "o/r".into(),
            branch: "main".into(),
            path: "games".into(),
            refresh_minutes: 5,
            files: vec!["o/game/packaging/other.toml".into(), "o/game/packaging/missing.toml".into()],
            token_file: None,
        };
        assert!(refresh(&cfg, &cache, &ep));
        let st = cache.load_status();
        assert_eq!(st.games, ["demo"]);
        assert!(st.rejected.contains_key("broken.toml"), "{st:?}");
        assert_eq!(st.commit, Some("fedcba98".repeat(5)));
        assert_eq!(st.files[0].game.as_deref(), Some("other"));
        assert_eq!(st.files[1].error.as_deref(), Some("not found"));
        let (games, origin) = merged(&dir.path().join("none"), Some(&cache));
        assert_eq!(games.keys().collect::<Vec<_>>(), ["demo", "other"]);
        assert_eq!(origin["other"], Origin::File);
        // Second round: everything answers 304, nothing changes.
        assert!(!refresh(&cfg, &cache, &ep));
        assert_eq!(cache.load_status().games, ["demo"]);
        // The repository becomes unreachable: the snapshot stays.
        let gone = Endpoints { codeload: "http://127.0.0.1:9".into(), raw: "http://127.0.0.1:9".into() };
        assert!(!refresh(&cfg, &cache, &gone));
        let st = cache.load_status();
        assert!(st.error.is_some());
        assert_eq!(merged(&dir.path().join("none"), Some(&cache)).0.len(), 2);
        // A source removed from the config takes its game along.
        let fewer = CatalogConfig { files: vec![], ..cfg };
        assert!(refresh(&fewer, &cache, &ep));
        assert_eq!(merged(&dir.path().join("none"), Some(&cache)).0.keys().collect::<Vec<_>>(), ["demo"]);
    }

    #[test]
    fn an_empty_directory_does_not_wipe_the_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path());
        let mut st = Status::default();
        install_snapshot(&cache, read_tarball(&tarball(&[("games/demo.toml", DEMO.as_bytes())])[..], "games").unwrap(), &mut st).unwrap();
        let url = serve(vec![("/o/r/tar.gz/refs/heads/main".into(), "\"t2\"".into(), tarball(&[("README.md", b"x")]))]);
        let cfg = CatalogConfig { github: "o/r".into(), branch: "main".into(), path: "games".into(), refresh_minutes: 5, files: vec![], token_file: None };
        refresh(&cfg, &cache, &Endpoints { codeload: url.clone(), raw: url });
        assert!(cache.load_status().error.unwrap().contains("no descriptors"));
        assert_eq!(load_dir(&cache.dir()).len(), 1);
    }
}
