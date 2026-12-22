//! The sync flow of design §2 (warpzone-game.md §5) as a state machine the
//! game drives from its loading screen, its quit path and the end of a
//! session. The network work runs on a background thread; the game calls
//! [`SyncFlow::poll`] every frame and draws the [`Prompt`] it gets, in its
//! own style.
//!
//! 1. **Loading**: [`SyncFlow::start_loading`] fetches the account's sync
//!    data. Remote newer → *"Use the newer progress from …?"*
//!    [Use remote] [Keep local] [Always use the newest]. "Always" is stored
//!    in the account (`_wz.prefs`), so it applies on every machine.
//!    [`SyncFlow::ready`] says when the game may read its progress.
//! 2. **Quit**: [`SyncFlow::quit`]. Local changes since the last upload →
//!    *"Upload your progress?"* [Upload] [Not now] [Always];
//!    [`SyncFlow::done`] says when the game may exit.
//! 3. **After a session**: [`SyncFlow::offer_saves`] with the big savegames
//!    that changed → *"Upload your savegame?"*. Uploaded saves are listed by
//!    [`SyncFlow::cloud_saves`] next to the local ones; picking one calls
//!    [`SyncFlow::download_save`].
//!
//! The flow works on any [`SyncBackend`]; once `warpzone_core::sync` is in
//! the core library the backend is implemented on it (local cache, offline
//! journal, server). Offline is not an error: the flow continues and the
//! backend's journal uploads later.
//!
//! One flow per account: in local multiplayer the game usually runs one for
//! every seated account whose progress it keeps.

use crate::input::{Key, PadButton};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

/// "ask" or "always", per direction (`_wz.prefs` in the account's sync data).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pref {
    #[default]
    Ask,
    Always,
}

/// The account's sync preferences, the value of the reserved key `_wz.prefs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncPrefs {
    pub download: Pref,
    pub upload: Pref,
}

/// The reserved sync keys (design §2).
pub mod keys {
    /// [`super::SyncPrefs`].
    pub const PREFS: &str = "_wz.prefs";
    /// Warp state per player set ([`crate::warp::WarpState`]).
    pub const WARP: &str = "_wz.warp";
    /// The account's player settings for the game.
    pub const PLAYER: &str = "_wz.player";
}

/// What the fetch found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteStatus {
    /// The server answered.
    pub reachable: bool,
    /// The server has progress newer than the local copy.
    pub remote_newer: bool,
    /// Both changed since the last sync.
    pub conflict: bool,
    /// When the remote progress was made (Unix seconds, the writer's clock).
    pub remote_updated_at: Option<i64>,
    /// Which device made it, if known ("Steam Deck").
    pub remote_device: Option<String>,
    pub local_updated_at: Option<i64>,
}

/// A big savegame (a blob).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveInfo {
    /// Blob name (stable per save slot).
    pub name: String,
    /// Shown in the load screen.
    pub title: String,
    pub updated_at: i64,
    /// Seconds played, if the game tracks it.
    #[serde(default)]
    pub playtime: Option<u64>,
    /// "Chapter 3, 45 %".
    #[serde(default)]
    pub progress: Option<String>,
    #[serde(default)]
    pub size: u64,
}

/// A local savegame to offer for upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSave {
    pub info: SaveInfo,
    pub path: PathBuf,
}

/// The sync engine under the flow: one account, one game. Calls block
/// (network); the flow makes them on a background thread.
pub trait SyncBackend: Send {
    /// Fetch the server's state into the local cache (not applied yet).
    fn fetch(&mut self) -> crate::Result<RemoteStatus>;
    /// Replace local progress with the fetched remote state.
    fn use_remote(&mut self) -> crate::Result<()>;
    /// Keep the local progress (it wins at the next upload).
    fn keep_local(&mut self) -> crate::Result<()>;
    /// "Always use the newest": per value, the one changed last wins.
    fn use_newest(&mut self) -> crate::Result<()> {
        self.use_remote()
    }
    /// Local progress changed since the last upload.
    fn local_changed(&self) -> bool;
    /// Upload local changes (offline: they stay in the journal).
    fn upload(&mut self) -> crate::Result<()>;
    fn prefs(&self) -> SyncPrefs;
    /// Store the preferences in the account (synced: every machine).
    fn set_prefs(&mut self, prefs: SyncPrefs) -> crate::Result<()>;
    /// Savegames in the account (from the last fetch).
    fn cloud_saves(&self) -> Vec<SaveInfo>;
    fn upload_save(&mut self, save: &LocalSave) -> crate::Result<()>;
    /// Download a cloud save; returns where it was written.
    fn download_save(&mut self, name: &str) -> crate::Result<PathBuf>;
}

/// Which question is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    /// Remote progress is newer (or both changed: `conflict`).
    Download { conflict: bool },
    /// Upload progress on quit.
    Upload,
    /// Upload these savegames after a session.
    UploadSaves(Vec<SaveInfo>),
}

/// An answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Use remote / Upload.
    Yes,
    /// Keep local / Not now.
    No,
    /// Yes, and never ask again on any machine.
    Always,
}

/// A button of a prompt with its controller glyph and key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptOption {
    pub answer: Answer,
    pub label: String,
    pub button: PadButton,
    pub key: Key,
}

/// A question to show: title, text and the options, the same in every game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub kind: PromptKind,
    /// Whose progress (account name), for local multiplayer.
    pub account: String,
    pub title: String,
    pub text: String,
    pub options: Vec<PromptOption>,
}

/// Where the flow is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlowState {
    /// Nothing started.
    Idle,
    Fetching,
    /// Waiting for the player.
    Asking(PromptKind),
    /// Applying an answer / uploading / downloading.
    Working,
    /// Loading may go on; the game is running.
    Ready,
    /// Quit handled: the game may exit.
    Done,
}

/// Something the game should know about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlowEvent {
    /// Show this prompt (also available as [`SyncFlow::prompt`]).
    Prompt(Prompt),
    /// Loading may continue: read progress now (it may have been replaced).
    Ready { offline: bool, replaced: bool },
    /// The game may exit.
    Done,
    /// A cloud save is downloaded: load it from here.
    SaveDownloaded { name: String, path: PathBuf },
    /// A background step failed (shown briefly; the flow went on).
    Error(String),
}

enum Job {
    Fetched(crate::Result<RemoteStatus>),
    Applied { replaced: bool, result: crate::Result<()> },
    Uploaded(crate::Result<()>),
    SavesUploaded(crate::Result<()>),
    SaveDownloaded(String, crate::Result<PathBuf>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Load,
    Quit,
    Session,
}

/// The flow for one account.
pub struct SyncFlow {
    backend: Arc<Mutex<Box<dyn SyncBackend>>>,
    account: String,
    state: FlowState,
    phase: Phase,
    status: RemoteStatus,
    prompt: Option<Prompt>,
    pending_saves: Vec<LocalSave>,
    jobs: Option<Receiver<Job>>,
    tx: std::sync::mpsc::Sender<Job>,
    running: usize,
    events: Vec<FlowEvent>,
}

impl SyncFlow {
    /// `account`: the name shown in prompts.
    pub fn new(backend: Box<dyn SyncBackend>, account: &str) -> SyncFlow {
        let (tx, rx) = channel();
        SyncFlow {
            backend: Arc::new(Mutex::new(backend)),
            account: account.into(),
            state: FlowState::Idle,
            phase: Phase::Load,
            status: RemoteStatus::default(),
            prompt: None,
            pending_saves: Vec::new(),
            jobs: Some(rx),
            tx,
            running: 0,
            events: Vec::new(),
        }
    }

    pub fn state(&self) -> &FlowState {
        &self.state
    }

    /// The question to show now, if any.
    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// What the last fetch found.
    pub fn status(&self) -> &RemoteStatus {
        &self.status
    }

    /// Loading may continue (fetch done, answered and applied).
    pub fn ready(&self) -> bool {
        matches!(self.state, FlowState::Ready | FlowState::Done)
    }

    /// The game may exit.
    pub fn done(&self) -> bool {
        self.state == FlowState::Done
    }

    /// Run `f` on the backend in the background; its result comes back as a [`Job`].
    fn spawn(&mut self, f: impl FnOnce(&mut dyn SyncBackend) -> Job + Send + 'static) {
        let backend = self.backend.clone();
        let tx = self.tx.clone();
        self.running += 1;
        std::thread::spawn(move || {
            let job = {
                let mut b = backend.lock().unwrap_or_else(|e| e.into_inner());
                f(b.as_mut())
            };
            let _ = tx.send(job);
        });
    }

    /// Start fetching (call when the loading screen appears).
    pub fn start_loading(&mut self) {
        if self.state != FlowState::Idle {
            return;
        }
        self.phase = Phase::Load;
        self.state = FlowState::Fetching;
        self.spawn(|b| Job::Fetched(b.fetch()));
    }

    /// The player quits: upload (or ask) if local progress changed. Poll
    /// until [`SyncFlow::done`].
    pub fn quit(&mut self) {
        if matches!(self.state, FlowState::Done) {
            return;
        }
        self.phase = Phase::Quit;
        let (changed, prefs) = {
            let b = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            (b.local_changed(), b.prefs())
        };
        if !changed {
            self.finish_quit();
        } else if prefs.upload == Pref::Always {
            self.state = FlowState::Working;
            self.spawn(|b| Job::Uploaded(b.upload()));
        } else {
            self.ask(PromptKind::Upload);
        }
    }

    /// After a session: offer these changed savegames for upload (asks
    /// unless the player chose "always").
    pub fn offer_saves(&mut self, saves: Vec<LocalSave>) {
        if saves.is_empty() {
            return;
        }
        self.phase = Phase::Session;
        let prefs = self.backend.lock().unwrap_or_else(|e| e.into_inner()).prefs();
        self.pending_saves = saves;
        if prefs.upload == Pref::Always {
            self.upload_pending_saves();
        } else {
            let infos = self.pending_saves.iter().map(|s| s.info.clone()).collect();
            self.ask(PromptKind::UploadSaves(infos));
        }
    }

    fn upload_pending_saves(&mut self) {
        let saves = std::mem::take(&mut self.pending_saves);
        self.state = FlowState::Working;
        self.spawn(move |b| Job::SavesUploaded(saves.iter().try_for_each(|s| b.upload_save(s))));
    }

    /// The savegames in the account, to list next to local saves.
    pub fn cloud_saves(&self) -> Vec<SaveInfo> {
        self.backend.lock().unwrap_or_else(|e| e.into_inner()).cloud_saves()
    }

    /// Download a cloud save in the background: [`FlowEvent::SaveDownloaded`].
    pub fn download_save(&mut self, name: &str) {
        let name = name.to_string();
        self.spawn(move |b| {
            let r = b.download_save(&name);
            Job::SaveDownloaded(name, r)
        });
    }

    fn ask(&mut self, kind: PromptKind) {
        self.prompt = Some(build_prompt(&kind, &self.account, &self.status));
        self.events.push(FlowEvent::Prompt(self.prompt.clone().expect("just set")));
        self.state = FlowState::Asking(kind);
    }

    /// The player answered the current prompt.
    pub fn answer(&mut self, answer: Answer) {
        let FlowState::Asking(kind) = self.state.clone() else { return };
        self.prompt = None;
        if answer == Answer::Always {
            let mut b = self.backend.lock().unwrap_or_else(|e| e.into_inner());
            let mut p = b.prefs();
            match kind {
                PromptKind::Download { .. } => p.download = Pref::Always,
                _ => p.upload = Pref::Always,
            }
            if let Err(e) = b.set_prefs(p) {
                self.events.push(FlowEvent::Error(e.to_string()));
            }
        }
        let yes = answer != Answer::No;
        match kind {
            PromptKind::Download { .. } => {
                self.state = FlowState::Working;
                if answer == Answer::Always {
                    self.spawn(|b| Job::Applied { replaced: true, result: b.use_newest() });
                } else if yes {
                    self.spawn(|b| Job::Applied { replaced: true, result: b.use_remote() });
                } else {
                    self.spawn(|b| Job::Applied { replaced: false, result: b.keep_local() });
                }
            }
            PromptKind::Upload => {
                if yes {
                    self.state = FlowState::Working;
                    self.spawn(|b| Job::Uploaded(b.upload()));
                } else {
                    self.finish_quit();
                }
            }
            PromptKind::UploadSaves(_) => {
                if yes {
                    self.upload_pending_saves();
                } else {
                    self.pending_saves.clear();
                    self.state = FlowState::Ready;
                }
            }
        }
    }

    fn finish_quit(&mut self) {
        self.state = FlowState::Done;
        self.events.push(FlowEvent::Done);
    }

    fn set_ready(&mut self, replaced: bool) {
        self.state = FlowState::Ready;
        self.events.push(FlowEvent::Ready { offline: !self.status.reachable, replaced });
    }

    /// Advance: collect finished background work. Returns the events since
    /// the last call (prompts to show, ready, done, downloads).
    pub fn poll(&mut self) -> Vec<FlowEvent> {
        let rx = self.jobs.take().expect("receiver");
        while let Ok(job) = rx.try_recv() {
            self.running -= 1;
            self.on_job(job);
        }
        self.jobs = Some(rx);
        std::mem::take(&mut self.events)
    }

    /// Block until no background work is left (tests, headless tools).
    pub fn wait(&mut self) -> Vec<FlowEvent> {
        let mut out = Vec::new();
        loop {
            out.extend(self.poll());
            if self.running == 0 {
                return out;
            }
            let rx = self.jobs.take().expect("receiver");
            let job = rx.recv();
            self.jobs = Some(rx);
            if let Ok(job) = job {
                self.running -= 1;
                self.on_job(job);
            }
        }
    }

    fn on_job(&mut self, job: Job) {
        match job {
            Job::Fetched(Ok(status)) => {
                self.status = status;
                if self.status.reachable && (self.status.remote_newer || self.status.conflict) {
                    let always = self.backend.lock().unwrap_or_else(|e| e.into_inner()).prefs().download == Pref::Always;
                    if always && !self.status.conflict {
                        self.state = FlowState::Working;
                        self.spawn(|b| Job::Applied { replaced: true, result: b.use_newest() });
                    } else {
                        self.ask(PromptKind::Download { conflict: self.status.conflict });
                    }
                } else {
                    self.set_ready(false);
                }
            }
            Job::Fetched(Err(e)) => {
                // Offline or the server failed: play with local progress.
                log::info!("sync fetch: {e}");
                self.status = RemoteStatus::default();
                self.set_ready(false);
            }
            Job::Applied { replaced, result } => {
                if let Err(e) = result {
                    self.events.push(FlowEvent::Error(e.to_string()));
                }
                self.set_ready(replaced);
            }
            Job::Uploaded(r) => {
                if let Err(e) = r {
                    // The journal keeps the changes for the next run.
                    self.events.push(FlowEvent::Error(e.to_string()));
                }
                if self.phase == Phase::Quit {
                    self.finish_quit();
                } else {
                    self.state = FlowState::Ready;
                }
            }
            Job::SavesUploaded(r) => {
                if let Err(e) = r {
                    self.events.push(FlowEvent::Error(e.to_string()));
                }
                self.state = FlowState::Ready;
            }
            Job::SaveDownloaded(name, Ok(path)) => self.events.push(FlowEvent::SaveDownloaded { name, path }),
            Job::SaveDownloaded(_, Err(e)) => self.events.push(FlowEvent::Error(e.to_string())),
        }
    }
}

/// "3 hours ago", "yesterday", for prompts. `now` and `then` in Unix seconds.
pub fn ago(now: i64, then: i64) -> String {
    use crate::i18n::{Arg, format, text};
    let d = (now - then).max(0);
    match d {
        0..=59 => text("wz-ago-now"),
        60..=3599 => format("wz-ago-minutes", &[("count", Arg::from(d / 60))]),
        3600..=86399 => format("wz-ago-hours", &[("count", Arg::from(d / 3600))]),
        86400..=172799 => text("wz-ago-yesterday"),
        _ => format("wz-ago-days", &[("count", Arg::from(d / 86400))]),
    }
}

fn opt(answer: Answer, label: &str) -> PromptOption {
    let (button, key) = match answer {
        Answer::Yes => (PadButton::South, Key::Enter),
        Answer::No => (PadButton::East, Key::Esc),
        Answer::Always => (PadButton::North, Key::Char('A')),
    };
    PromptOption { answer, label: crate::i18n::text(label), button, key }
}

fn build_prompt(kind: &PromptKind, account: &str, status: &RemoteStatus) -> Prompt {
    let now = crate::unix_now();
    use crate::i18n::{Arg, text};
    let (title, text, options) = match kind {
        PromptKind::Download { conflict } => {
            let source = match (&status.remote_device, status.remote_updated_at) {
                (Some(d), Some(t)) => Some(std::format!("{d}, {}", ago(now, t))),
                (Some(d), None) => Some(d.clone()),
                (None, Some(t)) => Some(ago(now, t)),
                (None, None) => None,
            };
            let question = match (&source, *conflict) {
                (Some(s), true) => crate::i18n::format("wz-sync-conflict-from", &[("source", Arg::from(s))]),
                (Some(s), false) => crate::i18n::format("wz-sync-newer-from", &[("source", Arg::from(s))]),
                (None, true) => text("wz-sync-conflict"),
                (None, false) => text("wz-sync-newer"),
            };
            (
                text("wz-sync-newer-title"),
                question,
                vec![opt(Answer::Yes, "wz-sync-use"), opt(Answer::No, "wz-sync-keep"), opt(Answer::Always, "wz-sync-always-newest")],
            )
        }
        PromptKind::Upload => (
            text("wz-sync-upload-title"),
            text("wz-sync-upload"),
            vec![opt(Answer::Yes, "wz-sync-upload-yes"), opt(Answer::No, "wz-sync-not-now"), opt(Answer::Always, "wz-sync-always")],
        ),
        PromptKind::UploadSaves(saves) => {
            let question = match saves.as_slice() {
                [one] => crate::i18n::format("wz-sync-save-one", &[("title", Arg::from(&one.title))]),
                many => crate::i18n::format("wz-sync-save-many", &[("count", Arg::from(many.len()))]),
            };
            (
                text("wz-sync-save-title"),
                question,
                vec![opt(Answer::Yes, "wz-sync-upload-yes"), opt(Answer::No, "wz-sync-not-now"), opt(Answer::Always, "wz-sync-always")],
            )
        }
    };
    Prompt { kind: kind.clone(), account: account.into(), title, text, options }
}

/// An in-memory backend for tests and demos: "remote" and "local" are values.
#[derive(Clone, Debug, Default)]
pub struct MemorySync {
    pub reachable: bool,
    pub remote: Option<(serde_json::Value, i64)>,
    pub local: Option<(serde_json::Value, i64)>,
    /// Local changed since the last upload.
    pub dirty: bool,
    pub prefs: SyncPrefs,
    pub saves: Vec<SaveInfo>,
    pub uploads: u32,
}

impl SyncBackend for MemorySync {
    fn fetch(&mut self) -> crate::Result<RemoteStatus> {
        if !self.reachable {
            return Err(crate::Error::Other("offline".into()));
        }
        let r = self.remote.as_ref().map(|r| r.1);
        let l = self.local.as_ref().map(|l| l.1);
        let newer = r.is_some() && r > l;
        Ok(RemoteStatus {
            reachable: true,
            remote_newer: newer,
            conflict: newer && self.dirty,
            remote_updated_at: r,
            remote_device: Some("another device".into()),
            local_updated_at: l,
        })
    }
    fn use_remote(&mut self) -> crate::Result<()> {
        self.local = self.remote.clone();
        self.dirty = false;
        Ok(())
    }
    fn keep_local(&mut self) -> crate::Result<()> {
        Ok(())
    }
    fn local_changed(&self) -> bool {
        self.dirty
    }
    fn upload(&mut self) -> crate::Result<()> {
        if !self.reachable {
            return Err(crate::Error::Other("offline: kept for later".into()));
        }
        self.remote = self.local.clone();
        self.dirty = false;
        self.uploads += 1;
        Ok(())
    }
    fn prefs(&self) -> SyncPrefs {
        self.prefs
    }
    fn set_prefs(&mut self, prefs: SyncPrefs) -> crate::Result<()> {
        self.prefs = prefs;
        Ok(())
    }
    fn cloud_saves(&self) -> Vec<SaveInfo> {
        self.saves.clone()
    }
    fn upload_save(&mut self, save: &LocalSave) -> crate::Result<()> {
        self.saves.retain(|s| s.name != save.info.name);
        self.saves.push(save.info.clone());
        Ok(())
    }
    fn download_save(&mut self, name: &str) -> crate::Result<PathBuf> {
        self.saves.iter().find(|s| s.name == name).map(|s| PathBuf::from(format!("/tmp/{}", s.name))).ok_or_else(|| crate::Error::Other("no such save".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A backend we can inspect after the flow took it.
    #[derive(Clone)]
    struct Shared(Arc<Mutex<MemorySync>>);
    impl SyncBackend for Shared {
        fn fetch(&mut self) -> crate::Result<RemoteStatus> {
            self.0.lock().unwrap().fetch()
        }
        fn use_remote(&mut self) -> crate::Result<()> {
            self.0.lock().unwrap().use_remote()
        }
        fn keep_local(&mut self) -> crate::Result<()> {
            self.0.lock().unwrap().keep_local()
        }
        fn local_changed(&self) -> bool {
            self.0.lock().unwrap().local_changed()
        }
        fn upload(&mut self) -> crate::Result<()> {
            self.0.lock().unwrap().upload()
        }
        fn prefs(&self) -> SyncPrefs {
            self.0.lock().unwrap().prefs()
        }
        fn set_prefs(&mut self, p: SyncPrefs) -> crate::Result<()> {
            self.0.lock().unwrap().set_prefs(p)
        }
        fn cloud_saves(&self) -> Vec<SaveInfo> {
            self.0.lock().unwrap().cloud_saves()
        }
        fn upload_save(&mut self, s: &LocalSave) -> crate::Result<()> {
            self.0.lock().unwrap().upload_save(s)
        }
        fn download_save(&mut self, n: &str) -> crate::Result<PathBuf> {
            self.0.lock().unwrap().download_save(n)
        }
    }

    fn flow(m: MemorySync) -> (SyncFlow, Arc<Mutex<MemorySync>>) {
        let shared = Arc::new(Mutex::new(m));
        (SyncFlow::new(Box::new(Shared(shared.clone())), "Ada"), shared)
    }

    #[test]
    fn remote_newer_asks_and_always_sticks() {
        let (mut f, m) = flow(MemorySync { reachable: true, remote: Some((json!(2), 200)), local: Some((json!(1), 100)), ..Default::default() });
        f.start_loading();
        let ev = f.wait();
        assert!(matches!(&ev[..], [FlowEvent::Prompt(p)] if p.kind == PromptKind::Download { conflict: false } && p.options.len() == 3));
        assert!(!f.ready());
        f.answer(Answer::Always);
        let ev = f.wait();
        assert_eq!(ev, vec![FlowEvent::Ready { offline: false, replaced: true }]);
        assert_eq!(m.lock().unwrap().local, Some((json!(2), 200)));
        assert_eq!(m.lock().unwrap().prefs.download, Pref::Always);
        // Next start: no question.
        m.lock().unwrap().remote = Some((json!(3), 300));
        let (mut g, _) = flow(m.lock().unwrap().clone());
        g.start_loading();
        assert_eq!(g.wait(), vec![FlowEvent::Ready { offline: false, replaced: true }]);
    }

    #[test]
    fn keep_local_and_offline() {
        let (mut f, m) = flow(MemorySync { reachable: true, remote: Some((json!(2), 200)), local: Some((json!(1), 100)), ..Default::default() });
        f.start_loading();
        f.wait();
        f.answer(Answer::No);
        assert_eq!(f.wait(), vec![FlowEvent::Ready { offline: false, replaced: false }]);
        assert_eq!(m.lock().unwrap().local, Some((json!(1), 100)));
        let (mut g, _) = flow(MemorySync::default());
        g.start_loading();
        assert_eq!(g.wait(), vec![FlowEvent::Ready { offline: true, replaced: false }]);
    }

    #[test]
    fn quit_asks_to_upload_only_when_changed() {
        let (mut f, m) = flow(MemorySync { reachable: true, local: Some((json!(1), 100)), ..Default::default() });
        f.start_loading();
        f.wait();
        f.quit();
        assert!(f.done(), "nothing changed: exit at once");
        let (mut f, _) = flow(m.lock().unwrap().clone());
        f.start_loading();
        f.wait();
        let shared = {
            let (g, s) = flow(MemorySync { reachable: true, local: Some((json!(1), 100)), dirty: true, ..Default::default() });
            f = g;
            s
        };
        f.start_loading();
        f.wait();
        f.quit();
        assert!(matches!(f.state(), FlowState::Asking(PromptKind::Upload)));
        assert_eq!(f.prompt().unwrap().options[0].button, PadButton::South);
        f.answer(Answer::Yes);
        assert!(f.wait().contains(&FlowEvent::Done));
        assert_eq!(shared.lock().unwrap().uploads, 1);
        // "Always": no question next time.
        shared.lock().unwrap().prefs.upload = Pref::Always;
        shared.lock().unwrap().dirty = true;
        let (mut g, _) = flow(shared.lock().unwrap().clone());
        g.quit();
        assert!(g.wait().contains(&FlowEvent::Done));
    }

    #[test]
    fn saves_offer_and_download() {
        let (mut f, m) = flow(MemorySync { reachable: true, ..Default::default() });
        f.start_loading();
        f.wait();
        let save = LocalSave {
            info: SaveInfo { name: "slot1".into(), title: "Campaign".into(), updated_at: 5, playtime: Some(60), progress: None, size: 10 },
            path: PathBuf::from("/x"),
        };
        f.offer_saves(vec![save]);
        let p = f.prompt().unwrap();
        assert!(p.text.contains("Campaign"), "{}", p.text);
        f.answer(Answer::Yes);
        f.wait();
        assert_eq!(f.cloud_saves().len(), 1);
        assert_eq!(m.lock().unwrap().saves[0].name, "slot1");
        f.download_save("slot1");
        let ev = f.wait();
        assert!(matches!(&ev[..], [FlowEvent::SaveDownloaded { name, .. }] if name == "slot1"));
    }

    #[test]
    fn conflict_always_asks() {
        let (mut f, _) = flow(MemorySync {
            reachable: true,
            remote: Some((json!(2), 200)),
            local: Some((json!(1), 100)),
            dirty: true,
            prefs: SyncPrefs { download: Pref::Always, upload: Pref::Ask },
            ..Default::default()
        });
        f.start_loading();
        let ev = f.wait();
        assert!(matches!(&ev[..], [FlowEvent::Prompt(p)] if p.kind == PromptKind::Download { conflict: true }));
    }

    #[test]
    fn ago_texts() {
        crate::i18n::set_language("en");
        assert_eq!(ago(1000, 1000), "just now");
        assert_eq!(ago(10_000, 10_000 - 7200), "2 hours ago");
        assert_eq!(ago(1_000_000, 1_000_000 - 86400 * 3), "3 days ago");
    }

    #[test]
    fn prefs_json() {
        let p: SyncPrefs = serde_json::from_str(r#"{"download":"always"}"#).unwrap();
        assert_eq!(p, SyncPrefs { download: Pref::Always, upload: Pref::Ask });
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"download":"always","upload":"ask"}"#);
    }
}
