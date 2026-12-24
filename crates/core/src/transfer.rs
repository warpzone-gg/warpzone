//! The player's own game files, from one of their devices to another.
//!
//! A device that found a game's `[[data]]` (the launcher's search) offers it
//! to the other devices of the same account: [`Sender::start`] prepares the
//! files (a found file as it is, a found folder as an uncompressed zip),
//! listens on a TCP port and posts a [`TransferOffer`] to the server, which
//! shows it only to the account's other devices. One of them calls
//! [`receive`]: it connects to the sender over the local network and gets the
//! files straight from it. The server never carries them.
//!
//! The wire is HTTP-shaped so `curl` can poke it:
//!
//! ```text
//! GET /t/<offer id> HTTP/1.1
//! X-Warpzone-Proof: <hex SHA-256("warpzone-transfer-v1" ‖ key)>
//!
//! HTTP/1.1 200 OK            (403 for a wrong id or proof)
//! <frames>
//! ```
//!
//! Each frame is a 4-byte big-endian length and an AES-256-GCM ciphertext of
//! up to [`CHUNK`] bytes of the file. The nonce is the frame number (8 bytes,
//! big-endian), three zero bytes and 1 on the last frame, 0 otherwise; the
//! associated data is the offer id. So a stream that is cut short, reordered
//! or meant for another offer does not decrypt, and the receiver checks the
//! whole file against the offer's SHA-256 as well. The Android launcher speaks
//! the same (android/…/Transfer.java).

use crate::api::{Api, qs};
use crate::{Error, Result};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use warpzone_protocol::api::TransferOffer;
use warpzone_protocol::descriptor::DataRequirement;

/// Plaintext bytes per frame.
pub const CHUNK: usize = 256 * 1024;
/// How long a sender keeps offering unless stopped earlier.
pub const OFFER_FOR: Duration = Duration::from_secs(30 * 60);
/// How often the sender renews its offer (the server forgets it after 5 min).
const RENEW: Duration = Duration::from_secs(60);
/// Limits of a received folder.
const MAX_ENTRIES: usize = 200_000;
const MAX_BYTES: u64 = 64 << 30;

fn other(m: impl Into<String>) -> Error {
    Error::Other(m.into())
}

/// `<home>/received/<data id>/`: where received files land on a computer;
/// [`crate::gamedata::find`] looks there.
pub fn received_dir(data_id: &str) -> PathBuf {
    crate::paths::home().join("received").join(safe_name(data_id))
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    let n = n.trim_start_matches('.').to_string();
    if n.is_empty() { "data".into() } else { n }
}

fn proof(key: &[u8; 32]) -> String {
    let mut h = Sha256::new();
    h.update(b"warpzone-transfer-v1");
    h.update(key);
    hex::encode(h.finalize())
}

fn nonce(frame: u64, last: bool) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(&frame.to_be_bytes());
    n[11] = last as u8;
    n
}

fn parse_key(hex_key: &str) -> Result<[u8; 32]> {
    let v = hex::decode(hex_key).map_err(|_| other("bad transfer key"))?;
    v.try_into().map_err(|_| other("bad transfer key"))
}

// ------------------------------------------------------------------ sending

/// What a sender serves: a found file, or a zip of a found folder.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub path: PathBuf,
    pub name: String,
    pub kind: &'static str,
    pub size: u64,
    pub sha256: String,
    /// A zip made for the transfer, deleted when the sender is done.
    temp: bool,
}

fn hash(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn list_files(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, String, u64)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(root.join(rel))?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let t = e.file_type()?;
        let r = rel.join(e.file_name());
        if t.is_dir() {
            list_files(root, &r, out)?;
        } else if t.is_file() {
            let name = r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            out.push((e.path(), name, e.metadata()?.len()));
        }
        if out.len() > MAX_ENTRIES {
            return Err(std::io::Error::other("more than 200 000 files"));
        }
    }
    Ok(())
}

/// Get `found` ready to send: a file as it is; a folder zipped (stored, not
/// compressed: game data rarely shrinks) into `scratch`, only the files `req`
/// copies ([`DataRequirement::copies`]). `progress` gets (bytes done, total)
/// while zipping and hashing.
pub fn prepare(found: &Path, req: &DataRequirement, scratch: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<Prepared> {
    let base = found.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "data".into());
    if found.is_file() {
        let size = std::fs::metadata(found)?.len();
        progress(0, size);
        let sha256 = hash(found)?;
        progress(size, size);
        return Ok(Prepared { path: found.to_path_buf(), name: safe_name(&base), kind: "file", size, sha256, temp: false });
    }
    if !found.is_dir() {
        return Err(other(format!("{} is gone", found.display())));
    }
    let mut files = Vec::new();
    list_files(found, Path::new(""), &mut files)?;
    let all = files.len();
    files.retain(|(_, rel, _)| req.copies(rel));
    if files.is_empty() {
        return Err(other(format!("{}: none of the {all} files there is one {} needs", found.display(), req.label)));
    }
    let total: u64 = files.iter().map(|f| f.2).sum();
    if total > MAX_BYTES {
        return Err(other("more than 64 GiB of files"));
    }
    std::fs::create_dir_all(scratch)?;
    let dir = safe_name(&base);
    let zpath = scratch.join(format!("{}-{:016x}.zip", dir, rand::random::<u64>()));
    let result = (|| -> Result<()> {
        let f = std::fs::File::create(&zpath)?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        let mut done = 0u64;
        for (path, rel, size) in &files {
            z.start_file(format!("{dir}/{rel}"), opts).map_err(|e| other(e.to_string()))?;
            let mut r = std::fs::File::open(path)?;
            std::io::copy(&mut r, &mut z)?;
            done += size;
            progress(done, total);
        }
        z.finish().map_err(|e| other(e.to_string()))?.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&zpath);
        return Err(e);
    }
    let size = std::fs::metadata(&zpath)?.len();
    let sha256 = hash(&zpath)?;
    Ok(Prepared { path: zpath, name: format!("{dir}.zip"), kind: "zip", size, sha256, temp: true })
}

/// The local address the OS would use towards `to` (no packet is sent).
fn local_towards(to: &str) -> Option<IpAddr> {
    let to: SocketAddr = to.parse().ok()?;
    let s = UdpSocket::bind(if to.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" }).ok()?;
    s.connect(to).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Addresses other devices may reach `port` at: the LAN address of the
/// default route, `WARPZONE_TRANSFER_ADDRS` (comma-separated IPs) if set, and
/// loopback last (two players on one machine, tests).
fn addresses(port: u16) -> Vec<String> {
    let mut ips: Vec<IpAddr> = Vec::new();
    if let Ok(v) = std::env::var("WARPZONE_TRANSFER_ADDRS") {
        ips.extend(v.split(',').filter_map(|s| s.trim().parse::<IpAddr>().ok()));
    }
    ips.extend(local_towards("192.0.2.1:9"));
    ips.push(IpAddr::from([127, 0, 0, 1]));
    ips.dedup();
    let mut out: Vec<String> = Vec::new();
    for ip in ips {
        let a = SocketAddr::new(ip, port).to_string();
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// How a [`Sender`] is doing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SendStatus {
    /// Bytes sent, over all receivers.
    pub sent: u64,
    pub size: u64,
    /// Receivers that got everything, and ones being served now.
    pub done: u32,
    pub active: u32,
    /// The last problem renewing the offer, if any.
    pub error: Option<String>,
    /// Stopped (by [`Sender::stop`] or after [`OFFER_FOR`]).
    pub stopped: bool,
}

struct Shared {
    file: Prepared,
    offer: TransferOffer,
    key: [u8; 32],
    sent: AtomicU64,
    done: AtomicU32,
    active: AtomicU32,
    stop: AtomicBool,
    error: Mutex<Option<String>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        if self.file.temp {
            let _ = std::fs::remove_file(&self.file.path);
        }
    }
}

/// Offers game files to the account's other devices until stopped.
pub struct Sender {
    shared: Arc<Shared>,
}

impl Sender {
    /// Offer `prepared` (from [`prepare`]) for `game`'s requirement `req`:
    /// listen, post the offer, renew it every minute, serve whoever brings the
    /// offer's proof. Needs a logged-in account.
    pub fn start(api: Arc<Api>, game: &str, req: &DataRequirement, prepared: Prepared) -> Result<Sender> {
        let listener = TcpListener::bind("0.0.0.0:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let key: [u8; 32] = rand::random();
        let id = format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>());
        let offer = TransferOffer {
            id: id.clone(),
            game: game.to_string(),
            data: req.id.clone(),
            label: req.label.en().to_string(),
            name: prepared.name.clone(),
            kind: prepared.kind.to_string(),
            size: prepared.size,
            sha256: prepared.sha256.clone(),
            addrs: addresses(port),
            key: hex::encode(key),
            device: crate::sync::device_name(),
            expires_in: 0,
        };
        api.put::<_, TransferOffer>(&format!("/transfers/{id}"), &offer)?;
        let shared = Arc::new(Shared {
            file: prepared,
            offer,
            key,
            sent: AtomicU64::new(0),
            done: AtomicU32::new(0),
            active: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            error: Mutex::new(None),
        });
        let s = shared.clone();
        std::thread::Builder::new().name("wz-transfer-accept".into()).spawn(move || accept_loop(listener, s))?;
        let s = shared.clone();
        std::thread::Builder::new().name("wz-transfer-offer".into()).spawn(move || renew_loop(api, s))?;
        Ok(Sender { shared })
    }

    pub fn offer(&self) -> &TransferOffer {
        &self.shared.offer
    }

    pub fn status(&self) -> SendStatus {
        let s = &self.shared;
        SendStatus {
            sent: s.sent.load(Ordering::Relaxed),
            size: s.file.size,
            done: s.done.load(Ordering::Relaxed),
            active: s.active.load(Ordering::Relaxed),
            error: s.error.lock().unwrap().clone(),
            stopped: s.stop.load(Ordering::Relaxed),
        }
    }

    /// Stop offering (the offer is withdrawn within a second; a receiver being
    /// served is cut off).
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.stop();
    }
}

fn renew_loop(api: Arc<Api>, s: Arc<Shared>) {
    let started = Instant::now();
    let mut last = Instant::now();
    let path = format!("/transfers/{}", s.offer.id);
    while !s.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        if started.elapsed() > OFFER_FOR && s.active.load(Ordering::Relaxed) == 0 {
            s.stop.store(true, Ordering::Relaxed);
            break;
        }
        if last.elapsed() >= RENEW {
            last = Instant::now();
            *s.error.lock().unwrap() = api.put::<_, TransferOffer>(&path, &s.offer).err().map(|e| e.to_string());
        }
    }
    let _ = api.delete::<serde_json::Value>(&path);
}

fn accept_loop(listener: TcpListener, s: Arc<Shared>) {
    while !s.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((conn, _)) => {
                let s = s.clone();
                let _ = std::thread::Builder::new().name("wz-transfer-send".into()).spawn(move || {
                    s.active.fetch_add(1, Ordering::Relaxed);
                    let ok = serve(conn, &s).is_ok();
                    s.active.fetch_sub(1, Ordering::Relaxed);
                    if ok {
                        s.done.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

/// Answer one connection: check the request, stream the file. Ok only when
/// the whole file went out.
fn serve(conn: TcpStream, s: &Shared) -> std::io::Result<()> {
    conn.set_nonblocking(false)?;
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(60)))?;
    let mut r = BufReader::new(conn.try_clone()?);
    let mut w = conn;
    let mut line = String::new();
    r.by_ref().take(1024).read_line(&mut line)?;
    let wanted = format!("GET /t/{} ", s.offer.id);
    let mut proof_ok = false;
    for _ in 0..32 {
        let mut h = String::new();
        if r.by_ref().take(1024).read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.trim().eq_ignore_ascii_case("x-warpzone-proof")
        {
            proof_ok = v.trim().eq_ignore_ascii_case(&proof(&s.key));
        }
    }
    if !line.starts_with(&wanted) || !proof_ok {
        w.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Err(std::io::Error::other("refused"));
    }
    w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n")?;
    let cipher = Aes256Gcm::new_from_slice(&s.key).map_err(std::io::Error::other)?;
    let mut f = std::fs::File::open(&s.file.path)?;
    let mut remaining = s.file.size;
    let mut buf = vec![0u8; CHUNK];
    let mut frame = 0u64;
    loop {
        if s.stop.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("stopped"));
        }
        let n = remaining.min(CHUNK as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        remaining -= n as u64;
        let last = remaining == 0;
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce(frame, last)), Payload { msg: &buf[..n], aad: s.offer.id.as_bytes() })
            .map_err(|_| std::io::Error::other("encrypt"))?;
        w.write_all(&(ct.len() as u32).to_be_bytes())?;
        w.write_all(&ct)?;
        s.sent.fetch_add(n as u64, Ordering::Relaxed);
        frame += 1;
        if last {
            break;
        }
    }
    w.flush()?;
    let _ = w.shutdown(std::net::Shutdown::Write);
    // Wait for the receiver to close, so the last bytes are not reset away.
    let _ = r.read(&mut [0u8; 1]);
    Ok(())
}

// ------------------------------------------------------------------ receiving

/// What the account's other devices offer for `game` (all games: `None`).
pub fn offers(api: &Api, game: Option<&str>) -> Result<Vec<TransferOffer>> {
    match game {
        Some(g) => api.get(&format!("/transfers?game={}", qs(g))),
        None => api.get("/transfers"),
    }
}

/// What the account's other devices miss of files they received before
/// (`PUT /transfers/wants/…`): this device offers them again if it has them.
pub fn wants(api: &Api) -> Result<Vec<warpzone_protocol::api::TransferWant>> {
    api.get("/transfers/wants")
}

/// Fetch `offer` from the sending device into `dest` (emptied first). A
/// file arrives as `dest/<name>`, a folder unpacked into `dest`
/// (`dest/<folder>/…`); the path returned is that file or folder.
/// `progress` gets (bytes so far, total).
pub fn receive(offer: &TransferOffer, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf> {
    let key = parse_key(&offer.key)?;
    let name = safe_name(&offer.name);
    let mut last_err = None;
    let mut conn = None;
    for a in &offer.addrs {
        let Ok(addr) = a.parse::<SocketAddr>() else { continue };
        match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
            Ok(c) => match request(c, offer, &key) {
                Ok(r) => {
                    conn = Some(r);
                    break;
                }
                Err(e) => last_err = Some(e),
            },
            Err(e) => last_err = Some(Error::Io(e)),
        }
    }
    let Some(mut r) = conn else {
        return Err(other(format!(
            "could not reach {} ({}): both devices need to be on the same network",
            if offer.device.is_empty() { "the other device" } else { &offer.device },
            last_err.map(|e| e.to_string()).unwrap_or_else(|| "no address".into())
        )));
    };
    if dest.exists() {
        std::fs::remove_dir_all(dest)?;
    }
    std::fs::create_dir_all(dest)?;
    let part = dest.join(".receiving");
    let res = (|| -> Result<()> {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        let got = read_frames(&mut r, offer, &key, &mut out, progress)?;
        out.flush()?;
        if got != offer.sha256.to_ascii_lowercase() {
            return Err(other("the files arrived damaged (checksum differs): try again"));
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    if offer.kind == "zip" {
        let unpacked = crate::modstore::unzip_within(&part, dest, MAX_ENTRIES, MAX_BYTES);
        let _ = std::fs::remove_file(&part);
        unpacked?;
        let folder = dest.join(name.strip_suffix(".zip").unwrap_or(&name));
        return Ok(if folder.is_dir() { folder } else { dest.to_path_buf() });
    }
    let target = dest.join(&name);
    std::fs::rename(&part, &target)?;
    Ok(target)
}

/// Send the request; the stream positioned at the first frame on a 200.
fn request(mut c: TcpStream, offer: &TransferOffer, key: &[u8; 32]) -> Result<BufReader<TcpStream>> {
    c.set_read_timeout(Some(Duration::from_secs(30)))?;
    c.set_write_timeout(Some(Duration::from_secs(10)))?;
    write!(c, "GET /t/{} HTTP/1.1\r\nHost: warpzone\r\nX-Warpzone-Proof: {}\r\nConnection: close\r\n\r\n", offer.id, proof(key))?;
    let mut r = BufReader::new(c);
    let mut status = String::new();
    r.by_ref().take(1024).read_line(&mut status)?;
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return Err(other(format!("the other device said: {}", status.trim())));
    }
    loop {
        let mut h = String::new();
        if r.by_ref().take(4096).read_line(&mut h)? == 0 {
            return Err(other("the other device hung up"));
        }
        if h.trim().is_empty() {
            return Ok(r);
        }
    }
}

/// Decrypt the frames into `out`; the SHA-256 (hex) of what was written.
fn read_frames(r: &mut impl Read, offer: &TransferOffer, key: &[u8; 32], out: &mut impl Write, progress: &mut dyn FnMut(u64, u64)) -> Result<String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| other("bad transfer key"))?;
    let mut h = Sha256::new();
    let mut got = 0u64;
    let mut frame = 0u64;
    let mut buf = Vec::with_capacity(CHUNK + 16);
    let cut = || other("the transfer broke off: try again");
    loop {
        let mut len = [0u8; 4];
        r.read_exact(&mut len).map_err(|_| cut())?;
        let len = u32::from_be_bytes(len) as usize;
        if !(16..=CHUNK + 16).contains(&len) {
            return Err(other("the other device sent garbage"));
        }
        buf.resize(len, 0);
        r.read_exact(&mut buf).map_err(|_| cut())?;
        let last = got + (len as u64 - 16) >= offer.size;
        let pt = cipher
            .decrypt(Nonce::from_slice(&nonce(frame, last)), Payload { msg: &buf, aad: offer.id.as_bytes() })
            .map_err(|_| other("the files arrived damaged (decryption failed): try again"))?;
        h.update(&pt);
        out.write_all(&pt)?;
        got += pt.len() as u64;
        frame += 1;
        progress(got, offer.size);
        if last {
            return Ok(hex::encode(h.finalize()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(files: &[&str], copy: &[&str]) -> DataRequirement {
        serde_json::from_value(serde_json::json!({ "id": "d", "label": "D", "files": files, "copy": copy })).unwrap()
    }

    fn offer_for(p: &Prepared, key: &[u8; 32], addrs: Vec<String>) -> TransferOffer {
        TransferOffer {
            id: "0123456789abcdef0123".into(),
            game: "g".into(),
            data: "d".into(),
            label: String::new(),
            name: p.name.clone(),
            kind: p.kind.into(),
            size: p.size,
            sha256: p.sha256.clone(),
            addrs,
            key: hex::encode(key),
            device: "test".into(),
            expires_in: 0,
        }
    }

    /// Serve `p` on loopback without a server (what [`Sender::start`] does
    /// after posting the offer).
    fn serve_local(p: Prepared) -> (TransferOffer, Arc<Shared>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let key: [u8; 32] = rand::random();
        // An address nobody listens on comes first: the receiver moves on.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let offer = offer_for(&p, &key, vec![dead, format!("127.0.0.1:{port}")]);
        let shared = Arc::new(Shared {
            file: p,
            offer: offer.clone(),
            key,
            sent: AtomicU64::new(0),
            done: AtomicU32::new(0),
            active: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            error: Mutex::new(None),
        });
        let s = shared.clone();
        std::thread::spawn(move || accept_loop(listener, s));
        (offer, shared)
    }

    #[test]
    fn a_file_arrives_intact() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("Game ROM.gb");
        let data: Vec<u8> = (0..(CHUNK * 2 + 123)).map(|i| (i * 7 % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        let p = prepare(&src, &req(&["*.gb"], &[]), &d.path().join("scratch"), &mut |_, _| {}).unwrap();
        assert_eq!(p.kind, "file");
        assert_eq!(p.name, "Game_ROM.gb");
        let (offer, shared) = serve_local(p);
        let mut last = (0, 0);
        let got = receive(&offer, &d.path().join("in"), &mut |a, b| last = (a, b)).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), data);
        assert_eq!(got, d.path().join("in/Game_ROM.gb"));
        assert_eq!(last, (data.len() as u64, data.len() as u64));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(shared.done.load(Ordering::Relaxed), 1);
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn a_folder_arrives_unpacked_and_the_zip_goes() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("S2");
        std::fs::create_dir_all(src.join("DATA/IO")).unwrap();
        std::fs::write(src.join("DATA/IO/IO.DAT"), b"io").unwrap();
        std::fs::write(src.join("readme.txt"), b"hello").unwrap();
        std::fs::write(src.join("empty"), b"").unwrap();
        std::fs::create_dir_all(src.join("_CommonRedist/DirectX")).unwrap();
        std::fs::write(src.join("_CommonRedist/DirectX/DXSETUP.exe"), b"clutter").unwrap();
        let scratch = d.path().join("scratch");
        let p = prepare(&src, &req(&["DATA/IO/IO.DAT"], &[]), &scratch, &mut |_, _| {}).unwrap();
        assert_eq!((p.kind, p.name.as_str()), ("zip", "S2.zip"));
        let (offer, shared) = serve_local(p);
        // Something left from an earlier transfer is replaced.
        std::fs::create_dir_all(d.path().join("in/old")).unwrap();
        let got = receive(&offer, &d.path().join("in"), &mut |_, _| {}).unwrap();
        assert_eq!(got, d.path().join("in/S2"));
        assert_eq!(std::fs::read(got.join("DATA/IO/IO.DAT")).unwrap(), b"io");
        assert_eq!(std::fs::read(got.join("readme.txt")).unwrap(), b"hello");
        assert!(got.join("empty").is_file());
        assert!(!got.join("_CommonRedist").exists(), "store clutter stays behind");
        assert!(!d.path().join("in/old").exists());
        assert!(!d.path().join("in/.receiving").exists());
        shared.stop.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(300));
        drop(shared);
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0, "the temporary zip is deleted");
    }

    #[test]
    fn only_the_files_the_game_needs_are_sent() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("GameData");
        std::fs::create_dir_all(src.join("base")).unwrap();
        for f in ["base/assets0.pk3", "base/assets1.pk3", "base/qconsole.log", "jk2sp.exe", "Movies.bik"] {
            std::fs::write(src.join(f), f).unwrap();
        }
        let r = req(&["base/assets0.pk3"], &["base/*.pk3"]);
        let p = prepare(&src, &r, &d.path().join("scratch"), &mut |_, _| {}).unwrap();
        let (offer, shared) = serve_local(p);
        let got = receive(&offer, &d.path().join("in"), &mut |_, _| {}).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(got.join("base")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["assets0.pk3", "assets1.pk3"]);
        assert_eq!(std::fs::read_dir(&got).unwrap().count(), 1, "only base/");
        shared.stop.store(true, Ordering::Relaxed);
        // A folder without anything the game needs is refused up front.
        assert!(prepare(&src, &req(&["x"], &["*.mix"]), &d.path().join("scratch"), &mut |_, _| {}).is_err());
    }

    #[test]
    fn a_wrong_key_or_a_damaged_offer_gets_nothing() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.bin");
        std::fs::write(&src, b"secret game data").unwrap();
        let p = prepare(&src, &req(&["*"], &[]), d.path(), &mut |_, _| {}).unwrap();
        let (offer, shared) = serve_local(p);
        let wrong = TransferOffer { key: hex::encode([7u8; 32]), ..offer.clone() };
        assert!(receive(&wrong, &d.path().join("x"), &mut |_, _| {}).is_err());
        let tampered = TransferOffer { sha256: "0".repeat(64), ..offer.clone() };
        let e = receive(&tampered, &d.path().join("y"), &mut |_, _| {}).unwrap_err();
        assert!(e.to_string().contains("damaged"), "{e}");
        assert!(!d.path().join("y/a.bin").exists());
        assert_eq!(std::fs::read(receive(&offer, &d.path().join("z"), &mut |_, _| {}).unwrap()).unwrap(), b"secret game data");
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn an_empty_file_is_one_last_frame() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("empty.dat");
        std::fs::write(&src, b"").unwrap();
        let p = prepare(&src, &req(&["*"], &[]), d.path(), &mut |_, _| {}).unwrap();
        let (offer, shared) = serve_local(p);
        assert_eq!(std::fs::read(receive(&offer, &d.path().join("in"), &mut |_, _| {}).unwrap()).unwrap(), b"");
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn nobody_listening_says_so() {
        let d = tempfile::tempdir().unwrap();
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let p = Prepared { path: d.path().join("x"), name: "x".into(), kind: "file", size: 1, sha256: "0".repeat(64), temp: false };
        let o = TransferOffer { device: "steamdeck".into(), ..offer_for(&p, &[1u8; 32], vec![dead]) };
        let e = receive(&o, &d.path().join("in"), &mut |_, _| {}).unwrap_err().to_string();
        assert!(e.contains("steamdeck") && e.contains("same network"), "{e}");
    }
}
