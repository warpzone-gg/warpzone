//! Advisory lock files for the account index and the sync caches. The
//! launcher and any number of games of one user share `<home>` and may write
//! the same files at the same time (a game saving while the launcher flushes
//! journals); every read-modify-write of those files holds one of these.
//!
//! A lock is a file created with `create_new`; it is removed on drop. A lock
//! whose holder is no longer running is taken over at once (the file names
//! the holder's pid, and on Linux/Android its pid namespace, so a holder in
//! another namespace is never taken for dead); one older than `stale` is
//! taken over in any case. A game that quits in the middle of a flush thus
//! leaves nothing behind that blocks the next one (2026-11-20).

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub struct Lock {
    path: PathBuf,
    /// Written into the file: drop removes the file only while it is still
    /// ours (a holder that outlived `stale` may have lost it to another).
    token: String,
}

impl Lock {
    /// Wait up to `wait` for the lock at `path`.
    pub fn acquire(path: &Path, wait: Duration, stale: Duration) -> std::io::Result<Lock> {
        let t = Instant::now();
        loop {
            if let Some(l) = Lock::try_acquire(path, stale)? {
                return Ok(l);
            }
            if t.elapsed() > wait {
                return Err(std::io::Error::new(ErrorKind::WouldBlock, format!("{} is locked by another Warpzone program", path.display())));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The lock, or `None` if another live process holds it.
    pub fn try_acquire(path: &Path, stale: Duration) -> std::io::Result<Option<Lock>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut f) => {
                let token = format!("{} {} {}", std::process::id(), hex::encode(rand::random::<[u8; 8]>()), pid_namespace());
                f.write_all(token.as_bytes())?;
                Ok(Some(Lock { path: path.to_path_buf(), token }))
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                let age = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|m| SystemTime::now().duration_since(m).ok());
                let dead = |p: &Path| age(p).is_some_and(|a| a > stale) || std::fs::read(p).is_ok_and(|b| holder_gone(&b));
                if dead(path) {
                    // Its owner died while holding it; the next attempt takes
                    // it. Looked at again right before: another waiter may
                    // have replaced it with a fresh lock meanwhile.
                    let old = std::fs::read(path).unwrap_or_default();
                    if dead(path) && std::fs::read(path).unwrap_or_default() == old {
                        let _ = std::fs::remove_file(path);
                    }
                }
                Ok(None)
            }
            // Windows: a lock file its holder just removed stays "delete
            // pending" while anyone (a waiter looking at its age) still has it
            // open, and creating it again fails with access denied meanwhile.
            Err(e) if cfg!(windows) && e.kind() == ErrorKind::PermissionDenied => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Our pid namespace: "-" where there is none to tell apart.
fn pid_namespace() -> String {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Ok(l) = std::fs::read_link("/proc/self/ns/pid") {
        return l.to_string_lossy().replace(' ', "");
    }
    "-".to_string()
}

/// Whether the lock file `token` (`<pid> <random> <namespace>`) names a process
/// that is certainly no longer running. Anything unclear (an old token without
/// a namespace, a half-written file, another namespace, a pid we may not look
/// at) counts as running and waits for `stale`.
fn holder_gone(token: &[u8]) -> bool {
    let Ok(t) = std::str::from_utf8(token) else { return false };
    let mut parts = t.split(' ');
    let (Some(pid), Some(_), Some(ns), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return false };
    let Ok(pid) = pid.parse::<u32>() else { return false };
    if ns != pid_namespace() || pid == std::process::id() || pid == 0 {
        return false;
    }
    !process_alive(pid)
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return true };
    // SAFETY: signal 0 only checks that the process exists.
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain Win32 calls on a handle we open and close here.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return GetLastError() != ERROR_INVALID_PARAMETER;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        !ok || code == STILL_ACTIVE as u32
    }
}

#[cfg(not(any(unix, windows)))]
fn process_alive(_pid: u32) -> bool {
    true
}

impl Lock {
    /// Still working: renew the lock so nobody takes it for stale.
    pub fn refresh(&self) {
        if self.is_ours() {
            let _ = std::fs::write(&self.path, self.token.as_bytes());
        }
    }

    fn is_ours(&self) -> bool {
        std::fs::read(&self.path).is_ok_and(|b| b == self.token.as_bytes())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if self.is_ours() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Short critical sections (read, change, write a small JSON file).
pub const SHORT_WAIT: Duration = Duration::from_secs(5);
pub const SHORT_STALE: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_and_released() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.lock");
        let a = Lock::try_acquire(&p, SHORT_STALE).unwrap();
        assert!(a.is_some());
        assert!(Lock::try_acquire(&p, SHORT_STALE).unwrap().is_none());
        drop(a);
        assert!(Lock::try_acquire(&p, SHORT_STALE).unwrap().is_some());
    }

    #[test]
    fn a_lost_lock_is_not_removed_by_its_old_holder() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.lock");
        let old = Lock::try_acquire(&p, SHORT_STALE).unwrap().unwrap();
        // Taken over as stale while `old` still ran.
        std::fs::remove_file(&p).unwrap();
        let new = Lock::try_acquire(&p, SHORT_STALE).unwrap().unwrap();
        drop(old);
        assert!(p.exists(), "the new holder keeps its lock");
        drop(new);
        assert!(!p.exists());
    }

    #[test]
    fn a_dead_holders_lock_is_taken_over_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.lock");
        let ns = pid_namespace();
        // A process that has exited.
        let mut child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();
        let dead = child.id();
        child.wait().unwrap();
        std::fs::write(&p, format!("{dead} 00 {ns}")).unwrap();
        assert!(Lock::acquire(&p, Duration::from_millis(200), Duration::from_secs(600)).is_ok(), "dead holder");
    }

    #[test]
    fn a_live_or_unknown_holder_keeps_its_lock() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.lock");
        let ns = pid_namespace();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "lockfile::tests::sleeps_when_asked", "--ignored"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        for token in [format!("{} 00 {ns}", child.id()), format!("{} 00", 999_999_999), format!("{} 00 other-ns", 999_999_999), String::new()] {
            std::fs::write(&p, &token).unwrap();
            assert!(Lock::try_acquire(&p, Duration::from_secs(600)).unwrap().is_none(), "{token:?}");
            assert!(p.exists(), "{token:?}");
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    #[ignore = "a live process for a_live_or_unknown_holder_keeps_its_lock"]
    fn sleeps_when_asked() {
        std::thread::sleep(Duration::from_secs(30));
    }

    #[test]
    fn stale_lock_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.lock");
        std::fs::write(&p, "1").unwrap();
        assert!(Lock::acquire(&p, Duration::from_millis(50), Duration::ZERO).is_ok());
    }
}
