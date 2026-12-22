//! Spectators: the live game, some time behind.
//!
//! What goes to a spectator is a replay as it is being written: the bytes of a
//! `.wzreplay` file, from a keyframe on, over the reliable peer channel
//! [`SPECTATOR_CHANNEL`] (direct or relayed, like any peer traffic). A spectator
//! loads the keyframe and simulates forward, so spectating needs the same
//! determinism as replays, and games without it mark `spectators = false`.
//!
//! * [`SpectatorFeed`] runs on the host, next to the game's
//!   [`ReplayWriter`](crate::replay::ReplayWriter). It only ever reads what the
//!   writer gives it: nothing a spectator does can reach the simulation, and a
//!   slow spectator only falls behind. It paces itself on game ticks and on what
//!   each peer has not acknowledged, so that players' traffic is not squeezed.
//! * [`SpectatorReceiver`] runs on the spectator's machine.
//!
//! **The delay is in game time**: a chunk goes out once the game is
//! `spectator_delay_s` past the *last* tick the chunk covers, and that holds for
//! the keyframe a late joiner starts from too. Game time stops while the game
//! pauses, so the delay never gets shorter than it says. The server only publishes
//! the delay: the stream is the host's, and [`SpectatorFeed::new`] holds ranked
//! games to [`RANKED_SPECTATOR_DELAY`] on its own.
//!
//! ```no_run
//! # use warpzone_kit::replay::*; use warpzone_kit::spectate::*;
//! # fn demo(mut writer: ReplayWriter<std::fs::File>, client: &mut warpzone_kit::core::client::Client, delay_s: u32) {
//! // Host, with `ReplayOptions::stream` on:
//! let mut feed = SpectatorFeed::new(writer.header(), delay_s);
//! // every frame:
//! while let Some(e) = client.next_event() {
//!     feed.on_event(&e);
//! }
//! feed.push(writer.take_stream());
//! feed.pump(writer.tick(), client);
//! # }
//! ```

use crate::replay::{
    CHUNK_HEAD_BYTES, ChunkKind, Desync, MAX_FRAME_BYTES, Record, ReplayGame, StreamChunk, decode_checksums, decode_inputs, decode_keyframe, parse_head,
    play_tick,
};
use crate::seats::{SeatState, Seats};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use warpzone_core::client::{Client, Event};
use warpzone_core::net::PeerId;
use warpzone_protocol::MAX_DATAGRAM;
use warpzone_protocol::api::RANKED_SPECTATOR_DELAY;
use warpzone_protocol::replay::{self, ReplayHeader};

pub use warpzone_core::client::SPECTATOR_CHANNEL;

/// What the whole stream may use of the host's uplink by default, all spectators
/// together: below a relay channel's usual 2000 kbit/s. Inputs are far below this;
/// a keyframe takes a moment.
pub const DEFAULT_BYTES_PER_SECOND: u64 = 128 * 1024;
/// Reliable messages a spectator may have outstanding before it gets more.
pub const MAX_BACKLOG: usize = 128;
/// A spectator this far behind the newest keyframe it could have skips to it.
const MAX_LAG_BYTES: usize = 8 * 1024 * 1024;

/// How the feed reaches spectators. [`Client`] is one.
pub trait SpectatorLink {
    /// Messages to `peer` not acknowledged yet; `None` if it is gone.
    fn backlog(&self, peer: PeerId) -> Option<usize>;
    /// Queue a reliable message of at most [`MAX_DATAGRAM`] bytes.
    fn send(&mut self, peer: PeerId, data: &[u8]) -> bool;
}

impl SpectatorLink for Client {
    fn backlog(&self, peer: PeerId) -> Option<usize> {
        self.peer_backlog(peer)
    }

    fn send(&mut self, peer: PeerId, data: &[u8]) -> bool {
        Client::send(self, peer, SPECTATOR_CHANNEL, data, true)
    }
}

struct Viewer {
    /// The next chunk by its number; `None` until it has a place to start.
    next: Option<u64>,
    /// What is on its way: bytes and how far they got.
    sending: Option<(Arc<Vec<u8>>, usize)>,
    /// Only a keyframe to start from is sent; the rest would be wasted.
    has_keyframe: bool,
}

/// The host's end of the stream.
pub struct SpectatorFeed {
    prefix: Arc<Vec<u8>>,
    tick_rate: u64,
    delay_ticks: u64,
    /// The least this game may be delayed by, seconds.
    least_delay_s: u32,
    /// Chunks from the newest one a spectator can start at on.
    log: VecDeque<StreamChunk>,
    /// The number of `log[0]`.
    first: u64,
    viewers: BTreeMap<PeerId, Viewer>,
    turn: usize,
    per_tick: u64,
    budget: u64,
    last_tick: Option<u64>,
}

impl SpectatorFeed {
    /// `header`: the recording's (who played stays out of the stream). `delay_s`:
    /// the room's `spectator_delay_s`. A ranked header keeps at least
    /// [`RANKED_SPECTATOR_DELAY`], whatever the room says.
    pub fn new(header: &ReplayHeader, delay_s: u32) -> SpectatorFeed {
        let mut public = header.clone();
        public.participants.clear();
        let mut prefix = Vec::new();
        replay::write_prefix(&mut prefix, &public).expect("a header smaller than the one the writer took");
        let tick_rate = header.tick_rate.max(1) as u64;
        let least_delay_s = if header.ranked { RANKED_SPECTATOR_DELAY } else { 0 };
        let mut feed = SpectatorFeed {
            prefix: Arc::new(prefix),
            tick_rate,
            delay_ticks: 0,
            least_delay_s,
            log: VecDeque::new(),
            first: 0,
            viewers: BTreeMap::new(),
            turn: 0,
            per_tick: 0,
            budget: 0,
            last_tick: None,
        };
        feed.set_delay_s(delay_s);
        feed.set_bytes_per_second(DEFAULT_BYTES_PER_SECOND);
        feed
    }

    /// A new delay, from now on (`Event::RoomUpdated`).
    pub fn set_delay_s(&mut self, delay_s: u32) {
        self.delay_ticks = delay_s.max(self.least_delay_s) as u64 * self.tick_rate;
    }

    pub fn delay_ticks(&self) -> u64 {
        self.delay_ticks
    }

    /// The most the stream may send per second of game time, all spectators
    /// together.
    pub fn set_bytes_per_second(&mut self, bytes: u64) {
        self.per_tick = (bytes / self.tick_rate).max(1);
        self.budget = bytes;
    }

    /// Follow spectators coming and going. Everything else is ignored.
    pub fn on_event(&mut self, e: &Event) {
        match e {
            Event::SpectatorJoined { peer, .. } => self.add(*peer),
            Event::SpectatorLeft { peer, .. } => self.remove(*peer),
            _ => {}
        }
    }

    pub fn add(&mut self, peer: PeerId) {
        self.viewers.insert(peer, Viewer { next: None, sending: Some((self.prefix.clone(), 0)), has_keyframe: false });
    }

    pub fn remove(&mut self, peer: PeerId) {
        self.viewers.remove(&peer);
    }

    /// How many are watching.
    pub fn spectators(&self) -> usize {
        self.viewers.len()
    }

    /// New chunks from [`crate::replay::ReplayWriter::take_stream`]. A spectator
    /// simulates, so it has no use for stats and timeline.
    pub fn push(&mut self, chunks: impl IntoIterator<Item = StreamChunk>) {
        self.log.extend(chunks.into_iter().filter(|c| !matches!(c.kind, ChunkKind::Stats | ChunkKind::Event)));
    }

    fn released(&self, c: &StreamChunk, now: u64) -> bool {
        c.end().saturating_add(self.delay_ticks) <= now
    }

    /// The newest keyframe a spectator may have by now, by its chunk number.
    fn start_point(&self, now: u64) -> Option<u64> {
        let i = self.log.iter().rposition(|c| c.kind == ChunkKind::Keyframe && self.released(c, now))?;
        Some(self.first + i as u64)
    }

    /// Forget what nobody can need any more. Everybody at the start point or past
    /// it has what they need; who is behind it finishes, unless that is too far.
    fn trim(&mut self, now: u64) {
        let Some(start) = self.start_point(now) else { return };
        let mut keep = start;
        for v in self.viewers.values_mut() {
            let Some(n) = v.next.filter(|n| *n < start) else { continue };
            let behind: usize = self.log.range((n - self.first) as usize..(start - self.first) as usize).map(|c| c.bytes.len()).sum();
            if behind > MAX_LAG_BYTES {
                v.next = Some(start);
                v.has_keyframe = false;
            } else {
                keep = keep.min(n);
            }
        }
        while self.first < keep {
            self.log.pop_front();
            self.first += 1;
        }
    }

    /// The next chunk `peer` may have.
    fn next_chunk(&mut self, peer: PeerId, now: u64) -> Option<Arc<Vec<u8>>> {
        let start = if self.viewers.get(&peer)?.next.is_none() { self.start_point(now) } else { None };
        let delay = self.delay_ticks;
        let v = self.viewers.get_mut(&peer)?;
        v.next = v.next.or(start);
        let mut n = v.next?;
        loop {
            let i = usize::try_from(n.checked_sub(self.first)?).ok()?;
            let c = self.log.get(i)?;
            if c.end().saturating_add(delay) > now {
                v.next = Some(n);
                return None;
            }
            n += 1;
            if c.kind == ChunkKind::Keyframe && v.has_keyframe {
                continue;
            }
            v.has_keyframe = true;
            v.next = Some(n);
            return Some(c.bytes.clone());
        }
    }

    /// Send one datagram to `peer`, if it can have one.
    fn send_one(&mut self, peer: PeerId, now: u64, link: &mut dyn SpectatorLink) -> Option<u64> {
        if link.backlog(peer).is_none_or(|b| b >= MAX_BACKLOG) {
            return None;
        }
        if self.viewers.get(&peer)?.sending.is_none() {
            let bytes = self.next_chunk(peer, now)?;
            self.viewers.get_mut(&peer)?.sending = Some((bytes, 0));
        }
        let v = self.viewers.get_mut(&peer)?;
        let (bytes, at) = v.sending.as_mut()?;
        let n = (bytes.len() - *at).min(MAX_DATAGRAM);
        if !link.send(peer, &bytes[*at..*at + n]) {
            return None;
        }
        *at += n;
        if *at == bytes.len() {
            v.sending = None;
        }
        Some(n as u64)
    }

    /// Send what spectators may have at game tick `now`, within the budget. Call
    /// it every frame. It never blocks and only touches the link.
    pub fn pump(&mut self, now: u64, link: &mut dyn SpectatorLink) {
        let ticks = self.last_tick.map_or(0, |t| now.saturating_sub(t));
        self.last_tick = Some(now);
        self.budget = self.budget.saturating_add(ticks.saturating_mul(self.per_tick)).min(self.per_tick.saturating_mul(self.tick_rate));
        self.trim(now);
        let peers: Vec<PeerId> = self.viewers.keys().copied().collect();
        let mut idle = 0;
        while self.budget > 0 && idle < peers.len() {
            let peer = peers[self.turn % peers.len()];
            self.turn = self.turn.wrapping_add(1);
            match self.send_one(peer, now, link) {
                Some(n) => {
                    self.budget = self.budget.saturating_sub(n);
                    idle = 0;
                }
                None => idle += 1,
            }
        }
    }
}

struct Incoming {
    kind: ChunkKind,
    tick: u64,
    span: u32,
    plain: Vec<u8>,
}

/// The spectator's end of the stream. Feed it what arrives on
/// [`SPECTATOR_CHANNEL`], and step a game of the same build with
/// [`SpectatorReceiver::advance`].
#[derive(Default)]
pub struct SpectatorReceiver {
    buf: Vec<u8>,
    header: Option<ReplayHeader>,
    chunks: VecDeque<Incoming>,
    checksums: BTreeMap<u64, u64>,
    tick: Option<u64>,
    covered: u64,
    records: VecDeque<Record>,
    seats: Option<Seats>,
    desyncs: Vec<Desync>,
}

impl SpectatorReceiver {
    pub fn new() -> SpectatorReceiver {
        SpectatorReceiver::default()
    }

    /// Bytes of the stream, as they came. An error means it cannot be followed
    /// any more: another program on the other end, or a damaged stream.
    pub fn receive(&mut self, data: &[u8]) -> crate::Result<()> {
        self.buf.extend_from_slice(data);
        if self.header.is_none() {
            if self.buf.len() < replay::PREFIX_BYTES {
                return Ok(());
            }
            let n = u32::from_le_bytes(self.buf[12..16].try_into().expect("four bytes"));
            if n > replay::MAX_HEADER_BYTES {
                return Err(replay::ReplayError::HeaderTooLarge(n as u64).into());
            }
            let whole = replay::PREFIX_BYTES + n as usize;
            if self.buf.len() < whole {
                return Ok(());
            }
            self.header = Some(replay::read_prefix(&mut &self.buf[..whole])?);
            self.buf.drain(..whole);
        }
        let mut at = 0;
        while let Some((byte, tick, span, len)) = parse_head(&self.buf[at..]) {
            if byte == 0 || len > MAX_FRAME_BYTES {
                return Err(crate::Error::Other("the spectator stream is damaged".into()));
            }
            let end = at + CHUNK_HEAD_BYTES + len as usize;
            if self.buf.len() < end {
                break;
            }
            let frame = &self.buf[at + CHUNK_HEAD_BYTES..end];
            match crate::replay::chunk_kind(byte) {
                Some(ChunkKind::Checksum) => self.checksums.extend(decode_checksums(tick, &crate::replay::decode_frame(frame)?)?),
                Some(kind) => self.chunks.push_back(Incoming { kind, tick, span, plain: crate::replay::decode_frame(frame)? }),
                None => {}
            }
            at = end;
        }
        self.buf.drain(..at);
        Ok(())
    }

    /// The recording's header, without who played.
    pub fn header(&self) -> Option<&ReplayHeader> {
        self.header.as_ref()
    }

    /// The tick the game is at, once a keyframe is loaded.
    pub fn tick(&self) -> Option<u64> {
        self.tick
    }

    /// The tick the game could go to with what has arrived.
    pub fn available_tick(&self) -> Option<u64> {
        let queued = self.chunks.iter().filter(|c| c.kind == ChunkKind::Inputs).map(|c| c.tick + c.span as u64).max();
        queued.or(self.tick.map(|t| t.max(self.covered)))
    }

    /// The seats at this tick, without names, if the game records them.
    pub fn seats(&self) -> Option<&SeatState> {
        self.seats.as_ref().map(Seats::state)
    }

    /// Where the game differed from what the host's had.
    pub fn desyncs(&self) -> &[Desync] {
        &self.desyncs
    }

    fn compare<G: ReplayGame + ?Sized>(&mut self, tick: u64, game: &G) {
        if let Some(expected) = self.checksums.remove(&tick) {
            let actual = game.checksum();
            if expected != actual {
                self.desyncs.push(Desync { tick, expected, actual });
            }
        }
        self.checksums = self.checksums.split_off(&tick);
    }

    fn take(&mut self, c: Incoming, game: &mut (impl ReplayGame + ?Sized)) -> crate::Result<()> {
        match c.kind {
            ChunkKind::Keyframe => {
                let k = decode_keyframe(c.tick, &c.plain)?;
                // The first one, or the host skipped ahead for a slow connection.
                if self.tick.is_none_or(|t| k.tick > t) {
                    game.restore(&k.state)?;
                    self.seats = k.seats.map(Seats::from_state);
                    if let Some(s) = &self.seats {
                        game.seats_changed(s.state());
                    }
                    self.tick = Some(k.tick);
                    self.covered = k.tick;
                    self.records.clear();
                    if k.checksum != game.checksum() {
                        self.desyncs.push(Desync { tick: k.tick, expected: k.checksum, actual: game.checksum() });
                    }
                }
            }
            ChunkKind::Inputs => {
                let end = c.tick + c.span as u64;
                // Before the start, or past a gap only a keyframe can close.
                if let Some(t) = self.tick
                    && end > t
                    && c.tick <= t
                {
                    self.records = decode_inputs(c.tick, c.span, &c.plain)?;
                    while self.records.front().is_some_and(|r| record_tick(r) < t) {
                        self.records.pop_front();
                    }
                    self.covered = end;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Simulate up to `max_ticks` ticks of what has arrived: the keyframe first, if
    /// it is here. Returns how many. Give it what the game's speed allows: one
    /// tick per tick to stay at the delay, more to catch up after joining.
    pub fn advance<G: ReplayGame + ?Sized>(&mut self, game: &mut G, max_ticks: u64) -> crate::Result<u64> {
        let mut done = 0;
        while done < max_ticks {
            match self.tick {
                Some(t) if t < self.covered => {
                    play_tick(t, &mut self.records, &mut self.seats, game);
                    self.tick = Some(t + 1);
                    self.compare(t + 1, game);
                    done += 1;
                }
                _ => {
                    let Some(c) = self.chunks.pop_front() else { break };
                    self.take(c, game)?;
                }
            }
        }
        Ok(done)
    }
}

fn record_tick(r: &Record) -> u64 {
    match r {
        Record::Input { tick, .. } | Record::Seat { tick, .. } => *tick,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::tests::{Toy, header, input_of, play_one, seats};
    use crate::replay::{ReplayOptions, ReplayWriter, SeatInput};
    use std::collections::HashMap;

    /// A link that delivers at once, unless told a peer is slow.
    #[derive(Default)]
    struct Wire {
        got: HashMap<PeerId, Vec<Vec<u8>>>,
        stuck: HashMap<PeerId, usize>,
        sent: usize,
    }

    impl SpectatorLink for Wire {
        fn backlog(&self, peer: PeerId) -> Option<usize> {
            Some(self.stuck.get(&peer).copied().unwrap_or(0))
        }

        fn send(&mut self, peer: PeerId, data: &[u8]) -> bool {
            assert!(data.len() <= MAX_DATAGRAM, "a datagram of {} bytes", data.len());
            self.sent += data.len();
            self.got.entry(peer).or_default().push(data.to_vec());
            true
        }
    }

    impl Wire {
        fn deliver(&mut self, peer: PeerId, r: &mut SpectatorReceiver) {
            for d in self.got.remove(&peer).unwrap_or_default() {
                r.receive(&d).unwrap();
            }
        }
    }

    const OPTS: ReplayOptions = ReplayOptions { keyframe_ticks: 50, checksum_ticks: 5, flush_ticks: 10, stream: true };

    struct Host {
        game: Toy,
        seats: Seats,
        writer: ReplayWriter<Vec<u8>>,
        feed: SpectatorFeed,
        sums: Vec<u64>,
    }

    /// Delay of 3 s at 10 ticks a second.
    fn host(h: ReplayHeader, delay_s: u32) -> Host {
        let (game, seats) = (Toy::new(7), seats());
        let writer = ReplayWriter::start(Vec::new(), h, OPTS, &game, Some(seats.state())).unwrap();
        let feed = SpectatorFeed::new(writer.header(), delay_s);
        let sums = vec![game.checksum()];
        Host { game, seats, writer, feed, sums }
    }

    impl Host {
        fn run(&mut self, ticks: u64, wire: &mut Wire) {
            for _ in 0..ticks {
                play_one(&mut self.writer, &mut self.game, &self.seats);
                self.sums.push(self.game.checksum());
                self.feed.push(self.writer.take_stream());
                self.feed.pump(self.writer.tick(), wire);
            }
        }
    }

    #[test]
    fn spectators_see_the_game_only_after_the_delay() {
        let mut h = host(header(), 3);
        let mut wire = Wire::default();
        h.feed.add(1);
        let mut r = SpectatorReceiver::new();
        let mut watched = Toy::new(0);
        for _ in 0..300 {
            h.run(1, &mut wire);
            wire.deliver(1, &mut r);
            r.advance(&mut watched, 100).unwrap();
            let now = h.writer.tick();
            if let Some(t) = r.tick() {
                assert!(t + 30 <= now, "the spectator is at tick {t} and the game at {now}");
                assert_eq!(watched.checksum(), h.sums[t as usize], "tick {t}");
            }
        }
        // Not further behind than the delay and a chunk.
        assert!(r.tick().unwrap() + 30 + 10 >= 300, "{:?}", r.tick());
        assert!(r.desyncs().is_empty());
        assert_eq!(r.header().unwrap().game, "toy");
        assert!(r.header().unwrap().participants.is_empty(), "who played stays out of the stream");
    }

    #[test]
    fn nothing_comes_before_the_delay_is_over() {
        let mut h = host(header(), 3);
        let mut wire = Wire::default();
        h.feed.add(1);
        // Tick 29: not even the first keyframe, which is of tick 0.
        h.run(29, &mut wire);
        let mut r = SpectatorReceiver::new();
        wire.deliver(1, &mut r);
        assert!(r.header().is_some(), "the header is no secret");
        r.advance(&mut Toy::new(0), 100).unwrap();
        assert_eq!(r.tick(), None);
        h.run(1, &mut wire);
        wire.deliver(1, &mut r);
        r.advance(&mut Toy::new(0), 100).unwrap();
        assert_eq!(r.tick(), Some(0));
    }

    /// A late joiner starts from a keyframe old enough, not the newest one.
    #[test]
    fn a_late_joiner_gets_a_delayed_keyframe() {
        let mut h = host(header(), 3);
        let mut wire = Wire::default();
        h.run(120, &mut wire);
        h.feed.add(2);
        h.run(1, &mut wire);
        let mut r = SpectatorReceiver::new();
        wire.deliver(2, &mut r);
        let mut watched = Toy::new(0);
        r.advance(&mut watched, 1).unwrap();
        // Keyframes are at 0, 50, 100; at tick 121 with 30 of delay the newest it
        // may have is 50, however new the game is. One tick was stepped after it.
        assert_eq!(watched.steps, 51);
        assert!(r.available_tick().unwrap() + 30 <= 121);
        for _ in 0..100 {
            h.run(1, &mut wire);
            wire.deliver(2, &mut r);
            r.advance(&mut watched, 100).unwrap();
            let t = r.tick().unwrap();
            assert!(t + 30 <= h.writer.tick());
            assert_eq!(watched.checksum(), h.sums[t as usize]);
        }
        // Older keyframes are forgotten: the feed does not grow with the game.
        let kept: usize = h.feed.log.iter().filter(|c| c.kind == ChunkKind::Keyframe).count();
        assert!(kept <= 2, "{kept}");
    }

    /// The game runs the same with or without anybody watching, or a stream that
    /// goes nowhere.
    #[test]
    fn the_players_game_is_not_affected() {
        let mut alone = Toy::new(7);
        for t in 0..200 {
            let inputs: Vec<(u32, Vec<u8>)> = (0..4).filter_map(|s| input_of(t, s).map(|d| (s, d))).collect();
            let list: Vec<SeatInput<'_>> = inputs.iter().map(|(seat, data)| SeatInput { seat: *seat, data }).collect();
            alone.step(t, &list);
        }
        let mut h = host(header(), 0);
        let mut wire = Wire::default();
        wire.stuck.insert(9, usize::MAX);
        h.feed.add(1);
        h.feed.add(9);
        h.run(100, &mut wire);
        h.feed.remove(1);
        h.run(100, &mut wire);
        assert_eq!(h.game, alone);
    }

    #[test]
    fn a_slow_spectator_is_not_sent_more_than_it_takes() {
        let mut h = host(header(), 0);
        let mut wire = Wire::default();
        wire.stuck.insert(1, MAX_BACKLOG);
        h.feed.add(1);
        h.feed.add(2);
        h.run(20, &mut wire);
        assert!(!wire.got.contains_key(&1), "backlogged");
        assert!(wire.got.contains_key(&2), "the other one does not wait for it");
        // It catches up once it can.
        wire.stuck.clear();
        h.run(1, &mut wire);
        let mut r = SpectatorReceiver::new();
        wire.deliver(1, &mut r);
        let mut watched = Toy::new(0);
        r.advance(&mut watched, 100).unwrap();
        assert!(r.tick().unwrap() >= 20);
        assert_eq!(watched.checksum(), h.sums[r.tick().unwrap() as usize]);
    }

    #[test]
    fn the_stream_stays_within_its_budget() {
        let mut h = host(header(), 0);
        let mut wire = Wire::default();
        h.feed.set_bytes_per_second(5_000);
        for p in 1..=8 {
            h.feed.add(p);
        }
        h.run(100, &mut wire);
        // Ten seconds of game time at 5000 bytes, plus the full second it starts with.
        assert!(wire.sent <= 55_000 + MAX_DATAGRAM, "{}", wire.sent);
        assert!(wire.sent > 0);
    }

    /// A spectator too far behind skips ahead to a keyframe, and stays right.
    #[test]
    fn a_spectator_far_behind_skips_ahead() {
        let mut h = host(header(), 0);
        let mut wire = Wire::default();
        h.feed.add(1);
        let mut r = SpectatorReceiver::new();
        let mut watched = Toy::new(0);
        h.run(30, &mut wire);
        wire.deliver(1, &mut r);
        r.advance(&mut watched, 1000).unwrap();
        let before = r.tick().unwrap();
        // Skip it by hand: what `trim` does past `MAX_LAG_BYTES`.
        wire.stuck.insert(1, usize::MAX);
        h.run(100, &mut wire);
        let start = h.feed.start_point(h.writer.tick()).unwrap();
        let v = h.feed.viewers.get_mut(&1).unwrap();
        v.next = Some(start);
        v.has_keyframe = false;
        wire.stuck.clear();
        h.run(1, &mut wire);
        wire.deliver(1, &mut r);
        r.advance(&mut watched, 1000).unwrap();
        let t = r.tick().unwrap();
        assert!(t > before + 50, "{t}");
        assert_eq!(watched.checksum(), h.sums[t as usize]);
        assert!(r.desyncs().is_empty());
    }

    #[test]
    fn ranked_games_keep_their_delay_whatever_the_room_says() {
        let ranked = ReplayHeader { ranked: true, match_id: Some("aa11".into()), ..header() };
        let mut f = SpectatorFeed::new(&ranked, 0);
        assert_eq!(f.delay_ticks(), RANKED_SPECTATOR_DELAY as u64 * 10);
        f.set_delay_s(5);
        assert_eq!(f.delay_ticks(), RANKED_SPECTATOR_DELAY as u64 * 10);
        f.set_delay_s(300);
        assert_eq!(f.delay_ticks(), 3000);
        assert_eq!(SpectatorFeed::new(&header(), 0).delay_ticks(), 0);
    }

    #[test]
    fn a_desync_is_reported_and_a_bad_stream_refused() {
        let mut h = host(header(), 0);
        let mut wire = Wire::default();
        h.feed.add(1);
        h.run(40, &mut wire);
        let mut r = SpectatorReceiver::new();
        wire.deliver(1, &mut r);
        let mut watched = Toy::new(0);
        watched.drift_at = Some(12);
        r.advance(&mut watched, 1000).unwrap();
        assert_eq!(r.desyncs()[0].tick, 15);
        let mut r = SpectatorReceiver::new();
        assert!(r.receive(b"NOTAREPLAY......").is_err());
        let mut r = SpectatorReceiver::new();
        let mut prefix = Vec::new();
        replay::write_prefix(&mut prefix, &header()).unwrap();
        r.receive(&prefix).unwrap();
        assert!(r.receive(&[0u8; 40]).is_err());
    }

    #[test]
    fn spectators_come_and_go_through_events() {
        let mut f = SpectatorFeed::new(&header(), 0);
        f.on_event(&Event::SpectatorJoined { peer: 4, account: 1, username: "a".into() });
        assert_eq!(f.spectators(), 1);
        f.on_event(&Event::PeerConnected { peer: 4, relayed: false });
        f.on_event(&Event::SpectatorLeft { peer: 4, account: 1 });
        assert_eq!(f.spectators(), 0);
    }
}
