//! Replays: record a game into a `.wzreplay` file, watch it, jump to any tick,
//! and play on from there with other players (guide in `docs/kit.md`).
//!
//! The outer framing and the header are `warpzone_protocol::replay`, shared with
//! the server. Behind them this module writes chunks, which only the kit reads:
//!
//! ```text
//! offset  size  field
//! 0       1     type: 1 Inputs, 2 Keyframe, 3 Checksum, 4 Stats, 5 Event
//! 1       8     tick, u64 little-endian: the first tick the chunk covers
//! 9       4     span, u32 little-endian: how many ticks it covers from there
//! 13      4     length n, u32 little-endian
//! 17      n     one zstd frame
//! ```
//!
//! A chunk is written whole and flushed, so a file cut off anywhere reads up to
//! its last whole chunk ([`ReplayReader::truncated`]). Types a reader does not
//! know are skipped. Inside the frames, numbers are LEB128 varints and every
//! record says how far its tick is from the record before it, the first from the
//! chunk's tick:
//!
//! * **Inputs**: `delta, seat + 1, len, bytes` for a seat's opaque input, and
//!   `delta, 0, len, JSON` for a [`SeatCommand`]. Together they cover `span`
//!   ticks, also those nobody pressed anything in.
//! * **Keyframe**: `checksum (u64), len, seats JSON` (len 0: none), then the
//!   game's [`ReplayGame::snapshot`].
//! * **Checksum**: `delta, checksum (u64)`.
//! * **Stats**: `delta, index in the header's stats, value (f64)`.
//! * **Event**: `delta, len, kind, len, JSON`.
//!
//! **Ticks.** Tick `t` is the state after `t` steps. Inputs of tick `t` take it to
//! `t + 1`, and a keyframe or checksum at `t` is of the state before they apply.
//!
//! **No names in chunks.** The server cannot look into chunks and account
//! deletion relies on the header being the only place for names, so nothing
//! written here carries one: [`SeatCommand::anonymised`] and
//! [`SeatState::anonymised`] take them out, events only take short ids, and a
//! game's own inputs and state must refer to seats by number (`docs/kit.md`).
//!
//! **No game data.** A keyframe is the game's own state. It must refer to the
//! player's assets by id, so nothing of the original ends up in a replay.

use crate::seats::{Control, MachineId, Player, SeatCommand, SeatId, SeatState, Seats, SeatsConfig};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use warpzone_protocol::replay;

pub use warpzone_protocol::replay::{ReplayError, ReplayHeader, ReplayParent, ReplayParticipant, ReplaySeat, ReplayStat};

/// File name extension of a replay unless the game names its own
/// ([`set_extension`]). Files with it are always listed.
pub const EXTENSION: &str = replay::EXTENSION;
/// Keyframes come this often by default, in seconds of game time.
pub const KEYFRAME_SECONDS: u32 = 30;
/// Bytes before a chunk's frame.
pub const CHUNK_HEAD_BYTES: usize = 17;
/// The most a chunk may hold unpacked, and so the largest keyframe. Reading stops
/// there too, whatever a damaged or hostile file claims.
pub const MAX_CHUNK_BYTES: usize = 64 * 1024 * 1024;
/// The most one seat's input of one tick may hold.
pub const MAX_INPUT_BYTES: usize = 64 * 1024;
/// The most one event's JSON may hold.
pub const MAX_EVENT_BYTES: usize = 4 * 1024;

/// What the replay viewer, resume and spectators need from a game. Implement it
/// on the deterministic simulation: the rules in `docs/integration.md` (determinism) apply
/// to [`ReplayGame::step`]. These are the only calls the kit makes into game
/// code, and only from inside the replay and spectator calls of this crate.
pub trait ReplayGame {
    /// The whole simulation state. Refer to the player's assets by id and to
    /// players by seat: this lands in a replay, see the module documentation.
    fn snapshot(&self) -> Vec<u8>;
    /// Go back to what [`ReplayGame::snapshot`] returned.
    fn restore(&mut self, state: &[u8]) -> crate::Result<()>;
    /// Advance from tick `tick` to `tick + 1` with these inputs. Seats without an
    /// input are not listed.
    fn step(&mut self, tick: u64, inputs: &[SeatInput<'_>]);
    /// A hash of the state, equal on every platform. Leave names out of it:
    /// replays do not have them.
    fn checksum(&self) -> u64;
    /// The seats changed: a recorded [`SeatCommand`] or a keyframe.
    fn seats_changed(&mut self, _seats: &SeatState) {}
}

/// One seat's input of one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatInput<'a> {
    pub seat: SeatId,
    pub data: &'a [u8],
}

fn invalid(m: impl Into<String>) -> crate::Error {
    crate::Error::Invalid(m.into())
}

fn damaged() -> crate::Error {
    crate::Error::Other("the replay is damaged".into())
}

// ------------------------------------------------------------------ chunks

/// What a chunk holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChunkKind {
    Inputs,
    Keyframe,
    Checksum,
    Stats,
    Event,
}

impl ChunkKind {
    fn byte(self) -> u8 {
        match self {
            ChunkKind::Inputs => 1,
            ChunkKind::Keyframe => 2,
            ChunkKind::Checksum => 3,
            ChunkKind::Stats => 4,
            ChunkKind::Event => 5,
        }
    }

    fn from_byte(b: u8) -> Option<ChunkKind> {
        Some(match b {
            1 => ChunkKind::Inputs,
            2 => ChunkKind::Keyframe,
            3 => ChunkKind::Checksum,
            4 => ChunkKind::Stats,
            5 => ChunkKind::Event,
            _ => return None,
        })
    }
}

/// A chunk as it goes into a file or the spectator stream.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamChunk {
    pub kind: ChunkKind,
    pub tick: u64,
    pub span: u32,
    /// Head and frame, ready to write.
    pub bytes: Arc<Vec<u8>>,
}

impl StreamChunk {
    /// The first tick after what this chunk covers: spectators may have it once
    /// the game is `spectator_delay_s` past this.
    pub fn end(&self) -> u64 {
        self.tick + self.span as u64
    }
}

fn encode_chunk(kind: ChunkKind, tick: u64, span: u32, plain: &[u8]) -> crate::Result<StreamChunk> {
    if plain.len() > MAX_CHUNK_BYTES {
        return Err(invalid(format!("a replay chunk of {} bytes is too large", plain.len())));
    }
    let frame = ruzstd::encoding::compress_to_vec(plain, ruzstd::encoding::CompressionLevel::Fastest);
    let mut bytes = Vec::with_capacity(CHUNK_HEAD_BYTES + frame.len());
    bytes.push(kind.byte());
    bytes.extend_from_slice(&tick.to_le_bytes());
    bytes.extend_from_slice(&span.to_le_bytes());
    bytes.extend_from_slice(&(frame.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&frame);
    Ok(StreamChunk { kind, tick, span, bytes: Arc::new(bytes) })
}

pub(crate) fn chunk_kind(byte: u8) -> Option<ChunkKind> {
    ChunkKind::from_byte(byte)
}

pub(crate) fn decode_frame(frame: &[u8]) -> crate::Result<Vec<u8>> {
    let d = ruzstd::decoding::StreamingDecoder::new(frame).map_err(|_| damaged())?;
    let mut out = Vec::new();
    d.take(MAX_CHUNK_BYTES as u64 + 1).read_to_end(&mut out).map_err(|_| damaged())?;
    if out.len() > MAX_CHUNK_BYTES {
        return Err(damaged());
    }
    Ok(out)
}

/// The fields of a chunk head: type byte, tick, span, frame length.
pub(crate) fn parse_head(h: &[u8]) -> Option<(u8, u64, u32, u32)> {
    let h: &[u8; CHUNK_HEAD_BYTES] = h.get(..CHUNK_HEAD_BYTES)?.try_into().ok()?;
    let word = |at: usize| u32::from_le_bytes(h[at..at + 4].try_into().expect("four bytes"));
    Some((h[0], u64::from_le_bytes(h[1..9].try_into().expect("eight bytes")), word(9), word(13)))
}

/// A frame cannot be longer than this and still hold [`MAX_CHUNK_BYTES`]: bytes
/// that do not compress are stored, with little overhead.
pub(crate) const MAX_FRAME_BYTES: u32 = (MAX_CHUNK_BYTES + MAX_CHUNK_BYTES / 64 + 4096) as u32;

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Reads records; everything that does not fit is damage, never a panic.
struct Fields<'a> {
    b: &'a [u8],
}

impl<'a> Fields<'a> {
    fn done(&self) -> bool {
        self.b.is_empty()
    }

    fn varint(&mut self) -> crate::Result<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.b.split_first().ok_or_else(damaged)?;
            self.b = rest;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(damaged())
    }

    fn bytes(&mut self, n: u64) -> crate::Result<&'a [u8]> {
        if n > self.b.len() as u64 {
            return Err(damaged());
        }
        let (a, b) = self.b.split_at(n as usize);
        self.b = b;
        Ok(a)
    }

    fn sized(&mut self) -> crate::Result<&'a [u8]> {
        let n = self.varint()?;
        self.bytes(n)
    }

    fn eight(&mut self) -> crate::Result<[u8; 8]> {
        self.bytes(8)?.try_into().map_err(|_| damaged())
    }
}

/// One thing that happened at a tick of an Inputs chunk.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Record {
    Input { tick: u64, seat: SeatId, data: Vec<u8> },
    Seat { tick: u64, command: SeatCommand },
}

impl Record {
    fn tick(&self) -> u64 {
        match self {
            Record::Input { tick, .. } | Record::Seat { tick, .. } => *tick,
        }
    }
}

pub(crate) fn decode_inputs(tick: u64, span: u32, plain: &[u8]) -> crate::Result<VecDeque<Record>> {
    let mut f = Fields { b: plain };
    let mut out = VecDeque::new();
    let mut at = tick;
    let end = tick.saturating_add(span as u64);
    while !f.done() {
        at = at.checked_add(f.varint()?).ok_or_else(damaged)?;
        if at >= end {
            return Err(damaged());
        }
        let tag = f.varint()?;
        let data = f.sized()?;
        out.push_back(match tag {
            0 => Record::Seat { tick: at, command: serde_json::from_slice(data).map_err(|_| damaged())? },
            n => Record::Input { tick: at, seat: u32::try_from(n - 1).map_err(|_| damaged())?, data: data.to_vec() },
        });
    }
    Ok(out)
}

pub(crate) fn decode_checksums(tick: u64, plain: &[u8]) -> crate::Result<Vec<(u64, u64)>> {
    let mut f = Fields { b: plain };
    let mut out = Vec::new();
    let mut at = tick;
    while !f.done() {
        at = at.checked_add(f.varint()?).ok_or_else(damaged)?;
        out.push((at, u64::from_le_bytes(f.eight()?)));
    }
    Ok(out)
}

/// A state to start from.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyframe {
    pub tick: u64,
    pub checksum: u64,
    /// The seats, without names; `None` if the game does not record them.
    pub seats: Option<SeatState>,
    pub state: Vec<u8>,
}

pub(crate) fn decode_keyframe(tick: u64, plain: &[u8]) -> crate::Result<Keyframe> {
    let mut f = Fields { b: plain };
    let checksum = u64::from_le_bytes(f.eight()?);
    let json = f.sized()?;
    let seats = if json.is_empty() { None } else { Some(serde_json::from_slice(json).map_err(|_| damaged())?) };
    Ok(Keyframe { tick, checksum, seats, state: f.b.to_vec() })
}

// ------------------------------------------------------------------ header helpers

/// The header's seats and participants for a [`SeatState`]. `account_of` gives a
/// player's account id on the server, if they have one
/// ([`crate::seats::Player::account`] may be a local id, which the server cannot
/// know). A seat with a bot gets a participant without a name, an idle seat none.
pub fn seats_for_header(state: &SeatState, account_of: impl Fn(&Player) -> Option<i64>) -> (Vec<ReplaySeat>, Vec<ReplayParticipant>) {
    let mut seats = Vec::new();
    let mut people = Vec::new();
    for s in &state.seats {
        let bot = matches!(s.control, Control::Ai { .. });
        seats.push(ReplaySeat { seat: s.id, team: None, bot });
        if bot {
            people.push(ReplayParticipant { seat: s.id, account: None, name: None });
        }
        for p in s.control.players().iter().filter_map(|p| state.players.get(p)) {
            people.push(ReplayParticipant { seat: s.id, account: account_of(p), name: Some(p.name.clone()).filter(|n| !n.is_empty()) });
        }
    }
    (seats, people)
}

/// Where a game's replays are kept on this machine: `<home>/replays/<game>/`.
pub fn local_dir(game: &str) -> PathBuf {
    warpzone_core::paths::home().join("replays").join(game)
}

static GAME_EXTENSION: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// Give this game's recordings an ending of its own (`wuselreplay`, without the
/// dot): [`new_local_file`] writes it and [`local_files`] lists it beside
/// `.wzreplay`, so older files stay in the list. Set it once at start, before
/// recording; name the same ending in the descriptor (`[replays] extension`)
/// so the launcher lists the files too. Refused unless it is one word of
/// lowercase letters and digits.
pub fn set_extension(ext: &str) -> crate::Result<()> {
    if !warpzone_protocol::descriptor::valid_extension(ext) {
        return Err(crate::Error::Invalid(format!("replay ending {ext:?}: one word of lowercase letters and digits, without the dot")));
    }
    *GAME_EXTENSION.write().unwrap_or_else(|e| e.into_inner()) = Some(ext.to_string());
    Ok(())
}

/// The ending new recordings get: the game's own ([`set_extension`]) or `wzreplay`.
pub fn extension() -> String {
    GAME_EXTENSION.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| EXTENSION.to_string())
}

/// A new file in [`local_dir`] for a game with this header, with [`extension`].
pub fn new_local_file(header: &ReplayHeader) -> PathBuf {
    let dir = local_dir(&header.game);
    let ext = extension();
    let mut path = dir.join(format!("{}.{ext}", header.started));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{}-{n}.{ext}", header.started));
        n += 1;
    }
    path
}

/// The replays of a game on this machine, newest first: files ending in
/// [`extension`] or `.wzreplay`.
pub fn local_files(game: &str) -> Vec<PathBuf> {
    local_files_ending(game, &extension())
}

/// The replays of a game on this machine, newest first: files ending in `ext`
/// or `.wzreplay` (the launcher passes the descriptor's `[replays] extension`).
/// Whether one really is a replay is up to its first bytes
/// ([`warpzone_protocol::replay::is_replay_file`]), not its name.
pub fn local_files_ending(game: &str, ext: &str) -> Vec<PathBuf> {
    files_ending(&local_dir(game), ext)
}

fn files_ending(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == EXTENSION || e == ext))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    files.into_iter().map(|(_, p)| p).collect()
}

/// A declared stats schema from its keys.
pub fn stats_schema(keys: &[&str]) -> Vec<ReplayStat> {
    keys.iter().map(|k| ReplayStat { key: (*k).to_string() }).collect()
}

/// A short id: letters, digits and `. _ - : /`, which is all an event may say.
/// Player-written text does not fit, and that is the point.
fn is_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
}

// ------------------------------------------------------------------ writing

/// How often a [`ReplayWriter`] does what. 0 means the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayOptions {
    /// Ticks between keyframes. Default: [`KEYFRAME_SECONDS`] of game time.
    pub keyframe_ticks: u64,
    /// Ticks between checksums. Default: one second of game time.
    pub checksum_ticks: u64,
    /// Most ticks in one Inputs chunk, which is also what a crash can lose.
    /// Default: one second of game time.
    pub flush_ticks: u64,
    /// Keep the chunks for [`ReplayWriter::take_stream`].
    pub stream: bool,
}

#[derive(Default)]
struct Pending {
    first: Option<u64>,
    last: u64,
    bytes: Vec<u8>,
}

impl Pending {
    /// Start a record at `tick`: writes how far it is from the one before.
    fn at(&mut self, tick: u64) -> &mut Vec<u8> {
        let from = *self.first.get_or_insert(tick);
        let last = self.last.max(from);
        put_varint(&mut self.bytes, tick - last);
        self.last = tick;
        &mut self.bytes
    }

    fn take(&mut self) -> Option<(u64, u32, Vec<u8>)> {
        let first = self.first.take()?;
        let span = (self.last - first) as u32;
        Some((first, span, std::mem::take(&mut self.bytes)))
    }
}

/// What a finished recording amounts to.
#[derive(Debug)]
pub struct ReplayFinished<W> {
    pub out: W,
    /// The tick after the last one recorded.
    pub end_tick: u64,
    /// For `Api::upload_replay`. Counts from the start of this file, also for a
    /// resumed game.
    pub duration_ticks: u64,
}

/// Records a game. Every tick: [`ReplayWriter::input`] for each seat that has one
/// (and [`ReplayWriter::seat_command`], [`ReplayWriter::record_stat`] and
/// [`ReplayWriter::record_event`] as they come), step the game, then
/// [`ReplayWriter::end_tick`]. Each chunk is written whole and flushed.
pub struct ReplayWriter<W: Write> {
    out: W,
    header: ReplayHeader,
    keyframe_ticks: u64,
    checksum_ticks: u64,
    flush_ticks: u64,
    stream: Option<Vec<StreamChunk>>,
    start: u64,
    tick: u64,
    /// The first tick no written Inputs chunk covers.
    written: u64,
    next_keyframe: u64,
    next_checksum: u64,
    inputs: Vec<u8>,
    last_input: u64,
    checksums: Pending,
    stats: Pending,
    events: Pending,
    /// Lower-case names of the participants, which no event may say.
    names: Vec<String>,
    /// The participants' names long enough to find by chance in nothing else.
    long_names: Vec<Vec<u8>>,
    leaked: bool,
}

impl ReplayWriter<std::fs::File> {
    /// Start a file at `path` (its parent is created). See [`ReplayWriter::start`].
    pub fn create<G: ReplayGame + ?Sized>(
        path: &Path,
        header: ReplayHeader,
        options: ReplayOptions,
        game: &G,
        seats: Option<&SeatState>,
    ) -> crate::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        ReplayWriter::start(std::fs::File::create(path)?, header, options, game, seats)
    }
}

impl<W: Write> ReplayWriter<W> {
    /// Write the header and the first keyframe of `game`, whose state must be at
    /// the first tick: 0, or for a resumed game `parent.tick`.
    pub fn start<G: ReplayGame + ?Sized>(out: W, header: ReplayHeader, options: ReplayOptions, game: &G, seats: Option<&SeatState>) -> crate::Result<Self> {
        header.validate().map_err(invalid)?;
        let per_second = header.tick_rate as u64;
        let start = header.parent.as_ref().map_or(0, |p| p.tick);
        let or = |v: u64, default: u64| if v == 0 { default } else { v };
        let names = header.participants.iter().filter_map(|p| p.name.as_ref()).map(|n| n.to_lowercase()).collect();
        let long_names = header.participants.iter().filter_map(|p| p.name.as_ref()).filter(|n| n.len() >= 5).map(|n| n.clone().into_bytes()).collect();
        let mut w = ReplayWriter {
            out,
            keyframe_ticks: or(options.keyframe_ticks, per_second * KEYFRAME_SECONDS as u64),
            checksum_ticks: or(options.checksum_ticks, per_second),
            flush_ticks: or(options.flush_ticks, per_second),
            stream: options.stream.then(Vec::new),
            header,
            start,
            tick: start,
            written: start,
            next_keyframe: start,
            next_checksum: start,
            inputs: Vec::new(),
            last_input: start,
            checksums: Pending::default(),
            stats: Pending::default(),
            events: Pending::default(),
            names,
            long_names,
            leaked: false,
        };
        replay::write_prefix(&mut w.out, &w.header)?;
        w.out.flush()?;
        w.keyframe(game, seats)?;
        w.next_checksum = start + w.checksum_ticks;
        Ok(w)
    }

    pub fn header(&self) -> &ReplayHeader {
        &self.header
    }

    /// The tick being recorded.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// The game's inputs or state held a participant's name: a mistake in the game
    /// the server could not undo. Checked on names of five bytes or more. Look at
    /// this in the game's tests.
    pub fn leaked_name(&self) -> bool {
        self.leaked
    }

    fn put_chunk(&mut self, kind: ChunkKind, tick: u64, span: u32, plain: &[u8]) -> crate::Result<()> {
        if !self.leaked && self.long_names.iter().any(|n| plain.windows(n.len()).any(|w| w == n)) {
            self.leaked = true;
            log::warn!("a replay chunk at tick {tick} holds a participant's name: keep names out of inputs and state");
        }
        let chunk = encode_chunk(kind, tick, span, plain)?;
        self.out.write_all(&chunk.bytes)?;
        self.out.flush()?;
        if let Some(s) = &mut self.stream {
            s.push(chunk);
        }
        Ok(())
    }

    fn input_record(&mut self, tag: u64, data: &[u8]) {
        put_varint(&mut self.inputs, self.tick - self.last_input);
        self.last_input = self.tick;
        put_varint(&mut self.inputs, tag);
        put_varint(&mut self.inputs, data.len() as u64);
        self.inputs.extend_from_slice(data);
    }

    /// One seat's input of this tick: the game's own bytes. They must not hold
    /// names or other text a player wrote.
    pub fn input(&mut self, seat: SeatId, data: &[u8]) -> crate::Result<()> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(invalid(format!("an input of {} bytes is too large", data.len())));
        }
        self.input_record(seat as u64 + 1, data);
        Ok(())
    }

    /// A seat command applied at this tick, without its name and account.
    pub fn seat_command(&mut self, command: &SeatCommand) -> crate::Result<()> {
        let json = serde_json::to_vec(&command.anonymised())?;
        self.input_record(0, &json);
        Ok(())
    }

    /// A value of a numeric series the header declares.
    pub fn record_stat(&mut self, key: &str, value: f64) -> crate::Result<()> {
        let index = self.header.stats.iter().position(|s| s.key == key).ok_or_else(|| invalid(format!("the header does not declare the stat {key:?}")))?;
        if !value.is_finite() {
            return Err(invalid(format!("the stat {key:?} is not a number")));
        }
        let b = self.stats.at(self.tick);
        put_varint(b, index as u64);
        b.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    /// A timeline entry: a `kind` (`kill`, `building`) and details. Both hold
    /// numbers, booleans and short ids only, never a name or text a player wrote.
    pub fn record_event(&mut self, kind: &str, data: &serde_json::Value) -> crate::Result<()> {
        if !warpzone_protocol::names::valid_slug(kind) {
            return Err(invalid(format!("{kind:?} is not an event kind")));
        }
        self.check_event(data)?;
        let json = serde_json::to_vec(data)?;
        if json.len() > MAX_EVENT_BYTES {
            return Err(invalid(format!("an event of {} bytes is too large", json.len())));
        }
        let b = self.events.at(self.tick);
        put_varint(b, kind.len() as u64);
        b.extend_from_slice(kind.as_bytes());
        put_varint(b, json.len() as u64);
        b.extend_from_slice(&json);
        Ok(())
    }

    fn check_event(&self, v: &serde_json::Value) -> crate::Result<()> {
        let check = |s: &str| {
            if !is_id(s) || self.names.contains(&s.to_lowercase()) {
                return Err(invalid(format!("replay events hold ids, not text or names: {s:?}")));
            }
            Ok(())
        };
        match v {
            serde_json::Value::String(s) => check(s),
            serde_json::Value::Array(a) => a.iter().try_for_each(|x| self.check_event(x)),
            serde_json::Value::Object(o) => o.iter().try_for_each(|(k, x)| check(k).and_then(|()| self.check_event(x))),
            _ => Ok(()),
        }
    }

    fn checksum(&mut self, value: u64) {
        let b = self.checksums.at(self.tick);
        b.extend_from_slice(&value.to_le_bytes());
    }

    fn flush_pending(&mut self) -> crate::Result<()> {
        // Checksums first: whoever reads this as it comes knows what to expect
        // before it steps past it.
        if let Some((tick, span, plain)) = self.checksums.take() {
            self.put_chunk(ChunkKind::Checksum, tick, span, &plain)?;
        }
        if self.tick > self.written {
            let plain = std::mem::take(&mut self.inputs);
            let span = u32::try_from(self.tick - self.written).map_err(|_| invalid("too many ticks in one chunk"))?;
            self.put_chunk(ChunkKind::Inputs, self.written, span, &plain)?;
            self.written = self.tick;
            self.last_input = self.tick;
        }
        if let Some((tick, span, plain)) = self.stats.take() {
            self.put_chunk(ChunkKind::Stats, tick, span, &plain)?;
        }
        if let Some((tick, span, plain)) = self.events.take() {
            self.put_chunk(ChunkKind::Event, tick, span, &plain)?;
        }
        Ok(())
    }

    fn keyframe<G: ReplayGame + ?Sized>(&mut self, game: &G, seats: Option<&SeatState>) -> crate::Result<()> {
        let sum = game.checksum();
        let seats_json = seats.map(|s| serde_json::to_vec(&s.anonymised())).transpose()?.unwrap_or_default();
        let mut plain = Vec::new();
        plain.extend_from_slice(&sum.to_le_bytes());
        put_varint(&mut plain, seats_json.len() as u64);
        plain.extend_from_slice(&seats_json);
        plain.extend_from_slice(&game.snapshot());
        self.put_chunk(ChunkKind::Keyframe, self.tick, 0, &plain)?;
        self.next_keyframe = self.tick + self.keyframe_ticks;
        Ok(())
    }

    /// The game stepped: the tick is over. Writes checksums, keyframes and chunks
    /// as they fall due. Compressing a keyframe takes a moment on large states.
    pub fn end_tick<G: ReplayGame + ?Sized>(&mut self, game: &G, seats: Option<&SeatState>) -> crate::Result<()> {
        self.tick += 1;
        let key = self.tick >= self.next_keyframe;
        if key || self.tick >= self.next_checksum {
            self.checksum(game.checksum());
            self.next_checksum = self.tick + self.checksum_ticks;
        }
        if key || self.tick - self.written >= self.flush_ticks {
            self.flush_pending()?;
        }
        if key {
            self.keyframe(game, seats)?;
        }
        Ok(())
    }

    /// The chunks since the last call, for [`crate::spectate::SpectatorFeed`].
    /// Needs [`ReplayOptions::stream`].
    pub fn take_stream(&mut self) -> Vec<StreamChunk> {
        self.stream.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Write what is pending. The file stays open for more ticks.
    pub fn flush(&mut self) -> crate::Result<()> {
        self.flush_pending()
    }

    /// The game is over.
    pub fn finish(mut self) -> crate::Result<ReplayFinished<W>> {
        self.flush_pending()?;
        self.out.flush()?;
        Ok(ReplayFinished { end_tick: self.tick, duration_ticks: self.tick - self.start, out: self.out })
    }
}

// ------------------------------------------------------------------ reading

#[derive(Clone, Copy, Debug)]
struct Entry {
    kind: ChunkKind,
    tick: u64,
    span: u32,
    at: u64,
    len: u32,
}

/// One value of a stats series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatPoint {
    pub tick: u64,
    pub key: String,
    pub value: f64,
}

/// One timeline entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub tick: u64,
    pub kind: String,
    pub data: serde_json::Value,
}

/// A replay file: its header and an index of its chunks, which stay on disk.
pub struct ReplayReader<R> {
    input: R,
    header: ReplayHeader,
    chunks: Vec<Entry>,
    truncated: bool,
}

impl ReplayReader<std::fs::File> {
    pub fn open(path: &Path) -> crate::Result<Self> {
        ReplayReader::new(std::fs::File::open(path)?)
    }
}

impl ReplayReader<std::io::Cursor<Vec<u8>>> {
    pub fn from_bytes(bytes: Vec<u8>) -> crate::Result<Self> {
        ReplayReader::new(std::io::Cursor::new(bytes))
    }
}

impl<R: Read + Seek> ReplayReader<R> {
    /// Read the header and find every whole chunk. A file that ends inside its
    /// chunks is fine: see [`ReplayReader::truncated`]. One that ends before they
    /// start is not.
    pub fn new(mut input: R) -> crate::Result<Self> {
        let header = replay::read_prefix(&mut input)?;
        let mut at = input.stream_position()?;
        let size = input.seek(SeekFrom::End(0))?;
        input.seek(SeekFrom::Start(at))?;
        let mut r = ReplayReader { input, header, chunks: Vec::new(), truncated: false };
        let mut covered: Option<u64> = None;
        while at < size {
            if size - at < CHUNK_HEAD_BYTES as u64 {
                r.truncated = true;
                break;
            }
            let mut head = [0u8; CHUNK_HEAD_BYTES];
            r.input.seek(SeekFrom::Start(at))?;
            r.input.read_exact(&mut head)?;
            let (byte, tick, span, len) = parse_head(&head).ok_or_else(damaged)?;
            let frame = at + CHUNK_HEAD_BYTES as u64;
            // Zeros are what a crash can leave at the end of a file.
            if byte == 0 || len > MAX_FRAME_BYTES || size - frame < len as u64 {
                r.truncated = true;
                break;
            }
            if let Some(kind) = ChunkKind::from_byte(byte) {
                if kind == ChunkKind::Inputs {
                    if covered.is_some_and(|c| c != tick) {
                        r.truncated = true;
                        break;
                    }
                    covered = Some(tick.saturating_add(span as u64));
                }
                r.chunks.push(Entry { kind, tick, span, at: frame, len });
            }
            at = frame + len as u64;
        }
        // A last chunk can have its length and not its bytes.
        while let Some(last) = r.chunks.last().copied() {
            if r.frame(&last).is_ok() {
                break;
            }
            r.chunks.pop();
            r.truncated = true;
        }
        Ok(r)
    }

    fn frame(&mut self, e: &Entry) -> crate::Result<Vec<u8>> {
        self.input.seek(SeekFrom::Start(e.at))?;
        let mut frame = vec![0u8; e.len as usize];
        self.input.read_exact(&mut frame)?;
        decode_frame(&frame)
    }

    pub fn header(&self) -> &ReplayHeader {
        &self.header
    }

    /// The file ended inside a chunk, so the game went on after what is here.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The first tick: 0, or where a resumed game branched off.
    pub fn start_tick(&self) -> u64 {
        self.keyframe_ticks().first().copied().unwrap_or_else(|| self.header.parent.as_ref().map_or(0, |p| p.tick))
    }

    /// The tick after the last one that can be played.
    pub fn end_tick(&self) -> u64 {
        self.chunks.iter().filter(|c| c.kind == ChunkKind::Inputs).map(|c| c.tick.saturating_add(c.span as u64)).max().unwrap_or_else(|| self.start_tick())
    }

    /// What to send with an upload ([`warpzone_core::api::Api::upload_replay`]).
    pub fn duration_ticks(&self) -> u64 {
        self.end_tick() - self.start_tick()
    }

    /// The ticks with a keyframe, in order.
    pub fn keyframe_ticks(&self) -> Vec<u64> {
        self.chunks.iter().filter(|c| c.kind == ChunkKind::Keyframe).map(|c| c.tick).collect()
    }

    /// The keyframe at `tick` exactly.
    pub fn keyframe(&mut self, tick: u64) -> crate::Result<Keyframe> {
        let e = *self.chunks.iter().find(|c| c.kind == ChunkKind::Keyframe && c.tick == tick).ok_or_else(|| invalid(format!("no keyframe at tick {tick}")))?;
        decode_keyframe(tick, &self.frame(&e)?)
    }

    /// Every recorded checksum as `(tick, checksum)`.
    pub fn checksums(&mut self) -> crate::Result<Vec<(u64, u64)>> {
        let mut out = Vec::new();
        for e in self.of(ChunkKind::Checksum) {
            out.extend(decode_checksums(e.tick, &self.frame(&e)?)?);
        }
        Ok(out)
    }

    /// The stats series for the viewer's charts, in tick order per chunk.
    pub fn stats(&mut self) -> crate::Result<Vec<StatPoint>> {
        let keys: Vec<String> = self.header.stats.iter().map(|s| s.key.clone()).collect();
        let mut out = Vec::new();
        for e in self.of(ChunkKind::Stats) {
            let plain = self.frame(&e)?;
            let mut f = Fields { b: &plain };
            let mut at = e.tick;
            while !f.done() {
                at = at.checked_add(f.varint()?).ok_or_else(damaged)?;
                let key = keys.get(f.varint()? as usize).ok_or_else(damaged)?.clone();
                out.push(StatPoint { tick: at, key, value: f64::from_le_bytes(f.eight()?) });
            }
        }
        Ok(out)
    }

    /// The timeline.
    pub fn events(&mut self) -> crate::Result<Vec<TimelineEvent>> {
        let mut out = Vec::new();
        for e in self.of(ChunkKind::Event) {
            let plain = self.frame(&e)?;
            let mut f = Fields { b: &plain };
            let mut at = e.tick;
            while !f.done() {
                at = at.checked_add(f.varint()?).ok_or_else(damaged)?;
                let kind = std::str::from_utf8(f.sized()?).map_err(|_| damaged())?.to_string();
                let data = serde_json::from_slice(f.sized()?).map_err(|_| damaged())?;
                out.push(TimelineEvent { tick: at, kind, data });
            }
        }
        Ok(out)
    }

    fn of(&self, kind: ChunkKind) -> Vec<Entry> {
        self.chunks.iter().filter(|c| c.kind == kind).copied().collect()
    }

    /// A name for this file in a resumed game's `parent`: its SHA-256. A replay
    /// that came from a server has its id there instead (`ResumeOptions::parent`).
    pub fn id(&mut self) -> crate::Result<String> {
        use sha2::{Digest, Sha256};
        self.input.seek(SeekFrom::Start(0))?;
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = self.input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        Ok(hex::encode(hash.finalize()))
    }
}

// ------------------------------------------------------------------ playing

/// A difference between a recorded checksum and the game's: from this tick on the
/// picture cannot be trusted. Usually a different build, or a game that is not
/// deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desync {
    pub tick: u64,
    pub expected: u64,
    pub actual: u64,
}

/// Apply a tick's records to `game`: seat commands first, in order, then a step.
/// `records` must start at `tick` or later.
pub(crate) fn play_tick<G: ReplayGame + ?Sized>(tick: u64, records: &mut VecDeque<Record>, seats: &mut Option<Seats>, game: &mut G) {
    let mut inputs: Vec<(SeatId, Vec<u8>)> = Vec::new();
    let mut seats_moved = false;
    while records.front().is_some_and(|r| r.tick() == tick) {
        match records.pop_front().expect("just seen") {
            Record::Input { seat, data, .. } => inputs.push((seat, data)),
            Record::Seat { command, .. } => {
                if let Some(s) = seats {
                    // What failed in the game fails here too, and changes nothing.
                    let _ = s.apply(command);
                    s.drain_events();
                    seats_moved = true;
                }
            }
        }
    }
    if seats_moved && let Some(s) = seats {
        game.seats_changed(s.state());
    }
    let list: Vec<SeatInput<'_>> = inputs.iter().map(|(seat, data)| SeatInput { seat: *seat, data }).collect();
    game.step(tick, &list);
}

/// Who takes a seat when a game goes on from a replay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Assignee {
    /// One player, or several (archon mode).
    Players(Vec<ResumePlayer>),
    /// A bot at this level ([`Control::Ai`]).
    Bot {
        level: u16,
    },
    Idle,
}

/// A player taking a seat. As in a [`SeatCommand::Join`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumePlayer {
    pub machine: MachineId,
    pub slot: u8,
    /// See [`Player::account`].
    #[serde(default)]
    pub account: Option<String>,
    /// Their account id on the server, for the new header.
    #[serde(default)]
    pub server_account: Option<i64>,
    pub name: String,
}

/// One seat of a resumed game. A seat without one goes idle if players had it and
/// keeps its bot if it had one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatAssignment {
    pub seat: SeatId,
    pub to: Assignee,
}

/// How to write the game that goes on from a replay.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResumeOptions {
    /// The replay's id on the server, if it has one. Default: [`ReplayReader::id`].
    pub parent: Option<String>,
    pub record: ReplayOptions,
}

/// A game that goes on from a replay.
pub struct Resumed<W: Write> {
    pub tick: u64,
    /// The state at `tick`; the game passed to [`ReplayPlayer::resume`] holds it.
    pub state: Vec<u8>,
    /// The seats with their new players. Start a [`Seats`] from it.
    pub seats: SeatState,
    /// Records the new game, which starts with a keyframe of `state`. Its header
    /// has `parent` set. Keep calling it as in any game.
    pub writer: ReplayWriter<W>,
}

/// Give seats new players. The players of the recording are gone: replays have no
/// names to bring them back with, and nobody chose them.
fn reassign(state: SeatState, assignments: &[SeatAssignment]) -> crate::Result<SeatState> {
    let had_people: Vec<SeatId> = state.seats.iter().filter(|s| s.control.is_human()).map(|s| s.id).collect();
    let old: Vec<u32> = state.players.keys().copied().collect();
    let mut seats = Seats::from_state(state);
    let seat_err = |e: crate::seats::SeatError| invalid(e.to_string());
    for player in old {
        seats.apply(SeatCommand::Leave { player }).map_err(seat_err)?;
    }
    seats.apply(SeatCommand::Resume).map_err(seat_err)?;
    for seat in had_people {
        if !assignments.iter().any(|a| a.seat == seat) {
            seats.apply(SeatCommand::SetIdle { seat }).map_err(seat_err)?;
        }
    }
    for a in assignments {
        match &a.to {
            Assignee::Bot { level } => seats.apply(SeatCommand::SetAi { seat: a.seat, level: *level }).map_err(seat_err)?,
            Assignee::Idle => seats.apply(SeatCommand::SetIdle { seat: a.seat }).map_err(seat_err)?,
            Assignee::Players(list) => {
                if list.is_empty() {
                    return Err(invalid(format!("nobody takes seat {}", a.seat)));
                }
                for (i, p) in list.iter().enumerate() {
                    let player = seats.next_player_id();
                    let seat = if i == 0 { crate::seats::JoinSeat::Seat(a.seat) } else { crate::seats::JoinSeat::Spectate };
                    let join = SeatCommand::Join { machine: p.machine, slot: p.slot, account: p.account.clone(), name: p.name.clone(), seat };
                    seats.apply(join).map_err(seat_err)?;
                    if i > 0 {
                        seats.apply(SeatCommand::Share { player, seat: a.seat }).map_err(seat_err)?;
                    }
                }
            }
        }
    }
    seats.drain_events();
    Ok(seats.snapshot())
}

/// The header of a game that goes on from `parent`. A resumed game is its own
/// game: not the ladder match it branched from, whoever plays it.
fn resumed_header(parent: &ReplayHeader, replay: String, tick: u64, seats: &SeatState, assignments: &[SeatAssignment]) -> ReplayHeader {
    let team = |seat: SeatId| parent.seats.iter().find(|s| s.seat == seat).and_then(|s| s.team);
    let mut header = parent.clone();
    header.started = crate::unix_now();
    header.ranked = false;
    header.match_id = None;
    header.parent = Some(ReplayParent { replay, tick });
    header.seats = seats.seats.iter().map(|s| ReplaySeat { seat: s.id, team: team(s.id), bot: matches!(s.control, Control::Ai { .. }) }).collect();
    header.participants = header.seats.iter().filter(|s| s.bot).map(|s| ReplayParticipant { seat: s.seat, account: None, name: None }).collect();
    for a in assignments {
        if let Assignee::Players(list) = &a.to {
            header.participants.extend(list.iter().map(|p| ReplayParticipant { seat: a.seat, account: p.server_account, name: Some(p.name.clone()) }));
        }
    }
    header
}

/// A replay being watched. It owns where in the file it is; the game passed to
/// each call owns the state.
pub struct ReplayPlayer<R> {
    reader: ReplayReader<R>,
    keyframes: Vec<u64>,
    checksums: BTreeMap<u64, u64>,
    tick: u64,
    started: bool,
    seats: Option<Seats>,
    /// Records of the Inputs chunk at `chunk`, those already played taken out.
    records: VecDeque<Record>,
    chunk: Option<usize>,
    desyncs: BTreeMap<u64, Desync>,
}

impl<R: Read + Seek> ReplayPlayer<R> {
    pub fn new(mut reader: ReplayReader<R>) -> crate::Result<Self> {
        let checksums = reader.checksums()?.into_iter().collect();
        let keyframes = reader.keyframe_ticks();
        let tick = reader.start_tick();
        Ok(ReplayPlayer { reader, keyframes, checksums, tick, started: false, seats: None, records: VecDeque::new(), chunk: None, desyncs: BTreeMap::new() })
    }

    pub fn reader(&mut self) -> &mut ReplayReader<R> {
        &mut self.reader
    }

    pub fn header(&self) -> &ReplayHeader {
        self.reader.header()
    }

    /// The tick the game is at.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn start_tick(&self) -> u64 {
        self.reader.start_tick()
    }

    pub fn end_tick(&self) -> u64 {
        self.reader.end_tick()
    }

    /// The seats at this tick, without names, if the game records them.
    pub fn seats(&self) -> Option<&SeatState> {
        self.seats.as_ref().map(Seats::state)
    }

    /// Every difference found so far, in tick order.
    pub fn desyncs(&self) -> Vec<Desync> {
        self.desyncs.values().copied().collect()
    }

    /// The first difference found.
    pub fn first_desync(&self) -> Option<Desync> {
        self.desyncs.values().next().copied()
    }

    fn compare(&mut self, tick: u64, expected: u64, actual: u64) {
        if expected != actual {
            self.desyncs.entry(tick).or_insert(Desync { tick, expected, actual });
        }
    }

    fn load<G: ReplayGame + ?Sized>(&mut self, game: &mut G, tick: u64) -> crate::Result<()> {
        let k = self.reader.keyframe(tick)?;
        game.restore(&k.state)?;
        self.seats = k.seats.map(Seats::from_state);
        if let Some(s) = &self.seats {
            game.seats_changed(s.state());
        }
        self.tick = tick;
        self.started = true;
        self.records.clear();
        self.chunk = None;
        self.compare(tick, k.checksum, game.checksum());
        Ok(())
    }

    /// Load the first keyframe.
    pub fn start<G: ReplayGame + ?Sized>(&mut self, game: &mut G) -> crate::Result<()> {
        let first = *self.keyframes.first().ok_or_else(|| invalid("this replay has no keyframe"))?;
        self.load(game, first)
    }

    /// Load the Inputs chunk that covers `tick`, unless it is loaded.
    fn records_for(&mut self, tick: u64) -> crate::Result<()> {
        let covers = |e: &Entry| e.kind == ChunkKind::Inputs && e.tick <= tick && tick - e.tick < e.span as u64;
        if self.chunk.is_some_and(|i| covers(&self.reader.chunks[i])) {
            return Ok(());
        }
        let i = self.reader.chunks.iter().position(covers).ok_or_else(|| invalid(format!("the replay has no inputs for tick {tick}")))?;
        let e = self.reader.chunks[i];
        self.records = decode_inputs(e.tick, e.span, &self.reader.frame(&e)?)?;
        self.chunk = Some(i);
        Ok(())
    }

    /// One tick forward. Returns `false` at the end of the replay. A difference
    /// from the recorded checksums does not stop it: see [`ReplayPlayer::desyncs`].
    pub fn step<G: ReplayGame + ?Sized>(&mut self, game: &mut G) -> crate::Result<bool> {
        if !self.started {
            self.start(game)?;
        }
        if self.tick >= self.reader.end_tick() {
            return Ok(false);
        }
        let tick = self.tick;
        self.records_for(tick)?;
        while self.records.front().is_some_and(|r| r.tick() < tick) {
            self.records.pop_front();
        }
        play_tick(tick, &mut self.records, &mut self.seats, game);
        self.tick = tick + 1;
        if let Some(&expected) = self.checksums.get(&self.tick) {
            let actual = game.checksum();
            self.compare(self.tick, expected, actual);
        }
        Ok(true)
    }

    /// Go to `tick`: the nearest earlier keyframe, then forward. Going forward
    /// from where it is needs no keyframe if none is nearer.
    pub fn seek<G: ReplayGame + ?Sized>(&mut self, game: &mut G, tick: u64) -> crate::Result<()> {
        let (first, end) = (self.reader.start_tick(), self.reader.end_tick());
        if tick < first || tick > end {
            return Err(invalid(format!("tick {tick} is not in this replay ({first} to {end})")));
        }
        let key = *self.keyframes.iter().rev().find(|k| **k <= tick).ok_or_else(|| invalid(format!("no keyframe before tick {tick}")))?;
        if !self.started || tick < self.tick || key > self.tick {
            self.load(game, key)?;
        }
        while self.tick < tick {
            if !self.step(game)? {
                return Err(invalid(format!("the replay ends before tick {tick}")));
            }
        }
        Ok(())
    }

    /// Play on from `tick` with other players: go there, give the seats to whoever
    /// `assignments` says, and start recording a new game into `out`, whose header
    /// links to this replay. The new game is not ranked, whatever this one was.
    pub fn resume<G: ReplayGame + ?Sized, W: Write>(
        &mut self,
        game: &mut G,
        tick: u64,
        assignments: &[SeatAssignment],
        out: W,
        options: ResumeOptions,
    ) -> crate::Result<Resumed<W>> {
        self.seek(game, tick)?;
        let state = game.snapshot();
        let recorded = match &self.seats {
            Some(s) => s.snapshot(),
            None => seats_from_header(self.reader.header()),
        };
        let seats = reassign(recorded, assignments)?;
        game.seats_changed(&seats);
        let parent = match options.parent {
            Some(id) => id,
            None => self.reader.id()?,
        };
        let header = resumed_header(self.reader.header(), parent, tick, &seats, assignments);
        let writer = ReplayWriter::start(out, header, options.record, game, Some(&seats))?;
        Ok(Resumed { tick, state, seats, writer })
    }
}

/// Seats for a game that never recorded any: what the header knows.
fn seats_from_header(header: &ReplayHeader) -> SeatState {
    let seats = header
        .seats
        .iter()
        .map(|s| crate::seats::Seat {
            id: s.seat,
            control: if s.bot { Control::Ai { level: 0 } } else { Control::Idle },
            merge: Default::default(),
            last_writer: None,
            reserved: Vec::new(),
            when_idle: if s.bot { crate::seats::WhenIdle::Ai } else { crate::seats::WhenIdle::StandStill },
            ai: Default::default(),
        })
        .collect();
    let next_seat = header.seats.iter().map(|s| s.seat + 1).max().unwrap_or(0);
    SeatState { config: SeatsConfig::default(), seats, players: BTreeMap::new(), pause: Default::default(), next_seat, next_player: 0 }
}

// ------------------------------------------------------------------ launch

/// What the launcher started the game for: `--warpzone-replay <file>`, or
/// `--warpzone-resume <file> --warpzone-tick <n>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayLaunch {
    /// Open the replay viewer on this file.
    Watch { file: PathBuf },
    /// Open the seat screen for this file at this tick, then
    /// [`ReplayPlayer::resume`].
    Resume { file: PathBuf, tick: u64 },
}

impl ReplayLaunch {
    /// From this process's arguments.
    pub fn from_env() -> Option<ReplayLaunch> {
        let args: Vec<String> = std::env::args().collect();
        ReplayLaunch::from_args(&args)
    }

    pub fn from_args<S: AsRef<str>>(args: &[S]) -> Option<ReplayLaunch> {
        let (mut replay, mut resume, mut tick) = (None, None, None);
        let mut it = args.iter().map(|s| s.as_ref());
        while let Some(a) = it.next() {
            let mut value = |flag: &str| match a.strip_prefix(flag) {
                Some("") => it.next().map(String::from),
                Some(v) => v.strip_prefix('=').map(String::from),
                None => None,
            };
            if let Some(v) = value("--warpzone-replay") {
                replay = Some(PathBuf::from(v));
            } else if let Some(v) = value("--warpzone-resume") {
                resume = Some(PathBuf::from(v));
            } else if let Some(v) = value("--warpzone-tick") {
                tick = v.parse::<u64>().ok();
            }
        }
        match (resume, tick, replay) {
            (Some(file), Some(tick), _) => Some(ReplayLaunch::Resume { file, tick }),
            (Some(file), None, replay) => {
                log::warn!("--warpzone-resume {} without a --warpzone-tick", file.display());
                replay.map(|file| ReplayLaunch::Watch { file })
            }
            (None, _, replay) => replay.map(|file| ReplayLaunch::Watch { file }),
        }
    }

    /// The arguments that ask for this: for `warpzone_core::install::launch`.
    pub fn args(&self) -> Vec<String> {
        match self {
            ReplayLaunch::Watch { file } => vec!["--warpzone-replay".into(), file.display().to_string()],
            ReplayLaunch::Resume { file, tick } => vec!["--warpzone-resume".into(), file.display().to_string(), "--warpzone-tick".into(), tick.to_string()],
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::seats::{JoinSeat, SeatsConfig};
    use serde_json::json;
    use std::io::Cursor;

    /// A small deterministic game: every seat has a position, its input moves it,
    /// and a PRNG in the state makes every tick depend on all of them before.
    #[derive(Clone, Debug, PartialEq)]
    pub(crate) struct Toy {
        pub pos: [i64; 4],
        pub rng: u64,
        pub steps: u64,
        /// Breaks determinism at this tick, as a wrong build would.
        pub drift_at: Option<u64>,
    }

    impl Toy {
        pub fn new(seed: u64) -> Toy {
            Toy { pos: [0; 4], rng: seed, steps: 0, drift_at: None }
        }
    }

    impl ReplayGame for Toy {
        fn snapshot(&self) -> Vec<u8> {
            let mut v = Vec::new();
            self.pos.iter().for_each(|p| v.extend_from_slice(&p.to_le_bytes()));
            v.extend_from_slice(&self.rng.to_le_bytes());
            v.extend_from_slice(&self.steps.to_le_bytes());
            v
        }

        fn restore(&mut self, s: &[u8]) -> crate::Result<()> {
            if s.len() != 48 {
                return Err(invalid("not a toy state"));
            }
            let word = |i: usize| i64::from_le_bytes(s[i * 8..i * 8 + 8].try_into().unwrap());
            self.pos = [word(0), word(1), word(2), word(3)];
            self.rng = word(4) as u64;
            self.steps = word(5) as u64;
            Ok(())
        }

        fn step(&mut self, tick: u64, inputs: &[SeatInput<'_>]) {
            assert_eq!(tick, self.steps, "steps come in order");
            self.rng = self.rng.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23) ^ tick;
            for i in inputs {
                self.pos[i.seat as usize % 4] += i.data.iter().map(|b| *b as i64).sum::<i64>() + (self.rng % 3) as i64;
            }
            if self.drift_at == Some(tick) {
                self.rng ^= 1;
            }
            self.steps += 1;
        }

        fn checksum(&self) -> u64 {
            self.snapshot().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3))
        }
    }

    pub(crate) fn header() -> ReplayHeader {
        let seats = (0..4).map(|seat| ReplaySeat { seat, team: Some(seat % 2), bot: seat == 3 }).collect();
        ReplayHeader {
            game: "toy".into(),
            game_version: "1.0.0".into(),
            build: "b1".into(),
            seed: 7,
            tick_rate: 10,
            started: 1_800_000_000,
            seats,
            participants: vec![ReplayParticipant { seat: 0, account: Some(11), name: Some("SecretAda".into()) }],
            stats: stats_schema(&["score"]),
            ..Default::default()
        }
    }

    pub(crate) fn seats() -> Seats {
        let mut s = Seats::new(SeatsConfig::default());
        for _ in 0..3 {
            s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        }
        s.apply(SeatCommand::AddSeat { control: Control::Ai { level: 2 } }).unwrap();
        s.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("primary".into()), name: "SecretAda".into(), seat: JoinSeat::Seat(0) }).unwrap();
        s.drain_events();
        s
    }

    /// Inputs of a tick, the same in every run. Seats pause now and then.
    pub(crate) fn input_of(tick: u64, seat: u32) -> Option<Vec<u8>> {
        (!(tick + seat as u64).is_multiple_of(3)).then(|| vec![(tick % 7) as u8, seat as u8])
    }

    fn opts() -> ReplayOptions {
        ReplayOptions { keyframe_ticks: 50, checksum_ticks: 5, flush_ticks: 10, stream: false }
    }

    pub(crate) fn play_one<W: Write>(w: &mut ReplayWriter<W>, game: &mut Toy, seats: &Seats) {
        let tick = w.tick();
        let inputs: Vec<(u32, Vec<u8>)> = (0..4).filter_map(|s| input_of(tick, s).map(|d| (s, d))).collect();
        for (s, d) in &inputs {
            w.input(*s, d).unwrap();
        }
        let list: Vec<SeatInput<'_>> = inputs.iter().map(|(seat, data)| SeatInput { seat: *seat, data }).collect();
        game.step(tick, &list);
        w.end_tick(game, Some(seats.state())).unwrap();
    }

    /// Record `ticks` ticks; returns the file and the checksum after each tick.
    pub(crate) fn record(ticks: u64) -> (Vec<u8>, Vec<u64>) {
        let (mut game, seats) = (Toy::new(7), seats());
        let mut w = ReplayWriter::start(Vec::new(), header(), opts(), &game, Some(seats.state())).unwrap();
        let mut sums = vec![game.checksum()];
        for t in 0..ticks {
            w.record_stat("score", t as f64 * 1.5).unwrap();
            if t % 40 == 0 {
                w.record_event("kill", &json!({ "by": 0, "unit": "unit.archer", "at": [t, 3] })).unwrap();
            }
            play_one(&mut w, &mut game, &seats);
            sums.push(game.checksum());
        }
        (w.finish().unwrap().out, sums)
    }

    fn player(bytes: Vec<u8>) -> ReplayPlayer<Cursor<Vec<u8>>> {
        ReplayPlayer::new(ReplayReader::from_bytes(bytes).unwrap()).unwrap()
    }

    #[test]
    fn round_trip_gives_the_same_checksums() {
        let (file, sums) = record(137);
        let mut p = player(file);
        assert_eq!(p.header().game, "toy");
        assert_eq!((p.start_tick(), p.end_tick()), (0, 137));
        let mut game = Toy::new(0); // The keyframe replaces whatever it starts from.
        p.start(&mut game).unwrap();
        assert_eq!(game.checksum(), sums[0]);
        while p.step(&mut game).unwrap() {
            assert_eq!(game.checksum(), sums[p.tick() as usize], "tick {}", p.tick());
        }
        assert_eq!(p.tick(), 137);
        assert!(p.desyncs().is_empty());
        assert_eq!(p.reader().keyframe_ticks(), vec![0, 50, 100]);
        assert!(!p.reader().truncated());
        // Checksums every 5 ticks and at every keyframe, each with the right value.
        let recorded = p.reader().checksums().unwrap();
        assert_eq!(recorded.len(), 27);
        assert!(recorded.iter().all(|(t, c)| sums[*t as usize] == *c));
    }

    #[test]
    fn stats_and_events_come_back() {
        let (file, _) = record(95);
        let mut r = ReplayReader::from_bytes(file).unwrap();
        let stats = r.stats().unwrap();
        assert_eq!(stats.len(), 95);
        assert_eq!(stats[10], StatPoint { tick: 10, key: "score".into(), value: 15.0 });
        let events = r.events().unwrap();
        assert_eq!(events.iter().map(|e| e.tick).collect::<Vec<_>>(), vec![0, 40, 80]);
        assert_eq!(events[1].data, json!({ "by": 0, "unit": "unit.archer", "at": [40, 3] }));
        assert_eq!(events[1].kind, "kill");
    }

    /// Cut anywhere, a file reads up to its last whole chunk, and what it reads
    /// is right.
    #[test]
    fn a_cut_file_reads_up_to_its_last_whole_chunk() {
        let (file, sums) = record(120);
        let first = {
            let mut r = file.as_slice();
            replay::read_prefix(&mut r).unwrap();
            file.len() - r.len()
        };
        let mut last_end = 0;
        for cut in (first..file.len()).step_by(7).chain([file.len() - 1]) {
            let Ok(reader) = ReplayReader::from_bytes(file[..cut].to_vec()) else { panic!("cut at {cut}") };
            assert!(reader.truncated() || cut == first || last_end <= reader.end_tick());
            let end = reader.end_tick();
            assert!(end >= last_end, "more file never means less replay");
            last_end = end;
            if end > 0 {
                let mut p = ReplayPlayer::new(reader).unwrap();
                let mut game = Toy::new(0);
                p.seek(&mut game, end).unwrap();
                assert_eq!(game.checksum(), sums[end as usize]);
            }
        }
        assert_eq!(last_end, 120, "the last chunk is only gone when it is cut");
        // Nothing but the header: no game, and no error either.
        let r = ReplayReader::from_bytes(file[..first].to_vec()).unwrap();
        assert_eq!((r.end_tick(), r.truncated()), (0, false));
        // Cut inside the header: not a replay.
        assert!(ReplayReader::from_bytes(file[..first - 1].to_vec()).is_err());
    }

    #[test]
    fn a_tail_of_zeros_or_garbage_is_the_same_as_a_cut() {
        let (file, sums) = record(120);
        for tail in [vec![0u8; 5000], vec![7u8; 16], vec![2u8; 5000]] {
            let mut f = file.clone();
            f.extend_from_slice(&tail);
            let r = ReplayReader::from_bytes(f).unwrap();
            assert!(r.truncated());
            assert_eq!(r.end_tick(), 120);
        }
        // The last chunk's frame is all there by its length, and broken.
        let mut f = file.clone();
        let n = f.len();
        f[n - 12..].fill(0xff);
        let r = ReplayReader::from_bytes(f).unwrap();
        assert!(r.truncated());
        let end = r.end_tick();
        assert!(end > 90 && end <= 120, "{end}");
        let mut p = ReplayPlayer::new(r).unwrap();
        let mut game = Toy::new(0);
        p.seek(&mut game, end).unwrap();
        assert_eq!(game.checksum(), sums[end as usize]);
    }

    #[test]
    fn unknown_chunk_types_are_skipped() {
        let (file, sums) = record(30);
        let at = {
            let mut r = file.as_slice();
            replay::read_prefix(&mut r).unwrap();
            file.len() - r.len()
        };
        let mut unknown = vec![9u8];
        unknown.extend_from_slice(&0u64.to_le_bytes());
        unknown.extend_from_slice(&0u32.to_le_bytes());
        unknown.extend_from_slice(&3u32.to_le_bytes());
        unknown.extend_from_slice(b"new");
        let mut f = file[..at].to_vec();
        f.extend_from_slice(&unknown);
        f.extend_from_slice(&file[at..]);
        let mut p = player(f);
        let mut game = Toy::new(0);
        p.seek(&mut game, 30).unwrap();
        assert_eq!(game.checksum(), sums[30]);
    }

    #[test]
    fn hostile_chunks_cannot_take_all_memory_or_panic() {
        // A claimed length larger than anything allowed.
        let mut h = Vec::new();
        replay::write_prefix(&mut h, &header()).unwrap();
        let mut head = vec![1u8];
        head.extend_from_slice(&0u64.to_le_bytes());
        head.extend_from_slice(&1u32.to_le_bytes());
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        h.extend_from_slice(&head);
        assert!(ReplayReader::from_bytes(h).unwrap().truncated());
        // Broken records are errors, not panics or wild ticks.
        for plain in [vec![0x80u8; 20], vec![0, 1, 200], vec![5, 1, 0], vec![0, 0, 2, b'{', b'}'], vec![0, 0xff, 0xff, 0xff, 0xff, 0x7f, 0]] {
            assert!(decode_inputs(0, 3, &plain).is_err(), "{plain:?}");
        }
        assert!(decode_keyframe(0, &[1, 2, 3]).is_err());
        assert!(decode_checksums(u64::MAX, &[1, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());
        assert!(decode_frame(b"not a frame at all").is_err());
        // Random damage inside a file never panics, wherever it hits.
        let (file, _) = record(60);
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..200 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let mut f = file.clone();
            let at = (x % f.len() as u64) as usize;
            f[at] ^= (x >> 32) as u8 | 1;
            if let Ok(reader) = ReplayReader::from_bytes(f)
                && let Ok(mut p) = ReplayPlayer::new(reader)
            {
                let mut game = Toy::new(0);
                let end = p.end_tick();
                let _ = p.seek(&mut game, end);
            }
        }
    }

    #[test]
    fn seek_lands_on_the_same_state_from_anywhere() {
        let (file, sums) = record(137);
        let mut p = player(file);
        let mut game = Toy::new(0);
        for tick in [137, 3, 50, 49, 51, 100, 0, 136, 99, 137] {
            p.seek(&mut game, tick).unwrap();
            assert_eq!(p.tick(), tick);
            assert_eq!(game.checksum(), sums[tick as usize], "tick {tick}");
        }
        assert!(p.seek(&mut game, 138).is_err());
        assert!(p.desyncs().is_empty());
        // Forward without a nearer keyframe keeps going from here.
        p.seek(&mut game, 60).unwrap();
        let steps = game.steps;
        p.seek(&mut game, 62).unwrap();
        assert_eq!(game.steps, steps + 2);
    }

    fn player_at(machine: MachineId, slot: u8, name: &str, id: i64) -> ResumePlayer {
        ResumePlayer { machine, slot, account: Some(format!("local-{id}")), server_account: Some(id), name: name.into() }
    }

    /// Resuming from a keyframe and going on with the same inputs is the game
    /// that was never interrupted.
    #[test]
    fn resume_equals_an_uninterrupted_run() {
        let (file, sums) = record(200);
        for tick in [100, 123] {
            let mut p = player(file.clone());
            let mut game = Toy::new(0);
            let keep = vec![SeatAssignment { seat: 0, to: Assignee::Players(vec![player_at(0, 0, "NewAda", 11)]) }];
            let mut r = p.resume(&mut game, tick, &keep, Vec::new(), ResumeOptions { parent: Some("ab".repeat(16)), record: opts() }).unwrap();
            assert_eq!((r.tick, r.writer.tick()), (tick, tick));
            assert_eq!(game.checksum(), sums[tick as usize]);
            let mut other = Toy::new(0);
            other.restore(&r.state).unwrap();
            assert_eq!(other.checksum(), sums[tick as usize], "the state it returns is that state");
            let seats = Seats::from_state(r.seats.clone());
            for t in tick..200 {
                play_one(&mut r.writer, &mut game, &seats);
                assert_eq!(game.checksum(), sums[t as usize + 1], "tick {}", t + 1);
            }
            // The new file stands on its own: it plays without its parent.
            let f = r.writer.finish().unwrap();
            assert_eq!(f.duration_ticks, 200 - tick);
            let mut q = player(f.out);
            assert_eq!(q.start_tick(), tick);
            let mut replayed = Toy::new(1);
            q.seek(&mut replayed, 200).unwrap();
            assert_eq!(replayed.checksum(), sums[200]);
            assert!(q.desyncs().is_empty());
            assert_eq!(q.header().parent, Some(ReplayParent { replay: "ab".repeat(16), tick }));
        }
    }

    #[test]
    fn resume_gives_seats_to_any_players_or_bots() {
        let (file, _) = record(120);
        let mut p = player(file.clone());
        let mut game = Toy::new(0);
        let assignments = vec![
            SeatAssignment { seat: 0, to: Assignee::Bot { level: 5 } },
            SeatAssignment { seat: 1, to: Assignee::Players(vec![player_at(0, 0, "Mia", 21), player_at(1, 0, "Tom", 22)]) },
            SeatAssignment { seat: 3, to: Assignee::Players(vec![player_at(0, 1, "Lea", 23)]) },
        ];
        let r = p.resume(&mut game, 75, &assignments, Vec::new(), ResumeOptions::default()).unwrap();
        let s = Seats::from_state(r.seats.clone());
        assert_eq!(s.seat(0).unwrap().control, Control::Ai { level: 5 }, "a player's seat goes to a bot");
        assert_eq!(s.seat(1).unwrap().control.players().len(), 2, "archon mode");
        assert_eq!(s.seat(2).unwrap().control, Control::Idle);
        assert!(s.seat(3).unwrap().control.is_human(), "a bot's seat goes to a player");
        let names: Vec<&str> = s.players().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Mia", "Tom", "Lea"], "the recording's own player is gone");
        assert!(!s.paused());
        assert_eq!(s.player_at(0, 1).unwrap().account.as_deref(), Some("local-23"));
        // The header of the new game says all that, and that it branched off.
        let h = r.writer.header();
        let sha = player(file).reader().id().unwrap();
        assert_eq!(h.parent, Some(ReplayParent { replay: sha, tick: 75 }));
        h.validate().unwrap();
        assert_eq!(
            h.seats.iter().map(|s| (s.seat, s.bot, s.team)).collect::<Vec<_>>(),
            vec![(0, true, Some(0)), (1, false, Some(1)), (2, false, Some(0)), (3, false, Some(1))]
        );
        assert_eq!(h.participants.len(), 4);
        assert!(h.participants.iter().any(|p| p.seat == 3 && p.account == Some(23) && p.name.as_deref() == Some("Lea")));
        assert!(!h.participants.iter().any(|p| p.name.as_deref() == Some("SecretAda")));

        // A bad assignment is refused and writes nothing.
        let mut p = player(record(20).0);
        let mut game = Toy::new(0);
        let twice = vec![
            SeatAssignment { seat: 0, to: Assignee::Players(vec![player_at(0, 0, "Mia", 21)]) },
            SeatAssignment { seat: 1, to: Assignee::Players(vec![player_at(0, 0, "Mia", 21)]) },
        ];
        assert!(p.resume(&mut game, 10, &twice, Vec::new(), ResumeOptions::default()).is_err());
        let nobody = vec![SeatAssignment { seat: 9, to: Assignee::Bot { level: 1 } }];
        assert!(p.resume(&mut game, 10, &nobody, Vec::new(), ResumeOptions::default()).is_err());
    }

    #[test]
    fn a_resumed_ranked_game_is_not_ranked() {
        let (mut game, seats) = (Toy::new(7), seats());
        let h = ReplayHeader { ranked: true, match_id: Some("aa11".into()), ..header() };
        let mut w = ReplayWriter::start(Vec::new(), h, opts(), &game, Some(seats.state())).unwrap();
        for _ in 0..20 {
            play_one(&mut w, &mut game, &seats);
        }
        let mut p = player(w.finish().unwrap().out);
        let a = vec![SeatAssignment { seat: 0, to: Assignee::Bot { level: 0 } }];
        let r = p.resume(&mut Toy::new(0), 10, &a, Vec::new(), ResumeOptions::default()).unwrap();
        assert!(!r.writer.header().ranked);
        assert_eq!(r.writer.header().match_id, None);
    }

    #[test]
    fn a_game_that_does_not_replay_the_same_is_reported() {
        let (file, sums) = record(137);
        let mut p = player(file.clone());
        let mut game = Toy::new(0);
        game.drift_at = Some(62);
        while p.step(&mut game).unwrap() {}
        let first = p.first_desync().expect("found");
        assert_eq!(first.tick, 65, "the first checksum after tick 62");
        assert_eq!(first.expected, sums[65]);
        assert_ne!(first.actual, sums[65]);
        assert!(p.desyncs().len() > 5, "and it stays different");
        // Not when stepped back to a good keyframe and played right.
        let mut good = Toy::new(0);
        let mut q = player(file);
        q.seek(&mut good, 137).unwrap();
        assert!(q.first_desync().is_none());
        // A keyframe the game cannot reproduce is caught as well.
        let mut wrong = player(record(20).0);
        struct Broken(Toy);
        impl ReplayGame for Broken {
            fn snapshot(&self) -> Vec<u8> {
                self.0.snapshot()
            }
            fn restore(&mut self, s: &[u8]) -> crate::Result<()> {
                self.0.restore(s)
            }
            fn step(&mut self, t: u64, i: &[SeatInput<'_>]) {
                self.0.step(t, i)
            }
            fn checksum(&self) -> u64 {
                self.0.checksum() ^ 1
            }
        }
        wrong.start(&mut Broken(Toy::new(0))).unwrap();
        assert_eq!(wrong.first_desync().unwrap().tick, 0);
    }

    /// Unpacks a whole file, chunk by chunk.
    pub(crate) fn plain_chunks(mut r: &[u8]) -> Vec<Vec<u8>> {
        replay::read_prefix(&mut r).unwrap();
        let mut out = Vec::new();
        while !r.is_empty() {
            let (_, _, _, len) = parse_head(r).unwrap();
            let frame = &r[CHUNK_HEAD_BYTES..CHUNK_HEAD_BYTES + len as usize];
            out.push(decode_frame(frame).unwrap());
            r = &r[CHUNK_HEAD_BYTES + len as usize..];
        }
        out
    }

    #[test]
    fn names_stay_out_of_chunks() {
        let (mut game, mut seats) = (Toy::new(7), seats());
        let mut w = ReplayWriter::start(Vec::new(), header(), opts(), &game, Some(seats.state())).unwrap();
        // Everything that can carry a name goes through the writer.
        let join = SeatCommand::Join { machine: 1, slot: 0, account: Some("secret-account".into()), name: "SecretMia".into(), seat: JoinSeat::Seat(1) };
        w.seat_command(&join).unwrap();
        seats.apply(join).unwrap();
        let rename = SeatCommand::SetAccount { player: 0, account: Some("secret-account".into()), name: "SecretNew".into() };
        w.seat_command(&rename).unwrap();
        seats.apply(rename).unwrap();
        for _ in 0..120 {
            play_one(&mut w, &mut game, &seats);
        }
        assert!(seats.state().players.values().any(|p| p.name == "SecretMia"), "the live game has them");
        let file = w.finish().unwrap().out;
        for chunk in plain_chunks(&file) {
            assert!(!chunk.windows(6).any(|w| w == b"Secret"), "{}", String::from_utf8_lossy(&chunk));
            assert!(!chunk.windows(14).any(|w| w == b"secret-account"));
        }
        // The header has them, which is the one place the server can strip.
        let mut p = player(file.clone());
        assert_eq!(p.header().participants[0].name.as_deref(), Some("SecretAda"));
        let mut out = Vec::new();
        replay::rewrite_header(&mut file.as_slice(), &mut out, |h| h.participants.clear()).unwrap();
        assert!(!out.windows(6).any(|w| w == b"Secret"));
        // Seat commands still work in the replay, without names.
        let mut g = Toy::new(0);
        p.seek(&mut g, 5).unwrap();
        let s = p.seats().unwrap();
        assert_eq!(s.players.len(), 2);
        assert!(s.players.values().all(|p| p.name.is_empty() && p.account.is_none()));
        assert_eq!(s.seats[1].control.players().len(), 1);
        assert!(p.desyncs().is_empty());
    }

    /// What the kit cannot clean, it at least notices.
    #[test]
    fn a_name_in_the_games_own_bytes_is_noticed() {
        let (mut game, seats) = (Toy::new(7), seats());
        let mut w = ReplayWriter::start(Vec::new(), header(), opts(), &game, Some(seats.state())).unwrap();
        play_one(&mut w, &mut game, &seats);
        w.flush().unwrap();
        assert!(!w.leaked_name());
        w.input(0, b"said by SecretAda").unwrap();
        play_one(&mut w, &mut game, &seats);
        w.flush().unwrap();
        assert!(w.leaked_name());
    }

    #[test]
    fn events_refuse_free_text_and_names() {
        let game = Toy::new(7);
        let mut w = ReplayWriter::start(Vec::new(), header(), opts(), &game, None).unwrap();
        w.record_event("kill", &json!({ "seat": 2, "unit": "unit.knight", "ok": true, "n": null })).unwrap();
        assert!(w.record_event("Free Kind", &json!(1)).is_err());
        assert!(w.record_event("chat", &json!({ "text": "gg well played" })).is_err(), "free text");
        assert!(w.record_event("kill", &json!({ "by": "SecretAda" })).is_err(), "a participant's name");
        assert!(w.record_event("kill", &json!({ "by": ["secretada"] })).is_err(), "in any spelling, at any depth");
        assert!(w.record_event("kill", &json!({ "Name With Spaces": 1 })).is_err(), "keys too");
        assert!(w.record_event("kill", &json!(["x".repeat(65)])).is_err());
        assert!(w.record_stat("undeclared", 1.0).is_err());
        assert!(w.record_stat("score", f64::NAN).is_err());
        assert!(w.input(0, &vec![0; MAX_INPUT_BYTES + 1]).is_err());
    }

    #[test]
    fn a_header_the_server_would_refuse_is_refused_here() {
        let game = Toy::new(7);
        let bad = ReplayHeader { build: "not a build".into(), ..header() };
        assert!(ReplayWriter::start(Vec::new(), bad, opts(), &game, None).is_err());
    }

    #[test]
    fn header_seats_come_from_the_seat_model() {
        let (seats_, people) = seats_for_header(seats().state(), |p| (p.name == "SecretAda").then_some(11));
        assert_eq!(seats_.iter().map(|s| s.bot).collect::<Vec<_>>(), vec![false, false, false, true]);
        assert_eq!(
            people,
            vec![ReplayParticipant { seat: 0, account: Some(11), name: Some("SecretAda".into()) }, ReplayParticipant { seat: 3, account: None, name: None }]
        );
    }

    #[test]
    fn files_on_disk_work_like_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/game.wzreplay");
        let (mut game, seats) = (Toy::new(7), seats());
        let mut w = ReplayWriter::create(&path, header(), opts(), &game, Some(seats.state())).unwrap();
        for _ in 0..25 {
            play_one(&mut w, &mut game, &seats);
        }
        // Readable while it is being written, up to the last chunk: a crash now
        // loses less than a chunk of ticks.
        assert_eq!(ReplayReader::open(&path).unwrap().end_tick(), 20);
        w.finish().unwrap();
        let r = ReplayReader::open(&path).unwrap();
        assert_eq!(r.duration_ticks(), 25);
    }

    #[test]
    fn the_game_s_own_ending_and_wzreplay_are_both_listed() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["a.wzreplay", "b.wuselreplay", "c.wuselsave", "d.txt"] {
            std::fs::write(dir.path().join(f), b"x").unwrap();
        }
        std::fs::create_dir(dir.path().join("e.wzreplay")).unwrap();
        let names = |ext: &str| {
            let mut v: Vec<String> = files_ending(dir.path(), ext).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        assert_eq!(names("wuselreplay"), ["a.wzreplay", "b.wuselreplay"]);
        assert_eq!(names(EXTENSION), ["a.wzreplay"]);
        assert!(set_extension(".wuselreplay").is_err() && set_extension("Wusel Replay").is_err());
        assert_eq!(extension(), EXTENSION);
    }

    #[test]
    fn launch_arguments() {
        let args = |a: &[&str]| ReplayLaunch::from_args(a);
        assert_eq!(args(&["game"]), None);
        assert_eq!(args(&["game", "--warpzone-replay", "a b.wzreplay"]), Some(ReplayLaunch::Watch { file: "a b.wzreplay".into() }));
        assert_eq!(args(&["game", "--warpzone-replay=x"]), Some(ReplayLaunch::Watch { file: "x".into() }));
        let r = ReplayLaunch::Resume { file: "x".into(), tick: 900 };
        assert_eq!(args(&["game", "--warpzone-resume", "x", "--warpzone-tick", "900"]), Some(r.clone()));
        assert_eq!(args(&["game", "--warpzone-tick=900", "--warpzone-resume=x"]), Some(r.clone()));
        assert_eq!(args(&["game", "--warpzone-resume", "x"]), None, "no tick");
        assert_eq!(args(&["game", "--warpzone-resume", "x", "--warpzone-tick", "soon"]), None);
        assert_eq!(args(&["game", "--warpzone-replayed", "x"]), None);
        // What `args` makes is what the game reads.
        let mut line = vec!["game".to_string()];
        line.extend(r.args());
        assert_eq!(ReplayLaunch::from_args(&line), Some(r));
    }
}
