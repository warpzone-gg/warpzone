//! C ABI over `warpzone_kit::warp_ui`: the warp menu model (docs/warp-menu.md,
//! docs/kit.md "The warp menu"). JSON in, JSON out — the same types as the
//! Rust API, serialised. Declared in the "warp menu" section of
//! `include/warpzone.h`.

use super::{copy_out, s, set_error};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{c_char, c_int};
use warpzone_kit::seats::{SeatState, Seats};
use warpzone_kit::warp::KvStore;
use warpzone_kit::warp_ui::menu::{Footer, Setup, Source, Tab};
use warpzone_kit::warp_ui::saves::{SaveEntry, SaveIndex};
use warpzone_kit::warp_ui::switch::{Machine, SwitchList, recent_games, record_played, switch_list};
use warpzone_kit::warp_ui::{Intent, WarpUi};

pub struct WzWarpUi {
    ui: WarpUi,
    events: VecDeque<String>,
}

macro_rules! ui {
    ($p:expr, $err:expr) => {
        match unsafe { $p.as_mut() } {
            Some(u) => u,
            None => {
                set_error("no warp menu");
                return $err;
            }
        }
    };
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, text: Option<&str>) -> Result<T, ()> {
    match text.map(serde_json::from_str::<T>) {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => {
            set_error(format!("{what}: {e}"));
            Err(())
        }
        None => {
            set_error(format!("{what} required"));
            Err(())
        }
    }
}

fn collect(u: &mut WzWarpUi) {
    for e in u.ui.drain_events() {
        u.events.push_back(serde_json::to_string(&e).unwrap_or_default());
    }
}

/// `setup_json`: `{"game", "tree": {"nodes": [...], "summary": [...]},
/// "figure_options": [...], "ai_levels": [...], "main_account_holds": [...],
/// "machine": 0}` (Rust `warp_ui::menu::Setup`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_new(setup_json: *const c_char) -> *mut WzWarpUi {
    let Ok(setup) = parse::<Setup>("setup", unsafe { s(setup_json) }) else { return std::ptr::null_mut() };
    Box::into_raw(Box::new(WzWarpUi { ui: WarpUi::new(setup), events: VecDeque::new() }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_free(u: *mut WzWarpUi) {
    if !u.is_null() {
        drop(unsafe { Box::from_raw(u) });
    }
}

/// Feed the menu what it shows. `what`: `"seats"` (the seat state,
/// `wz_seats_state_json`), `"inputs"`, `"accounts"`, `"main"` (a player id
/// or `null`), `"figures"` (`{"<seat>": {"name", "stats": []}}`), `"saves"`
/// (`wz_warp_saves_list_json`), `"switch"` (`{"list": ..., "columns": 4}`),
/// `"options"` (`{"values": {}, "overrides": {}}`), `"figure_values"`
/// (`{"<seat>": {"colour": "red"}}`), `"remote"` (`{"<seat>": "text"}`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_set_json(u: *mut WzWarpUi, what: *const c_char, json: *const c_char) -> c_int {
    let u = ui!(u, -1);
    let text = unsafe { s(json) };
    let r: Result<(), ()> = (|| {
        match unsafe { s(what) }.unwrap_or("") {
            "seats" => u.ui.set_seats(&Seats::from_state(parse::<SeatState>("seats", text)?)),
            "inputs" => u.ui.set_inputs(parse("inputs", text)?),
            "accounts" => u.ui.set_accounts(parse("accounts", text)?),
            "main" => u.ui.set_main(parse("main", text)?),
            "figures" => u.ui.set_figures(parse("figures", text)?),
            "saves" => u.ui.set_saves(parse("saves", text)?),
            "switch" => {
                #[derive(serde::Deserialize)]
                struct S {
                    list: SwitchList,
                    #[serde(default)]
                    columns: usize,
                }
                let v: S = parse("switch", text)?;
                u.ui.set_switch(v.list, v.columns.max(1));
            }
            "options" => u.ui.options = parse("options", text)?,
            "figure_values" => u.ui.figure_values = parse("figure_values", text)?,
            "remote" => u.ui.set_remote_editing(parse("remote", text)?),
            other => {
                set_error(format!("unknown: {other}"));
                return Err(());
            }
        }
        Ok(())
    })();
    if r.is_ok() { 0 } else { -1 }
}

/// Apply an option change (`{"game": {"id", "value"}}` or `{"seat": {"seat",
/// "id", "value"}}`) to the menu's copy, after the game applied it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_apply_option(u: *mut WzWarpUi, change_json: *const c_char) -> c_int {
    let u = ui!(u, -1);
    let Ok(c) = parse("change", unsafe { s(change_json) }) else { return -1 };
    c_int::from(u.ui.options.apply(&c))
}

/// Open the menu. `player`: who opened it (-1: unknown); `tab`: `NULL`, or
/// `"players"` (a controller was plugged in or out), `"mode"`, `"saves"`, `"switch"`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_open(u: *mut WzWarpUi, player: i64, tab: *const c_char) -> c_int {
    let u = ui!(u, -1);
    let tab = match unsafe { s(tab) } {
        None => None,
        Some(t) => match serde_json::from_value::<Tab>(json!(t)) {
            Ok(t) => Some(t),
            Err(e) => {
                set_error(format!("tab: {e}"));
                return -1;
            }
        },
    };
    u.ui.open(u32::try_from(player).ok(), tab);
    collect(u);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_is_open(u: *mut WzWarpUi) -> c_int {
    let u = ui!(u, 0);
    c_int::from(u.ui.is_open())
}

/// A press. `controller`: its input key (any string for the keyboard);
/// `intent`: `up down left right accept back restart main_menu prev_tab
/// next_tab start view` (`wz_warpui_intent_of_glyph` maps button names);
/// `source`: 0 controller, 1 keyboard, 2 mouse/touch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_input(u: *mut WzWarpUi, controller: *const c_char, intent: *const c_char, source: c_int) -> c_int {
    let u = ui!(u, -1);
    let Ok(i) = serde_json::from_value::<Intent>(json!(unsafe { s(intent) }.unwrap_or(""))) else {
        set_error("intent");
        return -1;
    };
    let src = match source {
        1 => Source::Keyboard,
        2 => Source::Pointer,
        _ => Source::Pad,
    };
    u.ui.input(unsafe { s(controller) }.unwrap_or("keyboard"), i, src);
    collect(u);
    0
}

/// The intent of a controller button or key by its glyph name (`"south"`,
/// `"lb"`, `"menu"`, `"key:esc"`, `"key:E"` ...), into `buf`; 0 when it has none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_intent_of_glyph(glyph: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    use warpzone_kit::input::glyphs::Glyph;
    let i = match Glyph::from_name(unsafe { s(glyph) }.unwrap_or("")) {
        Some(Glyph::Button(b)) => Intent::from_pad(b),
        Some(Glyph::Key(k)) => Intent::from_key(&k),
        Some(Glyph::DPad(d)) => {
            use warpzone_kit::input::glyphs::DPadDir;
            match d {
                DPadDir::Up => Some(Intent::Up),
                DPadDir::Down => Some(Intent::Down),
                DPadDir::Left => Some(Intent::Left),
                DPadDir::Right => Some(Intent::Right),
                _ => None,
            }
        }
        _ => None,
    };
    match i {
        Some(i) => copy_out(serde_json::to_value(i).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default().as_str(), buf, cap),
        None => 0,
    }
}

/// Mouse and touch: `{"tab": "mode"}`, `{"footer": "quit"}`, `{"row": 2,
/// "cell": 0}`, `{"step": {"row": 2, "forward": true}}`, `{"choice": 3}`
/// (dialog choice or list item), `{"choice": null}` (their cancel button).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_click(u: *mut WzWarpUi, target_json: *const c_char) -> c_int {
    let u = ui!(u, -1);
    let Ok(v) = parse::<Value>("target", unsafe { s(target_json) }) else { return -1 };
    if let Some(t) = v.get("tab") {
        match serde_json::from_value::<Tab>(t.clone()) {
            Ok(t) => u.ui.click_tab(t),
            Err(e) => {
                set_error(format!("tab: {e}"));
                return -1;
            }
        }
    } else if let Some(f) = v.get("footer") {
        match serde_json::from_value::<Footer>(f.clone()) {
            Ok(f) => u.ui.click_footer(f),
            Err(e) => {
                set_error(format!("footer: {e}"));
                return -1;
            }
        }
    } else if let Some(st) = v.get("step") {
        u.ui.click_step(st["row"].as_u64().unwrap_or(0) as usize, st["forward"].as_bool().unwrap_or(true));
    } else if v.get("choice").is_some() {
        u.ui.click_choice(v["choice"].as_u64().map(|i| i as usize));
    } else if let Some(r) = v.get("row") {
        u.ui.click(r.as_u64().unwrap_or(0) as usize, v["cell"].as_u64().unwrap_or(0) as usize);
    } else {
        set_error("unknown target");
        return -1;
    }
    collect(u);
    0
}

/// Text typed on a real keyboard (or the system keyboard after a tap).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_type_text(u: *mut WzWarpUi, utf8: *const c_char) -> c_int {
    let u = ui!(u, -1);
    u.ui.type_text(unsafe { s(utf8) }.unwrap_or(""));
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_backspace(u: *mut WzWarpUi) -> c_int {
    let u = ui!(u, -1);
    u.ui.backspace();
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_tick(u: *mut WzWarpUi, ms: u32) -> c_int {
    let u = ui!(u, -1);
    u.ui.tick(ms);
    collect(u);
    0
}

/// Show a short message (what a map change took along, ...).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_toast(u: *mut WzWarpUi, text: *const c_char) -> c_int {
    let u = ui!(u, -1);
    u.ui.toast(unsafe { s(text) }.unwrap_or(""));
    0
}

/// A raw press of the controller being remapped (`"button:1"`, `"axis:0+"`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_remap_press(u: *mut WzWarpUi, physical: *const c_char) -> c_int {
    let u = ui!(u, -1);
    u.ui.remap_press(unsafe { s(physical) }.unwrap_or(""));
    collect(u);
    0
}

/// The remapping dialog's buttons: `"cancel"`, `"skip"`, `"again"`, `"reset"`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_remap_button(u: *mut WzWarpUi, which: *const c_char) -> c_int {
    let u = ui!(u, -1);
    u.ui.remap_button(unsafe { s(which) }.unwrap_or("cancel"));
    collect(u);
    0
}

/// Answer an `{"action": {"ask_main": {"player": n}}}` event: `rows_json`
/// `[["Campaign", "Chapter 1", "Chapter 10"], ...]`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_show_main_switch(u: *mut WzWarpUi, player: u32, rows_json: *const c_char, has_progress: c_int) -> c_int {
    let u = ui!(u, -1);
    let rows: Vec<[String; 3]> = unsafe { s(rows_json) }.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    u.ui.show_main_switch(player, rows, has_progress != 0);
    0
}

/// After "＋ Weiterer Platz" from the cards: that controller's cursor onto the new seat.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_cards_focus(u: *mut WzWarpUi, controller: *const c_char, seat: u32) -> c_int {
    let u = ui!(u, -1);
    u.ui.cards_focus(unsafe { s(controller) }.unwrap_or(""), seat);
    0
}

/// Everything to draw (Rust `warp_ui::View`) as JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_view_json(u: *mut WzWarpUi, buf: *mut c_char, cap: usize) -> usize {
    let u = ui!(u, 0);
    copy_out(&serde_json::to_string(&u.ui.view()).unwrap_or_default(), buf, cap)
}

/// The next event (Rust `warp_ui::UiEvent`) as JSON; 0 when there is none.
/// With a too small `buf` the event stays queued and its length is returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_next_event(u: *mut WzWarpUi, buf: *mut c_char, cap: usize) -> usize {
    let u = ui!(u, 0);
    let Some(e) = u.events.front() else { return 0 };
    let n = e.len();
    if buf.is_null() || cap <= n {
        return n;
    }
    let e = u.events.pop_front().unwrap_or_default();
    copy_out(&e, buf, cap)
}

/// Columns and rows of the figure-card grid (`aspect`: card width/height, 0.5 typical).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_fit_grid(n: u32, width: f32, height: f32, aspect: f32, cols: *mut u32, rows: *mut u32) {
    let (c, r) = warpzone_kit::warp_ui::cards::fit_grid(n as usize, width, height, aspect);
    unsafe {
        if let Some(x) = cols.as_mut() {
            *x = c as u32;
        }
        if let Some(x) = rows.as_mut() {
            *x = r as u32;
        }
    }
}

/// The switch list for this round. `machines_json`: `[{"players": ["Robin",
/// "Kim"]}, {"players": ["Noa"], "games": ["brawl"]}, ...]`, this machine
/// first (its games come from the local scan); `recent_json`: the games
/// last played by exactly these players (`wz_warpui_recent_json`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_switch_list_json(
    machines_json: *const c_char,
    current: *const c_char,
    recent_json: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    let machines: Vec<Machine> = unsafe { s(machines_json) }.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let recent: Vec<String> = unsafe { s(recent_json) }.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let here = warpzone_kit::warp::local_availability(&warpzone_kit::warp::catalog::load());
    let l = switch_list(&here, &machines, unsafe { s(current) }.unwrap_or(""), &recent);
    copy_out(&serde_json::to_string(&l).unwrap_or_default(), buf, cap)
}

fn stores(values_json: Option<&str>) -> Vec<BTreeMap<String, Value>> {
    let vals: Vec<Value> = values_json.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    vals.into_iter().map(|v| BTreeMap::from([("_wz.warp-recent".to_string(), v)])).collect()
}

/// The games last played by exactly these players. `values_json`: every
/// player's synced `_wz.warp-recent` value (`[v1, v2, ...]`, `null` for none).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_recent_json(accounts_csv: *const c_char, values_json: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let ids: Vec<&str> = unsafe { s(accounts_csv) }.unwrap_or("").split(',').map(str::trim).collect();
    let st = stores(unsafe { s(values_json) });
    let ro: Vec<&dyn KvStore> = st.iter().map(|s| s as &dyn KvStore).collect();
    copy_out(&json!(recent_games(&ro, &ids)).to_string(), buf, cap)
}

/// Record that these players play `game` now: returns the new
/// `_wz.warp-recent` value to store (synced) in every player's account.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warpui_record_played_json(
    accounts_csv: *const c_char,
    values_json: *const c_char,
    game: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    let ids: Vec<&str> = unsafe { s(accounts_csv) }.unwrap_or("").split(',').map(str::trim).collect();
    let mut st = stores(unsafe { s(values_json) });
    if st.is_empty() {
        st.push(BTreeMap::new());
    }
    {
        let mut rw: Vec<&mut dyn KvStore> = st.iter_mut().map(|s| s as &mut dyn KvStore).collect();
        if let Err(e) = record_played(&mut rw, &ids, unsafe { s(game) }.unwrap_or("")) {
            set_error(e.to_string());
            return 0;
        }
    }
    copy_out(&st[0].get("_wz.warp-recent").cloned().unwrap_or(Value::Null).to_string(), buf, cap)
}

// ------------------------------------------------------------------ saves

pub struct WzWarpSaves {
    index: SaveIndex,
}

/// Open the save list of a game in `dir` (the main account's save directory, a subfolder).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_open(dir: *const c_char) -> *mut WzWarpSaves {
    let Some(d) = (unsafe { s(dir) }) else {
        set_error("dir required");
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(WzWarpSaves { index: SaveIndex::open(std::path::Path::new(d)) }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_free(p: *mut WzWarpSaves) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

/// Every save, the newest first (for `wz_warpui_set_json(ui, "saves", ...)`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_list_json(p: *mut WzWarpSaves, buf: *mut c_char, cap: usize) -> usize {
    let Some(x) = (unsafe { p.as_ref() }) else { return 0 };
    copy_out(&serde_json::to_string(x.index.list()).unwrap_or_default(), buf, cap)
}

/// Store a save: `entry_json` as `SaveEntry` (`id` is ignored), the game's
/// bytes. Writes the new id into `id_buf`. Automatic saves beyond 5 go.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_add(
    p: *mut WzWarpSaves,
    entry_json: *const c_char,
    data: *const u8,
    len: usize,
    id_buf: *mut c_char,
    cap: usize,
) -> c_int {
    let Some(x) = (unsafe { p.as_mut() }) else { return -1 };
    let mut v: Value = match parse("entry", unsafe { s(entry_json) }) {
        Ok(v) => v,
        Err(()) => return -1,
    };
    if v.get("id").is_none() {
        v["id"] = json!("");
    }
    let entry: SaveEntry = match serde_json::from_value(v) {
        Ok(e) => e,
        Err(e) => {
            set_error(format!("entry: {e}"));
            return -1;
        }
    };
    let bytes = if data.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(data, len) } };
    match x.index.add(entry, bytes) {
        Ok(id) => {
            copy_out(&id, id_buf, cap);
            0
        }
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// The bytes of a save: returns their length; copies them when `cap` is enough.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_read(p: *mut WzWarpSaves, id: *const c_char, buf: *mut u8, cap: usize) -> i64 {
    let Some(x) = (unsafe { p.as_ref() }) else { return -1 };
    match x.index.read(unsafe { s(id) }.unwrap_or("")) {
        Ok(b) => {
            if !buf.is_null() && cap >= b.len() {
                unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), buf, b.len()) };
            }
            b.len() as i64
        }
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_rename(p: *mut WzWarpSaves, id: *const c_char, name: *const c_char) -> c_int {
    let Some(x) = (unsafe { p.as_mut() }) else { return -1 };
    match x.index.rename(unsafe { s(id) }.unwrap_or(""), unsafe { s(name) }.unwrap_or("")) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_saves_delete(p: *mut WzWarpSaves, id: *const c_char) -> c_int {
    let Some(x) = (unsafe { p.as_mut() }) else { return -1 };
    match x.index.delete(unsafe { s(id) }.unwrap_or("")) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

// ------------------------------------------------------------------ controllers

/// Who plays with a controller on this device (`<home>/controllers.json`):
/// `{"account": "<id>"}`, `"guest"`, `"nobody"`, or `null` (never assigned).
/// `key`: `wz_controller_key`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_controller_holder_json(key: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    use warpzone_core::controllers::{ControllerKey, Controllers};
    let c = Controllers::open();
    let h = c.holder(&ControllerKey(unsafe { s(key) }.unwrap_or("").to_string()));
    copy_out(&serde_json::to_string(&h).unwrap_or_default(), buf, cap)
}

/// Assign a controller on this device (`holder_json` as above, not `null`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_controller_assign(key: *const c_char, holder_json: *const c_char, label: *const c_char) -> c_int {
    use warpzone_core::controllers::{ControllerKey, Controllers, Holder};
    let Ok(h) = parse::<Holder>("holder", unsafe { s(holder_json) }) else { return -1 };
    let mut c = Controllers::open();
    c.assign(&ControllerKey(unsafe { s(key) }.unwrap_or("").to_string()), h, unsafe { s(label) }.unwrap_or(""));
    match c.save() {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// The stable key of a controller: SDL GUID plus serial / Bluetooth address
/// / Android descriptor (`NULL` when unknown).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_controller_key(guid: *const c_char, serial: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let k = warpzone_core::controllers::ControllerKey::pad(unsafe { s(guid) }.unwrap_or(""), unsafe { s(serial) });
    copy_out(&k.0, buf, cap)
}

/// A controller's stored remapping (`{"south": "button:1", ...}`; `{}` = default).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_controller_remap_json(key: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    use warpzone_core::controllers::{ControllerKey, Controllers};
    let m = Controllers::open().remap(&ControllerKey(unsafe { s(key) }.unwrap_or("").to_string()));
    copy_out(&serde_json::to_string(&m).unwrap_or_default(), buf, cap)
}

/// Store a confirmed remapping (a `remapped` event's `remap`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_controller_set_remap(key: *const c_char, remap_json: *const c_char) -> c_int {
    use warpzone_core::controllers::{ControllerKey, Controllers};
    let Ok(m) = parse::<BTreeMap<String, String>>("remap", unsafe { s(remap_json) }) else { return -1 };
    let mut c = Controllers::open();
    c.set_remap(&ControllerKey(unsafe { s(key) }.unwrap_or("").to_string()), m);
    match c.save() {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    fn out(f: impl Fn(*mut c_char, usize) -> usize) -> String {
        let n = f(std::ptr::null_mut(), 0);
        let mut b = vec![0u8; n + 1];
        f(b.as_mut_ptr() as *mut c_char, b.len());
        String::from_utf8(b[..n].to_vec()).unwrap()
    }

    #[test]
    fn a_c_game_drives_the_menu_with_json() {
        let setup = CString::new(
            r#"{"game":"g","tree":{"nodes":[{"option":{"id":"wins","label":"Wins","values":[{"id":"3","label":"3"},{"id":"5","label":"5"}],"default":"3"}}],"summary":["wins"]},"figure_options":[],"ai_levels":["Easy"]}"#,
        )
        .unwrap();
        let u = unsafe { wz_warpui_new(setup.as_ptr()) };
        assert!(!u.is_null());
        let mut seats = Seats::new(Default::default());
        seats.apply(warpzone_kit::seats::SeatCommand::AddSharedAi).unwrap();
        let st = CString::new(serde_json::to_string(&seats.snapshot()).unwrap()).unwrap();
        let what = CString::new("seats").unwrap();
        assert_eq!(unsafe { wz_warpui_set_json(u, what.as_ptr(), st.as_ptr()) }, 0);
        assert_eq!(unsafe { wz_warpui_open(u, -1, CString::new("mode").unwrap().as_ptr()) }, 0);
        let pad = CString::new("pad1").unwrap();
        let right = CString::new("right").unwrap();
        assert_eq!(unsafe { wz_warpui_input(u, pad.as_ptr(), right.as_ptr(), 0) }, 0);
        let e = out(|b, c| unsafe { wz_warpui_next_event(u, b, c) });
        assert_eq!(e, r#"{"option":{"game":{"id":"wins","value":"5"}}}"#);
        assert_eq!(unsafe { wz_warpui_next_event(u, std::ptr::null_mut(), 0) }, 0);
        // One call into a big buffer: other tests switch the language meanwhile.
        let mut big = vec![0u8; 1 << 20];
        let n = unsafe { wz_warpui_view_json(u, big.as_mut_ptr() as *mut c_char, big.len()) };
        let view: Value = serde_json::from_slice(&big[..n]).unwrap();
        assert_eq!(view["tab"], "mode");
        assert_eq!(view["rows"][0]["cells"][0]["kind"], "value");
        let g = CString::new("lb").unwrap();
        assert_eq!(out(|b, c| unsafe { wz_warpui_intent_of_glyph(g.as_ptr(), b, c) }), "prev_tab");
        unsafe { wz_warpui_free(u) };
    }

    #[test]
    fn recent_games_round_trip_through_json() {
        let ids = CString::new("a,b").unwrap();
        let none = CString::new("[]").unwrap();
        let game = CString::new("brawl").unwrap();
        let v = out(|b, c| unsafe { wz_warpui_record_played_json(ids.as_ptr(), none.as_ptr(), game.as_ptr(), b, c) });
        let vals = CString::new(format!("[{v}]")).unwrap();
        assert_eq!(out(|b, c| unsafe { wz_warpui_recent_json(ids.as_ptr(), vals.as_ptr(), b, c) }), r#"["brawl"]"#);
    }
}
