//! "Who plays?" as **one big controller for everybody** (2026-11-18,
//! docs/warp-menu.md §4 "Who plays? as one big controller"; the prototype's
//! `wp*` functions in docs/warp-menu/prototype.html).
//!
//! Every controller of this device answers on itself with one press: every
//! button but Start and View is an account ([`ACCOUNT_BUTTONS`], in the order
//! the accounts came), Start goes at once with what is chosen (no choice =
//! not playing), View switches everybody to a full-screen list that never
//! scrolls (a cursor per controller; only there: new account, guest, link
//! code, not playing, remap), and it closes by itself [`AUTO_CLOSE_MS`] after
//! every asked controller has chosen and nobody types.
//!
//! The kit owns the state and the rules; the game draws [`WhoPlays`] in its
//! own style (the drawing's button positions are [`position`]), feeds every
//! press of every local input with [`WhoPlays::press`] and time with
//! [`WhoPlays::tick`], and acts on the [`WpEvent`]s: create an account, check
//! a link code, remap, toast a [`Notice`], and at the end seat the picks of
//! [`WpEvent::Started`] (and store them in `<home>/controllers.json`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// It closes by itself this long after every asked controller has chosen.
pub const AUTO_CLOSE_MS: u32 = 3000;
/// Longest new account name typed here.
pub const NAME_MAX: usize = 16;
/// A link code has this many characters; it is checked as soon as it is complete.
/// (2026-11-19: was 6, but Warpzone's link codes have
/// `warpzone_protocol::names::LINK_CODE_LEN` = 8 characters, so a code was
/// cut off and never worked.)
pub const LINK_LEN: usize = warpzone_protocol::names::LINK_CODE_LEN;
/// The drawing's coordinate box: x 0..1200, y 80..700 (the prototype's viewBox).
pub const DRAWING: (f32, f32, f32, f32) = (0.0, 80.0, 1200.0, 620.0);

/// A button of the drawn controller. Stick directions count as buttons
/// (the sticks are in four directions, the request: "Die Sticks bitte wieder
/// die verschiedenen Richtungen belegen").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpButton {
    A,
    B,
    X,
    Y,
    DUp,
    DRight,
    DDown,
    DLeft,
    LUp,
    LRight,
    LDown,
    LLeft,
    RUp,
    RRight,
    RDown,
    RLeft,
    Lb,
    Rb,
    Lt,
    Rt,
    L3,
    R3,
    /// ☰ "Go": start at once.
    Start,
    /// ⧉ "List": everybody to the list and back.
    View,
}

use WpButton::*;

/// The account buttons in give-out order: account 1 is A, account 23 and
/// later are in the list only.
pub const ACCOUNT_BUTTONS: [WpButton; 22] =
    [A, B, X, Y, DUp, DRight, DDown, DLeft, LUp, LRight, LDown, LLeft, RUp, RRight, RDown, RLeft, Lb, Rb, Lt, Rt, L3, R3];

impl WpButton {
    /// The symbol drawn on and next to the button.
    pub fn glyph(self) -> &'static str {
        match self {
            A => "A",
            B => "B",
            X => "X",
            Y => "Y",
            DUp => "▲",
            DRight => "▶",
            DDown => "▼",
            DLeft => "◀",
            LUp => "L▲",
            LRight => "L▶",
            LDown => "L▼",
            LLeft => "L◀",
            RUp => "R▲",
            RRight => "R▶",
            RDown => "R▼",
            RLeft => "R◀",
            Lb => "LB",
            Rb => "RB",
            Lt => "LT",
            Rt => "RT",
            L3 => "L3",
            R3 => "R3",
            Start => "☰",
            View => "⧉",
        }
    }

    /// The name of this button stands left of the controller (else right).
    pub fn left_side(self) -> bool {
        matches!(self, Lt | Lb | DUp | DRight | DDown | DLeft | LUp | LRight | LDown | LLeft | L3 | View)
    }

    /// The face buttons' colours: A green, B red, X blue, Y yellow (RGB).
    pub fn face_colour(self) -> Option<u32> {
        match self {
            A => Some(0x3fae4f),
            B => Some(0xd64b58),
            X => Some(0x4b84de),
            Y => Some(0xd8b83a),
            _ => None,
        }
    }

    /// Which account button this is (0-based), if any.
    pub fn account_slot(self) -> Option<usize> {
        ACCOUNT_BUTTONS.iter().position(|b| *b == self)
    }

    /// A movement in the list and on the keyboard: (rows, columns).
    fn nav(self) -> Option<(i32, i32)> {
        match self {
            DUp | LUp => Some((-1, 0)),
            DDown | LDown => Some((1, 0)),
            DLeft | LLeft => Some((0, -1)),
            DRight | LRight => Some((0, 1)),
            _ => None,
        }
    }
}

/// The centre of a button in the drawing ([`DRAWING`] coordinates): D-pad
/// top left, A/B/X/Y top right, both sticks below, View and Start in the
/// middle, LB/RB and LT/RT on top (PlayStation layout).
pub fn position(b: WpButton) -> (f32, f32) {
    match b {
        Lt => (445.0, 118.0),
        Lb => (445.0, 158.0),
        DUp => (440.0, 250.0),
        DRight => (478.0, 288.0),
        DDown => (440.0, 326.0),
        DLeft => (402.0, 288.0),
        LUp => (530.0, 366.0),
        LRight => (564.0, 400.0),
        LDown => (530.0, 434.0),
        LLeft => (496.0, 400.0),
        L3 => (530.0, 400.0),
        Rt => (755.0, 118.0),
        Rb => (755.0, 158.0),
        Y => (760.0, 248.0),
        B => (800.0, 288.0),
        A => (760.0, 328.0),
        X => (720.0, 288.0),
        RUp => (670.0, 366.0),
        RRight => (704.0, 400.0),
        RDown => (670.0, 434.0),
        RLeft => (636.0, 400.0),
        R3 => (670.0, 400.0),
        View => (565.0, 263.0),
        Start => (635.0, 263.0),
    }
}

/// The y of the names on one side, each as close to its button's y as it
/// can be without overlapping (`gap` apart, inside `lo..=hi`). The
/// prototype uses gap 46, 104..676, names at x 300 (left) and 900 (right).
pub fn spread_labels(ys: &[f32], gap: f32, lo: f32, hi: f32) -> Vec<f32> {
    let mut p = ys.to_vec();
    for i in 1..p.len() {
        p[i] = p[i].max(p[i - 1] + gap);
    }
    if let Some(last) = p.last_mut().filter(|l| **l > hi) {
        *last = hi;
        for i in (0..p.len() - 1).rev() {
            p[i] = p[i].min(p[i + 1] - gap);
        }
    }
    if let Some(first) = p.first_mut().filter(|f| **f < lo) {
        *first = lo;
        for i in 1..p.len() {
            p[i] = p[i].max(p[i - 1] + gap);
        }
    }
    p
}

/// A stick position (-1..1, y down) as one of its four direction buttons,
/// from [`super::STICK_THRESHOLD`] on. The game sends a press when this
/// changes to a new `Some`.
pub fn stick_button(left: bool, x: f32, y: f32) -> Option<WpButton> {
    let t = super::STICK_THRESHOLD;
    let (u, r, d, l) = if left { (LUp, LRight, LDown, LLeft) } else { (RUp, RRight, RDown, RLeft) };
    if x.abs() >= y.abs() && x.abs() >= t {
        Some(if x > 0.0 { r } else { l })
    } else if y.abs() >= t {
        Some(if y > 0.0 { d } else { u })
    } else {
        None
    }
}

/// The list's layout: columns and rows so that `n` entries fit a `w`×`h`
/// box without scrolling, each entry as large as possible (an entry is about
/// 4.6 times as wide as high, at most 78 high). Returns (columns, rows,
/// entry height). Tell the model the columns with [`WhoPlays::set_columns`].
pub fn fit_list(n: usize, w: f32, h: f32, gap: f32) -> (usize, usize, f32) {
    let n = n.max(1);
    let mut best = (1, n, 0.0f32, -1.0f32);
    for c in 1..=n {
        let r = n.div_ceil(c);
        let cw = (w - (c - 1) as f32 * gap) / c as f32;
        let rh = (h - (r - 1) as f32 * gap) / r as f32;
        let size = rh.min(cw / 4.6).min(78.0);
        if size > best.3 {
            best = (c, r, rh.min(78.0), size);
        }
    }
    (best.0, best.1, best.2)
}

/// An account of this device, in the order the accounts came (that order
/// gives out the buttons).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WpAccount {
    pub id: String,
    pub name: String,
}

/// What one input chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    Account(String),
    /// A guest; `None` = a new guest the game names ("Gast", "Gast 2").
    Guest(Option<String>),
}

/// One local input that can answer (keyboard/touch first, then controller 1, 2, …).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WpInput {
    /// Its stable key ([`warpzone_core::controllers::ControllerKey`]).
    pub key: String,
    /// "🎮2", "⌨".
    pub tag: String,
    /// A controller (or a handheld's built-in controls): it can be remapped.
    pub pad: bool,
    /// Who holds it now (at the start: the remembered assignment); pre-selected.
    pub current: Option<Pick>,
}

/// The two views; View switches everybody between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpView {
    Pad,
    List,
}

/// An entry of the list: the accounts, then what only the list has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListItem {
    Account(usize),
    NewAccount,
    Guest,
    LinkCode,
    NotPlaying,
    Remap,
}

/// What someone types on the shared keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeMode {
    NewAccount,
    LinkCode,
}

/// One typing input: its text and its cursor on the shared keyboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typing {
    pub mode: TypeMode,
    pub text: String,
    pub row: usize,
    pub col: usize,
}

/// A key of the shared keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpKey {
    Char(char),
    Backspace,
    Space,
    Done,
}

const KEY_ROWS: [&str; 4] = ["1234567890", "qwertzuiopü", "asdfghjklöä", "yxcvbnmß-.!"];

/// The shared keyboard's rows: digits, QWERTZ with umlauts, then ⌫, space, ✓ Done.
pub fn keyboard_rows() -> Vec<Vec<WpKey>> {
    let mut rows: Vec<Vec<WpKey>> = KEY_ROWS.iter().map(|r| r.chars().map(WpKey::Char).collect()).collect();
    rows.push(vec![WpKey::Backspace, WpKey::Space, WpKey::Done]);
    rows
}

/// What one input's chip in the strip on top says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputState {
    /// "tippt Namen …" / "tippt Link-Code …".
    Typing(TypeMode),
    /// "✓ Kim" (pressed here) or "Kim · bisher" (`pressed` false: pre-selected).
    Chosen { pick: Pick, pressed: bool },
    /// "spielt nicht mit".
    NotPlaying,
    /// "wählt noch …" (asked, nothing yet).
    Choosing,
}

/// Something for the game to toast; the model has already done its part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// "<account> ist zu <to> gewechselt · <from> hat niemanden".
    Moved { account: String, to: String, from: String },
    /// "<button> ist frei · ein neues Konto legst du unter ⧉ Liste an".
    ButtonFree(WpButton),
    /// "<name> gibt es schon · einfach in der Liste wählen".
    NameTaken(String),
    /// "Der Link-Code hat 6 Zeichen".
    LinkCodeShort,
    /// "<input> hat keine Knöpfe zum Zuordnen".
    NoButtons(String),
}

/// What the game does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpEvent {
    Notice(Notice),
    /// Create the account `name` on this device, then
    /// [`WhoPlays::add_account`] and [`WhoPlays::choose`] it for `input`.
    NewAccount {
        input: String,
        name: String,
    },
    /// Check the link code (from the phone's Warpzone app "Konto › Gerät
    /// verbinden"); when it is good, [`WhoPlays::add_account`] and
    /// [`WhoPlays::choose`] the account for `input`.
    LinkCode {
        input: String,
        code: String,
    },
    /// Remap this controller's buttons ([`super::remap`]), over the list.
    Remap {
        input: String,
    },
    /// Closed: seat these (in input order). `None` = does not play; a
    /// player who had that input keeps their figure, which waits.
    Started {
        picks: Vec<(String, Option<Pick>)>,
    },
}

/// The open "Who plays?".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhoPlays {
    inputs: Vec<WpInput>,
    ask: Vec<String>,
    accounts: Vec<WpAccount>,
    sel: BTreeMap<String, Option<Pick>>,
    pressed: BTreeSet<String>,
    view: WpView,
    cursor: BTreeMap<String, usize>,
    typing: BTreeMap<String, Typing>,
    columns: usize,
    countdown: Option<u32>,
    /// How long it waits once everybody chose ([`AUTO_CLOSE_MS`], or
    /// [`WhoPlays::set_auto_close_ms`]).
    #[serde(default = "auto_close_default")]
    auto_close: u32,
    closed: bool,
}

fn auto_close_default() -> u32 {
    AUTO_CLOSE_MS
}

impl WhoPlays {
    /// Open for these local inputs. `ask`: who must answer before it closes
    /// by itself (`None` = all, at the start; only the new one for a newly
    /// plugged controller). The others may still press.
    pub fn open(inputs: Vec<WpInput>, ask: Option<Vec<String>>, accounts: Vec<WpAccount>) -> WhoPlays {
        let ask = match ask {
            Some(a) => a.into_iter().filter(|k| inputs.iter().any(|i| &i.key == k)).collect(),
            None => inputs.iter().map(|i| i.key.clone()).collect(),
        };
        let sel = inputs.iter().map(|i| (i.key.clone(), i.current.clone())).collect();
        let cursor = inputs
            .iter()
            .enumerate()
            .map(|(k, i)| {
                let c = match &i.current {
                    Some(Pick::Account(id)) => accounts.iter().position(|a| &a.id == id),
                    _ => None,
                };
                (i.key.clone(), c.unwrap_or(k.min(accounts.len().saturating_sub(1))))
            })
            .collect();
        WhoPlays {
            inputs,
            ask,
            accounts,
            sel,
            pressed: BTreeSet::new(),
            view: WpView::Pad,
            cursor,
            typing: BTreeMap::new(),
            columns: 1,
            countdown: None,
            auto_close: AUTO_CLOSE_MS,
            closed: false,
        }
    }

    /// Wait this long once every asked input has chosen; 0 closes at the
    /// next [`WhoPlays::tick`] (the launcher, 2026-11-20: "sobald alle
    /// Controller einen Spieler ausgewählt haben, direkt das Overlay
    /// schließen" — View brings it back after a mistake).
    pub fn set_auto_close_ms(&mut self, ms: u32) {
        self.auto_close = ms;
    }

    pub fn inputs(&self) -> &[WpInput] {
        &self.inputs
    }
    pub fn accounts(&self) -> &[WpAccount] {
        &self.accounts
    }
    pub fn view(&self) -> WpView {
        self.view
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    /// Who must answer before it closes by itself.
    pub fn asked(&self) -> &[String] {
        &self.ask
    }
    /// The colour index of an input (its position; the prototype's colours
    /// are #38d6c4 #ff8a3d #b48cff #ffd54f #6fb6ff #ff6fae #7bd389 #e0e0e0).
    pub fn colour(&self, input: &str) -> usize {
        self.inputs.iter().position(|i| i.key == input).unwrap_or(0)
    }

    /// The account on a button (None: the button is dark, no name).
    pub fn account_on(&self, b: WpButton) -> Option<&WpAccount> {
        b.account_slot().and_then(|i| self.accounts.get(i))
    }
    /// The button of an account (None from account 23 on: list only).
    pub fn button_of(&self, account: &str) -> Option<WpButton> {
        self.accounts.iter().position(|a| a.id == account).and_then(|i| ACCOUNT_BUTTONS.get(i).copied())
    }

    /// What `input` chose (pre-selected or pressed).
    pub fn pick(&self, input: &str) -> Option<&Pick> {
        self.sel.get(input).and_then(|p| p.as_ref())
    }
    /// Whether `input` pressed something itself (a solid mark; a dashed one = "bisher").
    pub fn pressed(&self, input: &str) -> bool {
        self.pressed.contains(input)
    }
    /// The inputs whose choice is this account (its marks at the name and the rings on its button).
    pub fn chosen_by(&self, account: &str) -> Vec<&str> {
        self.inputs.iter().filter(|i| matches!(self.pick(&i.key), Some(Pick::Account(a)) if a == account)).map(|i| i.key.as_str()).collect()
    }
    /// The inputs that chose to play as a guest (their marks at "Als Gast spielen").
    pub fn guests(&self) -> Vec<&str> {
        self.inputs.iter().filter(|i| matches!(self.pick(&i.key), Some(Pick::Guest(_)))).map(|i| i.key.as_str()).collect()
    }

    /// The chip in the strip on top.
    pub fn state(&self, input: &str) -> InputState {
        if let Some(t) = self.typing.get(input) {
            return InputState::Typing(t.mode);
        }
        match self.pick(input) {
            Some(p) => InputState::Chosen { pick: p.clone(), pressed: self.pressed(input) },
            None if self.pressed(input) || !self.ask.iter().any(|k| k == input) => InputState::NotPlaying,
            None => InputState::Choosing,
        }
    }

    /// The list's entries.
    pub fn list(&self) -> Vec<ListItem> {
        let mut v: Vec<ListItem> = (0..self.accounts.len()).map(ListItem::Account).collect();
        v.extend([ListItem::NewAccount, ListItem::Guest, ListItem::LinkCode, ListItem::NotPlaying, ListItem::Remap]);
        v
    }
    /// The list entry an input's cursor is on (no cursor while it types).
    pub fn cursor(&self, input: &str) -> Option<usize> {
        if self.typing.contains_key(input) {
            return None;
        }
        self.cursor.get(input).copied()
    }
    /// The list's columns as the game laid it out ([`fit_list`]); ▲▼ move by this.
    pub fn set_columns(&mut self, c: usize) {
        self.columns = c.max(1);
    }

    /// The typing inputs, in input order.
    pub fn typing(&self) -> Vec<(&str, &Typing)> {
        self.inputs.iter().filter_map(|i| self.typing.get(&i.key).map(|t| (i.key.as_str(), t))).collect()
    }

    /// Milliseconds until it closes by itself ("los in 3 …"), if counting.
    pub fn countdown(&self) -> Option<u32> {
        self.countdown
    }

    /// An account came (a new one, a linked one): it gets the next free button.
    pub fn add_account(&mut self, a: WpAccount) {
        if !self.accounts.iter().any(|x| x.id == a.id) {
            self.accounts.push(a);
        }
    }

    /// The game chose for an input (after [`WpEvent::NewAccount`] or a good
    /// [`WpEvent::LinkCode`]); a click or tap on a name does the same.
    pub fn choose(&mut self, input: &str, pick: Option<Pick>, out: &mut Vec<WpEvent>) {
        if !self.inputs.iter().any(|i| i.key == input) {
            return;
        }
        self.typing.remove(input);
        self.select(input, pick, out);
        self.check();
    }

    /// An account another input had moves here; that one has nobody again
    /// and must choose again (2026-11-22: a remembered account taken by the
    /// first controller counted as the second one's answer, and "Who
    /// plays?" closed before the second had pressed anything).
    fn select(&mut self, input: &str, pick: Option<Pick>, out: &mut Vec<WpEvent>) {
        let mut pick = pick;
        if let Some(Pick::Account(acc)) = &pick {
            let others: Vec<String> =
                self.inputs.iter().map(|i| i.key.clone()).filter(|k| k != input && matches!(self.pick(k), Some(Pick::Account(a)) if a == acc)).collect();
            for o in others {
                self.sel.insert(o.clone(), None);
                self.pressed.remove(&o);
                let name = self.accounts.iter().find(|a| &a.id == acc).map(|a| a.name.clone()).unwrap_or_default();
                out.push(WpEvent::Notice(Notice::Moved { account: name, to: self.tag(input), from: self.tag(&o) }));
            }
        }
        // Guest again on a guest keeps that guest's name.
        if let (Some(Pick::Guest(None)), Some(Pick::Guest(Some(n)))) = (&pick, self.pick(input)) {
            pick = Some(Pick::Guest(Some(n.clone())));
        }
        self.sel.insert(input.to_string(), pick);
        self.pressed.insert(input.to_string());
    }

    fn tag(&self, input: &str) -> String {
        self.inputs.iter().find(|i| i.key == input).map(|i| i.tag.clone()).unwrap_or_default()
    }

    /// Restart the wait (3 s by default) whenever something happened; stop it while anybody types.
    fn check(&mut self) {
        self.countdown = None;
        if !self.ask.is_empty() && self.ask.iter().all(|k| self.pressed.contains(k)) && self.typing.is_empty() {
            self.countdown = Some(self.auto_close);
        }
    }

    /// Time passed. Closing by itself yields [`WpEvent::Started`].
    pub fn tick(&mut self, ms: u32) -> Vec<WpEvent> {
        let mut out = Vec::new();
        if self.closed {
            return out;
        }
        if let Some(c) = self.countdown {
            if c <= ms {
                self.start(&mut out);
            } else {
                self.countdown = Some(c - ms);
            }
        }
        out
    }

    /// Start now with what is chosen; whoever chose nothing does not play.
    pub fn start(&mut self, out: &mut Vec<WpEvent>) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.countdown = None;
        let picks = self.inputs.iter().map(|i| (i.key.clone(), self.pick(&i.key).cloned())).collect();
        out.push(WpEvent::Started { picks });
    }

    /// One button from one local input (a click or tap on a button of the
    /// drawing acts as the input that last did something there).
    pub fn press(&mut self, input: &str, b: WpButton) -> Vec<WpEvent> {
        let mut out = Vec::new();
        if self.closed || !self.inputs.iter().any(|i| i.key == input) {
            return out;
        }
        if b == View {
            self.view = if self.view == WpView::Pad { WpView::List } else { WpView::Pad };
            return out;
        }
        if self.view == WpView::List && self.typing.contains_key(input) {
            self.type_key(input, b, &mut out);
            self.check();
            return out;
        }
        if b == Start {
            self.start(&mut out);
            return out;
        }
        match self.view {
            WpView::Pad => {
                let Some(slot) = b.account_slot() else { return out };
                let Some(a) = self.accounts.get(slot) else {
                    out.push(WpEvent::Notice(Notice::ButtonFree(b)));
                    return out;
                };
                let id = a.id.clone();
                self.typing.remove(input);
                self.select(input, Some(Pick::Account(id)), &mut out);
            }
            WpView::List => {
                let items = self.list();
                let n = items.len();
                let c = self.columns.min(n).max(1);
                let j = self.cursor.get(input).copied().unwrap_or(0).min(n - 1);
                if let Some((dr, dc)) = b.nav() {
                    let nj = if dc < 0 {
                        if j % c == 0 {
                            return out;
                        }
                        j - 1
                    } else if dc > 0 {
                        if j % c == c - 1 || j == n - 1 {
                            return out;
                        }
                        j + 1
                    } else if dr < 0 {
                        if j < c {
                            return out;
                        }
                        j - c
                    } else if j + c < n {
                        j + c
                    } else if (n - 1) / c > j / c {
                        n - 1
                    } else {
                        return out;
                    };
                    self.cursor.insert(input.to_string(), nj);
                    return out;
                }
                if b != A {
                    return out;
                }
                match &items[j] {
                    ListItem::Account(i) => {
                        let id = self.accounts[*i].id.clone();
                        self.select(input, Some(Pick::Account(id)), &mut out);
                    }
                    ListItem::Guest => self.select(input, Some(Pick::Guest(None)), &mut out),
                    ListItem::NotPlaying => {
                        self.sel.insert(input.to_string(), None);
                        self.pressed.insert(input.to_string());
                    }
                    ListItem::NewAccount => {
                        self.typing.insert(input.to_string(), Typing { mode: TypeMode::NewAccount, text: String::new(), row: 1, col: 0 });
                    }
                    ListItem::LinkCode => {
                        self.typing.insert(input.to_string(), Typing { mode: TypeMode::LinkCode, text: String::new(), row: 0, col: 0 });
                    }
                    ListItem::Remap => {
                        if self.inputs.iter().any(|i| i.key == input && i.pad) {
                            out.push(WpEvent::Remap { input: input.to_string() });
                        } else {
                            out.push(WpEvent::Notice(Notice::NoButtons(self.tag(input))));
                        }
                        return out;
                    }
                }
            }
        }
        self.check();
        out
    }

    /// The shared keyboard: A types, X deletes, Y space, B cancels, Start done.
    fn type_key(&mut self, input: &str, b: WpButton, out: &mut Vec<WpEvent>) {
        let rows = keyboard_rows();
        let Some(t) = self.typing.get_mut(input) else { return };
        if let Some((dr, dc)) = b.nav() {
            let n = rows.len() as i32;
            t.row = ((t.row as i32 + dr + n) % n) as usize;
            let w = rows[t.row].len() as i32;
            t.col = if dr != 0 { t.col.min(w as usize - 1) } else { ((t.col as i32 + dc + w) % w) as usize };
            return;
        }
        match b {
            A => match rows[t.row][t.col.min(rows[t.row].len() - 1)] {
                WpKey::Backspace => {
                    t.text.pop();
                }
                WpKey::Space => self.type_char(input, ' ', out),
                WpKey::Done => self.type_done(input, out),
                WpKey::Char(ch) => self.type_char(input, ch, out),
            },
            X => {
                t.text.pop();
            }
            Y => self.type_char(input, ' ', out),
            B => {
                self.typing.remove(input);
            }
            Start => self.type_done(input, out),
            _ => {}
        }
    }

    /// Typed on a real keyboard (or tapped on the drawn keys).
    pub fn type_char(&mut self, input: &str, ch: char, out: &mut Vec<WpEvent>) {
        let Some(t) = self.typing.get_mut(input) else { return };
        match t.mode {
            TypeMode::LinkCode => {
                let ch = ch.to_ascii_uppercase();
                if !ch.is_ascii_alphanumeric() {
                    return;
                }
                t.text.push(ch);
                if t.text.len() >= LINK_LEN {
                    let code = std::mem::take(&mut t.text);
                    self.typing.remove(input);
                    out.push(WpEvent::LinkCode { input: input.to_string(), code });
                }
            }
            TypeMode::NewAccount => {
                if t.text.chars().count() >= NAME_MAX || ch == ' ' && (t.text.is_empty() || t.text.ends_with(' ')) {
                    return;
                }
                if t.text.is_empty() {
                    t.text.extend(ch.to_uppercase());
                } else {
                    t.text.extend(ch.to_lowercase());
                }
            }
        }
    }

    /// Delete one character of what `input` types.
    pub fn backspace(&mut self, input: &str) {
        if let Some(t) = self.typing.get_mut(input) {
            t.text.pop();
        }
    }

    /// "✓ Fertig" for `input`.
    pub fn type_done(&mut self, input: &str, out: &mut Vec<WpEvent>) {
        let Some(t) = self.typing.get(input) else { return };
        match t.mode {
            TypeMode::LinkCode => out.push(WpEvent::Notice(Notice::LinkCodeShort)),
            TypeMode::NewAccount => {
                let v = t.text.trim().to_string();
                if v.is_empty() {
                    self.typing.remove(input);
                } else if self.accounts.iter().any(|a| a.name.to_lowercase() == v.to_lowercase()) {
                    out.push(WpEvent::Notice(Notice::NameTaken(v)));
                } else {
                    self.typing.remove(input);
                    out.push(WpEvent::NewAccount { input: input.to_string(), name: v });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acc(n: usize) -> Vec<WpAccount> {
        (0..n).map(|i| WpAccount { id: format!("a{i}"), name: format!("N{i}") }).collect()
    }
    fn pad(k: &str, cur: Option<&str>) -> WpInput {
        WpInput { key: k.into(), tag: k.into(), pad: true, current: cur.map(|c| Pick::Account(c.into())) }
    }

    #[test]
    fn every_button_but_start_and_view_is_an_account_in_order() {
        assert_eq!(ACCOUNT_BUTTONS.len(), 22);
        assert!(!ACCOUNT_BUTTONS.contains(&Start) && !ACCOUNT_BUTTONS.contains(&View));
        let w = WhoPlays::open(vec![pad("p1", None)], None, acc(23));
        assert_eq!(w.account_on(A).unwrap().id, "a0");
        assert_eq!(w.account_on(DUp).unwrap().id, "a4");
        assert_eq!(w.account_on(LLeft).unwrap().id, "a11");
        assert_eq!(w.account_on(R3).unwrap().id, "a21");
        assert_eq!(w.button_of("a22"), None, "23rd: list only");
    }

    #[test]
    fn pressing_chooses_moves_accounts_and_closes_3s_after_all_pressed() {
        let mut w = WhoPlays::open(vec![pad("p1", Some("a1")), pad("p2", None)], None, acc(4));
        assert_eq!(w.state("p1"), InputState::Chosen { pick: Pick::Account("a1".into()), pressed: false });
        assert_eq!(w.state("p2"), InputState::Choosing);
        w.press("p1", A);
        assert_eq!(w.countdown(), None, "p2 has not pressed");
        let ev = w.press("p2", A);
        assert!(matches!(&ev[0], WpEvent::Notice(Notice::Moved { .. })));
        assert_eq!(w.pick("p1"), None);
        assert_eq!(w.chosen_by("a0"), ["p2"]);
        // p1 lost its account: it chooses again before anything closes.
        assert_eq!(w.state("p1"), InputState::Choosing);
        assert_eq!(w.countdown(), None);
        w.press("p1", B);
        assert_eq!(w.countdown(), Some(AUTO_CLOSE_MS));
        assert!(w.tick(2000).is_empty());
        w.press("p1", B); // a press restarts the 3 s
        assert!(w.tick(2500).is_empty());
        let ev = w.tick(600);
        assert_eq!(ev, [WpEvent::Started { picks: vec![("p1".into(), Some(Pick::Account("a1".into()))), ("p2".into(), Some(Pick::Account("a0".into())))] }]);
        assert!(w.is_closed());
    }

    #[test]
    fn taking_a_pre_selected_account_is_not_the_other_ones_answer() {
        // 2026-11-22: two controllers at the start, the second had a0 from
        // last time; the first pressed a0 and it closed at once.
        let mut w = WhoPlays::open(vec![pad("p1", None), pad("p2", Some("a0"))], None, acc(2));
        w.set_auto_close_ms(0);
        w.press("p1", A);
        assert_eq!(w.state("p2"), InputState::Choosing);
        assert!(w.tick(16).is_empty() && !w.is_closed());
        w.press("p2", B);
        assert_eq!(w.tick(16).len(), 1);
    }

    #[test]
    fn start_goes_at_once_and_no_choice_does_not_play() {
        let mut w = WhoPlays::open(vec![pad("p1", Some("a0")), pad("p2", None)], None, acc(2));
        let ev = w.press("p2", Start);
        assert_eq!(ev, [WpEvent::Started { picks: vec![("p1".into(), Some(Pick::Account("a0".into()))), ("p2".into(), None)] }]);
    }

    #[test]
    fn a_free_button_says_so_and_only_the_asked_count_for_closing() {
        let mut w = WhoPlays::open(vec![pad("p1", Some("a0")), pad("p2", None)], Some(vec!["p2".into()]), acc(2));
        assert_eq!(w.press("p2", X), [WpEvent::Notice(Notice::ButtonFree(X))]);
        assert_eq!(w.state("p1"), InputState::Chosen { pick: Pick::Account("a0".into()), pressed: false });
        w.press("p2", B);
        assert_eq!(w.countdown(), Some(AUTO_CLOSE_MS), "only the new controller is asked");
    }

    #[test]
    fn the_list_has_cursors_guest_not_playing_and_typing_stops_the_clock() {
        let mut w = WhoPlays::open(vec![pad("p1", None), WpInput { key: "kb".into(), tag: "⌨".into(), pad: false, current: None }], None, acc(3));
        w.press("kb", View);
        assert_eq!(w.view(), WpView::List);
        w.set_columns(2);
        assert_eq!(w.list().len(), 8);
        assert_eq!(w.cursor("p1"), Some(0));
        assert_eq!(w.cursor("kb"), Some(1));
        w.press("p1", DDown);
        w.press("p1", LDown);
        assert_eq!(w.cursor("p1"), Some(4)); // Guest
        w.press("p1", A);
        assert_eq!(w.pick("p1"), Some(&Pick::Guest(None)));
        // kb: to "Remap" (7) → no buttons; to "New account" (3) and type.
        for _ in 0..3 {
            w.press("kb", DDown);
        }
        assert_eq!(w.cursor("kb"), Some(7));
        assert_eq!(w.press("kb", A), [WpEvent::Notice(Notice::NoButtons("⌨".into()))]);
        w.press("kb", DUp);
        w.press("kb", DUp);
        assert_eq!(w.cursor("kb"), Some(3));
        w.press("kb", A);
        assert_eq!(w.state("kb"), InputState::Typing(TypeMode::NewAccount));
        assert_eq!(w.countdown(), None, "nobody closes while someone types");
        let mut out = vec![];
        for c in "kIM".chars() {
            w.type_char("kb", c, &mut out);
        }
        w.type_char("kb", ' ', &mut out);
        w.type_char("kb", 'x', &mut out);
        w.press("kb", X);
        w.press("kb", X);
        assert_eq!(w.typing()[0].1.text, "Kim");
        assert_eq!(w.press("kb", Start), [WpEvent::NewAccount { input: "kb".into(), name: "Kim".into() }]);
        w.add_account(WpAccount { id: "a3".into(), name: "Kim".into() });
        w.choose("kb", Some(Pick::Account("a3".into())), &mut out);
        assert_eq!(w.button_of("a3"), Some(Y), "the next free button");
        assert_eq!(w.countdown(), Some(AUTO_CLOSE_MS));
    }

    #[test]
    fn a_link_code_is_sent_when_complete_and_names_must_be_new() {
        let mut w = WhoPlays::open(vec![pad("p1", None)], None, acc(1));
        w.press("p1", View);
        w.set_columns(1);
        w.press("p1", DDown);
        w.press("p1", DDown);
        w.press("p1", DDown); // link code
        w.press("p1", A);
        let mut out = vec![];
        for c in "ab-c12xyz".chars() {
            w.type_char("p1", c, &mut out);
        }
        assert_eq!(out, [WpEvent::LinkCode { input: "p1".into(), code: "ABC12XYZ".into() }]);
        w.press("p1", DUp);
        w.press("p1", DUp); // new account
        w.press("p1", A);
        let mut out = vec![];
        w.type_char("p1", 'n', &mut out);
        w.type_char("p1", '0', &mut out);
        w.type_done("p1", &mut out);
        assert_eq!(out, [WpEvent::Notice(Notice::NameTaken("N0".into()))]);
        w.press("p1", B);
        assert_eq!(w.state("p1"), InputState::Choosing);
    }

    #[test]
    fn the_shared_keyboard_moves_and_types() {
        let mut w = WhoPlays::open(vec![pad("p1", None)], None, acc(0));
        w.press("p1", View);
        w.press("p1", A); // New account is entry 0 without accounts
        w.press("p1", A); // q
        w.press("p1", DRight);
        w.press("p1", A); // w
        w.press("p1", Y);
        w.press("p1", DDown);
        w.press("p1", DDown);
        w.press("p1", DDown); // bottom row, col 1 = space
        w.press("p1", DLeft); // ⌫
        w.press("p1", A);
        assert_eq!(w.typing()[0].1.text, "Qw");
    }

    #[test]
    fn helpers_fit_spread_and_sticks() {
        let (c, r, _) = fit_list(27, 1200.0, 600.0, 8.0);
        assert!(c * r >= 27);
        assert_eq!(spread_labels(&[100.0, 110.0, 690.0], 46.0, 104.0, 676.0), [104.0, 150.0, 676.0]);
        assert_eq!(stick_button(true, 0.0, -0.9), Some(LUp));
        assert_eq!(stick_button(false, 0.7, 0.1), Some(RRight));
        assert_eq!(stick_button(false, 0.3, 0.1), None);
    }

    #[test]
    fn with_no_wait_it_closes_at_the_last_choice() {
        let mut w = WhoPlays::open(
            vec![WpInput { key: "p1".into(), tag: "1".into(), pad: true, current: None }, WpInput { key: "p2".into(), tag: "2".into(), pad: true, current: None }],
            None,
            vec![WpAccount { id: "a".into(), name: "A".into() }, WpAccount { id: "b".into(), name: "B".into() }],
        );
        w.set_auto_close_ms(0);
        w.choose("p1", Some(Pick::Account("a".into())), &mut Vec::new());
        assert!(w.tick(0).is_empty(), "p2 has not chosen");
        w.choose("p2", Some(Pick::Account("b".into())), &mut Vec::new());
        assert!(matches!(w.tick(0).as_slice(), [WpEvent::Started { .. }]));
    }
}
