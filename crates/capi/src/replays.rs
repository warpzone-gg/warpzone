//! `wz_replay_*`, `wz_spectator_*` and `wz_i18n_*` (`include/warpzone.h`, sections
//! "replays", "spectators" and "languages"): `warpzone_kit::{replay, spectate,
//! i18n}` for C. The game is a [`WzReplayGame`] of callbacks, which run on the
//! caller's thread, inside these functions and nowhere else.

use crate::kit::{WzSeats, args};
use crate::local::{json_out, need, text_out};
use crate::{WzClient, copy_out, s, set_error};
use serde_json::{Value, json};
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs::File;
use warpzone_kit::i18n::{self, Arg};
use warpzone_kit::replay::{ReplayGame, ReplayLaunch, ReplayOptions, ReplayPlayer, ReplayReader, ReplayWriter, ResumeOptions, SeatAssignment, SeatInput};
use warpzone_kit::seats::{SeatCommand, SeatState};
use warpzone_kit::spectate::{SpectatorFeed, SpectatorReceiver};

/// One seat's input, as `step` gets it.
#[repr(C)]
pub struct WzReplayInput {
    pub seat: u32,
    pub data: *const u8,
    pub len: usize,
}

/// A game: `warpzone_kit::replay::ReplayGame` as callbacks.
#[repr(C)]
pub struct WzReplayGame {
    pub user: *mut c_void,
    pub snapshot: Option<unsafe extern "C" fn(user: *mut c_void, buf: *mut u8, cap: usize) -> usize>,
    pub restore: Option<unsafe extern "C" fn(user: *mut c_void, state: *const u8, len: usize) -> c_int>,
    pub step: Option<unsafe extern "C" fn(user: *mut c_void, tick: u64, inputs: *const WzReplayInput, n: usize)>,
    pub checksum: Option<unsafe extern "C" fn(user: *mut c_void) -> u64>,
    pub seats_changed: Option<unsafe extern "C" fn(user: *mut c_void, seats_json: *const c_char)>,
}

/// A checked `WzReplayGame`.
struct CGame<'a>(&'a WzReplayGame);

fn game<'a>(p: *const WzReplayGame) -> Option<CGame<'a>> {
    let g = unsafe { p.as_ref() }?;
    if g.snapshot.is_some() && g.restore.is_some() && g.step.is_some() && g.checksum.is_some() {
        Some(CGame(g))
    } else {
        set_error("wz_replay_game needs snapshot, restore, step and checksum");
        None
    }
}

impl ReplayGame for CGame<'_> {
    fn snapshot(&self) -> Vec<u8> {
        let f = self.0.snapshot.expect("checked");
        let n = unsafe { f(self.0.user, std::ptr::null_mut(), 0) };
        let mut buf = vec![0u8; n];
        let written = unsafe { f(self.0.user, buf.as_mut_ptr(), n) };
        buf.truncate(written.min(n));
        buf
    }

    fn restore(&mut self, state: &[u8]) -> warpzone_kit::Result<()> {
        match unsafe { self.0.restore.expect("checked")(self.0.user, state.as_ptr(), state.len()) } {
            0 => Ok(()),
            _ => Err(warpzone_kit::Error::Other("the game refused this state".into())),
        }
    }

    fn step(&mut self, tick: u64, inputs: &[SeatInput<'_>]) {
        let list: Vec<WzReplayInput> = inputs.iter().map(|i| WzReplayInput { seat: i.seat, data: i.data.as_ptr(), len: i.data.len() }).collect();
        unsafe { self.0.step.expect("checked")(self.0.user, tick, list.as_ptr(), list.len()) };
    }

    fn checksum(&self) -> u64 {
        unsafe { self.0.checksum.expect("checked")(self.0.user) }
    }

    fn seats_changed(&mut self, seats: &SeatState) {
        if let Some(f) = self.0.seats_changed
            && let Ok(json) = CString::new(serde_json::to_string(seats).unwrap_or_default())
        {
            unsafe { f(self.0.user, json.as_ptr()) };
        }
    }
}

fn int<T>(r: warpzone_kit::Result<T>) -> c_int {
    match r {
        Ok(_) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

fn out<T: serde::Serialize>(r: warpzone_kit::Result<T>) -> *mut c_char {
    json_out(r.map_err(|e| warpzone_core::Error::Other(e.to_string())))
}

fn parse<T: serde::de::DeserializeOwned + Default>(json: *const c_char, what: &str) -> Result<T, ()> {
    match unsafe { s(json) } {
        None => Ok(T::default()),
        Some(t) => serde_json::from_str(t).map_err(|e| set_error(format!("{what}: {e}"))),
    }
}

// ---------------------------------------------------------------- writing

pub struct WzReplayWriter {
    inner: ReplayWriter<File>,
    /// The seats after a resume.
    seats: Option<SeatState>,
}

fn seat_state<'a>(seats: *const WzSeats) -> Option<&'a SeatState> {
    unsafe { seats.as_ref() }.map(|s| s.seats.state())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_create(
    path: *const c_char,
    header_json: *const c_char,
    options_json: *const c_char,
    g: *const WzReplayGame,
    seats: *const WzSeats,
) -> *mut WzReplayWriter {
    let (Some(path), Some(g)) = (unsafe { s(path) }, game(g)) else {
        set_error("path and game are required");
        return std::ptr::null_mut();
    };
    let header = match unsafe { s(header_json) }.map(serde_json::from_str) {
        Some(Ok(h)) => h,
        Some(Err(e)) => {
            set_error(format!("header: {e}"));
            return std::ptr::null_mut();
        }
        None => {
            set_error("header_json is required");
            return std::ptr::null_mut();
        }
    };
    let Ok(options) = parse::<ReplayOptions>(options_json, "options") else { return std::ptr::null_mut() };
    match ReplayWriter::create(std::path::Path::new(path), header, options, &g, seat_state(seats)) {
        Ok(inner) => Box::into_raw(Box::new(WzReplayWriter { inner, seats: None })),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

macro_rules! writer {
    ($w:expr, $err:expr) => {
        match unsafe { $w.as_mut() } {
            Some(w) => w,
            None => {
                set_error("no replay writer");
                return $err;
            }
        }
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_input(w: *mut WzReplayWriter, seat: u32, data: *const c_void, len: usize) -> c_int {
    let w = writer!(w, -1);
    let bytes = if data.is_null() || len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data as *const u8, len) } };
    int(w.inner.input(seat, bytes))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_seat_command(w: *mut WzReplayWriter, command_json: *const c_char) -> c_int {
    let w = writer!(w, -1);
    match unsafe { s(command_json) }.map(serde_json::from_str::<SeatCommand>) {
        Some(Ok(c)) => int(w.inner.seat_command(&c)),
        _ => {
            set_error("command_json is not a seat command");
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_stat(w: *mut WzReplayWriter, key: *const c_char, value: f64) -> c_int {
    let w = writer!(w, -1);
    match unsafe { s(key) } {
        Some(k) => int(w.inner.record_stat(k, value)),
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_event(w: *mut WzReplayWriter, kind: *const c_char, json: *const c_char) -> c_int {
    let w = writer!(w, -1);
    let Some(kind) = (unsafe { s(kind) }) else { return -1 };
    match unsafe { s(json) }.map(serde_json::from_str::<Value>).unwrap_or(Ok(Value::Null)) {
        Ok(v) => int(w.inner.record_event(kind, &v)),
        Err(e) => {
            set_error(format!("event: {e}"));
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_end_tick(w: *mut WzReplayWriter, g: *const WzReplayGame, seats: *const WzSeats) -> c_int {
    let w = writer!(w, -1);
    let Some(g) = game(g) else { return -1 };
    int(w.inner.end_tick(&g, seat_state(seats)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_tick(w: *mut WzReplayWriter) -> u64 {
    writer!(w, 0).inner.tick()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_seats(w: *mut WzReplayWriter) -> *mut c_char {
    let w = writer!(w, std::ptr::null_mut());
    out(Ok(&w.seats))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_writer_finish(w: *mut WzReplayWriter) -> *mut c_char {
    if w.is_null() {
        return std::ptr::null_mut();
    }
    let w = unsafe { Box::from_raw(w) };
    out(w.inner.finish().map(|f| json!({ "end_tick": f.end_tick, "duration_ticks": f.duration_ticks })))
}

// ---------------------------------------------------------------- reading

pub struct WzReplay(ReplayPlayer<File>);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_open(path: *const c_char) -> *mut WzReplay {
    let opened = need(path, "path")
        .map_err(|e| warpzone_kit::Error::Other(e.to_string()))
        .and_then(|p| ReplayReader::open(std::path::Path::new(p)))
        .and_then(ReplayPlayer::new);
    match opened {
        Ok(p) => Box::into_raw(Box::new(WzReplay(p))),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_close(r: *mut WzReplay) {
    if !r.is_null() {
        drop(unsafe { Box::from_raw(r) });
    }
}

macro_rules! replay {
    ($r:expr, $err:expr) => {
        match unsafe { $r.as_mut() } {
            Some(r) => &mut r.0,
            None => {
                set_error("no replay");
                return $err;
            }
        }
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_header(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    out(Ok(p.header()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_info(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    let v = json!({
        "start_tick": p.start_tick(),
        "end_tick": p.end_tick(),
        "truncated": p.reader().truncated(),
        "keyframes": p.reader().keyframe_ticks(),
        "duration_ticks": p.reader().duration_ticks(),
    });
    text_out(v.to_string())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_stats(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    out(p.reader().stats())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_events(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    out(p.reader().events())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_start(r: *mut WzReplay, g: *const WzReplayGame) -> c_int {
    let p = replay!(r, -1);
    let Some(mut g) = game(g) else { return -1 };
    int(p.start(&mut g))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_step(r: *mut WzReplay, g: *const WzReplayGame) -> c_int {
    let p = replay!(r, -1);
    let Some(mut g) = game(g) else { return -1 };
    match p.step(&mut g) {
        Ok(more) => more as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_seek(r: *mut WzReplay, g: *const WzReplayGame, tick: u64) -> c_int {
    let p = replay!(r, -1);
    let Some(mut g) = game(g) else { return -1 };
    int(p.seek(&mut g, tick))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_tick(r: *mut WzReplay) -> u64 {
    replay!(r, 0).tick()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_seats(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    out(Ok(p.seats()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_desyncs(r: *mut WzReplay) -> *mut c_char {
    let p = replay!(r, std::ptr::null_mut());
    out(Ok(p.desyncs()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_resume(
    r: *mut WzReplay,
    g: *const WzReplayGame,
    tick: u64,
    assignments_json: *const c_char,
    path: *const c_char,
    options_json: *const c_char,
) -> *mut WzReplayWriter {
    let p = replay!(r, std::ptr::null_mut());
    let (Some(mut g), Some(path)) = (game(g), unsafe { s(path) }) else {
        set_error("game and path are required");
        return std::ptr::null_mut();
    };
    let Ok(assignments) = parse::<Vec<SeatAssignment>>(assignments_json, "assignments") else { return std::ptr::null_mut() };
    let Ok(options) = parse::<ResumeOptions>(options_json, "options") else { return std::ptr::null_mut() };
    let resumed = File::create(path).map_err(warpzone_kit::Error::from).and_then(|f| p.resume(&mut g, tick, &assignments, f, options));
    match resumed {
        Ok(r) => Box::into_raw(Box::new(WzReplayWriter { inner: r.writer, seats: Some(r.seats) })),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_replay_launch_json(argc: c_int, argv: *const *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let l = ReplayLaunch::from_args(&unsafe { args(argc, argv) });
    copy_out(&serde_json::to_string(&l).unwrap_or_default(), buf, cap)
}

// ---------------------------------------------------------------- spectators

pub struct WzSpectatorFeed(SpectatorFeed);
pub struct WzSpectatorReceiver(SpectatorReceiver);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_new(w: *mut WzReplayWriter, delay_s: u32) -> *mut WzSpectatorFeed {
    let w = writer!(w, std::ptr::null_mut());
    Box::into_raw(Box::new(WzSpectatorFeed(SpectatorFeed::new(w.inner.header(), delay_s))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_free(f: *mut WzSpectatorFeed) {
    if !f.is_null() {
        drop(unsafe { Box::from_raw(f) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_add(f: *mut WzSpectatorFeed, peer: u32) {
    if let Some(f) = unsafe { f.as_mut() } {
        f.0.add(peer);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_remove(f: *mut WzSpectatorFeed, peer: u32) {
    if let Some(f) = unsafe { f.as_mut() } {
        f.0.remove(peer);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_set_delay(f: *mut WzSpectatorFeed, delay_s: u32) {
    if let Some(f) = unsafe { f.as_mut() } {
        f.0.set_delay_s(delay_s);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_feed_pump(f: *mut WzSpectatorFeed, w: *mut WzReplayWriter, c: *mut WzClient) {
    let (Some(f), Some(w), Some(c)) = (unsafe { f.as_mut() }, unsafe { w.as_mut() }, unsafe { c.as_mut() }) else { return };
    f.0.push(w.inner.take_stream());
    f.0.pump(w.inner.tick(), &mut c.inner);
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_spectator_receiver_new() -> *mut WzSpectatorReceiver {
    Box::into_raw(Box::new(WzSpectatorReceiver(SpectatorReceiver::new())))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_receiver_free(r: *mut WzSpectatorReceiver) {
    if !r.is_null() {
        drop(unsafe { Box::from_raw(r) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_receive(r: *mut WzSpectatorReceiver, data: *const c_void, len: usize) -> c_int {
    let Some(r) = (unsafe { r.as_mut() }) else { return -1 };
    let bytes = if data.is_null() || len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data as *const u8, len) } };
    int(r.0.receive(bytes))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_advance(r: *mut WzSpectatorReceiver, g: *const WzReplayGame, max_ticks: u64) -> i64 {
    let Some(r) = (unsafe { r.as_mut() }) else { return -1 };
    let Some(mut g) = game(g) else { return -1 };
    match r.0.advance(&mut g, max_ticks) {
        Ok(n) => n as i64,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_tick(r: *mut WzSpectatorReceiver) -> i64 {
    unsafe { r.as_ref() }.and_then(|r| r.0.tick()).map_or(-1, |t| t as i64)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_spectator_desyncs(r: *mut WzSpectatorReceiver) -> *mut c_char {
    match unsafe { r.as_ref() } {
        Some(r) => out(Ok(r.0.desyncs())),
        None => std::ptr::null_mut(),
    }
}

// ---------------------------------------------------------------- languages

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_i18n_text(key: *const c_char, args_json: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let Some(key) = (unsafe { s(key) }) else { return 0 };
    let list = crate::social::fluent_args(unsafe { s(args_json) }).unwrap_or_else(|e| {
        set_error(e);
        Vec::new()
    });
    let args: Vec<(&str, Arg<'_>)> = list
        .iter()
        .filter_map(|(k, v)| match v {
            Value::String(t) => Some((k.as_str(), Arg::Text(t))),
            Value::Number(n) => Some((k.as_str(), Arg::Number(n.as_f64()?))),
            _ => None,
        })
        .collect();
    copy_out(&i18n::format(key, &args), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_i18n_add_catalog(lang: *const c_char, ftl: *const c_char) -> c_int {
    let (Some(lang), Some(ftl)) = (unsafe { s(lang) }, unsafe { s(ftl) }) else {
        set_error("lang and ftl are required");
        return -1;
    };
    int(i18n::add_catalog(lang, ftl))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_i18n_add_dir(dir: *const c_char) -> c_int {
    let Some(dir) = (unsafe { s(dir) }) else { return -1 };
    match i18n::add_catalog_dir(std::path::Path::new(dir)) {
        Ok(n) => n as c_int,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_i18n_language(buf: *mut c_char, cap: usize) -> usize {
    copy_out(&i18n::language(), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_i18n_set_language(tag: *const c_char) {
    if let Some(t) = unsafe { s(tag) } {
        i18n::set_language(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::wz_string_free;
    use std::ffi::CStr;

    /// A game in the style of C: plain data and callbacks.
    #[derive(Default)]
    struct Pos {
        x: [u64; 2],
        ticks: u64,
        seats_seen: u32,
    }

    unsafe extern "C" fn snapshot(user: *mut c_void, buf: *mut u8, cap: usize) -> usize {
        let g = unsafe { &*(user as *const Pos) };
        if !buf.is_null() && cap >= 24 {
            let words = [g.x[0], g.x[1], g.ticks];
            unsafe { std::ptr::copy_nonoverlapping(words.as_ptr() as *const u8, buf, 24) };
        }
        24
    }

    unsafe extern "C" fn restore(user: *mut c_void, state: *const u8, len: usize) -> c_int {
        if len != 24 {
            return -1;
        }
        let g = unsafe { &mut *(user as *mut Pos) };
        let mut words = [0u64; 3];
        unsafe { std::ptr::copy_nonoverlapping(state, words.as_mut_ptr() as *mut u8, 24) };
        (g.x, g.ticks) = ([words[0], words[1]], words[2]);
        0
    }

    unsafe extern "C" fn step(user: *mut c_void, tick: u64, inputs: *const WzReplayInput, n: usize) {
        let g = unsafe { &mut *(user as *mut Pos) };
        assert_eq!(tick, g.ticks);
        for i in unsafe { std::slice::from_raw_parts(inputs, n) } {
            let d = unsafe { std::slice::from_raw_parts(i.data, i.len) };
            g.x[i.seat as usize] = g.x[i.seat as usize].wrapping_mul(31).wrapping_add(d[0] as u64);
        }
        g.ticks += 1;
    }

    unsafe extern "C" fn checksum(user: *mut c_void) -> u64 {
        let g = unsafe { &*(user as *const Pos) };
        g.x[0] ^ g.x[1].rotate_left(21) ^ g.ticks.rotate_left(42)
    }

    unsafe extern "C" fn seats_changed(user: *mut c_void, json: *const c_char) {
        let g = unsafe { &mut *(user as *mut Pos) };
        assert!(!unsafe { CStr::from_ptr(json) }.to_bytes().is_empty());
        g.seats_seen += 1;
    }

    fn game_of(p: &mut Pos) -> WzReplayGame {
        WzReplayGame {
            user: p as *mut Pos as *mut c_void,
            snapshot: Some(snapshot),
            restore: Some(restore),
            step: Some(step),
            checksum: Some(checksum),
            seats_changed: Some(seats_changed),
        }
    }

    fn c(t: &str) -> CString {
        CString::new(t).unwrap()
    }

    fn taken(p: *mut c_char) -> String {
        assert!(!p.is_null(), "{}", unsafe { CStr::from_ptr(crate::wz_last_error()) }.to_string_lossy());
        let t = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { wz_string_free(p) };
        t
    }

    const HEADER: &str = r#"{"game":"c-game","game_version":"1.0","build":"b","seed":1,"tick_rate":10,"started":100,
        "seats":[{"seat":0},{"seat":1,"bot":true}],"participants":[{"seat":0,"account":5,"name":"Ada"}],"stats":[{"key":"score"}]}"#;

    /// Record from C, read it back, jump around, and play on from the middle.
    #[test]
    fn replay_round_trip_through_callbacks() {
        let dir = tempfile::tempdir().unwrap();
        let path = c(dir.path().join("a.wzreplay").to_str().unwrap());
        let branch = c(dir.path().join("b.wzreplay").to_str().unwrap());
        let mut live = Pos::default();
        let g = game_of(&mut live);
        let opts = c(r#"{"keyframe_ticks":20,"checksum_ticks":5,"flush_ticks":5}"#);
        let w = unsafe { wz_replay_writer_create(path.as_ptr(), c(HEADER).as_ptr(), opts.as_ptr(), &g, std::ptr::null()) };
        assert!(!w.is_null(), "{}", unsafe { CStr::from_ptr(crate::wz_last_error()) }.to_string_lossy());
        let mut sums = vec![unsafe { checksum(g.user) }];
        for t in 0..60u64 {
            let d = [t as u8 + 1];
            unsafe {
                assert_eq!(wz_replay_writer_tick(w), t);
                assert_eq!(wz_replay_writer_input(w, 0, d.as_ptr() as *const c_void, 1), 0);
                assert_eq!(wz_replay_writer_stat(w, c("score").as_ptr(), t as f64), 0);
                let list = [WzReplayInput { seat: 0, data: d.as_ptr(), len: 1 }];
                step(g.user, t, list.as_ptr(), 1);
                assert_eq!(wz_replay_writer_end_tick(w, &g, std::ptr::null()), 0);
            }
            sums.push(unsafe { checksum(g.user) });
        }
        unsafe {
            assert_eq!(wz_replay_writer_event(w, c("goal").as_ptr(), c(r#"{"seat":0}"#).as_ptr()), 0);
            assert_eq!(wz_replay_writer_event(w, c("chat").as_ptr(), c(r#"{"text":"free text"}"#).as_ptr()), -1, "no free text");
            assert_eq!(wz_replay_writer_stat(w, c("nope").as_ptr(), 1.0), -1);
        }
        let done: Value = serde_json::from_str(&taken(unsafe { wz_replay_writer_finish(w) })).unwrap();
        assert_eq!(done["duration_ticks"], 60);

        let r = unsafe { wz_replay_open(path.as_ptr()) };
        assert!(!r.is_null());
        let info: Value = serde_json::from_str(&taken(unsafe { wz_replay_info(r) })).unwrap();
        assert_eq!((info["end_tick"].as_u64(), info["truncated"].as_bool()), (Some(60), Some(false)));
        assert_eq!(info["keyframes"], json!([0, 20, 40, 60]));
        assert!(taken(unsafe { wz_replay_header(r) }).contains("c-game"));
        assert_eq!(serde_json::from_str::<Value>(&taken(unsafe { wz_replay_stats(r) })).unwrap().as_array().unwrap().len(), 60);
        assert_eq!(serde_json::from_str::<Value>(&taken(unsafe { wz_replay_events(r) })).unwrap()[0]["kind"], "goal");
        let mut watched = Pos::default();
        let g2 = game_of(&mut watched);
        unsafe {
            assert_eq!(wz_replay_start(r, &g2), 0);
            loop {
                match wz_replay_step(r, &g2) {
                    1 => assert_eq!(checksum(g2.user), sums[wz_replay_tick(r) as usize]),
                    0 => break,
                    _ => panic!("step failed"),
                }
            }
            assert_eq!(wz_replay_tick(r), 60);
            assert_eq!(wz_replay_seek(r, &g2, 33), 0);
            assert_eq!(checksum(g2.user), sums[33]);
            assert_eq!(wz_replay_seek(r, &g2, 99), -1);
        }
        assert_eq!(taken(unsafe { wz_replay_desyncs(r) }), "[]");

        // Play on from tick 33 with a bot on seat 0 and a person on seat 1.
        let a = c(r#"[{"seat":0,"to":{"bot":{"level":2}}},{"seat":1,"to":{"players":[{"machine":0,"slot":0,"server_account":5,"name":"Mia"}]}}]"#);
        let w2 = unsafe { wz_replay_resume(r, &g2, 33, a.as_ptr(), branch.as_ptr(), std::ptr::null()) };
        assert!(!w2.is_null(), "{}", unsafe { CStr::from_ptr(crate::wz_last_error()) }.to_string_lossy());
        assert_eq!(unsafe { wz_replay_writer_tick(w2) }, 33);
        let seats: Value = serde_json::from_str(&taken(unsafe { wz_replay_writer_seats(w2) })).unwrap();
        assert_eq!(seats["seats"][0]["control"], json!({ "ai": { "level": 2 } }));
        assert_eq!(seats["players"]["0"]["name"], "Mia");
        taken(unsafe { wz_replay_writer_finish(w2) });
        unsafe { wz_replay_close(r) };
        let r2 = unsafe { wz_replay_open(branch.as_ptr()) };
        let h: Value = serde_json::from_str(&taken(unsafe { wz_replay_header(r2) })).unwrap();
        assert_eq!(h["parent"]["tick"], 33);
        assert_eq!(h["seats"][0]["bot"], true);
        unsafe { wz_replay_close(r2) };

        // A cut file opens and says so.
        let bytes = std::fs::read(path.to_str().unwrap()).unwrap();
        std::fs::write(path.to_str().unwrap(), &bytes[..bytes.len() - 3]).unwrap();
        let r3 = unsafe { wz_replay_open(path.as_ptr()) };
        let info: Value = serde_json::from_str(&taken(unsafe { wz_replay_info(r3) })).unwrap();
        assert_eq!(info["truncated"], true);
        unsafe { wz_replay_close(r3) };
    }

    #[test]
    fn a_game_with_missing_callbacks_is_refused() {
        let g = WzReplayGame { user: std::ptr::null_mut(), snapshot: None, restore: None, step: None, checksum: None, seats_changed: None };
        let w = unsafe { wz_replay_writer_create(c("/nonexistent/x").as_ptr(), c(HEADER).as_ptr(), std::ptr::null(), &g, std::ptr::null()) };
        assert!(w.is_null());
    }

    #[test]
    fn launch_arguments_from_c() {
        let a: Vec<CString> = ["game", "--warpzone-resume", "x.wzreplay", "--warpzone-tick", "9"].iter().map(|s| c(s)).collect();
        let p: Vec<*const c_char> = a.iter().map(|c| c.as_ptr()).collect();
        let mut buf = [0 as c_char; 200];
        unsafe { wz_replay_launch_json(p.len() as c_int, p.as_ptr(), buf.as_mut_ptr(), 200) };
        let t = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned();
        assert_eq!(serde_json::from_str::<Value>(&t).unwrap(), json!({ "resume": { "file": "x.wzreplay", "tick": 9 } }));
    }

    #[test]
    fn spectators_from_c() {
        let dir = tempfile::tempdir().unwrap();
        let path = c(dir.path().join("s.wzreplay").to_str().unwrap());
        let mut live = Pos::default();
        let g = game_of(&mut live);
        let opts = c(r#"{"keyframe_ticks":20,"flush_ticks":5,"stream":true}"#);
        let w = unsafe { wz_replay_writer_create(path.as_ptr(), c(HEADER).as_ptr(), opts.as_ptr(), &g, std::ptr::null()) };
        for t in 0..10u64 {
            let d = [t as u8 + 1];
            let list = [WzReplayInput { seat: 0, data: d.as_ptr(), len: 1 }];
            unsafe {
                wz_replay_writer_input(w, 0, d.as_ptr() as *const c_void, 1);
                step(g.user, t, list.as_ptr(), 1);
                wz_replay_writer_end_tick(w, &g, std::ptr::null());
            }
        }
        // The file on disk is what a stream looks like: feed it in pieces.
        let file = std::fs::read(path.to_str().unwrap()).unwrap();
        let r = wz_spectator_receiver_new();
        let mut watched = Pos::default();
        let g2 = game_of(&mut watched);
        unsafe {
            assert_eq!(wz_spectator_tick(r), -1);
            for piece in file.chunks(1100) {
                assert_eq!(wz_spectator_receive(r, piece.as_ptr() as *const c_void, piece.len()), 0);
            }
            assert_eq!(wz_spectator_advance(r, &g2, 100), 10);
            assert_eq!(wz_spectator_tick(r), 10);
            assert_eq!(checksum(g2.user), checksum(g.user));
            assert_eq!(taken(wz_spectator_desyncs(r)), "[]");
            wz_spectator_receiver_free(r);
            let feed = wz_spectator_feed_new(w, 120);
            wz_spectator_feed_add(feed, 3);
            wz_spectator_feed_remove(feed, 3);
            wz_spectator_feed_set_delay(feed, 5);
            wz_spectator_feed_free(feed);
        }
        taken(unsafe { wz_replay_writer_finish(w) });
    }

    fn text_of(key: &str, args: Option<&str>) -> String {
        let (key, args) = (c(key), args.map(c));
        let a = args.as_ref().map_or(std::ptr::null(), |a| a.as_ptr());
        let n = unsafe { wz_i18n_text(key.as_ptr(), a, std::ptr::null_mut(), 0) };
        let mut buf = vec![0 as c_char; n + 1];
        unsafe { wz_i18n_text(key.as_ptr(), a, buf.as_mut_ptr(), buf.len()) };
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
    }

    #[test]
    fn languages_from_c() {
        let _shared = crate::kit::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            wz_i18n_set_language(c("de").as_ptr());
            assert_eq!(text_of("wz-menu-resume", None), "Weiterspielen");
            assert_eq!(text_of("wz-tile-seat", Some(r#"{"seat":2}"#)), "Platz 2");
            assert_eq!(text_of("wz-pause-menu", Some(r#"{"player":"Ada"}"#)), "Pausiert von Ada");
            assert_eq!(wz_i18n_add_catalog(c("en").as_ptr(), c("c-game-start = Start").as_ptr()), 0);
            assert_eq!(text_of("c-game-start", None), "Start", "falls back to English");
            assert_eq!(wz_i18n_add_catalog(c("de").as_ptr(), c("c-game-start = Los").as_ptr()), 0);
            assert_eq!(text_of("c-game-start", None), "Los");
            assert_eq!(text_of("nobody-has-this", None), "nobody-has-this");
            let mut buf = [0 as c_char; 16];
            wz_i18n_language(buf.as_mut_ptr(), 16);
            assert_eq!(CStr::from_ptr(buf.as_ptr()).to_str().unwrap(), "de");
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("de.ftl"), "c-game-end = Ende").unwrap();
            assert_eq!(wz_i18n_add_dir(c(dir.path().to_str().unwrap()).as_ptr()), 1);
            assert_eq!(text_of("c-game-end", None), "Ende");
            wz_i18n_set_language(c("en").as_ptr());
        }
    }

    #[test]
    fn achievements_and_friends_from_c() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: the only test of this crate that reads the home.
        unsafe { std::env::set_var("WARPZONE_HOME", dir.path()) };
        let (game, id) = (c("c-game"), c("first-win"));
        unsafe {
            assert_eq!(crate::social::wz_achievement_unlock(game.as_ptr(), std::ptr::null(), id.as_ptr()), 1);
            assert_eq!(crate::social::wz_achievement_unlock(game.as_ptr(), std::ptr::null(), id.as_ptr()), 0, "once");
            assert_eq!(crate::social::wz_achievement_unlock(game.as_ptr(), std::ptr::null(), c("Not An Id").as_ptr()), -1);
            let list: Value = serde_json::from_str(&taken(crate::social::wz_achievements_list(game.as_ptr(), std::ptr::null()))).unwrap();
            assert_eq!(list[0]["id"], "first-win");
            assert_eq!(list[0]["sent"], false, "it waits in the journal");
            crate::social::wz_achievements_mute(game.as_ptr(), 1);
            assert_eq!(crate::social::wz_achievement_unlock(game.as_ptr(), std::ptr::null(), c("other").as_ptr()), 0, "a replay earns nothing");
            crate::social::wz_achievements_mute(game.as_ptr(), 0);
            let seats = crate::kit::wz_seats_new(0, std::ptr::null());
            assert_eq!(crate::kit::wz_seats_apply(seats, c(r#"{"add_seat":{"control":"idle"}}"#).as_ptr()), 0);
            assert_eq!(crate::kit::wz_seats_apply(seats, c(r#"{"join":{"machine":0,"slot":0,"account":"primary","name":"Ada","seat":"auto"}}"#).as_ptr()), 0);
            assert_eq!(crate::social::wz_achievement_unlock_seat(game.as_ptr(), seats, 0, 0, c("seat-win").as_ptr()), 1);
            let which = [0u32, 5];
            assert_eq!(crate::social::wz_achievement_unlock_seats(game.as_ptr(), seats, which.as_ptr(), 2, 0, c("group-win").as_ptr()), 1);
            assert_eq!(crate::social::wz_achievement_unlock_seats(game.as_ptr(), seats, std::ptr::null(), 0, 0, c("nobody").as_ptr()), 0);
            assert_eq!(crate::social::wz_achievement_unlock_seats(game.as_ptr(), seats, std::ptr::null(), 1, 0, c("nobody").as_ptr()), -1);
            assert_eq!(crate::social::wz_achievement_unlock_game(game.as_ptr(), seats, 0, c("game-win").as_ptr()), 1);
            assert_eq!(crate::social::wz_achievement_unlock_game(game.as_ptr(), seats, 0, c("game-win").as_ptr()), 0, "once");
            assert_eq!(crate::social::wz_achievement_progress(game.as_ptr(), std::ptr::null(), c("wins-10").as_ptr(), 4, 10), 0);
            assert_eq!(crate::social::wz_achievement_progress_get(game.as_ptr(), std::ptr::null(), c("wins-10").as_ptr()), 4);
            assert_eq!(crate::social::wz_achievement_progress_seat(game.as_ptr(), seats, 0, 0, c("wins-10").as_ptr(), 10, 10), 1, "the goal earns it");
            crate::kit::wz_seats_free(seats);
            // Nobody answers on this port: an error, not a hang or a crash.
            let dead = c("http://127.0.0.1:9");
            assert!(crate::social::wz_friends_list(std::ptr::null(), dead.as_ptr()).is_null());
            assert_eq!(crate::social::wz_friends_block(std::ptr::null(), c("Ann").as_ptr(), dead.as_ptr()), -1);
            assert!(crate::social::wz_friends_request(std::ptr::null(), std::ptr::null(), std::ptr::null(), dead.as_ptr()).is_null(), "a name or a code");
        }
    }
}
