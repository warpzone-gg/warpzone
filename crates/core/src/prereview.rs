//! Automated pre-review of mod submissions (`wz pre-review`).
//!
//! A reviewer key (staff.toml `reviewers`) reads the moderation queue,
//! downloads every pending version that has no pre-review note yet, looks
//! inside the archive and adds a note: the file listing and what a moderator
//! should look at — executables and scripts, unsafe paths, archive bombs,
//! ROMs and disc images, files of the original game (by the descriptor's
//! `[[data]]` names and fingerprints), media to check for rights. It never
//! decides anything; approving and rejecting stay with the human moderator.
//!
//! The archive is only read, never unpacked: names and sizes from the zip
//! directory, the first bytes of each entry for magic numbers, and a hash only
//! where an entry's size equals a known original file.

use crate::api::Api;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use warpzone_protocol::api::PendingMod;
use warpzone_protocol::descriptor::{GameDescriptor, glob_match};

/// First line of every note this module writes; a version with such a note is
/// not reviewed again.
pub const MARKER: &str = "Automated pre-review";

/// Listed entries at most (the rest is counted).
const LIST_MAX: usize = 60;
/// Entries examined at most; a larger archive is flagged.
const ENTRIES_MAX: usize = 20_000;
/// Uncompressed total that counts as a bomb, and the ratio that does.
const BOMB_BYTES: u64 = 4 << 30;
const BOMB_RATIO: u64 = 200;
/// Hash an entry against the originals only up to this size.
const HASH_MAX: u64 = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Worth a look.
    Check,
    /// Very likely a reason to reject.
    Warn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub level: Level,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Report {
    /// `(path, uncompressed size)` of every file entry.
    pub files: Vec<(String, u64)>,
    pub findings: Vec<Finding>,
    pub compressed: u64,
}

impl Report {
    fn add(&mut self, level: Level, text: impl Into<String>) {
        self.findings.push(Finding { level, text: text.into() });
    }

    pub fn warnings(&self) -> usize {
        self.findings.iter().filter(|f| f.level == Level::Warn).count()
    }

    /// The note's text (at most 8000 characters, the server's limit).
    pub fn note(&self) -> String {
        let warn = self.warnings();
        let check = self.findings.len() - warn;
        let total: u64 = self.files.iter().map(|f| f.1).sum();
        let mut s = format!(
            "{MARKER}: {}, {} file(s), {} unpacked\n",
            match (warn, check) {
                (0, 0) => "nothing found".to_string(),
                (w, 0) => format!("{w} warning(s)"),
                (0, c) => format!("{c} thing(s) to check"),
                (w, c) => format!("{w} warning(s), {c} thing(s) to check"),
            },
            self.files.len(),
            human(total)
        );
        let mut sorted = self.findings.clone();
        sorted.sort_by_key(|f| std::cmp::Reverse(f.level));
        for f in &sorted {
            s.push_str(&format!("{} {}\n", if f.level == Level::Warn { "WARN " } else { "CHECK" }, f.text));
        }
        s.push_str("Files:\n");
        for (n, size) in self.files.iter().take(LIST_MAX) {
            s.push_str(&format!("  {n} ({})\n", human(*size)));
        }
        if self.files.len() > LIST_MAX {
            s.push_str(&format!("  … and {} more\n", self.files.len() - LIST_MAX));
        }
        s.push_str("Decisions stay with the moderator.");
        if s.len() > 8000 {
            let mut cut = 7980;
            while !s.is_char_boundary(cut) {
                cut -= 1;
            }
            s.truncate(cut);
            s.push_str("\n… (cut)");
        }
        s
    }
}

fn human(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GiB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1} MiB", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{:.1} KiB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

fn ext(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    base.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

const EXEC_EXT: &[&str] = &[
    "exe", "dll", "so", "dylib", "com", "scr", "msi", "sys", "drv", "ocx", "cpl", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "sh", "bash",
    "py", "pyc", "pl", "rb", "lua", "luac", "jar", "class", "apk", "dex", "app", "command", "desktop", "appimage", "elf",
];
const ROM_EXT: &[&str] = &[
    "gb", "gbc", "gba", "nes", "fds", "sfc", "smc", "n64", "z64", "v64", "nds", "3ds", "gen", "smd", "sms", "gg", "pce", "a26", "lnx", "ws", "iso", "cue",
    "img", "mdf", "mds", "nrg", "chd", "cso", "ccd", "toast", "gcm", "wbfs", "xci", "nsp",
];
const ARCHIVE_EXT: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "cab", "lzh", "lha", "arj"];
const MEDIA_EXT: &[&str] =
    &["mp3", "ogg", "oga", "opus", "flac", "wav", "aac", "m4a", "wma", "mid", "midi", "mod", "xm", "s3m", "it", "mp4", "mkv", "webm", "avi", "mov", "wmv"];

/// What the first bytes say an entry is, if it is something runnable.
fn magic(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"MZ") {
        Some("Windows executable")
    } else if b.starts_with(b"\x7fELF") {
        Some("Linux executable")
    } else if b.len() >= 4 && matches!(&b[..4], [0xfe, 0xed, 0xfa, 0xce | 0xcf] | [0xce | 0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe]) {
        Some("macOS executable or Java class")
    } else if b.starts_with(b"dex\n") {
        Some("Android code")
    } else if b.starts_with(b"#!") {
        Some("script")
    } else {
        None
    }
}

fn is_unsafe_path(raw: &str) -> bool {
    let n = raw.replace('\\', "/");
    n.starts_with('/') || n.split('/').any(|p| p == "..") || (n.len() > 1 && n.as_bytes()[1] == b':')
}

/// Look inside `archive` for a mod of `game` (`contains_code`: the game's
/// mods may carry code, so code is noted rather than warned about).
pub fn review(archive: &Path, game: Option<&GameDescriptor>, contains_code: bool) -> Report {
    let mut r = Report::default();
    let Ok(f) = std::fs::File::open(archive) else {
        r.add(Level::Warn, "could not read the archive");
        return r;
    };
    r.compressed = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut z = match zip::ZipArchive::new(std::io::BufReader::new(f)) {
        Ok(z) => z,
        Err(_) => {
            let mut head = [0u8; 8];
            let n = std::fs::File::open(archive).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
            match magic(&head[..n]) {
                Some(kind) => r.add(Level::Warn, format!("the upload itself is a {kind}, not a zip")),
                None => r.add(Level::Check, "not a zip archive: contents not inspected"),
            }
            return r;
        }
    };
    if z.len() > ENTRIES_MAX {
        r.add(Level::Warn, format!("{} entries: too many to inspect", z.len()));
        return r;
    }
    let mut seen = std::collections::HashSet::new();
    let (mut execs, mut roms, mut archives, mut media, mut unsafe_paths, mut links, mut dupes) = (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    let mut originals: Vec<String> = Vec::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let Ok(mut e) = z.by_index(i) else {
            r.add(Level::Warn, format!("entry {i} cannot be read (damaged archive)"));
            continue;
        };
        let raw = e.name().map(|c| c.to_string()).unwrap_or_else(|_| format!("(entry {i}: undecodable name)"));
        if e.is_dir() {
            if is_unsafe_path(&raw) {
                unsafe_paths.push(raw);
            }
            continue;
        }
        let name = raw.replace('\\', "/");
        let size = e.size();
        total = total.saturating_add(size);
        r.files.push((name.clone(), size));
        if is_unsafe_path(&raw) {
            unsafe_paths.push(name.clone());
        }
        if e.is_symlink() {
            links.push(name.clone());
        }
        if !seen.insert(name.to_lowercase()) {
            dupes.push(name.clone());
        }
        let x = ext(&name);
        let mut head = [0u8; 8];
        let n = (&mut e).take(8).read(&mut head).unwrap_or(0);
        if let Some(kind) = magic(&head[..n]) {
            execs.push(format!("{name} ({kind})"));
        } else if EXEC_EXT.contains(&x.as_str()) {
            execs.push(name.clone());
        }
        if ROM_EXT.contains(&x.as_str()) {
            roms.push(name.clone());
        }
        if ARCHIVE_EXT.contains(&x.as_str()) {
            archives.push(name.clone());
        }
        if MEDIA_EXT.contains(&x.as_str()) {
            media.push(name.clone());
        }
        drop(e);
        if let Some(what) = game.and_then(|g| original_file(&mut z, i, &name, size, g)) {
            originals.push(format!("{name}: {what}"));
        }
    }
    let list = |v: &[String]| {
        let mut s = v.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
        if v.len() > 8 {
            s.push_str(&format!(", … ({} in all)", v.len()));
        }
        s
    };
    if !originals.is_empty() {
        r.add(Level::Warn, format!("files of the original game: {}", list(&originals)));
    }
    if !roms.is_empty() {
        r.add(Level::Warn, format!("ROM or disc image: {}", list(&roms)));
    }
    if !execs.is_empty() {
        if contains_code {
            r.add(Level::Check, format!("code (this game's mods may contain code; look for anything malicious): {}", list(&execs)));
        } else {
            r.add(Level::Warn, format!("executables or scripts, but this game's mods are data only: {}", list(&execs)));
        }
    }
    if !unsafe_paths.is_empty() {
        r.add(Level::Warn, format!("paths that leave the mod's folder: {}", list(&unsafe_paths)));
    }
    if !links.is_empty() {
        r.add(Level::Warn, format!("symbolic links: {}", list(&links)));
    }
    if !dupes.is_empty() {
        r.add(Level::Warn, format!("duplicate names (case-insensitive): {}", list(&dupes)));
    }
    if total > BOMB_BYTES || (r.compressed > 0 && total / r.compressed.max(1) > BOMB_RATIO && total > 64 << 20) {
        r.add(Level::Warn, format!("unpacks to {} from {}: possible archive bomb", human(total), human(r.compressed)));
    }
    if !archives.is_empty() {
        r.add(Level::Check, format!("archives inside (not inspected): {}", list(&archives)));
    }
    if !media.is_empty() {
        r.add(Level::Check, format!("music or video — check it is the author's own or licensed: {}", list(&media)));
    }
    if r.files.is_empty() {
        r.add(Level::Warn, "the archive holds no files");
    }
    r
}

/// Whether entry `i` is one of the original game's files: by the names the
/// descriptor's `[[data]]` looks for, or by a known fingerprint.
fn original_file<R: Read + std::io::Seek>(z: &mut zip::ZipArchive<R>, i: usize, name: &str, size: u64, g: &GameDescriptor) -> Option<String> {
    let base = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    let lname = name.to_lowercase();
    for d in &g.data {
        for k in d.known.iter().filter(|k| k.size == size && size > 0 && size <= HASH_MAX) {
            if k.sha1.is_none() && k.sha256.is_none() {
                continue;
            }
            let (mut h1, mut h2) = (Sha1::new(), Sha256::new());
            let Ok(mut e) = z.by_index(i) else { return None };
            let mut buf = vec![0u8; 1 << 16];
            loop {
                match e.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        h1.update(&buf[..n]);
                        h2.update(&buf[..n]);
                    }
                    Err(_) => return None,
                }
            }
            let (s1, s2) = (hex::encode(h1.finalize()), hex::encode(h2.finalize()));
            if k.sha1.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&s1)) || k.sha256.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&s2)) {
                return Some(format!("identical to {} ({})", k.label, d.label));
            }
        }
        for p in &d.files {
            let p = p.trim_start_matches("./").to_lowercase();
            let hit = if p.contains('/') { lname == p || lname.ends_with(&format!("/{p}")) } else { glob_match(&p, &base) };
            if hit {
                return Some(format!("named like {} ({})", d.label, p));
            }
        }
    }
    None
}

/// Outcome of one pass over the queue.
#[derive(Debug, Default)]
pub struct Pass {
    /// `game/name version: first line of the note`.
    pub reviewed: Vec<String>,
    /// Versions that already had a pre-review.
    pub skipped: usize,
    /// `game/name version: error`.
    pub failed: Vec<String>,
}

fn has_prereview(p: &PendingMod) -> bool {
    p.notes.iter().any(|n| n.text.starts_with(MARKER))
}

/// Pre-review every pending version without a pre-review note. `work` is a
/// scratch directory for the downloads (each is deleted after its review).
pub fn run_once(api: &Api, work: &Path) -> crate::Result<Pass> {
    let q = api.moderation_queue()?;
    let mut pass = Pass::default();
    let mut games: std::collections::HashMap<String, Option<GameDescriptor>> = Default::default();
    std::fs::create_dir_all(work)?;
    for p in &q.pending {
        if has_prereview(p) {
            pass.skipped += 1;
            continue;
        }
        let id = format!("{}/{} {}", p.game, p.name, p.version);
        let g = games.entry(p.game.clone()).or_insert_with(|| api.game(&p.game).ok()).clone();
        let file = work.join(format!("prereview-{}.bin", &p.sha256[..p.sha256.len().min(16)]));
        let r = match api.download_mod(&p.game, &p.name, &p.version, &p.sha256, &file) {
            Ok(_) => review(&file, g.as_ref(), p.contains_code),
            Err(e) => {
                pass.failed.push(format!("{id}: download: {e}"));
                continue;
            }
        };
        let _ = std::fs::remove_file(&file);
        let note = r.note();
        match api.note(&p.game, &p.name, &p.version, &note) {
            Ok(_) => pass.reviewed.push(format!("{id}: {}", note.lines().next().unwrap_or(""))),
            Err(e) => pass.failed.push(format!("{id}: note: {e}")),
        }
    }
    Ok(pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, d) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(d).unwrap();
        }
        z.finish().unwrap();
    }

    fn game() -> GameDescriptor {
        let mut g: GameDescriptor = serde_json::from_value(serde_json::json!({
            "id": "demo", "name": "Demo", "tagline": "t", "tier": 3,
            "data": [{ "id": "orig", "label": "Original game data", "files": ["DIABDAT.MPQ", "DATA/IO/IO.DAT"],
                       "known": [{ "label": "World, Rev A", "size": 5 }] }]
        }))
        .unwrap();
        g.data[0].known[0].sha256 = Some(hex::encode(Sha256::digest(b"romrm")));
        g
    }

    #[test]
    fn clean_mod_has_nothing_to_say() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.zip");
        zip(&p, &[("level.json", b"{}"), ("tiles/a.png", b"\x89PNG")]);
        let r = review(&p, Some(&game()), false);
        assert!(r.findings.is_empty(), "{:?}", r.findings);
        let n = r.note();
        assert!(n.starts_with("Automated pre-review: nothing found, 2 file(s)"), "{n}");
        assert!(n.contains("tiles/a.png (4 B)"));
    }

    #[test]
    fn flags_code_roms_originals_and_paths() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.zip");
        zip(
            &p,
            &[
                ("readme.txt", b"hi"),
                ("tool.dat", b"MZ\x90\x00rest"),
                ("run.sh", b"echo"),
                ("game.gb", b"rom"),
                ("data/diabdat.mpq", b"x"),
                ("x/DATA/IO/IO.DAT", b"y"),
                ("renamed.bin2", b"romrm"),
                ("../evil.txt", b"z"),
                ("music/theme.ogg", b"OggS"),
            ],
        );
        let r = review(&p, Some(&game()), false);
        let all: Vec<&str> = r.findings.iter().map(|f| f.text.as_str()).collect();
        let has = |s: &str| all.iter().any(|t| t.contains(s));
        assert!(has("tool.dat (Windows executable)") && has("run.sh"), "{all:?}");
        assert!(has("ROM or disc image: game.gb"), "{all:?}");
        assert!(has("data/diabdat.mpq: named like Original game data"), "{all:?}");
        assert!(has("x/DATA/IO/IO.DAT"), "{all:?}");
        assert!(has("renamed.bin2: identical to World, Rev A"), "{all:?}");
        assert!(has("paths that leave the mod's folder: ../evil.txt"), "{all:?}");
        assert!(has("music/theme.ogg"), "{all:?}");
        assert_eq!(r.warnings(), 4, "{all:?}");
        assert!(r.note().starts_with("Automated pre-review: 4 warning(s), 1 thing(s) to check"));
        // A game whose mods carry code: code is something to check, not a warning.
        let r = review(&p, Some(&game()), true);
        assert_eq!(r.warnings(), 3);
    }

    #[test]
    fn not_a_zip_and_bombs() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("m.zip");
        std::fs::write(&exe, b"\x7fELF\x02\x01").unwrap();
        assert_eq!(review(&exe, None, false).findings[0].text, "the upload itself is a Linux executable, not a zip");
        let bomb = d.path().join("b.zip");
        let zeros = vec![0u8; 80 << 20];
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bomb).unwrap());
        z.start_file("zeros.dat", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        z.write_all(&zeros).unwrap();
        z.finish().unwrap();
        assert!(review(&bomb, None, false).findings.iter().any(|f| f.text.contains("archive bomb")));
    }

    #[test]
    fn long_listings_fit_a_note() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.zip");
        let names: Vec<String> = (0..500).map(|i| format!("levels/a-rather-long-directory-name/level-{i:04}.json")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"{}"[..])).collect();
        zip(&p, &files);
        let n = review(&p, None, false).note();
        assert!(n.len() <= 8000 && n.contains("… and 440 more"), "{}", n.len());
    }
}
