//! Hosted releases end to end: the real server binary, `publish`, the public
//! routes, `install` and `install_build`, on a server that never needs GitHub.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::identity::Identity;
use warpzone_core::install;
use warpzone_core::protocol::api::{ChangelogEntry, ReleaseInfo, UpdateInfo};
use warpzone_core::protocol::descriptor::GameDescriptor;
use warpzone_core::publish::{self, Release};

const TOKEN: &str = "a-test-token-of-reasonable-length";

/// A release with player-facing notes, as every publish needs them.
fn notes_ok() -> Release {
    // Rules numbers as one release of several games lists them.
    Release { notes: "Four players can now share one screen, and the menu remembers your last game.".into(), rules: vec!["s2".into(), "w".into()], ..Default::default() }
}

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A hosted game"
[install]
hosted = true
prerelease = true
assets = { linux = "demo-*-linux-x86_64.tar.gz", android = "demo-*.apk" }
[launch]
exec = { linux = "*/demo.sh" }
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
"#;

struct Server {
    child: Child,
    url: String,
    addr: String,
    dir: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start(token: bool) -> Server {
    start_with(token, "", "")
}

/// `top` goes to the top level of `server.toml`, `tail` after `[launcher]`.
fn start_with(token: bool, top: &str, tail: &str) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let (http, udp) = (free_port(), free_port());
    let url = format!("http://127.0.0.1:{http}");
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("staff.toml"), "").unwrap();
    let publish = if token {
        std::fs::write(dir.path().join("publish-token"), format!("{TOKEN}\n")).unwrap();
        "publish_token_file = \"publish-token\"\n"
    } else {
        ""
    };
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            "{top}\npublic_url = \"{url}\"\nhttp_listen = \"127.0.0.1:{http}\"\nudp_listen = \"127.0.0.1:{udp}\"\ndata_dir = \"data\"\ngames_dir = \"games\"\nstaff_file = \"staff.toml\"\n{publish}\n[launcher]\nhosted = true\nprerelease = true\nassets = {{ linux = \"launcher-*-linux.tar.gz\", android = \"launcher-*.apk\" }}\n{tail}"
        ),
    )
    .unwrap();
    let child =
        Command::new(env!("CARGO_BIN_EXE_warpzone-server")).arg("--config").arg(dir.path().join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let mut s = Server { child, url, addr: format!("127.0.0.1:{http}"), dir };
    let t = Instant::now();
    while TcpStream::connect(&s.addr).is_err() {
        assert!(s.child.try_wait().unwrap().is_none(), "server exited at start");
        assert!(t.elapsed() < Duration::from_secs(10), "server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    s
}

/// One raw request: nothing here normalises paths or headers for us.
fn raw(s: &Server, request: &str) -> (u16, String, Vec<u8>) {
    let mut c = TcpStream::connect(&s.addr).unwrap();
    c.write_all(request.as_bytes()).unwrap();
    let mut b = Vec::new();
    c.read_to_end(&mut b).unwrap();
    let split = b.windows(4).position(|w| w == b"\r\n\r\n").expect("a response");
    let head = String::from_utf8_lossy(&b[..split]).to_string();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_lowercase(), b[split + 4..].to_vec())
}

fn request(method: &str, path: &str, token: Option<&str>, headers: &str, body: &[u8]) -> Vec<u8> {
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    let mut r = format!("{method} {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\n{auth}{headers}Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    r.extend_from_slice(body);
    r
}

fn send(s: &Server, r: Vec<u8>) -> (u16, String, Vec<u8>) {
    let mut c = TcpStream::connect(&s.addr).unwrap();
    c.write_all(&r).unwrap();
    let mut b = Vec::new();
    c.read_to_end(&mut b).unwrap();
    let split = b.windows(4).position(|w| w == b"\r\n\r\n").expect("a response");
    let head = String::from_utf8_lossy(&b[..split]).to_string();
    (head.split_whitespace().nth(1).unwrap().parse().unwrap(), head.to_lowercase(), b[split + 4..].to_vec())
}

fn get(s: &Server, path: &str, headers: &str) -> (u16, String, Vec<u8>) {
    raw(s, &format!("GET {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\n{headers}\r\n"))
}

fn json<T: serde::de::DeserializeOwned>(r: (u16, String, Vec<u8>)) -> T {
    assert_eq!(r.0, 200, "{}", String::from_utf8_lossy(&r.2));
    serde_json::from_slice(&r.2).unwrap()
}

fn tarball(path: &Path, version: &str) -> Vec<u8> {
    let mut b = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let script = format!("#!/bin/sh\necho {version}\n");
    let mut h = tar::Header::new_gnu();
    h.set_size(script.len() as u64);
    h.set_mode(0o755);
    h.set_cksum();
    b.append_data(&mut h, format!("demo-{version}/demo.sh"), script.as_bytes()).unwrap();
    let bytes = b.into_inner().unwrap().finish().unwrap();
    std::fs::write(path, &bytes).unwrap();
    bytes
}

fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(b))
}

fn descriptor(dir: &Path, text: &str) -> PathBuf {
    let p = dir.join("descriptor.toml");
    std::fs::write(&p, text).unwrap();
    p
}

/// `demo-<version>-linux-x86_64.tar.gz` and `demo-<version>.apk` in `dir`.
fn build(dir: &Path, version: &str) -> Vec<PathBuf> {
    let tar = dir.join(format!("demo-{version}-linux-x86_64.tar.gz"));
    tarball(&tar, version);
    let apk = dir.join(format!("demo-{version}.apk"));
    std::fs::write(&apk, format!("PK apk {version}").repeat(1000)).unwrap();
    vec![tar, apk]
}

const MINISIGN_ID: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

fn minisign_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[7; 32])
}

/// The public key line, as `minisign -G` prints it.
fn minisign_public() -> String {
    use base64::Engine;
    let bytes = [b"Ed".as_slice(), &MINISIGN_ID, minisign_key().verifying_key().as_bytes()].concat();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// A `.minisig` as `minisign -S` writes it: a prehashed (`ED`) signature.
fn minisign_sign(data: &[u8]) -> String {
    use base64::Engine;
    use blake2::Digest;
    use ed25519_dalek::Signer;
    let b64 = base64::engine::general_purpose::STANDARD;
    let key = minisign_key();
    let signature = key.sign(&blake2::Blake2b512::digest(data)).to_bytes();
    let trusted = "timestamp:0";
    let global = key.sign(&[signature.as_slice(), trusted.as_bytes()].concat()).to_bytes();
    let line = b64.encode([b"ED".as_slice(), &MINISIGN_ID, &signature].concat());
    format!("untrusted comment: test\n{line}\ntrusted comment: {trusted}\n{}\n", b64.encode(global))
}

#[test]
fn publishing_is_off_without_a_token_file() {
    let s = start(false);
    let e = publish::publish(&s.url, TOKEN, "demo", "1.0.0", &notes_ok(), &build(s.dir.path(), "1.0.0"), &mut |_| {}).unwrap_err();
    assert_eq!(e.code(), "not_found", "{e}");
    assert!(e.to_string().contains("publishing is off"), "{e}");
}

#[test]
fn a_game_goes_from_publish_to_installed() {
    let s = start(true);
    let work = tempfile::tempdir().unwrap();
    // SAFETY: the only test here that reads it, before any thread of ours uses it.
    unsafe { std::env::set_var("WARPZONE_HOME", work.path().join("home")) };
    let api = Api::new(&s.url, Arc::new(Identity::generate()));

    // The game does not exist yet: nothing can be uploaded for it.
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.1", &notes_ok(), &build(work.path(), "0.0.1"), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("publish its descriptor first"), "{e}");

    // A wrong token, none at all, and a word too short.
    let bad = publish::publish(&s.url, "wrong-token-of-the-same-sort-x", "demo", "0.0.1", &notes_ok(), &build(work.path(), "0.0.1"), &mut |_| {});
    assert_eq!(bad.unwrap_err().code(), "unauthorized");
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/0.0.1/x.apk", None, "", b"x")).0, 401);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/descriptor", Some("nope"), "", GAME.as_bytes())).0, 401);

    // A descriptor is validated like the catalog's.
    let bad_provenance = GAME.replace("method = \"observation\"", "method = \"guess\"");
    let e = send(&s, request("PUT", "/api/v1/publish/demo/descriptor", Some(TOKEN), "", bad_provenance.as_bytes()));
    assert_eq!(e.0, 400);
    assert!(String::from_utf8_lossy(&e.2).contains("provenance.method"), "{}", String::from_utf8_lossy(&e.2));
    let other = GAME.replace("id = \"demo\"", "id = \"other\"");
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/descriptor", Some(TOKEN), "", other.as_bytes())).0, 400);
    let github = GAME.replace("hosted = true", "github = \"o/r\"");
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/descriptor", Some(TOKEN), "", github.as_bytes())).0, 400);

    // The first release brings its descriptor.
    let rel = Release {
        prerelease: true,
        name: "First".into(),
        notes: "Rooms now show who is ready, and the host can start once everybody is.".into(),
        descriptor: Some(descriptor(work.path(), GAME)),
        art: None,
        rules: vec!["s2".into(), "w".into()],
        notes_i18n: Default::default(),
        files_at: None,
    };
    let files = build(work.path(), "0.0.1");
    let done = publish::publish(&s.url, TOKEN, "demo", "0.0.1", &rel, &files, &mut |_| {}).unwrap();
    assert_eq!(done.latest.as_deref(), Some("0.0.1"));
    assert!(s.dir.path().join("games/demo.toml").is_file());
    assert_eq!(api.games().unwrap().iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["demo"]);

    // The release as a launcher reads it.
    let r: ReleaseInfo = json(get(&s, "/api/v1/games/demo/release", ""));
    assert_eq!(
        (r.version.as_str(), r.name.as_str(), r.notes.as_str()),
        ("0.0.1", "First", "Rooms now show who is ready, and the host can start once everybody is.")
    );
    assert!(r.hosted && r.prerelease);
    assert_eq!(r.rules, ["s2", "w"]);
    assert!(api.release_for_rules("demo", "w").unwrap().is_some_and(|e| e.version == "0.0.1" && e.rules == ["s2", "w"]));
    assert!(r.published.starts_with("20") && r.published.ends_with('Z'), "{}", r.published);
    let (linux, android) = (&r.assets["linux"], &r.assets["android"]);
    assert_eq!(linux.sha256.as_deref(), Some(sha256(&std::fs::read(&files[0]).unwrap()).as_str()));
    assert_eq!(android.size, std::fs::metadata(&files[1]).unwrap().len());
    assert_eq!(android.url, format!("{}/api/v1/releases/demo/0.0.1/demo-0.0.1.apk", s.url));

    // The files are where they are said to be, kept per version.
    assert!(s.dir.path().join("data/releases/demo/0.0.1/demo-0.0.1.apk").is_file());
    assert!(std::fs::read_dir(s.dir.path().join("data/releases/.tmp")).unwrap().next().is_none(), "no upload left behind");

    // Downloads, whole and in ranges.
    let apk = std::fs::read(&files[1]).unwrap();
    let path = "/api/v1/releases/demo/0.0.1/demo-0.0.1.apk";
    let whole = get(&s, path, "");
    assert_eq!((whole.0, whole.2.len()), (200, apk.len()));
    assert_eq!(whole.2, apk);
    assert!(whole.1.contains("content-type: application/vnd.android.package-archive"), "{}", whole.1);
    assert!(whole.1.contains("accept-ranges: bytes"), "{}", whole.1);
    assert!(whole.1.contains(&format!("x-warpzone-sha256: {}", sha256(&apk))), "{}", whole.1);
    let part = get(&s, path, "Range: bytes=10-19\r\n");
    assert_eq!((part.0, part.2.as_slice()), (206, &apk[10..20]));
    assert!(part.1.contains(&format!("content-range: bytes 10-19/{}", apk.len())), "{}", part.1);
    assert_eq!(get(&s, path, "Range: bytes=-5\r\n").2, &apk[apk.len() - 5..]);
    let tail = get(&s, path, &format!("Range: bytes={}-\r\n", apk.len() - 1));
    assert_eq!((tail.0, tail.2.len()), (206, 1));
    let out = get(&s, path, &format!("Range: bytes={}-\r\n", apk.len()));
    assert_eq!(out.0, 416);
    assert!(out.1.contains(&format!("content-range: bytes */{}", apk.len())), "{}", out.1);
    assert_eq!(get(&s, path, "Range: bytes=0-1,4-5\r\nIf-Range: \"other\"\r\n").0, 200);
    let head = raw(&s, &format!("HEAD {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n"));
    assert!(head.1.contains(&format!("content-length: {}", apk.len())), "{}", head.1);

    // Nothing leaves its directory, whatever the URL says.
    std::fs::write(s.dir.path().join("data/secret"), "secret").unwrap();
    for path in [
        "/api/v1/releases/demo/0.0.1/release.json",
        "/api/v1/releases/demo/0.0.1/..%2F..%2Fsecret",
        "/api/v1/releases/demo/..%2F..%2F/secret",
        "/api/v1/releases/..%2F..%2Fdata/0.0.1/secret",
        "/api/v1/releases/demo/0.0.1/%2e%2e%2f%2e%2e%2fsecret",
        "/api/v1/releases/.tmp/0.0.1/x",
        "/api/v1/releases/demo/9.9.9/demo-0.0.1.apk",
    ] {
        assert_eq!(get(&s, path, "").0, 404, "{path}");
    }
    for path in [
        "/api/v1/publish/demo/0.0.2/..%2F..%2Fescaped",
        "/api/v1/publish/demo/..%2F..%2Fx/asset",
        "/api/v1/publish/demo/0.0.2/.hidden",
        "/api/v1/publish/demo/0.0.2/release.json",
        "/api/v1/publish/..%2Fx/0.0.2/asset",
        "/api/v1/publish/demo/not-a-version/asset",
    ] {
        assert_eq!(send(&s, request("PUT", path, Some(TOKEN), "", b"x")).0, 400, "{path}");
    }
    assert!(!s.dir.path().join("data/escaped").exists());

    // Damage on the way is noticed; a retry of the same version is fine until finalised.
    let bad = request("PUT", "/api/v1/publish/demo/0.0.2/demo-0.0.2.apk", Some(TOKEN), &format!("x-warpzone-sha256: {}\r\n", "0".repeat(64)), b"data");
    assert_eq!(send(&s, bad).0, 400);
    let lost = s.dir.path().join("data/releases/demo/0.0.2/demo-0.0.2.apk");
    assert!(!lost.exists(), "a damaged upload is not kept");

    // Nothing goes live without an asset for a platform.
    let junk = work.path().join("notes.txt");
    std::fs::write(&junk, "x").unwrap();
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.3", &notes_ok(), &[junk], &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("no asset matches"), "{e}");
    assert_eq!(get(&s, "/api/v1/games/demo/releases/0.0.3", "").0, 404, "a draft is not a release");

    // Installing: verified against the server's hash, from nothing but the server.
    let desc: GameDescriptor = api.game("demo").unwrap();
    let release = api.release("demo").unwrap();
    let inst = install::install(&api, &desc, &release, &mut |_| {}).unwrap();
    assert_eq!((inst.version.as_str(), inst.verified_by.as_str()), ("0.0.1", "server-sha256"));
    assert_eq!(inst.sha256, release.assets["linux"].sha256.clone().unwrap());
    assert!(install::executable(&desc, &inst).unwrap().ends_with("demo-0.0.1/demo.sh"));

    // The next version is an update.
    let u: UpdateInfo = json(get(&s, "/api/v1/games/demo/updates?current=0.0.1", ""));
    assert!(!u.update_available);
    let notes = Release { prerelease: true, notes: "Better controller support: every pad is found again after it is unplugged.".into(), ..notes_ok() };
    publish::publish(&s.url, TOKEN, "demo", "0.0.2", &notes, &build(work.path(), "0.0.2"), &mut |_| {}).unwrap();
    let u = api.updates("demo", "0.0.1").unwrap();
    assert!(u.update_available);
    assert_eq!(u.latest.as_ref().unwrap().version, "0.0.2");
    assert_eq!(u.changes.iter().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["0.0.2"]);
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog", ""));
    assert_eq!(log.iter().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["0.0.2", "0.0.1"]);
    assert_eq!((log[0].notes.as_str(), log[0].name.as_str()), ("Better controller support: every pad is found again after it is unplugged.", "0.0.2"));

    // Corrupt in the middle: the launcher refuses it and keeps what it has.
    let again = api.release("demo").unwrap();
    let mut wrong = again.clone();
    wrong.assets.get_mut("linux").unwrap().sha256 = Some("1".repeat(64));
    assert!(install::install(&api, &desc, &wrong, &mut |_| {}).unwrap_err().to_string().contains("checksum mismatch"));
    assert_eq!(install::installed("demo").unwrap().version, "0.0.1");
    assert_eq!(install::install(&api, &desc, &again, &mut |_| {}).unwrap().version, "0.0.2");

    // A published version never changes; an old one keeps its notes but not
    // its files (2026-11-24: only the newest stays on the server).
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.1", &notes, &build(work.path(), "0.0.1"), &mut |_| {}).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
    let r = api.release_version("demo", "0.0.1").unwrap();
    assert_eq!(r.notes, "Rooms now show who is ready, and the host can start once everybody is.");
    assert!(r.assets.is_empty(), "{:?}", r.assets);
    assert!(install::release_of(&api, &desc, "0.0.1").unwrap().assets.is_empty());
    assert_eq!(get(&s, &format!("/api/v1/releases/demo/0.0.1/{}", files[0].file_name().unwrap().to_str().unwrap()), "").0, 404);
    assert_eq!(api.release_version("demo", "..%2F").unwrap_err().code(), "not_found");
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog", ""));
    assert_eq!(log.len(), 2, "the changelog keeps the pruned release");

    // A replay's build that is no longer on the server is not installed, and
    // the current one stays current.
    install::uninstall("demo").unwrap();
    assert_eq!(install::install(&api, &desc, &again, &mut |_| {}).unwrap().version, "0.0.2");
    assert!(install::install_build(&api, &desc, "0.0.1", &mut |_| {}).is_err());
    assert_eq!(install::installed("demo").unwrap().version, "0.0.2");

    // An older version published late does not become the newest.
    let late = publish::publish(&s.url, TOKEN, "demo", "0.0.1-rc.1", &notes_ok(), &build(work.path(), "0.0.1-rc.1"), &mut |_| {}).unwrap();
    assert_eq!(late.latest.as_deref(), Some("0.0.2"));
    assert!(late.release.prerelease, "a semver prerelease is one, flag or not");
    assert_eq!(api.release("demo").unwrap().version, "0.0.2");

    // A hidden prerelease is said to be hidden.
    let strict = GAME.replace("prerelease = true", "prerelease = false");
    let rel = Release { prerelease: true, descriptor: Some(descriptor(work.path(), &strict)), ..notes_ok() };
    let hidden = publish::publish(&s.url, TOKEN, "demo", "0.0.4", &rel, &build(work.path(), "0.0.4"), &mut |_| {}).unwrap();
    assert_eq!(hidden.latest, None);
    assert_eq!(get(&s, "/api/v1/games/demo/release", "").0, 404);
    assert_eq!(api.release_version("demo", "0.0.4").unwrap().version, "0.0.4");
    let full = publish::publish(&s.url, TOKEN, "demo", "0.0.5", &notes_ok(), &build(work.path(), "0.0.5"), &mut |_| {}).unwrap();
    assert_eq!(full.latest.as_deref(), Some("0.0.5"));

    // Art for the website.
    let art = work.path().join("art.jpg");
    std::fs::write(&art, [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]).unwrap();
    let rel = Release { art: Some(art), ..notes_ok() };
    publish::publish(&s.url, TOKEN, "demo", "0.0.6", &rel, &build(work.path(), "0.0.6"), &mut |_| {}).unwrap();
    assert_eq!(get(&s, "/art/demo.jpg", "").2, [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/art", Some(TOKEN), "", b"<svg>")).0, 400);

    // The launcher-only tile: in the API's catalog for new clients, never on the website.
    assert!(api.game("demo").unwrap().tile.is_none());
    let png = b"\x89PNG\r\n\x1a\nnot really".to_vec();
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/tile", None, "", &png)).0, 401);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/tile", Some(TOKEN), "", b"<svg>")).0, 400);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/nope/tile", Some(TOKEN), "", &png)).0, 404);
    let hash = publish::set_tile(&s.url, TOKEN, "demo", Some(&png)).unwrap().expect("a hash");
    assert_eq!(api.game("demo").unwrap().tile.as_deref(), Some(hash.as_str()));
    assert_eq!(api.games().unwrap().iter().find(|g| g.id == "demo").unwrap().tile.as_deref(), Some(hash.as_str()));
    let (status, head, body) = get(&s, "/api/v1/games/demo/tile", "");
    assert_eq!((status, body), (200, png.clone()));
    assert!(head.contains("content-type: image/png"));
    let old: serde_json::Value = json(get(&s, "/api/v1/games/demo", "User-Agent: warpzone-core/0.3.6\r\n"));
    assert!(old.get("tile").is_none(), "older clients deny unknown fields");
    for page in ["/", "/games/demo"] {
        let html = String::from_utf8_lossy(&get(&s, page, "").2).to_string();
        assert!(!html.contains("/tile") && !html.contains(&hash), "{page} shows the tile");
    }
    publish::set_tile(&s.url, TOKEN, "demo", None).unwrap();
    assert!(api.game("demo").unwrap().tile.is_none());
    assert_eq!(get(&s, "/api/v1/games/demo/tile", "").0, 404);

    // A minisign key still counts: an unsigned or wrongly signed asset does not install.
    let public = minisign_public();
    let signed = GAME.replace("hosted = true", &format!("hosted = true\nminisign_key = \"{public}\""));
    let rel = Release { descriptor: Some(descriptor(work.path(), &signed)), ..notes_ok() };
    let mut assets = build(work.path(), "0.1.0");
    publish::publish(&s.url, TOKEN, "demo", "0.1.0", &rel, &assets, &mut |_| {}).unwrap();
    let desc: GameDescriptor = api.game("demo").unwrap();
    assert!(install::install(&api, &desc, &api.release("demo").unwrap(), &mut |_| {}).is_err(), "no signature, no install");
    assert_eq!(install::installed("demo").unwrap().version, "0.0.2");
    assets = build(work.path(), "0.2.0");
    let sig = assets[0].with_extension("gz.minisig");
    std::fs::write(&sig, minisign_sign(&std::fs::read(&assets[0]).unwrap())).unwrap();
    assets.push(sig);
    publish::publish(&s.url, TOKEN, "demo", "0.2.0", &notes_ok(), &assets, &mut |_| {}).unwrap();
    assert_eq!(install::install(&api, &desc, &api.release("demo").unwrap(), &mut |_| {}).unwrap().version, "0.2.0");

    // The launcher: the same, under its own name, and a stable address for it.
    assert_eq!(get(&s, "/api/v1/games/launcher/release", "").0, 404);
    assert_eq!(get(&s, "/download/android", "").0, 404);
    assert!(String::from_utf8_lossy(&get(&s, "/download", "").2).contains("Warpzone"));
    let linux = work.path().join("launcher-0.9.0-linux.tar.gz");
    tarball(&linux, "0.9.0");
    let apk = work.path().join("launcher-0.9.0.apk");
    std::fs::write(&apk, "PK launcher").unwrap();
    let done = publish::publish(&s.url, TOKEN, "@launcher", "0.9.0", &Release { prerelease: true, ..notes_ok() }, &[linux, apk], &mut |_| {}).unwrap();
    assert_eq!(done.latest.as_deref(), Some("0.9.0"));
    assert!(s.dir.path().join("data/releases/@launcher/0.9.0/launcher-0.9.0.apk").is_file());
    let u = api.updates("launcher", "0.3.0").unwrap();
    assert!(u.update_available);
    let latest = u.latest.unwrap();
    assert!(latest.hosted);
    assert_eq!(latest.assets["android"].url, format!("{}/api/v1/releases/launcher/0.9.0/launcher-0.9.0.apk", s.url));
    assert_eq!(get(&s, &latest.assets["android"].url[s.url.len()..], "").2, b"PK launcher");
    let page = String::from_utf8_lossy(&get(&s, "/download", "").2).to_string();
    assert!(page.contains("/api/v1/releases/launcher/0.9.0/launcher-0.9.0.apk"), "{page}");
    // Beside the downloads, the source and every release on GitHub (2026-12-25).
    assert!(page.contains(r#"<a href="https://github.com/warpzone-gg/warpzone">Warpzone is open source (MIT): source code and all releases on GitHub</a>"#), "{page}");
    let moved = get(&s, "/download/android", "");
    assert_eq!(moved.0, 307);
    assert!(moved.1.contains("location: http://"), "{}", moved.1);
    assert!(moved.1.contains("/api/v1/releases/launcher/0.9.0/launcher-0.9.0.apk"), "{}", moved.1);
    assert!(raw(&s, "GET /api/v1/info HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n").2.windows(7).any(|w| w == b"publish"));

    // The stored record survives a restart: what is on disk is the release.
    let again = api.release("demo").unwrap();
    let dir_releases: serde_json::Value = serde_json::from_slice(&std::fs::read(s.dir.path().join("data/releases/demo/0.2.0/release.json")).unwrap()).unwrap();
    assert_eq!(dir_releases["finalised"], true);
    assert_eq!(again.version, "0.2.0");
}

/// One asset may be large, and the server must not hold it in memory.
#[test]
fn large_uploads_stream_and_stop_at_the_limit() {
    let s = start(true);
    std::fs::write(s.dir.path().join("games/demo.toml"), GAME).unwrap();
    // The directory listing reloads the games.
    get(&s, "/api/v1/games", "");
    let path = "/api/v1/publish/demo/1.0.0/demo-1.0.0.apk";
    let limit = 1024 * 1024 * 1024u64;

    // A declared size above the limit is refused without reading anything.
    let head = format!("PUT {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: {}\r\n\r\n", limit + 1);
    assert_eq!(raw(&s, &head).0, 413);

    // Chunked, without a declared size: it stops when the limit passes.
    let mut c = TcpStream::connect(&s.addr).unwrap();
    c.write_all(
        format!("PUT {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\nAuthorization: Bearer {TOKEN}\r\nTransfer-Encoding: chunked\r\n\r\n").as_bytes(),
    )
    .unwrap();
    let chunk = vec![7u8; 4 * 1024 * 1024];
    let mut frame = format!("{:x}\r\n", chunk.len()).into_bytes();
    frame.extend_from_slice(&chunk);
    frame.extend_from_slice(b"\r\n");
    let mut sent = 0u64;
    while sent <= limit && c.write_all(&frame).is_ok() {
        sent += chunk.len() as u64;
    }
    let _ = c.write_all(b"0\r\n\r\n");
    let mut b = Vec::new();
    let _ = c.read_to_end(&mut b);
    assert!(String::from_utf8_lossy(&b).starts_with("HTTP/1.1 413"), "{}", String::from_utf8_lossy(&b[..b.len().min(200)]));
    assert!(sent >= limit, "the server stopped reading early, after {sent}");

    let status = std::fs::read_to_string(format!("/proc/{}/status", s.child.id())).unwrap();
    let peak: u64 = status.lines().find_map(|l| l.strip_prefix("VmHWM:")).unwrap().split_whitespace().next().unwrap().parse().unwrap();
    assert!(peak < 200 * 1024, "the server's memory peaked at {peak} KiB");
    assert!(std::fs::read_dir(s.dir.path().join("data/releases/.tmp")).unwrap().next().is_none(), "what was refused is gone");
    assert!(!s.dir.path().join("data/releases/demo/1.0.0/demo-1.0.0.apk").exists());
}

#[test]
fn notes_must_be_for_players_and_can_be_replaced() {
    let s = start(true);
    let work = tempfile::tempdir().unwrap();
    let rel = Release { prerelease: true, descriptor: Some(descriptor(work.path(), GAME)), ..notes_ok() };
    publish::publish(&s.url, TOKEN, "demo", "0.0.1", &rel, &build(work.path(), "0.0.1"), &mut |_| {}).unwrap();
    // A comparison link is refused before anything is uploaded.
    let link = Release { notes: "**Full Changelog**: https://github.com/o/r/compare/v0.0.1...v0.0.2".into(), ..Default::default() };
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.2", &link, &build(work.path(), "0.0.2"), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("comparison link"), "{e}");
    // The notes of a published version can be rewritten; the server refuses a bare link there too.
    let none = std::collections::BTreeMap::new();
    assert!(publish::set_notes(&s.url, TOKEN, "demo", "0.0.1", "see https://example.org", &none).is_err());
    let better = "New in this version: rooms show who is ready, and hosts can start once everybody is.";
    publish::set_notes(&s.url, TOKEN, "demo", "0.0.1", better, &none).unwrap();
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog", ""));
    assert_eq!(log[0].notes, better);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/0.0.1/notes", Some("wrong-token-of-the-same-sort-x"), "", better.as_bytes())).0, 401);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/9.9.9/notes", Some(TOKEN), "", better.as_bytes())).0, 404);

    // Notes in several languages (0.3.88): a JSON file per version, a folder of <lang>.md.
    let de = "Neu in dieser Version: Räume zeigen, wer bereit ist, und der Host kann starten, sobald alle es sind.";
    let file = work.path().join("whats-new.json");
    std::fs::write(&file, serde_json::json!({ "0.0.2": { "en": better, "de": de }, "0.0.1": { "en": "old" } }).to_string()).unwrap();
    let (en, i18n) = publish::read_notes(&file, "0.0.2").unwrap();
    assert_eq!((en.as_str(), i18n.len()), (better, 2));
    assert_eq!(publish::read_notes(&file, "0.0.1").unwrap().1.len(), 0, "English alone is plain notes");
    assert!(publish::read_notes(&file, "0.0.9").is_err());
    let folder = work.path().join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("de.md"), de).unwrap();
    assert!(publish::read_notes(&folder, "0.0.2").is_err(), "English is needed");
    std::fs::write(folder.join("en.md"), better).unwrap();
    assert_eq!(publish::read_notes(&folder, "0.0.2").unwrap(), (en.clone(), i18n.clone()));
    let rel = Release { notes: en, notes_i18n: i18n.clone(), ..Default::default() };
    publish::publish(&s.url, TOKEN, "demo", "0.0.2", &rel, &build(work.path(), "0.0.2"), &mut |_| {}).unwrap();
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog", ""));
    assert_eq!((log[0].notes.as_str(), log[0].notes_i18n.get("de").map(String::as_str)), (better, Some(de)));
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog?lang=de-AT", ""));
    assert_eq!(log[0].notes, de, "?lang= picks the language");
    assert_eq!(log[1].notes, better, "English where a release has no other");
    let u: serde_json::Value = json(get(&s, "/api/v1/games/demo/updates?current=0.0.1&lang=de", ""));
    assert_eq!(u["changes"][0]["notes"], de);
    assert_eq!(warpzone_protocol::api::notes_in(&log[0].notes, &log[0].notes_i18n, &["fr", "de"]), de);
    // Replaced as a map, too.
    let fr = std::collections::BTreeMap::from([("en".to_string(), better.to_string()), ("fr".to_string(), "Nouveau : les salons montrent qui est prêt.".to_string())]);
    publish::set_notes(&s.url, TOKEN, "demo", "0.0.2", better, &fr).unwrap();
    let log: Vec<ChangelogEntry> = json(get(&s, "/api/v1/games/demo/changelog?lang=fr", ""));
    assert!(log[0].notes.starts_with("Nouveau"), "{:?}", log[0]);
    assert!(publish::set_notes(&s.url, TOKEN, "demo", "0.0.2", better, &std::collections::BTreeMap::from([("de".to_string(), de.to_string())])).is_err());
}

#[test]
fn achievement_icons_go_up_with_the_descriptor() {
    let s = start(true);
    let work = tempfile::tempdir().unwrap();
    let game = format!(
        "{GAME}\n[[achievements]]\nid = \"first\"\nicon = \"achievements/first.png\"\nname = {{ en = \"First\" }}\ndescription = {{ en = \"Do it\" }}\n\
         [[achievements]]\nid = \"packed\"\nicon = \"demo-*/art/packed.png\"\nname = {{ en = \"Packed\" }}\ndescription = {{ en = \"In the package\" }}\n\
         [[achievements]]\nid = \"elsewhere\"\nicon = \"achievements/missing.png\"\nname = {{ en = \"Elsewhere\" }}\ndescription = {{ en = \"Not here\" }}\n"
    );
    let png = b"\x89PNG\r\n\x1a\nnot really a picture".to_vec();
    std::fs::create_dir_all(work.path().join("achievements")).unwrap();
    std::fs::write(work.path().join("achievements/first.png"), &png).unwrap();
    let rel = Release { descriptor: Some(descriptor(work.path(), &game)), ..notes_ok() };
    let mut lines = Vec::new();
    publish::publish(&s.url, TOKEN, "demo", "0.0.1", &rel, &build(work.path(), "0.0.1"), &mut |l| lines.push(l.to_string())).unwrap();
    assert!(lines.iter().any(|l| l == "1 achievement icon(s) accepted"), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("achievements/missing.png")), "{lines:?}");

    let got = get(&s, "/api/v1/games/demo/achievements/first/icon", "");
    assert_eq!((got.0, got.2.as_slice()), (200, png.as_slice()));
    assert!(got.1.contains("content-type: image/png"), "{}", got.1);
    assert_eq!(get(&s, "/api/v1/games/demo/achievements/packed/icon", "").0, 404);
    assert_eq!(get(&s, "/api/v1/games/demo/achievements/nope/icon", "").0, 404);

    // Only with the token, only listed achievements, only pictures.
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/achievements/first/icon", None, "", &png)).0, 401);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/achievements/nope/icon", Some(TOKEN), "", &png)).0, 404);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/achievements/first/icon", Some(TOKEN), "", b"<svg/>")).0, 400);
    assert_eq!(send(&s, request("PUT", "/api/v1/publish/demo/achievements/first/icon", Some(TOKEN), "", &vec![0xff; 600 * 1024])).0, 413);

    // A file that is no picture stops wz publish before anything is sent.
    std::fs::write(work.path().join("achievements/first.png"), "text").unwrap();
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.2", &rel, &build(work.path(), "0.0.2"), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("PNG or a JPEG"), "{e}");
    assert_eq!(get(&s, "/api/v1/games/demo/releases/0.0.2", "").0, 404);
}

/// 2026-12-21: launchers built with the access path update from the beta
/// channel (`@launcher-beta`, builds with the key), everybody else from the
/// public one; nobody without the key reaches the beta builds.
#[test]
fn the_launcher_has_a_beta_channel_for_the_access_path() {
    let keydir = tempfile::tempdir().unwrap();
    std::fs::write(keydir.path().join("key"), "the-beta-key-of-this-test-0123").unwrap();
    let s = start_with(
        true,
        &format!("public_games = []\nbeta_key_file = \"{}\"\nbeta_path = \"/k/\"\ntrust_forwarded_for = true", keydir.path().join("key").display()),
        "[launcher_beta]\nhosted = true\nprerelease = true\nassets = { linux = \"launcher-*-linux.tar.gz\" }\n",
    );
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, body: &str| {
        let p = dir.path().join(name);
        std::fs::write(&p, body).unwrap();
        p
    };
    let public = file("launcher-1.0.0-linux.tar.gz", "public build");
    let beta = file("launcher-1.0.0-linux.tar.gz.beta", "beta build");
    let beta_named = dir.path().join("b/launcher-1.0.0-linux.tar.gz");
    std::fs::create_dir_all(beta_named.parent().unwrap()).unwrap();
    std::fs::rename(&beta, &beta_named).unwrap();
    let rel = Release { prerelease: true, ..notes_ok() };
    publish::publish(&s.url, TOKEN, "@launcher", "1.0.0", &rel, &[public], &mut |_| {}).unwrap();
    publish::publish(&s.url, TOKEN, "@launcher-beta", "1.0.0", &rel, &[beta_named], &mut |_| {}).unwrap();

    let body_of = |headers: &str| -> Vec<u8> {
        let r: warpzone_core::protocol::api::ReleaseInfo = json(get(&s, "/api/v1/games/launcher/release", headers));
        let url = &r.assets["linux"].url;
        let path = url.split_once("/api/").map(|(_, p)| format!("/api/{p}")).unwrap();
        let path = path.trim_start_matches("/k/the-beta-key-of-this-test-0123");
        get(&s, path, headers).2
    };
    assert_eq!(body_of(""), b"public build");
    assert_eq!(body_of("X-Warpzone-Beta-Key: the-beta-key-of-this-test-0123\r\n"), b"public build", "the key alone keeps the public build");
    assert_eq!(body_of("X-Warpzone-View: private\r\n"), b"beta build");
    // Through the access path, its links keep the path.
    let r: warpzone_core::protocol::api::ReleaseInfo = json(get(&s, "/api/v1/games/launcher/release", "X-Warpzone-View: private\r\n"));
    assert!(
        r.assets["linux"].url.starts_with(&format!("{}/k/the-beta-key-of-this-test-0123/api/v1/releases/launcher-beta/", s.url)),
        "{}",
        r.assets["linux"].url
    );
    // Without the key, the beta builds are not there at all.
    assert_eq!(get(&s, "/api/v1/releases/launcher-beta/1.0.0/launcher-1.0.0-linux.tar.gz", "").0, 404);
    assert_eq!(get(&s, "/api/v1/games/launcher-beta/release", "").0, 404);
}

#[test]
fn a_late_platform_joins_a_published_version() {
    let s = start(true);
    let work = tempfile::tempdir().unwrap();
    let game = GAME.replace("android = \"demo-*.apk\"", "android = \"demo-*.apk\", macos = \"demo-*-macos.zip\"");
    let mac = |v: &str, tag: &str| {
        let p = work.path().join(format!("demo-{v}{tag}-macos.zip"));
        std::fs::write(&p, format!("PK mac {v}{tag}").repeat(100)).unwrap();
        p
    };
    let rel = Release { descriptor: Some(descriptor(work.path(), &game)), ..notes_ok() };
    let mut first = build(work.path(), "0.0.1");
    first.push(mac("0.0.1", ""));
    publish::publish(&s.url, TOKEN, "demo", "0.0.1", &rel, &first, &mut |_| {}).unwrap();
    // The next version comes without macOS.
    publish::publish(&s.url, TOKEN, "demo", "0.0.2", &notes_ok(), &build(work.path(), "0.0.2"), &mut |_| {}).unwrap();
    let version = |q: &str| json::<ReleaseInfo>(get(&s, &format!("/api/v1/games/demo/release{q}"), "")).version;
    assert_eq!(version(""), "0.0.2");
    assert_eq!(version("?platform=linux"), "0.0.2");
    assert_eq!(version("?platform=deck"), "0.0.2", "the Deck takes Linux's");
    assert_eq!(version("?platform=macos"), "0.0.1", "the newest that has a macOS build");
    assert_eq!(version("?platform=windows"), "0.0.2", "no build anywhere: the newest");
    // 0.0.1 keeps its files for macOS players.
    assert_eq!(get(&s, "/api/v1/releases/demo/0.0.1/demo-0.0.1-macos.zip", "").0, 200);

    // Nothing but a platform's first file can join.
    let add = |v: &str, files: &[PathBuf]| publish::add(&s.url, TOKEN, "demo", v, files, None, &mut |_| {});
    let e = add("0.0.2", &[build(work.path(), "0.0.2b")[0].clone()]).unwrap_err();
    assert!(e.to_string().contains("has a linux build already"), "{e}");
    let stray = work.path().join("demo-0.0.2-notes.txt");
    std::fs::write(&stray, "x").unwrap();
    assert!(add("0.0.2", &[stray]).unwrap_err().to_string().contains("matches no platform"));
    assert!(add("0.0.9", &[mac("0.0.9", "")]).unwrap_err().to_string().contains("not published"));
    let sig = work.path().join("demo-0.0.2-macos.zip.minisig");
    std::fs::write(&sig, "untrusted comment: test\n").unwrap();
    // The signature goes up after its file, whatever the order given.
    add("0.0.2", &[sig, mac("0.0.2", "")]).unwrap();
    assert_eq!(get(&s, "/api/v1/releases/demo/0.0.2/demo-0.0.2-macos.zip.minisig", "").0, 200);
    let r: ReleaseInfo = json(get(&s, "/api/v1/games/demo/releases/0.0.2", ""));
    assert_eq!(r.assets["macos"].name, "demo-0.0.2-macos.zip");
    assert_eq!(r.assets["linux"].name, "demo-0.0.2-linux-x86_64.tar.gz", "the others stay");
    assert_eq!((r.notes.as_str(), r.rules.clone()), (notes_ok().notes.as_str(), notes_ok().rules));
    assert_eq!(version("?platform=macos"), "0.0.2");
    let e = add("0.0.2", &[mac("0.0.2", "-again")]).unwrap_err();
    assert!(e.to_string().contains("has a macos build already"), "{e}");
    assert_eq!(e.code(), "conflict");
    let e = add("0.0.2", &[mac("0.0.2", "")]).unwrap_err();
    assert!(e.to_string().contains("already part of"), "{e}");
    // 0.0.1 is not needed for anything any more: only its notes are kept.
    let list: Vec<warpzone_core::protocol::api::ReleaseEntry> = json(get(&s, "/api/v1/games/demo/releases", ""));
    assert!(list.iter().any(|e| e.version == "0.0.1" && !e.kept), "{list:?}");
    assert!(add("0.0.1", &[work.path().join("demo-0.0.1.apk")]).unwrap_err().to_string().contains("no files any more"));
    // Publishing a published version again is still refused.
    let e = publish::publish(&s.url, TOKEN, "demo", "0.0.2", &notes_ok(), &build(work.path(), "0.0.2"), &mut |_| {}).unwrap_err();
    assert_eq!(e.code(), "conflict", "{e}");
}

/// A stand-in for GitHub's release downloads: serves `dir` over plain HTTP
/// (HEAD and GET), 404 for anything else.
fn file_server(dir: PathBuf) -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let mut c = c;
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).is_ok_and(|n| n == 1) {
                    head.push(b[0]);
                }
                let text = String::from_utf8_lossy(&head).to_string();
                let mut words = text.split_whitespace();
                let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
                let file = (!path.contains("..")).then(|| dir.join(path.trim_start_matches('/'))).filter(|p| p.is_file());
                match file {
                    Some(f) => {
                        let bytes = std::fs::read(f).unwrap();
                        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
                        if method == "GET" {
                            let _ = c.write_all(&bytes);
                        }
                    }
                    None => {
                        let _ = write!(c, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                }
            });
        }
    });
    url
}

#[test]
fn files_that_lie_elsewhere() {
    let gh = tempfile::tempdir().unwrap();
    let at = file_server(gh.path().to_path_buf());
    let s = start_with(true, &format!("release_files_at = [\"{at}/\"]"), "");
    let work = tempfile::tempdir().unwrap();
    let base = |tag: &str| format!("{at}/o/r/releases/download/{tag}");
    // The release's files as the GitHub release holds them.
    let mirror = |files: &[PathBuf], tag: &str| {
        let d = gh.path().join(format!("o/r/releases/download/{tag}"));
        std::fs::create_dir_all(&d).unwrap();
        for f in files {
            std::fs::copy(f, d.join(f.file_name().unwrap())).unwrap();
        }
    };
    let on_disk = |v: &str| std::fs::read_dir(s.dir.path().join(format!("data/releases/demo/{v}"))).unwrap().flatten().filter(|e| e.file_name() != "release.json").count();

    // Published with --files-at: listed, checked, not stored.
    let first = build(work.path(), "0.1.0");
    mirror(&first, "v0.1.0");
    let rel = Release { descriptor: Some(descriptor(work.path(), GAME)), files_at: Some(base("v0.1.0")), ..notes_ok() };
    let done = publish::publish(&s.url, TOKEN, "demo", "0.1.0", &rel, &first, &mut |_| {}).unwrap();
    let linux = &done.release.assets["linux"];
    assert_eq!(linux.url, format!("{}/demo-0.1.0-linux-x86_64.tar.gz", base("v0.1.0")));
    assert_eq!(linux.size, std::fs::metadata(&first[0]).unwrap().len());
    assert_eq!(on_disk("0.1.0"), 0, "no file on the server");
    // Old launchers ask the server: a redirect.
    let (code, head, _) = get(&s, "/api/v1/releases/demo/0.1.0/demo-0.1.0.apk", "");
    assert_eq!(code, 302);
    assert!(head.contains(&format!("location: {}/demo-0.1.0.apk", base("v0.1.0")).to_lowercase()), "{head}");

    // Refused: a size that is not the one there, a file not there, an address elsewhere.
    let second = build(work.path(), "0.2.0");
    mirror(&second[..1], "v0.2.0");
    std::fs::write(gh.path().join("o/r/releases/download/v0.2.0/demo-0.2.0-linux-x86_64.tar.gz"), b"other").unwrap();
    let e = publish::publish(&s.url, TOKEN, "demo", "0.2.0", &Release { files_at: Some(base("v0.2.0")), ..notes_ok() }, &second, &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("bytes there"), "{e}");
    let e = publish::publish(&s.url, TOKEN, "demo", "0.2.0", &Release { files_at: Some(base("v9")), ..notes_ok() }, &second, &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("not there"), "{e}");
    let e = publish::publish(&s.url, TOKEN, "demo", "0.2.0", &Release { files_at: Some("https://example.org/x".into()), ..notes_ok() }, &second, &mut |_| {})
        .unwrap_err();
    assert!(e.to_string().contains("may only lie under"), "{e}");

    // Uploaded as always, then moved: the hashes must be the published ones.
    publish::publish(&s.url, TOKEN, "demo", "0.2.0", &notes_ok(), &second, &mut |_| {}).unwrap();
    assert_eq!(on_disk("0.2.0"), 2);
    let e = publish::files_at(&s.url, TOKEN, "demo", "0.2.0", &base("v0.2.0"), &[]).unwrap_err();
    assert!(e.to_string().contains("is not the published"), "{e}");
    assert_eq!(on_disk("0.2.0"), 2, "nothing goes before every file is checked");
    mirror(&second, "v0.2.0");
    let moved = publish::files_at(&s.url, TOKEN, "demo", "0.2.0", &base("v0.2.0"), &[]).unwrap();
    assert_eq!(moved.moved.len(), 2);
    assert!(moved.freed > 0);
    assert_eq!(on_disk("0.2.0"), 0);
    let again = publish::files_at(&s.url, TOKEN, "demo", "0.2.0", &base("v0.2.0"), &[]).unwrap();
    assert_eq!((again.moved.len(), again.freed), (2, 0), "asked again: done already");
    let r: ReleaseInfo = json(get(&s, "/api/v1/games/demo/releases/0.2.0", ""));
    assert_eq!(r.assets["android"].url, format!("{}/demo-0.2.0.apk", base("v0.2.0")));
    assert_eq!(r.rules, notes_ok().rules, "everything else stays");

    // They take no space: newer releases do not prune them.
    publish::publish(&s.url, TOKEN, "demo", "0.3.0", &notes_ok(), &build(work.path(), "0.3.0"), &mut |_| {}).unwrap();
    let list: Vec<warpzone_core::protocol::api::ReleaseEntry> = json(get(&s, "/api/v1/games/demo/releases", ""));
    for v in ["0.1.0", "0.2.0"] {
        let e = list.iter().find(|e| e.version == v).unwrap();
        assert!(e.kept && e.elsewhere == 2 && e.bytes == 0, "{e:?}");
    }
    // --add with --files-at.
    let mac = work.path().join("demo-0.1.0-macos.zip");
    std::fs::write(&mac, "mac").unwrap();
    let e = publish::add(&s.url, TOKEN, "demo", "0.1.0", &[mac], Some(&base("v0.1.0")), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("matches no platform"), "{e}");
}

#[test]
fn a_report_carries_files_that_only_a_publish_token_reads() {
    use warpzone_protocol::api::{FeedbackFile, FeedbackResponse, ServerInfo};
    let s = start(true);
    let info: ServerInfo = json(get(&s, "/api/v1/info", ""));
    assert!(info.features.iter().any(|f| f == "feedback_files"));
    let l = info.limits.feedback_files.expect("limits");
    let report = br#"{"game": "warpzone", "kind": "bug", "title": "timer covers messages", "detail": "files: picture.png log.txt"}"#;
    let r: FeedbackResponse = json(send(&s, request("POST", "/api/v1/feedback", None, "Content-Type: application/json\r\n", report)));
    let key = r.upload_key.clone().expect("a key for a new report");
    assert_eq!(r.upload.as_deref(), Some(key.as_str()), "the old name too");
    let put = |name: &str, key: &str, body: &[u8]| send(&s, request("PUT", &format!("/api/v1/feedback/{}/files/{name}", r.id), None, &format!("x-upload-key: {key}\r\n"), body)).0;
    assert_eq!(put("picture.png", &key, b"\x89PNG..."), 200);
    assert_eq!(put("log.txt", &key, b"line 1\n"), 200);
    assert_eq!(put("log.txt", "wrong", b"x"), 403);
    assert_eq!(put(".key", &key, b"x"), 400);
    assert_eq!(put("big.bin", &key, &vec![0u8; l.each as usize + 1]), 413);
    // The same report again is counted and gets no key.
    let again: FeedbackResponse = json(send(&s, request("POST", "/api/v1/feedback", None, "Content-Type: application/json\r\n", report)));
    assert!(again.duplicate && again.upload_key.is_none() && again.upload.is_none());
    // Reading takes a publish token.
    let list = format!("/api/v1/feedback/{}/files", r.id);
    assert_eq!(send(&s, request("GET", &list, None, "", b"")).0, 401);
    let files: Vec<FeedbackFile> = json(send(&s, request("GET", &list, Some(TOKEN), "", b"")));
    assert_eq!(files.iter().map(|f| (f.name.as_str(), f.size)).collect::<Vec<_>>(), [("log.txt", 7), ("picture.png", 7)]);
    let got = send(&s, request("GET", &format!("{list}/log.txt"), Some(TOKEN), "", b""));
    assert_eq!((got.0, got.2.as_slice()), (200, &b"line 1\n"[..]));
    assert_eq!(send(&s, request("GET", &format!("{list}/.key"), Some(TOKEN), "", b"")).0, 404);
}
