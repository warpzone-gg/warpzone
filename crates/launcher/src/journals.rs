//! Sync journals: settings, progress and savegames changed while the server
//! was out of reach wait in `<home>/accounts/<id>/sync/<game>/journal.json`
//! until a Warpzone program sends them (design §2). There is no daemon: the
//! games send their own while they run, and the launcher sends every game's
//! while it runs — at start, every few minutes, and when a game ends.
//! [`Local`] does it with the core's `sync` module; the trait keeps the app
//! testable without a server.

use std::time::Duration;

/// How often the launcher tries while it runs.
pub const EVERY: Duration = Duration::from_secs(5 * 60);

/// What one flush did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flushed {
    /// Entries the server took.
    pub sent: usize,
    /// Entries still waiting (server unreachable, or the account has no name yet).
    pub waiting: usize,
    /// Entries the server refused because another device changed them first;
    /// the game asks its player about them next time it starts.
    pub conflicts: usize,
}

/// Sends the journals of every account and game on this computer. Blocks
/// (network): call from a job.
pub trait Journals: Send + Sync {
    fn flush_all(&self) -> Result<Flushed, String>;
}

/// The journals of every account and game in the shared home
/// (`warpzone_core::sync::flush_all`), which also registers names chosen
/// offline on the way.
pub struct Local {
    pub accounts: warpzone_core::accounts::Accounts,
    pub server: String,
}

impl Journals for Local {
    fn flush_all(&self) -> Result<Flushed, String> {
        let mut f = Flushed::default();
        let mut errors = Vec::new();
        for o in warpzone_core::sync::flush_all(&self.accounts, &self.server) {
            match o.result {
                Ok(r) => {
                    f.sent += r.pushed;
                    f.waiting += r.remaining;
                    f.conflicts += r.conflicts.len();
                    if let Some(e) = r.error.filter(|_| !r.offline) {
                        errors.push(format!("{}/{}: {e}", o.account, o.game));
                    }
                }
                Err(e) => errors.push(format!("{}/{}: {e}", o.account, o.game)),
            }
        }
        if errors.is_empty() || f.sent > 0 { Ok(f) } else { Err(errors.join("; ")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_send_on_a_fresh_home() {
        let home = std::env::temp_dir().join(format!("wz-journals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let j = Local { accounts: warpzone_core::accounts::Accounts::at(&home), server: "http://127.0.0.1:9".into() };
        assert_eq!(j.flush_all(), Ok(Flushed::default()));
        let _ = std::fs::remove_dir_all(&home);
    }
}
