//! The shared data directory. Every Warpzone program of one user — the
//! launcher, the CLI and every game using the library — uses the same one, so
//! a player has one identity and mods are downloaded once.
//!
//! | Platform | Default |
//! |---|---|
//! | Linux, Steam Deck | `$XDG_DATA_HOME/warpzone`, else `~/.local/share/warpzone` |
//! | Windows | `%APPDATA%\warpzone` |
//! | macOS | `~/Library/Application Support/warpzone` |
//!
//! `WARPZONE_HOME` overrides it (tests). A folder `portable` beside the
//! program comes next: then everything lives in there (2026-12-24: a launcher
//! that runs from a stick or another drive letter), for the launcher and any
//! game alike. The launcher hands it on to what it starts ([`portable`]), so
//! the games it installs there use it too. Nothing in here stores an absolute
//! path, so the folder can move.
//!
//! ```text
//! <home>/identity.key            device key (hex seed, mode 0600)
//! <home>/accounts/                    further local accounts, per-account settings and sync caches (`accounts`, `sync`)
//! <home>/mods/<game>/<mod>/<version>/   installed mod versions
//! <home>/mods/<game>/active.lock.json   the active mod set
//! <home>/games/<game>/<version>/        games installed by the launcher
//! <home>/games/<game>/current           version that runs
//! <home>/launcher.json                  launcher settings
//! ```

use std::path::PathBuf;

pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("WARPZONE_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(h);
    }
    let default = default_home();
    // A game the launcher installed is never portable by accident of a
    // `portable` folder in its own files.
    if let Some(p) = portable().filter(|p| !p.starts_with(&default)) {
        return p;
    }
    default
}

fn default_home() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a).join("warpzone");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(h) = std::env::var_os("HOME") {
            return PathBuf::from(h).join("Library/Application Support/warpzone");
        }
    }
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(x).join("warpzone");
    }
    if let Some(h) = std::env::var_os("HOME") {
        return PathBuf::from(h).join(".local/share/warpzone");
    }
    PathBuf::from(".warpzone")
}

/// The folder `portable` beside the running program, when there is one.
pub fn portable() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    portable_beside(&exe)
}

fn portable_beside(exe: &std::path::Path) -> Option<PathBuf> {
    let p = exe.parent()?.join("portable");
    p.is_dir().then_some(p)
}

pub fn identity_file() -> PathBuf {
    home().join("identity.key")
}

pub fn mods_dir(game: &str) -> PathBuf {
    home().join("mods").join(game)
}

pub fn games_dir() -> PathBuf {
    home().join("games")
}

pub fn game_dir(game: &str) -> PathBuf {
    games_dir().join(game)
}

pub fn launcher_settings() -> PathBuf {
    home().join("launcher.json")
}

/// Write `data` to `path` atomically (temporary file + rename).
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, data)?;
    // Windows refuses to replace a file another program (a reader, a virus
    // scanner) has open at this moment; that passes in milliseconds.
    let mut tries = 0;
    loop {
        match std::fs::rename(&tmp, path) {
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            r => return r,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_portable_folder_beside_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("warpzone.exe");
        assert_eq!(super::portable_beside(&exe), None);
        std::fs::create_dir(dir.path().join("portable")).unwrap();
        assert_eq!(super::portable_beside(&exe), Some(dir.path().join("portable")));
    }
}
