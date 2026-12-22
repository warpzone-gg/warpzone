//! Seamless game switching (2026-11-05): from one game to the next
//! without a single second in which nobody plays.
//!
//! The classic [`super::switch_to`] starts the other game and exits: the
//! players look at a loading screen until it is up. Seamless switching runs
//! both for a moment instead:
//!
//! 1. The game being left (**A**, [`Outgoing`]) starts the target (**B**)
//!    with a hand-off that names an exchange directory
//!    `<home>/warp/live/<switch>/` ([`super::Handoff::seamless`]) and plays on.
//! 2. B ([`Standby`]) starts **hidden** (no window shown, no sound, no input),
//!    waits for a save of its own still being written ([`save_pending`]),
//!    loads the players' last save of B (their `_wz.warp` state, local —
//!    nothing goes to the server for this), joins B's room through
//!    Warpzone, and says [`Standby::ready`] — paused at the first frame.
//! 3. Online, every machine does 1–2 on the host's [`WarpMessage::Prepare`]
//!    and answers [`WarpMessage::Ready`]; the host ([`Group`]) sends
//!    [`WarpMessage::Go`] once all are ready. Offline, A goes on as soon as
//!    its own B is ready.
//! 4. A calls [`Outgoing::take_over`]: B shows its window, takes input and
//!    sound, unpauses and says [`Standby::active`]. Then A hides its window,
//!    mutes, stops reading input ([`Progress::Active`]), saves in the
//!    background ([`Outgoing::saving`]) and exits ([`Outgoing::done`]).
//!
//! Both sides show the other's state in one short line ([`Outgoing::status_line`],
//! [`Standby::status_line`]): "Jedi Knight II lädt den Spielstand … 7 s". A
//! percentage only when the game reports one; most loaders cannot know.
//!
//! Whatever goes wrong before the take-over (B crashes, times out, a machine
//! cannot load it) aborts the switch and everybody plays on in A — that is the
//! point: gameplay never stops. If A dies while B is loading, B takes over as
//! soon as it is ready.
//!
//! A game opts in with [`declare`] at every start; a target that has not
//! declared it from its current install ([`supports`]) gets the classic
//! switch, so older games keep working. Desktop only (Linux, Windows, macOS,
//! Steam Deck): Android does not keep a second game process alive in the
//! background.
//!
//! The exchange is plain JSON files written atomically and polled, so any
//! language can take part (the C API wraps all of it); each side rewrites its
//! file at least every [`HEARTBEAT_MS`] while it polls, and a file that stops
//! changing for [`STALE_MS`] counts as a process that died.

use super::{Handoff, HandoffPlayer, HandoffRoom, Switched, WarpLaunch, WarpMessage};
use crate::i18n::{self, Arg};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// B must have written its first status by then (process start, through the
/// launcher; the target is installed already, see [`supports`]).
pub const ACK_TIMEOUT: Duration = Duration::from_secs(45);
/// B must be ready by then (loading, connecting, waiting for a save).
pub const READY_TIMEOUT: Duration = Duration::from_secs(240);
/// A status file not rewritten for this long belongs to a process that died.
pub const STALE_MS: i64 = 15_000;
/// The same while saving: a save may block the writing thread for a while.
pub const SAVING_STALE_MS: i64 = 120_000;
/// How often [`Outgoing::poll`] / [`Standby::poll`] rewrite their file.
pub const HEARTBEAT_MS: i64 = 500;

const FROM: &str = "from.json";
const TO: &str = "to.json";
const GO: &str = "go";
const ABORT: &str = "abort";
const ROOM: &str = "room.json";

/// B's room on this machine, once it is known (`room.json` in the exchange
/// directory). Online, B's room can only be hosted by the host's own B (a
/// room closes with the client that hosted it, and a client belongs to one
/// game), so its id is not known when the switch starts: the host's B hosts
/// it and says so with [`Standby::set_room`], the host's A reads it with
/// [`Outgoing::room`] and sends it to the guests ([`Group::set_room`],
/// [`WarpMessage::Room`]), each guest's A passes it on with
/// [`Outgoing::set_room`], and the guest's B finds it in [`Standby::room`].
///
/// Guests need the `code` or the `invite` to get into an unlisted room (the
/// server answers "no such room" to a bare id): the host's B hands both on
/// ([`Standby::set_live_room`] with what `RoomHosted` said), and the guest's
/// B joins with [`LiveRoom::secret`] (`join(room, code, secret)`) or the
/// invite link (`wz_handle_launch`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRoom {
    pub room: String,
    /// The room's join code, when there is one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// The invite link (`warpzone://join/<room>#<secret>`, `RoomHosted`'s
    /// `invite`), when known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub invite: String,
}

impl LiveRoom {
    /// The invite's secret (the part after `#`), for `join(room, code, secret)`.
    pub fn secret(&self) -> Option<&str> {
        self.invite.split_once('#').map(|(_, s)| s).filter(|s| !s.is_empty())
    }
}

fn valid_room(room: &str) -> bool {
    !room.is_empty() && room.len() <= 128 && !room.chars().any(char::is_control)
}

fn read_room(dir: &Path) -> Option<LiveRoom> {
    let r: LiveRoom = serde_json::from_slice(&std::fs::read(dir.join(ROOM)).ok()?).ok()?;
    valid_room(&r.room).then_some(r)
}

fn write_room(dir: &Path, r: &LiveRoom) -> crate::Result<()> {
    if !valid_room(&r.room) || r.code.len() > 64 || r.invite.len() > 512 || r.code.chars().chain(r.invite.chars()).any(char::is_control) {
        return Err(crate::Error::Other(format!("invalid room {:?}", r.room)));
    }
    warpzone_core::paths::write_atomic(&dir.join(ROOM), &serde_json::to_vec(r).expect("serialisable"))?;
    Ok(())
}

/// Where a side of the switch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    // B, in standby:
    /// Started, nothing loaded yet.
    Starting,
    /// Another process of this game is still writing the save B needs.
    WaitingForSave,
    /// Loading the save (or starting a new game with the last settings).
    Loading,
    /// Joining the room, connecting the players.
    Connecting,
    /// Connected, waiting for the other machines' games.
    WaitingForPlayers,
    /// Loaded, connected, paused at the first frame: may take over.
    Ready,
    /// B: shown and played. A: hidden, about to save.
    Active,
    // A:
    /// Played on while B loads.
    Playing,
    /// Hidden, writing its save.
    Saving,
    /// Saved; the process exits.
    Done,
    /// Gave up (`detail` says why).
    Failed,
}

/// One side's file (`from.json` for A, `to.json` for B).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub game: String,
    pub phase: Phase,
    /// The game's own short line, in the player's language (optional).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// 0..=1, only when the game really knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
    /// When this phase began (Unix ms).
    pub since_ms: i64,
    /// Last rewrite (Unix ms): the heartbeat.
    pub updated_ms: i64,
}

impl Status {
    fn new(game: &str, phase: Phase) -> Status {
        let now = now_ms();
        Status { game: game.into(), phase, detail: String::new(), progress: None, since_ms: now, updated_ms: now }
    }

    /// Its process stopped rewriting it.
    pub fn stale(&self, now_ms: i64) -> bool {
        let limit = if self.phase == Phase::Saving { SAVING_STALE_MS } else { STALE_MS };
        now_ms - self.updated_ms > limit
    }

    fn set(&mut self, phase: Phase, detail: &str, progress: Option<f32>) {
        if phase != self.phase {
            self.since_ms = now_ms();
        }
        self.phase = phase;
        self.detail = detail.into();
        self.progress = progress.map(|p| p.clamp(0.0, 1.0));
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// `<home>/warp/live/`.
pub fn live_root() -> PathBuf {
    warpzone_core::paths::home().join("warp").join("live")
}

/// A switch id comes over the network: one short directory name.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A new switch id.
pub fn new_id() -> String {
    use sha2::Digest;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let seed = format!("{}-{}-{:?}-{n}", now_ms(), std::process::id(), std::thread::current().id());
    let h = sha2::Sha256::digest(seed.as_bytes());
    format!("{:x}-{}", now_ms(), hex::encode(&h[..4]))
}

fn read_status(path: &Path) -> Option<Status> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_status(path: &Path, st: &Status) {
    if let Err(e) = serde_json::to_vec(st).map_err(std::io::Error::other).and_then(|b| warpzone_core::paths::write_atomic(path, &b)) {
        log::warn!("seamless warp: {}: {e}", path.display());
    }
}

/// Exchange directories older than a day are left-overs.
fn clean_old(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 86_400);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The game's name from the catalog cache, else its id.
pub fn game_name(id: &str) -> String {
    super::catalog::load().into_iter().find(|e| e.desc.id == id).map(|e| e.desc.name).unwrap_or_else(|| id.to_string())
}

/// "Jedi Knight II lädt den Spielstand … · 7 s" for one side's status.
pub fn status_text(name: &str, st: &Status, now_ms: i64) -> String {
    let key = match st.phase {
        Phase::Starting => "wz-seamless-starting",
        Phase::WaitingForSave => "wz-seamless-waiting-save",
        Phase::Loading => "wz-seamless-loading",
        Phase::Connecting => "wz-seamless-connecting",
        Phase::WaitingForPlayers => "wz-seamless-waiting-players",
        Phase::Ready => "wz-seamless-ready",
        Phase::Active | Phase::Playing => "wz-seamless-ready",
        Phase::Saving => "wz-seamless-saving",
        Phase::Done => "wz-seamless-saved",
        Phase::Failed => "wz-seamless-failed",
    };
    let mut line = i18n::format(key, &[("game", Arg::from(name)), ("reason", Arg::from(st.detail.as_str()))]);
    if !st.detail.is_empty() && st.phase != Phase::Failed {
        line.push_str(" · ");
        line.push_str(&st.detail);
    }
    if matches!(st.phase, Phase::Ready | Phase::Done | Phase::Failed | Phase::Active | Phase::Playing) {
        return line;
    }
    line.push_str(" · ");
    match st.progress {
        Some(p) => line.push_str(&format!("{:.0} %", p * 100.0)),
        None => line.push_str(&i18n::format("wz-seamless-seconds", &[("seconds", Arg::from(((now_ms - st.since_ms).max(0) / 1000) as f64))])),
    }
    line
}

// ------------------------------------------------------------------ opt-in

#[derive(Serialize, Deserialize)]
struct Declared {
    game: String,
    version: String,
    exe: PathBuf,
    kit: String,
}

fn declared_path(game: &str) -> PathBuf {
    warpzone_core::paths::home().join("warp").join("seamless").join(format!("{game}.json"))
}

/// "This build of `game` can start in standby": call it at every start of a
/// game that implements [`Standby`]. Recorded with the running executable,
/// so an update to a build without it, or a different install, does not
/// inherit it.
pub fn declare(game: &str, version: &str) -> crate::Result<()> {
    let exe = std::env::current_exe()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let d = Declared { game: game.into(), version: version.into(), exe, kit: env!("CARGO_PKG_VERSION").into() };
    let path = declared_path(game);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    warpzone_core::paths::write_atomic(&path, &serde_json::to_vec_pretty(&d)?)?;
    Ok(())
}

/// Can `game` be switched to seamlessly on this machine? Its current
/// install (or, for a game not installed by Warpzone, its last run) has
/// [`declare`]d it.
pub fn supports(game: &str) -> bool {
    let Some(d) = std::fs::read(declared_path(game)).ok().and_then(|b| serde_json::from_slice::<Declared>(&b).ok()) else {
        return false;
    };
    if !d.exe.is_file() {
        return false;
    }
    match warpzone_core::install::installed(game) {
        Some(inst) => {
            let dir = inst.dir.canonicalize().unwrap_or(inst.dir);
            d.exe.starts_with(&dir)
        }
        None => true,
    }
}

/// Is another process of `game` still writing its save (the A of an earlier
/// switch away from it)? B waits for that before loading.
pub fn save_pending(game: &str) -> bool {
    save_pending_in(&live_root(), game, None)
}

fn save_pending_in(root: &Path, game: &str, except: Option<&str>) -> bool {
    let now = now_ms();
    std::fs::read_dir(root).into_iter().flatten().flatten().any(|e| {
        if except.is_some_and(|x| e.file_name().to_string_lossy() == x) {
            return false;
        }
        read_status(&e.path().join(FROM)).is_some_and(|st| {
            st.game == game && matches!(st.phase, Phase::Playing | Phase::Active | Phase::Saving) && !st.stale(now) && {
                // Playing/Active: only once B took over is A about to save.
                st.phase == Phase::Saving || e.path().join(GO).exists()
            }
        })
    })
}

// ------------------------------------------------------------------ A

/// What [`Outgoing::poll`] found.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// B is on its way (its status, once it wrote one).
    Preparing(Option<Status>),
    /// B is ready: [`Outgoing::take_over`] when the group is.
    Ready,
    /// B took over: hide, mute, stop reading input, then save.
    Active,
    /// The switch is off; play on. The reason, in English, for the log.
    Failed(String),
}

/// The game being left.
pub struct Outgoing {
    pub id: String,
    pub from: String,
    pub to: String,
    dir: PathBuf,
    started: Instant,
    switched: Option<Switched>,
    me: Status,
    target: Option<Status>,
    target_name: String,
    go_sent: bool,
    failed: Option<String>,
    ready_timeout: Duration,
    ack_timeout: Duration,
}

impl Outgoing {
    /// Start `to` in standby with these players (and room). `id`: the host's
    /// switch id from [`WarpMessage::Prepare`], `None` for a new one.
    /// Fails when `to` cannot be switched to seamlessly ([`supports`]) —
    /// then use [`super::switch_to`].
    /// Hands on no answered inputs: see [`Outgoing::begin_with_inputs`].
    pub fn begin(from: &str, to: &str, players: Vec<HandoffPlayer>, room: Option<HandoffRoom>, id: Option<&str>) -> crate::Result<Outgoing> {
        Outgoing::begin_with_inputs(from, to, players, room, id, Vec::new())
    }

    /// [`Outgoing::begin`] that hands the answered inputs on (2026-11-18,
    /// [`super::HandoffInput`]), so the target asks only new ones.
    pub fn begin_with_inputs(
        from: &str,
        to: &str,
        players: Vec<HandoffPlayer>,
        room: Option<HandoffRoom>,
        id: Option<&str>,
        inputs: Vec<super::HandoffInput>,
    ) -> crate::Result<Outgoing> {
        if !supports(to) {
            return Err(crate::Error::Other(format!("{to} cannot be switched to seamlessly here")));
        }
        let mut o = Outgoing::prepare(&live_root(), from, to, id)?;
        let handoff = Handoff { from: from.into(), to: to.into(), players, room, created: crate::unix_now(), seamless: Some(o.id.clone()), inputs };
        match super::switch_to_handoff(&handoff) {
            Ok(s) => o.switched = Some(s),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&o.dir);
                return Err(e);
            }
        }
        o.target_name = game_name(to);
        Ok(o)
    }

    /// The exchange directory and A's first status, without starting B.
    fn prepare(root: &Path, from: &str, to: &str, id: Option<&str>) -> crate::Result<Outgoing> {
        let id = match id {
            Some(i) if valid_id(i) => i.to_string(),
            Some(i) => return Err(crate::Error::Other(format!("invalid switch id {i:?}"))),
            None => new_id(),
        };
        std::fs::create_dir_all(root)?;
        clean_old(root);
        let dir = root.join(&id);
        std::fs::create_dir_all(&dir)?;
        let me = Status::new(from, Phase::Playing);
        write_status(&dir.join(FROM), &me);
        Ok(Outgoing {
            id,
            from: from.into(),
            to: to.into(),
            dir,
            started: Instant::now(),
            switched: None,
            me,
            target: None,
            target_name: to.into(),
            go_sent: false,
            failed: None,
            ready_timeout: READY_TIMEOUT,
            ack_timeout: ACK_TIMEOUT,
        })
    }

    fn beat(&mut self) {
        let now = now_ms();
        if now - self.me.updated_ms >= HEARTBEAT_MS {
            self.me.updated_ms = now;
            write_status(&self.dir.join(FROM), &self.me);
        }
    }

    fn fail(&mut self, reason: String) -> Progress {
        log::warn!("seamless warp {} → {}: {reason}", self.from, self.to);
        let _ = warpzone_core::paths::write_atomic(&self.dir.join(ABORT), reason.as_bytes());
        self.failed = Some(reason.clone());
        self.me.set(Phase::Playing, "", None);
        Progress::Failed(reason)
    }

    /// Call every frame (cheap: one small file read).
    pub fn poll(&mut self) -> Progress {
        if let Some(r) = &self.failed {
            return Progress::Failed(r.clone());
        }
        if matches!(self.me.phase, Phase::Saving | Phase::Done) {
            self.beat();
            return Progress::Active;
        }
        self.beat();
        let now = now_ms();
        self.target = read_status(&self.dir.join(TO));
        // A direct start (no launcher) that died says so.
        if let Some(s) = self.switched.as_mut().filter(|s| !s.via_launcher)
            && let Some(code) = s.exited()
            && self.target.as_ref().is_none_or(|t| t.phase != Phase::Active)
        {
            return self.fail(format!("{} exited ({code}) before taking over", self.to));
        }
        match self.target.clone() {
            None if self.started.elapsed() > self.ack_timeout => self.fail(format!("{} did not start in standby", self.to)),
            None => Progress::Preparing(None),
            Some(t) if t.phase == Phase::Failed => self.fail(format!("{}: {}", self.to, t.detail)),
            Some(t) if t.stale(now) => self.fail(format!("{} stopped responding", self.to)),
            Some(t) if t.phase == Phase::Active => {
                self.me.set(Phase::Active, "", None);
                self.me.updated_ms = 0;
                self.beat();
                Progress::Active
            }
            Some(t) if t.phase == Phase::Ready => Progress::Ready,
            Some(_) if !self.go_sent && self.started.elapsed() > self.ready_timeout => self.fail(format!("{} was not ready in time", self.to)),
            Some(t) => Progress::Preparing(Some(t)),
        }
    }

    /// Tell B to take over (after [`Progress::Ready`]; online: on
    /// [`WarpMessage::Go`]).
    pub fn take_over(&mut self) {
        if self.failed.is_none() && !self.go_sent {
            self.go_sent = true;
            let _ = warpzone_core::paths::write_atomic(&self.dir.join(GO), now_ms().to_string().as_bytes());
        }
    }

    /// Call off the switch (the group aborted, the player cancelled). B exits.
    pub fn abort(&mut self, reason: &str) {
        if self.failed.is_none() {
            self.fail(reason.to_string());
        }
    }

    /// A is hidden and starts writing its save.
    pub fn saving(&mut self) {
        self.me.set(Phase::Saving, "", None);
        self.me.updated_ms = 0;
        self.beat();
    }

    /// Optional, while saving: what is being saved, how far.
    pub fn saving_progress(&mut self, detail: &str, progress: Option<f32>) {
        self.me.set(Phase::Saving, detail, progress);
        self.beat();
    }

    /// Saved: the process may exit now.
    pub fn done(mut self) {
        self.me.set(Phase::Done, "", None);
        self.me.updated_ms = 0;
        self.beat();
    }

    /// B's room, once known: on the host, after its B hosted it
    /// ([`Standby::set_live_room`]) — send it on with [`Group::send_room`].
    pub fn room(&self) -> Option<LiveRoom> {
        read_room(&self.dir)
    }

    /// A guest got B's room from the host ([`WarpMessage::Room`],
    /// [`WarpMessage::live_room`]): pass it on to its B ([`Standby::room`]),
    /// code and invite included.
    pub fn set_live_room(&mut self, room: &LiveRoom) -> crate::Result<()> {
        write_room(&self.dir, room)
    }

    /// [`Outgoing::set_live_room`] without an invite.
    pub fn set_room(&mut self, room: &str, code: &str) -> crate::Result<()> {
        self.set_live_room(&LiveRoom { room: room.into(), code: code.into(), invite: String::new() })
    }

    /// B's last status.
    pub fn target(&self) -> Option<&Status> {
        self.target.as_ref()
    }

    /// The line for A's corner while B loads (`None` once B took over or the
    /// switch failed — a failure is for the log, the players just play on).
    pub fn status_line(&self) -> Option<String> {
        if self.failed.is_some() || matches!(self.me.phase, Phase::Active | Phase::Saving | Phase::Done) {
            return None;
        }
        let st = self
            .target
            .clone()
            .unwrap_or_else(|| Status { since_ms: now_ms() - self.started.elapsed().as_millis() as i64, ..Status::new(&self.to, Phase::Starting) });
        Some(status_text(&self.target_name, &st, now_ms()))
    }
}

// ------------------------------------------------------------------ B

/// What A (or the group) wants from B, from [`Standby::poll`].
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Stay hidden; go on loading or wait.
    Wait,
    /// Show the window, take input and sound, unpause, then [`Standby::active`].
    TakeOver,
    /// The switch is off: exit quietly, without saving.
    Abort(String),
}

/// The game being switched to, while it is hidden.
pub struct Standby {
    pub id: String,
    pub game: String,
    dir: PathBuf,
    me: Status,
    previous: Option<Status>,
    previous_name: String,
    handoff_room: Option<HandoffRoom>,
}

impl Standby {
    /// `Some` when this start is a seamless switch: start hidden, muted,
    /// without input. Writes the first status at once.
    pub fn from_launch(launch: &WarpLaunch, game: &str) -> Option<Standby> {
        let id = launch.handoff.as_ref()?.seamless.as_deref()?;
        let from = launch.handoff.as_ref().map(|h| h.from.clone()).unwrap_or_default();
        let room = launch.handoff.as_ref().and_then(|h| h.room.clone());
        Standby::open_in(&live_root(), id, game, &from, room)
    }

    fn open_in(root: &Path, id: &str, game: &str, from: &str, handoff_room: Option<HandoffRoom>) -> Option<Standby> {
        if !valid_id(id) {
            log::warn!("seamless warp: invalid switch id {id:?}");
            return None;
        }
        let dir = root.join(id);
        if !dir.is_dir() {
            log::warn!("seamless warp: {} is gone", dir.display());
            return None;
        }
        let mut s = Standby { id: id.into(), game: game.into(), dir, me: Status::new(game, Phase::Starting), previous: None, previous_name: from.into(), handoff_room };
        if !from.is_empty() {
            s.previous_name = game_name(from);
        }
        s.write();
        Some(s)
    }

    fn write(&mut self) {
        self.me.updated_ms = now_ms();
        write_status(&self.dir.join(TO), &self.me);
    }

    /// Where loading is (any phase before [`Phase::Ready`]); `detail` the
    /// game's own short line or "", `progress` only when known.
    pub fn report(&mut self, phase: Phase, detail: &str, progress: Option<f32>) {
        self.me.set(phase, detail, progress);
        self.write();
    }

    /// Online, and this machine hosts B's room: host it (with no id of your
    /// own) and tell the others with [`Standby::set_room`].
    pub fn hosts_room(&self) -> bool {
        self.handoff_room.as_ref().is_some_and(|r| r.host)
    }

    /// B's room to join: the hand-off's when it named one, else the one the
    /// host's B hosted ([`LiveRoom`]) once it arrived — `None` meanwhile
    /// (stay in [`Phase::Connecting`] and poll on). Offline (no room in the
    /// hand-off) always `None`.
    pub fn room(&self) -> Option<LiveRoom> {
        let r = self.handoff_room.as_ref()?;
        let live = read_room(&self.dir);
        if !r.id.is_empty() {
            // The hand-off names it; room.json may add its code and invite.
            return Some(live.filter(|l| l.room == r.id).unwrap_or_else(|| LiveRoom { room: r.id.clone(), code: r.code.clone(), invite: r.invite.clone() }));
        }
        live
    }

    /// The host's B hosted B's room: what `RoomHosted` said (id, join code,
    /// invite) for the others. Pass the code and the invite: without them
    /// guests cannot get into an unlisted room.
    pub fn set_live_room(&mut self, room: &LiveRoom) -> crate::Result<()> {
        write_room(&self.dir, room)
    }

    /// [`Standby::set_live_room`] without an invite.
    pub fn set_room(&mut self, room: &str, code: &str) -> crate::Result<()> {
        self.set_live_room(&LiveRoom { room: room.into(), code: code.into(), invite: String::new() })
    }

    /// Loaded, connected, paused at the first frame.
    pub fn ready(&mut self) {
        self.report(Phase::Ready, "", None);
    }

    /// B could not get ready: A plays on. Exit after this.
    pub fn fail(&mut self, reason: &str) {
        self.report(Phase::Failed, reason, None);
    }

    /// Another process of this game is still saving: wait with loading
    /// (report [`Phase::WaitingForSave`] meanwhile).
    pub fn previous_save_pending(&self) -> bool {
        save_pending_in(self.dir.parent().unwrap_or(Path::new(".")), &self.game, Some(&self.id))
    }

    /// Call every frame while hidden, and after the take-over while
    /// [`Standby::status_line`] is wanted.
    pub fn poll(&mut self) -> Order {
        if now_ms() - self.me.updated_ms >= HEARTBEAT_MS {
            self.write();
        }
        self.previous = read_status(&self.dir.join(FROM));
        if self.me.phase == Phase::Active {
            return Order::Wait;
        }
        if let Ok(reason) = std::fs::read_to_string(self.dir.join(ABORT)) {
            return Order::Abort(reason);
        }
        let ready = self.me.phase == Phase::Ready;
        if ready && self.dir.join(GO).exists() {
            return Order::TakeOver;
        }
        // A is gone without saying go: take over as soon as we can.
        let a_gone = self.previous.as_ref().is_none_or(|p| p.stale(now_ms()));
        if ready && a_gone {
            log::warn!("seamless warp: the previous game is gone, taking over");
            return Order::TakeOver;
        }
        Order::Wait
    }

    /// Shown and played now.
    pub fn active(&mut self) {
        self.report(Phase::Active, "", None);
    }

    /// The previous game's last status (after the take-over: its saving).
    pub fn previous(&self) -> Option<&Status> {
        self.previous.as_ref()
    }

    /// After the take-over, while the previous game saves: "Tiberian Sun
    /// speichert … · 3 s"; `None` once it is done or gone.
    pub fn status_line(&self) -> Option<String> {
        let p = self.previous.as_ref()?;
        if self.me.phase != Phase::Active || !matches!(p.phase, Phase::Active | Phase::Saving) || p.stale(now_ms()) {
            return None;
        }
        let shown = if p.phase == Phase::Active { Status { phase: Phase::Saving, ..p.clone() } } else { p.clone() };
        Some(status_text(&self.previous_name, &shown, now_ms()))
    }
}

// ------------------------------------------------------------------ group

/// The host's view of an online seamless switch: who still has to say
/// [`WarpMessage::Ready`].
#[derive(Clone, Debug)]
pub struct Group {
    pub switch: String,
    pub to: String,
    pub room: String,
    waiting: BTreeSet<String>,
    /// Machines that will switch the classic way on Go.
    pub classic: BTreeSet<String>,
    local_ready: bool,
    aborted: Option<String>,
}

/// What a message did to the group.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupEvent {
    /// Everybody (and this machine) is ready: send [`Group::go`] and take over.
    AllReady,
    /// Somebody gave up: send [`Group::abort`] (if not yet) and play on.
    Aborted(String),
}

impl Group {
    /// The host starts a seamless switch for `peers` (their peer ids in the
    /// room): send the returned [`WarpMessage::Prepare`] to all of them on
    /// [`super::WARP_CHANNEL`], reliable, and [`Outgoing::begin`] with the
    /// same id here. `room` is `""` when the host's own B is to host B's
    /// room (the usual case): then [`Group::set_room`] once
    /// [`Outgoing::room`] has it: [`Group::send_room`].
    pub fn new<I: IntoIterator<Item = String>>(to: &str, room: &str, peers: I) -> (Group, WarpMessage) {
        let switch = new_id();
        let g = Group {
            switch: switch.clone(),
            to: to.into(),
            room: room.into(),
            waiting: peers.into_iter().collect(),
            classic: BTreeSet::new(),
            local_ready: false,
            aborted: None,
        };
        (g, WarpMessage::Prepare { switch, to: to.into(), room: room.into() })
    }

    fn check(&self) -> Option<GroupEvent> {
        (self.aborted.is_none() && self.local_ready && self.waiting.is_empty()).then_some(GroupEvent::AllReady)
    }

    /// A message from `peer` on the warp channel.
    pub fn on_message(&mut self, peer: &str, msg: &WarpMessage) -> Option<GroupEvent> {
        match msg {
            WarpMessage::Ready { switch, seamless } if *switch == self.switch => {
                self.waiting.remove(peer);
                if !seamless {
                    self.classic.insert(peer.to_string());
                }
                self.check()
            }
            WarpMessage::Abort { switch, reason } if *switch == self.switch => {
                self.aborted = Some(reason.clone());
                Some(GroupEvent::Aborted(reason.clone()))
            }
            _ => None,
        }
    }

    /// This machine's B is ready ([`Progress::Ready`]).
    pub fn local_ready(&mut self) -> Option<GroupEvent> {
        self.local_ready = true;
        self.check()
    }

    /// A peer left the room: nobody waits for it.
    pub fn peer_left(&mut self, peer: &str) -> Option<GroupEvent> {
        self.waiting.remove(peer);
        self.check()
    }

    /// Machines not ready yet.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// B's room is known now (from [`Outgoing::room`]): send the returned
    /// [`WarpMessage::Room`] to all peers. It carries the room's code and
    /// invite, so guests get into an unlisted room too.
    pub fn send_room(&mut self, room: &LiveRoom) -> WarpMessage {
        self.room = room.room.clone();
        WarpMessage::Room { switch: self.switch.clone(), room: room.room.clone(), code: room.code.clone(), invite: room.invite.clone() }
    }

    /// [`Group::send_room`] with the id only: enough for listed rooms.
    pub fn set_room(&mut self, room: &str) -> WarpMessage {
        self.send_room(&LiveRoom { room: room.into(), ..Default::default() })
    }

    pub fn go(&self) -> WarpMessage {
        WarpMessage::Go { switch: self.switch.clone() }
    }

    pub fn abort(&mut self, reason: &str) -> WarpMessage {
        self.aborted.get_or_insert_with(|| reason.to_string());
        WarpMessage::Abort { switch: self.switch.clone(), reason: reason.into() }
    }

    /// The host's line while its own B is ready but others are not.
    pub fn status_line(&self) -> Option<String> {
        (self.local_ready && !self.waiting.is_empty() && self.aborted.is_none()).then(|| {
            i18n::format("wz-seamless-waiting-machines", &[("game", Arg::from(game_name(&self.to).as_str())), ("count", Arg::from(self.waiting.len() as f64))])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standby(root: &Path, o: &Outgoing, game: &str) -> Standby {
        Standby::open_in(root, &o.id, game, &o.from, None).unwrap()
    }

    #[test]
    fn a_plays_on_until_b_is_ready_then_hands_over() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut a = Outgoing::prepare(root, "opents-coop", "jedi-outcast", None).unwrap();
        assert_eq!(a.poll(), Progress::Preparing(None));
        assert!(a.status_line().is_some());

        let mut b = standby(root, &a, "jedi-outcast");
        assert!(matches!(a.poll(), Progress::Preparing(Some(Status { phase: Phase::Starting, .. }))));
        b.report(Phase::Loading, "", Some(0.5));
        assert!(matches!(a.poll(), Progress::Preparing(Some(Status { phase: Phase::Loading, .. }))));
        assert!(a.status_line().unwrap().contains("50 %"), "{:?}", a.status_line());
        assert_eq!(b.poll(), Order::Wait);
        b.ready();
        assert_eq!(a.poll(), Progress::Ready);
        assert_eq!(b.poll(), Order::Wait, "ready, but A has not said go");
        a.take_over();
        assert_eq!(b.poll(), Order::TakeOver);
        b.active();
        assert_eq!(a.poll(), Progress::Active);
        assert_eq!(a.status_line(), None);
        a.saving();
        b.poll();
        let line = b.status_line().expect("A saving shows in B");
        assert!(line.contains("opents-coop"), "{line}");
        a.done();
        b.poll();
        assert_eq!(b.status_line(), None);
    }

    #[test]
    fn failures_before_the_take_over_leave_a_playing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // B never shows up.
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        a.ack_timeout = Duration::ZERO;
        std::thread::sleep(Duration::from_millis(5));
        assert!(matches!(a.poll(), Progress::Failed(_)));
        assert_eq!(a.status_line(), None);

        // B fails while loading.
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        let mut b = standby(root, &a, "y");
        b.fail("save is broken");
        assert_eq!(a.poll(), Progress::Failed("y: save is broken".into()));

        // A gives up (the group aborted): B is told to exit.
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        let mut b = standby(root, &a, "y");
        b.ready();
        a.abort("a guest could not load y");
        assert_eq!(b.poll(), Order::Abort("a guest could not load y".into()));
        a.take_over();
        assert_eq!(b.poll(), Order::Abort("a guest could not load y".into()), "no go after an abort");

        // B too slow.
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        a.ready_timeout = Duration::ZERO;
        let mut b = standby(root, &a, "y");
        b.report(Phase::Connecting, "", None);
        assert!(matches!(a.poll(), Progress::Failed(_)));

        // B stopped rewriting its file.
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        let b = standby(root, &a, "y");
        let mut st = b.me.clone();
        st.updated_ms -= STALE_MS + 1;
        write_status(&a.dir.join(TO), &st);
        assert_eq!(a.poll(), Progress::Failed("y stopped responding".into()));
    }

    #[test]
    fn b_takes_over_when_a_dies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = Outgoing::prepare(root, "x", "y", None).unwrap();
        let mut b = standby(root, &a, "y");
        let mut st = a.me.clone();
        st.updated_ms -= STALE_MS + 1;
        write_status(&a.dir.join(FROM), &st);
        assert_eq!(b.poll(), Order::Wait, "not ready yet: keep loading");
        b.ready();
        assert_eq!(b.poll(), Order::TakeOver);
    }

    #[test]
    fn switching_back_waits_for_the_save() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // x → y, y took over, x saves...
        let mut a = Outgoing::prepare(root, "x", "y", None).unwrap();
        let mut b = standby(root, &a, "y");
        b.ready();
        a.poll();
        assert!(!save_pending_in(root, "x", None), "before go, x is not saving");
        a.take_over();
        b.poll();
        b.active();
        a.poll();
        assert!(save_pending_in(root, "x", None), "y took over: x is about to save");
        a.saving();
        // ...and a minute later y → x again: the new x waits.
        let a2 = Outgoing::prepare(root, "y", "x", None).unwrap();
        let x2 = standby(root, &a2, "x");
        assert!(x2.previous_save_pending());
        assert!(!save_pending_in(root, "y", None));
        a.done();
        assert!(!x2.previous_save_pending());
    }

    #[test]
    fn group_waits_for_every_machine() {
        let (mut g, prep) = Group::new("jedi-outcast", "r00m", ["p1".to_string(), "p2".to_string()]);
        let WarpMessage::Prepare { switch, to, room } = &prep else { panic!() };
        assert_eq!((to.as_str(), room.as_str()), ("jedi-outcast", "r00m"));
        let back = WarpMessage::decode(&prep.encode()).unwrap();
        assert_eq!(back, prep);
        assert_eq!(g.on_message("p1", &WarpMessage::Ready { switch: switch.clone(), seamless: true }), None);
        assert_eq!(g.on_message("p2", &WarpMessage::Ready { switch: "other".into(), seamless: true }), None, "another switch");
        assert_eq!(g.local_ready(), None);
        assert!(g.status_line().is_some());
        assert_eq!(g.on_message("p2", &WarpMessage::Ready { switch: switch.clone(), seamless: false }), Some(GroupEvent::AllReady));
        assert!(g.classic.contains("p2"));
        assert_eq!(g.go(), WarpMessage::Go { switch: switch.clone() });

        let (mut g, _) = Group::new("y", "r", ["p1".to_string()]);
        let s = g.switch.clone();
        assert_eq!(g.on_message("p1", &WarpMessage::Abort { switch: s.clone(), reason: "no".into() }), Some(GroupEvent::Aborted("no".into())));
        assert_eq!(g.local_ready(), None, "aborted stays aborted");

        let (mut g, _) = Group::new("y", "r", ["p1".to_string()]);
        g.local_ready();
        assert_eq!(g.peer_left("p1"), Some(GroupEvent::AllReady));
    }

    #[test]
    fn room_hosted_by_the_hosts_b_reaches_the_guests_b() {
        let dir = tempfile::tempdir().unwrap();
        let (host_root, guest_root) = (dir.path().join("host"), dir.path().join("guest"));
        // Host: prepare with no room yet; its own B is to host it.
        let (mut g, prep) = Group::new("jedi-outcast", "", ["guest".to_string()]);
        let WarpMessage::Prepare { switch, room, .. } = &prep else { panic!() };
        assert_eq!(room, "");
        let host_a = Outgoing::prepare(&host_root, "opents-coop", "jedi-outcast", Some(switch)).unwrap();
        let mut host_b = Standby::open_in(&host_root, switch, "jedi-outcast", "opents-coop", Some(HandoffRoom { id: String::new(), host: true, ..Default::default() })).unwrap();
        assert!(host_b.hosts_room());
        assert_eq!(host_b.room(), None);
        assert!(host_b.set_room("bad\nid", "").is_err());
        assert_eq!(host_a.room(), None);
        host_b.set_room("r00m", "ABCD").unwrap();
        let live = host_a.room().unwrap();
        assert_eq!((live.room.as_str(), live.code.as_str()), ("r00m", "ABCD"));
        // The format other games already read and write.
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(host_root.join(switch).join(ROOM)).unwrap()).unwrap();
        assert_eq!(raw, serde_json::json!({"room": "r00m", "code": "ABCD"}));
        let msg = g.set_room(&live.room);
        assert_eq!(g.room, "r00m");
        let msg = WarpMessage::decode(&msg.encode()).unwrap();
        assert_eq!(msg, WarpMessage::Room { switch: switch.clone(), room: "r00m".into(), code: String::new(), invite: String::new() });
        // Older senders' Room messages (no code, no invite) still decode.
        let old = serde_json::to_vec(&serde_json::json!({"type": "room", "switch": switch, "room": "r00m"})).unwrap();
        assert_eq!(WarpMessage::decode(&old), Some(msg.clone()));
        // Guest: began on Prepare with an empty room, B waits for it.
        let mut guest_a = Outgoing::prepare(&guest_root, "opents-coop", "jedi-outcast", Some(switch)).unwrap();
        let guest_b = Standby::open_in(&guest_root, switch, "jedi-outcast", "opents-coop", Some(HandoffRoom { id: String::new(), host: false, ..Default::default() })).unwrap();
        assert!(!guest_b.hosts_room());
        assert_eq!(guest_b.room(), None);
        let WarpMessage::Room { room, .. } = msg else { panic!() };
        guest_a.set_room(&room, "").unwrap();
        assert_eq!(guest_b.room().map(|r| r.room), Some("r00m".to_string()));
        // A room named in the hand-off wins; offline there is none.
        let named = Standby::open_in(&guest_root, switch, "jedi-outcast", "x", Some(HandoffRoom { id: "given".into(), host: false, ..Default::default() })).unwrap();
        assert_eq!(named.room().map(|r| r.room), Some("given".to_string()));
        let offline = Standby::open_in(&guest_root, switch, "jedi-outcast", "x", None).unwrap();
        assert_eq!(offline.room(), None);
    }

    #[test]
    fn unlisted_room_travels_with_code_and_invite() {
        let dir = tempfile::tempdir().unwrap();
        let (host_root, guest_root) = (dir.path().join("host"), dir.path().join("guest"));
        let (mut g, prep) = Group::new("jedi-outcast", "", ["guest".to_string()]);
        let WarpMessage::Prepare { switch, .. } = &prep else { panic!() };
        let host_a = Outgoing::prepare(&host_root, "opents-coop", "jedi-outcast", Some(switch)).unwrap();
        let mut host_b = Standby::open_in(&host_root, switch, "jedi-outcast", "opents-coop", Some(HandoffRoom { id: String::new(), host: true, ..Default::default() })).unwrap();
        let hosted = LiveRoom { room: "r00m".into(), code: "ABCD".into(), invite: "warpzone://join/r00m#5ec7e7".into() };
        host_b.set_live_room(&hosted).unwrap();
        // JK2's room.json format.
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(host_root.join(switch).join(ROOM)).unwrap()).unwrap();
        assert_eq!(raw, serde_json::json!({"room": "r00m", "code": "ABCD", "invite": "warpzone://join/r00m#5ec7e7"}));
        let msg = WarpMessage::decode(&g.send_room(&host_a.room().unwrap()).encode()).unwrap();
        assert_eq!(msg.live_room(), Some(hosted.clone()));
        let mut guest_a = Outgoing::prepare(&guest_root, "opents-coop", "jedi-outcast", Some(switch)).unwrap();
        let guest_b = Standby::open_in(&guest_root, switch, "jedi-outcast", "opents-coop", Some(HandoffRoom { id: String::new(), host: false, ..Default::default() })).unwrap();
        guest_a.set_live_room(&msg.live_room().unwrap()).unwrap();
        let got = guest_b.room().unwrap();
        assert_eq!(got, hosted);
        assert_eq!(got.secret(), Some("5ec7e7"));
        // A room named in the hand-off picks up code and invite from room.json.
        let named = Standby::open_in(&guest_root, switch, "jedi-outcast", "x", Some(HandoffRoom { id: "r00m".into(), host: false, ..Default::default() })).unwrap();
        assert_eq!(named.room(), Some(hosted));
        assert!(host_b.set_live_room(&LiveRoom { room: "r".into(), code: "A\nB".into(), invite: String::new() }).is_err());
        let prep = WarpMessage::Prepare { switch: switch.clone(), to: "jedi-outcast".into(), room: "warpzone://join/r00m#5ec7e7".into() };
        assert_eq!(prep.live_room(), Some(LiveRoom { room: "r00m".into(), code: String::new(), invite: "warpzone://join/r00m#5ec7e7".into() }));
    }

    #[test]
    fn ids_and_opt_in() {
        assert!(valid_id(&new_id()));
        assert_ne!(new_id(), new_id(), "two switches in the same millisecond");
        for bad in ["", "../x", "a/b", "a b", &"x".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        assert!(Outgoing::prepare(dir.path(), "x", "y", Some("../evil")).is_err());
        assert!(Standby::open_in(dir.path(), "nope", "y", "x", None).is_none(), "no exchange dir: not a standby start");
    }

    #[test]
    fn status_lines_read_well() {
        let c = i18n::Catalogs::for_languages(&["de"]);
        assert_eq!(c.format("wz-seamless-loading", &[("game", Arg::from("Jedi Knight II"))]), "Jedi Knight II lädt den Spielstand …");
        let now = now_ms();
        let st = Status { since_ms: now - 7_400, ..Status::new("y", Phase::Connecting) };
        let line = status_text("Y", &st, now);
        assert!(line.starts_with('Y') && line.ends_with(" · 7 s") || line.ends_with(" · 7 с") || line.ends_with(" · 7 秒"), "{line}");
    }
}
