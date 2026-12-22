//! Seats, controllers and resilient multiplayer (design §5).
//!
//! A **seat** is one participant slot of the game: a character, a team, a
//! force. A **player** is a person at a machine (one controller, one account).
//! A seat's [`Control`] is either a list of players (several = **archon
//! mode**, their inputs merged by the seat's [`MergePolicy`]), the AI at some
//! level, or idle. Seats and players come and go at any time.
//!
//! Every change is a [`SeatCommand`] applied with [`Seats::apply`]. Commands
//! are plain data: a local-only game applies them directly; a networked game
//! sends them through its input channel (lockstep/rollback) or from the host
//! and applies them at the same frame everywhere. The state a simulation may
//! see, [`SeatState`], is deterministic (ordered collections only, no clock,
//! no machine-local device names) and serialisable, so it can be snapshotted
//! for rollback and sent to late joiners with the rest of the game state.
//!
//! Which local device belongs to which player is machine-local and lives in
//! [`LocalDevices`], outside the shared state.
//!
//! ```
//! use warpzone_kit::seats::*;
//! let mut seats = Seats::new(SeatsConfig::default());
//! let mut local = LocalDevices::new(0);
//! // Two seats (characters) exist from the start; nobody plays them yet.
//! seats.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
//! seats.apply(SeatCommand::AddSeat { control: Control::Ai { level: 2 } }).unwrap();
//! // A controller is plugged in: it joins and takes the first idle seat.
//! let pad = DeviceId::pad("030000005e0400008e02000014010000", 0);
//! let DeviceAction::Join { slot } = local.connected(&pad, &seats) else { unreachable!() };
//! seats.apply(SeatCommand::Join { machine: 0, slot, account: Some("primary".into()), name: "Ada".into(), seat: JoinSeat::Auto }).unwrap();
//! let me = seats.player_at(0, slot).unwrap().id;
//! assert_eq!(seats.seat_of(me), Some(0));
//! // It is unplugged: the game pauses with a reason the pause screen shows.
//! let cmd = local.disconnected(&pad, &seats).unwrap();
//! seats.apply(cmd).unwrap();
//! assert!(seats.paused());
//! ```

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A seat, stable for the session (never reused after removal).
pub type SeatId = u32;
/// A player, stable for the session (never reused after leaving).
pub type PlayerId = u32;
/// The machine a player sits at: 0 is the host (and every local-only game),
/// other machines are numbered by the host when they join the room. Not the
/// core client's `PeerId`, which differs per machine.
pub type MachineId = u16;

/// A local input device. Machine-local: never part of [`SeatState`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId(pub String);

impl DeviceId {
    /// Keyboard and mouse together.
    pub fn keyboard() -> DeviceId {
        DeviceId("keyboard".into())
    }
    /// The touch screen (Android).
    pub fn touch() -> DeviceId {
        DeviceId("touch".into())
    }
    /// A controller: its SDL GUID (or any stable model id) and an instance
    /// number that tells two identical controllers apart. The GUID is kept in
    /// the canonical form the launcher hands over
    /// ([`warpzone_core::controllers::canonical_guid`]: no name CRC), so a
    /// game's id of a controller equals the launcher's (2026-12-05).
    pub fn pad(guid: &str, instance: u32) -> DeviceId {
        DeviceId(format!("pad:{}#{instance}", warpzone_core::controllers::canonical_guid(guid)))
    }

    /// The same id with its GUID canonical (a hand-off from a launcher or
    /// game before 0.3.67 may carry SDL's name CRC).
    pub fn canonical(&self) -> DeviceId {
        match self.0.strip_prefix("pad:").and_then(|r| r.split_once('#')) {
            Some((guid, n)) => DeviceId(format!("pad:{}#{n}", warpzone_core::controllers::canonical_guid(guid))),
            None => self.clone(),
        }
    }
    pub fn is_keyboard(&self) -> bool {
        self.0 == "keyboard"
    }
    pub fn is_touch(&self) -> bool {
        self.0 == "touch"
    }
    pub fn is_pad(&self) -> bool {
        self.0.starts_with("pad:")
    }
    /// The model part (`pad:<guid>` without the instance), to recognise "the
    /// same kind of controller" coming back with a new instance number.
    pub fn model(&self) -> &str {
        self.0.split_once('#').map(|(m, _)| m).unwrap_or(&self.0)
    }
    /// The SDL GUID of a controller device.
    pub fn guid(&self) -> Option<&str> {
        self.model().strip_prefix("pad:")
    }
}

impl std::fmt::Display for DeviceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A person playing: one controller (or keyboard), one account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: PlayerId,
    pub machine: MachineId,
    /// The local player index on that machine (0, 1, ...), from [`LocalDevices`].
    pub slot: u8,
    /// Account id: the server account id when known (as text), else the
    /// local account id of that machine; `None` = guest.
    pub account: Option<String>,
    /// Name shown on tiles.
    pub name: String,
    /// `false` while the device is unplugged or the machine dropped.
    pub connected: bool,
}

/// Who controls a seat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// One player, or several (archon mode), in the order they joined it.
    Players(Vec<PlayerId>),
    /// The AI at a game-defined level (see [`crate::bots::Ladder`]).
    Ai { level: u16 },
    /// Nobody: the seat stands still (or does whatever "idle" means in the game).
    Idle,
}

impl Control {
    pub fn players(&self) -> &[PlayerId] {
        match self {
            Control::Players(p) => p,
            _ => &[],
        }
    }
    pub fn is_human(&self) -> bool {
        matches!(self, Control::Players(p) if !p.is_empty())
    }
}

/// How the inputs of several players on one seat combine (archon mode).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergePolicy {
    /// Everything anyone presses counts ([`ArchonInput::combine`]).
    #[default]
    AnyPress,
    /// Whoever pressed something most recently drives the seat alone until
    /// they let go and somebody else acts.
    LastWriter,
    /// Split duties: player `i` of `n` contributes only [`ArchonInput::duty`]
    /// `i` (e.g. one moves, one aims; one builds, one fights).
    Split,
}

/// One seat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub id: SeatId,
    pub control: Control,
    pub merge: MergePolicy,
    /// [`MergePolicy::LastWriter`]: the player currently driving.
    pub last_writer: Option<PlayerId>,
    /// Players who controlled this seat when they were lost, then handed to
    /// AI/idle by [`LostPolicy`]: they get it back when they return.
    pub reserved: Vec<PlayerId>,
    /// What the seat does when its last player lets go of it ("Wenn niemand
    /// steuert", warp menu §4): stand still or the AI takes over. Seats added
    /// as AI default to [`WhenIdle::Ai`], all others to [`WhenIdle::StandStill`].
    #[serde(default)]
    pub when_idle: WhenIdle,
    /// The AI strength of this seat: the shared one of all AI
    /// ([`SeatsConfig::ai_level`], "KI · wie alle") or its own.
    #[serde(default)]
    pub ai: AiStrength,
}

/// What a seat does without players (docs/warp-menu.md §4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenIdle {
    /// [`Control::Idle`]: the figure stays in the game and does nothing.
    #[default]
    StandStill,
    /// [`Control::Ai`] at the seat's [`AiStrength`].
    Ai,
}

/// A seat's AI strength (docs/warp-menu.md §4, "KI-Gegner gemeinsam einstellen").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiStrength {
    /// Follows [`SeatsConfig::ai_level`] ("like all AI").
    Shared,
    /// Its own level, kept when the shared one changes.
    Own(u16),
    /// Older states: whatever level its [`Control::Ai`] holds.
    #[default]
    Unset,
}

/// What was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disconnect {
    /// A player's controller was unplugged (or its battery died).
    Device(PlayerId),
    /// A whole machine dropped out of the room.
    Peer(MachineId),
}

/// Why the game is paused. Several reasons can hold at once; the game runs
/// when there are none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    Disconnected(Disconnect),
    /// START/ESC: the player opened the pause screen (= the warp menu layout).
    Menu(PlayerId),
    /// A machine joins the running game and receives the state.
    Joining(MachineId),
    /// A controller was plugged in or pulled out at this machine; its warp
    /// menu is open on the Players tab ([`SeatCommand::DevicesChanged`]).
    Devices(MachineId),
}

/// What happens to the seats of lost players when the others resume without them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LostPolicy {
    /// They keep the seat; it stands still until they return.
    #[default]
    Wait,
    /// The seat goes idle; they get it back when they return.
    Idle,
    /// The AI plays the seat; they get it back when they return.
    Ai { level: u16 },
}

/// Where a joining player goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinSeat {
    /// The first idle seat, else the first AI seat (taking over from the AI)
    /// when [`SeatsConfig::join_takes_ai`], else a new seat while below
    /// [`SeatsConfig::max_seats`], else spectate.
    #[default]
    Auto,
    /// Watch until they pick a seat.
    Spectate,
    /// This seat (taking it over alone).
    Seat(SeatId),
    /// A new seat.
    NewSeat,
}

/// Rules of the seat model; part of [`SeatState`] because they decide what
/// commands do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeatsConfig {
    /// Most seats at once (0 = no limit).
    pub max_seats: u32,
    /// Most players at once, spectators included (0 = no limit).
    pub max_players: u32,
    /// Pause when a player who controls a seat is lost.
    pub pause_on_lost: bool,
    pub lost_policy: LostPolicy,
    /// [`JoinSeat::Auto`] takes over AI seats when no idle seat is free.
    pub join_takes_ai: bool,
    /// [`JoinSeat::Auto`] adds a seat when none is free.
    pub join_adds_seats: bool,
    /// Merge policy of new seats.
    pub default_merge: MergePolicy,
    /// The strength of every AI seat set to [`AiStrength::Shared`]
    /// (warp menu: Game mode › AI opponents › "Strength of all AI").
    pub ai_level: u16,
}

impl Default for SeatsConfig {
    fn default() -> Self {
        SeatsConfig {
            max_seats: 0,
            max_players: 0,
            pause_on_lost: true,
            lost_policy: LostPolicy::Wait,
            join_takes_ai: true,
            join_adds_seats: false,
            default_merge: MergePolicy::AnyPress,
            ai_level: 0,
        }
    }
}

/// Every change to the seat model. Plain data, serialisable: route it
/// through the game's network layer and apply it everywhere at the same frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatCommand {
    /// New seat with the next [`SeatId`].
    AddSeat {
        control: Control,
    },
    /// Remove a seat; its players become spectators.
    RemoveSeat {
        seat: SeatId,
    },
    /// A player joins (late join included) with the next [`PlayerId`].
    Join {
        machine: MachineId,
        slot: u8,
        account: Option<String>,
        name: String,
        seat: JoinSeat,
    },
    /// A player leaves for good; their seats keep going per [`LostPolicy`]
    /// (`Wait` counts as `Idle` here).
    Leave {
        player: PlayerId,
    },
    /// The player controls this seat alone (other players on it become
    /// spectators) and lets go of every other seat.
    Take {
        player: PlayerId,
        seat: SeatId,
    },
    /// The player takes this seat over alone and **keeps** the seats they
    /// already control (one player on several figures, warp menu §4). Other
    /// players on it let go of it; the seat keeps its state (a taken-over AI
    /// figure plays on with its units, money, wins).
    TakeAlso {
        player: PlayerId,
        seat: SeatId,
    },
    /// The player lets go of one seat ("<colour> abgeben"); left without
    /// players, it does what its [`WhenIdle`] says.
    LetGo {
        player: PlayerId,
        seat: SeatId,
    },
    /// What the seat does without players.
    SetWhenIdle {
        seat: SeatId,
        when: WhenIdle,
    },
    /// A new AI seat at the shared strength ("＋ KI", "Anzahl KI-Gegner").
    AddSharedAi,
    /// The AI of this seat follows the shared strength again ("KI · wie alle").
    SetAiShared {
        seat: SeatId,
    },
    /// The shared strength of all AI: every [`AiStrength::Shared`] seat
    /// controlled by the AI changes with it; seats with their own keep theirs.
    SetAiAll {
        level: u16,
    },
    /// The player joins the seat's controllers (archon mode).
    Share {
        player: PlayerId,
        seat: SeatId,
    },
    /// The player stops controlling any seat and watches.
    Release {
        player: PlayerId,
    },
    /// Exchange the controls of two seats ("take that archer, give them mine").
    Swap {
        a: SeatId,
        b: SeatId,
    },
    /// The AI takes the seat at its own `level` (its players become spectators).
    SetAi {
        seat: SeatId,
        level: u16,
    },
    /// Nobody controls the seat (its players become spectators).
    SetIdle {
        seat: SeatId,
    },
    SetMerge {
        seat: SeatId,
        merge: MergePolicy,
    },
    /// The player picked another account (the picker on their tile).
    SetAccount {
        player: PlayerId,
        account: Option<String>,
        name: String,
    },
    Lost(Disconnect),
    Back(Disconnect),
    /// START/ESC.
    Pause {
        by: PlayerId,
    },
    /// Resume: clears every reason; lost players' seats follow [`LostPolicy`].
    Resume,
    /// A controller was plugged in or pulled out at `machine`: pause, and that
    /// machine opens its warp menu on the Players tab (warp menu, rule 6).
    DevicesChanged {
        machine: MachineId,
    },
    /// The player chose "Resume" in their warp menu. The game runs on only
    /// when every open menu is closed: this clears the player's
    /// [`PauseReason::Menu`] and their machine's [`PauseReason::Devices`];
    /// when no menu reason is left, it resumes like [`SeatCommand::Resume`]
    /// (lost players' seats follow [`LostPolicy`]; a joining machine still
    /// holds the game).
    CloseMenu {
        player: PlayerId,
    },
    /// A machine starts receiving the running game (pauses), and is done.
    JoinStarted {
        machine: MachineId,
    },
    JoinDone {
        machine: MachineId,
    },
}

/// What a command changed, for the game's UI, sounds and AI handover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatEvent {
    SeatAdded(SeatId),
    SeatRemoved(SeatId),
    /// Hand the seat's character to the AI / take it back from it here.
    ControlChanged {
        seat: SeatId,
        before: Control,
        after: Control,
    },
    PlayerJoined(PlayerId),
    PlayerLeft(PlayerId),
    PlayerLost(PlayerId),
    PlayerBack(PlayerId),
    AccountChanged(PlayerId),
    MergeChanged(SeatId),
    /// A new reason to pause (the game may already have been paused).
    Paused(PauseReason),
    /// No reason left: the game runs again.
    Resumed,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatError {
    #[error("no seat {0}")]
    NoSuchSeat(SeatId),
    #[error("no player {0}")]
    NoSuchPlayer(PlayerId),
    #[error("no more seats")]
    SeatsFull,
    #[error("no more players")]
    PlayersFull,
    #[error("machine {0} slot {1} already has a player")]
    SlotTaken(MachineId, u8),
}

/// The deterministic part of the model: what a simulation may see, what a
/// rollback snapshot holds and what a late joiner receives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatState {
    pub config: SeatsConfig,
    pub seats: Vec<Seat>,
    pub players: BTreeMap<PlayerId, Player>,
    pub pause: BTreeSet<PauseReason>,
    pub next_seat: SeatId,
    pub next_player: PlayerId,
}

impl SeatState {
    /// FNV-1a over the canonical JSON: compare across machines to detect a desync.
    pub fn checksum(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3))
    }

    /// The same state with every name and account taken out: what a replay's
    /// chunks may hold ([`crate::replay`]). Who played goes in its header only.
    pub fn anonymised(&self) -> SeatState {
        let mut s = self.clone();
        for p in s.players.values_mut() {
            p.name = String::new();
            p.account = None;
        }
        s
    }
}

impl SeatCommand {
    /// The same command with its name and account taken out, see
    /// [`SeatState::anonymised`].
    pub fn anonymised(&self) -> SeatCommand {
        let mut c = self.clone();
        if let SeatCommand::Join { account, name, .. } | SeatCommand::SetAccount { account, name, .. } = &mut c {
            *account = None;
            *name = String::new();
        }
        c
    }
}

/// The seat model: [`SeatState`] plus the queue of [`SeatEvent`]s for the game.
#[derive(Clone, Debug)]
pub struct Seats {
    state: SeatState,
    events: Vec<SeatEvent>,
}

impl Seats {
    pub fn new(config: SeatsConfig) -> Seats {
        Seats {
            state: SeatState { config, seats: Vec::new(), players: BTreeMap::new(), pause: BTreeSet::new(), next_seat: 0, next_player: 0 },
            events: Vec::new(),
        }
    }

    /// Rebuild from a snapshot (rollback, or the state a late joiner received).
    pub fn from_state(state: SeatState) -> Seats {
        Seats { state, events: Vec::new() }
    }

    pub fn state(&self) -> &SeatState {
        &self.state
    }

    /// A copy of the deterministic state.
    pub fn snapshot(&self) -> SeatState {
        self.state.clone()
    }

    /// Go back to a snapshot. Pending events are dropped: they belonged to
    /// the timeline being rolled back.
    pub fn restore(&mut self, state: SeatState) {
        self.state = state;
        self.events.clear();
    }

    pub fn config(&self) -> &SeatsConfig {
        &self.state.config
    }

    pub fn seats(&self) -> &[Seat] {
        &self.state.seats
    }

    pub fn seat(&self, id: SeatId) -> Option<&Seat> {
        self.state.seats.iter().find(|s| s.id == id)
    }

    pub fn players(&self) -> impl Iterator<Item = &Player> {
        self.state.players.values()
    }

    pub fn player(&self, id: PlayerId) -> Option<&Player> {
        self.state.players.get(&id)
    }

    /// The player at `slot` of `machine`.
    pub fn player_at(&self, machine: MachineId, slot: u8) -> Option<&Player> {
        self.state.players.values().find(|p| p.machine == machine && p.slot == slot)
    }

    /// The first seat the player controls.
    /// Every seat the player controls (alone or shared), in seat order.
    pub fn seats_of(&self, player: PlayerId) -> Vec<SeatId> {
        self.state.seats.iter().filter(|s| s.control.players().contains(&player)).map(|s| s.id).collect()
    }

    /// The first seat the player controls; [`Seats::seats_of`] for all of them.
    pub fn seat_of(&self, player: PlayerId) -> Option<SeatId> {
        self.state.seats.iter().find(|s| s.control.players().contains(&player)).map(|s| s.id)
    }

    /// Players that control no seat (spectators, or new joiners choosing).
    pub fn spectators(&self) -> Vec<PlayerId> {
        self.state.players.keys().copied().filter(|p| self.seat_of(*p).is_none()).collect()
    }

    pub fn paused(&self) -> bool {
        !self.state.pause.is_empty()
    }

    pub fn pause_reasons(&self) -> &BTreeSet<PauseReason> {
        &self.state.pause
    }

    /// Players currently lost (device unplugged or machine dropped).
    pub fn lost_players(&self) -> Vec<PlayerId> {
        self.state.players.values().filter(|p| !p.connected).map(|p| p.id).collect()
    }

    /// Take the events produced since the last call.
    pub fn drain_events(&mut self) -> Vec<SeatEvent> {
        std::mem::take(&mut self.events)
    }

    /// The [`PlayerId`] the next `Join` will get (a joining machine learns
    /// its id from [`SeatEvent::PlayerJoined`] or from this before sending).
    pub fn next_player_id(&self) -> PlayerId {
        self.state.next_player
    }

    pub fn next_seat_id(&self) -> SeatId {
        self.state.next_seat
    }

    /// Apply one command. On error nothing changed.
    pub fn apply(&mut self, cmd: SeatCommand) -> Result<(), SeatError> {
        match cmd {
            SeatCommand::AddSeat { control } => {
                self.add_seat(control)?;
            }
            SeatCommand::RemoveSeat { seat } => {
                let i = self.seat_index(seat)?;
                self.state.seats.remove(i);
                self.events.push(SeatEvent::SeatRemoved(seat));
            }
            SeatCommand::Join { machine, slot, account, name, seat } => self.join(machine, slot, account, name, seat)?,
            SeatCommand::Leave { player } => {
                self.player_ref(player)?;
                let policy = match self.state.config.lost_policy {
                    LostPolicy::Wait => LostPolicy::Idle,
                    p => p,
                };
                self.unseat(player, policy, false);
                for s in &mut self.state.seats {
                    s.reserved.retain(|p| *p != player);
                }
                self.state.players.remove(&player);
                self.events.push(SeatEvent::PlayerLeft(player));
                let before = self.state.pause.len();
                self.state.pause.retain(|r| !matches!(r, PauseReason::Menu(p) | PauseReason::Disconnected(Disconnect::Device(p)) if *p == player));
                let machine_gone = |s: &Self, m: MachineId| !s.state.players.values().any(|p| p.machine == m && !p.connected);
                let peers: Vec<MachineId> =
                    self.state.pause.iter().filter_map(|r| if let PauseReason::Disconnected(Disconnect::Peer(m)) = r { Some(*m) } else { None }).collect();
                for m in peers {
                    if machine_gone(self, m) {
                        self.state.pause.remove(&PauseReason::Disconnected(Disconnect::Peer(m)));
                    }
                }
                if before > 0 && self.state.pause.is_empty() {
                    self.events.push(SeatEvent::Resumed);
                }
            }
            SeatCommand::Take { player, seat } => {
                self.player_ref(player)?;
                let i = self.seat_index(seat)?;
                self.remove_from_seats(player, Some(seat));
                self.set_control(i, Control::Players(vec![player]));
            }
            SeatCommand::Share { player, seat } => {
                self.player_ref(player)?;
                let i = self.seat_index(seat)?;
                self.remove_from_seats(player, Some(seat));
                let mut list = self.state.seats[i].control.players().to_vec();
                if !list.contains(&player) {
                    list.push(player);
                }
                self.set_control(i, Control::Players(list));
            }
            SeatCommand::Release { player } => {
                self.player_ref(player)?;
                self.remove_from_seats(player, None);
            }
            SeatCommand::TakeAlso { player, seat } => {
                self.player_ref(player)?;
                let i = self.seat_index(seat)?;
                self.state.seats[i].reserved.clear();
                self.set_control(i, Control::Players(vec![player]));
            }
            SeatCommand::LetGo { player, seat } => {
                self.player_ref(player)?;
                let i = self.seat_index(seat)?;
                if self.state.seats[i].control.players().contains(&player) {
                    let rest: Vec<PlayerId> = self.state.seats[i].control.players().iter().copied().filter(|p| *p != player).collect();
                    let after = if rest.is_empty() { self.idle_control(i) } else { Control::Players(rest) };
                    self.set_control(i, after);
                }
            }
            SeatCommand::SetWhenIdle { seat, when } => {
                let i = self.seat_index(seat)?;
                self.state.seats[i].when_idle = when;
            }
            SeatCommand::AddSharedAi => {
                let level = self.state.config.ai_level;
                let id = self.add_seat(Control::Ai { level })?;
                let i = self.seat_index(id)?;
                self.state.seats[i].ai = AiStrength::Shared;
            }
            SeatCommand::SetAiShared { seat } => {
                let i = self.seat_index(seat)?;
                self.state.seats[i].ai = AiStrength::Shared;
                if let Control::Ai { .. } = self.state.seats[i].control {
                    let level = self.state.config.ai_level;
                    self.set_control(i, Control::Ai { level });
                }
            }
            SeatCommand::SetAiAll { level } => {
                self.state.config.ai_level = level;
                for i in 0..self.state.seats.len() {
                    if self.state.seats[i].ai == AiStrength::Shared && matches!(self.state.seats[i].control, Control::Ai { .. }) {
                        self.set_control(i, Control::Ai { level });
                    }
                }
            }
            SeatCommand::Swap { a, b } => {
                let (i, j) = (self.seat_index(a)?, self.seat_index(b)?);
                if i != j {
                    let (ca, cb) = (self.state.seats[i].control.clone(), self.state.seats[j].control.clone());
                    self.set_control(i, cb);
                    self.set_control(j, ca);
                }
            }
            SeatCommand::SetAi { seat, level } => {
                let i = self.seat_index(seat)?;
                self.state.seats[i].reserved.clear();
                self.state.seats[i].ai = AiStrength::Own(level);
                self.set_control(i, Control::Ai { level });
            }
            SeatCommand::SetIdle { seat } => {
                let i = self.seat_index(seat)?;
                self.state.seats[i].reserved.clear();
                self.set_control(i, Control::Idle);
            }
            SeatCommand::SetMerge { seat, merge } => {
                let i = self.seat_index(seat)?;
                if self.state.seats[i].merge != merge {
                    self.state.seats[i].merge = merge;
                    self.state.seats[i].last_writer = None;
                    self.events.push(SeatEvent::MergeChanged(seat));
                }
            }
            SeatCommand::SetAccount { player, account, name } => {
                let p = self.state.players.get_mut(&player).ok_or(SeatError::NoSuchPlayer(player))?;
                p.account = account;
                p.name = name;
                self.events.push(SeatEvent::AccountChanged(player));
            }
            SeatCommand::Lost(what) => self.lost(what)?,
            SeatCommand::Back(what) => self.back(what)?,
            SeatCommand::Pause { by } => {
                self.player_ref(by)?;
                self.add_reason(PauseReason::Menu(by));
            }
            SeatCommand::Resume => self.resume(),
            SeatCommand::DevicesChanged { machine } => self.add_reason(PauseReason::Devices(machine)),
            SeatCommand::CloseMenu { player } => {
                let machine = self.player_ref(player)?.machine;
                let had = !self.state.pause.is_empty();
                self.state.pause.remove(&PauseReason::Menu(player));
                self.state.pause.remove(&PauseReason::Devices(machine));
                if !self.state.pause.iter().any(|r| matches!(r, PauseReason::Menu(_) | PauseReason::Devices(_))) {
                    let policy = self.state.config.lost_policy;
                    if policy != LostPolicy::Wait {
                        for p in self.lost_players() {
                            self.unseat(p, policy, true);
                        }
                    }
                    self.state.pause.retain(|r| matches!(r, PauseReason::Joining(_)));
                }
                if had && self.state.pause.is_empty() {
                    self.events.push(SeatEvent::Resumed);
                }
            }
            SeatCommand::JoinStarted { machine } => self.add_reason(PauseReason::Joining(machine)),
            SeatCommand::JoinDone { machine } => {
                if self.state.pause.remove(&PauseReason::Joining(machine)) && self.state.pause.is_empty() {
                    self.events.push(SeatEvent::Resumed);
                }
            }
        }
        Ok(())
    }

    /// Merge the inputs of a seat's players by its [`MergePolicy`]. `input_of`
    /// gives a player's input this frame (`None` = nothing, e.g. lost). Lost
    /// players count as no input. Updates the last writer, so call it once per
    /// seat per simulated frame.
    pub fn merge_input<I: ArchonInput>(&mut self, seat: SeatId, mut input_of: impl FnMut(PlayerId) -> Option<I>) -> I {
        let Ok(i) = self.seat_index(seat) else { return I::default() };
        let players: Vec<PlayerId> =
            self.state.seats[i].control.players().iter().copied().filter(|p| self.state.players.get(p).is_some_and(|p| p.connected)).collect();
        let inputs: Vec<(PlayerId, I)> = players.iter().filter_map(|p| input_of(*p).map(|x| (*p, x))).collect();
        let seat = &mut self.state.seats[i];
        match seat.merge {
            MergePolicy::AnyPress => {
                let mut out = I::default();
                for (_, x) in &inputs {
                    out.combine(x);
                }
                out
            }
            MergePolicy::Split => {
                let mut out = I::default();
                let n = players.len();
                for (p, x) in &inputs {
                    let duty = players.iter().position(|q| q == p).unwrap_or(0);
                    out.combine(&x.duty(duty, n));
                }
                out
            }
            MergePolicy::LastWriter => {
                if let Some(w) = seat.last_writer
                    && let Some((_, x)) = inputs.iter().find(|(p, x)| *p == w && x.is_active())
                {
                    return x.clone();
                }
                match inputs.iter().find(|(_, x)| x.is_active()) {
                    Some((p, x)) => {
                        seat.last_writer = Some(*p);
                        x.clone()
                    }
                    None => I::default(),
                }
            }
        }
    }

    /// The machine-independent control of every seat as the brief's
    /// [`Controller`] list, resolving this machine's devices with `local`.
    pub fn controllers(&self, seat: SeatId, local: &LocalDevices) -> Vec<Controller> {
        let Some(s) = self.seat(seat) else { return Vec::new() };
        match &s.control {
            Control::Ai { level } => vec![Controller::Ai { level: *level }],
            Control::Idle => vec![Controller::Idle],
            Control::Players(list) if list.is_empty() => vec![Controller::Idle],
            Control::Players(list) => list
                .iter()
                .filter_map(|p| self.player(*p))
                .map(|p| {
                    if p.machine == local.machine
                        && let Some(d) = local.device_of_slot(p.slot)
                    {
                        Controller::Local { device: d.clone(), account: p.account.clone() }
                    } else {
                        Controller::Remote { peer: p.machine, account: p.account.clone() }
                    }
                })
                .collect(),
        }
    }

    // ------------------------------------------------------------ internals

    fn seat_index(&self, seat: SeatId) -> Result<usize, SeatError> {
        self.state.seats.iter().position(|s| s.id == seat).ok_or(SeatError::NoSuchSeat(seat))
    }

    fn player_ref(&self, player: PlayerId) -> Result<&Player, SeatError> {
        self.state.players.get(&player).ok_or(SeatError::NoSuchPlayer(player))
    }

    fn add_seat(&mut self, control: Control) -> Result<SeatId, SeatError> {
        if self.state.config.max_seats > 0 && self.state.seats.len() as u32 >= self.state.config.max_seats {
            return Err(SeatError::SeatsFull);
        }
        let id = self.state.next_seat;
        self.state.next_seat += 1;
        let (when_idle, ai) = match control {
            Control::Ai { level } => (WhenIdle::Ai, AiStrength::Own(level)),
            _ => (WhenIdle::StandStill, AiStrength::Shared),
        };
        self.state.seats.push(Seat { id, control, merge: self.state.config.default_merge, last_writer: None, reserved: Vec::new(), when_idle, ai });
        self.events.push(SeatEvent::SeatAdded(id));
        Ok(id)
    }

    fn set_control(&mut self, i: usize, after: Control) {
        let seat = &mut self.state.seats[i];
        if seat.control == after {
            return;
        }
        let before = std::mem::replace(&mut seat.control, after.clone());
        if seat.last_writer.is_some_and(|w| !after.players().contains(&w)) {
            seat.last_writer = None;
        }
        self.events.push(SeatEvent::ControlChanged { seat: seat.id, before, after });
    }

    /// Remove the player from every seat except `keep`; seats left without
    /// players go idle.
    fn remove_from_seats(&mut self, player: PlayerId, keep: Option<SeatId>) {
        for i in 0..self.state.seats.len() {
            let s = &self.state.seats[i];
            if Some(s.id) == keep || !s.control.players().contains(&player) {
                continue;
            }
            let rest: Vec<PlayerId> = s.control.players().iter().copied().filter(|p| *p != player).collect();
            let after = if rest.is_empty() { self.idle_control(i) } else { Control::Players(rest) };
            self.set_control(i, after);
        }
    }

    /// What seat `i` becomes without players: its [`WhenIdle`].
    fn idle_control(&self, i: usize) -> Control {
        let s = &self.state.seats[i];
        match s.when_idle {
            WhenIdle::StandStill => Control::Idle,
            WhenIdle::Ai => Control::Ai { level: self.ai_level_of(s) },
        }
    }

    /// The AI level a seat plays at when the AI controls it.
    pub fn ai_level_of(&self, seat: &Seat) -> u16 {
        match (seat.ai, &seat.control) {
            (AiStrength::Own(l), _) => l,
            (AiStrength::Shared, _) => self.state.config.ai_level,
            (AiStrength::Unset, Control::Ai { level }) => *level,
            (AiStrength::Unset, _) => self.state.config.ai_level,
        }
    }

    /// The commands that bring the number of AI seats to `n` ("Anzahl
    /// KI-Gegner"): new shared-strength AI seats while seats are free, or the
    /// last AI seats removed.
    pub fn ai_count_commands(&self, n: usize) -> Vec<SeatCommand> {
        let ai: Vec<SeatId> = self.state.seats.iter().filter(|s| matches!(s.control, Control::Ai { .. })).map(|s| s.id).collect();
        if ai.len() > n {
            return ai[n..].iter().rev().map(|&seat| SeatCommand::RemoveSeat { seat }).collect();
        }
        let max = self.state.config.max_seats as usize;
        let free = if max == 0 { usize::MAX } else { max.saturating_sub(self.state.seats.len()) };
        (0..(n - ai.len()).min(free)).map(|_| SeatCommand::AddSharedAi).collect()
    }

    /// Take the player off their seats: a seat left without (connected)
    /// players follows `policy` and remembers the player when `reserve`.
    fn unseat(&mut self, player: PlayerId, policy: LostPolicy, reserve: bool) {
        for i in 0..self.state.seats.len() {
            let s = &self.state.seats[i];
            if !s.control.players().contains(&player) {
                continue;
            }
            let rest: Vec<PlayerId> = s.control.players().iter().copied().filter(|p| *p != player).collect();
            let after = if !rest.is_empty() {
                Control::Players(rest)
            } else {
                match policy {
                    LostPolicy::Ai { level } => Control::Ai { level },
                    _ => Control::Idle,
                }
            };
            if reserve && !self.state.seats[i].reserved.contains(&player) {
                self.state.seats[i].reserved.push(player);
            }
            self.set_control(i, after);
        }
    }

    fn join(&mut self, machine: MachineId, slot: u8, account: Option<String>, name: String, seat: JoinSeat) -> Result<(), SeatError> {
        let cfg = &self.state.config;
        if cfg.max_players > 0 && self.state.players.len() as u32 >= cfg.max_players {
            return Err(SeatError::PlayersFull);
        }
        if self.player_at(machine, slot).is_some() {
            return Err(SeatError::SlotTaken(machine, slot));
        }
        if let JoinSeat::Seat(s) = seat {
            self.seat_index(s)?;
        }
        if seat == JoinSeat::NewSeat && cfg.max_seats > 0 && self.state.seats.len() as u32 >= cfg.max_seats {
            return Err(SeatError::SeatsFull);
        }
        let id = self.state.next_player;
        self.state.next_player += 1;
        self.state.players.insert(id, Player { id, machine, slot, account, name, connected: true });
        self.events.push(SeatEvent::PlayerJoined(id));
        let target = match seat {
            JoinSeat::Spectate => None,
            JoinSeat::Seat(s) => Some(s),
            JoinSeat::NewSeat => Some(self.add_seat(Control::Idle)?),
            JoinSeat::Auto => {
                let idle = self.state.seats.iter().find(|s| matches!(s.control, Control::Idle) && s.reserved.is_empty());
                let ai = || self.state.seats.iter().find(|s| matches!(s.control, Control::Ai { .. }) && s.reserved.is_empty());
                match idle.or_else(|| if self.state.config.join_takes_ai { ai() } else { None }) {
                    Some(s) => Some(s.id),
                    None if self.state.config.join_adds_seats => self.add_seat(Control::Idle).ok(),
                    None => None,
                }
            }
        };
        if let Some(s) = target {
            let i = self.seat_index(s)?;
            self.remove_from_seats(id, Some(s));
            self.set_control(i, Control::Players(vec![id]));
        }
        Ok(())
    }

    fn lost_players_of(&self, what: Disconnect) -> Vec<PlayerId> {
        match what {
            Disconnect::Device(p) => self.state.players.contains_key(&p).then_some(p).into_iter().collect(),
            Disconnect::Peer(m) => self.state.players.values().filter(|p| p.machine == m).map(|p| p.id).collect(),
        }
    }

    fn lost(&mut self, what: Disconnect) -> Result<(), SeatError> {
        let lost = self.lost_players_of(what);
        if let Disconnect::Device(p) = what {
            self.player_ref(p)?;
        }
        let mut seated = false;
        for p in &lost {
            let pl = self.state.players.get_mut(p).expect("listed");
            if pl.connected {
                pl.connected = false;
                self.events.push(SeatEvent::PlayerLost(*p));
            }
            seated |= self.seat_of(*p).is_some();
        }
        if seated && self.state.config.pause_on_lost {
            self.add_reason(PauseReason::Disconnected(what));
        } else if seated {
            // Not pausing: apply the policy right away.
            let policy = self.state.config.lost_policy;
            if policy != LostPolicy::Wait {
                for p in lost {
                    self.unseat(p, policy, true);
                }
            }
        }
        Ok(())
    }

    fn back(&mut self, what: Disconnect) -> Result<(), SeatError> {
        if let Disconnect::Device(p) = what {
            self.player_ref(p)?;
        }
        for p in self.lost_players_of(what) {
            let pl = self.state.players.get_mut(&p).expect("listed");
            if !pl.connected {
                pl.connected = true;
                self.events.push(SeatEvent::PlayerBack(p));
            }
            // Give back a seat that was handed to AI/idle for them, unless
            // another human took it meanwhile.
            if self.seat_of(p).is_none()
                && let Some(i) = self.state.seats.iter().position(|s| s.reserved.contains(&p))
            {
                self.state.seats[i].reserved.retain(|q| *q != p);
                if !self.state.seats[i].control.is_human() {
                    self.set_control(i, Control::Players(vec![p]));
                }
            }
        }
        let had = !self.state.pause.is_empty();
        self.state.pause.remove(&PauseReason::Disconnected(what));
        if let Disconnect::Peer(_) = what {
            // Its players' device reasons go with it: that machine reports
            // its devices again if one is still missing.
            let ids = self.lost_players_of(what);
            self.state.pause.retain(|r| !matches!(r, PauseReason::Disconnected(Disconnect::Device(p)) if ids.contains(p)));
        }
        if had && self.state.pause.is_empty() {
            self.events.push(SeatEvent::Resumed);
        }
        Ok(())
    }

    fn add_reason(&mut self, r: PauseReason) {
        if self.state.pause.insert(r) {
            self.events.push(SeatEvent::Paused(r));
        }
    }

    fn resume(&mut self) {
        if self.state.pause.is_empty() {
            return;
        }
        let policy = self.state.config.lost_policy;
        if policy != LostPolicy::Wait {
            for p in self.lost_players() {
                self.unseat(p, policy, true);
            }
        }
        self.state.pause.clear();
        self.events.push(SeatEvent::Resumed);
    }
}

/// A seat's controller as one machine sees it (design §5 naming).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Controller {
    Local { device: DeviceId, account: Option<String> },
    Remote { peer: MachineId, account: Option<String> },
    Ai { level: u16 },
    Idle,
}

/// Inputs that several players of one seat can share (archon mode).
pub trait ArchonInput: Clone + Default {
    /// Add `other` into `self` ("any press": OR buttons, the larger axis).
    fn combine(&mut self, other: &Self);
    /// Whether anything is pressed or deflected ([`MergePolicy::LastWriter`]).
    fn is_active(&self) -> bool;
    /// The part of this input that player `index` of `of` is responsible for
    /// under [`MergePolicy::Split`]. Default: all of it.
    fn duty(&self, index: usize, of: usize) -> Self {
        let _ = (index, of);
        self.clone()
    }
}

/// Button bit masks merge as any-press out of the box.
impl ArchonInput for u32 {
    fn combine(&mut self, other: &Self) {
        *self |= *other;
    }
    fn is_active(&self) -> bool {
        *self != 0
    }
}

impl ArchonInput for u64 {
    fn combine(&mut self, other: &Self) {
        *self |= *other;
    }
    fn is_active(&self) -> bool {
        *self != 0
    }
}

/// What to do about a device that just appeared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceAction {
    /// It belongs to a lost player: apply this `Back` command.
    Back(SeatCommand),
    /// A new player at this local slot: show the account picker / join
    /// screen, then send [`SeatCommand::Join`] with this slot.
    Join { slot: u8 },
    /// Already known and connected.
    Known,
}

/// This machine's devices and the local player slot each one has. Not
/// shared, not part of a snapshot.
#[derive(Clone, Debug, Default)]
pub struct LocalDevices {
    pub machine: MachineId,
    slots: BTreeMap<u8, DeviceId>,
}

impl LocalDevices {
    pub fn new(machine: MachineId) -> LocalDevices {
        LocalDevices { machine, slots: BTreeMap::new() }
    }

    pub fn device_of_slot(&self, slot: u8) -> Option<&DeviceId> {
        self.slots.get(&slot)
    }

    pub fn slot_of(&self, device: &DeviceId) -> Option<u8> {
        self.slots.iter().find(|(_, d)| *d == device).map(|(s, _)| *s)
    }

    /// The player using this device.
    pub fn player_of(&self, device: &DeviceId, seats: &Seats) -> Option<PlayerId> {
        self.slot_of(device).and_then(|s| seats.player_at(self.machine, s)).map(|p| p.id)
    }

    pub fn device_of(&self, player: PlayerId, seats: &Seats) -> Option<&DeviceId> {
        let p = seats.player(player).filter(|p| p.machine == self.machine)?;
        self.slots.get(&p.slot)
    }

    /// A device appeared (plugged in, or first input from it). The same
    /// device, or the same controller model, coming back reclaims a lost
    /// player; anything else is a new player.
    pub fn connected(&mut self, device: &DeviceId, seats: &Seats) -> DeviceAction {
        let lost = |slot: u8| seats.player_at(self.machine, slot).filter(|p| !p.connected).map(|p| p.id);
        if let Some(slot) = self.slot_of(device) {
            return match lost(slot) {
                Some(p) => DeviceAction::Back(SeatCommand::Back(Disconnect::Device(p))),
                None if seats.player_at(self.machine, slot).is_some() => DeviceAction::Known,
                None => DeviceAction::Join { slot },
            };
        }
        // A replaced battery or a re-paired pad comes back with another
        // instance number: hand it the first lost player of the same model.
        let candidate = self.slots.iter().find(|(slot, d)| d.model() == device.model() && lost(**slot).is_some()).map(|(s, _)| *s);
        if let Some(slot) = candidate {
            self.slots.insert(slot, device.clone());
            return DeviceAction::Back(SeatCommand::Back(Disconnect::Device(lost(slot).expect("checked"))));
        }
        let slot = (0..=u8::MAX).find(|s| !self.slots.contains_key(s) && seats.player_at(self.machine, *s).is_none()).unwrap_or(u8::MAX);
        self.slots.insert(slot, device.clone());
        DeviceAction::Join { slot }
    }

    /// A device disappeared: the `Lost` command for its player, if it had one.
    /// The slot stays reserved so the device can come back.
    pub fn disconnected(&mut self, device: &DeviceId, seats: &Seats) -> Option<SeatCommand> {
        let p = self.player_of(device, seats)?;
        seats.player(p).filter(|p| p.connected).map(|p| SeatCommand::Lost(Disconnect::Device(p.id)))
    }

    /// Forget a slot (after its player left for good).
    pub fn forget_slot(&mut self, slot: u8) {
        self.slots.remove(&slot);
    }

    pub fn slots(&self) -> impl Iterator<Item = (u8, &DeviceId)> {
        self.slots.iter().map(|(s, d)| (*s, d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(s: &mut Seats, machine: MachineId, slot: u8, seat: JoinSeat) -> PlayerId {
        let id = s.next_player_id();
        s.apply(SeatCommand::Join { machine, slot, account: None, name: format!("p{machine}.{slot}"), seat }).unwrap();
        id
    }

    fn two_seats() -> Seats {
        let mut s = Seats::new(SeatsConfig::default());
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s.drain_events();
        s
    }

    #[test]
    fn join_takes_idle_then_ai_then_spectates() {
        let mut s = two_seats();
        s.apply(SeatCommand::SetAi { seat: 1, level: 3 }).unwrap();
        let a = join(&mut s, 0, 0, JoinSeat::Auto);
        let b = join(&mut s, 0, 1, JoinSeat::Auto);
        let c = join(&mut s, 0, 2, JoinSeat::Auto);
        assert_eq!(s.seat_of(a), Some(0));
        assert_eq!(s.seat_of(b), Some(1), "takes over from the AI");
        assert_eq!(s.seat_of(c), None);
        assert_eq!(s.spectators(), vec![c]);
        assert_eq!(s.apply(SeatCommand::Join { machine: 0, slot: 0, account: None, name: "x".into(), seat: JoinSeat::Auto }), Err(SeatError::SlotTaken(0, 0)));
    }

    #[test]
    fn archon_take_release() {
        let mut s = two_seats();
        let a = join(&mut s, 0, 0, JoinSeat::Seat(0));
        let b = join(&mut s, 1, 0, JoinSeat::Spectate);
        s.apply(SeatCommand::Share { player: b, seat: 0 }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Players(vec![a, b]));
        s.apply(SeatCommand::Take { player: b, seat: 1 }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Players(vec![a]));
        assert_eq!(s.seat(1).unwrap().control, Control::Players(vec![b]));
        s.apply(SeatCommand::Release { player: a }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Idle);
        s.apply(SeatCommand::Take { player: a, seat: 1 }).unwrap();
        assert_eq!(s.seat(1).unwrap().control, Control::Players(vec![a]), "take is exclusive");
        assert_eq!(s.spectators(), vec![b]);
        s.apply(SeatCommand::RemoveSeat { seat: 1 }).unwrap();
        assert_eq!(s.spectators(), vec![a, b]);
        assert_eq!(s.apply(SeatCommand::Take { player: a, seat: 1 }), Err(SeatError::NoSuchSeat(1)));
    }

    #[test]
    fn swap_exchanges_controls() {
        let mut s = two_seats();
        let a = join(&mut s, 0, 0, JoinSeat::Seat(0));
        s.apply(SeatCommand::SetAi { seat: 1, level: 2 }).unwrap();
        s.apply(SeatCommand::Swap { a: 0, b: 1 }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Ai { level: 2 });
        assert_eq!(s.seat_of(a), Some(1));
    }

    #[test]
    fn lost_device_pauses_and_comes_back() {
        let mut s = two_seats();
        let mut local = LocalDevices::new(0);
        let pad = DeviceId::pad("abc", 0);
        let DeviceAction::Join { slot } = local.connected(&pad, &s) else { panic!() };
        let p = join(&mut s, 0, slot, JoinSeat::Auto);
        assert_eq!(local.connected(&pad, &s), DeviceAction::Known);
        s.drain_events();
        let cmd = local.disconnected(&pad, &s).unwrap();
        s.apply(cmd).unwrap();
        assert!(s.paused());
        assert_eq!(s.drain_events(), vec![SeatEvent::PlayerLost(p), SeatEvent::Paused(PauseReason::Disconnected(Disconnect::Device(p)))]);
        // Comes back with a new instance number: same player.
        let again = DeviceId::pad("abc", 7);
        let DeviceAction::Back(cmd) = local.connected(&again, &s) else { panic!() };
        s.apply(cmd).unwrap();
        assert!(!s.paused());
        assert_eq!(s.drain_events(), vec![SeatEvent::PlayerBack(p), SeatEvent::Resumed]);
        assert_eq!(local.player_of(&again, &s), Some(p));
    }

    #[test]
    fn resume_without_lost_player_hands_seat_to_ai_and_back() {
        let mut s = Seats::new(SeatsConfig { lost_policy: LostPolicy::Ai { level: 1 }, ..Default::default() });
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        let p = join(&mut s, 0, 0, JoinSeat::Auto);
        s.apply(SeatCommand::Lost(Disconnect::Device(p))).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Players(vec![p]), "waits while paused");
        s.apply(SeatCommand::Resume).unwrap();
        assert!(!s.paused());
        assert_eq!(s.seat(0).unwrap().control, Control::Ai { level: 1 });
        s.apply(SeatCommand::Back(Disconnect::Device(p))).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Players(vec![p]));
    }

    #[test]
    fn peer_drop_and_menu_pause_stack() {
        let mut s = two_seats();
        let host = join(&mut s, 0, 0, JoinSeat::Auto);
        let guest = join(&mut s, 2, 0, JoinSeat::Auto);
        s.apply(SeatCommand::Pause { by: host }).unwrap();
        s.apply(SeatCommand::Lost(Disconnect::Peer(2))).unwrap();
        assert_eq!(s.pause_reasons().len(), 2);
        assert!(!s.player(guest).unwrap().connected);
        s.apply(SeatCommand::Back(Disconnect::Peer(2))).unwrap();
        assert!(s.paused(), "the menu is still open");
        s.apply(SeatCommand::Resume).unwrap();
        assert!(!s.paused());
        // A spectator dropping does not pause.
        let watcher = join(&mut s, 3, 0, JoinSeat::Spectate);
        s.apply(SeatCommand::Lost(Disconnect::Peer(3))).unwrap();
        assert!(!s.paused());
        s.apply(SeatCommand::Leave { player: watcher }).unwrap();
        assert!(s.player(watcher).is_none());
    }

    #[test]
    fn leave_while_lost_unpauses() {
        let mut s = two_seats();
        let a = join(&mut s, 0, 0, JoinSeat::Auto);
        s.apply(SeatCommand::Lost(Disconnect::Device(a))).unwrap();
        assert!(s.paused());
        s.apply(SeatCommand::Leave { player: a }).unwrap();
        assert!(!s.paused());
        assert_eq!(s.seat(0).unwrap().control, Control::Idle);
    }

    #[test]
    fn merge_policies() {
        let mut s = two_seats();
        let a = join(&mut s, 0, 0, JoinSeat::Seat(0));
        let b = join(&mut s, 0, 1, JoinSeat::Spectate);
        s.apply(SeatCommand::Share { player: b, seat: 0 }).unwrap();
        let inp = |a_in: u32, b_in: u32| move |p: PlayerId| Some(if p == 0 { a_in } else { b_in });
        assert_eq!(s.merge_input(0, inp(0b01, 0b10)), 0b11);
        s.apply(SeatCommand::SetMerge { seat: 0, merge: MergePolicy::LastWriter }).unwrap();
        assert_eq!(s.merge_input(0, inp(0, 0b10)), 0b10, "b acts first");
        assert_eq!(s.merge_input(0, inp(0b01, 0b10)), 0b10, "b keeps it while active");
        assert_eq!(s.merge_input(0, inp(0b01, 0)), 0b01, "a takes over");
        let _ = (a, b);
        // Lost players add nothing.
        s.apply(SeatCommand::SetMerge { seat: 0, merge: MergePolicy::AnyPress }).unwrap();
        s.apply(SeatCommand::Lost(Disconnect::Device(b))).unwrap();
        assert_eq!(s.merge_input(0, inp(0b01, 0b10)), 0b01);
    }

    #[test]
    fn split_duties() {
        #[derive(Clone, Default, PartialEq, Debug)]
        struct In {
            mv: i8,
            fire: bool,
        }
        impl ArchonInput for In {
            fn combine(&mut self, o: &Self) {
                if o.mv != 0 {
                    self.mv = o.mv;
                }
                self.fire |= o.fire;
            }
            fn is_active(&self) -> bool {
                self.mv != 0 || self.fire
            }
            fn duty(&self, i: usize, _of: usize) -> Self {
                if i == 0 { In { mv: self.mv, fire: false } } else { In { mv: 0, fire: self.fire } }
            }
        }
        let mut s = two_seats();
        let a = join(&mut s, 0, 0, JoinSeat::Seat(0));
        let b = join(&mut s, 0, 1, JoinSeat::Spectate);
        s.apply(SeatCommand::Share { player: b, seat: 0 }).unwrap();
        s.apply(SeatCommand::SetMerge { seat: 0, merge: MergePolicy::Split }).unwrap();
        let out = s.merge_input(0, |p| Some(if p == a { In { mv: 1, fire: true } } else { In { mv: -1, fire: true } }));
        assert_eq!(out, In { mv: 1, fire: true });
    }

    #[test]
    fn snapshot_roundtrip_and_determinism() {
        let run = || {
            let mut s = two_seats();
            let a = join(&mut s, 0, 0, JoinSeat::Auto);
            let b = join(&mut s, 1, 0, JoinSeat::Auto);
            s.apply(SeatCommand::Share { player: b, seat: 0 }).unwrap();
            s.apply(SeatCommand::Lost(Disconnect::Peer(1))).unwrap();
            s.apply(SeatCommand::SetAccount { player: a, account: Some("42".into()), name: "Ada".into() }).unwrap();
            s
        };
        let (x, y) = (run(), run());
        assert_eq!(x.state(), y.state());
        assert_eq!(x.state().checksum(), y.state().checksum());
        let json = serde_json::to_string(x.state()).unwrap();
        let back: SeatState = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, x.state());
        let mut z = run();
        let snap = z.snapshot();
        z.apply(SeatCommand::Resume).unwrap();
        assert_ne!(z.state(), &snap);
        z.restore(snap.clone());
        assert_eq!(z.state(), &snap);
        assert!(z.drain_events().is_empty());
    }

    #[test]
    fn controllers_view() {
        let mut s = two_seats();
        let mut local = LocalDevices::new(0);
        let kb = DeviceId::keyboard();
        let DeviceAction::Join { slot } = local.connected(&kb, &s) else { panic!() };
        join(&mut s, 0, slot, JoinSeat::Seat(0));
        let r = join(&mut s, 4, 0, JoinSeat::Spectate);
        s.apply(SeatCommand::Share { player: r, seat: 0 }).unwrap();
        assert_eq!(s.controllers(0, &local), vec![Controller::Local { device: kb, account: None }, Controller::Remote { peer: 4, account: None }]);
        assert_eq!(s.controllers(1, &local), vec![Controller::Idle]);
    }

    #[test]
    fn limits() {
        let mut s = Seats::new(SeatsConfig { max_seats: 1, max_players: 2, join_adds_seats: true, ..Default::default() });
        join(&mut s, 0, 0, JoinSeat::Auto);
        assert_eq!(s.seats().len(), 1, "auto join added a seat");
        join(&mut s, 0, 1, JoinSeat::Auto);
        assert_eq!(s.seats().len(), 1);
        assert_eq!(s.apply(SeatCommand::Join { machine: 0, slot: 2, account: None, name: "c".into(), seat: JoinSeat::Auto }), Err(SeatError::PlayersFull));
        assert_eq!(s.apply(SeatCommand::AddSeat { control: Control::Idle }), Err(SeatError::SeatsFull));
    }

    #[test]
    fn the_game_runs_on_only_when_every_open_menu_is_closed() {
        let mut s = Seats::new(SeatsConfig::default());
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        let a = join(&mut s, 0, 0, JoinSeat::Auto);
        let b = join(&mut s, 1, 0, JoinSeat::Spectate);
        s.drain_events();
        s.apply(SeatCommand::Pause { by: a }).unwrap();
        s.apply(SeatCommand::Pause { by: b }).unwrap();
        s.apply(SeatCommand::DevicesChanged { machine: 1 }).unwrap();
        s.apply(SeatCommand::CloseMenu { player: a }).unwrap();
        assert!(s.paused(), "the other device's menu is still open");
        s.apply(SeatCommand::CloseMenu { player: b }).unwrap();
        assert!(!s.paused(), "its controller change was answered with the same menu");
        assert_eq!(s.drain_events().last(), Some(&SeatEvent::Resumed));
        // A joining machine still holds the game after the menus close.
        s.apply(SeatCommand::JoinStarted { machine: 2 }).unwrap();
        s.apply(SeatCommand::Pause { by: a }).unwrap();
        s.apply(SeatCommand::CloseMenu { player: a }).unwrap();
        assert_eq!(s.pause_reasons().iter().copied().collect::<Vec<_>>(), [PauseReason::Joining(2)]);
    }

    #[test]
    fn one_player_on_several_figures_and_shared_ai_strength() {
        let mut s = Seats::new(SeatsConfig { max_seats: 4, ..Default::default() });
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s.apply(SeatCommand::AddSharedAi).unwrap();
        s.apply(SeatCommand::AddSharedAi).unwrap();
        let p = join(&mut s, 0, 0, JoinSeat::Seat(0));
        s.apply(SeatCommand::TakeAlso { player: p, seat: 1 }).unwrap();
        assert_eq!(s.seats_of(p), [0, 1]);
        s.apply(SeatCommand::SetAi { seat: 2, level: 3 }).unwrap();
        s.apply(SeatCommand::SetAiAll { level: 2 }).unwrap();
        assert_eq!(s.seat(2).unwrap().control, Control::Ai { level: 3 }, "its own strength stays");
        s.apply(SeatCommand::LetGo { player: p, seat: 1 }).unwrap();
        assert_eq!(s.seat(1).unwrap().control, Control::Ai { level: 2 }, "an AI figure goes back to the AI, at the shared strength");
        s.apply(SeatCommand::LetGo { player: p, seat: 0 }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Idle, "a player's figure stands still");
        s.apply(SeatCommand::SetWhenIdle { seat: 0, when: WhenIdle::Ai }).unwrap();
        s.apply(SeatCommand::Take { player: p, seat: 0 }).unwrap();
        s.apply(SeatCommand::Release { player: p }).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Ai { level: 2 });
        assert_eq!(s.ai_count_commands(1), [SeatCommand::RemoveSeat { seat: 2 }, SeatCommand::RemoveSeat { seat: 1 }]);
        assert_eq!(s.ai_count_commands(4), [SeatCommand::AddSharedAi], "only as many as seats are free");
        // Older snapshots without the new fields still load.
        let mut v = serde_json::to_value(s.snapshot()).unwrap();
        for seat in v["seats"].as_array_mut().unwrap() {
            seat.as_object_mut().unwrap().retain(|k, _| k != "when_idle" && k != "ai");
        }
        v["config"].as_object_mut().unwrap().remove("ai_level");
        let old: SeatState = serde_json::from_value(v).unwrap();
        assert_eq!(old.seats[2].ai, AiStrength::Unset);
    }
}