//! Installing and updating games from their releases.
//!
//! For a game on GitHub the Warpzone server only says *which* release is
//! current. The installer asks GitHub itself for the asset, its SHA-256 digest
//! and the release's checksum file, so the server does not vouch for the
//! binaries. A **hosted** game (`[install] hosted = true`) lives on the Warpzone
//! server, and the hash comes from there too: it detects damage in transit, but
//! whoever controls that server controls what runs here. Descriptors with a
//! `minisign_key` additionally require a valid `<asset>.minisig` signature, from
//! wherever the release comes.
//!
//! Layout: `<home>/games/<game>/<version>/` (unpacked release), `current`
//! (the version that runs) and `.warpzone-managed` in each version directory,
//! which tells the game's own updater to stay silent: the launcher updates
//! games it installed.
//!
//! Replays need the exact build they were recorded with, so [`install_build`]
//! fetches one version next to the others without touching `current`. Those
//! directories hold [`PINNED_MARKER`] and survive updates. Start one with
//! [`installed_version`] and [`launch`].

use crate::api::Api;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use warpzone_protocol::api::{AssetInfo, ReleaseInfo};
use warpzone_protocol::descriptor::{GameDescriptor, glob_match};

/// Marker file name in a launcher-managed install.
pub const MANAGED_MARKER: &str = ".warpzone-managed";
/// Marker file in a version kept for its replays: updates leave it alone.
pub const PINNED_MARKER: &str = ".warpzone-pinned";

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Installed {
    pub game: String,
    pub version: String,
    pub platform: String,
    pub asset: String,
    pub sha256: String,
    /// What vouched for the download: `github-digest`, `checksum-file`,
    /// `server-sha256` (a hosted release) or `https-only` (the release
    /// publishes no checksum).
    #[serde(default)]
    pub verified_by: String,
    pub installed: i64,
    /// The release's rules numbers (`wz publish --rules`); one string in
    /// what launchers before 0.3.86 wrote.
    #[serde(default, with = "warpzone_protocol::api::rules_list", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    #[serde(skip)]
    pub dir: PathBuf,
}

/// `linux`, `deck` (SteamOS), `windows` or `macos`.
pub fn platform() -> &'static str {
    if cfg!(windows) {
        return "windows";
    }
    if cfg!(target_os = "macos") {
        return "macos";
    }
    if std::fs::read_to_string("/etc/os-release").is_ok_and(|s| s.lines().any(|l| l == "ID=steamos" || l == "ID=\"steamos\"")) {
        return "deck";
    }
    "linux"
}

/// Asset for this platform (the Deck falls back to the Linux build).
pub fn asset_for<'a>(release: &'a ReleaseInfo, platform: &str) -> Option<(&'a str, &'a warpzone_protocol::api::AssetInfo)> {
    release
        .assets
        .get_key_value(platform)
        .or_else(|| if platform == "deck" { release.assets.get_key_value("linux") } else { None })
        .map(|(k, v)| (k.as_str(), v))
}

pub fn installed(game: &str) -> Option<Installed> {
    let v = std::fs::read_to_string(crate::paths::game_dir(game).join("current")).ok()?;
    installed_version(game, v.trim())
}

/// A version can come out of a replay's header: it stays one directory name.
fn one_directory(version: &str) -> bool {
    !version.is_empty() && !version.starts_with('.') && !version.contains(['/', '\\'])
}

/// One installed version of a game, whichever is current.
pub fn installed_version(game: &str, version: &str) -> Option<Installed> {
    if !one_directory(version) {
        return None;
    }
    let vdir = crate::paths::game_dir(game).join(version);
    let t = std::fs::read_to_string(vdir.join(MANAGED_MARKER)).ok()?;
    let mut i: Installed = serde_json::from_str(&t).ok()?;
    i.dir = vdir;
    Some(i)
}

/// The installed versions of a game, in no particular order.
pub fn installed_versions(game: &str) -> Vec<Installed> {
    let dirs = std::fs::read_dir(crate::paths::game_dir(game)).into_iter().flatten().flatten();
    dirs.filter_map(|e| installed_version(game, e.file_name().to_str()?)).collect()
}

/// SHA-256 of an asset as GitHub states it: the API's `digest` field, else
/// the release's checksum file.
pub fn github_digest(api: &Api, repo: &str, version: &str, asset: &str, checksums: Option<&str>) -> Result<Option<(String, &'static str)>> {
    for tag in [format!("v{version}"), version.to_string()] {
        let url = format!("https://api.github.com/repos/{repo}/releases/tags/{tag}");
        let Ok(bytes) = api.fetch(&url, 4 * 1024 * 1024) else { continue };
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| Error::Other(e.to_string()))?;
        let assets = v["assets"].as_array().cloned().unwrap_or_default();
        if let Some(d) = assets.iter().find(|a| a["name"] == asset).and_then(|a| a["digest"].as_str())
            && let Some(h) = d.strip_prefix("sha256:")
        {
            return Ok(Some((h.to_string(), "github-digest")));
        }
        if let Some(pattern) = checksums
            && let Some(url) =
                assets.iter().find(|a| a["name"].as_str().is_some_and(|n| glob_match(pattern, n))).and_then(|a| a["browser_download_url"].as_str())
        {
            let text = String::from_utf8_lossy(&api.fetch(url, 1024 * 1024)?).to_string();
            for line in text.lines() {
                let mut parts = line.split_whitespace();
                if let (Some(h), Some(n)) = (parts.next(), parts.next())
                    && n.trim_start_matches('*') == asset
                {
                    return Ok(Some((h.to_lowercase(), "checksum-file")));
                }
            }
        }
        return Ok(None);
    }
    Ok(None)
}

/// The hash a hosted release states for an asset. Without one nothing installs.
fn hosted_digest(asset: &AssetInfo) -> Result<(String, &'static str)> {
    let sha = asset.sha256.as_ref().ok_or_else(|| Error::Other(format!("the server states no checksum for {}; not installing", asset.name)))?;
    Ok((sha.clone(), "server-sha256"))
}

/// What the launcher's own update is checked against. `own_server`: the build
/// has an instance of its own ([`crate::OWN_DEFAULT_SERVER`]); only then does a
/// hosted release count, so a project build never takes the word of whichever
/// server it was pointed at.
fn launcher_digest(api: &Api, repo: &str, release: &ReleaseInfo, asset: &AssetInfo, own_server: bool) -> Result<Option<(String, &'static str)>> {
    if !release.hosted {
        return github_digest(api, repo, &release.version, &asset.name, Some("SHA256SUMS"));
    }
    if !own_server {
        return Err(Error::Other("this build only updates from its GitHub releases, not from a server's hosted release".into()));
    }
    hosted_digest(asset).map(Some)
}

/// The AppImage this program runs from. The runtime sets `$APPIMAGE` and
/// `$APPDIR`, but children inherit them: started from another AppImage (a
/// terminal inside some other app) they name that one, which must never be
/// taken for ours, let alone replaced. It counts only if `exe` is inside `$APPDIR`.
fn own_appimage(image: Option<OsString>, appdir: Option<OsString>, exe: Option<&Path>) -> Option<PathBuf> {
    let image = image.filter(|i| !i.is_empty())?;
    let appdir = appdir.filter(|d| !d.is_empty())?;
    exe?.starts_with(appdir).then(|| PathBuf::from(image))
}

/// The AppImage this program runs from, if it does.
pub fn running_appimage() -> Option<PathBuf> {
    own_appimage(std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"), std::env::current_exe().ok().as_deref())
}

/// The file the running program was started from: the AppImage itself when
/// running from one ([`running_appimage`]), else the executable. Use it for
/// shortcuts, autostart and URI handlers.
pub fn launcher_path() -> std::io::Result<PathBuf> {
    match running_appimage() {
        Some(a) => Ok(a),
        None => std::env::current_exe(),
    }
}

/// Update a running AppImage in place: download the release's `appimage`
/// asset next to it, verify it (GitHub's digest, or the hash of a hosted
/// release in a build with its own server), then rename it over the old file (the running copy stays mounted until it exits). Takes effect
/// on the next start.
pub fn self_update_appimage(api: &Api, repo: &str, release: &ReleaseInfo, appimage: &Path) -> Result<String> {
    let asset = release.assets.get("appimage").ok_or_else(|| Error::Other("the release has no AppImage".into()))?;
    let digest = launcher_digest(api, repo, release, asset, crate::OWN_DEFAULT_SERVER)?;
    let digest = digest.ok_or_else(|| Error::Other(format!("GitHub states no checksum for {}; not updating", asset.name)))?;
    let new = appimage.with_extension("AppImage.new");
    api.fetch_to(&asset.url, Some(&digest.0), &new, &mut |_| {})?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    if let Err(e) = std::fs::rename(&new, appimage) {
        let _ = std::fs::remove_file(&new);
        return Err(Error::Other(format!("cannot replace {}: {e}", appimage.display())));
    }
    Ok(release.version.clone())
}

/// Replace the running launcher (or any self-contained tool) with the asset
/// of `release` for this platform: verified like [`self_update_appimage`],
/// unpacked, and the file named `binary` swapped in. Takes effect on the next start.
pub fn self_update(api: &Api, repo: &str, release: &ReleaseInfo, binary: &str) -> Result<String> {
    let exe = std::env::current_exe()?;
    let (_, asset) = asset_for(release, platform()).ok_or_else(|| Error::Other("no launcher build for this platform".into()))?;
    let digest = launcher_digest(api, repo, release, asset, crate::OWN_DEFAULT_SERVER)?;
    let dir = exe.parent().ok_or_else(|| Error::Other("cannot locate the launcher".into()))?;
    let staging = dir.join(".warpzone-update");
    // A download that broke off is continued: only its part stays.
    keep_only(&staging, &asset.name);
    let file = staging.join(&asset.name);
    api.fetch_to(&asset.url, digest.as_ref().map(|d| d.0.as_str()), &file, &mut |_| {})?;
    let unpacked = staging.join("files");
    if asset.name.ends_with(".zip") {
        crate::modstore::unzip_safe(&file, &unpacked)?;
    } else {
        untar_stream(&mut std::fs::File::open(&file)?, &unpacked)?;
    }
    let mut found = None;
    let mut stack = vec![unpacked.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name().to_string_lossy() == binary {
                found = Some(e.path());
            }
        }
    }
    let new = found.ok_or_else(|| Error::Other(format!("{binary} not found in {}", asset.name)))?;
    // Windows cannot overwrite a running executable but can rename it.
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old)?;
    if let Err(e) = std::fs::copy(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
        let _ = std::fs::remove_file(&old);
    }
    // Inside Warpzone.app: the bundle's Info.plist and signature go with the
    // binary (its signature names them; the links' scheme lives there).
    if cfg!(target_os = "macos")
        && let (Some(new_contents), Some(contents)) = (new.parent().and_then(Path::parent), dir.parent())
        && contents.file_name().is_some_and(|n| n == "Contents")
    {
        for rel in ["Info.plist", "_CodeSignature/CodeResources", "Resources/warpzone.icns"] {
            let from = new_contents.join(rel);
            if from.is_file() {
                if let Some(p) = contents.join(rel).parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = std::fs::copy(&from, contents.join(rel));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&staging);
    Ok(release.version.clone())
}

/// Download, verify and unpack `release` into `<game>/.staging/files`, ready to
/// be renamed into place with its [`MANAGED_MARKER`] written.
fn stage(api: &Api, desc: &GameDescriptor, release: &ReleaseInfo, progress: &mut dyn FnMut(u64)) -> Result<PathBuf> {
    let inst = desc.install.as_ref().ok_or_else(|| Error::Other(format!("{} has no installer source", desc.name)))?;
    let platform = platform();
    let (plat, asset) = asset_for(release, platform).ok_or_else(|| Error::Other(format!("{} has no build for {platform}", desc.name)))?;
    let digest =
        if inst.hosted { Some(hosted_digest(asset)?) } else { github_digest(api, &inst.github, &release.version, &asset.name, inst.checksums.as_deref())? };
    let staging = crate::paths::game_dir(&desc.id).join(".staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let unpacked = staging.join("files");
    let is_tar = asset.name.ends_with(".tar.gz") || asset.name.ends_with(".tgz");
    // Into a file that outlives the staging (2026-12-17: downloads continue
    // where they broke off instead of starting over): `.download/`, which
    // keeps only the part of the asset in progress.
    let downloads = crate::paths::game_dir(&desc.id).join(".download");
    keep_only(&downloads, &asset.name);
    let file = downloads.join(&asset.name);
    let sha = api.fetch_to(&asset.url, digest.as_ref().map(|d| d.0.as_str()), &file, progress)?;
    if let Some(pk) = &inst.minisign_key {
        let sig_url = format!("{}.minisig", asset.url);
        let sig = String::from_utf8_lossy(&api.fetch(&sig_url, 64 * 1024)?).to_string();
        verify_minisign(pk, &sig, &std::fs::read(&file)?)?;
    }
    if inst.unpack == "file" || !(is_tar || asset.name.ends_with(".zip")) {
        std::fs::create_dir_all(&unpacked)?;
        std::fs::rename(&file, unpacked.join(&asset.name))?;
    } else if is_tar {
        untar_stream(&mut std::fs::File::open(&file)?, &unpacked)?;
    } else {
        crate::modstore::unzip_safe(&file, &unpacked)?;
    }
    let _ = std::fs::remove_dir_all(&downloads);
    if digest.is_none() {
        log::warn!("{}: GitHub states no checksum for {}; installed by its HTTPS download alone", desc.id, asset.name);
    }
    let info = Installed {
        game: desc.id.clone(),
        version: release.version.clone(),
        platform: plat.to_string(),
        asset: asset.name.clone(),
        sha256: sha,
        verified_by: digest.map(|d| d.1).unwrap_or("https-only").to_string(),
        installed: warpzone_protocol::now(),
        rules: release.rules.clone(),
        dir: PathBuf::new(),
    };
    std::fs::write(unpacked.join(MANAGED_MARKER), serde_json::to_vec_pretty(&info).unwrap())?;
    Ok(unpacked)
}

/// Install (or update to) `release`. `progress(bytes)` while downloading.
pub fn install(api: &Api, desc: &GameDescriptor, release: &ReleaseInfo, progress: &mut dyn FnMut(u64)) -> Result<Installed> {
    let unpacked = stage(api, desc, release, progress)?;
    let gdir = crate::paths::game_dir(&desc.id);
    let staging = gdir.join(".staging");
    let dest = gdir.join(&release.version);
    // A version kept for its replays stays kept when it also becomes current.
    if dest.join(PINNED_MARKER).exists() {
        std::fs::write(unpacked.join(PINNED_MARKER), b"")?;
    }
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&unpacked, &dest)?;
    let previous = std::fs::read_to_string(gdir.join("current")).ok().map(|s| s.trim().to_string());
    crate::paths::write_atomic(&gdir.join("current"), release.version.as_bytes())?;
    if let Some(prev) = previous.as_deref() {
        crate::paths::write_atomic(&gdir.join("previous"), prev.as_bytes())?;
    }
    // Keep the current and the previous version (rollback) and what replays
    // pinned; drop older ones.
    if let Ok(rd) = std::fs::read_dir(&gdir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir()
                && n != release.version
                && Some(n.as_str()) != previous.as_deref()
                && !n.starts_with('.')
                && !e.path().join(PINNED_MARKER).exists()
            {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&staging);
    installed(&desc.id).ok_or_else(|| Error::Other("install did not complete".into()))
}

/// The release of an exact version: from the server for a hosted game (which
/// keeps only the newest one's files: an older one comes without assets), else
/// from GitHub, since a server only knows the newest one there. Asset names come from the descriptor's patterns, as on the server.
pub fn release_of(api: &Api, desc: &GameDescriptor, version: &str) -> Result<ReleaseInfo> {
    let inst = desc.install.as_ref().ok_or_else(|| Error::Other(format!("{} has no installer source", desc.name)))?;
    if inst.hosted {
        return api.release_version(&desc.id, version);
    }
    for tag in [format!("v{version}"), version.to_string()] {
        let url = format!("https://api.github.com/repos/{}/releases/tags/{tag}", inst.github);
        let Ok(bytes) = api.fetch(&url, 4 * 1024 * 1024) else { continue };
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| Error::Other(e.to_string()))?;
        return Ok(release_from_github(&v, inst, version));
    }
    Err(Error::Other(format!("{} has no release {version}", desc.name)))
}

fn release_from_github(v: &serde_json::Value, inst: &warpzone_protocol::descriptor::Install, version: &str) -> ReleaseInfo {
    let list = v["assets"].as_array().cloned().unwrap_or_default();
    let found = |pattern: &str| list.iter().find(|a| a["name"].as_str().is_some_and(|n| glob_match(pattern, n)));
    let assets = inst
        .assets
        .iter()
        .filter_map(|(platform, pattern)| {
            let a = found(pattern)?;
            let asset = AssetInfo {
                name: a["name"].as_str()?.to_string(),
                url: a["browser_download_url"].as_str()?.to_string(),
                size: a["size"].as_u64().unwrap_or(0),
                sha256: None,
            };
            Some((platform.clone(), asset))
        })
        .collect();
    ReleaseInfo {
        notes_i18n: Default::default(),
        version: version.to_string(),
        name: v["name"].as_str().unwrap_or(version).to_string(),
        published: v["published_at"].as_str().unwrap_or("").to_string(),
        prerelease: v["prerelease"].as_bool().unwrap_or(false),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        assets,
        checksums: inst.checksums.as_deref().and_then(found).and_then(|a| a["browser_download_url"].as_str()).map(String::from),
        notes: v["body"].as_str().unwrap_or("").to_string(),
        hosted: false,
        rules: Vec::new(),
    }
}

/// The build `version` of a game, for a replay recorded with it: fetched from its
/// release if it is not here, verified like any install, and kept next to
/// the others without touching `current`. Start it with [`launch`].
pub fn install_build(api: &Api, desc: &GameDescriptor, version: &str, progress: &mut dyn FnMut(u64)) -> Result<Installed> {
    if !one_directory(version) {
        return Err(Error::Other(format!("{version:?} is not a version")));
    }
    if let Some(i) = installed_version(&desc.id, version) {
        if !i.dir.join(PINNED_MARKER).exists() {
            std::fs::write(i.dir.join(PINNED_MARKER), b"")?;
        }
        return Ok(i);
    }
    let release = release_of(api, desc, version)?;
    let unpacked = stage(api, desc, &release, progress)?;
    std::fs::write(unpacked.join(PINNED_MARKER), b"")?;
    let gdir = crate::paths::game_dir(&desc.id);
    std::fs::rename(&unpacked, gdir.join(version))?;
    let _ = std::fs::remove_dir_all(gdir.join(".staging"));
    installed_version(&desc.id, version).ok_or_else(|| Error::Other("install did not complete".into()))
}

/// Go back to the version installed before the last update.
pub fn rollback(game: &str) -> Result<Installed> {
    let gdir = crate::paths::game_dir(game);
    let prev = std::fs::read_to_string(gdir.join("previous")).map_err(|_| Error::Other("no previous version to go back to".into()))?;
    let prev = prev.trim();
    if !gdir.join(prev).is_dir() {
        return Err(Error::Other("the previous version is gone".into()));
    }
    let cur = std::fs::read_to_string(gdir.join("current")).unwrap_or_default();
    crate::paths::write_atomic(&gdir.join("current"), prev.as_bytes())?;
    crate::paths::write_atomic(&gdir.join("previous"), cur.trim().as_bytes())?;
    installed(game).ok_or_else(|| Error::Other("rollback failed".into()))
}

pub fn uninstall(game: &str) -> Result<()> {
    let d = crate::paths::game_dir(game);
    if d.exists() {
        std::fs::remove_dir_all(d)?;
    }
    Ok(())
}

/// Resolve the descriptor's executable for this install (`*` matches one
/// path segment).
pub fn executable(desc: &GameDescriptor, inst: &Installed) -> Option<PathBuf> {
    let launch = desc.launch.as_ref()?;
    let pattern = launch.exec.get(&inst.platform).or_else(|| if inst.platform == "deck" { launch.exec.get("linux") } else { None })?;
    find_file(&inst.dir, pattern)
}

/// The first file under `dir` that the relative `pattern` names, where `*`
/// in a segment matches within that segment (`d2d-*/art/x.png`). Used for
/// `[launch] exec` and achievement icons (0.3.52).
pub fn find_file(dir: &Path, pattern: &str) -> Option<PathBuf> {
    let mut dirs = vec![dir.to_path_buf()];
    for seg in pattern.split('/').filter(|s| !s.is_empty() && *s != ".") {
        let mut next = Vec::new();
        for d in &dirs {
            if seg.contains('*') {
                if let Ok(rd) = std::fs::read_dir(d) {
                    let mut found: Vec<PathBuf> = rd.flatten().filter(|e| glob_match(seg, &e.file_name().to_string_lossy())).map(|e| e.path()).collect();
                    found.sort();
                    next.extend(found);
                }
            } else {
                let p = d.join(seg);
                if p.exists() {
                    next.push(p);
                }
            }
        }
        dirs = next;
    }
    dirs.into_iter().find(|p| p.is_file())
}

/// Start the game. `extra` are added after the descriptor's own `args`.
pub fn launch(desc: &GameDescriptor, inst: &Installed, extra: &[String]) -> Result<std::process::Child> {
    launch_env(desc, inst, extra, &[])
}

/// Environment variable through which the launcher hands a found data source
/// (`[[data]]` requirement `id`) to the game: `WARPZONE_DATA_<ID>` with the id
/// upper-cased and `-`/`.` as `_` (`rom` → `WARPZONE_DATA_ROM`). Set on every
/// start while the launcher knows a source, so a game can import or simply
/// use the files the launcher found.
pub fn data_env_name(req_id: &str) -> String {
    format!("WARPZONE_DATA_{}", req_id.to_ascii_uppercase().replace(['-', '.'], "_"))
}

/// The game's output of its most recent start (stdout and stderr).
pub fn log_path(game: &str) -> PathBuf {
    crate::paths::game_dir(game).join("last-run.log")
}

/// The last `lines` lines of [`log_path`].
pub fn log_tail(game: &str, lines: usize) -> String {
    let text = std::fs::read_to_string(log_path(game)).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Start the game with extra arguments and environment; its output goes to
/// [`log_path`] so a launcher can show why a start failed.
pub fn launch_env(desc: &GameDescriptor, inst: &Installed, extra: &[String], env: &[(String, String)]) -> Result<std::process::Child> {
    let exe = executable(desc, inst).ok_or_else(|| Error::Other(format!("cannot find the {} executable in {}", desc.name, inst.dir.display())))?;
    let mut cmd = std::process::Command::new(&exe);
    cmd.current_dir(exe.parent().unwrap_or(&inst.dir));
    if let Some(l) = &desc.launch {
        cmd.args(&l.args);
    }
    cmd.args(extra);
    cmd.env("WARPZONE_LAUNCHED", "1");
    cmd.env("WARPZONE_SERVER", crate::server_url());
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Ok(mut log) = std::fs::File::create(log_path(&desc.id)) {
        use std::io::Write;
        let _ = writeln!(log, "# {} {} — {} {}", desc.name, inst.version, exe.display(), extra.join(" "));
        if let Ok(err) = log.try_clone() {
            cmd.stdout(log).stderr(err);
        }
    }
    Ok(cmd.spawn()?)
}

/// Empty `dir` (made if missing) but for `name` and its `.part` files, so a
/// download of `name` that broke off continues and older ones go.
fn keep_only(dir: &Path, name: &str) {
    let _ = std::fs::create_dir_all(dir);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n == name || n.strip_prefix(name).is_some_and(|rest| rest.starts_with(".part")) {
            continue;
        }
        let _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
    }
}

/// Unpack a .tar.gz stream with path and link checks.
fn untar_stream(r: &mut dyn std::io::Read, dest: &Path) -> Result<()> {
    let mut t = tar::Archive::new(flate2::read::GzDecoder::new(r));
    std::fs::create_dir_all(dest)?;
    for e in t.entries()? {
        let mut e = e?;
        let path = e.path()?.to_path_buf();
        if path.is_absolute() || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err(Error::Other(format!("unsafe path in archive: {}", path.display())));
        }
        let kind = e.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            // Release tarballs carry library symlinks (libSDL2.so -> ...): allow
            // only relative ones that stay inside the archive.
            let target = e.link_name()?.map(|p| p.to_path_buf()).unwrap_or_default();
            if target.is_absolute() || target.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                return Err(Error::Other(format!("unsafe link in archive: {}", path.display())));
            }
        }
        e.unpack_in(dest)?;
    }
    Ok(())
}

/// Check a minisign signature. `public_key` is the base64 key line
/// (`RWQ...`) as `minisign -G` prints it.
fn verify_minisign(public_key: &str, sig: &str, data: &[u8]) -> Result<()> {
    let pk = minisign_verify::PublicKey::from_base64(public_key.trim()).map_err(|e| Error::Other(format!("bad minisign key: {e}")))?;
    let sig = minisign_verify::Signature::decode(sig).map_err(|e| Error::Other(format!("bad signature file: {e}")))?;
    pk.verify(data, &sig, false).map_err(|e| Error::Other(format!("release signature does not verify: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[test]
    fn find_file_follows_a_versioned_top_folder() {
        let d = std::env::temp_dir().join(format!("wz-find-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("d2d-0.0.21-Linux-x86_64/art")).unwrap();
        std::fs::write(d.join("d2d-0.0.21-Linux-x86_64/art/first.png"), b"png").unwrap();
        std::fs::write(d.join("plain.png"), b"png").unwrap();
        assert_eq!(find_file(&d, "d2d-*/art/first.png"), Some(d.join("d2d-0.0.21-Linux-x86_64/art/first.png")));
        assert_eq!(find_file(&d, "./plain.png"), Some(d.join("plain.png")));
        assert_eq!(find_file(&d, "*/art/missing.png"), None);
        assert_eq!(find_file(&d, "d2d-*/art"), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_inherited_appimage_is_not_ours() {
        let os = |s: &str| Some(OsString::from(s));
        let image = os("/apps/Warpzone.AppImage");
        let inside = Path::new("/tmp/.mount_Warp1/usr/bin/warpzone");
        assert_eq!(own_appimage(image.clone(), os("/tmp/.mount_Warp1"), Some(inside)), Some(PathBuf::from("/apps/Warpzone.AppImage")));
        // Started from a terminal in some other AppImage: that one is not to be touched.
        let elsewhere = Path::new("/u/me/Applications/Warpzone/warpzone");
        assert_eq!(own_appimage(os("/apps/Other.AppImage"), os("/tmp/.mount_Other"), Some(elsewhere)), None);
        assert_eq!(own_appimage(image.clone(), None, Some(inside)), None);
        assert_eq!(own_appimage(image.clone(), os(""), Some(inside)), None);
        assert_eq!(own_appimage(os(""), os("/tmp/.mount_Warp1"), Some(inside)), None);
        assert_eq!(own_appimage(None, os("/tmp/.mount_Warp1"), Some(inside)), None);
        assert_eq!(own_appimage(image, os("/tmp/.mount_Warp1"), None), None);
    }

    #[test]
    fn a_hosted_launcher_only_counts_in_a_build_with_its_own_server() {
        let api = Api::new("http://127.0.0.1:9", Arc::new(crate::identity::Identity::generate()));
        let mut asset = AssetInfo { name: "w.tar.gz".into(), url: "u".into(), size: 1, sha256: Some("ab".repeat(32)) };
        let mut r = ReleaseInfo {
            notes_i18n: Default::default(),
            version: "1".into(),
            name: "".into(),
            published: "".into(),
            prerelease: false,
            page: "".into(),
            assets: BTreeMap::new(),
            checksums: None,
            notes: String::new(),
            hosted: true,
            rules: Vec::new(),
        };
        let got = launcher_digest(&api, "o/r", &r, &asset, true).unwrap().unwrap();
        assert_eq!(got, ("ab".repeat(32), "server-sha256"));
        assert!(launcher_digest(&api, "o/r", &r, &asset, false).is_err(), "a project build does not take a server's word");
        asset.sha256 = None;
        assert!(launcher_digest(&api, "o/r", &r, &asset, true).is_err(), "no hash, no update");
        // A GitHub release: a stated hash is not even looked at, GitHub is asked.
        asset.sha256 = Some("ab".repeat(32));
        r.hosted = false;
        assert_eq!(launcher_digest(&api, "o/r", &r, &asset, true).ok().flatten().map(|d| d.1), None);
    }

    #[test]
    fn a_release_is_read_from_github_by_the_descriptor_patterns() {
        let inst: warpzone_protocol::descriptor::Install = serde_json::from_value(serde_json::json!({
            "github": "o/r", "assets": { "linux": "g-*-linux.tar.gz", "windows": "g-*-win.zip", "macos": "g-*-mac.zip" }, "checksums": "SHA256SUMS"
        }))
        .unwrap();
        let v = serde_json::json!({
            "name": "One", "prerelease": false, "html_url": "p", "published_at": "2026-01-01", "body": "notes",
            "assets": [
                { "name": "g-1.0-linux.tar.gz", "browser_download_url": "https://x/l", "size": 5 },
                { "name": "g-1.0-win.zip", "browser_download_url": "https://x/w", "size": 6 },
                { "name": "SHA256SUMS", "browser_download_url": "https://x/s", "size": 7 }
            ]
        });
        let r = release_from_github(&v, &inst, "1.0");
        assert_eq!(r.version, "1.0");
        assert_eq!(r.assets["linux"].url, "https://x/l");
        assert_eq!(r.assets["windows"].size, 6);
        assert!(!r.assets.contains_key("macos"));
        assert_eq!(r.checksums.as_deref(), Some("https://x/s"));
    }

    #[test]
    fn a_version_from_a_replay_stays_one_directory() {
        for v in ["", "..", "../other", "a/b", "a\\b", ".staging"] {
            assert!(installed_version("demo", v).is_none(), "{v}");
        }
    }

    #[test]
    fn deck_falls_back_to_linux() {
        let mut assets = BTreeMap::new();
        assets.insert("linux".to_string(), AssetInfo { name: "x.tar.gz".into(), url: "u".into(), size: 1, sha256: None });
        let r = ReleaseInfo {
            notes_i18n: Default::default(),
            version: "1".into(),
            name: "".into(),
            published: "".into(),
            prerelease: false,
            page: "".into(),
            assets,
            checksums: None,
            notes: String::new(),
            hosted: false,
            rules: Vec::new(),
        };
        assert_eq!(asset_for(&r, "deck").unwrap().0, "linux");
        assert!(asset_for(&r, "windows").is_none());
    }
}
