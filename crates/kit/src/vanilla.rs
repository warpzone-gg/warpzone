//! Vanilla mode (2026-11-19): the Warpzone engine, but the game looks and
//! plays like the original.
//!
//! The launcher's *Vanilla* button and the Steam compatibility tool
//! "Warpzone (vanilla)" start a game with [`ARG`] (`--warpzone-vanilla`) and
//! [`ENV`] (`WARPZONE_VANILLA=1`). A game started so shows nothing Warpzone
//! adds: no warp UI or warp menu, no Warpzone integration (accounts, rooms,
//! the ladder, achievements toasts, sync prompts, Warpzone branding), none of
//! the other enhancements (more players, bots, new modes, changed defaults)
//! — the original's menus, screens and rules, with the port's engine
//! underneath. What the player cannot see stays (rendering, controller
//! support the original had, bug fixes that do not change the game).
//!
//! The game reads it once at the start with [`active`] (or [`requested`] with
//! its own argument list). [`crate::warp::WarpLaunch`] never warps in
//! vanilla mode. Declare `vanilla = true` under `[features]` of the
//! descriptor so the launcher offers the button. Guide: `docs/kit.md`
//! "Vanilla mode".

use std::sync::OnceLock;

/// The game argument the launcher and the Steam tool pass.
pub const ARG: &str = "--warpzone-vanilla";
/// The environment variable the launcher sets (`1`); `0` turns it off.
pub const ENV: &str = "WARPZONE_VANILLA";
/// Android has no command line: the game's activity puts the launcher's
/// `warpzone.args` here, one per line (docs/integration.md, Android), and
/// its `warpzone.vanilla` in [`ENV`].
pub const ANDROID_ARGS_ENV: &str = "WARPZONE_ARGS";

/// This process's arguments, with the Android launcher's ([`ANDROID_ARGS_ENV`]) after them.
pub fn process_args() -> Vec<String> {
    let mut args: Vec<String> = std::env::args().collect();
    if args.is_empty() {
        args.push(String::new());
    }
    args.extend(std::env::var(ANDROID_ARGS_ENV).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(String::from));
    args
}

/// Vanilla mode from an argument list (the program name may be first) and the
/// value of [`ENV`]: the argument wins, else `ENV` is `1`/`true`/`yes`.
pub fn requested<S: AsRef<str>>(args: &[S], env: Option<&str>) -> bool {
    if args.iter().any(|a| a.as_ref() == ARG || a.as_ref() == "--warpzone-vanilla=1") {
        return true;
    }
    matches!(env.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "yes"))
}

/// Is this process in vanilla mode? From its arguments (on Android those in
/// [`ANDROID_ARGS_ENV`]) and environment, read once: a game whose mode
/// changes while it runs (an Android `onNewIntent`) restarts its process.
pub fn active() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| requested(&process_args(), std::env::var(ENV).ok().as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argument_or_environment() {
        assert!(requested(&["game", ARG], None));
        assert!(requested(&["game"], Some("1")));
        assert!(requested(&["game"], Some(" yes ")));
        assert!(!requested(&["game"], Some("0")));
        assert!(!requested(&["game", "--warpzone-warp"], None));
        assert!(!requested::<&str>(&[], None));
    }
}
