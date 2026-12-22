//! C ABI over `warpzone_kit::warp_ui::who_plays`: "Who plays?" as one big
//! controller for everybody (2026-11-18, docs/warp-menu.md §4). JSON in,
//! JSON out — the Rust types, serialised. Declared in the "Who plays?"
//! section of `include/warpzone.h` (0.3.46, asked by a game that loads
//! libwarpzone at run time and had to copy who_plays.rs).

use super::{copy_out, s, set_error};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::ffi::{c_char, c_int};
use warpzone_kit::warp_ui::who_plays::{self as wp, ACCOUNT_BUTTONS, Pick, WhoPlays, WpAccount, WpButton, WpEvent, WpInput, keyboard_rows};

pub struct WzWhoPlays {
    w: WhoPlays,
    events: VecDeque<String>,
}

macro_rules! wp {
    ($p:expr, $err:expr) => {
        match unsafe { $p.as_mut() } {
            Some(u) => u,
            None => {
                set_error("no Who plays?");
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

fn push(w: &mut WzWhoPlays, ev: Vec<WpEvent>) {
    for e in ev {
        w.events.push_back(serde_json::to_string(&e).unwrap_or_default());
    }
}

fn button(name: Option<&str>) -> Option<WpButton> {
    serde_json::from_value::<WpButton>(json!(name.unwrap_or(""))).ok()
}

fn button_name(b: WpButton) -> String {
    serde_json::to_value(b).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// Every button of the drawing: the account buttons in give-out order, then View and Start.
fn all_buttons() -> impl Iterator<Item = WpButton> {
    ACCOUNT_BUTTONS.into_iter().chain([WpButton::View, WpButton::Start])
}

/// Open. `inputs_json`: `[{"key","tag","pad","current":{"account":"id"}|{"guest":null}|null}]`
/// (keyboard/touch first); `ask_json`: `NULL`/`null` = all, else `["key", ...]`;
/// `accounts_json`: `[{"id","name"}]` in the order that gives out the buttons.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_new(inputs_json: *const c_char, ask_json: *const c_char, accounts_json: *const c_char) -> *mut WzWhoPlays {
    let Ok(inputs) = parse::<Vec<WpInput>>("inputs", unsafe { s(inputs_json) }) else { return std::ptr::null_mut() };
    let ask = match unsafe { s(ask_json) } {
        None => None,
        t => match parse::<Option<Vec<String>>>("ask", t) {
            Ok(a) => a,
            Err(()) => return std::ptr::null_mut(),
        },
    };
    let accounts = match unsafe { s(accounts_json) } {
        None => Vec::new(),
        t => match parse::<Vec<WpAccount>>("accounts", t) {
            Ok(a) => a,
            Err(()) => return std::ptr::null_mut(),
        },
    };
    Box::into_raw(Box::new(WzWhoPlays { w: WhoPlays::open(inputs, ask, accounts), events: VecDeque::new() }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_free(w: *mut WzWhoPlays) {
    if !w.is_null() {
        drop(unsafe { Box::from_raw(w) });
    }
}

/// One button of one input: `button` `"a" "b" "x" "y" "d_up" "d_right" "d_down"
/// "d_left" "l_up" "l_right" "l_down" "l_left" "r_up" … "lb" "rb" "lt" "rt" "l3"
/// "r3" "start" "view"`. Events queue for `wz_whoplays_next_event`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_press(w: *mut WzWhoPlays, input: *const c_char, button_name: *const c_char) -> c_int {
    let w = wp!(w, -1);
    let Some(b) = button(unsafe { s(button_name) }) else {
        set_error("unknown button");
        return -1;
    };
    let ev = w.w.press(unsafe { s(input) }.unwrap_or(""), b);
    push(w, ev);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_tick(w: *mut WzWhoPlays, ms: u32) -> c_int {
    let w = wp!(w, -1);
    let ev = w.w.tick(ms);
    push(w, ev);
    0
}

/// Start now with what is chosen (a click on ☰).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_start(w: *mut WzWhoPlays) -> c_int {
    let w = wp!(w, -1);
    let mut out = Vec::new();
    w.w.start(&mut out);
    push(w, out);
    0
}

/// The game chose for an input (after `new_account` / a good `link_code`, or
/// a click on a name): `pick_json` `{"account":"id"}`, `{"guest":null}`, or
/// `NULL`/`null` (not playing).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_choose(w: *mut WzWhoPlays, input: *const c_char, pick_json: *const c_char) -> c_int {
    let w = wp!(w, -1);
    let pick = match unsafe { s(pick_json) } {
        None => None,
        t => match parse::<Option<Pick>>("pick", t) {
            Ok(p) => p,
            Err(()) => return -1,
        },
    };
    let mut out = Vec::new();
    w.w.choose(unsafe { s(input) }.unwrap_or(""), pick, &mut out);
    push(w, out);
    0
}

/// An account came (`{"id","name"}`): it gets the next free button.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_add_account(w: *mut WzWhoPlays, account_json: *const c_char) -> c_int {
    let w = wp!(w, -1);
    let Ok(a) = parse::<WpAccount>("account", unsafe { s(account_json) }) else { return -1 };
    w.w.add_account(a);
    0
}

/// The list's columns as laid out (`wz_whoplays_fit_list`); ▲▼ move by this.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_set_columns(w: *mut WzWhoPlays, columns: u32) -> c_int {
    let w = wp!(w, -1);
    w.w.set_columns(columns as usize);
    0
}

/// Text typed by `input` on a real keyboard (or tapped on the drawn keys).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_type_text(w: *mut WzWhoPlays, input: *const c_char, utf8: *const c_char) -> c_int {
    let w = wp!(w, -1);
    let input = unsafe { s(input) }.unwrap_or("");
    let mut out = Vec::new();
    for ch in unsafe { s(utf8) }.unwrap_or("").chars() {
        w.w.type_char(input, ch, &mut out);
    }
    push(w, out);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_backspace(w: *mut WzWhoPlays, input: *const c_char) -> c_int {
    let w = wp!(w, -1);
    w.w.backspace(unsafe { s(input) }.unwrap_or(""));
    0
}

/// "✓ Fertig" for `input`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_type_done(w: *mut WzWhoPlays, input: *const c_char) -> c_int {
    let w = wp!(w, -1);
    let mut out = Vec::new();
    w.w.type_done(unsafe { s(input) }.unwrap_or(""), &mut out);
    push(w, out);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_is_closed(w: *mut WzWhoPlays) -> c_int {
    let w = wp!(w, 1);
    c_int::from(w.w.is_closed())
}

fn view(w: &WhoPlays) -> Value {
    let inputs: Vec<Value> = w
        .inputs()
        .iter()
        .map(|i| {
            json!({
                "key": i.key, "tag": i.tag, "pad": i.pad,
                "colour": w.colour(&i.key),
                "asked": w.asked().iter().any(|k| k == &i.key),
                "pick": w.pick(&i.key),
                "pressed": w.pressed(&i.key),
                "state": w.state(&i.key),
                "cursor": w.cursor(&i.key),
            })
        })
        .collect();
    let accounts: Vec<Value> = w
        .accounts()
        .iter()
        .map(|a| json!({"id": a.id, "name": a.name, "button": w.button_of(&a.id).map(button_name), "chosen_by": w.chosen_by(&a.id)}))
        .collect();
    let buttons: Vec<Value> = all_buttons()
        .map(|b| {
            let (x, y) = wp::position(b);
            json!({
                "button": button_name(b), "glyph": b.glyph(), "x": x, "y": y,
                "left": b.left_side(), "face_colour": b.face_colour(),
                "account": w.account_on(b).map(|a| a.id.clone()),
            })
        })
        .collect();
    let typing: Vec<Value> = w.typing().into_iter().map(|(k, t)| json!({"input": k, "mode": t.mode, "text": t.text, "row": t.row, "col": t.col})).collect();
    json!({
        "view": w.view(),
        "closed": w.is_closed(),
        "countdown": w.countdown(),
        "inputs": inputs,
        "accounts": accounts,
        "guests": w.guests(),
        "list": w.list(),
        "typing": typing,
        "buttons": buttons,
        "keyboard": keyboard_rows(),
        "drawing": [wp::DRAWING.0, wp::DRAWING.1, wp::DRAWING.2, wp::DRAWING.3],
        "auto_close_ms": wp::AUTO_CLOSE_MS,
        "name_max": wp::NAME_MAX,
        "link_len": wp::LINK_LEN,
    })
}

/// Everything to draw, as JSON (see include/warpzone.h).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_view_json(w: *mut WzWhoPlays, buf: *mut c_char, cap: usize) -> usize {
    let w = wp!(w, 0);
    copy_out(&view(&w.w).to_string(), buf, cap)
}

/// The next event (Rust `WpEvent`) as JSON; 0 when there is none. With a too
/// small `buf` the event stays queued and its length is returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_next_event(w: *mut WzWhoPlays, buf: *mut c_char, cap: usize) -> usize {
    let w = wp!(w, 0);
    let Some(e) = w.events.front() else { return 0 };
    let n = e.len();
    if buf.is_null() || cap <= n {
        return n;
    }
    let e = w.events.pop_front().unwrap_or_default();
    copy_out(&e, buf, cap)
}

/// The list's layout for `n` entries in a `width`×`height` box.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_fit_list(n: u32, width: f32, height: f32, gap: f32, cols: *mut u32, rows: *mut u32, entry_height: *mut f32) {
    let (c, r, h) = wp::fit_list(n as usize, width, height, gap);
    unsafe {
        if let Some(x) = cols.as_mut() {
            *x = c as u32;
        }
        if let Some(x) = rows.as_mut() {
            *x = r as u32;
        }
        if let Some(x) = entry_height.as_mut() {
            *x = h;
        }
    }
}

/// A stick position (-1..1, y down) as its direction button's name into
/// `buf`; 0 = none (inside the dead zone).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_stick_button(left: c_int, x: f32, y: f32, buf: *mut c_char, cap: usize) -> usize {
    match wp::stick_button(left != 0, x, y) {
        Some(b) => copy_out(&button_name(b), buf, cap),
        None => 0,
    }
}

/// The names' y on one side (`ys`: their buttons' y, sorted), `n` values into `out`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_whoplays_spread_labels(ys: *const f32, n: usize, gap: f32, lo: f32, hi: f32, out: *mut f32) {
    if ys.is_null() || out.is_null() || n == 0 {
        return;
    }
    let v = wp::spread_labels(unsafe { std::slice::from_raw_parts(ys, n) }, gap, lo, hi);
    unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), out, n) };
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
    fn c(t: &str) -> CString {
        CString::new(t).unwrap()
    }

    #[test]
    fn a_c_game_runs_who_plays_with_json() {
        let inputs = c(r#"[{"key":"kb","tag":"⌨","pad":false,"current":null},{"key":"p1","tag":"🎮1","pad":true,"current":{"account":"a1"}}]"#);
        let accounts = c(r#"[{"id":"a0","name":"Robin"},{"id":"a1","name":"Kim"}]"#);
        let w = unsafe { wz_whoplays_new(inputs.as_ptr(), std::ptr::null(), accounts.as_ptr()) };
        assert!(!w.is_null());
        let v: Value = serde_json::from_str(&out(|b, n| unsafe { wz_whoplays_view_json(w, b, n) })).unwrap();
        assert_eq!(v["view"], "pad");
        assert_eq!(v["inputs"][1]["state"], json!({"chosen": {"pick": {"account": "a1"}, "pressed": false}}));
        assert_eq!(v["accounts"][1]["button"], "b");
        assert_eq!(v["buttons"].as_array().unwrap().len(), 24);
        assert_eq!(v["buttons"][4]["button"], "d_up");

        assert_eq!(unsafe { wz_whoplays_press(w, c("kb").as_ptr(), c("x").as_ptr()) }, 0);
        assert_eq!(out(|b, n| unsafe { wz_whoplays_next_event(w, b, n) }), r#"{"notice":{"button_free":"x"}}"#);
        assert_eq!(unsafe { wz_whoplays_press(w, c("kb").as_ptr(), c("nope").as_ptr()) }, -1);
        unsafe { wz_whoplays_press(w, c("kb").as_ptr(), c("a").as_ptr()) };
        unsafe { wz_whoplays_press(w, c("p1").as_ptr(), c("b").as_ptr()) };
        unsafe { wz_whoplays_tick(w, wp::AUTO_CLOSE_MS) };
        assert_eq!(out(|b, n| unsafe { wz_whoplays_next_event(w, b, n) }), r#"{"started":{"picks":[["kb",{"account":"a0"}],["p1",{"account":"a1"}]]}}"#);
        assert_eq!(unsafe { wz_whoplays_next_event(w, std::ptr::null_mut(), 0) }, 0);
        assert_eq!(unsafe { wz_whoplays_is_closed(w) }, 1);
        unsafe { wz_whoplays_free(w) };
    }

    #[test]
    fn new_accounts_are_typed_and_chosen_through_the_c_api() {
        let inputs = c(r#"[{"key":"p1","tag":"🎮1","pad":true,"current":null}]"#);
        let w = unsafe { wz_whoplays_new(inputs.as_ptr(), c("null").as_ptr(), std::ptr::null()) };
        let p1 = c("p1");
        unsafe { wz_whoplays_press(w, p1.as_ptr(), c("view").as_ptr()) };
        unsafe { wz_whoplays_press(w, p1.as_ptr(), c("a").as_ptr()) }; // new account (no accounts yet)
        unsafe { wz_whoplays_type_text(w, p1.as_ptr(), c("noa").as_ptr()) };
        unsafe { wz_whoplays_type_done(w, p1.as_ptr()) };
        assert_eq!(out(|b, n| unsafe { wz_whoplays_next_event(w, b, n) }), r#"{"new_account":{"input":"p1","name":"Noa"}}"#);
        assert_eq!(unsafe { wz_whoplays_add_account(w, c(r#"{"id":"n","name":"Noa"}"#).as_ptr()) }, 0);
        assert_eq!(unsafe { wz_whoplays_choose(w, p1.as_ptr(), c(r#"{"account":"n"}"#).as_ptr()) }, 0);
        let v: Value = serde_json::from_str(&out(|b, n| unsafe { wz_whoplays_view_json(w, b, n) })).unwrap();
        assert_eq!(v["accounts"][0]["chosen_by"], json!(["p1"]));
        assert_eq!(v["countdown"], wp::AUTO_CLOSE_MS);
        unsafe { wz_whoplays_start(w) };
        assert_eq!(out(|b, n| unsafe { wz_whoplays_next_event(w, b, n) }), r#"{"started":{"picks":[["p1",{"account":"n"}]]}}"#);
        unsafe { wz_whoplays_free(w) };
    }

    #[test]
    fn helpers() {
        let (mut cols, mut rows, mut h) = (0u32, 0u32, 0f32);
        unsafe { wz_whoplays_fit_list(27, 1200.0, 600.0, 8.0, &mut cols, &mut rows, &mut h) };
        assert!(cols * rows >= 27 && h > 0.0);
        assert_eq!(out(|b, n| unsafe { wz_whoplays_stick_button(1, 0.0, -0.9, b, n) }), "l_up");
        assert_eq!(unsafe { wz_whoplays_stick_button(0, 0.1, 0.1, std::ptr::null_mut(), 0) }, 0);
        let ys = [100.0f32, 110.0, 690.0];
        let mut o = [0f32; 3];
        unsafe { wz_whoplays_spread_labels(ys.as_ptr(), 3, 46.0, 104.0, 676.0, o.as_mut_ptr()) };
        assert_eq!(o, [104.0, 150.0, 676.0]);
    }
}
