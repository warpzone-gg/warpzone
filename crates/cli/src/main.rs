//! `wz` — the Warpzone command-line tool. `wz help` lists every command;
//! `docs/cli.md` explains them with examples.

mod local;

use std::path::Path;
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::client::{Client, Config, Event, HostOptions};
use warpzone_core::identity::Identity;
use warpzone_core::modstore::ModStore;
use warpzone_core::{install, paths};
use warpzone_protocol::api::*;
use warpzone_protocol::mods::Manifest;

const HELP: &str = "wz — Warpzone command-line tool

USAGE: wz [--server URL] [--account ID|NAME] <command> [args]

  --account                      run the command as another account of this machine

Account (one key per device, no password):
  whoami                         show this device's key, account and roles
  register <username>            claim a username for this device
  recovery-code                  print the code that restores this identity (keep it secret!)
  restore <code>                 replace this device's identity with a recovered one
  link-code                      get a code to add another device to your account
  link <code>                    add this device to the account that made the code
  delete-account                 delete the account, ratings, scores and synced data

Accounts on this machine (one per player and controller):
  accounts [list]                every account here: id, name, state, last used
  accounts create <name>         a new account (works offline; the name is claimed when online)
  accounts rename <account> <name>
                                 another name for an account (a claimed one: online, 5 a day)
  accounts register              claim every pending name now
  accounts link <code>           add your account from another device (its link code) here
  accounts link-code <account>   a code to add this account to another device
  accounts recovery-code <account>
  accounts remove <account> [--yes]
                                 remove an account from this machine (warns first)

Friends:
  friends [list]                 friends and who is online, requests, blocked players
  friends add <username|code>    ask to be friends (no message: there is none to send)
  friends accept|decline <id>    answer a request (`decline` also withdraws your own)
  friends remove <username>
  friends block|unblock <username>
                                 blocking also ends a friendship, silently
  friends code [--rotate]        your friend code; --rotate replaces it
  friends online|away|offline    what friends see: online, away (until the account goes offline), offline

Achievements:
  achievements <username> [game] what a player unlocked (public)
  achievements local <game>      what this account earned here, and what is still unsent

Replays:
  replays <game>                 your replays and public ranked ones
  replays info <id> [token]      metadata (a share token if it is not yours)
  replays upload <game> <file>   upload a .wzreplay (names stay out of the stored file)
  replays download <id> <file> [token]
  replays share <id> [--revoke]  a token that lets anybody with the link watch it
  replays delete <id>            delete your upload from the server

Sync (settings, progress, savegames; games do this themselves):
  sync status <game>             local changes, queued writes, pending remote values, saves
  sync pull <game> [--keep-local|--newest]
                                 fetch; remote values replace local ones unless told otherwise
  sync push <game>               upload local changes (offline: queued)
  sync get <game> [key]
  sync set <game> <key> <json>   change a value here (`sync push` uploads it)
  sync saves <game>              local and cloud saves
  sync put <game> <name> <file> [title]
  sync download <game> <name>
  sync flush                     send every queued write of every account and game

Games:
  games                          list games on the server
  rooms [game]                   list public rooms (also those of other servers)
  servers                        known servers (signed list) and the server's federation peers
  updates <game> <version>       is there something newer, and what changed
  changelog <game>               release notes
  install <game>                 install or update a game (verified against GitHub, or the server for hosted games)
  installed                      games installed here
  launch <game> [args...]        start an installed game
  find-data <game> [folder...]   look for the original game data this game needs
  fetch-data <game>              download the freeware data the descriptor allows (checksum-pinned)
  send-data <game> [--data ID] [folder...]
                                 offer the game data found here to your other devices (same
                                 account, same network) until they have it or 30 minutes pass
  get-data <game>                fetch the game data another of your devices offers
  rollback <game>                go back to the previously installed version
  uninstall <game>               remove an installed game

Publishing to a server that hosts releases (token in WARPZONE_PUBLISH_TOKEN):
  publish <game> <version> [--prerelease] [--name N] [--notes FILE] [--descriptor FILE] [--art FILE] [--rules R] <assets...>
                                 upload a release; <game> is @launcher for the launcher
                                 itself (@launcher-beta: its beta channel). A finished version never changes.
  publish <game> <version> --add <assets...>
                                 add files for platforms a published version has none for yet
                                 (a build made later); its files, notes and rules stay as they are
                                 --files-at URL: the files lie in that GitHub release
                                 (https://github.com/<owner>/<repo>/releases/download/<tag>), not on
                                 the server, which gets their size and hash (also with --add)
                                 --rules: a rules number of the release, repeated for each game or mode
                                 with rules of its own; a room plays with it when its number is listed
  releases <game>                every hosted release: rules number, pinned, kept files and their size
  release pin|unpin <game> <version>
                                 keep a release's files whatever is published after it, or let them go
  release files-at <game> <version> <URL> [files...]
                                 a published release's files lie in that GitHub release from now on:
                                 the server checks each against its hash and deletes its own copy
  notes <game> <version> <FILE>  replace the player-facing release notes of a published version
                                 (FILE as for publish --notes: Markdown, a JSON file
                                 {en: …, de: …} or one per version, or a folder of <lang>.md)
  tile <game> <FILE>|--remove    the game's library tile in every launcher (PNG or JPEG,
                                 portrait 2:3); never shown on the website

Feedback (no account needed):
  report <game|warpzone> <crash|bug|idea> <title> [--version V] [--detail FILE|-]
                                 send a crash, problem or idea (detail from a file or stdin)

Ladder & leaderboards:
  standings <game> <queue> [season]
  board <game> <board> [ruleset] [season]
  board-keys <game> <family> [ruleset] [season]
                                 the boards of a per_key family, most played first

Mods:
  mods <game> [search]           list published mods
  mod <game> <name>              details and versions
  mod-new <dir>                  write a warpzone-mod.json template into <dir>
  mod-upload <game> <manifest.json> <archive>
                                 submit a version (a moderator reviews it)
  resolve <game> <game-version> <mod>...
                                 compute a lockfile (`mod` or `\"mod >= 1.2\"`)
  mod-sync <game> <lockfile-hash>
                                 install and activate a mod set
  mod-installed <game>           mods installed here

Moderation (moderator/reviewer keys):
  queue                          pending versions and open reports
  approve <game> <name> <version>
  reject <game> <name> <version> <reason>
  hide|unhide <game> <name> <version>
  note <game> <name> <version> <text>
  pre-review [--watch SECS]      look inside every pending version without a pre-review
                                 and add a note (files, executables, ROMs, original game
                                 files); with --watch, again every SECS seconds
  close-report <id>
  feedback [game]                newest crash, problem and idea reports
  feedback files <id> [DIR]      a report's files (picture, log, replay) into DIR
                                 (default feedback-<id>); WARPZONE_PUBLISH_TOKEN of its game
  rename-user <old> <new>
  names <name>                   an account's name now and its former names
                                 (found by either)

Network diagnostics:
  netcheck                       show this machine's addresses as the server sees them
  host <game> [--relay]          host a test room, print its code, echo peers' messages
  join <game> <code> [--relay]   join a test room and measure the connection
";

/// `--account`: the local account every command runs as (default: the
/// primary one).
static ACCOUNT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn api(server: &str) -> Api {
    Api::new(server, local::shared_or(ACCOUNT.get().map(String::as_str)))
}

pub(crate) fn die(m: &str) -> ! {
    eprintln!("wz: {m}");
    std::process::exit(1)
}

pub(crate) fn ok<T>(r: warpzone_core::Result<T>) -> T {
    r.unwrap_or_else(|e| die(&e.to_string()))
}

pub(crate) fn print<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
}

pub(crate) fn arg<'a>(a: &'a [String], i: usize, what: &str) -> &'a str {
    a.get(i).map(String::as_str).unwrap_or_else(|| die(&format!("missing {what}; see `wz help`")))
}

/// `wz publish <game> <version> [--prerelease] [--name N] [--notes FILE]
/// [--descriptor FILE] [--art FILE] <assets...>`
fn publish_cmd(server: &str, a: &[String]) {
    use std::path::PathBuf;
    use warpzone_core::publish::{self, Release};
    let token = std::env::var("WARPZONE_PUBLISH_TOKEN").unwrap_or_default();
    if token.trim().is_empty() {
        die("WARPZONE_PUBLISH_TOKEN is not set");
    }
    let mut rel = Release::default();
    let mut assets = Vec::new();
    let mut rest = a[1..].iter();
    let mut positional = Vec::new();
    let mut notes_file: Option<String> = None;
    let mut add = false;
    while let Some(x) = rest.next() {
        let mut value = |what: &str| rest.next().cloned().unwrap_or_else(|| die(&format!("{x} needs {what}")));
        match x.as_str() {
            "--add" => add = true,
            "--files-at" => rel.files_at = Some(value("the address of a GitHub release's files")),
            "--prerelease" => rel.prerelease = true,
            "--name" => rel.name = value("a name"),
            "--notes" => notes_file = Some(value("a file or folder")),
            "--descriptor" => rel.descriptor = Some(PathBuf::from(value("a file"))),
            "--art" => rel.art = Some(PathBuf::from(value("a file"))),
            "--rules" => {
                let r = value("a rules number");
                if !warpzone_protocol::api::valid_rules(&r) {
                    die("--rules is 1-40 characters of letters, digits and . _ - +");
                }
                if !rel.rules.contains(&r) {
                    rel.rules.push(r);
                }
                if rel.rules.len() > warpzone_protocol::api::MAX_RULES {
                    die(&format!("at most {} --rules", warpzone_protocol::api::MAX_RULES));
                }
            }
            s if s.starts_with("--") => die(&format!("unknown option {s}; see `wz help`")),
            _ if positional.len() < 2 => positional.push(x.clone()),
            _ => assets.push(PathBuf::from(x)),
        }
    }
    if positional.len() < 2 || assets.is_empty() {
        die("usage: wz publish <game> <version> [--add] [--prerelease] [--name N] [--notes FILE] [--descriptor FILE] [--art FILE] [--rules R] <assets...>");
    }
    let (game, version) = (&positional[0], &positional[1]);
    if add {
        // Files for platforms a published version has none for; nothing else changes.
        if rel.prerelease || !rel.name.is_empty() || notes_file.is_some() || rel.descriptor.is_some() || rel.art.is_some() || !rel.rules.is_empty() {
            die("--add only adds files to a published version; its notes, name, rules and descriptor stay as they are");
        }
        let seen = ok(publish::add(server, token.trim(), game, version, &assets, rel.files_at.as_deref(), &mut |line| eprintln!("{line}")));
        for (platform, asset) in &seen.assets {
            println!("{platform:<10} {} ({} bytes, sha256 {})", asset.name, asset.size, asset.sha256.as_deref().unwrap_or("?"));
        }
        println!("added to {game} {version}");
        return;
    }
    // Markdown, a JSON file of languages (per version or not) or a folder of <language>.md.
    if let Some(file) = &notes_file {
        (rel.notes, rel.notes_i18n) = ok(publish::read_notes(std::path::Path::new(file), version));
    }
    let done = ok(publish::publish(server, token.trim(), game, version, &rel, &assets, &mut |line| eprintln!("{line}")));
    for (platform, asset) in &done.release.assets {
        println!("{platform:<10} {} ({} bytes, sha256 {})", asset.name, asset.size, asset.sha256.as_deref().unwrap_or("?"));
    }
    match done.latest.as_deref() {
        Some(v) if v == done.release.version => println!("{game} {version} is live"),
        Some(v) => println!("{game} {version} is published, but players are offered {v}"),
        None => println!("{game} {version} is published, but players are offered nothing: the descriptor does not offer prereleases"),
    }
}

/// `-h` or `--help` anywhere after the command (`publish` notes and file
/// names are never these two words).
fn wants_help(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| a == "-h" || a == "--help")
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut server = warpzone_core::server_url();
    if let Some(i) = args.iter().position(|a| a == "--server") {
        server = args.get(i + 1).cloned().unwrap_or_else(|| die("--server needs a URL"));
        args.drain(i..i + 2);
    }
    if let Some(i) = args.iter().position(|a| a == "--account") {
        let who = args.get(i + 1).cloned().unwrap_or_else(|| die("--account needs an account id or name"));
        let _ = ACCOUNT.set(who);
        args.drain(i..i + 2);
    }
    let cmd = args.first().cloned().unwrap_or_else(|| "help".into());
    let a = &args;
    // `wz <command> --help` shows the help instead of running the command
    // (2026-11-07: `wz delete-account --help` deleted the account).
    if wants_help(a) {
        print!("{HELP}");
        return;
    }
    match cmd.as_str() {
        "help" | "-h" | "--help" => print!("{HELP}"),
        "--version" | "version" => println!("wz {}", env!("CARGO_PKG_VERSION")),
        "whoami" => {
            let api = api(&server);
            let l = ok(api.login());
            println!("server   {server}");
            println!("home     {}", paths::home().display());
            println!("key      {}", api.identity().public_hex());
            match l.account {
                Some(acc) => println!("account  {} (id {})", acc.username, acc.id),
                None => println!("account  none yet — `wz register <username>`"),
            }
            if !l.roles.is_empty() {
                println!("roles    {}", l.roles.join(", "));
            }
        }
        "register" => print(&ok(api(&server).register(arg(a, 1, "username")))),
        "recovery-code" => {
            let id = local::shared_or(ACCOUNT.get().map(String::as_str));
            eprintln!("Anyone with this code can play as you. Store it like a password.");
            println!("{}", id.recovery_code());
        }
        "restore" => {
            let code = a[1..].join(" ");
            let id = Identity::from_recovery_code(&code).unwrap_or_else(|| die("that is not a valid recovery code"));
            let p = paths::identity_file();
            if p.exists() {
                let backup = p.with_extension(format!("replaced-{}", warpzone_protocol::now()));
                ok(std::fs::rename(&p, &backup).map_err(Into::into));
                eprintln!("previous identity kept as {}", backup.display());
            }
            ok(id.save(&p).map_err(Into::into));
            println!("restored identity {}", id.public_hex());
        }
        "link-code" => {
            let c = ok(api(&server).link_code());
            println!("{}  (valid {} minutes; run `wz link {}` on the other device)", c.code, c.expires_in / 60, c.code);
            eprintln!("controller buttons: {}", warpzone_protocol::names::pad_text_of(&c.code));
        }
        "link" => print(&ok(api(&server).link(arg(a, 1, "code")))),
        "delete-account" => print(&ok(api(&server).delete_account())),
        "accounts" => local::accounts_cmd(&server, a),
        "friends" => friends_cmd(&api(&server), a),
        "achievements" => achievements_cmd(&server, a),
        "replays" => replays_cmd(&api(&server), a),
        "sync" => local::sync_cmd(&server, ACCOUNT.get().map(String::as_str), a),
        "games" => {
            for g in ok(api(&server).games()) {
                println!("{:<24} tier {}  {}", g.id, g.tier, g.tagline);
            }
        }
        "rooms" => {
            for r in ok(api(&server).rooms(a.get(1).map(String::as_str), false)) {
                // Rooms of other servers (federation) are named `<server>/<id>`.
                let id = warpzone_core::federation::room_ref(&r);
                println!("{id}  {:<18} {:<28} {}/{}  {:?}/{:?}", r.game, r.name, r.players, r.max_players, r.entry, r.audience.skill);
            }
        }
        "servers" => {
            let k = warpzone_core::federation::known_servers();
            println!("known_servers.json (serial {}{}):", k.serial, if warpzone_core::federation::trusted_key_is_dev() { ", development key" } else { "" });
            for s in &k.servers {
                println!("  {}{}", s.url, if s.aliases.is_empty() { String::new() } else { format!("  (also {})", s.aliases.join(", ")) });
            }
            let peers = warpzone_core::federation::peers(&api(&server));
            println!("servers {server} knows: {}", peers.len());
            for d in peers {
                println!("  {:<40} {} ({})", d.url, d.name, d.version);
            }
        }
        "updates" => print(&ok(api(&server).updates(arg(a, 1, "game"), arg(a, 2, "version")))),
        "changelog" => {
            for e in ok(api(&server).changelog(arg(a, 1, "game"))) {
                println!("## {} {} ({})\n{}\n", e.version, if e.prerelease { "[preview]" } else { "" }, e.published.get(..10).unwrap_or(""), e.notes.trim());
            }
        }
        "publish" => publish_cmd(&server, a),
        "releases" => {
            let list = ok(api(&server).releases(arg(a, 1, "game")));
            let mut total = 0;
            for r in &list {
                total += r.bytes;
                println!(
                    "{:<20} {:<10} rules {:<16} {:<7} {}",
                    r.version,
                    r.published.get(..10).unwrap_or(""),
                    if r.rules.is_empty() { "-".to_string() } else { r.rules.join(",") },
                    if r.pinned { "pinned" } else { "" },
                    match (r.kept, r.elsewhere) {
                        (false, _) => "notes only".to_string(),
                        (true, 0) => format!("{} MB", r.bytes.div_ceil(1024 * 1024)),
                        (true, n) => format!("{} MB, {n} file(s) elsewhere", r.bytes.div_ceil(1024 * 1024)),
                    }
                );
            }
            println!("{} releases, {} MB kept", list.len(), total.div_ceil(1024 * 1024));
        }
        "release" => {
            let token = std::env::var("WARPZONE_PUBLISH_TOKEN").unwrap_or_default();
            if token.trim().is_empty() {
                die("WARPZONE_PUBLISH_TOKEN is not set");
            }
            let pinned = match arg(a, 1, "pin, unpin or files-at") {
                "pin" => true,
                "unpin" => false,
                "files-at" => {
                    let (game, version, base) = (arg(a, 2, "game"), arg(a, 3, "version"), arg(a, 4, "the address of a GitHub release's files"));
                    let names: Vec<String> = a.iter().skip(5).cloned().collect();
                    let r = ok(warpzone_core::publish::files_at(&server, token.trim(), game, version, base, &names));
                    for n in &r.moved {
                        println!("{n}: at {}/{n}", base.trim_end_matches('/'));
                    }
                    println!("{game} {version}: {} file(s) elsewhere, {} MB freed on the server", r.moved.len(), r.freed.div_ceil(1024 * 1024));
                    return;
                }
                x => die(&format!("wz release {x}: pin, unpin or files-at")),
            };
            let (game, version) = (arg(a, 2, "game"), arg(a, 3, "version"));
            let r = ok(warpzone_core::publish::pin(&server, token.trim(), game, version, pinned));
            println!(
                "{game} {}: {}, {}",
                r.version,
                if r.pinned { "pinned" } else { "not pinned" },
                if r.kept { "files kept" } else { "only its notes are kept" }
            );
        }
        "notes" => {
            let token = std::env::var("WARPZONE_PUBLISH_TOKEN").unwrap_or_default();
            if token.trim().is_empty() {
                die("WARPZONE_PUBLISH_TOKEN is not set");
            }
            let (game, version, file) = (arg(a, 1, "game"), arg(a, 2, "version"), arg(a, 3, "notes file"));
            let (notes, i18n) = ok(warpzone_core::publish::read_notes(std::path::Path::new(file), version));
            ok(warpzone_core::publish::set_notes(&server, token.trim(), game, version, &notes, &i18n));
            println!("{game} {version}: new release notes are live");
        }
        "tile" => {
            let token = std::env::var("WARPZONE_PUBLISH_TOKEN").unwrap_or_default();
            if token.trim().is_empty() {
                die("WARPZONE_PUBLISH_TOKEN is not set");
            }
            let (game, file) = (arg(a, 1, "game"), arg(a, 2, "image file or --remove"));
            if file == "--remove" {
                ok(warpzone_core::publish::set_tile(&server, token.trim(), game, None));
                println!("{game}: launcher tile removed");
            } else {
                let bytes = std::fs::read(file).unwrap_or_else(|e| die(&format!("{file}: {e}")));
                let hash = ok(warpzone_core::publish::set_tile(&server, token.trim(), game, Some(&bytes)));
                println!("{game}: launcher tile {} is live", hash.unwrap_or_default());
            }
        }
        "install" => {
            let api = api(&server);
            let game = arg(a, 1, "game");
            let desc = ok(api.game(game));
            let rel = ok(api.release(game));
            if let Some(r) = &desc.requires {
                eprintln!("note: {} needs {r}", desc.name);
            }
            let started = Instant::now();
            let i = ok(install::install(&api, &desc, &rel, &mut |n| {
                if started.elapsed().as_millis() % 500 < 5 {
                    eprint!("\r{:.1} MB", n as f64 / 1_048_576.0);
                }
            }));
            eprintln!();
            println!("installed {} {} ({}) in {}, verified by {}", desc.name, i.version, i.platform, i.dir.display(), i.verified_by);
        }
        "installed" => {
            if let Ok(rd) = std::fs::read_dir(paths::games_dir()) {
                for e in rd.flatten() {
                    if let Some(i) = install::installed(&e.file_name().to_string_lossy()) {
                        println!("{:<24} {:<10} {}", i.game, i.version, i.dir.display());
                    }
                }
            }
        }
        "launch" => {
            let api = api(&server);
            let game = arg(a, 1, "game");
            let desc = ok(api.game(game));
            let i = install::installed(game).unwrap_or_else(|| die("not installed here; `wz install` first"));
            let mut child = ok(install::launch(&desc, &i, &a[2..]));
            let _ = child.wait();
        }
        "find-data" => {
            let desc = ok(api(&server).game(arg(a, 1, "game")));
            let inst = install::installed(&desc.id);
            if desc.data.is_empty() {
                println!("{} needs no extra game data", desc.name);
            }
            let extra: Vec<std::path::PathBuf> = a[2..].iter().map(std::path::PathBuf::from).collect();
            for r in &desc.data {
                let present = warpzone_core::gamedata::present(r, inst.as_ref().map(|i| i.dir.as_path()));
                println!("{} — {}", r.label, if present { "already in place" } else { "needed" });
                let found = warpzone_core::gamedata::find(r, &extra);
                for f in &found {
                    let c = warpzone_core::gamedata::check(r, &f.path);
                    println!("  found ({}) {}  [{:?}]", f.source, f.path.display(), c);
                }
                if found.is_empty() && !present {
                    println!("  not found. Looked in Steam, GOG/Heroic/Lutris/Wine and discs.");
                    for f in r.fetch.iter().take(1) {
                        println!("  free download: `wz fetch-data {}` gets it from {} ({})", desc.id, f.label, f.license);
                    }
                    for l in r.free.iter() {
                        println!("  free: {} {}", l.label, l.url);
                    }
                    for l in r.buy.iter() {
                        println!("  buy:  {} {}", l.label, l.url);
                    }
                }
            }
        }
        "fetch-data" => {
            let api = api(&server);
            let desc = ok(api.game(arg(a, 1, "game")));
            if !desc.data.iter().any(warpzone_core::gamedata::fetchable) {
                die(&format!("{} has no game data the launcher may download; see `wz find-data {}`", desc.name, desc.id));
            }
            for r in desc.data.iter().filter(|r| warpzone_core::gamedata::fetchable(r)) {
                let p = ok(warpzone_core::gamedata::fetch(&api, r, &mut |_| {}));
                println!("{} — downloaded and verified: {}", r.label, p.display());
                for f in warpzone_core::gamedata::find(r, &[]) {
                    println!("  found ({}) {}", f.source, f.path.display());
                }
            }
        }
        "send-data" => {
            use warpzone_core::transfer;
            let api = std::sync::Arc::new(api(&server));
            let desc = ok(api.game(arg(a, 1, "game")));
            let only = a.iter().position(|x| x == "--data").and_then(|i| a.get(i + 1)).cloned();
            let extra: Vec<std::path::PathBuf> =
                a[2..].iter().enumerate().filter(|(i, x)| !x.starts_with("--") && (*i == 0 || a[2 + i - 1] != "--data")).map(|(_, x)| x.into()).collect();
            let mut senders = Vec::new();
            for r in desc.data.iter().filter(|r| only.as_ref().is_none_or(|o| *o == r.id)) {
                let found = warpzone_core::gamedata::find(r, &extra);
                let checks: Vec<_> = found.iter().map(|f| warpzone_core::gamedata::check(r, &f.path)).collect();
                let best = found
                    .iter()
                    .zip(&checks)
                    .find(|(_, c)| matches!(c, warpzone_core::gamedata::Check::Verified(_)))
                    .or_else(|| found.iter().zip(&checks).find(|(_, c)| !matches!(c, warpzone_core::gamedata::Check::Unsupported(_))));
                let Some((f, _)) = best else {
                    println!("{} — not found here (`wz find-data {}`)", r.label, desc.id);
                    continue;
                };
                println!("{} — preparing {}", r.label, f.path.display());
                let scratch = warpzone_core::paths::home().join("cache").join("transfer");
                let p = ok(transfer::prepare(&f.path, r, &scratch, &mut |_, _| {}));
                let s = ok(transfer::Sender::start(api.clone(), &desc.id, r, p));
                println!("  offered: {} ({} bytes) at {}", s.offer().name, s.offer().size, s.offer().addrs.join(", "));
                senders.push(s);
            }
            if senders.is_empty() {
                die("nothing to send");
            }
            println!(
                "On your other device: Warpzone, {}, \"Get from {}\" (or `wz get-data {}`). Ctrl-C stops.",
                desc.name,
                warpzone_core::sync::device_name(),
                desc.id
            );
            let mut last = Vec::new();
            while senders.iter().any(|s| !s.status().stopped) {
                let now: Vec<_> = senders.iter().map(|s| s.status()).collect();
                if now.iter().map(|s| (s.done, s.active, s.error.clone())).ne(last.iter().map(|s: &transfer::SendStatus| (s.done, s.active, s.error.clone()))) {
                    for (s, st) in senders.iter().zip(&now) {
                        println!(
                            "  {}: {} received it, {} receiving{}",
                            s.offer().name,
                            st.done,
                            st.active,
                            st.error.as_ref().map(|e| format!(" ({e})")).unwrap_or_default()
                        );
                    }
                    last = now;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
        "get-data" => {
            use warpzone_core::transfer;
            let api = api(&server);
            let desc = ok(api.game(arg(a, 1, "game")));
            let offers = ok(transfer::offers(&api, Some(&desc.id)));
            if offers.is_empty() {
                die(&format!(
                    "none of your other devices offers files for {}: run `wz send-data {}` (or the launcher's \"Send to my other devices\") there",
                    desc.name, desc.id
                ));
            }
            let mut seen = std::collections::HashSet::new();
            for o in offers.iter().rev().filter(|o| seen.insert(o.data.clone())) {
                println!("{} — from {} ({} bytes)", o.label, o.device, o.size);
                let p = ok(transfer::receive(o, &transfer::received_dir(&o.data), &mut |_, _| {}));
                println!("  received: {}", p.display());
            }
        }
        "rollback" => {
            let i = ok(install::rollback(arg(a, 1, "game")));
            println!("now on {} {}", i.game, i.version);
        }
        "uninstall" => {
            ok(install::uninstall(arg(a, 1, "game")));
            println!("removed");
        }
        "standings" => {
            let s = ok(api(&server).standings(arg(a, 1, "game"), arg(a, 2, "queue"), a.get(3).map(String::as_str)));
            println!("season {} (current {}), {} placing", s.season, s.current_season, s.placing);
            for r in s.standings {
                println!("{:>4}. {:<16} {:>5}  {} games, {} wins", r.rank, r.username, r.rating, r.games, r.wins);
            }
        }
        "board" => {
            let b = ok(api(&server).board(
                arg(a, 1, "game"),
                arg(a, 2, "board"),
                a.get(3).map(String::as_str).unwrap_or("stock"),
                a.get(4).map(String::as_str).unwrap_or("all"),
            ));
            println!("{} ({}, {})", b.title, b.ruleset, b.season);
            for e in b.entries {
                println!("{:>4}. {:<16} {}", e.rank, e.username, e.value);
            }
        }
        "board-keys" => {
            let k = ok(api(&server).board_keys(
                arg(a, 1, "game"),
                arg(a, 2, "family"),
                a.get(3).map(String::as_str).unwrap_or("stock"),
                a.get(4).map(String::as_str).unwrap_or("all"),
                1000,
            ));
            println!("{} ({}, {})", k.title, k.ruleset, k.season);
            for e in k.keys {
                println!("{}.{:<40} {:>5} players", k.board, e.key, e.players);
            }
        }
        "mods" => {
            for m in ok(api(&server).mods(arg(a, 1, "game"), None, a.get(2).map(String::as_str))) {
                println!("{:<24} {:<10} {:<12} {:>6} dl  by {}", m.name, m.latest, m.category, m.downloads, m.author);
            }
        }
        "mod" => print(&ok(api(&server).mod_detail(arg(a, 1, "game"), arg(a, 2, "name")))),
        "mod-new" => {
            let dir = Path::new(arg(a, 1, "directory"));
            let m = Manifest {
                name: "my-mod".into(),
                version: "1.0.0".into(),
                title: "My mod".into(),
                category: "CHANGE-ME".into(),
                game_version: "*".into(),
                dependencies: vec![],
                license: "CC-BY-4.0".into(),
                description: "What it does.".into(),
                tags: vec![],
                homepage: None,
                extra: serde_json::Value::Null,
            };
            let p = dir.join("warpzone-mod.json");
            ok(std::fs::write(&p, serde_json::to_vec_pretty(&m).unwrap()).map_err(Into::into));
            println!("wrote {} — set the category to one of the game's (`wz game`), then `wz mod-upload`", p.display());
        }
        "mod-upload" => {
            let game = arg(a, 1, "game");
            let m: Manifest =
                serde_json::from_slice(&ok(std::fs::read(arg(a, 2, "manifest")).map_err(Into::into))).unwrap_or_else(|e| die(&format!("manifest: {e}")));
            if let Err(e) = m.check() {
                die(&e.to_string());
            }
            let r = ok(api(&server).upload_mod(game, &m, Path::new(arg(a, 3, "archive"))));
            println!("{} {} uploaded ({}): a moderator reviews it before it is public", r.name, r.version, r.state);
        }
        "resolve" => print(&ok(api(&server).resolve(arg(a, 1, "game"), arg(a, 2, "game version"), a[3..].to_vec()))),
        "mod-sync" => {
            let api = api(&server);
            let game = arg(a, 1, "game");
            let lock = ok(api.lockfile(game, arg(a, 2, "lockfile hash")));
            let extract = api.game(game).ok().and_then(|g| g.mods).is_some_and(|m| m.install == "extract");
            let paths = ok(ModStore::new(game, extract).sync(&api, &lock, &mut |d, t| eprint!("\r{d}/{t} bytes")));
            eprintln!();
            for p in paths {
                println!("{}", p.display());
            }
        }
        "mod-installed" => {
            let s = ModStore::new(arg(a, 1, "game"), false);
            let active = s.active();
            for m in s.installed() {
                let on = active.as_ref().is_some_and(|l| l.mods.iter().any(|e| e.name == m.name && e.version == m.version));
                println!("{} {:<24} {}", if on { "*" } else { " " }, m.name, m.version);
            }
        }
        "queue" => {
            let q = ok(api(&server).moderation_queue());
            for p in &q.pending {
                println!(
                    "PENDING {}/{} {}  \"{}\" [{}] by {}, {} KiB{}",
                    p.game,
                    p.name,
                    p.version,
                    p.title,
                    p.category,
                    p.author,
                    p.size / 1024,
                    if p.contains_code { ", may contain code" } else { "" }
                );
                for n in &p.notes {
                    println!("    note ({}): {}", n.role, n.text.lines().next().unwrap_or(""));
                    // A pre-review's findings, without its file listing.
                    if n.text.starts_with(warpzone_core::prereview::MARKER) {
                        for l in n.text.lines().skip(1).take_while(|l| *l != "Files:") {
                            println!("      {l}");
                        }
                    }
                }
                println!("    download: {server}{}", p.download);
            }
            for r in &q.reports {
                println!(
                    "REPORT #{} {} {} {} — {} by {}{}",
                    r.id,
                    r.target,
                    r.game.as_deref().unwrap_or(""),
                    r.name,
                    r.reason,
                    r.reporter,
                    r.detail.as_ref().map(|d| format!(": {d}")).unwrap_or_default()
                );
            }
            if q.pending.is_empty() && q.reports.is_empty() {
                println!("nothing waiting");
            }
        }
        "approve" | "hide" | "unhide" => {
            print(&ok(api(&server).decide(arg(a, 1, "game"), arg(a, 2, "name"), arg(a, 3, "version"), &cmd, None)));
        }
        "reject" => {
            let reason = arg(a, 4, &format!("reason ({})", REJECT_REASONS.join(", ")));
            print(&ok(api(&server).decide(arg(a, 1, "game"), arg(a, 2, "name"), arg(a, 3, "version"), "reject", Some(reason))));
        }
        "pre-review" => {
            let every = a
                .iter()
                .position(|x| x == "--watch")
                .map(|i| a.get(i + 1).and_then(|v| v.parse::<u64>().ok()).filter(|v| *v >= 10).unwrap_or_else(|| die("--watch takes seconds (10 or more)")));
            let api = api(&server);
            let work = warpzone_core::paths::home().join("cache").join("prereview");
            loop {
                match warpzone_core::prereview::run_once(&api, &work) {
                    Ok(p) => {
                        for r in &p.reviewed {
                            println!("noted {r}");
                        }
                        for f in &p.failed {
                            eprintln!("wz: pre-review {f}");
                        }
                        if every.is_none() {
                            if p.reviewed.is_empty() && p.failed.is_empty() {
                                println!("nothing new to pre-review ({} already done)", p.skipped);
                            }
                            if !p.failed.is_empty() {
                                std::process::exit(1);
                            }
                        }
                    }
                    Err(e) if every.is_some() => eprintln!("wz: pre-review: {e}"),
                    Err(e) => die(&e.to_string()),
                }
                match every {
                    Some(s) => std::thread::sleep(std::time::Duration::from_secs(s)),
                    None => break,
                }
            }
        }
        "note" => print(&ok(api(&server).note(arg(a, 1, "game"), arg(a, 2, "name"), arg(a, 3, "version"), &a[4..].join(" ")))),
        "report" => {
            let opt = |name: &str| a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).map(String::as_str);
            let detail = match opt("--detail") {
                Some("-") => {
                    let mut t = String::new();
                    ok(std::io::Read::read_to_string(&mut std::io::stdin(), &mut t).map_err(Into::into));
                    t
                }
                Some(f) => ok(std::fs::read_to_string(f).map_err(Into::into)),
                None => String::new(),
            };
            let client = warpzone_core::feedback::client_name("wz", env!("CARGO_PKG_VERSION"));
            let req = warpzone_core::feedback::request(arg(a, 1, "game"), arg(a, 2, "kind"), arg(a, 3, "title"), &detail, opt("--version"), &client);
            print(&ok(api(&server).feedback(&req)))
        }
        "feedback" if a.get(1).is_some_and(|x| x == "files") => {
            let token = std::env::var("WARPZONE_PUBLISH_TOKEN").unwrap_or_default();
            if token.trim().is_empty() {
                die("WARPZONE_PUBLISH_TOKEN is not set");
            }
            let id: i64 = arg(a, 2, "report id").parse().unwrap_or_else(|_| die("id is a number"));
            let dir = std::path::PathBuf::from(a.get(3).cloned().unwrap_or_else(|| format!("feedback-{id}")));
            let files = ok(warpzone_core::publish::feedback_files(&server, token.trim(), id));
            if files.is_empty() {
                println!("report {id} has no files");
                return;
            }
            ok(std::fs::create_dir_all(&dir).map_err(Into::into));
            for f in files {
                let bytes = ok(warpzone_core::publish::feedback_file(&server, token.trim(), id, &f.name));
                let path = dir.join(&f.name);
                ok(std::fs::write(&path, bytes).map_err(Into::into));
                println!("{} ({} KiB)", path.display(), f.size.div_ceil(1024));
            }
        }
        "feedback" => print(&ok(api(&server).feedback_list(a.get(1).map(String::as_str)))),
        "close-report" => print(&ok(api(&server).close_report(arg(a, 1, "id").parse().unwrap_or_else(|_| die("id is a number"))))),
        "rename-user" => {
            let v: serde_json::Value =
                ok(api(&server).post(&format!("/moderation/accounts/{}/rename", arg(a, 1, "old")), &serde_json::json!({ "username": arg(a, 2, "new") })));
            print(&v);
        }
        "names" => {
            let v: serde_json::Value = ok(api(&server).get(&format!("/moderation/accounts/{}/names", arg(a, 1, "name"))));
            print(&v);
        }
        "netcheck" => netcheck(&server),
        "host" => net_test(&server, arg(a, 1, "game"), None, a.iter().any(|x| x == "--relay")),
        "join" => net_test(&server, arg(a, 1, "game"), Some(arg(a, 2, "code").to_string()), a.iter().any(|x| x == "--relay")),
        other => die(&format!("unknown command {other}; see `wz help`")),
    }
}

fn friends_cmd(api: &Api, a: &[String]) {
    let name = |what| arg(a, 2, what);
    match a.get(1).map(String::as_str).unwrap_or("list") {
        "list" => {
            let f = ok(api.friends());
            for x in &f.friends {
                let state = if !x.online { "offline".to_string() } else { x.game.as_ref().map_or("online".to_string(), |g| format!("playing {g}")) };
                let state = if x.away { format!("{state}, away") } else { state };
                println!("{:<16} {state}", x.username);
            }
            for r in &f.incoming {
                println!("request {:<8} from {} (`wz friends accept {}`)", r.id, r.username, r.id);
            }
            for r in &f.outgoing {
                println!("request {:<8} to {}, waiting", r.id, r.username);
            }
            for b in &f.blocks {
                println!("blocked {}", b.username);
            }
            if f.appear_offline {
                println!("you appear offline to your friends");
            } else if f.away {
                println!("you are away for your friends");
            }
        }
        "add" => {
            // A name can look like a code, so that it is not a code decides.
            let who = name("username or friend code");
            let looks_like_code = warpzone_protocol::names::is_code(&warpzone_protocol::names::normalize_code(who), warpzone_protocol::names::FRIEND_CODE_LEN);
            let r = match looks_like_code.then(|| api.friend_request_by_code(who)) {
                Some(Err(e)) if e.code() != "not_found" => Err(e),
                Some(Ok(r)) => Ok(r),
                _ => api.friend_request(who),
            };
            print(&ok(r));
        }
        "accept" | "decline" => {
            let id = name("request id").parse().unwrap_or_else(|_| die("the id is a number; see `wz friends`"));
            print(&ok(api.answer_friend_request(id, a[1] == "accept")));
        }
        "remove" => print(&ok(api.remove_friend(name("username")))),
        "block" => print(&ok(api.block(name("username")))),
        "unblock" => print(&ok(api.unblock(name("username")))),
        "code" => {
            let c = if a.iter().any(|x| x == "--rotate") { api.rotate_friend_code() } else { api.friend_code() };
            let c = ok(c).code;
            println!("{c}");
            eprintln!("controller buttons: {}", warpzone_protocol::names::pad_text_of(&c));
        }
        // The three states (0.3.101): online, away, invisible ("offline").
        "online" | "away" | "offline" => {
            let away = (a[1] != "offline").then_some(a[1] == "away");
            print(&ok(api.set_presence(&PresenceUpdate { appear_offline: Some(a[1] == "offline"), away, game: None })))
        }
        other => die(&format!("unknown friends command {other}; see `wz help`")),
    }
}

fn achievements_cmd(server: &str, a: &[String]) {
    if a.get(1).map(String::as_str) == Some("local") {
        let accounts = warpzone_core::accounts::Accounts::open();
        let id = ACCOUNT.get().map_or(warpzone_core::accounts::PRIMARY.to_string(), |who| local::find(&accounts, who).id);
        let store = ok(warpzone_core::achievements::Store::open(&accounts, &id, arg(a, 2, "game")));
        for u in ok(store.list()) {
            let state = if u.sent { "sent" } else { "waiting" };
            println!("{:<24} {:>12}  {state}{}", u.id, u.at, u.refused.map(|r| format!(": {r}")).unwrap_or_default());
        }
        return;
    }
    let r = ok(api(server).achievements(arg(a, 1, "username"), a.get(2).map(String::as_str)));
    for e in r.achievements {
        println!("{:<24} {:<24} {}", e.game, e.id, e.unlocked);
    }
}

fn replays_cmd(api: &Api, a: &[String]) {
    let token = |i: usize| a.get(i).map(String::as_str);
    match a.get(1).map(String::as_str) {
        None => die("missing game; see `wz help`"),
        Some("info") => print(&ok(api.replay(arg(a, 2, "replay id"), token(3)))),
        Some("upload") => {
            let file = Path::new(arg(a, 3, "file"));
            let reader = warpzone_kit::replay::ReplayReader::open(file).unwrap_or_else(|e| die(&e.to_string()));
            print(&ok(api.upload_replay(arg(a, 2, "game"), file, reader.duration_ticks())));
        }
        Some("download") => {
            let size = ok(api.download_replay(arg(a, 2, "replay id"), token(4), Path::new(arg(a, 3, "file"))));
            println!("{size} bytes");
        }
        Some("share") => {
            let id = arg(a, 2, "replay id");
            let r = if a.iter().any(|x| x == "--revoke") { api.unshare_replay(id) } else { api.share_replay(id) };
            print(&ok(r));
        }
        Some("delete") => print(&ok(api.delete_replay(arg(a, 2, "replay id")))),
        Some(game) => {
            for r in ok(api.replays(game, None, None)) {
                let who: Vec<&str> = r.players.iter().map(|p| p.name.as_str()).collect();
                println!("{}  {:<8} {} ticks  {}  {}", r.id, r.version, r.duration_ticks, if r.ranked { "ranked" } else { "private" }, who.join(", "));
            }
        }
    }
}

fn netcheck(server: &str) {
    let api = api(server);
    let info = ok(api.info());
    println!("server {} ({}), UDP {}", info.name, info.version, info.udp.join(", "));
    let mut net = warpzone_core::net::Net::new(local::shared_or(ACCOUNT.get().map(String::as_str)), &info.udp, &info.server_key)
        .unwrap_or_else(|e| die(&format!("udp: {e}")));
    let t = Instant::now();
    while !net.stun_done() && t.elapsed() < Duration::from_secs(4) {
        net.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("local UDP port {}", net.local_port());
    let c = net.candidates();
    if c.is_empty() {
        println!("no candidates: UDP to the server seems blocked — games will not connect");
    }
    for a in c {
        println!("candidate {a}");
    }
    if !net.stun_done() {
        println!("(not every address family answered; IPv6 may be unavailable here)");
    }
}

fn net_test(server: &str, game: &str, code: Option<String>, relay: bool) {
    let mut cfg = Config::new(game, "0.0.0-wz-test");
    cfg.server = server.into();
    cfg.identity = Some(local::shared_or(ACCOUNT.get().map(String::as_str)));
    let mut c = ok(Client::new(cfg));
    let t = Instant::now();
    while c.net_candidates().is_empty() && t.elapsed() < Duration::from_secs(10) {
        c.poll();
        while let Some(e) = c.next_event() {
            if let Event::Error { op, message, .. } = e {
                die(&format!("{op}: {message}"));
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if c.account().is_none() {
        die("this device has no username yet: `wz register <name>`");
    }
    if relay {
        c.force_relay(true);
    }
    match &code {
        None => c.host(HostOptions { max_players: 2, visibility: Visibility::Unlisted, ..Default::default() }),
        Some(code) => c.join_code(code),
    }
    let mut last_ping = Instant::now();
    let mut seq = 0u32;
    loop {
        c.poll();
        while let Some(e) = c.next_event() {
            match e {
                Event::RoomHosted { code, invite, .. } => println!("hosting — join with: wz join {game} {}\ninvite: {invite}", code.unwrap_or_default()),
                Event::RoomJoined { room, .. } => println!("in room {} ({})", room.id, room.name),
                Event::PeerJoined { username, .. } => println!("{username} joined, connecting…"),
                Event::PeerConnected { peer, relayed } => {
                    println!("connected to {} — {}", c.peer_name(peer).unwrap_or_default(), if relayed { "via relay" } else { "direct" })
                }
                Event::PeerPathChanged { peer, relayed } => {
                    println!("{}: now {}", c.peer_name(peer).unwrap_or_default(), if relayed { "relayed" } else { "direct" })
                }
                Event::PeerData { peer, channel, data, reliable } => {
                    if code.is_none() {
                        // Echo on the same channel and as reliably as it came:
                        // an unreliable echo of a reliable stream loses frames
                        // to ordinary packet loss (reliable sends never refuse).
                        c.send(peer, channel, &data, reliable);
                    } else if data.len() >= 4 {
                        let rtt = c.peer_rtt(peer).map(|d| d.as_millis()).unwrap_or(0);
                        println!(
                            "echo #{} from host, rtt ≈ {rtt} ms, {}",
                            u32::from_be_bytes(data[..4].try_into().unwrap()),
                            if c.peer_relayed(peer) == Some(true) { "relayed" } else { "direct" }
                        );
                    }
                }
                Event::PeerLeft { account, .. } => println!("peer {account} left"),
                Event::RoomClosed { .. } => die("room closed"),
                Event::Error { op, message, .. } => die(&format!("{op}: {message}")),
                _ => {}
            }
        }
        if code.is_some() && last_ping.elapsed() > Duration::from_secs(1) {
            last_ping = Instant::now();
            seq += 1;
            c.broadcast(0, &seq.to_be_bytes(), false);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::wants_help;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn help_after_a_command_runs_nothing() {
        assert!(wants_help(&v(&["delete-account", "--help"])));
        assert!(wants_help(&v(&["publish", "game", "-h"])));
        assert!(!wants_help(&v(&["delete-account"])));
        assert!(!wants_help(&v(&["--help"])));
    }
}
