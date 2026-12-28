//! The `.wzreplay` container: its outer framing and its header. The server reads
//! and rewrites the header; `warpzone_kit::replay` writes the chunks behind it.
//! Both use this module, so neither can drift from the other.
//!
//! ```text
//! offset    size  field
//! 0         8     magic, the bytes "WZREPLAY"
//! 8         4     format version, u32 little-endian
//! 12        4     header length n, u32 little-endian, at most MAX_HEADER_BYTES
//! 16        n     header, UTF-8 JSON (ReplayHeader)
//! 16 + n    rest  chunks, opaque at this level
//! ```
//!
//! Everything here works on [`std::io::Read`] and [`std::io::Write`], so a replay
//! never has to fit in memory and this crate still opens no files itself.
//!
//! The header holds no player-written text except [`ReplayParticipant::name`],
//! which is for the local file only: the server strips participants on upload and
//! keeps who played in its database, so an account deletion only touches that.
//! Fields a reader does not know are dropped when a header is rewritten.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// First bytes of every replay. A replay is known by these, never by its name:
/// a game may give its recordings an ending of its own (`[replays] extension`).
pub const MAGIC: &[u8; 8] = b"WZREPLAY";
/// The ending of a replay file unless the game names its own; files with it
/// are always listed, whatever the game's own ending is.
pub const EXTENSION: &str = "wzreplay";
/// The framing and header version this code writes and reads.
pub const FORMAT_VERSION: u32 = 1;
/// Largest header accepted, bytes.
pub const MAX_HEADER_BYTES: u32 = 256 * 1024;
/// Bytes before the header: magic, version and header length.
pub const PREFIX_BYTES: usize = 16;
/// Most entries in [`ReplayHeader::seats`] and in [`ReplayHeader::participants`].
pub const MAX_SEATS: usize = 256;
/// Most entries in [`ReplayHeader::stats`].
pub const MAX_STATS: usize = 256;
/// Most bytes of [`ReplayHeader::map`] and of [`ReplayHeader::mode`].
pub const MAX_NAME_BYTES: usize = 64;
/// Most bytes of [`ReplayHeader::metadata`], keys and values together.
pub const MAX_METADATA_BYTES: usize = 1024;

/// What a replay is a recording of.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ReplayHeader {
    /// Game id.
    pub game: String,
    pub game_version: String,
    /// The build's rules number, if the game has one: any build with the
    /// same one plays the replay back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
    /// Platform-independent build id: the same on every platform of a release.
    pub build: String,
    /// SHA-256 of the original data the game ran on, hex; `None` if it needs none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_hash: Option<String>,
    /// Hash of the mod lockfile, hex; `None` without mods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockfile: Option<String>,
    pub seed: u64,
    /// Simulation ticks per second.
    pub tick_rate: u32,
    /// When the game started, Unix seconds.
    pub started: i64,
    /// The seats of the game, without anybody's name.
    #[serde(default)]
    pub seats: Vec<ReplaySeat>,
    /// Who played. Stripped by the server, see the module documentation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<ReplayParticipant>,
    /// A ladder match. Needs `match_id`, and the server checks it.
    #[serde(default)]
    pub ranked: bool,
    /// The ladder match this records (`MatchInfo::id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_id: Option<String>,
    /// The numeric series the stats chunks use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<ReplayStat>,
    /// The replay this one branched from, for a resumed game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ReplayParent>,
    /// The map's name as the game shows it (0.3.94), for lists of replays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// The game's mode (0.3.94); a ranked replay's list entry names the
    /// ladder queue instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The room's metadata (`RoomInfo::metadata`) when the game began (0.3.94).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub metadata: std::collections::BTreeMap<String, String>,
}

/// One seat. Holds no names, so it survives the server's stripping.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ReplaySeat {
    pub seat: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<u32>,
    /// A computer player.
    #[serde(default)]
    pub bot: bool,
}

/// One person (or bot) on a seat. A seat may have several: archon mode.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ReplayParticipant {
    pub seat: u32,
    /// Server account id, if the player has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<i64>,
    /// Name to show in a local file. The server never reads it: names it shows
    /// come from the account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// One numeric series a game declares. Names and units come from the game's own
/// catalogs by `key`, so nothing here is text a player could write.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ReplayStat {
    pub key: String,
}

/// Where a resumed game branched off.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ReplayParent {
    pub replay: String,
    pub tick: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("not a replay file")]
    BadMagic,
    #[error("replay format {0} is newer than this program")]
    UnsupportedVersion(u32),
    #[error("replay header of {0} bytes is too large")]
    HeaderTooLarge(u64),
    #[error("replay header: {0}")]
    BadHeader(String),
    #[error("the replay file ends early")]
    Truncated,
    #[error("{0}")]
    Io(io::Error),
}

impl From<io::Error> for ReplayError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof { ReplayError::Truncated } else { ReplayError::Io(e) }
    }
}

fn hash_ok(h: &Option<String>) -> bool {
    h.as_ref().is_none_or(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Short text that is not meant for people: 1 to `max` characters of letters,
/// digits and `. _ - +`.
fn token_ok(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
}

impl ReplayHeader {
    /// Checks beyond what serde enforces. Nothing here decides who may see a
    /// replay: `ranked`, for one, is only a claim until the server checked it.
    pub fn validate(&self) -> Result<(), String> {
        if !crate::names::valid_game_id(&self.game) {
            return Err("invalid game id".into());
        }
        if !token_ok(&self.game_version, 40) {
            return Err("game_version is 1-40 characters of letters, digits and . _ - +".into());
        }
        if self.rules.as_ref().is_some_and(|r| !token_ok(r, 40)) {
            return Err("rules is 1-40 characters of letters, digits and . _ - +".into());
        }
        if !token_ok(&self.build, 64) {
            return Err("build is 1-64 characters of letters, digits and . _ - +".into());
        }
        if !hash_ok(&self.data_hash) || !hash_ok(&self.lockfile) {
            return Err("data_hash and lockfile are sha256 hex".into());
        }
        if self.tick_rate == 0 || self.tick_rate > 10_000 {
            return Err("tick_rate must be 1..=10000".into());
        }
        if self.started < 0 {
            return Err("started is a Unix time".into());
        }
        if self.seats.len() > MAX_SEATS || self.participants.len() > MAX_SEATS {
            return Err(format!("at most {MAX_SEATS} seats and participants"));
        }
        let mut seats: Vec<u32> = self.seats.iter().map(|s| s.seat).collect();
        seats.sort_unstable();
        if seats.windows(2).any(|w| w[0] == w[1]) {
            return Err("seat numbers repeat".into());
        }
        if self.participants.iter().any(|p| seats.binary_search(&p.seat).is_err()) {
            return Err("a participant is on a seat the header does not list".into());
        }
        if self.participants.iter().any(|p| p.name.as_ref().is_some_and(|n| n.len() > 64 || n.chars().any(char::is_control))) {
            return Err("participant names are at most 64 bytes on one line".into());
        }
        if self.stats.len() > MAX_STATS || self.stats.iter().any(|s| !crate::names::valid_slug(&s.key)) {
            return Err(format!("at most {MAX_STATS} stats, with keys of a-z 0-9 _ - ."));
        }
        if self.match_id.as_ref().is_some_and(|m| m.is_empty() || m.len() > 64 || !m.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("match_id is a match id".into());
        }
        if self.parent.as_ref().is_some_and(|p| !token_ok(&p.replay, 64)) {
            return Err("parent is a replay id".into());
        }
        let line = |s: &String| s.is_empty() || s.len() > MAX_NAME_BYTES || s.chars().any(char::is_control);
        if self.map.as_ref().is_some_and(line) || self.mode.as_ref().is_some_and(line) {
            return Err(format!("map and mode are 1-{MAX_NAME_BYTES} bytes on one line"));
        }
        if self.metadata.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>() > MAX_METADATA_BYTES {
            return Err(format!("metadata is at most {MAX_METADATA_BYTES} bytes"));
        }
        Ok(())
    }
}

/// Write the framing and the header. The chunks follow in the same stream.
pub fn write_prefix<W: Write>(out: &mut W, header: &ReplayHeader) -> Result<(), ReplayError> {
    let json = serde_json::to_vec(header).map_err(|e| ReplayError::BadHeader(e.to_string()))?;
    if json.len() as u64 > MAX_HEADER_BYTES as u64 {
        return Err(ReplayError::HeaderTooLarge(json.len() as u64));
    }
    out.write_all(MAGIC)?;
    out.write_all(&FORMAT_VERSION.to_le_bytes())?;
    out.write_all(&(json.len() as u32).to_le_bytes())?;
    out.write_all(&json)?;
    Ok(())
}

/// Whether these are the first bytes of a replay (at least [`MAGIC`]'s eight).
pub fn is_replay(first_bytes: &[u8]) -> bool {
    first_bytes.starts_with(MAGIC)
}

/// Whether the file at `path` is a replay, by its first bytes.
pub fn is_replay_file(path: &std::path::Path) -> bool {
    let mut magic = [0u8; 8];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && is_replay(&magic)
}

/// Read the framing and the header, leaving `input` at the first chunk. The
/// header is parsed but not validated: see [`ReplayHeader::validate`].
pub fn read_prefix<R: Read>(input: &mut R) -> Result<ReplayHeader, ReplayError> {
    let mut magic = [0u8; 8];
    input.read_exact(&mut magic).map_err(|e| if e.kind() == io::ErrorKind::UnexpectedEof { ReplayError::BadMagic } else { e.into() })?;
    if &magic != MAGIC {
        return Err(ReplayError::BadMagic);
    }
    let mut word = [0u8; 4];
    input.read_exact(&mut word)?;
    let version = u32::from_le_bytes(word);
    if version != FORMAT_VERSION {
        return Err(ReplayError::UnsupportedVersion(version));
    }
    input.read_exact(&mut word)?;
    let len = u32::from_le_bytes(word);
    if len > MAX_HEADER_BYTES {
        return Err(ReplayError::HeaderTooLarge(len as u64));
    }
    let mut json = vec![0u8; len as usize];
    input.read_exact(&mut json)?;
    serde_json::from_slice(&json).map_err(|e| ReplayError::BadHeader(e.to_string()))
}

/// Copy a replay from `input` to `out` with its header changed by `edit`; the
/// chunks are copied byte for byte. Returns the new header and the size of the
/// whole result. A file cut short inside its chunks stays as readable as it was.
pub fn rewrite_header<R: Read, W: Write>(input: &mut R, out: &mut W, edit: impl FnOnce(&mut ReplayHeader)) -> Result<(ReplayHeader, u64), ReplayError> {
    let mut header = read_prefix(input)?;
    edit(&mut header);
    let mut counted = Counted { inner: out, n: 0 };
    write_prefix(&mut counted, &header)?;
    io::copy(input, &mut counted)?;
    let size = counted.n;
    Ok((header, size))
}

struct Counted<'a, W> {
    inner: &'a mut W,
    n: u64,
}

impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.n += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_is_known_by_its_first_bytes() {
        let mut f = Vec::new();
        write_prefix(&mut f, &ReplayHeader { game: "g".into(), ..Default::default() }).unwrap();
        assert!(is_replay(&f) && !is_replay(b"WZREPL") && !is_replay(b"PK\x03\x04 not a replay"));
        let dir = std::env::temp_dir().join(format!("wz-replay-magic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (yes, no) = (dir.join("match.wuselreplay"), dir.join("other.wzreplay"));
        std::fs::write(&yes, &f).unwrap();
        std::fs::write(&no, b"hello").unwrap();
        assert!(is_replay_file(&yes) && !is_replay_file(&no) && !is_replay_file(&dir.join("missing")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn header() -> ReplayHeader {
        ReplayHeader {
            game: "demo".into(),
            game_version: "1.2.0".into(),
            build: "abc123".into(),
            data_hash: Some("ab".repeat(32)),
            seed: u64::MAX,
            tick_rate: 60,
            started: 1_800_000_000,
            seats: vec![ReplaySeat { seat: 0, team: Some(1), bot: false }, ReplaySeat { seat: 1, team: None, bot: true }],
            participants: vec![
                ReplayParticipant { seat: 0, account: Some(7), name: Some("Some Player".into()) },
                ReplayParticipant { seat: 1, account: None, name: None },
            ],
            stats: vec![ReplayStat { key: "income".into() }],
            parent: Some(ReplayParent { replay: "ab12".into(), tick: 900 }),
            ..Default::default()
        }
    }

    fn file(h: &ReplayHeader, chunks: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        write_prefix(&mut v, h).unwrap();
        v.extend_from_slice(chunks);
        v
    }

    #[test]
    fn framing_is_what_the_documentation_says() {
        let f = file(&header(), b"\x01chunk");
        assert_eq!(&f[..8], b"WZREPLAY");
        assert_eq!(u32::from_le_bytes(f[8..12].try_into().unwrap()), 1);
        let n = u32::from_le_bytes(f[12..16].try_into().unwrap()) as usize;
        let parsed: ReplayHeader = serde_json::from_slice(&f[PREFIX_BYTES..PREFIX_BYTES + n]).unwrap();
        assert_eq!(parsed, header());
        assert_eq!(&f[PREFIX_BYTES + n..], b"\x01chunk");
    }

    #[test]
    fn reading_stops_at_the_first_chunk() {
        let f = file(&header(), b"chunks");
        let mut r = f.as_slice();
        assert_eq!(read_prefix(&mut r).unwrap(), header());
        assert_eq!(r, b"chunks");
    }

    #[test]
    fn rewriting_strips_participants_and_keeps_the_chunks() {
        let chunks: Vec<u8> = (0..=255).cycle().take(70_000).collect();
        let f = file(&header(), &chunks);
        let mut out = Vec::new();
        let (h, size) = rewrite_header(&mut f.as_slice(), &mut out, |h| h.participants.clear()).unwrap();
        assert!(h.participants.is_empty());
        assert_eq!(size, out.len() as u64);
        assert!(!out.windows(11).any(|w| w == b"Some Player"), "the name is gone");
        let mut r = out.as_slice();
        let back = read_prefix(&mut r).unwrap();
        assert_eq!(back.seats, header().seats);
        assert_eq!(r, chunks.as_slice());
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(matches!(read_prefix(&mut &b"WZ"[..]), Err(ReplayError::BadMagic)));
        assert!(matches!(read_prefix(&mut &b"NOTAREPLAY......"[..]), Err(ReplayError::BadMagic)));
        let f = file(&header(), b"");
        assert!(matches!(read_prefix(&mut &f[..20]), Err(ReplayError::Truncated)));
        let mut newer = f.clone();
        newer[8] = 2;
        assert!(matches!(read_prefix(&mut newer.as_slice()), Err(ReplayError::UnsupportedVersion(2))));
        let mut huge = f.clone();
        huge[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(read_prefix(&mut huge.as_slice()), Err(ReplayError::HeaderTooLarge(_))));
        let mut bad = Vec::new();
        bad.extend_from_slice(MAGIC);
        bad.extend_from_slice(&1u32.to_le_bytes());
        bad.extend_from_slice(&2u32.to_le_bytes());
        bad.extend_from_slice(b"{]");
        assert!(matches!(read_prefix(&mut bad.as_slice()), Err(ReplayError::BadHeader(_))));
    }

    #[test]
    fn unknown_header_fields_do_not_survive_a_rewrite() {
        let mut json = serde_json::to_value(header()).unwrap();
        json["title"] = "free text".into();
        let json = serde_json::to_vec(&json).unwrap();
        let mut f = Vec::new();
        f.extend_from_slice(MAGIC);
        f.extend_from_slice(&1u32.to_le_bytes());
        f.extend_from_slice(&(json.len() as u32).to_le_bytes());
        f.extend_from_slice(&json);
        let mut out = Vec::new();
        rewrite_header(&mut f.as_slice(), &mut out, |_| {}).unwrap();
        assert!(!out.windows(9).any(|w| w == b"free text"));
    }

    #[test]
    fn validation() {
        header().validate().unwrap();
        let bad = |edit: fn(&mut ReplayHeader)| {
            let mut h = header();
            edit(&mut h);
            h.validate().is_err()
        };
        assert!(bad(|h| h.game = "Not A Game".into()));
        assert!(bad(|h| h.game_version = "1.0 for my friend Bob".into()));
        assert!(bad(|h| h.build = String::new()));
        assert!(bad(|h| h.lockfile = Some("nope".into())));
        assert!(bad(|h| h.tick_rate = 0));
        assert!(bad(|h| h.seats.push(ReplaySeat { seat: 0, ..Default::default() })));
        assert!(bad(|h| h.participants.push(ReplayParticipant { seat: 9, ..Default::default() })));
        assert!(bad(|h| h.stats.push(ReplayStat { key: "Free Text".into() })));
        assert!(bad(|h| h.match_id = Some("zz".into())));
        assert!(bad(|h| h.parent = Some(ReplayParent { replay: "a b".into(), tick: 0 })));
    }
}
