//! The local party: who plays with which controller.
//!
//! *Who plays?* is **one big controller for everybody** (2026-11-18,
//! docs/warp-menu.md §4 "Who plays? as one big controller", the same as in
//! the games: the kit's [`warpzone_kit::warp_ui::who_plays`] model drives it,
//! the launcher only draws it and does what it asks). Every connected
//! controller answers on itself with one press: every button but Start and
//! View is an account (A B X Y, D-pad ▲▶▼◀, both sticks in four directions,
//! LB RB LT RT L3 R3 — 22 buttons, in the order the accounts came, kept in
//! `<home>/launcher-party.json`), Start goes at once with what is chosen,
//! View switches everybody to a full-screen list that never scrolls (a
//! cursor per controller; only there: new account, guest, link code, not
//! playing, remap), typing is one shared on-screen keyboard with a cursor
//! per controller, and it closes by itself 3 s after every asked controller
//! has chosen and nobody types. Mouse, touch and keyboard act for the
//! controller outlined in the strip on top (the one that pressed last; Tab
//! or a click on its chip picks another).
//!
//! When: at the launcher's start with two or more controllers (all asked,
//! the remembered holders pre-selected); a controller plugged in later is
//! asked alone (all of them when it makes two); View, or the player count
//! at the top, asks every connected controller.
//!
//! The party goes to every game the launcher starts: the accounts (main
//! player first, the others by name) as `--warpzone-players`, every seat with its controller as
//! `WARPZONE_PARTY`, and every answered controller — also those that do not
//! play — as `WARPZONE_INPUTS` (and in a ⚡ Warp hand-off), so a game need
//! not ask again while the same controllers stay connected.

use crate::app::{App, MUTED, display};
use crate::pad::{Dir, PadEvent, Raw};
use crate::tr::{t, tr};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;
use warpzone_core::controllers::{ControllerKey, Controllers, Holder};
use warpzone_kit::warp::{HandoffInput, InputPlays};
use warpzone_kit::warp_ui::who_plays::{self as wp, InputState, ListItem, Notice, Pick, TypeMode, WhoPlays, WpAccount, WpButton, WpEvent, WpInput, WpKey, WpView};

/// Every symbol Who plays? paints as text (the fonts must have them: a test
/// checks). Arrows, ☰, ⧉ and ✓ are drawn, the fonts have none of them.
#[cfg_attr(not(test), allow(dead_code))]
pub const DRAWN_SYMBOLS: &str = "…·›−+＋–";

/// The environment variable a started game finds the party in.
pub const ENV: &str = "WARPZONE_PARTY";

/// Each controller's colour (its panel, outline and cursor), by connection order.
pub const PAD_COLOURS: [Color32; 8] = [
    Color32::from_rgb(0x38, 0xd6, 0xc4),
    Color32::from_rgb(0xff, 0x9f, 0x43),
    Color32::from_rgb(0xb1, 0x97, 0xfc),
    Color32::from_rgb(0xff, 0x6b, 0x9a),
    Color32::from_rgb(0x74, 0xc0, 0xfc),
    Color32::from_rgb(0xc0, 0xeb, 0x75),
    Color32::from_rgb(0xff, 0xd4, 0x3b),
    Color32::from_rgb(0xe5, 0x99, 0xf7),
];

/// One player of the party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    /// The controller (`pad:<guid>#<n>`, `keyboard`).
    pub device: String,
    /// "1 · Xbox Controller".
    pub label: String,
    /// The local account; `None`: a guest.
    pub account: Option<String>,
}

/// The party: seats in the order their players joined, and the controllers
/// that answered "not playing".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Party {
    pub seats: Vec<Seat>,
    /// Controllers that do not play (`(device, label)`).
    pub idle: Vec<(String, String)>,
}

/// A seat as the games get it (the hand-off's `HandoffPlayer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyPlayer {
    pub account: String,
    pub device: String,
    pub seat: u32,
}

impl Party {
    pub fn is_empty(&self) -> bool {
        self.seats.is_empty()
    }

    pub fn seat_of(&self, device: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.device == device)
    }

    /// `device` plays as `account` (pressing it again just confirms). An
    /// account sits once: the controller that had it waits again, and is
    /// returned.
    pub fn take(&mut self, device: &str, label: &str, account: &str) -> Option<String> {
        let mut moved = None;
        if let Some(j) = self.seats.iter().position(|s| s.account.as_deref() == Some(account) && s.device != device) {
            moved = Some(self.seats.remove(j).device);
        }
        self.set(device, label, Some(account.to_string()));
        moved
    }

    /// `device` plays as a guest.
    pub fn guest(&mut self, device: &str, label: &str) {
        self.set(device, label, None);
    }

    /// `device` does not play.
    pub fn free(&mut self, device: &str, label: &str) {
        self.seats.retain(|s| s.device != device);
        if !self.idle.iter().any(|(d, _)| d == device) {
            self.idle.push((device.to_string(), label.to_string()));
        }
    }

    fn set(&mut self, device: &str, label: &str, account: Option<String>) {
        self.idle.retain(|(d, _)| d != device);
        match self.seat_of(device) {
            Some(i) => self.seats[i].account = account,
            None => self.seats.push(Seat { device: device.to_string(), label: label.to_string(), account }),
        }
    }

    /// Has `device` answered (an account, a guest, not playing)?
    pub fn answered(&self, device: &str) -> bool {
        self.seat_of(device).is_some() || self.idle.iter().any(|(d, _)| d == device)
    }

    /// Accounts no longer on this computer leave.
    pub fn retain_accounts(&mut self, ids: &[String]) {
        self.seats.retain(|s| s.account.as_ref().is_none_or(|a| ids.contains(a)));
    }

    /// The party in the order games get it (2026-11-22, the request: "wenn
    /// der Hauptaccount immer der erste ist, der übergeben wird und die
    /// anderen immer in alphabetischer Reihenfolge"): the main player's seat
    /// first, the other accounts by name (then id), guests last in seat
    /// order. The same players always arrive the same way, whoever pressed
    /// first. A main player who is not seated changes nothing but the order.
    pub fn for_games(&self, main: &str, name: impl Fn(&str) -> String) -> Party {
        let mut seats = self.seats.clone();
        seats.sort_by_cached_key(|s| match s.account.as_deref() {
            Some(a) if a == main => (0, String::new(), String::new()),
            Some(a) => (1, name(a).to_lowercase(), a.to_string()),
            None => (2, String::new(), String::new()),
        });
        Party { seats, idle: self.idle.clone() }
    }

    /// The accounts in seat order (guests left out), for `--warpzone-players`.
    pub fn players_arg(&self) -> String {
        self.seats.iter().filter_map(|s| s.account.clone()).collect::<Vec<_>>().join(",")
    }

    /// Every seat with its controller (guests as `""`).
    pub fn players(&self) -> Vec<PartyPlayer> {
        self.seats.iter().enumerate().map(|(i, s)| PartyPlayer { account: s.account.clone().unwrap_or_default(), device: s.device.clone(), seat: i as u32 }).collect()
    }

    pub fn env_json(&self) -> String {
        serde_json::to_string(&self.players()).unwrap_or_default()
    }

    /// Every answered input, for the game the launcher starts (the
    /// hand-over, 2026-11-17): it asks only inputs that are not in it.
    pub fn inputs(&self) -> Vec<HandoffInput> {
        let seated = self.seats.iter().map(|s| HandoffInput {
            device: s.device.clone(),
            key: controller_key(&s.device).0,
            label: plain_label(&s.label).to_string(),
            plays: match &s.account {
                Some(a) => InputPlays::Account { account: a.clone() },
                None => InputPlays::Guest,
            },
        });
        let idle = self.idle.iter().map(|(d, l)| HandoffInput { device: d.clone(), key: controller_key(d).0, label: plain_label(l).to_string(), plays: InputPlays::Nobody });
        seated.chain(idle).collect()
    }

    /// The remembered holder of `device` in `<home>/controllers.json`, when
    /// it is a local account in `accounts` (no longer pre-selected in *Who
    /// plays?*, 2026-11-22; the tests read the memory with it).
    #[cfg(test)]
    pub fn remembered_account(c: &Controllers, device: &str, accounts: &[String]) -> Option<String> {
        match c.holder(&controller_key(device)) {
            Some(Holder::Account(a)) if accounts.contains(a) => Some(a.clone()),
            _ => None,
        }
    }

    /// Write the party into the device's memory: every seat's input is its
    /// account's (or a guest's); inputs that do not play, or were in
    /// `before` and are no longer seated, ask "Wer spielt?" again in a game.
    /// True when something changed.
    pub fn remember(&self, before: &Party, c: &mut Controllers) -> bool {
        let mut changed = false;
        for s in &self.seats {
            let key = controller_key(&s.device);
            let holder = s.account.clone().map_or(Holder::Guest, Holder::Account);
            if c.holder(&key) != Some(&holder) {
                c.assign(&key, holder, plain_label(&s.label));
                changed = true;
            }
        }
        let gone = before.seats.iter().map(|s| &s.device).chain(self.idle.iter().map(|(d, _)| d));
        for d in gone {
            let key = controller_key(d);
            if self.seat_of(d).is_none() && c.holder(&key).is_some() {
                c.unassign(&key);
                changed = true;
            }
        }
        changed
    }
}

/// The key of a launcher input in `<home>/controllers.json`. gilrs gives no
/// serial number, so the first controller of a model is the model's key
/// (`pad:<guid>`, which the games match with their serial-bearing keys); a
/// second identical one is told apart only by its connection order
/// (`pad:<guid>/#1`) and is not shared with the games.
pub fn controller_key(device: &str) -> ControllerKey {
    if device == "keyboard" {
        return ControllerKey::keyboard();
    }
    match device.strip_prefix("pad:").and_then(|d| d.split_once('#')) {
        Some((guid, "0")) => ControllerKey::pad(guid, None),
        Some((guid, n)) => ControllerKey(format!("{}/#{n}", ControllerKey::pad(guid, None))),
        None => ControllerKey(device.to_string()),
    }
}

/// "1 · Xbox Controller" → "Xbox Controller".
fn plain_label(label: &str) -> &str {
    label.split_once(" · ").map_or(label, |(_, l)| l)
}

/// "1 · Xbox Controller" → 1 (the controller's number, for its colour).
fn pad_number(label: &str) -> usize {
    label.split_once(" · ").and_then(|(n, _)| n.trim().parse().ok()).unwrap_or(0)
}

pub fn pad_colour(label: &str) -> Color32 {
    PAD_COLOURS[pad_number(label).saturating_sub(1) % PAD_COLOURS.len()]
}

/// Which button each account has, kept for good: the accounts go to *Who
/// plays?* in slot order, so an account keeps its place while the others
/// stay; a new one gets the first free slot. Slots 0..22 are the kit's
/// [`wp::ACCOUNT_BUTTONS`], later ones are in the list only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonMap {
    #[serde(default)]
    pub slots: BTreeMap<String, usize>,
    /// The main player (the computer's current account) last chosen for a
    /// combination of two or more accounts, keyed by [`ButtonMap::combo`]
    /// (2026-11-20: "merk dir für diese Kombination Spieler, welcher letztes
    /// Mal der Hauptspieler war und nimm den wieder").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mains: BTreeMap<String, String>,
}

impl ButtonMap {
    pub fn path() -> PathBuf {
        warpzone_core::paths::home().join("launcher-party.json")
    }

    pub fn load(path: &Path) -> ButtonMap {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let r = serde_json::to_vec_pretty(self).map_err(std::io::Error::other).and_then(|b| warpzone_core::paths::write_atomic(path, &b));
        if let Err(e) = r {
            log::warn!("party buttons: {e}");
        }
    }

    /// Bring the map in line with the accounts (in the order given: the
    /// first ones get the first free slots). True when it changed.
    pub fn update(&mut self, accounts: &[String]) -> bool {
        let before = self.slots.clone();
        self.slots.retain(|id, _| accounts.contains(id));
        for id in accounts {
            if !self.slots.contains_key(id) {
                let free = (0..).find(|s| !self.slots.values().any(|v| v == s)).unwrap_or(0);
                self.slots.insert(id.clone(), free);
            }
        }
        self.slots != before
    }

    /// The key of a combination of accounts: sorted, without repeats; `None`
    /// for fewer than two.
    pub fn combo(accounts: &[String]) -> Option<String> {
        let set: BTreeSet<&String> = accounts.iter().collect();
        (set.len() >= 2).then(|| set.into_iter().cloned().collect::<Vec<_>>().join(","))
    }

    /// The main player remembered for these accounts, if one of them.
    pub fn main_of(&self, accounts: &[String]) -> Option<String> {
        Self::combo(accounts).and_then(|k| self.mains.get(&k)).filter(|m| accounts.contains(m)).cloned()
    }

    /// Remember `main` for these accounts. True when it changed.
    pub fn set_main(&mut self, accounts: &[String], main: &str) -> bool {
        match Self::combo(accounts) {
            Some(k) if accounts.iter().any(|a| a == main) && self.mains.get(&k).map(String::as_str) != Some(main) => {
                self.mains.insert(k, main.to_string());
                true
            }
            _ => false,
        }
    }

    /// The accounts in slot order: the order *Who plays?* gives out the buttons in.
    pub fn ordered(&self, accounts: &[String]) -> Vec<String> {
        let mut v: Vec<String> = accounts.to_vec();
        v.sort_by_key(|id| (self.slots.get(id).copied().unwrap_or(usize::MAX), accounts.iter().position(|a| a == id)));
        v
    }
}

/// A controller's press as a button of the drawn controller (the sticks
/// count in four directions, pressed in they are L3 and R3).
pub fn wp_button(raw: Raw) -> WpButton {
    use WpButton as W;
    let dir = |d: Dir, u, r, dn, l| match d {
        Dir::Up => u,
        Dir::Right => r,
        Dir::Down => dn,
        Dir::Left => l,
    };
    match raw {
        Raw::A => W::A,
        Raw::B => W::B,
        Raw::X => W::X,
        Raw::Y => W::Y,
        Raw::Up => W::DUp,
        Raw::Right => W::DRight,
        Raw::Down => W::DDown,
        Raw::Left => W::DLeft,
        Raw::Lb => W::Lb,
        Raw::Rb => W::Rb,
        Raw::Lt => W::Lt,
        Raw::Rt => W::Rt,
        Raw::View => W::View,
        Raw::Start => W::Start,
        Raw::Ls => W::L3,
        Raw::Rs => W::R3,
        Raw::LsTilt(d) => dir(d, W::LUp, W::LRight, W::LDown, W::LLeft),
        Raw::RsTilt(d) => dir(d, W::RUp, W::RRight, W::RDown, W::RLeft),
    }
}

/// A button's name in words, for messages ("D-pad up", "LB").
pub fn button_words(b: WpButton) -> String {
    use WpButton as W;
    let d = |what: &str, dir: &str| format!("{} {}", t(what), t(dir));
    match b {
        W::DUp => d("lc-party-dpad", "lc-party-dir-up"),
        W::DRight => d("lc-party-dpad", "lc-party-dir-right"),
        W::DDown => d("lc-party-dpad", "lc-party-dir-down"),
        W::DLeft => d("lc-party-dpad", "lc-party-dir-left"),
        W::LUp => d("lc-party-lstick", "lc-party-dir-up"),
        W::LRight => d("lc-party-lstick", "lc-party-dir-right"),
        W::LDown => d("lc-party-lstick", "lc-party-dir-down"),
        W::LLeft => d("lc-party-lstick", "lc-party-dir-left"),
        W::RUp => d("lc-party-rstick", "lc-party-dir-up"),
        W::RRight => d("lc-party-rstick", "lc-party-dir-right"),
        W::RDown => d("lc-party-rstick", "lc-party-dir-down"),
        W::RLeft => d("lc-party-rstick", "lc-party-dir-left"),
        W::Start => t("lc-party-go"),
        W::View => t("lc-party-list"),
        other => other.glyph().to_string(),
    }
}

/// The open picker: the kit's model and what the launcher keeps around it.
pub struct Dialog {
    pub wp: WhoPlays,
    /// `device` → "1 · Xbox Controller".
    pub labels: BTreeMap<String, String>,
    /// The input mouse, touch and keyboard act for.
    pub as_input: String,
    /// The party as it was (what the device memory compares with).
    pub before: Party,
    /// Asked at the start: no Cancel.
    pub start: bool,
    /// The last message ("Kim moved to Controller 2 · Controller 1 has nobody").
    pub msg: String,
    /// Inputs whose new or linked account is being made.
    pub busy: BTreeSet<String>,
    /// Where each typing input's keyboard cursor was (a short link code
    /// goes on typing, see [`Dialog::events`]).
    pub keys_at: BTreeMap<String, (usize, usize)>,
    pub last_tick: Instant,
}

impl Dialog {
    fn label(&self, input: &str) -> String {
        self.labels.get(input).cloned().unwrap_or_else(|| input.to_string())
    }

    /// Change the kit's state where it has no call for it (a new or a gone
    /// input, a clicked list entry, a link code longer than the kit's):
    /// through its serialised form, which is its stable API to the C side.
    fn patch(&mut self, f: impl FnOnce(&mut serde_json::Value)) {
        let Ok(mut v) = serde_json::to_value(&self.wp) else { return };
        f(&mut v);
        match serde_json::from_value(v) {
            Ok(w) => self.wp = w,
            Err(e) => log::warn!("who plays: {e}"),
        }
    }

    /// Add inputs (to ask, when `ask`), pre-selected with `current`.
    fn add_inputs(&mut self, add: Vec<WpInput>, ask: bool) {
        self.patch(|v| {
            for i in add {
                let have = v["inputs"].as_array().is_some_and(|a| a.iter().any(|x| x["key"] == i.key.as_str()));
                if !have {
                    v["sel"][&i.key] = serde_json::to_value(&i.current).unwrap_or_default();
                    let n = v["cursor"].as_object().map_or(0, |o| o.len());
                    v["cursor"][&i.key] = n.into();
                    if let Some(a) = v["inputs"].as_array_mut() {
                        a.push(serde_json::to_value(&i).unwrap_or_default());
                    }
                }
                if ask && let Some(a) = v["ask"].as_array_mut() && !a.iter().any(|x| x == i.key.as_str()) {
                    a.push(i.key.clone().into());
                }
            }
            recount(v);
        });
    }

    /// Inputs no longer connected leave.
    fn drop_inputs(&mut self, gone: &[String]) {
        if gone.is_empty() {
            return;
        }
        self.patch(|v| {
            if let Some(a) = v["inputs"].as_array_mut() {
                a.retain(|x| !gone.iter().any(|g| x["key"] == g.as_str()));
            }
            if let Some(a) = v["ask"].as_array_mut() {
                a.retain(|x| !gone.iter().any(|g| x == g.as_str()));
            }
            if let Some(a) = v["pressed"].as_array_mut() {
                a.retain(|x| !gone.iter().any(|g| x == g.as_str()));
            }
            for m in ["sel", "cursor", "typing"] {
                if let Some(o) = v[m].as_object_mut() {
                    for g in gone {
                        o.remove(g);
                    }
                }
            }
            recount(v);
        });
    }

    /// A list entry clicked or tapped: the input's cursor goes there.
    fn set_cursor(&mut self, input: &str, j: usize) {
        self.patch(|v| v["cursor"][input] = j.into());
    }

    /// `input` types `mode` again, with `text` so far (and its cursor where it was).
    fn retype(&mut self, input: &str, mode: TypeMode, text: &str) {
        let (row, col) = self.keys_at.get(input).copied().unwrap_or((0, 0));
        let t = wp::Typing { mode, text: text.to_string(), row, col };
        self.patch(|v| v["typing"][input] = serde_json::to_value(&t).unwrap_or_default());
    }
}

/// The kit's rule for its 3 s, after inputs came or went: counting once
/// every asked input pressed and nobody types.
fn recount(v: &mut serde_json::Value) {
    let pressed = |k: &serde_json::Value| v["pressed"].as_array().is_some_and(|p| p.contains(k));
    let ask = v["ask"].as_array().cloned().unwrap_or_default();
    let done = !ask.is_empty() && ask.iter().all(pressed) && v["typing"].as_object().is_none_or(|t| t.is_empty());
    let counting = !v["countdown"].is_null();
    if !done {
        v["countdown"] = serde_json::Value::Null;
    } else if !counting {
        v["countdown"] = wp::AUTO_CLOSE_MS.into();
    }
}

/// Is `name` one a new account can have? (`None`: yes; else why not.)
pub fn name_problem(name: &str, taken: &[String]) -> Option<String> {
    let n = name.trim();
    if n.chars().count() < 3 {
        return Some(t("lc-name-too-short"));
    }
    if !warpzone_protocol::names::valid_username(n) {
        return Some(t("lc-name-bad-chars"));
    }
    if warpzone_protocol::names::reserved_username(n) {
        return Some(t("lc-name-reserved"));
    }
    if taken.iter().any(|x| x.eq_ignore_ascii_case(n)) {
        return Some(tr!("lc-name-here-already", name = n));
    }
    None
}

/// An account's colour (its initial, its name), by its slot.
fn account_colour(slot: usize) -> Color32 {
    const C: [Color32; 6] = [
        Color32::from_rgb(0x4c, 0x6e, 0xf5),
        Color32::from_rgb(0xe8, 0x59, 0x0c),
        Color32::from_rgb(0x2b, 0x8a, 0x3e),
        Color32::from_rgb(0xae, 0x3e, 0xc9),
        Color32::from_rgb(0x0c, 0x85, 0x99),
        Color32::from_rgb(0xc2, 0x25, 0x5c),
    ];
    C[slot % C.len()]
}

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The controller's body (the prototype's path, in the drawing's coordinates).
fn body_outline() -> Vec<Pos2> {
    let mut pts = vec![pos2(430.0, 168.0)];
    let quad = |pts: &mut Vec<Pos2>, c: (f32, f32), e: (f32, f32)| {
        let s = *pts.last().unwrap();
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            pts.push(pos2(u * u * s.x + 2.0 * u * t * c.0 + t * t * e.0, u * u * s.y + 2.0 * u * t * c.1 + t * t * e.1));
        }
    };
    quad(&mut pts, (600.0, 148.0), (770.0, 168.0));
    quad(&mut pts, (852.0, 178.0), (884.0, 262.0));
    quad(&mut pts, (924.0, 404.0), (902.0, 560.0));
    quad(&mut pts, (890.0, 622.0), (830.0, 616.0));
    quad(&mut pts, (780.0, 610.0), (742.0, 522.0));
    quad(&mut pts, (722.0, 482.0), (682.0, 482.0));
    pts.push(pos2(518.0, 482.0));
    quad(&mut pts, (478.0, 482.0), (458.0, 522.0));
    quad(&mut pts, (420.0, 610.0), (370.0, 616.0));
    quad(&mut pts, (310.0, 622.0), (298.0, 560.0));
    quad(&mut pts, (276.0, 404.0), (316.0, 262.0));
    quad(&mut pts, (348.0, 178.0), (430.0, 168.0));
    pts.pop();
    pts
}

/// Fill a closed (not necessarily convex) outline with horizontal strips.
fn fill_outline(p: &egui::Painter, pts: &[Pos2], fill: Color32) {
    let (top, bottom) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
    let mut mesh = egui::Mesh::default();
    let step = 1.5;
    let mut y = top;
    while y < bottom {
        let yc = y + step / 2.0;
        let mut xs: Vec<f32> = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a.y <= yc) != (b.y <= yc) {
                xs.push(a.x + (yc - a.y) / (b.y - a.y) * (b.x - a.x));
            }
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.chunks(2) {
            if let [l, r] = pair {
                mesh.add_colored_rect(Rect::from_min_max(pos2(*l, y), pos2(*r, y + step + 0.3)), fill);
            }
        }
        y += step;
    }
    p.add(egui::Shape::mesh(mesh));
}

/// A triangle pointing `d` (the fonts have no ▶▼◀).
fn triangle(p: &egui::Painter, c: Pos2, size: f32, d: Dir, col: Color32) {
    let r = size * 0.5;
    let pts = match d {
        Dir::Up => vec![c + vec2(0.0, -r), c + vec2(r * 0.95, r * 0.7), c + vec2(-r * 0.95, r * 0.7)],
        Dir::Down => vec![c + vec2(0.0, r), c + vec2(-r * 0.95, -r * 0.7), c + vec2(r * 0.95, -r * 0.7)],
        Dir::Left => vec![c + vec2(-r, 0.0), c + vec2(r * 0.7, -r * 0.95), c + vec2(r * 0.7, r * 0.95)],
        Dir::Right => vec![c + vec2(r, 0.0), c + vec2(-r * 0.7, r * 0.95), c + vec2(-r * 0.7, -r * 0.95)],
    };
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

fn direction(b: WpButton) -> Option<(Option<&'static str>, Dir)> {
    use WpButton as W;
    Some(match b {
        W::DUp => (None, Dir::Up),
        W::DRight => (None, Dir::Right),
        W::DDown => (None, Dir::Down),
        W::DLeft => (None, Dir::Left),
        W::LUp => (Some("L"), Dir::Up),
        W::LRight => (Some("L"), Dir::Right),
        W::LDown => (Some("L"), Dir::Down),
        W::LLeft => (Some("L"), Dir::Left),
        W::RUp => (Some("R"), Dir::Up),
        W::RRight => (Some("R"), Dir::Right),
        W::RDown => (Some("R"), Dir::Down),
        W::RLeft => (Some("R"), Dir::Left),
        _ => return None,
    })
}

/// A button's symbol: letters as text, arrows, ☰ and ⧉ drawn. `prefix`:
/// the stick's L/R in front of its arrow (beside the names; on the stick
/// itself the arrow alone).
fn paint_glyph(p: &egui::Painter, c: Pos2, size: f32, b: WpButton, col: Color32, prefix: bool) {
    let w = (size * 0.1).max(1.0);
    match (b, direction(b)) {
        (_, Some((pre, d))) => match pre.filter(|_| prefix) {
            Some(l) => {
                p.text(c - vec2(size * 0.28, 0.0), egui::Align2::CENTER_CENTER, l, FontId::proportional(size * 0.62), col);
                triangle(p, c + vec2(size * 0.3, 0.0), size * 0.5, d, col);
            }
            None => triangle(p, c, size * 0.55, d, col),
        },
        (WpButton::View, _) => {
            let r = size * 0.24;
            p.rect_stroke(Rect::from_center_size(c + vec2(-r * 0.4, -r * 0.4), Vec2::splat(r * 1.6)), 1, Stroke::new(w, col), egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_center_size(c + vec2(r * 0.4, r * 0.4), Vec2::splat(r * 1.6)), 1, Stroke::new(w, col), egui::StrokeKind::Middle);
        }
        (WpButton::Start, _) => {
            for dy in [-0.22, 0.0, 0.22] {
                p.line_segment([c + vec2(-size * 0.3, size * dy), c + vec2(size * 0.3, size * dy)], Stroke::new(w * 1.2, col));
            }
        }
        _ => {
            let g = b.glyph();
            let fs = if g.chars().count() > 1 { size * 0.6 } else { size * 0.78 };
            p.text(c, egui::Align2::CENTER_CENTER, g, FontId::proportional(fs), col);
        }
    }
}

/// A ✓, drawn.
fn check_mark(p: &egui::Painter, c: Pos2, size: f32, col: Color32) {
    let w = (size * 0.16).max(1.5);
    p.add(egui::Shape::line(vec![c + vec2(-size * 0.4, 0.0), c + vec2(-size * 0.1, size * 0.3), c + vec2(size * 0.42, -size * 0.32)], Stroke::new(w, col)));
}

/// A button's chip beside a name or a hint (the glyph on its colour).
fn glyph_chip(p: &egui::Painter, c: Pos2, size: f32, b: WpButton) -> Rect {
    let face = b.face_colour().map(rgb);
    let wide = matches!(b, WpButton::Lb | WpButton::Rb | WpButton::Lt | WpButton::Rt | WpButton::L3 | WpButton::R3) || direction(b).is_some_and(|d| d.0.is_some());
    let r = if wide { Rect::from_center_size(c, vec2(size * 1.5, size)) } else { Rect::from_center_size(c, Vec2::splat(size)) };
    let fill = face.unwrap_or(Color32::from_rgb(0x3b, 0x43, 0x80));
    if face.is_some() {
        p.circle_filled(c, size * 0.5, fill);
    } else {
        p.rect_filled(r, (size * 0.25) as u8, fill);
    }
    paint_glyph(p, c, size * 0.9, b, Color32::WHITE, true);
    r
}

/// An input's chip (its number in its colour; dashed = only pre-selected, "before").
fn input_chip(p: &egui::Painter, left: Pos2, h: f32, tag: &str, col: Color32, solid: bool) -> Rect {
    let galley = p.layout_no_wrap(tag.to_string(), FontId::proportional(h * 0.66), if solid { Color32::from_rgb(0x0b, 0x0e, 0x20) } else { col });
    let r = Rect::from_min_size(pos2(left.x, left.y - h / 2.0), vec2(galley.size().x + h * 0.6, h));
    if solid {
        p.rect_filled(r, (h * 0.3) as u8, col);
    } else {
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for w in pts.windows(2) {
            p.add(egui::Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.5, col), 4.0, 3.0));
        }
    }
    p.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, col);
    r
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s.to_string() }
}

/// "1 · Wireless Controller" → "Controller 1".
fn short_label(label: &str) -> String {
    match pad_number(label) {
        0 => plain_label(label).to_string(),
        n => tr!("lc-party-controller", n = n.to_string()),
    }
}

/// What a click or tap did.
enum Click {
    Button(WpButton),
    Item(usize),
    Key(WpKey),
    Input(String),
}

impl App {
    fn account_ids(&self) -> Vec<String> {
        self.players.list.iter().map(|a| a.id.clone()).collect()
    }

    /// Every account has its slot (new ones get the first free one).
    pub fn sync_party_buttons(&mut self) {
        let ids = self.account_ids();
        if !ids.is_empty() && self.party_map.update(&ids) {
            self.party_map.save(&ButtonMap::path());
        }
    }

    pub(crate) fn account_name(&self, id: &str) -> String {
        self.players.list.iter().find(|a| a.id == id).map(|a| a.name()).unwrap_or_else(|| id.to_string())
    }

    /// This computer's accounts as *Who plays?* gives them buttons.
    fn wp_accounts(&self) -> Vec<WpAccount> {
        self.party_map.ordered(&self.account_ids()).into_iter().map(|id| WpAccount { name: self.account_name(&id), id }).collect()
    }

    fn input_colour(&self, d: &Dialog, input: &str) -> Color32 {
        if input == "keyboard" { crate::app::ACCENT2 } else { pad_colour(&d.label(input)) }
    }

    fn input_tag(d: &Dialog, input: &str) -> String {
        match pad_number(&d.label(input)) {
            0 => t("lc-party-kb-tag"),
            n => n.to_string(),
        }
    }

    /// View (Back), the player count, *Who plays?* in the menu: every
    /// connected controller is asked (without one, the keyboard).
    pub fn open_party(&mut self) {
        let mut devices = self.pad.devices.clone();
        if devices.is_empty() {
            devices.push(("keyboard".to_string(), t("lc-party-keyboard")));
        }
        self.ask_party(&devices, false);
    }

    /// Ask `devices` "Who plays?" (added to an open picker). Every connected
    /// controller is in it and may press; only `devices` must answer before
    /// it closes by itself. `start`: the launcher's start, nothing can be
    /// cancelled.
    pub fn ask_party(&mut self, devices: &[(String, String)], start: bool) {
        let ids = self.account_ids();
        // Before the accounts are loaded every seat would look deleted.
        if self.players.loaded {
            self.party.retain_accounts(&ids);
        }
        self.sync_party_buttons();
        let mut all: Vec<(String, String)> = self.pad.devices.clone();
        if all.is_empty() && devices.iter().any(|(d, _)| d == "keyboard") {
            all.push(("keyboard".to_string(), t("lc-party-keyboard")));
        }
        for d in devices {
            if !all.iter().any(|(x, _)| *x == d.0) {
                all.push(d.clone());
            }
        }
        // Only who already sits is shown; nobody is pre-selected from last
        // time (2026-11-22, the request: "Da sollen keine Spieler vorbelegt
        // sein. Jeder muss seinen Knopf drücken.").
        let current = |app: &App, device: &str| -> Option<Pick> {
            match app.party.seat_of(device).map(|i| app.party.seats[i].account.clone()) {
                Some(Some(a)) => Some(Pick::Account(a)),
                Some(None) => Some(Pick::Guest(None)),
                None => None,
            }
        };
        let inputs: Vec<WpInput> = all
            .iter()
            .map(|(dev, label)| WpInput { key: dev.clone(), tag: short_label(label), pad: dev != "keyboard", current: current(self, dev) })
            .collect();
        let asked: Vec<String> = devices.iter().map(|(d, _)| d.clone()).collect();
        match self.party_dialog.as_mut() {
            Some(d) => {
                for (dev, label) in &all {
                    d.labels.insert(dev.clone(), label.clone());
                }
                let (ask, rest): (Vec<WpInput>, Vec<WpInput>) = inputs.into_iter().partition(|i| asked.contains(&i.key));
                d.add_inputs(rest, false);
                d.add_inputs(ask, true);
            }
            None => {
                let accounts = self.wp_accounts();
                let as_input = asked.first().cloned().or_else(|| all.first().map(|a| a.0.clone())).unwrap_or_default();
                let all_asked = asked.len() == all.len();
                self.party_dialog = Some(Dialog {
                    wp: {
                        // Closes as soon as everybody chose (2026-11-20): no 3 s wait; View reopens it.
                        let mut wp = WhoPlays::open(inputs, (!all_asked).then_some(asked), accounts);
                        wp.set_auto_close_ms(0);
                        wp
                    },
                    labels: all.into_iter().collect(),
                    as_input,
                    before: self.party.clone(),
                    start,
                    msg: String::new(),
                    busy: BTreeSet::new(),
                    keys_at: BTreeMap::new(),
                    last_tick: Instant::now(),
                });
            }
        }
        self.pad.party = true;
    }

    /// The screenshot: three controllers — one chose, one already seated, one
    /// typing a new name (`WARPZONE_SHOTS_PARTY=list`: in the list view).
    pub fn shot_party(&mut self) {
        let ids = self.party_map.ordered(&self.account_ids());
        let devs: Vec<(String, String)> = (0..3).map(|i| (format!("pad:demo#{i}"), format!("{} · Wireless Controller", i + 1))).collect();
        if let Some(id) = ids.get(1) {
            self.party.take("pad:demo#1", &devs[1].1, id);
        }
        self.ask_party(&devs, true);
        let list = std::env::var("WARPZONE_SHOTS_PARTY").is_ok_and(|v| v == "list");
        if let Some(d) = self.party_dialog.as_mut() {
            d.wp.press("pad:demo#0", WpButton::A);
            d.wp.press("pad:demo#2", WpButton::View);
            let n = d.wp.accounts().len();
            d.set_cursor("pad:demo#2", n);
            d.wp.press("pad:demo#2", WpButton::A);
            for c in "mi".chars() {
                d.wp.type_char("pad:demo#2", c, &mut Vec::new());
            }
            d.set_cursor("pad:demo#1", n + 1);
            if !list {
                d.wp.press("pad:demo#0", WpButton::View);
            }
            d.as_input = "pad:demo#0".into();
        }
    }

    /// The local accounts seated in the party.
    pub(crate) fn party_accounts(&self) -> Vec<String> {
        self.party.seats.iter().filter_map(|s| s.account.clone()).collect()
    }

    /// The party as the game gets it: the current player (the main player,
    /// the name at the top) first, the others by name ([`Party::for_games`]).
    pub(crate) fn party_for_games(&self) -> Party {
        let names: BTreeMap<String, String> = self.players.list.iter().map(|a| (a.id.clone(), a.name())).collect();
        self.party.for_games(&self.social.account, |id| names.get(id).cloned().unwrap_or_default())
    }

    /// `id` became the main player: remember it for the party's combination.
    pub(crate) fn remember_main(&mut self, id: &str) {
        let accounts = self.party_accounts();
        if self.party_map.set_main(&accounts, id) {
            self.party_map.save(&ButtonMap::path());
        }
    }

    /// The `party-done` shot: the picker closes as Start would close it.
    pub fn shot_party_done(&mut self) {
        if let Some(d) = self.party_dialog.take() {
            self.close_party(d, Some(Vec::new()));
        }
    }

    /// An open picker gets the accounts that came since it opened.
    pub(crate) fn party_dialog_accounts(&mut self) {
        let accounts = self.wp_accounts();
        if let Some(d) = self.party_dialog.as_mut() {
            for a in accounts {
                d.wp.add_account(a);
            }
        }
    }

    /// Controllers plugged in or out (every frame): at the start, two or
    /// more are asked; a new one later is asked alone — all of them when it
    /// makes two.
    pub fn watch_controllers(&mut self) {
        let now: Vec<String> = self.pad.devices.iter().map(|(d, _)| d.clone()).collect();
        let Some(seen) = self.seen_pads.as_mut() else {
            // The controller thread has not said yet (it does within a frame
            // or two), or the accounts are still loading: asked before them,
            // the picker had no accounts and dropped the remembered seats.
            if start_ready(self.pad.devices_known, self.players.loaded) {
                self.seen_pads = Some(now.clone());
                if now.len() >= 2 && !self.hidden && self.shots.is_none() {
                    let devs = self.pad.devices.clone();
                    self.ask_party(&devs, true);
                }
            }
            return;
        };
        if *seen == now {
            return;
        }
        let new: Vec<(String, String)> = self.pad.devices.iter().filter(|(d, _)| !seen.contains(d) && !self.party.answered(d)).cloned().collect();
        let had = seen.len();
        *seen = now;
        if new.is_empty() || self.hidden || self.shots.is_some() {
            return;
        }
        if had < 2 && self.pad.devices.len() >= 2 && self.party.is_empty() {
            let devs = self.pad.devices.clone();
            self.ask_party(&devs, true);
        } else if self.pad.devices.len() >= 2 || self.party_dialog.is_some() {
            self.ask_party(&new, false);
        }
    }

    /// Closed with Start, by itself, or cancelled (`picks` `None`).
    fn close_party(&mut self, d: Dialog, picks: Option<Vec<(String, Option<Pick>)>>) {
        self.pad.party = false;
        // The controller's focus goes back to the page: on the library the
        // first game shown, ready for A (2026-11-20: it stayed nowhere, so A
        // did nothing until the D-pad was pressed).
        self.pad.focus_next = self.pad.active();
        self.focus_tile = None;
        let Some(picks) = picks else { return };
        // The asked inputs in the order they answered; the others keep their seats.
        let mut party = d.before.clone();
        for (dev, pick) in &picks {
            let label = d.label(dev);
            match pick {
                Some(Pick::Account(id)) => {
                    party.take(dev, &label, id);
                }
                Some(Pick::Guest(_)) => party.guest(dev, &label),
                None => party.free(dev, &label),
            }
        }
        // Seat order: the inputs' order (keyboard, then controller 1, 2, …).
        party.seats.sort_by_key(|s| picks.iter().position(|(k, _)| *k == s.device).unwrap_or(usize::MAX));
        self.party = party;
        let mut memory = Controllers::open();
        if self.party.remember(&d.before, &mut memory)
            && let Err(e) = memory.save()
        {
            log::warn!("controllers.json: {e}");
        }
        // The computer's current player (its saves, its settings): the one
        // who was it last time with exactly these players, else seat 1.
        let accounts = self.party_accounts();
        if let Some(id) = self.party_map.main_of(&accounts).or_else(|| self.party.seats.first().and_then(|s| s.account.clone())) {
            self.pick_account(id);
        }
        let who: Vec<String> = picks
            .iter()
            .map(|(dev, p)| {
                let name = match p {
                    Some(Pick::Account(id)) => self.account_name(id),
                    Some(Pick::Guest(_)) => t("lc-party-guest"),
                    None => t("lc-party-free"),
                };
                format!("{}: {name}", short_label(&d.label(dev)))
            })
            .collect();
        self.toast(tr!("lc-party-set", names = who.join(", ")));
        self.party_changed();
    }

    /// Do what the model asks for.
    fn party_events(&mut self, d: &mut Dialog, events: Vec<WpEvent>) -> Option<Vec<(String, Option<Pick>)>> {
        let mut started = None;
        for e in events {
            match e {
                WpEvent::Notice(n) => {
                    d.msg = match n {
                        Notice::Moved { account, to, from } => tr!("lc-party-moved", name = account, controller = to, from = from),
                        Notice::ButtonFree(b) => tr!("lc-party-button-free", button = button_words(b)),
                        Notice::NameTaken(name) => tr!("lc-party-name-taken", name = name),
                        Notice::LinkCodeShort => tr!("lc-party-code-len", count = warpzone_protocol::names::LINK_CODE_LEN),
                        Notice::NoButtons(input) => tr!("lc-party-no-buttons", input = input),
                    }
                }
                WpEvent::Remap { .. } => d.msg = t("lc-party-remap-game"),
                WpEvent::NewAccount { input, name } => {
                    let taken: Vec<String> = self.players.list.iter().map(|a| a.name()).collect();
                    if let Some(why) = name_problem(&name, &taken) {
                        d.msg = why;
                        d.retype(&input, TypeMode::NewAccount, &name);
                        continue;
                    }
                    d.busy.insert(input.clone());
                    let accounts = self.accounts.clone();
                    self.jobs.run(move || {
                        let r = accounts.create(&name).and_then(|a| accounts.list().map(|l| (a, l)));
                        Box::new(move |app: &mut App| app.party_created(&input, r, false))
                    });
                }
                WpEvent::LinkCode { input, code } => {
                    // A guard: the kit sends a code once it has LINK_CODE_LEN characters.
                    if code.len() < warpzone_protocol::names::LINK_CODE_LEN {
                        d.retype(&input, TypeMode::LinkCode, &code);
                        continue;
                    }
                    d.busy.insert(input.clone());
                    let accounts = self.accounts.clone();
                    self.jobs.run(move || {
                        let r = accounts.link(&code).and_then(|a| accounts.list().map(|l| (a, l)));
                        Box::new(move |app: &mut App| app.party_created(&input, r, true))
                    });
                }
                WpEvent::Started { picks } => started = Some(picks),
            }
        }
        // Where each typing cursor is, for a link code that goes on.
        d.keys_at = d.wp.typing().into_iter().map(|(k, t)| (k.to_string(), (t.row, t.col))).collect();
        started
    }

    /// A new or linked account: it sits at the controller that typed it.
    fn party_created(&mut self, input: &str, r: Result<(crate::players::LocalAccount, Vec<crate::players::LocalAccount>), String>, linked: bool) {
        let Ok((acc, list)) = r else {
            let e = r.err().unwrap_or_default();
            match self.party_dialog.as_mut() {
                Some(d) => {
                    d.busy.remove(input);
                    d.msg = e;
                }
                None => self.toast(e),
            }
            return;
        };
        self.set_players(list);
        self.sync_party_buttons();
        let name = acc.name();
        let Some(mut d) = self.party_dialog.take() else {
            // It closed meanwhile: the account sits at that controller anyway.
            let label = self.pad.devices.iter().find(|(x, _)| x == input).map(|(_, l)| l.clone()).unwrap_or_default();
            self.party.take(input, &label, &acc.id);
            self.party_changed();
            return;
        };
        d.busy.remove(input);
        d.wp.add_account(WpAccount { id: acc.id.clone(), name: name.clone() });
        let mut out = Vec::new();
        d.wp.choose(input, Some(Pick::Account(acc.id.clone())), &mut out);
        let started = self.party_events(&mut d, out);
        d.msg = match (linked, d.wp.button_of(&acc.id)) {
            (true, _) => tr!("lc-party-linked", name = name),
            (false, Some(b)) => tr!("lc-party-new-button", button = button_words(b)),
            (false, None) => t("lc-party-new-list-only"),
        };
        match started {
            Some(p) => self.close_party(d, Some(p)),
            None => self.party_dialog = Some(d),
        }
    }

    pub fn party_modal(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.party_dialog.take() else { return };
        // Controllers no longer here leave (a game may have them later).
        if self.shots.is_none() {
            let gone: Vec<String> =
                d.wp.inputs().iter().map(|i| i.key.clone()).filter(|k| k != "keyboard" && !self.pad.devices.iter().any(|(x, _)| x == k)).collect();
            d.drop_inputs(&gone);
        }
        if d.wp.inputs().is_empty() {
            let picks = Some(Vec::new());
            self.close_party(d, picks);
            return;
        }
        if !d.wp.inputs().iter().any(|i| i.key == d.as_input) {
            d.as_input = d.wp.inputs()[0].key.clone();
        }
        let mut events = Vec::new();
        for e in self.pad.take_raw() {
            let PadEvent { device, raw, .. } = e;
            if d.wp.inputs().iter().any(|i| i.key == device) && !d.busy.contains(&device) {
                d.as_input = device.clone();
                events.extend(d.wp.press(&device, wp_button(raw)));
            }
        }
        // The keyboard acts for the outlined input.
        let me = d.as_input.clone();
        let typing = d.wp.view() == WpView::List && d.wp.typing().iter().any(|(k, _)| *k == me);
        let keys: Vec<egui::Event> = ctx.input_mut(|i| std::mem::take(&mut i.events));
        let mut cancel = false;
        for ev in keys {
            match ev {
                egui::Event::Text(s) if typing => {
                    for c in s.chars() {
                        d.wp.type_char(&me, c, &mut events);
                    }
                }
                egui::Event::Key { key, pressed: true, .. } => match key {
                    egui::Key::Tab => {
                        let ins = d.wp.inputs();
                        let i = ins.iter().position(|x| x.key == me).unwrap_or(0);
                        d.as_input = ins[(i + 1) % ins.len()].key.clone();
                    }
                    egui::Key::Backspace if typing => d.wp.backspace(&me),
                    egui::Key::Enter if typing => d.wp.type_done(&me, &mut events),
                    egui::Key::Escape if typing => events.extend(d.wp.press(&me, WpButton::B)),
                    egui::Key::Escape => cancel = !d.start,
                    egui::Key::Enter if d.wp.view() == WpView::List => events.extend(d.wp.press(&me, WpButton::A)),
                    egui::Key::Enter => events.extend(d.wp.press(&me, WpButton::Start)),
                    egui::Key::ArrowUp if d.wp.view() == WpView::List => events.extend(d.wp.press(&me, WpButton::DUp)),
                    egui::Key::ArrowDown if d.wp.view() == WpView::List => events.extend(d.wp.press(&me, WpButton::DDown)),
                    egui::Key::ArrowLeft if d.wp.view() == WpView::List => events.extend(d.wp.press(&me, WpButton::DLeft)),
                    egui::Key::ArrowRight if d.wp.view() == WpView::List => events.extend(d.wp.press(&me, WpButton::DRight)),
                    _ => {}
                },
                egui::Event::Text(_) => {}
                other => ctx.input_mut(|i| i.events.push(other)),
            }
        }
        // Time: it closes by itself (not while an account is being made).
        let ms = d.last_tick.elapsed().as_millis().min(1000) as u32;
        d.last_tick = Instant::now();
        if d.busy.is_empty() && self.shots.is_none() {
            events.extend(d.wp.tick(ms));
        }
        if d.wp.countdown().is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut click = None;
        let screen = ctx.content_rect();
        egui::Modal::new(egui::Id::unique("party")).backdrop_color(Color32::from_black_alpha(200)).show(ctx, |ui| {
            let w = (screen.width() - 60.0).max(320.0);
            let h = (screen.height() - 70.0).max(300.0);
            ui.set_width(w);
            ui.set_height(h);
            click = self.party_draw(ui, &mut d, w, &mut cancel);
        });
        match click {
            Some(Click::Button(b)) => events.extend(d.wp.press(&me, b)),
            Some(Click::Item(j)) => {
                d.set_cursor(&me, j);
                events.extend(d.wp.press(&me, WpButton::A));
            }
            Some(Click::Key(k)) => match k {
                WpKey::Char(c) => d.wp.type_char(&me, c, &mut events),
                WpKey::Space => d.wp.type_char(&me, ' ', &mut events),
                WpKey::Backspace => d.wp.backspace(&me),
                WpKey::Done => d.wp.type_done(&me, &mut events),
            },
            Some(Click::Input(k)) => d.as_input = k,
            None => {}
        }
        let started = self.party_events(&mut d, events);
        if cancel {
            self.close_party(d, None);
        } else if let Some(p) = started {
            self.close_party(d, Some(p));
        } else {
            self.party_dialog = Some(d);
        }
    }

    /// The whole picker: title and the strip of inputs, the controller or
    /// the list, the countdown and the hints. Returns what was clicked.
    fn party_draw(&self, ui: &mut egui::Ui, d: &mut Dialog, w: f32, cancel: &mut bool) -> Option<Click> {
        let mut click = None;
        // Title and one chip per input with its state; the outlined one is the mouse's.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("lc-party-title")).font(display(24.0)).color(Color32::WHITE));
            ui.add_space(10.0);
            for i in d.wp.inputs() {
                let col = self.input_colour(d, &i.key);
                let state = match d.wp.state(&i.key) {
                    InputState::Typing(TypeMode::NewAccount) => t("lc-party-type-name"),
                    InputState::Typing(TypeMode::LinkCode) => t("lc-party-type-code"),
                    InputState::Chosen { pick, pressed } => {
                        let name = match pick {
                            Pick::Account(id) => self.account_name(&id),
                            Pick::Guest(n) => n.unwrap_or_else(|| t("lc-party-guest")),
                        };
                        if pressed { format!("   {name}") } else { tr!("lc-party-waiting-last", name = name) }
                    }
                    InputState::NotPlaying => t("lc-party-not-playing"),
                    InputState::Choosing => t("lc-party-waiting"),
                };
                let state = if d.busy.contains(&i.key) { format!("{state} …") } else { state };
                let pressed_pick = matches!(d.wp.state(&i.key), InputState::Chosen { pressed: true, .. });
                let text = format!("{}  {state}", Self::input_tag(d, &i.key));
                let b = egui::Button::new(RichText::new(text).size(14.0).color(Color32::WHITE))
                    .fill(Color32::from_rgb(0x1b, 0x20, 0x40))
                    .stroke(Stroke::new(if i.key == d.as_input { 3.0 } else { 1.5 }, col))
                    .corner_radius(10);
                let r = ui.add(b);
                if pressed_pick {
                    // The ✓ in the gap left for it before the name.
                    let wd = |s: String| ui.painter().layout_no_wrap(s, FontId::proportional(14.0), Color32::WHITE).size().x;
                    let x = r.rect.left() + ui.spacing().button_padding.x + wd(format!("{}  ", Self::input_tag(d, &i.key))) + wd("   ".into()) / 2.0;
                    check_mark(ui.painter(), pos2(x, r.rect.center().y), 12.0, col);
                }
                if r.clicked() {
                    click = Some(Click::Input(i.key.clone()));
                }
            }
        });
        if !d.msg.is_empty() {
            ui.label(RichText::new(&d.msg).color(Color32::from_rgb(0xc5, 0xc9, 0xef)).size(14.0));
        }
        let foot = 112.0;
        let avail = Rect::from_min_size(ui.cursor().min, vec2(w, (ui.available_height() - foot).max(120.0)));
        ui.allocate_rect(avail, egui::Sense::hover());
        let hit = match d.wp.view() {
            WpView::Pad => self.draw_controller(ui, d, avail),
            WpView::List => self.draw_list(ui, d, avail),
        };
        click = click.or(hit);
        // The countdown, or who still types in the list.
        let typing: Vec<String> = d.wp.typing().iter().map(|(k, _)| Self::input_tag(d, k)).collect();
        ui.horizontal(|ui| {
            if let Some(ms) = d.wp.countdown() {
                ui.label(RichText::new(tr!("lc-party-countdown", n = ms.div_ceil(1000).to_string())).color(crate::app::ACCENT2).size(15.0).strong());
                hint(ui, WpButton::Start, &t("lc-party-now"));
            } else if d.wp.view() == WpView::Pad && !typing.is_empty() {
                ui.label(RichText::new(tr!("lc-party-typing-on", inputs = typing.join(", "))).color(MUTED).size(14.0));
                hint(ui, WpButton::View, "");
            }
        });
        // The hints for what can be pressed now.
        ui.horizontal_wrapped(|ui| {
            let me_typing = d.wp.view() == WpView::List && d.wp.typing().iter().any(|(k, _)| *k == d.as_input);
            if d.wp.view() == WpView::Pad {
                ui.label(RichText::new(t("lc-party-how")).color(MUTED).size(13.5));
                hint(ui, WpButton::View, &format!("{}: {}", t("lc-party-list"), t("lc-party-hint-list")));
                hint(ui, WpButton::Start, &format!("{} · {}", t("lc-party-go"), t("lc-party-hint-go")));
            } else if me_typing {
                hint(ui, WpButton::DUp, &t("lc-party-hint-key"));
                hint(ui, WpButton::A, &t("lc-party-hint-type"));
                hint(ui, WpButton::X, &t("lc-party-hint-delete"));
                hint(ui, WpButton::Y, &t("lc-party-space"));
                hint(ui, WpButton::B, &t("lc-party-hint-cancel"));
                hint(ui, WpButton::Start, &t("lc-party-done"));
            } else {
                hint(ui, WpButton::DUp, &t("lc-party-hint-move"));
                hint(ui, WpButton::A, &t("lc-party-hint-choose"));
                hint(ui, WpButton::View, &t("lc-party-hint-back"));
                hint(ui, WpButton::Start, &t("lc-party-go"));
            }
            if !d.start {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("lc-cancel")).clicked() {
                        *cancel = true;
                    }
                });
            }
        });
        // The online party: the other devices' players play along.
        let me = self.social_account().and_then(|a| a.username).unwrap_or_default();
        let others: Vec<String> =
            self.oparty.others(&me).map(|m| if m.players.is_empty() { m.username.clone() } else { format!("{} ({})", m.username, m.players.join(", ")) }).collect();
        ui.label(
            RichText::new(if others.is_empty() { t("lc-party-online-none") } else { tr!("lc-party-online", names = others.join(" · ")) }).color(crate::app::ACCENT2).size(12.5),
        );
        ui.label(RichText::new(t("lc-party-foot")).color(MUTED).size(12.0));
        click
    }

    /// The one big controller: every account on its button, its name beside
    /// it, rings in the colours of the inputs that chose it.
    fn draw_controller(&self, ui: &egui::Ui, d: &Dialog, area: Rect) -> Option<Click> {
        use WpButton as W;
        let (_, y0, dw, dh) = wp::DRAWING;
        let s = (area.width() / dw).min(area.height() / dh);
        let o = area.center() - vec2(dw * s / 2.0, dh * s / 2.0);
        let at = |x: f32, y: f32| o + vec2(x * s, (y - y0) * s);
        let p = ui.painter_at(area);
        let acc = |b: WpButton| d.wp.account_on(b);
        let sel_by = |b: WpButton| acc(b).map(|a| d.wp.chosen_by(&a.id).into_iter().map(String::from).collect::<Vec<_>>()).unwrap_or_default();
        let bfill = |b: WpButton| if acc(b).is_some() { b.face_colour().map(rgb).unwrap_or(Color32::from_rgb(0x5d, 0x67, 0xb8)) } else { Color32::from_rgb(0x18, 0x1c, 0x36) };
        let bstroke = |b: WpButton| Stroke::new((2.0 * s).max(1.0), if acc(b).is_some() { Color32::from_rgb(0xe8, 0xeb, 0xff) } else { Color32::from_rgb(0x34, 0x3b, 0x6c) });
        let gcol = |b: WpButton| if acc(b).is_some() { Color32::WHITE } else { Color32::from_rgb(0x4a, 0x51, 0x80) };
        let mut hits: Vec<(Rect, WpButton)> = Vec::new();
        let rect_btn = |p: &egui::Painter, hits: &mut Vec<(Rect, WpButton)>, b: WpButton, w: f32, h: f32, r: f32, fs: f32| {
            let (x, y) = wp::position(b);
            let rr = Rect::from_center_size(at(x, y), vec2(w, h) * s);
            p.rect(rr, (r * s) as u8, bfill(b), bstroke(b), egui::StrokeKind::Middle);
            paint_glyph(p, rr.center(), fs * s * 1.25, b, gcol(b), false);
            hits.push((rr, b));
        };
        let circ_btn = |p: &egui::Painter, hits: &mut Vec<(Rect, WpButton)>, b: WpButton, r: f32, fs: f32| {
            let (x, y) = wp::position(b);
            p.circle(at(x, y), r * s, bfill(b), bstroke(b));
            paint_glyph(p, at(x, y), fs * s * 1.25, b, gcol(b), false);
            hits.push((Rect::from_center_size(at(x, y), Vec2::splat(2.0 * r * s)), b));
        };
        // Shoulders and triggers behind the body.
        for b in [W::Lt, W::Rt] {
            rect_btn(&p, &mut hits, b, 72.0, 36.0, 13.0, 17.0);
        }
        for b in [W::Lb, W::Rb] {
            rect_btn(&p, &mut hits, b, 104.0, 26.0, 13.0, 16.0);
        }
        let outline: Vec<Pos2> = body_outline().into_iter().map(|q| at(q.x, q.y)).collect();
        fill_outline(&p, &outline, Color32::from_rgb(0x23, 0x29, 0x51));
        p.add(egui::Shape::closed_line(outline, Stroke::new((4.0 * s).max(1.5), Color32::from_rgb(0x8a, 0x93, 0xd8))));
        // The names: each side spread so they never overlap, a leader line to the button.
        let mut labels = Vec::new();
        for left in [true, false] {
            let mut bs: Vec<WpButton> = wp::ACCOUNT_BUTTONS.iter().copied().filter(|b| b.left_side() == left && acc(*b).is_some()).collect();
            bs.sort_by(|x, y| {
                let (px, py) = (wp::position(*x), wp::position(*y));
                px.1.total_cmp(&py.1).then(if left { px.0.total_cmp(&py.0) } else { py.0.total_cmp(&px.0) })
            });
            let ys = wp::spread_labels(&bs.iter().map(|b| wp::position(*b).1).collect::<Vec<_>>(), 46.0, 104.0, 676.0);
            let lx = if left { 300.0 } else { 900.0 };
            for (b, y) in bs.into_iter().zip(ys) {
                let (bx, by) = wp::position(b);
                let sb = sel_by(b);
                let col = sb.first().map_or(Color32::from_rgb(0x59, 0x60, 0x9a), |k| self.input_colour(d, k));
                let elbow = if left { lx + 24.0 } else { lx - 24.0 };
                p.add(egui::Shape::line(vec![at(lx, y), at(elbow, y), at(bx, by)], Stroke::new((if sb.is_empty() { 2.0 } else { 4.0 }) * s, col)));
                labels.push((b, lx, y, left));
            }
        }
        // D-pad, face buttons, sticks.
        p.rect_filled(Rect::from_min_size(at(421.0, 269.0), vec2(38.0, 38.0) * s), 0, Color32::from_rgb(0x14, 0x18, 0x2e));
        for b in [W::DUp, W::DDown, W::DLeft, W::DRight] {
            rect_btn(&p, &mut hits, b, 38.0, 38.0, 7.0, 18.0);
        }
        for b in [W::Y, W::B, W::A, W::X] {
            circ_btn(&p, &mut hits, b, 19.0, 19.0);
        }
        for (cx, dirs, click) in [(530.0, [W::LUp, W::LRight, W::LDown, W::LLeft], W::L3), (670.0, [W::RUp, W::RRight, W::RDown, W::RLeft], W::R3)] {
            p.circle(at(cx, 400.0), 54.0 * s, Color32::from_rgb(0x14, 0x18, 0x2e), Stroke::new(2.0 * s, Color32::from_rgb(0x3a, 0x42, 0x80)));
            for b in dirs {
                circ_btn(&p, &mut hits, b, 15.0, 14.0);
            }
            circ_btn(&p, &mut hits, click, 17.0, 13.0);
        }
        // ⧉ List and ☰ Go: the only buttons that are not accounts.
        for (b, fill, stroke, ink, word, wc) in [
            (W::View, Color32::from_rgb(0x3a, 0x40, 0x70), Color32::from_rgb(0xcf, 0xd3, 0xff), Color32::WHITE, t("lc-party-list"), Color32::from_rgb(0xcf, 0xd3, 0xff)),
            (W::Start, Color32::from_rgb(0x38, 0xd6, 0xc4), Color32::WHITE, Color32::from_rgb(0, 0, 0x22), t("lc-party-go"), Color32::from_rgb(0x38, 0xd6, 0xc4)),
        ] {
            let (x, y) = wp::position(b);
            let rr = Rect::from_center_size(at(x, y), vec2(40.0, 22.0) * s);
            p.rect(rr, (11.0 * s) as u8, fill, Stroke::new(2.0 * s, stroke), egui::StrokeKind::Middle);
            paint_glyph(&p, rr.center(), 18.0 * s, b, ink, false);
            let wr = p.text(at(x, y + 33.0), egui::Align2::CENTER_CENTER, word, FontId::proportional((17.0 * s).max(8.0)), wc);
            hits.push((rr.union(wr), b));
        }
        // Rings: one per input that chose the account on that button.
        for b in wp::ACCOUNT_BUTTONS {
            let (x, y) = wp::position(b);
            let base = match b {
                W::A | W::B | W::X | W::Y => 25.0,
                W::DUp | W::DDown | W::DLeft | W::DRight => 27.0,
                W::L3 | W::R3 => 23.0,
                _ => 19.0,
            };
            for (k, input) in sel_by(b).iter().enumerate() {
                p.circle_stroke(at(x, y), (base + k as f32 * 6.0) * s, Stroke::new(4.0 * s, self.input_colour(d, input)));
            }
        }
        // The names with their button's chip and the marks of who chose them.
        for (b, lx, y, left) in labels {
            let Some(a) = acc(b) else { continue };
            let fs = (30.0 * s).max(9.0);
            let gsz = 30.0 * s;
            let c = at(lx, y);
            let dir = if left { -1.0 } else { 1.0 };
            let g = glyph_chip(&p, c + vec2(dir * gsz * 0.8, 0.0), gsz, b);
            let edge = if left { g.left() - 8.0 * s } else { g.right() + 8.0 * s };
            let name = p.text(pos2(edge, c.y), if left { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER }, clip(&a.name, 14), FontId::proportional(fs), Color32::WHITE);
            let mut x = if left { name.left() - 6.0 * s } else { name.right() + 6.0 * s };
            let mut area_hit = g.union(name);
            for input in d.wp.chosen_by(&a.id) {
                let tag = Self::input_tag(d, input);
                let ch = (24.0 * s).max(12.0);
                let wd = p.layout_no_wrap(tag.clone(), FontId::proportional(ch * 0.66), Color32::WHITE).size().x + ch * 0.6;
                let left_at = if left { x - wd } else { x };
                let r = input_chip(&p, pos2(left_at, c.y), ch, &tag, self.input_colour(d, input), d.wp.pressed(input));
                area_hit = area_hit.union(r);
                x = if left { r.left() - 4.0 } else { r.right() + 4.0 };
            }
            hits.push((area_hit, b));
        }
        let mut out = None;
        for (i, (r, b)) in hits.iter().enumerate() {
            if ui.interact(*r, egui::Id::unique(("wp-btn", i)), egui::Sense::click()).clicked() {
                out = Some(Click::Button(*b));
            }
        }
        out
    }

    /// The list for everybody: never scrolls, a cursor per input; below it
    /// the typing fields and the one shared keyboard.
    fn draw_list(&self, ui: &egui::Ui, d: &mut Dialog, area: Rect) -> Option<Click> {
        let typing: Vec<(String, wp::Typing)> = d.wp.typing().into_iter().map(|(k, t)| (k.to_string(), t.clone())).collect();
        let rows = wp::keyboard_rows();
        let kb_h = if typing.is_empty() { 0.0 } else { (area.height() * 0.48).clamp(180.0, 330.0) };
        let list_rect = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - kb_h - if kb_h > 0.0 { 8.0 } else { 0.0 }));
        let items = d.wp.list();
        let gap = 8.0;
        let (cols, _, eh) = wp::fit_list(items.len(), list_rect.width(), list_rect.height(), gap);
        d.wp.set_columns(cols);
        let p = ui.painter_at(area.expand(8.0));
        let cw = (list_rect.width() - (cols - 1) as f32 * gap) / cols as f32;
        let fs = (eh * 0.36).clamp(10.0, 24.0);
        let mut out = None;
        for (j, it) in items.iter().enumerate() {
            let (c, r) = (j % cols, j / cols);
            let rect = Rect::from_min_size(list_rect.min + vec2(c as f32 * (cw + gap), r as f32 * (eh + gap)), vec2(cw, eh));
            let action = !matches!(it, ListItem::Account(_));
            p.rect_filled(rect, 10, if action { Color32::from_rgb(0x17, 0x1b, 0x36) } else { Color32::from_rgb(0x1f, 0x25, 0x4a) });
            let cursors: Vec<String> = d.wp.inputs().iter().filter(|i| d.wp.cursor(&i.key) == Some(j)).map(|i| i.key.clone()).collect();
            for (k, input) in cursors.iter().enumerate() {
                p.rect_stroke(rect.expand(1.5 + k as f32 * 4.0), 11, Stroke::new(3.0, self.input_colour(d, input)), egui::StrokeKind::Outside);
            }
            let ic = pos2(rect.left() + eh * 0.5, rect.center().y);
            let ir = eh * 0.32;
            let (name, button, chosen): (String, Option<WpButton>, Vec<String>) = match it {
                ListItem::Account(i) => {
                    let a = &d.wp.accounts()[*i];
                    let slot = self.party_map.slots.get(&a.id).copied().unwrap_or(*i);
                    p.circle_filled(ic, ir, account_colour(slot));
                    let initial: String = a.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                    p.text(ic, egui::Align2::CENTER_CENTER, initial, FontId::proportional(ir * 1.2), Color32::WHITE);
                    (a.name.clone(), d.wp.button_of(&a.id), d.wp.chosen_by(&a.id).into_iter().map(String::from).collect())
                }
                other => {
                    p.circle_filled(ic, ir, Color32::from_rgb(0x2c, 0x32, 0x5e));
                    let ink = Color32::from_rgb(0xcf, 0xd3, 0xff);
                    let w = (ir * 0.14).max(1.2);
                    match other {
                        ListItem::NewAccount => {
                            p.text(ic, egui::Align2::CENTER_CENTER, "＋", FontId::proportional(ir * 1.2), ink);
                        }
                        ListItem::Guest => {
                            p.circle_filled(ic - vec2(0.0, ir * 0.3), ir * 0.28, ink);
                            p.add(egui::Shape::convex_polygon(
                                vec![ic + vec2(-ir * 0.5, ir * 0.55), ic + vec2(-ir * 0.3, ir * 0.1), ic + vec2(ir * 0.3, ir * 0.1), ic + vec2(ir * 0.5, ir * 0.55)],
                                ink,
                                Stroke::NONE,
                            ));
                        }
                        ListItem::LinkCode => {
                            p.circle_stroke(ic - vec2(ir * 0.25, 0.0), ir * 0.35, Stroke::new(w, ink));
                            p.circle_stroke(ic + vec2(ir * 0.25, 0.0), ir * 0.35, Stroke::new(w, ink));
                        }
                        ListItem::NotPlaying => {
                            p.text(ic, egui::Align2::CENTER_CENTER, "–", FontId::proportional(ir * 1.3), ink);
                        }
                        _ => {
                            for (k, dy) in [-0.35f32, 0.0, 0.35].iter().enumerate() {
                                let y = ic.y + dy * ir;
                                p.line_segment([pos2(ic.x - ir * 0.55, y), pos2(ic.x + ir * 0.55, y)], Stroke::new(w, ink));
                                p.circle_filled(pos2(ic.x + (k as f32 - 1.0) * ir * 0.35, y), ir * 0.12, ink);
                            }
                        }
                    }
                    let name = match other {
                        ListItem::NewAccount => t("lc-party-new"),
                        ListItem::Guest => t("lc-party-as-guest"),
                        ListItem::LinkCode => t("lc-party-link"),
                        ListItem::NotPlaying => t("lc-party-not-playing"),
                        _ => t("lc-party-remap"),
                    };
                    let chosen = if matches!(other, ListItem::Guest) { d.wp.guests().into_iter().map(String::from).collect() } else { Vec::new() };
                    (name, None, chosen)
                }
            };
            let tx = rect.left() + eh * 0.95;
            // The name gives way to the marks after it and the cursors' tags.
            let marks = (chosen.len() + cursors.len()) as f32 * fs * 1.5 + if button.is_some() { fs * 2.2 } else { 0.0 };
            let room = (rect.right() - tx - marks - 8.0).max(fs * 3.0);
            let mut n = 22;
            while n > 3 && p.layout_no_wrap(clip(&name, n), FontId::proportional(fs), Color32::WHITE).size().x > room {
                n -= 1;
            }
            let shown = clip(&name, n);
            let nr = p.text(pos2(tx, rect.center().y), egui::Align2::LEFT_CENTER, shown, FontId::proportional(fs), Color32::WHITE);
            let mut x = nr.right() + fs * 0.5;
            if let Some(b) = button {
                let g = glyph_chip(&p, pos2(x + fs * 0.6, rect.center().y), fs * 1.1, b);
                x = g.right() + fs * 0.4;
            }
            for input in &chosen {
                let r = input_chip(&p, pos2(x, rect.center().y), fs * 0.95, &Self::input_tag(d, input), self.input_colour(d, input), d.wp.pressed(input));
                x = r.right() + 4.0;
            }
            // The cursors' tags at the right edge.
            let mut rx = rect.right() - 6.0;
            for input in cursors.iter().rev() {
                let tag = Self::input_tag(d, input);
                let h = fs * 0.9;
                let wd = p.layout_no_wrap(tag.clone(), FontId::proportional(h * 0.66), Color32::WHITE).size().x + h * 0.6;
                let r = input_chip(&p, pos2(rx - wd, rect.center().y), h, &tag, self.input_colour(d, input), true);
                rx = r.left() - 3.0;
            }
            if ui.interact(rect, egui::Id::unique(("wp-item", j)), egui::Sense::click()).clicked() {
                out = Some(Click::Item(j));
            }
        }
        if typing.is_empty() {
            return out;
        }
        // The fields of everybody typing, then the one keyboard.
        let kb = Rect::from_min_max(pos2(area.left(), area.bottom() - kb_h), area.max);
        let field_h = 34.0;
        let mut fx = kb.left();
        for (input, ty) in &typing {
            let col = self.input_colour(d, input);
            let what = if ty.mode == TypeMode::LinkCode { t("lc-party-link") } else { t("lc-party-new") };
            let shown = match ty.mode {
                TypeMode::LinkCode => format!("{}{}", ty.text, "·".repeat(warpzone_protocol::names::LINK_CODE_LEN.saturating_sub(ty.text.len()))),
                TypeMode::NewAccount if ty.text.is_empty() => t("lc-party-name-example"),
                TypeMode::NewAccount => ty.text.clone(),
            };
            let label = format!("{} · {what}:  {shown}", Self::input_tag(d, input));
            let g = p.layout_no_wrap(label, FontId::proportional(17.0), Color32::WHITE);
            let r = Rect::from_min_size(pos2(fx, kb.top()), vec2(g.size().x + 24.0, field_h));
            p.rect(r, 8, Color32::from_rgb(0x0c, 0x0f, 0x22), Stroke::new(2.0, col), egui::StrokeKind::Inside);
            p.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
            fx = r.right() + 10.0;
        }
        let keys_top = kb.top() + field_h + 8.0;
        let hint_h = 20.0;
        let kh = ((kb.bottom() - keys_top - hint_h - 4.0 * (rows.len() as f32 - 1.0)) / rows.len() as f32).max(18.0);
        let kw = ((kb.width().min(900.0)) - 10.0 * 5.0) / 11.0;
        for (r, row) in rows.iter().enumerate() {
            let widths: Vec<f32> = row.iter().map(|k| if matches!(k, WpKey::Char(_)) { kw } else { kw * 2.5 }).collect();
            let total: f32 = widths.iter().sum::<f32>() + 5.0 * (row.len() as f32 - 1.0);
            let mut x = kb.center().x - total / 2.0;
            for (c, k) in row.iter().enumerate() {
                let kr = Rect::from_min_size(pos2(x, keys_top + r as f32 * (kh + 4.0)), vec2(widths[c], kh));
                x += widths[c] + 5.0;
                p.rect(kr, 7, Color32::from_rgb(0x1f, 0x24, 0x40), Stroke::new(1.0, Color32::from_rgb(0x33, 0x3a, 0x70)), egui::StrokeKind::Inside);
                for (q, (input, _)) in typing.iter().filter(|(_, ty)| ty.row == r && ty.col.min(row.len() - 1) == c).enumerate() {
                    p.rect_stroke(kr.expand(1.0 + q as f32 * 3.0), 8, Stroke::new(3.0, self.input_colour(d, input)), egui::StrokeKind::Outside);
                }
                let label = match k {
                    WpKey::Char(ch) => ch.to_string(),
                    WpKey::Backspace => String::new(),
                    WpKey::Space => t("lc-party-space"),
                    WpKey::Done => t("lc-party-done"),
                };
                let fsz = (kh * 0.5).clamp(11.0, 20.0);
                if *k == WpKey::Backspace {
                    triangle(&p, kr.center(), fsz, Dir::Left, Color32::WHITE);
                } else if *k == WpKey::Done {
                    let g = p.text(kr.center() + vec2(fsz * 0.4, 0.0), egui::Align2::CENTER_CENTER, label, FontId::proportional(fsz), Color32::WHITE);
                    check_mark(&p, pos2(g.left() - fsz * 0.6, kr.center().y), fsz * 0.8, Color32::WHITE);
                } else {
                    p.text(kr.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(fsz), Color32::WHITE);
                }
                if ui.interact(kr, egui::Id::unique(("wp-key", r, c)), egui::Sense::click()).clicked() {
                    out = Some(Click::Key(*k));
                }
            }
        }
        if typing.iter().any(|(_, ty)| ty.mode == TypeMode::LinkCode) {
            p.text(pos2(kb.center().x, kb.bottom() - hint_h / 2.0), egui::Align2::CENTER_CENTER, t("lc-party-keys-code"), FontId::proportional(13.0), MUTED);
        }
        out
    }
}

/// A hint: the button's chip, then what it does.
fn hint(ui: &mut egui::Ui, b: WpButton, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
    let p = ui.painter();
    if b == WpButton::DUp {
        // The D-pad as a whole: a cross.
        let c = r.center();
        let col = Color32::from_rgb(0x3b, 0x43, 0x80);
        p.rect_filled(Rect::from_center_size(c, vec2(20.0, 7.0)), 2, col);
        p.rect_filled(Rect::from_center_size(c, vec2(7.0, 20.0)), 2, col);
    } else if matches!(b, WpButton::Start | WpButton::View) {
        p.rect_filled(Rect::from_center_size(r.center(), vec2(22.0, 16.0)), 8, Color32::from_rgb(0x3a, 0x40, 0x70));
        paint_glyph(p, r.center(), 16.0, b, Color32::WHITE, false);
    } else {
        glyph_chip(p, r.center(), 20.0, b);
    }
    if !text.is_empty() {
        ui.label(RichText::new(text).color(MUTED).size(13.5));
    }
    ui.add_space(8.0);
}

/// The start's "Who plays?" waits for the controllers and for this
/// computer's accounts (2026-11-20: asked before them, it listed none).
fn start_ready(devices_known: bool, players_loaded: bool) -> bool {
    devices_known && players_loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_waits_for_the_accounts() {
        // Pads known before the accounts: not yet asked (seen_pads stays unset).
        assert!(!start_ready(true, false));
        assert!(!start_ready(false, true));
        assert!(start_ready(true, true));
    }

    #[test]
    fn games_get_the_main_player_first_then_by_name() {
        let mut p = Party::default();
        p.take("pad:b#1", "1", "zz");
        p.guest("pad:b#2", "2");
        p.take("keyboard", "K", "aa");
        p.take("pad:b#3", "3", "mm");
        let names = |id: &str| match id {
            "zz" => "bea".to_string(),
            "aa" => "Zoe".to_string(),
            _ => "Max".to_string(),
        };
        let g = p.for_games("aa", names);
        assert_eq!(g.players_arg(), "aa,zz,mm", "main, then bea, Max (case-insensitive)");
        let seats: Vec<(String, String, u32)> = g.players().into_iter().map(|s| (s.account, s.device, s.seat)).collect();
        assert_eq!(seats[0], ("aa".into(), "keyboard".into(), 0), "each keeps its controller");
        assert_eq!(seats[3], ("".into(), "pad:b#2".into(), 3), "guests last");
        // Whoever pressed first: the same players arrive the same way.
        let mut q = Party::default();
        q.take("pad:b#3", "3", "mm");
        q.take("keyboard", "K", "aa");
        q.guest("pad:b#2", "2");
        q.take("pad:b#1", "1", "zz");
        assert_eq!(q.for_games("aa", names).players(), g.players());
        // Another main player: they come first.
        assert_eq!(p.for_games("mm", names).players_arg(), "mm,zz,aa");
        // A main player who is not seated: just by name.
        assert_eq!(p.for_games("xx", names).players_arg(), "zz,mm,aa");
    }

    #[test]
    fn the_main_player_per_combination() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut m = ButtonMap::default();
        assert_eq!(m.main_of(&ids(&["a", "b"])), None);
        assert!(!m.set_main(&ids(&["a"]), "a"), "one player is no combination");
        assert!(!m.set_main(&ids(&["a", "b"]), "c"), "only one of them");
        assert!(m.set_main(&ids(&["a", "b"]), "b"));
        assert!(!m.set_main(&ids(&["b", "a"]), "b"), "the same, in any order");
        assert_eq!(m.main_of(&ids(&["b", "a"])), Some("b".into()));
        assert_eq!(m.main_of(&ids(&["a", "b", "c"])), None, "another combination");
        // It survives the file.
        let back: ButtonMap = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        let old: ButtonMap = serde_json::from_str(r#"{"slots":{"a":0}}"#).unwrap();
        assert!(old.mains.is_empty());
    }

    #[test]
    fn a_fixed_place_per_account() {
        let mut m = ButtonMap::default();
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(m.update(&ids(&["primary", "a1", "b2"])));
        assert_eq!((m.slots["primary"], m.slots["a1"], m.slots["b2"]), (0, 1, 2));
        assert!(!m.update(&ids(&["b2", "a1", "primary"])), "order does not move anybody");
        assert_eq!(m.ordered(&ids(&["b2", "a1", "primary"])), ids(&["primary", "a1", "b2"]));
        // a1 goes: b2 keeps its place, the next new account gets a1's.
        assert!(m.update(&ids(&["primary", "b2", "c3"])));
        assert_eq!((m.slots["b2"], m.slots["c3"]), (2, 1));
        assert_eq!(m.ordered(&ids(&["primary", "b2", "c3"])), ids(&["primary", "c3", "b2"]));
    }

    #[test]
    fn every_press_is_a_button_of_the_big_controller() {
        assert_eq!(wp_button(Raw::Up), WpButton::DUp);
        assert_eq!(wp_button(Raw::LsTilt(Dir::Right)), WpButton::LRight);
        assert_eq!(wp_button(Raw::RsTilt(Dir::Down)), WpButton::RDown);
        assert_eq!(wp_button(Raw::Ls), WpButton::L3);
        assert_eq!(wp_button(Raw::View), WpButton::View);
        // 22 account buttons: everything but Start and View.
        let all = [Raw::A, Raw::B, Raw::X, Raw::Y, Raw::Up, Raw::Right, Raw::Down, Raw::Left, Raw::Lb, Raw::Rb, Raw::Lt, Raw::Rt, Raw::Ls, Raw::Rs];
        let mut n = all.iter().filter(|r| wp_button(**r).account_slot().is_some()).count();
        for d in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
            n += [Raw::LsTilt(d), Raw::RsTilt(d)].iter().filter(|r| wp_button(**r).account_slot().is_some()).count();
        }
        assert_eq!(n, 22);
    }

    fn dialog(keys: &[&str]) -> Dialog {
        let inputs = keys.iter().map(|k| WpInput { key: k.to_string(), tag: k.to_string(), pad: true, current: None }).collect();
        let accounts = vec![WpAccount { id: "kim".into(), name: "Kim".into() }, WpAccount { id: "rob".into(), name: "Rob".into() }];
        Dialog {
            wp: WhoPlays::open(inputs, None, accounts),
            labels: BTreeMap::new(),
            as_input: keys[0].to_string(),
            before: Party::default(),
            start: true,
            msg: String::new(),
            busy: BTreeSet::new(),
            keys_at: BTreeMap::new(),
            last_tick: Instant::now(),
        }
    }

    #[test]
    fn a_controller_comes_and_goes_while_it_is_open() {
        let mut d = dialog(&["pad:x#0"]);
        d.wp.press("pad:x#0", WpButton::B);
        d.add_inputs(vec![WpInput { key: "pad:x#1".into(), tag: "2".into(), pad: true, current: Some(Pick::Account("kim".into())) }], true);
        assert_eq!(d.wp.inputs().len(), 2);
        assert_eq!(d.wp.asked(), ["pad:x#0", "pad:x#1"]);
        assert_eq!(d.wp.pick("pad:x#1"), Some(&Pick::Account("kim".into())), "pre-selected");
        assert!(d.wp.pressed("pad:x#0"), "what was pressed stays");
        assert_eq!(d.wp.countdown(), None, "the new one has not answered");
        d.wp.press("pad:x#1", WpButton::A);
        assert!(d.wp.countdown().is_some());
        d.drop_inputs(&["pad:x#1".to_string()]);
        assert_eq!(d.wp.inputs().len(), 1);
        assert_eq!(d.wp.asked(), ["pad:x#0"]);
        d.add_inputs(vec![WpInput { key: "pad:x#2".into(), tag: "3".into(), pad: true, current: None }], true);
        assert_eq!(d.wp.countdown(), None);
        d.drop_inputs(&["pad:x#2".to_string()]);
        assert!(d.wp.countdown().is_some(), "the one left had chosen");
    }

    #[test]
    fn a_click_in_the_list_and_a_long_link_code() {
        let mut d = dialog(&["pad:x#0", "pad:x#1"]);
        d.wp.press("pad:x#0", WpButton::View);
        // Entry 3 of Kim, Rob, New account, Guest: a click there is A there.
        d.set_cursor("pad:x#0", 3);
        d.wp.press("pad:x#0", WpButton::A);
        assert_eq!(d.wp.pick("pad:x#0"), Some(&Pick::Guest(None)));
        // Link code: handed over once it has all eight characters.
        d.set_cursor("pad:x#1", 4);
        d.wp.press("pad:x#1", WpButton::A);
        let mut out = Vec::new();
        for c in "abcd2345".chars() {
            d.wp.type_char("pad:x#1", c, &mut out);
        }
        assert_eq!(out, [WpEvent::LinkCode { input: "pad:x#1".into(), code: "ABCD2345".into() }]);
    }

    #[test]
    fn controllers_take_guest_and_sit_out() {
        let mut p = Party::default();
        assert_eq!(p.take("pad:x#0", "1", "primary"), None);
        p.take("pad:x#1", "2", "a1");
        p.guest("pad:y#0", "3");
        assert_eq!(p.players_arg(), "primary,a1");
        assert_eq!(p.players()[2], PartyPlayer { account: String::new(), device: "pad:y#0".into(), seat: 2 });
        // Pressing your own account again confirms it.
        p.take("pad:x#0", "1", "primary");
        assert_eq!(p.players_arg(), "primary,a1");
        // Controller 2 takes primary: controller 1 waits again.
        assert_eq!(p.take("pad:x#1", "2", "primary").as_deref(), Some("pad:x#0"));
        assert!(!p.answered("pad:x#0"));
        // Not playing is an answer too, and goes to the games.
        p.free("pad:x#0", "1");
        assert!(p.answered("pad:x#0"));
        let inputs = p.inputs();
        assert_eq!(inputs.len(), 3);
        assert_eq!(inputs[2].plays, InputPlays::Nobody);
        assert_eq!(inputs[0].plays, InputPlays::Account { account: "primary".into() });
        p.take("pad:x#0", "1", "a2");
        assert!(p.idle.is_empty());
        p.retain_accounts(&["primary".into()]);
        assert_eq!(p.seats.len(), 2);
    }

    #[test]
    fn the_party_is_the_devices_controller_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("controllers.json");
        let guid = "030000005e0400008e02000014010000";
        // A game assigned the controller (with its serial) and the keyboard.
        let mut c = Controllers::open_at(&path);
        c.assign(&ControllerKey::pad(guid, Some("SER1")), Holder::Account("robin".into()), "Xbox Controller");
        c.assign(&ControllerKey::keyboard(), Holder::Guest, "");
        c.save().unwrap();
        let accounts = vec!["robin".to_string(), "kim".to_string()];
        let c = Controllers::open_at(&path);
        let dev = format!("pad:{guid}#0");
        assert_eq!(Party::remembered_account(&c, &dev, &accounts).as_deref(), Some("robin"));
        assert_eq!(Party::remembered_account(&c, "keyboard", &accounts), None);
        // The launcher gives the pad to kim and lets the keyboard sit out.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut before = Party::default();
        before.guest("keyboard", "Keyboard");
        let mut q = Party::default();
        q.take(&dev, "1 · Xbox Controller", "kim");
        q.free("keyboard", "Keyboard");
        let mut c = Controllers::open_at(&path);
        assert!(q.remember(&before, &mut c));
        c.save().unwrap();
        let c = Controllers::open_at(&path);
        assert_eq!(c.holder(&ControllerKey::pad(guid, Some("SER1"))), Some(&Holder::Account("kim".into())), "the game sees kim");
        assert_eq!(c.holder(&ControllerKey::keyboard()), None, "the keyboard asks again");
        assert_eq!(controller_key(&format!("pad:{guid}#1")).0, format!("pad:{guid}/#1"));
    }
}
