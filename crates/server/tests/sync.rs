//! Local accounts and sync against the real server binary over loopback:
//! the `/api/v1/sync` routes (revisions, conflicts, quotas, auth), local
//! players in rooms, and `warpzone_core::{accounts, sync}` end to end
//! (offline journal → flush, two devices, several accounts on one machine).

use serde_json::{Value, json};
use std::net::{TcpListener, UdpSocket};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};
use warpzone_core::accounts::{AccountState, Accounts, PRIMARY, RegisterOutcome};
use warpzone_core::api::Api;
use warpzone_core::identity::Identity;
use warpzone_core::protocol::api::*;
use warpzone_core::protocol::sync::*;
use warpzone_core::sync::{Choice, SaveState};

struct Server {
    child: Child,
    url: String,
    dir: tempfile::TempDir,
    http: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Tests start their servers in parallel: no port is given out twice, or two of
/// them could end up sharing one server.
fn unused(next: impl Fn() -> u16) -> u16 {
    static GIVEN: std::sync::Mutex<std::collections::BTreeSet<u16>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    loop {
        let port = next();
        if GIVEN.lock().unwrap().insert(port) {
            return port;
        }
    }
}

fn free_tcp() -> u16 {
    unused(|| TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

fn free_udp() -> u16 {
    unused(|| UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port())
}

const GAME: &str = r#"
id = "demo"
name = "Demo Game"
tagline = "A test game"
tier = 3
[rooms]
max_players = 16
[provenance]
method = "observation"
url = "https://example.org/demo/PROVENANCE.md"
licence = "MIT"
"#;

/// A game that needs the player's own files (game file transfer).
const ROM_GAME: &str = r#"
id = "romgame"
name = "ROM Game"
tagline = "Needs your ROM"
tier = 0
[provenance]
method = "observation"
url = "https://example.org/rom/PROVENANCE.md"
licence = "MIT"
[[data]]
id = "rom"
label = "The ROM"
files = ["game.gb"]
"#;

fn spawn(dir: &std::path::Path, http: u16) -> Child {
    let mut c = Command::new(env!("CARGO_BIN_EXE_warpzone-server")).arg("--config").arg(dir.join("server.toml")).env("WARPZONE_LOG", "warn").spawn().unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if std::net::TcpStream::connect(format!("127.0.0.1:{http}")).is_ok() {
            return c;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = c.kill();
    let _ = c.wait();
    panic!("server did not start");
}

fn start_with(extra: &str) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let (http, udp) = (free_tcp(), free_udp());
    std::fs::create_dir_all(dir.path().join("games")).unwrap();
    std::fs::write(dir.path().join("games/demo.toml"), GAME).unwrap();
    std::fs::write(dir.path().join("games/romgame.toml"), ROM_GAME).unwrap();
    std::fs::write(dir.path().join("staff.toml"), "").unwrap();
    let url = format!("http://127.0.0.1:{http}");
    std::fs::write(
        dir.path().join("server.toml"),
        format!(
            "public_url = \"{url}\"\nhttp_listen = \"127.0.0.1:{http}\"\nudp_listen = \"127.0.0.1:{udp}\"\ndata_dir = \"data\"\ngames_dir = \"games\"\nstaff_file = \"staff.toml\"\n[limits]\nregistrations_per_ip_per_day = 100\nlogins_per_ip_per_minute = 1000\ncode_guesses_per_ip_per_minute = 100\n[sync]\nwrites_per_minute = 1000\nblob_uploads_per_hour = 1000\n{extra}"
        ),
    )
    .unwrap();
    let child = spawn(dir.path(), http);
    Server { child, url, dir, http }
}

fn start() -> Server {
    start_with("")
}

fn account(s: &Server, name: &str) -> Api {
    let api = Api::new(&s.url, Arc::new(Identity::generate()));
    api.register(name).unwrap();
    api
}

fn w(key: &str, value: Value, base_rev: u64) -> KvWrite {
    KvWrite { key: key.into(), value, base_rev, updated_at: 1000, force: false }
}

fn kv(api: &Api, writes: Vec<KvWrite>) -> KvBatchResponse {
    api.sync_kv("demo", &KvBatch { entries: writes, device: Some("test rig".into()) }).unwrap()
}

fn status_of(r: warpzone_core::Result<impl std::fmt::Debug>) -> u16 {
    match r {
        Err(warpzone_core::Error::Api { status, .. }) => status,
        other => panic!("expected an API error, got {other:?}"),
    }
}

fn meta(title: &str) -> BlobMeta {
    BlobMeta { title: Some(title.into()), updated_at: 1000, ..Default::default() }
}

#[test]
fn kv_revisions_conflicts_and_auth() {
    let s = start();
    let a = account(&s, "alice");
    assert!(a.info().unwrap().features.iter().any(|f| f == "sync"));

    // Auth: a token is needed, and an account.
    let anon = Api::new(&s.url, Arc::new(Identity::generate()));
    assert_eq!(status_of(anon.get_public::<Value>("/sync/demo")), 401);
    assert_eq!(status_of(anon.sync_state("demo", 0)), 403);
    assert_eq!(status_of(a.sync_state("no-such-game", 0)), 404);

    let r = kv(&a, vec![w("progress", json!({"level": 1}), 0), w("volume", json!(0.5), 0)]);
    assert_eq!(r.rev, 1);
    assert!(r.results.iter().all(|x| x.status == WriteStatus::Ok && x.rev == 1));

    // Based on an old revision: a conflict that shows the server's value.
    let r = kv(&a, vec![w("progress", json!({"level": 2}), 0)]);
    assert_eq!(r.rev, 1);
    assert_eq!(r.results[0].status, WriteStatus::Conflict);
    let server = r.results[0].server.as_ref().unwrap();
    assert_eq!((server.value.clone(), server.rev, server.device.as_deref()), (json!({"level": 1}), 1, Some("test rig")));
    // A retry of what the server has already is fine.
    assert_eq!(kv(&a, vec![w("progress", json!({"level": 1}), 0)]).results[0].status, WriteStatus::Ok);
    // Based on the current revision, or forced: stored.
    let r = kv(&a, vec![w("progress", json!({"level": 2}), 1)]);
    assert_eq!((r.rev, r.results[0].status), (2, WriteStatus::Ok));
    let r = kv(&a, vec![KvWrite { force: true, ..w("progress", json!({"level": 3}), 0) }]);
    assert_eq!((r.rev, r.results[0].status), (3, WriteStatus::Ok));

    // Invalid entries are refused one by one, the rest is stored.
    let r = kv(&a, vec![w("bad key", json!(1), 0), w(KEY_PREFS, json!({"upload": "never"}), 0), w(KEY_PREFS, json!({"upload": "always"}), 0)]);
    assert_eq!(r.results.iter().map(|x| x.status).collect::<Vec<_>>(), [WriteStatus::Rejected, WriteStatus::Rejected, WriteStatus::Ok]);
    assert_eq!(r.rev, 4);

    // Fetch: everything, then only what changed; deletions as null.
    let st = a.sync_state("demo", 0).unwrap();
    assert_eq!(st.rev, 4);
    assert_eq!(st.entries.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["volume", "progress", KEY_PREFS]);
    assert!(a.sync_state("demo", 4).unwrap().entries.is_empty());
    let r = kv(&a, vec![w("volume", Value::Null, 1)]);
    assert_eq!(r.results[0].status, WriteStatus::Ok);
    let since = a.sync_state("demo", 4).unwrap();
    assert_eq!(since.entries.len(), 1);
    assert_eq!((since.entries[0].key.as_str(), since.entries[0].value.clone()), ("volume", Value::Null));
    assert!(a.sync_state("demo", 0).unwrap().entries.iter().all(|e| e.key != "volume"), "full fetches leave deletions out");
    // A deleted key can be created again without knowing the deletion.
    assert_eq!(kv(&a, vec![w("volume", json!(1.0), 0)]).results[0].status, WriteStatus::Ok);

    // Another account sees none of it.
    let b = account(&s, "bob");
    let st = b.sync_state("demo", 0).unwrap();
    assert_eq!((st.rev, st.entries.len()), (0, 0));
}

#[test]
fn kv_quota() {
    let s = start();
    let a = account(&s, "alice");
    let big = "x".repeat(60 * 1024);
    // One value over 64 KiB: refused.
    let r = kv(&a, vec![w("huge", json!("y".repeat(MAX_VALUE_BYTES + 1)), 0)]);
    assert_eq!(r.results[0].status, WriteStatus::Rejected);
    // 1 MiB per (account, game): the 18th value of 60 KiB does not fit.
    let writes: Vec<KvWrite> = (0..18).map(|i| w(&format!("k{i:02}"), json!(big), 0)).collect();
    let r = kv(&a, writes);
    let ok = r.results.iter().filter(|x| x.status == WriteStatus::Ok).count();
    assert_eq!(ok, 17);
    assert!(r.results[17].message.as_deref().unwrap().contains("limited"));
    let st = a.sync_state("demo", 0).unwrap();
    assert!(st.usage.kv_bytes <= st.usage.kv_limit && st.usage.kv_bytes > 1000 * 1024);
    // Replacing a value with a smaller one always works; freed space is usable.
    assert_eq!(kv(&a, vec![w("k00", json!("small"), r.rev)]).results[0].status, WriteStatus::Ok);
    assert_eq!(kv(&a, vec![w("k17", json!(big), 0)]).results[0].status, WriteStatus::Ok);
}

#[test]
fn blobs_conflicts_quota_and_account_deletion() {
    let s = start_with("blob_quota_mb = 1\nblob_max_mb = 1\n");
    let a = account(&s, "alice");
    let one = vec![1u8; 300 * 1024];
    let r = a.sync_put_blob("demo", "slot1", &one, &meta("Slot 1 – Höhle"), 0, false, Some("deck")).unwrap();
    assert_eq!(r.status, WriteStatus::Ok);
    let b1 = r.blob.unwrap();
    assert_eq!((b1.size, b1.meta.title.as_deref(), b1.device.as_deref()), (one.len() as u64, Some("Slot 1 – Höhle"), Some("deck")));

    // Download, verified.
    let out = s.dir.path().join("dl");
    assert_eq!(a.sync_get_blob("demo", "slot1", &b1.sha256, &out).unwrap(), one.len() as u64);
    assert_eq!(std::fs::read(&out).unwrap(), one);

    // Another device's upload based on nothing: a conflict, nothing stored.
    let two = vec![2u8; 300 * 1024];
    let r = a.sync_put_blob("demo", "slot1", &two, &meta("Slot 1"), 0, false, None).unwrap();
    assert_eq!(r.status, WriteStatus::Conflict);
    assert_eq!(r.blob.as_ref().unwrap().sha256, b1.sha256);
    // Based on the current revision: replaces it, and the old file goes.
    let r = a.sync_put_blob("demo", "slot1", &two, &meta("Slot 1"), b1.rev, false, None).unwrap();
    assert_eq!(r.status, WriteStatus::Ok);
    // The same bytes again from a device that missed that: ok, nothing new.
    let again = a.sync_put_blob("demo", "slot1", &two, &meta("Slot 1"), 0, false, None).unwrap();
    assert_eq!((again.status, again.rev, again.blob.unwrap().rev), (WriteStatus::Ok, r.rev, r.blob.as_ref().unwrap().rev));
    let blobs_dir = s.dir.path().join("data/sync-blobs");
    let files = |d: &std::path::Path| walk(d).into_iter().filter(|p| !p.strip_prefix(d).unwrap().starts_with("tmp")).count();
    assert_eq!(files(&blobs_dir), 1);

    // Quota (1 MB here) and the per-blob cap.
    assert_eq!(a.sync_put_blob("demo", "slot2", &vec![3u8; 600 * 1024], &meta("2"), 0, false, None).unwrap().status, WriteStatus::Ok);
    assert_eq!(status_of(a.sync_put_blob("demo", "slot3", &vec![4u8; 300 * 1024], &meta("3"), 0, false, None)), 413);
    assert_eq!(status_of(a.sync_put_blob("demo", "big", &vec![5u8; 1100 * 1024], &meta("big"), 0, false, None)), 413);
    assert_eq!(status_of(a.sync_put_blob("demo", ".hidden", b"x", &meta("x"), 0, false, None)), 400);

    // Delete: only the revision the client knows, unless it says so.
    let st = a.sync_state("demo", 0).unwrap();
    assert_eq!(st.blobs.len(), 2);
    assert!(st.usage.blob_bytes > 800 * 1024);
    let slot2 = st.blobs.iter().find(|b| b.name == "slot2").unwrap();
    assert_eq!(a.sync_delete_blob("demo", "slot2", Some(slot2.rev - 1)).unwrap().status, WriteStatus::Conflict);
    assert_eq!(a.sync_delete_blob("demo", "slot2", Some(slot2.rev)).unwrap().status, WriteStatus::Ok);
    assert_eq!(status_of(a.sync_delete_blob("demo", "slot2", None)), 404);
    assert_eq!(files(&blobs_dir), 1);

    // Another account cannot read it; deleting the account removes it all.
    let b = account(&s, "bob");
    assert_eq!(status_of(b.sync_get_blob("demo", "slot1", &b1.sha256, &out)), 404);
    kv(&a, vec![w("progress", json!(1), 0)]);
    a.delete_account().unwrap();
    assert_eq!(files(&blobs_dir), 0);
    let db = rusqlite_count(&s, "SELECT (SELECT COUNT(*) FROM sync_kv) + (SELECT COUNT(*) FROM sync_blobs) + (SELECT COUNT(*) FROM sync_heads)");
    assert_eq!(db, 0);
}

fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            v.extend(walk(&e.path()));
        } else {
            v.push(e.path());
        }
    }
    v
}

/// Read the server's database directly (WAL: readers do not block it).
fn rusqlite_count(s: &Server, sql: &str) -> i64 {
    let db = rusqlite::Connection::open(s.dir.path().join("data/warpzone.db")).unwrap();
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn local_players_join_rooms() {
    let s = start();
    let host = account(&s, "hoster");
    let home = tempfile::tempdir().unwrap();
    let accounts = Accounts::at(home.path());
    let p2 = accounts.create("seat2").unwrap();
    assert_eq!(registered_name(&accounts.register(&p2.id, &s.url).unwrap()), Some("seat2"));
    let p2 = accounts.get(&p2.id).unwrap();
    let info = host.info().unwrap();
    let device = host.identity().public_hex();
    let good = accounts.local_player(&p2.id, &info.server_key, &device).unwrap();
    let room = host
        .create_room(&CreateRoom { game: "demo".into(), game_version: "1".into(), max_players: 16, local_players: vec![good.clone()], ..Default::default() })
        .unwrap();
    assert_eq!(room.room.max_players, 16);

    let guest = account(&s, "visitor");
    // Signed for another device: refused.
    let wrong_device = accounts.local_player(&p2.id, &info.server_key, &host.identity().public_hex()).unwrap();
    let join = |lp: Vec<LocalPlayer>| guest.join_room(&room.room.id, &JoinRequest { local_players: lp, ..Default::default() });
    assert_eq!(status_of(join(vec![wrong_device])), 403);
    // A key that is not on the account it names: refused.
    let stranger = Identity::generate();
    let forged = warpzone_core::accounts::sign_local_player(
        &stranger,
        p2.account_id.unwrap(),
        &info.server_key,
        &guest.identity().public_hex(),
        warpzone_protocol_now(),
    );
    assert_eq!(status_of(join(vec![forged])), 403);
    // Expired.
    let old = warpzone_core::accounts::sign_local_player(
        &accounts.identity(&p2.id).unwrap(),
        p2.account_id.unwrap(),
        &info.server_key,
        &guest.identity().public_hex(),
        1000,
    );
    assert_eq!(status_of(join(vec![old])), 400);
    // From the future.
    let future = warpzone_core::accounts::sign_local_player(
        &accounts.identity(&p2.id).unwrap(),
        p2.account_id.unwrap(),
        &info.server_key,
        &guest.identity().public_hex(),
        warpzone_protocol_now() + 3600,
    );
    assert_eq!(status_of(join(vec![future])), 400);
    // Right: joined.
    let ok = accounts.local_player(&p2.id, &info.server_key, &guest.identity().public_hex()).unwrap();
    assert!(matches!(join(vec![ok.clone()]).unwrap(), JoinResponse::Joined(_)));
    // A banned account cannot come back as somebody's local player.
    guest.leave_room(&room.room.id).unwrap();
    host.kick(&room.room.id, p2.account_id.unwrap(), true).unwrap();
    assert_eq!(status_of(join(vec![ok])), 403);
    assert!(matches!(join(vec![]).unwrap(), JoinResponse::Joined(_)));
}

#[test]
fn a_save_deleted_behind_the_store_is_not_uploaded_forever() {
    let s = start();
    let home = tempfile::tempdir().unwrap();
    let accounts = Accounts::at(home.path());
    let me = accounts.create("Quinn").unwrap();
    accounts.register(&me.id, &s.url).unwrap();
    let api = accounts.api(&me.id, &s.url).unwrap();
    let store = accounts.sync(&me.id, "demo").unwrap();
    store.put_blob("slot1", b"one", meta("1")).unwrap();
    std::fs::remove_file(store.blob_path("slot1").unwrap().unwrap()).unwrap();
    let r = store.upload(&api).unwrap();
    assert_eq!((r.pushed, r.remaining), (0, 0), "{r:?}");
    assert!(store.saves().unwrap().is_empty());
    // Edited by hand: what the file holds is uploaded.
    store.put_blob("slot2", b"two", meta("2")).unwrap();
    std::fs::write(store.blob_path("slot2").unwrap().unwrap(), b"two, edited").unwrap();
    let r = store.upload(&api).unwrap();
    assert_eq!((r.pushed, r.remaining), (1, 0), "{r:?}");
    let path = home.path().join("dl");
    let sha = api.sync_state("demo", 0).unwrap().blobs[0].sha256.clone();
    api.sync_get_blob("demo", "slot2", &sha, &path).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"two, edited");
}

fn warpzone_protocol_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Registered outcomes carry the server's `created`; compare without it.
fn registered_name(r: &RegisterOutcome) -> Option<&str> {
    match r {
        RegisterOutcome::Registered(a) | RegisterOutcome::Existing(a) => Some(&a.username),
        _ => None,
    }
}

#[test]
fn offline_accounts_and_journal_flush_later() {
    // A machine without a server: everything works locally.
    let home = tempfile::tempdir().unwrap();
    let accounts = Accounts::at(home.path());
    let alex = accounts.create("Alex").unwrap();
    assert_eq!(alex.state(), AccountState::Pending);
    let store = accounts.sync(&alex.id, "demo").unwrap();
    store.set("progress", json!({"world": 2})).unwrap();
    store.set_queued("options", json!({"music": 0.4})).unwrap();
    accounts.set_settings(&alex.id, "demo", &json!({"colour": "red"})).unwrap();
    store.put_blob("slot1", b"world 2 save", meta("World 2")).unwrap();

    let dead = format!("http://127.0.0.1:{}", free_tcp());
    let api = accounts.api(&alex.id, &dead).unwrap();
    let r = store.upload(&api).unwrap();
    assert!(r.offline, "{r:?}");
    assert_eq!(r.remaining, 4);
    assert!(matches!(accounts.register(&alex.id, &dead).unwrap(), RegisterOutcome::Offline(_)));
    assert!(store.fetch(&api).is_err());

    // The server comes up: the launcher (or the game) flushes everything.
    let s = start();
    let out = warpzone_core::sync::flush_all(&accounts, &s.url);
    assert_eq!(out.len(), 1, "{out:?}");
    let r = out[0].result.as_ref().unwrap();
    assert_eq!((r.pushed, r.remaining, r.offline), (4, 0, false), "{r:?}");
    let alex = accounts.get(&alex.id).unwrap();
    assert_eq!(alex.username.as_deref(), Some("Alex"));

    let api = accounts.api(&alex.id, &s.url).unwrap();
    let st = api.sync_state("demo", 0).unwrap();
    let get = |k: &str| st.entries.iter().find(|e| e.key == k).map(|e| e.value.clone());
    assert_eq!(get("progress"), Some(json!({"world": 2})));
    assert_eq!(get("options"), Some(json!({"music": 0.4})));
    assert_eq!(get(KEY_PLAYER), Some(json!({"colour": "red"})));
    assert_eq!(st.blobs[0].meta.title.as_deref(), Some("World 2"));
    assert_eq!(st.entries.iter().find(|e| e.key == "progress").unwrap().device.as_deref().map(|d| !d.is_empty()), Some(true));
    let saves = store.saves().unwrap();
    assert_eq!(saves[0].state, SaveState::Synced);
}

#[test]
fn two_devices_and_several_accounts() {
    let s = start();
    // Machine A: the primary account and a second player.
    let home_a = tempfile::tempdir().unwrap();
    let a = Accounts::at(home_a.path());
    let main_a = a.get(PRIMARY).unwrap();
    assert_eq!(main_a.state(), AccountState::Unnamed);
    let sam = a.create("Sam").unwrap();
    let results = a.reconcile(&s.url);
    assert_eq!(results.len(), 2, "{results:?}");
    assert_eq!(results.iter().filter_map(|(_, r)| r.as_ref().ok().and_then(registered_name)).collect::<Vec<_>>(), ["Sam"]);
    // The primary has no name: it registers once the player picks one.
    a.rename(PRIMARY, "Kim").unwrap();
    assert_eq!(registered_name(&a.register(PRIMARY, &s.url).unwrap()), Some("Kim"));
    // A taken name stays local and asks for another.
    let dup = a.create("Kim2").unwrap();
    Api::new(&s.url, Arc::new(Identity::generate())).register("Kim3").unwrap();
    a.rename(&dup.id, "Kim3").unwrap();
    assert_eq!(a.register(&dup.id, &s.url).unwrap(), RegisterOutcome::NameTaken);
    assert_eq!(a.get(&dup.id).unwrap().state(), AccountState::NameConflict);
    a.rename(&dup.id, "Kim4").unwrap();
    assert_eq!(registered_name(&a.register(&dup.id, &s.url).unwrap()), Some("Kim4"));

    // Each account has its own data.
    let api_kim = a.api(PRIMARY, &s.url).unwrap();
    let api_sam = a.api(&sam.id, &s.url).unwrap();
    let kim_a = a.sync(PRIMARY, "demo").unwrap();
    let sam_a = a.sync(&sam.id, "demo").unwrap();
    kim_a.set("progress", json!("kim 1")).unwrap();
    sam_a.set("progress", json!("sam 1")).unwrap();
    a.set_settings(&sam.id, "demo", &json!({"colour": "green"})).unwrap();
    sam_a.put_blob("slot1", b"sam's save v1", meta("Sam 1")).unwrap();
    assert!(kim_a.has_local_changes().unwrap());
    kim_a.upload(&api_kim).unwrap();
    let r = sam_a.upload(&api_sam).unwrap();
    assert_eq!((r.pushed, r.remaining), (3, 0), "{r:?}");

    // Machine B: Sam links with a code made on machine A.
    let home_b = tempfile::tempdir().unwrap();
    let b = Accounts::at(home_b.path());
    let code = a.link_code(&sam.id, &s.url).unwrap().code;
    let sam_b_acc = b.link(&code, &s.url).unwrap();
    assert_eq!(sam_b_acc.username.as_deref(), Some("Sam"));
    // Linking the same account again returns it and drops the extra key.
    let code = a.link_code(&sam.id, &s.url).unwrap().code;
    assert_eq!(b.link(&code, &s.url).unwrap().id, sam_b_acc.id);
    assert_eq!(api_sam.keys().unwrap().len(), 2);

    let api_sam_b = b.api(&sam_b_acc.id, &s.url).unwrap();
    let sam_b = b.sync(&sam_b_acc.id, "demo").unwrap();
    let rep = sam_b.fetch(&api_sam_b).unwrap();
    assert!(!rep.needs_prompt(), "nothing local to replace: {rep:?}");
    assert_eq!(sam_b.get("progress").unwrap(), Some(json!("sam 1")));
    assert_eq!(b.settings(&sam_b_acc.id, "demo").unwrap(), Some(json!({"colour": "green"})), "player settings arrive as the settings file");
    assert_eq!(rep.saves.len(), 1);
    assert_eq!(rep.saves[0].state, SaveState::Cloud);
    let path = sam_b.download_blob(&api_sam_b, "slot1").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"sam's save v1");

    // Both machines play on; B uploads first.
    sam_b.set("progress", json!("sam 2 on B")).unwrap();
    sam_b.put_blob("slot1", b"sam's save v2 (B)", meta("Sam 2")).unwrap();
    let r = sam_b.upload(&api_sam_b).unwrap();
    assert_eq!((r.pushed, r.conflicts.len()), (2, 0), "{r:?}");
    std::thread::sleep(Duration::from_millis(1100)); // A's change is newer on the clock
    sam_a.set("progress", json!("sam 2 on A")).unwrap();
    sam_a.put_blob("slot1", b"sam's save v2 (A)", meta("Sam 2 A")).unwrap();
    // A's upload conflicts: nothing is overwritten.
    let r = sam_a.upload(&api_sam).unwrap();
    assert_eq!(r.conflicts.len(), 2, "{r:?}");
    let rep = sam_a.fetch(&api_sam).unwrap();
    assert!(rep.needs_prompt());
    let p = rep.newest_pending().unwrap();
    assert!(p.conflict);
    assert_eq!(p.key, "progress");
    assert!(p.remote_device.is_some());
    assert_eq!(rep.saves.iter().find(|x| x.name == "slot1").unwrap().state, SaveState::Conflict);
    // "Always use the newest": A's own change is newer and wins.
    sam_a.resolve(Choice::Newest).unwrap();
    assert_eq!(sam_a.get("progress").unwrap(), Some(json!("sam 2 on A")));
    // The save: the player keeps the cloud's; A's copy stays as a conflict copy.
    sam_a.resolve_save(&api_sam, "slot1", Choice::UseRemote).unwrap();
    let saves = sam_a.saves().unwrap();
    assert_eq!(std::fs::read(sam_a.blob_path("slot1").unwrap().unwrap()).unwrap(), b"sam's save v2 (B)");
    let copy = saves.iter().find(|x| x.name.starts_with("slot1.conflict-")).expect("conflict copy");
    assert_eq!(std::fs::read(copy.local.as_ref().unwrap()).unwrap(), b"sam's save v2 (A)");
    let r = sam_a.upload(&api_sam).unwrap();
    assert!(r.conflicts.is_empty(), "{r:?}");

    // B fetches: A's newer progress waits for B's player; "use remote".
    let rep = sam_b.fetch(&api_sam_b).unwrap();
    assert_eq!(rep.pending.len(), 1, "{rep:?}");
    assert!(!rep.pending[0].conflict, "B did not change it since");
    sam_b.resolve(Choice::UseRemote).unwrap();
    assert_eq!(sam_b.get("progress").unwrap(), Some(json!("sam 2 on A")));
    assert!(rep.saves.iter().any(|x| x.name.starts_with("slot1.conflict-") && x.state == SaveState::Cloud));

    // "Always" on one machine applies on the other.
    sam_b.set_prefs(Prefs { download: Ask::Always, upload: Ask::Always }).unwrap();
    sam_b.flush(&api_sam_b).unwrap();
    sam_a.fetch(&api_sam).unwrap();
    assert_eq!(sam_a.prefs().unwrap().download, Ask::Always);
    sam_b.set("progress", json!("sam 3 on B")).unwrap();
    assert!(!sam_b.has_local_changes().unwrap(), "upload=always queues at once");
    sam_b.flush(&api_sam_b).unwrap();
    let rep = sam_a.fetch(&api_sam).unwrap();
    assert!(!rep.needs_prompt());
    assert_eq!(sam_a.get("progress").unwrap(), Some(json!("sam 3 on B")));

    // Kim's data never mixed with Sam's.
    assert_eq!(kim_a.get("progress").unwrap(), Some(json!("kim 1")));
    assert_eq!(api_kim.sync_state("demo", 0).unwrap().blobs.len(), 0);

    // Removing Sam from machine B leaves the account (and machine A) alone.
    let check = b.remove_check(&sam_b_acc.id, Some(&s.url)).unwrap();
    assert_eq!(check.only_key, Some(false));
    b.remove(&sam_b_acc.id).unwrap();
    assert!(api_sam.sync_state("demo", 0).is_ok());
}

#[test]
fn server_restart_keeps_sync_and_revisions() {
    let mut s = start();
    let a = account(&s, "alice");
    kv(&a, vec![w("progress", json!(1), 0)]);
    let _ = s.child.kill();
    let _ = s.child.wait();
    s.child = spawn(s.dir.path(), s.http);
    // The session is gone; the client logs in again by itself.
    let st = a.sync_state("demo", 0).unwrap();
    assert_eq!((st.rev, st.entries[0].value.clone()), (1, json!(1)));
}

#[test]
fn reserved_keys_settle_by_time_without_asking() {
    let s = start();
    let home_a = tempfile::tempdir().unwrap();
    let home_b = tempfile::tempdir().unwrap();
    let a = Accounts::at(home_a.path());
    let b = Accounts::at(home_b.path());
    let me = a.create("Robin").unwrap();
    a.register(&me.id, &s.url).unwrap();
    let mine_b = b.link(&a.link_code(&me.id, &s.url).unwrap().code, &s.url).unwrap();
    let (api_a, api_b) = (a.api(&me.id, &s.url).unwrap(), b.api(&mine_b.id, &s.url).unwrap());
    let (sa, sb) = (a.sync(&me.id, "demo").unwrap(), b.sync(&mine_b.id, "demo").unwrap());
    // Both machines change the player settings; B's change is the later one
    // but A uploads last: A's write conflicts and B's (newer) value wins.
    a.set_settings(&me.id, "demo", &json!({"colour": "red"})).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    b.set_settings(&mine_b.id, "demo", &json!({"colour": "blue"})).unwrap();
    assert_eq!(sb.flush(&api_b).unwrap().pushed, 1);
    let r = sa.flush(&api_a).unwrap();
    assert!(r.conflicts.is_empty(), "reserved keys never ask: {r:?}");
    assert_eq!(a.settings(&me.id, "demo").unwrap(), Some(json!({"colour": "blue"})));
    // Now A changes it later than B's value: A's conflicting write is sent
    // again in the same flush and wins.
    sb.set_queued(KEY_WARP, json!({"mode": "old"})).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    sa.set_queued(KEY_WARP, json!({"mode": "new"})).unwrap();
    sb.flush(&api_b).unwrap();
    let r = sa.flush(&api_a).unwrap();
    assert_eq!((r.pushed, r.remaining, r.conflicts.len()), (1, 0, 0), "{r:?}");
    sb.fetch(&api_b).unwrap();
    assert_eq!(sb.get(KEY_WARP).unwrap(), Some(json!({"mode": "new"})));
}

#[test]
fn leaving_and_deleting_shared_accounts() {
    let s = start();
    let home_a = tempfile::tempdir().unwrap();
    let home_b = tempfile::tempdir().unwrap();
    let a = Accounts::at(home_a.path());
    let b = Accounts::at(home_b.path());
    // A's main account gets a name; B links it as a second account.
    a.reconcile(&s.url);
    let main = a.get(PRIMARY).unwrap();
    a.rename(&main.id, "Sasha").unwrap();
    assert!(matches!(a.register(PRIMARY, &s.url).unwrap(), RegisterOutcome::Registered(_)));
    let on_b = b.link(&a.link_code(PRIMARY, &s.url).unwrap().code, &s.url).unwrap();
    assert_eq!(a.devices(PRIMARY, &s.url).unwrap(), 2);
    // B leaves: the account stays A's, B forgets it.
    b.leave(&on_b.id, &s.url).unwrap();
    assert!(b.get(&on_b.id).is_err(), "removed from B");
    assert_eq!(a.devices(PRIMARY, &s.url).unwrap(), 1);
    // A deletes it: the main account stays, without a name, and a reconcile keeps it so.
    a.api(PRIMARY, &s.url).unwrap().delete_account().unwrap();
    a.deleted(PRIMARY).unwrap();
    assert!(a.get(PRIMARY).unwrap().username.is_none());
    // Deleted from another device: the next register notices and forgets the name.
    a.rename(PRIMARY, "Sasha2").unwrap();
    a.register(PRIMARY, &s.url).unwrap();
    let c = b.link(&a.link_code(PRIMARY, &s.url).unwrap().code, &s.url).unwrap();
    b.api(&c.id, &s.url).unwrap().delete_account().unwrap();
    assert!(matches!(a.register(PRIMARY, &s.url).unwrap(), RegisterOutcome::NoName));
    assert!(a.get(PRIMARY).unwrap().username.is_none());
}

/// Game files from one of a player's devices to another: the offer goes
/// through the server, only to the same account's other devices; the bytes go
/// device to device.
#[test]
fn game_files_go_from_one_device_to_another() {
    use warpzone_core::transfer;
    let s = start();
    let a = Arc::new(account(&s, "filer"));
    let b = Api::new(&s.url, Arc::new(Identity::generate()));
    b.link(&a.link_code().unwrap().code).unwrap();
    let stranger = account(&s, "stranger");

    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("game.gb");
    std::fs::write(&rom, vec![42u8; 300_000]).unwrap();
    let desc: warpzone_core::protocol::descriptor::GameDescriptor = toml::from_str(ROM_GAME).unwrap();
    let prepared = transfer::prepare(&rom, &desc.data[0], d.path(), &mut |_, _| {}).unwrap();
    let sender = transfer::Sender::start(a.clone(), "romgame", &desc.data[0], prepared).unwrap();

    // The sender does not see its own offer, a stranger sees nothing.
    assert!(transfer::offers(&a, Some("romgame")).unwrap().is_empty());
    assert!(transfer::offers(&stranger, None).unwrap().is_empty());
    let offers = transfer::offers(&b, Some("romgame")).unwrap();
    assert_eq!(offers.len(), 1);
    assert_eq!((offers[0].label.as_str(), offers[0].size, offers[0].kind.as_str()), ("The ROM", 300_000, "file"));
    assert!(offers[0].expires_in > 200);
    assert!(transfer::offers(&b, Some("demo")).unwrap().is_empty());

    // Another device cannot take the offer over.
    let id = offers[0].id.clone();
    assert_eq!(status_of(b.put::<_, Value>(&format!("/transfers/{id}"), &offers[0])), 403);
    // Offers must name a requirement the game has.
    let bad = TransferOffer { data: "nope".into(), ..offers[0].clone() };
    assert_eq!(status_of(a.put::<_, Value>("/transfers/0123456789abcdefXYZ", &bad)), 400);

    let got = transfer::receive(&offers[0], &d.path().join("received"), &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(got).unwrap(), vec![42u8; 300_000]);
    let t = Instant::now();
    while sender.status().done < 1 && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(sender.status().done, 1);

    // A sender started again (the old one killed) replaces its old offer.
    let again = TransferOffer { id: "fedcba9876543210fedc".into(), ..offers[0].clone() };
    a.put::<_, Value>(&format!("/transfers/{}", again.id), &again).unwrap();
    let now: Vec<String> = transfer::offers(&b, Some("romgame")).unwrap().into_iter().map(|o| o.id).collect();
    assert_eq!(now, vec![again.id.clone()]);
    let _ = a.delete::<Value>(&format!("/transfers/{}", again.id));

    // Stopping withdraws the offer.
    sender.stop();
    let t = Instant::now();
    while !transfer::offers(&b, None).unwrap().is_empty() && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(transfer::offers(&b, None).unwrap().is_empty());

    // A device missing files it received before asks for them again
    // (2026-12-13); the other devices see it, it withdraws it once it has them.
    let want = warpzone_core::protocol::api::TransferWant { missing: vec!["extra.bin".into()], device: "tablet".into(), ..Default::default() };
    b.put::<_, Value>("/transfers/wants/romgame/rom", &want).unwrap();
    assert!(transfer::wants(&b).unwrap().is_empty(), "not its own");
    assert!(transfer::wants(&stranger).unwrap().is_empty());
    let w = transfer::wants(&a).unwrap();
    assert_eq!((w.len(), w[0].game.as_str(), w[0].data.as_str(), w[0].missing.clone()), (1, "romgame", "rom", vec!["extra.bin".to_string()]));
    assert_eq!(status_of(b.put::<_, Value>("/transfers/wants/romgame/nope", &want)), 400);
    b.delete::<Value>("/transfers/wants/romgame/rom").unwrap();
    assert!(transfer::wants(&a).unwrap().is_empty());
}

#[test]
fn local_players_named_after_the_join() {
    let s = start();
    let host = account(&s, "hoster2");
    let home = tempfile::tempdir().unwrap();
    let accounts = Accounts::at(home.path());
    let p2 = accounts.create("lateseat").unwrap();
    accounts.register(&p2.id, &s.url).unwrap();
    let info = host.info().unwrap();
    assert!(info.features.iter().any(|f| f == "local_players_update"));
    let room = host.create_room(&CreateRoom { game: "demo".into(), game_version: "1".into(), max_players: 4, ..Default::default() }).unwrap();
    assert!(room.room.local_players.is_empty());
    let guest = account(&s, "visitor2");
    assert!(matches!(guest.join_room(&room.room.id, &JoinRequest::default()).unwrap(), JoinResponse::Joined(_)));

    // A seat on the guest's device picks its account once the room is up.
    let ok = accounts.local_player(&p2.id, &info.server_key, &guest.identity().public_hex()).unwrap();
    let r = guest.update_local_players(&room.room.id, vec![ok.clone()]).unwrap();
    assert_eq!(r.local_players, vec!["lateseat".to_string()]);
    assert_eq!(r.players, 2, "local players take no member slot");
    assert_eq!(host.heartbeat(&room.room.id, &Heartbeat::default()).unwrap().local_players, vec!["lateseat".to_string()]);
    // Signed for another device: refused, the list stays.
    let wrong = accounts.local_player(&p2.id, &info.server_key, &host.identity().public_hex()).unwrap();
    assert_eq!(status_of(guest.update_local_players(&room.room.id, vec![wrong])), 403);
    // Not in the room: refused.
    let outsider = account(&s, "outsider");
    let theirs = accounts.local_player(&p2.id, &info.server_key, &outsider.identity().public_hex()).unwrap();
    assert_eq!(status_of(outsider.update_local_players(&room.room.id, vec![theirs])), 403);
    assert_eq!(status_of(guest.update_local_players("nosuchroom", vec![ok])), 404);
    // The seat leaves again.
    assert!(guest.update_local_players(&room.room.id, vec![]).unwrap().local_players.is_empty());
}
