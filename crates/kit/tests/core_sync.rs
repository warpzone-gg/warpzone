//! The kit's picker and sync flow on the real core stores (feature
//! `core-sync`). Offline always; against a server when `WZ_KIT_E2E_SERVER`
//! names one (a local `warpzone-server` with a game `demo`).

#![cfg(feature = "core-sync")]

use serde_json::json;
use warpzone_core::accounts::Accounts;
use warpzone_kit::accounts::{AccountPicker, AccountStore, EntryInput, PickerItem, PickerOptions};
use warpzone_kit::core_store::HomeAccounts;
use warpzone_kit::sync::{Answer, FlowEvent, FlowState, PromptKind, SyncFlow};
use warpzone_kit::warp::{KvStore, WarpState, load_state, save_state};

fn home(dir: &std::path::Path, server: &str) -> HomeAccounts {
    HomeAccounts { accounts: Accounts::at(dir), server: server.into() }
}

#[test]
fn offline_picker_settings_and_flow() {
    let dir = tempfile::tempdir().unwrap();
    // Nothing listens on the discard port: every request fails fast.
    let mut store = home(dir.path(), "http://127.0.0.1:9");
    let mut p = AccountPicker::new(&store, "demo", PickerOptions::default(), &[]);
    while p.current() != &PickerItem::NewAccount {
        p.next(&store, &[]);
    }
    assert!(p.activate());
    for c in "Kitty".chars() {
        p.entry_input(&mut store, EntryInput::Char(c));
    }
    let sel = p.entry_input(&mut store, EntryInput::Done).expect("created offline");
    let acc = sel.account.unwrap();
    assert_eq!(acc.name, "Kitty");
    assert!(!acc.registered);
    p.save_settings(&mut store, &json!({"colour": "green"})).unwrap();
    // Another picker (another seat, or the next start) sees it with its settings.
    let q = AccountPicker::new(&store, "demo", PickerOptions { guest: false, initial: Some(acc.id.clone()) }, &[]);
    assert_eq!(q.selection(&store).unwrap().settings, Some(json!({"colour": "green"})));

    // Sync offline: ready at once, progress stays local, quit asks, upload is kept for later.
    let mut backend = store.sync(&acc.id, "demo").unwrap();
    backend.store.set("progress", json!({"level": 4})).unwrap();
    let state = WarpState { mode: "versus".into(), settings: json!({"map": 2}), save: None, updated_at: 5 };
    save_state(&mut [&mut backend as &mut dyn KvStore], &[acc.id.as_str()], &state).unwrap();
    assert_eq!(load_state(&[&backend as &dyn KvStore], &[acc.id.as_str()]), Some(state));
    let mut flow = SyncFlow::new(Box::new(backend), &acc.name);
    flow.start_loading();
    assert_eq!(flow.wait(), vec![FlowEvent::Ready { offline: true, replaced: false }]);
    flow.quit();
    assert_eq!(flow.state(), &FlowState::Asking(PromptKind::Upload));
    flow.answer(Answer::Yes);
    let ev = flow.wait();
    assert!(ev.contains(&FlowEvent::Done), "{ev:?}");
    let st = store.sync(&acc.id, "demo").unwrap().store.status().unwrap();
    assert!(st.queued > 0, "the upload waits in the journal: {st:?}");
}

#[test]
fn two_machines_through_a_server() {
    let Ok(server) = std::env::var("WZ_KIT_E2E_SERVER") else {
        eprintln!("WZ_KIT_E2E_SERVER not set: skipped");
        return;
    };
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut a = home(a_dir.path(), &server);
    let mut b = home(b_dir.path(), &server);
    let name = format!("kit{}", std::process::id() % 100_000);
    let acc = a.create(&name).unwrap();
    // create() registers in the background; do it now to be sure.
    a.accounts.register(&acc.id, &server).unwrap();

    // Machine A plays and uploads on quit.
    let sa = a.sync(&acc.id, "demo").unwrap();
    sa.store.set("progress", json!({"level": 7})).unwrap();
    let mut flow = SyncFlow::new(Box::new(sa), &name);
    flow.start_loading();
    flow.wait();
    flow.quit();
    assert!(matches!(flow.state(), FlowState::Asking(PromptKind::Upload)));
    flow.answer(Answer::Yes);
    assert!(flow.wait().contains(&FlowEvent::Done));

    // Machine B links the account with a code made on A.
    let code = a.accounts.link_code(&acc.id, &server).unwrap().code;
    let mut picker = AccountPicker::new(&b, "demo", PickerOptions::default(), &[]);
    while picker.current() != &PickerItem::EnterLinkCode {
        picker.next(&b, &[]);
    }
    picker.activate();
    for c in code.chars() {
        picker.entry_input(&mut b, EntryInput::Char(c));
    }
    let linked = picker.entry_input(&mut b, EntryInput::Done).expect("linked").account.unwrap();
    assert_eq!(linked.name, name);

    // B had older progress of its own: the flow asks, "Use it" replaces it.
    let sb = b.sync(&linked.id, "demo").unwrap();
    sb.store.set("progress", json!({"level": 1})).unwrap();
    let mut flow = SyncFlow::new(Box::new(sb), &name);
    flow.start_loading();
    let ev = flow.wait();
    assert!(matches!(&ev[..], [FlowEvent::Prompt(p)] if matches!(p.kind, PromptKind::Download { .. })), "{ev:?}");
    flow.answer(Answer::Yes);
    assert_eq!(flow.wait(), vec![FlowEvent::Ready { offline: false, replaced: true }]);
    assert_eq!(b.sync(&linked.id, "demo").unwrap().store.get("progress").unwrap(), Some(json!({"level": 7})));
}
