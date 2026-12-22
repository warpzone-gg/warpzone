//! `wz accounts ...` (the accounts on this machine) and `wz sync ...` (a
//! game's synced settings, progress and savegames — for testing; games do
//! this themselves through `warpzone_core::sync`).

use crate::{arg, die, ok, print};
use serde_json::Value;
use std::sync::Arc;
use warpzone_core::accounts::{AccountState, Accounts, LocalAccount, RegisterOutcome};
use warpzone_core::api::Api;
use warpzone_core::identity::Identity;
use warpzone_core::sync::{Choice, FlushReport, Store};
use warpzone_protocol::sync::BlobMeta;

/// A local account by id, username or chosen name (case-insensitive).
pub fn find(accounts: &Accounts, who: &str) -> LocalAccount {
    let list = ok(accounts.list());
    let lower = who.to_ascii_lowercase();
    list.iter()
        .find(|a| a.id == who)
        .or_else(|| list.iter().find(|a| a.display_name().to_ascii_lowercase() == lower))
        .cloned()
        .unwrap_or_else(|| die(&format!("no account {who} on this machine; see `wz accounts`")))
}

fn when(t: i64) -> String {
    if t <= 0 {
        return "never".into();
    }
    let ago = warpzone_protocol::now() - t;
    match ago {
        i64::MIN..60 => "just now".into(),
        60..3600 => format!("{} min ago", ago / 60),
        3600..86_400 => format!("{} h ago", ago / 3600),
        _ => format!("{} days ago", ago / 86_400),
    }
}

fn state(a: &LocalAccount) -> &'static str {
    match a.state() {
        AccountState::Registered => "registered",
        AccountState::Pending => "pending (claimed when online)",
        AccountState::NameConflict => "name taken: `wz accounts rename`",
        AccountState::Unnamed => "no name: `wz accounts rename primary <name>`",
    }
}

fn outcome(name: &str, r: &RegisterOutcome) {
    match r {
        RegisterOutcome::Registered(a) => println!("{name}: registered as {}", a.username),
        RegisterOutcome::Existing(a) => println!("{name}: is {}", a.username),
        RegisterOutcome::NameTaken => println!("{name}: that name is taken — choose another with `wz accounts rename`"),
        RegisterOutcome::NameRejected(m) => println!("{name}: name refused ({m}) — choose another with `wz accounts rename`"),
        RegisterOutcome::Offline(m) => println!("{name}: server not reachable ({m}); claimed later"),
        RegisterOutcome::NoName => println!("{name}: has no name yet"),
    }
}

pub fn accounts_cmd(server: &str, a: &[String]) {
    let accounts = Accounts::open();
    match a.get(1).map(String::as_str).unwrap_or("list") {
        "list" => {
            // Learn names claimed elsewhere (`wz register`, another program)
            // and claim pending ones; offline this just leaves them pending.
            if ok(accounts.list()).iter().any(|x| !x.is_registered() && !x.name_conflict) {
                let _ = accounts.reconcile(server);
            }
            for x in ok(accounts.list()) {
                println!(
                    "{:<9} {:<18} {:<44} used {:<12} key {}",
                    x.id,
                    x.display_name(),
                    state(&x),
                    when(x.last_used),
                    &x.public_key[..16.min(x.public_key.len())]
                );
            }
        }
        "create" => {
            let x = ok(accounts.create(arg(a, 2, "name")));
            println!("created {} ({})", x.display_name(), x.id);
            outcome(x.display_name(), &ok(accounts.register(&x.id, server)));
        }
        "rename" => {
            let x = find(&accounts, arg(a, 2, "account"));
            if x.username.is_some() {
                let acc = ok(accounts.rename_registered(&x.id, server, arg(a, 3, "name")));
                println!("{}: now {}", x.id, acc.username);
                return;
            }
            let x = ok(accounts.rename(&x.id, arg(a, 3, "name")));
            outcome(x.display_name(), &ok(accounts.register(&x.id, server)));
        }
        "register" => {
            for (id, r) in accounts.reconcile(server) {
                match r {
                    Ok(r) => outcome(&id, &r),
                    Err(e) => println!("{id}: {e}"),
                }
            }
        }
        "link" => {
            let x = ok(accounts.link(arg(a, 2, "code"), server));
            println!("{} is now on this machine too ({})", x.display_name(), x.id);
        }
        "link-code" => {
            let x = find(&accounts, arg(a, 2, "account"));
            let c = ok(accounts.link_code(&x.id, server));
            println!("{}  (valid {} minutes; enter it on the other device)", c.code, c.expires_in / 60);
            eprintln!("controller buttons: {}", warpzone_protocol::names::pad_text_of(&c.code));
        }
        "recovery-code" => {
            let x = find(&accounts, arg(a, 2, "account"));
            eprintln!("Anyone with this code can play as {}. Store it like a password.", x.display_name());
            println!("{}", ok(accounts.recovery_code(&x.id)));
        }
        "remove" => {
            let x = find(&accounts, arg(a, 2, "account"));
            let check = ok(accounts.remove_check(&x.id, Some(server)));
            if let Some(w) = check.warning()
                && !a.iter().any(|s| s == "--yes")
            {
                die(&format!("{w}\nRun again with --yes to remove {} anyway.", x.display_name()));
            }
            ok(accounts.remove(&x.id));
            println!("removed {} from this machine", x.display_name());
        }
        other => die(&format!("unknown `wz accounts {other}`; see `wz help`")),
    }
}

fn store_and_api(server: &str, account: Option<&str>, game: &str) -> (Store, Api) {
    let accounts = Accounts::open();
    let x = find(&accounts, account.unwrap_or(warpzone_core::accounts::PRIMARY));
    let store = ok(accounts.sync(&x.id, game));
    let api = Api::new(x.server.as_deref().unwrap_or(server), ok(accounts.identity(&x.id)));
    (store, api)
}

fn flushed(r: &FlushReport) {
    println!("sent {}, still queued {}{}", r.pushed, r.remaining, if r.offline { " (offline)" } else { "" });
    if let Some(e) = &r.error {
        println!("stopped: {e}");
    }
    for c in &r.conflicts {
        println!("conflict: {c} changed on another device — `wz sync pull` and decide");
    }
    for x in &r.rejected {
        println!("refused: {} ({})", x.key, x.message);
    }
}

pub fn sync_cmd(server: &str, account: Option<&str>, a: &[String]) {
    let sub = arg(a, 1, "sync command (status, pull, push, get, set, saves, put, download, flush)");
    if sub == "flush" {
        for o in warpzone_core::sync::flush_all(&Accounts::open(), server) {
            print!("{} {}: ", o.account, o.game);
            match o.result {
                Ok(r) => flushed(&r),
                Err(e) => println!("{e}"),
            }
        }
        return;
    }
    let game = arg(a, 2, "game");
    let (store, api) = store_and_api(server, account, game);
    match sub {
        "status" => print(&ok(store.status())),
        "pull" => {
            let r = ok(store.fetch(&api));
            println!("revision {}; applied {}: {}", r.rev, r.applied.len(), r.applied.join(", "));
            if r.needs_prompt() {
                let choice = if a.iter().any(|s| s == "--keep-local") {
                    Choice::KeepLocal
                } else if a.iter().any(|s| s == "--newest") {
                    Choice::Newest
                } else {
                    Choice::UseRemote
                };
                for p in &r.pending {
                    println!(
                        "newer on {}: {}{}",
                        p.remote_device.as_deref().unwrap_or("another device"),
                        p.key,
                        if p.conflict { " (changed here too)" } else { "" }
                    );
                }
                ok(store.resolve(choice));
                println!("settled with {choice:?}");
            }
        }
        "push" => flushed(&ok(store.upload(&api))),
        "get" => match a.get(3) {
            Some(k) => print(&ok(store.get(k)).unwrap_or(Value::Null)),
            None => print(&ok(store.entries())),
        },
        "set" => {
            let v: Value = serde_json::from_str(arg(a, 4, "JSON value")).unwrap_or_else(|e| die(&format!("value: {e}")));
            ok(store.set(arg(a, 3, "key"), v));
            println!("changed here; `wz sync push {game}` uploads it");
        }
        "saves" => {
            for s in ok(store.saves()) {
                println!("{:<24} {:<12} {:>9} B  {}", s.name, format!("{:?}", s.state), s.size, s.meta.title.as_deref().unwrap_or(""));
            }
        }
        "put" => {
            let meta = BlobMeta { title: a.get(5).cloned(), ..Default::default() };
            ok(store.put_blob_file(arg(a, 3, "save name"), std::path::Path::new(arg(a, 4, "file")), meta));
            println!("stored here; `wz sync push {game}` uploads it");
        }
        "download" => println!("{}", ok(store.download_blob(&api, arg(a, 3, "save name"))).display()),
        other => die(&format!("unknown `wz sync {other}`; see `wz help`")),
    }
}

/// The identity `--account` selects, for every other command.
pub fn shared_or(account: Option<&str>) -> Arc<Identity> {
    match account {
        Some(who) => {
            let accounts = Accounts::open();
            let a = find(&accounts, who);
            ok(accounts.identity(&a.id))
        }
        None => Arc::new(ok(Identity::shared().map_err(Into::into))),
    }
}
