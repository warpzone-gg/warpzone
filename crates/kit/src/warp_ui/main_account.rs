//! The main account (docs/warp-menu.md §4 "Hauptkonto", 2026-11-09).
//!
//! A game always has exactly **one** main account. Any number of accounts
//! play along, but what does not belong to the whole round — campaign
//! progress, unlocks, best times, campaign saves, the last used game settings
//! — is kept in the main account (its save directory,
//! `Accounts::save_dir(main, game)`). Each game names what that is.
//!
//! * Default at start: the account of the device the game was started on.
//! * A warp takes the main account along while it plays along; when it
//!   leaves, the own device's account becomes main ([`after_warp`]).
//! * Switching asks once, "Hauptkonto: A → B", and offers two ways:
//!   [`Switch::Copy`] (play on where you are; B's own progress is backed up
//!   first and can be restored) or [`Switch::Load`] (jump to B's progress; the
//!   current state is saved automatically first). Guests cannot be main.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How the main account changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    /// "<A>s Stand zu <B> kopieren": play on; B's data is backed up, then
    /// replaced by a copy of A's. Then B is main.
    Copy,
    /// "<B>s Stand laden": autosave ([`super::saves::AutoReason::MainAccount`]),
    /// then B is main and the game loads B's progress ("Fortschritt beginnt
    /// von vorn" when B has none).
    Load,
}

/// The main account after a warp: the previous one while it plays along,
/// else this device's account.
pub fn after_warp<'a>(previous: Option<&'a str>, players: &'a [String], device_account: &'a str) -> &'a str {
    match previous {
        Some(p) if players.iter().any(|x| x == p) => p,
        _ => device_account,
    }
}

/// [`Switch::Copy`] on directories: move `to` aside (if it holds anything)
/// as `<to>.before-<unix seconds>` and copy `from` into a fresh `to`.
/// Returns the backup, which [`restore`] puts back.
pub fn copy_progress(from: &Path, to: &Path) -> std::io::Result<Option<PathBuf>> {
    let backup = if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        let name = format!("{}.before-{}", to.file_name().and_then(|n| n.to_str()).unwrap_or("save"), crate::unix_now());
        let b = to.with_file_name(name);
        std::fs::rename(to, &b)?;
        Some(b)
    } else {
        None
    };
    copy_dir(from, to)?;
    Ok(backup)
}

/// Put a backup made by [`copy_progress`] back (the current `to` is removed).
pub fn restore(backup: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    std::fs::rename(backup, to)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    if !from.exists() {
        return Ok(());
    }
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_account_follows_the_warp_while_it_plays() {
        let players = vec!["kim".to_string(), "robin".to_string()];
        assert_eq!(after_warp(Some("kim"), &players, "robin"), "kim");
        assert_eq!(after_warp(Some("sam"), &players, "robin"), "robin");
        assert_eq!(after_warp(None, &players, "robin"), "robin");
    }

    #[test]
    fn copy_backs_up_the_target_first() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a/game"), d.path().join("b/game"));
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::write(a.join("sub/progress"), "chapter 1").unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("progress"), "chapter 10").unwrap();
        let backup = copy_progress(&a, &b).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(b.join("sub/progress")).unwrap(), "chapter 1");
        assert_eq!(std::fs::read_to_string(backup.join("progress")).unwrap(), "chapter 10");
        restore(&backup, &b).unwrap();
        assert_eq!(std::fs::read_to_string(b.join("progress")).unwrap(), "chapter 10");
        assert_eq!(copy_progress(&a, &d.path().join("c/game")).unwrap(), None, "nothing to back up");
    }
}
