//! The Steam compatibility tool "Warpzone" (Linux, Steam Deck).
//!
//! Installed into `<steam>/compatibilitytools.d/Warpzone/`, it shows up in a
//! game's Steam properties under *Compatibility* next to Proton. Steam then
//! starts `warpzone-compat <verb> <the game's command line>` in the game's
//! install folder instead of the game; the script runs the launcher with
//! `--steam-compat`, which finds the Warpzone game for that Steam folder (a
//! `[[data]] steam` entry of its descriptor: the game's Steam folder name), installs or
//! updates it, hands it the Steam folder as its game files and starts it. The
//! launcher stays until the game ends, so Steam shows it running.
//!
//! The tool directory holds `compatibilitytool.vdf`, `toolmanifest.vdf`, the
//! script and `warpzone`: a link to this launcher (the one-click install) or
//! the launcher binary itself (`warpzone --write-steam-compat <dir>` and a
//! copy, for a hand install).
//!
//! Windows (2026-11-08): Steam has no compatibility tools there, so the same
//! start goes through the game's *Launch Options*:
//! `"<launcher>" --steam-compat run %command%`. Steam replaces `%command%`
//! with the original's executable and runs the launcher instead, which then
//! behaves exactly as above. [`set_launch_options`] writes that line into
//! `userdata/<user>/config/localconfig.vdf` for every installed Steam game
//! Warpzone has a version of (Steam closed: it rewrites the file on exit).

use std::path::{Path, PathBuf};
use warpzone_protocol::descriptor::GameDescriptor;

/// Folder name under `compatibilitytools.d` and the internal tool name.
pub const TOOL: &str = "Warpzone";
/// The second tool (2026-11-19): the same start in vanilla mode — the
/// Warpzone engine, but the game looks like the original (no warp UI, no
/// Warpzone integration or other enhancements; [`VANILLA_ARG`]).
pub const VANILLA_TOOL: &str = "Warpzone-Vanilla";
/// What the vanilla tool adds to the game's command line (and the launcher
/// passes on to the port, which reads it with `warpzone_kit::vanilla`).
pub const VANILLA_ARG: &str = "--warpzone-vanilla";
/// Launch option (or environment variable `WARPZONE_GAME`) that picks the
/// Warpzone game when the Steam folder name does not say it.
pub const GAME_ARG: &str = "--warpzone-game=";

/// Which of the two tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// "Warpzone": the port with everything Warpzone adds.
    Warpzone,
    /// "Warpzone (vanilla)": the port as the original looked.
    Vanilla,
}

impl Tool {
    pub const ALL: [Tool; 2] = [Tool::Warpzone, Tool::Vanilla];

    /// Folder name under `compatibilitytools.d` (= the internal tool name).
    pub fn folder(self) -> &'static str {
        match self {
            Tool::Warpzone => TOOL,
            Tool::Vanilla => VANILLA_TOOL,
        }
    }

    /// The name Steam shows under *Compatibility*.
    pub fn display_name(self) -> &'static str {
        match self {
            Tool::Warpzone => "Warpzone",
            Tool::Vanilla => "Warpzone (vanilla)",
        }
    }

    fn compatibilitytool_vdf(self) -> String {
        format!(
            r#""compatibilitytools"
{{
  "compat_tools"
  {{
    "{}"
    {{
      "install_path" "."
      "display_name" "{}"
      "from_oslist"  "windows"
      "to_oslist"    "linux"
    }}
  }}
}}
"#,
            self.folder(),
            self.display_name()
        )
    }

    fn script(self) -> &'static str {
        match self {
            Tool::Warpzone => SCRIPT,
            Tool::Vanilla => VANILLA_SCRIPT,
        }
    }
}

const TOOLMANIFEST_VDF: &str = r#""manifest"
{
  "version" "2"
  "commandline" "/warpzone-compat %verb%"
}
"#;

const SCRIPT: &str = r#"#!/bin/sh
# Steam compatibility tool "Warpzone": Steam runs this instead of the game.
# The launcher finds the Warpzone version of the game, updates and starts it.
here=$(dirname "$0")
exec "$here/warpzone" --steam-compat "$@"
"#;

const VANILLA_SCRIPT: &str = r#"#!/bin/sh
# Steam compatibility tool "Warpzone (vanilla)": as "Warpzone", but the game
# starts in vanilla mode (looks like the original: no warp UI, no Warpzone
# integration or other enhancements).
here=$(dirname "$0")
case "$1" in
run|waitforexitandrun)
    verb=$1
    shift
    exec "$here/warpzone" --steam-compat "$verb" --warpzone-vanilla "$@" ;;
esac
exec "$here/warpzone" --steam-compat "$@"
"#;

/// Write the tool's files into `dir` (not the `warpzone` binary or link).
pub fn write_files(dir: &Path, tool: Tool) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("compatibilitytool.vdf"), tool.compatibilitytool_vdf())?;
    std::fs::write(dir.join("toolmanifest.vdf"), TOOLMANIFEST_VDF)?;
    let script = dir.join("warpzone-compat");
    std::fs::write(&script, tool.script())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// `compatibilitytools.d/<tool>` of every Steam installation here.
pub fn tool_dirs(tool: Tool) -> Vec<PathBuf> {
    crate::steam::steam_roots().into_iter().map(|r| r.join("compatibilitytools.d").join(tool.folder())).collect()
}

fn is_tool(d: &Path) -> bool {
    d.join("toolmanifest.vdf").is_file() && d.join("warpzone").exists()
}

/// Are both tools in some Steam installation (and do they point at a launcher)?
pub fn installed() -> bool {
    Tool::ALL.iter().all(|t| tool_dirs(*t).iter().any(|d| is_tool(d)))
}

/// Install both tools into every Steam installation, `warpzone` linking to
/// `launcher`. Returns the directories written. Steam lists them after its
/// next start.
pub fn install(launcher: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for tool in Tool::ALL {
        let dirs = tool_dirs(tool);
        if dirs.is_empty() {
            return Err(std::io::Error::other("no Steam installation found on this machine"));
        }
        for d in &dirs {
            write_files(d, tool)?;
            link_launcher(d, launcher)?;
        }
        written.extend(dirs);
    }
    Ok(written)
}

/// Keep an installed tool in step with this launcher, at every start (so
/// right after a self-update too, 2026-11-20: the request: "wenn der Launcher
/// upgedatet wird, soll automatisch auch das Compatibility Tool upgedatet
/// werden"). Every Steam installation that has "Warpzone" gets both tools
/// (the vanilla one came in 0.3.48) with this version's `.vdf` files and
/// scripts, and a `warpzone` that is a link to an existing launcher: a hand
/// copy or a dangling link is linked to `launcher`; a working link is kept
/// (the launcher it points at updates itself in place). Quiet; `true` when it
/// wrote something.
pub fn refresh(launcher: &Path) -> bool {
    refresh_in(&tool_dirs(Tool::Warpzone), launcher)
}

fn refresh_in(warpzone_dirs: &[PathBuf], launcher: &Path) -> bool {
    let mut wrote = false;
    for d in warpzone_dirs {
        // Installed at all? (The manifest, not the link: that may dangle.)
        let Some(base) = d.parent().filter(|_| d.join("toolmanifest.vdf").is_file()) else { continue };
        for tool in Tool::ALL {
            let dir = base.join(tool.folder());
            let same = |name: &str, want: &str| std::fs::read_to_string(dir.join(name)).ok().as_deref() == Some(want);
            let files_ok = same("compatibilitytool.vdf", &tool.compatibilitytool_vdf()) && same("toolmanifest.vdf", TOOLMANIFEST_VDF) && same("warpzone-compat", tool.script());
            let link = dir.join("warpzone");
            let link_ok = link.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) && link.exists();
            let r = match (files_ok, link_ok) {
                (true, true) => continue,
                (false, true) => write_files(&dir, tool),
                (true, false) => link_launcher(&dir, launcher),
                (false, false) => write_files(&dir, tool).and_then(|_| link_launcher(&dir, launcher)),
            };
            match r {
                Ok(()) => {
                    log::info!("Steam compatibility tool {} brought up to {}", dir.display(), env!("CARGO_PKG_VERSION"));
                    wrote = true;
                }
                Err(e) => log::warn!("Steam compatibility tool {}: {e}", dir.display()),
            }
        }
    }
    wrote
}

#[cfg(unix)]
fn link_launcher(dir: &Path, launcher: &Path) -> std::io::Result<()> {
    let link = dir.join("warpzone");
    // A launcher binary copied in by hand is replaced by the link too: the
    // installed launcher is the one that updates itself.
    if link.symlink_metadata().is_ok() {
        std::fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(launcher, &link)
}

#[cfg(not(unix))]
fn link_launcher(_dir: &Path, _launcher: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("the Steam compatibility tool is for Linux and the Steam Deck"))
}

/// What Steam asked for.
#[derive(Debug, PartialEq)]
pub enum Verb {
    /// Start the game (`run`, `waitforexitandrun`); the rest is its command line.
    Run(Vec<String>),
    /// Print this path back (`getcompatpath`, `getnativepath`: there is no
    /// Windows prefix, paths are the same).
    Echo(String),
    /// Nothing to do (`waitforexit`, anything newer).
    Nothing,
}

pub fn verb(args: &[String]) -> Verb {
    let rest = args.get(1..).map(<[String]>::to_vec).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("run" | "waitforexitandrun") => Verb::Run(rest),
        Some("getcompatpath" | "getnativepath") => Verb::Echo(rest.iter().find(|a| *a != VANILLA_ARG).cloned().unwrap_or_default()),
        _ => Verb::Nothing,
    }
}

/// Steam's "Steamworks Common Redistributables", which Steam runs through
/// a game's compatibility tool by itself (at Steam's start, after updates).
pub const REDIST_APP: &str = "228980";

/// Is this `run` Steam's own housekeeping rather than a player's Play? Steam
/// starts the tool with its install-script runner (`legacycompat/
/// iscriptevaluator.exe`), the common redistributables (app 228980, folder
/// `Steamworks Shared`, `_CommonRedist`) — also when Steam starts, with no
/// one asking for a game (2026-11-08: the request: "warpzone steam compat
/// tool seems to start the warpzone launcher when launching steam? i don't
/// want that."). Those end quietly: no window, nothing started. `app_id` is
/// `STEAM_COMPAT_APP_ID` / `SteamAppId`.
pub fn is_steam_helper(cmd: &[String], app_id: Option<&str>) -> bool {
    if app_id == Some(REDIST_APP) {
        return true;
    }
    let Some(exe) = cmd.iter().find(|a| !a.starts_with("--warpzone-")) else {
        // Nothing to start at all.
        return true;
    };
    let lower = exe.replace('\\', "/").to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or("");
    name == "iscriptevaluator.exe"
        || lower.contains("/legacycompat/")
        || lower.contains("/steamapps/common/steamworks shared/")
        || lower.contains("/_commonredist/")
        || lower.contains("/steamapps/common/steam linux runtime")
        || lower.contains("/steamapps/common/proton")
}

/// The game's Steam folder: `STEAM_COMPAT_INSTALL_PATH`, else the
/// `steamapps/common/<folder>` the game's executable is in, else the folder
/// Steam started us in.
pub fn install_dir(env_path: Option<&str>, cmd: &[String], cwd: &Path) -> PathBuf {
    if let Some(p) = env_path.filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    for a in cmd {
        // Split by hand: on Windows the path has backslashes and older
        // libraries spell it `SteamApps`.
        let parts: Vec<&str> = a.split(['/', '\\']).collect();
        if let Some(i) = parts.windows(2).position(|w| w[0].eq_ignore_ascii_case("steamapps") && w[1].eq_ignore_ascii_case("common"))
            && i + 2 < parts.len()
            && !parts[i + 2].is_empty()
        {
            let len = parts[..i + 3].iter().map(|p| p.len()).sum::<usize>() + i + 2;
            return PathBuf::from(&a[..len]);
        }
    }
    cwd.to_path_buf()
}

/// Does the command line start something in a Steam library
/// (`steamapps/common/<folder>/…`)? Only such a start is worth a window
/// when no Warpzone game matches it.
pub fn starts_a_library_game(cmd: &[String]) -> bool {
    !install_dir(None, cmd, Path::new("")).as_os_str().is_empty()
}

/// The Warpzone game for this Steam game: a `--warpzone-game=<id>` launch
/// option or `WARPZONE_GAME`, else the descriptor whose `[[data]] steam`
/// folders name the install folder.
pub fn resolve<'a>(games: impl IntoIterator<Item = &'a GameDescriptor>, dir: &Path, cmd: &[String], env_game: Option<&str>) -> Option<String> {
    let games: Vec<&GameDescriptor> = games.into_iter().collect();
    let wanted = cmd.iter().find_map(|a| a.strip_prefix(GAME_ARG)).or(env_game.filter(|g| !g.is_empty()));
    if let Some(id) = wanted {
        return games.iter().find(|g| g.id == id).map(|g| g.id.clone());
    }
    let folder = dir.file_name()?.to_string_lossy().to_string();
    games.iter().find(|g| g.data.iter().any(|r| r.steam.iter().any(|s| s.eq_ignore_ascii_case(&folder)))).map(|g| g.id.clone())
}

/// The game's own command line minus what Warpzone reads: the original's
/// executable is not ours to start, and only `--warpzone-…` options from the
/// Steam launch options go on to the port.
pub fn passed_on(cmd: &[String]) -> Vec<String> {
    cmd.iter().filter(|a| a.starts_with("--warpzone-") && !a.starts_with(GAME_ARG)).cloned().collect()
}

/// The Steam launch options that start a game through this launcher
/// (Windows; works anywhere Steam expands `%command%`).
pub fn launch_option(launcher: &Path) -> String {
    format!("\"{}\" --steam-compat run %command%", launcher.display())
}

/// Steam libraries of a Steam root: the root itself and the `path`s in
/// `steamapps/libraryfolders.vdf` (old files list the paths directly).
fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut v = vec![root.to_path_buf()];
    let kv = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")).ok().and_then(|s| crate::kv::parse(&s));
    if let Some(lf) = kv.as_ref().and_then(|k| k.get("libraryfolders")) {
        for (k, n) in lf.entries() {
            let p = match n {
                crate::kv::Kv::Map(_) => n.str("path").map(PathBuf::from),
                crate::kv::Kv::Str(s) if k.chars().all(|c| c.is_ascii_digit()) => Some(PathBuf::from(s)),
                _ => None,
            };
            if let Some(p) = p
                && !v.iter().any(|x| x == &p || std::fs::canonicalize(x).ok() == std::fs::canonicalize(&p).ok())
            {
                v.push(p);
            }
        }
    }
    v
}

/// Installed Steam games of a Steam root: (app id, `installdir`).
pub fn installed_apps(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for lib in libraries(root) {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            let kv = std::fs::read_to_string(e.path()).ok().and_then(|s| crate::kv::parse(&s));
            if let Some(st) = kv.as_ref().and_then(|k| k.get("AppState"))
                && let (Some(id), Some(dir)) = (st.str("appid"), st.str("installdir"))
                && !out.iter().any(|(i, _)| i == id)
            {
                out.push((id.to_string(), dir.to_string()));
            }
        }
    }
    out
}

/// The launch options a game gets: `None` leaves them alone (they already
/// run another wrapper with `%command%`). Options of the player's own are kept
/// after `%command%`; an older Warpzone line (another launcher path) is replaced.
pub fn merged_options(old: &str, ours: &str) -> Option<String> {
    let old = old.trim();
    let extra = if old.contains("--steam-compat") {
        old.split_once("%command%").map(|(_, t)| t.trim()).unwrap_or("")
    } else if old.contains("%command%") {
        return None;
    } else {
        old
    };
    Some(if extra.is_empty() { ours.to_string() } else { format!("{ours} {extra}") })
}

/// What [`set_launch_options`] did.
#[derive(Debug, Default, PartialEq)]
pub struct LaunchSetup {
    /// Warpzone game names whose Steam game now starts Warpzone.
    pub set: Vec<String>,
    /// … and those left alone (another `%command%` wrapper in their options).
    pub skipped: Vec<String>,
}

/// Write [`launch_option`] into every Steam user's `localconfig.vdf` for the
/// installed Steam games Warpzone has a version of. Steam must be closed.
pub fn set_launch_options(games: &[GameDescriptor], launcher: &Path) -> std::io::Result<LaunchSetup> {
    let roots = crate::steam::steam_roots();
    if roots.is_empty() {
        return Err(std::io::Error::other("no Steam installation found on this machine"));
    }
    set_launch_options_in(&roots, games, &launch_option(launcher))
}

fn set_launch_options_in(roots: &[PathBuf], games: &[GameDescriptor], ours: &str) -> std::io::Result<LaunchSetup> {
    let mut out = LaunchSetup::default();
    for root in roots {
        let matched: Vec<(String, &GameDescriptor)> = installed_apps(root)
            .into_iter()
            .filter_map(|(id, dir)| games.iter().find(|g| g.data.iter().any(|r| r.steam.iter().any(|s| s.eq_ignore_ascii_case(&dir)))).map(|g| (id, g)))
            .collect();
        if matched.is_empty() {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(root.join("userdata")) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let file = e.path().join("config").join("localconfig.vdf");
            if !n.chars().all(|c| c.is_ascii_digit()) || n == "0" || !file.is_file() {
                continue;
            }
            let Some(mut kv) = std::fs::read_to_string(&file).ok().and_then(|s| crate::kv::parse(&s)) else {
                return Err(std::io::Error::other(format!("{}: not a Steam config file", file.display())));
            };
            let apps = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"].iter().try_fold(&mut kv, |n, k| n.map_mut(k));
            let Some(apps) = apps else { continue };
            for (id, g) in &matched {
                let Some(app) = apps.map_mut(id) else { continue };
                let old = app.str("LaunchOptions").unwrap_or("").to_string();
                match merged_options(&old, ours) {
                    Some(new) => {
                        app.set("LaunchOptions", &new);
                        if !out.set.contains(&g.name) {
                            out.set.push(g.name.clone());
                        }
                    }
                    None if !out.skipped.contains(&g.name) => out.skipped.push(g.name.clone()),
                    None => {}
                }
            }
            let _ = std::fs::copy(&file, file.with_file_name("localconfig.vdf.warpzone-backup"));
            warpzone_core::paths::write_atomic(&file, crate::kv::write(&kv).as_bytes())?;
        }
    }
    out.skipped.retain(|n| !out.set.contains(n));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn game(id: &str, steam: &[&str]) -> GameDescriptor {
        let d: GameDescriptor = serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "tagline": "", "data": [{"id": "files", "label": "files", "files": ["x"], "steam": steam}]
        }))
        .unwrap();
        d
    }

    #[test]
    fn verbs() {
        assert_eq!(verb(&s(&["waitforexitandrun", "/g/Brawler.exe", "-x"])), Verb::Run(s(&["/g/Brawler.exe", "-x"])));
        assert_eq!(verb(&s(&["getcompatpath", "/a/b"])), Verb::Echo("/a/b".into()));
        assert_eq!(verb(&s(&["getcompatpath", VANILLA_ARG, "/a/b"])), Verb::Echo("/a/b".into()));
        assert_eq!(verb(&s(&["waitforexit"])), Verb::Nothing);
        assert_eq!(verb(&[]), Verb::Nothing);
    }

    #[test]
    fn steam_housekeeping_is_not_a_game_start() {
        let steam = "/var/deck/.local/share/Steam";
        assert!(is_steam_helper(&s(&[&format!("{steam}/legacycompat/iscriptevaluator.exe"), "--get-current-step", "1000010"]), Some("1000010")));
        assert!(is_steam_helper(&s(&[&format!("{steam}/steamapps/common/Brawler/Brawler.exe")]), Some(REDIST_APP)));
        assert!(is_steam_helper(&s(&[&format!("{steam}/steamapps/common/Steamworks Shared/_CommonRedist/vcredist/2019/VC_redist.x64.exe"), "/q"]), None));
        assert!(is_steam_helper(&s(&[r"C:\Program Files (x86)\Steam\legacycompat\iscriptevaluator.exe"]), None));
        assert!(is_steam_helper(&[], None));
        assert!(is_steam_helper(&s(&["--warpzone-warp"]), None));
        assert!(!is_steam_helper(&s(&[&format!("{steam}/steamapps/common/Brawler/Brawler.exe")]), Some("1000010")));
        assert!(!is_steam_helper(&s(&["--warpzone-game=brawler", r"D:\g\x.exe"]), None));
        assert!(starts_a_library_game(&s(&[&format!("{steam}/steamapps/common/Brawler/Brawler.exe")])));
        assert!(!starts_a_library_game(&s(&["/usr/bin/something"])));
    }

    #[test]
    fn finds_the_steam_folder() {
        let cwd = Path::new("/somewhere");
        assert_eq!(install_dir(Some("/lib/steamapps/common/Brawler"), &[], cwd), PathBuf::from("/lib/steamapps/common/Brawler"));
        let cmd = s(&["/var/deck/.local/share/Steam/steamapps/common/Archers/Archers.exe"]);
        assert_eq!(install_dir(None, &cmd, cwd), PathBuf::from("/var/deck/.local/share/Steam/steamapps/common/Archers"));
        assert_eq!(install_dir(Some(""), &s(&["Game.exe"]), cwd), cwd);
    }

    #[test]
    fn resolves_by_folder_or_override() {
        let games = [game("brawler", &["Brawler"]), game("archers", &["Archers"])];
        let d = Path::new("/l/steamapps/common/brawler");
        assert_eq!(resolve(&games, d, &[], None).as_deref(), Some("brawler"));
        assert_eq!(resolve(&games, Path::new("/x/Other"), &[], None), None);
        assert_eq!(resolve(&games, Path::new("/x/Other"), &s(&["--warpzone-game=archers"]), None).as_deref(), Some("archers"));
        assert_eq!(resolve(&games, Path::new("/x/Other"), &[], Some("brawler")).as_deref(), Some("brawler"));
        assert_eq!(resolve(&games, d, &[], Some("nope")), None);
    }

    #[test]
    fn passes_on_only_warpzone_options() {
        assert_eq!(passed_on(&s(&["/g/R.exe", "-screen-fullscreen", "--warpzone-game=r", "--warpzone-warp"])), s(&["--warpzone-warp"]));
    }

    #[test]
    fn finds_the_windows_steam_folder() {
        let cmd = s(&[r"C:\Program Files (x86)\Steam\SteamApps\common\Brawler\Brawler.exe"]);
        assert_eq!(install_dir(None, &cmd, Path::new("/x")), PathBuf::from(r"C:\Program Files (x86)\Steam\SteamApps\common\Brawler"));
        assert_eq!(verb(&s(&["run", "--warpzone-game=brawler", r"D:\g\x.exe"])), Verb::Run(s(&["--warpzone-game=brawler", r"D:\g\x.exe"])));
    }

    #[test]
    fn merges_launch_options() {
        let ours = r#""C:\W\warpzone.exe" --steam-compat run %command%"#;
        assert_eq!(merged_options("", ours).as_deref(), Some(ours));
        assert_eq!(merged_options("-windowed", ours), Some(format!("{ours} -windowed")));
        assert_eq!(merged_options(r#""C:\old\warpzone.exe" --steam-compat run %command% --warpzone-warp"#, ours), Some(format!("{ours} --warpzone-warp")));
        assert_eq!(merged_options("mangohud %command%", ours), None);
        assert!(launch_option(Path::new(r"C:\W\warpzone.exe")).ends_with("--steam-compat run %command%"));
    }

    #[test]
    fn sets_launch_options_for_installed_games() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Steam");
        let lib2 = t.path().join("Lib2");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::create_dir_all(lib2.join("steamapps")).unwrap();
        let lf = format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", root.display(), lib2.display());
        std::fs::write(root.join("steamapps/libraryfolders.vdf"), lf).unwrap();
        let acf = |id: &str, dir: &str| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}\n");
        std::fs::write(root.join("steamapps/appmanifest_1000010.acf"), acf("1000010", "Brawler")).unwrap();
        std::fs::write(lib2.join("steamapps/appmanifest_1000020.acf"), acf("1000020", "Archers")).unwrap();
        std::fs::write(lib2.join("steamapps/appmanifest_70.acf"), acf("70", "Half-Life")).unwrap();
        let cfg = root.join("userdata/42/config");
        std::fs::create_dir_all(&cfg).unwrap();
        let local = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"1000020\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\t\"friends\"\t\t\"x\"\n}\n";
        std::fs::write(cfg.join("localconfig.vdf"), local).unwrap();
        let mut games = [game("brawler", &["Brawler"]), game("archers", &["Archers"]), game("puzzle", &["Puzzle Game"])];
        games[0].name = "Brawler".into();
        games[1].name = "Archers".into();
        let ours = launch_option(Path::new(r"C:\W\warpzone.exe"));
        let r = set_launch_options_in(std::slice::from_ref(&root), &games, &ours).unwrap();
        assert_eq!(r.set, s(&["Brawler", "Archers"]));
        let kv = crate::kv::parse(&std::fs::read_to_string(cfg.join("localconfig.vdf")).unwrap()).unwrap();
        let apps = kv.get("UserLocalConfigStore").and_then(|n| n.get("Software")).and_then(|n| n.get("Valve")).and_then(|n| n.get("Steam")).and_then(|n| n.get("apps")).unwrap();
        assert_eq!(apps.get("1000010").and_then(|a| a.str("LaunchOptions")), Some(ours.as_str()));
        assert_eq!(apps.get("1000020").and_then(|a| a.str("LastPlayed")), Some("1"));
        assert_eq!(apps.get("1000020").and_then(|a| a.str("LaunchOptions")), Some(ours.as_str()));
        assert!(apps.get("70").is_none());
        assert_eq!(kv.get("UserLocalConfigStore").and_then(|n| n.str("friends")), Some("x"));
        assert!(cfg.join("localconfig.vdf.warpzone-backup").is_file());
        // Again: nothing doubles up.
        set_launch_options_in(std::slice::from_ref(&root), &games, &ours).unwrap();
        let kv2 = crate::kv::parse(&std::fs::read_to_string(cfg.join("localconfig.vdf")).unwrap()).unwrap();
        assert_eq!(kv2, kv);
    }

    #[test]
    fn writes_and_links_the_tool() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("compatibilitytools.d/Warpzone");
        write_files(&dir, Tool::Warpzone).unwrap();
        let exe = t.path().join("warpzone-bin");
        std::fs::write(&exe, "#!/bin/sh\necho \"$@\"\n").unwrap();
        link_launcher(&dir, &exe).unwrap();
        link_launcher(&dir, &exe).unwrap();
        assert!(std::fs::read_to_string(dir.join("toolmanifest.vdf")).unwrap().contains("/warpzone-compat %verb%"));
        assert!(std::fs::read_to_string(dir.join("compatibilitytool.vdf")).unwrap().contains("\"display_name\" \"Warpzone\""));
        assert_eq!(std::fs::read_link(dir.join("warpzone")).unwrap(), exe);
        // The vanilla entry: its own name, and the start says vanilla.
        let van = t.path().join("compatibilitytools.d").join(VANILLA_TOOL);
        write_files(&van, Tool::Vanilla).unwrap();
        let vdf = std::fs::read_to_string(van.join("compatibilitytool.vdf")).unwrap();
        assert!(vdf.contains("\"Warpzone-Vanilla\"") && vdf.contains("\"display_name\" \"Warpzone (vanilla)\""), "{vdf}");
        assert!(crate::kv::parse(&vdf).is_some());
        assert!(crate::kv::parse(&std::fs::read_to_string(dir.join("compatibilitytool.vdf")).unwrap()).is_some());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            link_launcher(&van, &exe).unwrap();
            let run = |d: &Path, a: &[&str]| String::from_utf8(std::process::Command::new(d.join("warpzone-compat")).args(a).output().unwrap().stdout).unwrap();
            assert_eq!(run(&van, &["waitforexitandrun", "/g/T.exe", "-x y"]).trim(), "--steam-compat waitforexitandrun --warpzone-vanilla /g/T.exe -x y");
            assert_eq!(run(&dir, &["run", "/g/T.exe"]).trim(), "--steam-compat run /g/T.exe");
            assert_eq!(run(&van, &["getcompatpath", "/a/b"]).trim(), "--steam-compat getcompatpath /a/b");
            assert_eq!(run(&van, &[]).trim(), "--steam-compat");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_new_launcher_brings_the_installed_tool_up_to_date() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().join("compatibilitytools.d");
        let dir = base.join(TOOL);
        let exe = t.path().join("warpzone-bin");
        std::fs::write(&exe, "x").unwrap();
        // Not installed: nothing is written.
        assert!(!refresh_in(std::slice::from_ref(&dir), &exe));
        assert!(!dir.exists());
        // An older install: an outdated script and manifest, a hand-copied
        // launcher, no vanilla tool.
        write_files(&dir, Tool::Warpzone).unwrap();
        std::fs::write(dir.join("warpzone-compat"), "#!/bin/sh\nold\n").unwrap();
        std::fs::write(dir.join("toolmanifest.vdf"), "\"manifest\" {}").unwrap();
        std::fs::write(dir.join("warpzone"), "an old copy").unwrap();
        assert!(refresh_in(std::slice::from_ref(&dir), &exe));
        for tool in Tool::ALL {
            let d = base.join(tool.folder());
            assert_eq!(std::fs::read_to_string(d.join("warpzone-compat")).unwrap(), tool.script());
            assert_eq!(std::fs::read_to_string(d.join("toolmanifest.vdf")).unwrap(), TOOLMANIFEST_VDF);
            assert_eq!(std::fs::read_link(d.join("warpzone")).unwrap(), exe);
        }
        // Up to date: left alone.
        assert!(!refresh_in(std::slice::from_ref(&dir), &exe));
        // A working link to another launcher is kept; a dangling one is fixed.
        let other = t.path().join("other-launcher");
        std::fs::write(&other, "y").unwrap();
        link_launcher(&dir, &other).unwrap();
        assert!(!refresh_in(std::slice::from_ref(&dir), &exe));
        std::fs::remove_file(&other).unwrap();
        assert!(refresh_in(std::slice::from_ref(&dir), &exe));
        assert_eq!(std::fs::read_link(dir.join("warpzone")).unwrap(), exe);
    }

    #[test]
    fn vanilla_reaches_the_game() {
        let cmd = s(&["--warpzone-vanilla", "/l/steamapps/common/Archers/Archers.exe"]);
        assert_eq!(passed_on(&cmd), s(&[VANILLA_ARG]));
        assert!(!is_steam_helper(&cmd, Some("1000020")));
        assert_eq!(install_dir(None, &cmd, Path::new("/x")), PathBuf::from("/l/steamapps/common/Archers"));
        assert!(is_steam_helper(&s(&["--warpzone-vanilla"]), None));
    }
}
