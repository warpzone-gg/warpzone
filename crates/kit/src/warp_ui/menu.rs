//! The whole warp menu as one model: [`WarpUi`] (docs/warp-menu.md).
//!
//! ```text
//!  game ──input(from, intent)/click(target)/tick(ms)──▶ WarpUi ──view()──▶ game draws
//!       ◀───────────── drain_events(): UiEvent ─────────────
//!  game ──set_seats/set_inputs/set_saves/set_switch/options.apply──▶ WarpUi
//! ```
//!
//! The menu never changes the match itself: every change leaves as a
//! [`UiEvent`] — seat commands and option changes to route through the
//! game's network channel and apply at once, autosaves to make before what
//! follows, warps, loads. The game feeds the results back (`set_seats`,
//! `options.apply`, `set_saves`, ...) and draws [`WarpUi::view`].

use super::Intent;
use super::cards::{self, CardEvent, CardRow, Cards, CursorState, FigureOption, Sub};
use super::keyboard::{OskResult, TextKeyboard};
use super::main_account::Switch;
use super::options::{Effective, MapDebounce, Node, OptionChange, OptionState, OptionTree};
use super::remap::{Remap, RemapEvent};
use super::roster::{self, AccountChoice, Action, Cell, Dialog, Group, Input};
use super::saves::{AutoReason, SaveEntry};
use super::switch::SwitchList;
use crate::seats::{Control, MachineId, PlayerId, SeatCommand, SeatId, Seats, SeatsConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The four tabs, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Players,
    Mode,
    Saves,
    Switch,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Players, Tab::Mode, Tab::Saves, Tab::Switch];
    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
    pub fn title(self) -> String {
        crate::i18n::text(match self {
            Tab::Players => "wz-ui-tab-players",
            Tab::Mode => "wz-ui-tab-mode",
            Tab::Saves => "wz-ui-tab-saves",
            Tab::Switch => "wz-ui-tab-switch",
        })
    }
}

/// Where the last input came from. Controller glyphs show only while it was a
/// controller (rule 2); a real click or tap hides them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Pad,
    Keyboard,
    Pointer,
}

/// The footer, the same in every game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Footer {
    /// ▶ Weiterspielen (START), highlighted.
    Resume,
    /// ↻ Neu starten (X), asks first.
    Restart,
    /// ⌂ Hauptmenü (Y), asks first.
    MainMenu,
    /// ⏻ Spiel beenden (View), red, asks first.
    Quit,
}

/// A selectable (or shown) part of a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum CellKind {
    // Players
    AddPlayer,
    AddAi,
    EditFigures,
    Invite,
    Chain { cell: Cell },
    FreeSlots,
    // Mode
    Up,
    Value { option: String },
    Submenu { id: String },
    AiCount,
    AiAll,
    // Saves
    NameField,
    SaveNow,
    Load { save: String },
    Rename { save: String },
    Delete { save: String },
    // Switch
    Cover { game: String },
    HiddenToggle,
    HiddenCover { game: String },
}

impl CellKind {
    fn selectable(&self) -> bool {
        match self {
            CellKind::Chain { cell } => cell.selectable(),
            CellKind::HiddenCover { .. } => false,
            _ => true,
        }
    }
}

/// What the game draws for a cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellView {
    #[serde(flatten)]
    pub kind: CellKind,
    pub label: String,
    /// The second line / the value / the badges.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    pub enabled: bool,
    /// The cursor is here (draw it only when [`View::show_focus`]).
    pub focused: bool,
    /// A missing link of the chain, drawn dashed (§4).
    #[serde(default)]
    pub dashed: bool,
}

/// A row of the open tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowView {
    pub key: String,
    pub cells: Vec<CellView>,
    /// A submenu row: its own colour bar, ☰ before the name and "Untermenü ›"
    /// on the right — never like an option with a missing ‹ (2026-11-16).
    #[serde(default)]
    pub submenu: bool,
    /// A section heading shown above this row ("Zuletzt mit genau euch gespielt").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub heading: String,
    /// One line of help while the row is focused.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
    /// Chain groups: the group this line belongs to (for borders) and its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabView {
    pub tab: Tab,
    pub title: String,
    /// The mini summary under the title (dropped when there is little height).
    pub summary: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FooterView {
    pub action: Footer,
    pub label: String,
    /// The glyph name to show in controller mode.
    pub glyph: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogView {
    pub title: String,
    pub text: String,
    pub table: Vec<[String; 3]>,
    pub choices: Vec<roster::Choice>,
    pub selected: usize,
    /// The cancel button (mouse and touch only; B cancels).
    pub cancel: String,
}

/// A value list (§3 "Werteliste"): the option's name, every value, the current one ✓.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListView {
    pub title: String,
    /// (label, taken: pale "vergeben", current ✓).
    pub items: Vec<(String, bool, bool)>,
    pub selected: usize,
    pub cancel: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardView {
    pub text: String,
    pub rows: Vec<Vec<super::keyboard::OskKey>>,
    pub cursor: (usize, usize),
    pub upper: bool,
}

/// One row of a figure card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRowView {
    pub row: CardRow,
    pub label: String,
    pub value: String,
    /// Inside a submenu (indented).
    pub depth: u8,
    /// A submenu row: open (▾) or folded (›).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
    /// "eigener Wert" on a rule row.
    #[serde(default)]
    pub own: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorView {
    pub controller: String,
    /// The player's name; drawn with a controller icon and [`CursorView::number`] ("🎮2 Kim").
    pub label: String,
    /// The controller's number at this device (1, 2, …).
    pub number: usize,
    pub player: PlayerId,
    pub seat: SeatId,
    /// Index into the card's rows.
    pub row: usize,
    pub state: CursorState,
    /// The inline value list under the row: items and the highlighted one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<ListView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
    pub seat: SeatId,
    /// The figure's name and who controls it.
    pub title: String,
    pub controller: String,
    pub rows: Vec<CardRowView>,
    /// "🌐 Kim stellt an Kims Handy ein".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remote: String,
    /// Every cursor on it is done: draw it paler.
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardsView {
    pub cards: Vec<CardView>,
    pub cursors: Vec<CursorView>,
    /// "‹ Übersicht".
    pub back: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemapView {
    pub input: String,
    pub phase: super::remap::Phase,
    /// The glyph of the function asked for.
    pub glyph: String,
    pub left_ms: u32,
    pub changes: BTreeMap<String, String>,
    pub note: String,
}

/// Everything to draw. Serialisable: C games get it as JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub open: bool,
    /// Empty while the figure cards are open (they take the whole menu).
    pub tabs: Vec<TabView>,
    pub tab: Tab,
    /// "Spielmodus › Mods › Zeitlupe bei Treffer"; empty at the top.
    pub path: Vec<String>,
    pub rows: Vec<RowView>,
    pub show_focus: bool,
    /// The hint line, controller mode only: (glyph name, text).
    pub hints: Vec<(String, String)>,
    /// Empty while the figure cards are open.
    pub footer: Vec<FooterView>,
    pub dialog: Option<DialogView>,
    pub list: Option<ListView>,
    pub keyboard: Option<KeyboardView>,
    pub cards: Option<CardsView>,
    pub remap: Option<RemapView>,
    pub toast: Option<String>,
}

/// What the game does now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiEvent {
    /// Hide the menu here. (The `CloseMenu` seat command comes with it.)
    Resume,
    /// Route through the network channel, apply at the same frame everywhere.
    Seat(SeatCommand),
    /// Route and apply at once (mid-game); then `ui.options.apply(&change)`.
    Option(OptionChange),
    /// A figure option changed; route and apply. The game stores it in the
    /// account of the figure's player when it is their own figure.
    Figure {
        seat: SeatId,
        id: String,
        value: String,
    },
    /// Save now (automatically, with this reason) — before the next event.
    Autosave(AutoReason),
    /// Carry the match over to the new map (§6): buildings in their old
    /// layout, units, money, upgrades; wins and abilities in arena games. The
    /// game toasts what it took along ([`WarpUi::toast`]).
    MapChange {
        option: String,
        value: String,
    },
    /// New match, same players and settings.
    Restart,
    /// The game's own main menu.
    MainMenu,
    /// Close the game, back to the launcher.
    Quit,
    /// Save by hand (`None`: the automatic name).
    Save {
        name: Option<String>,
    },
    Load {
        save: String,
    },
    Rename {
        save: String,
        name: String,
    },
    Delete {
        save: String,
    },
    /// Warp the round to this game (autosaved just before).
    Warp {
        game: String,
    },
    /// A Players-tab action the game carries out (assign an input, new
    /// account, link code, a figure from the account, switch the main
    /// account, invite).
    Action(Action),
    /// Remove a figure (the menu asked first when it was a player's last).
    RemoveSeat {
        seat: SeatId,
    },
    /// Store a confirmed remapping for this input on this device
    /// ([`warpzone_core::controllers::Controllers::set_remap`]) and use it.
    Remapped {
        input: String,
        remap: BTreeMap<String, String>,
    },
}

/// What the game tells the menu once, at start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    /// The game's id (for the switch list and saves).
    pub game: String,
    pub tree: OptionTree,
    pub figure_options: Vec<FigureOption>,
    /// The AI levels' names ("Leicht", "Normal", "Schwer", "Gnadenlos");
    /// empty: the game has no AI (no "＋ KI", no AI submenu).
    #[serde(default)]
    pub ai_levels: Vec<String>,
    /// What the main account holds in this game ("Kampagne", "Bestzeiten").
    #[serde(default)]
    pub main_account_holds: Vec<String>,
    /// This machine.
    #[serde(default)]
    pub machine: MachineId,
}

/// Display data of a figure the game owns: its name ("Orange", "Sowjets")
/// and values for the card header (wins, money, lives ...).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FigureInfo {
    pub name: String,
    #[serde(default)]
    pub stats: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Confirm {
    Restart,
    MainMenu,
    Quit,
    Load(String),
    Delete(String),
    RemoveSeat(SeatId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DialogKind {
    Roster,
    Confirm(Confirm),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ListTarget {
    Option(String),
    AiCount,
    AiAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ValueList {
    target: ListTarget,
    title: String,
    /// (id, label, taken)
    items: Vec<(String, String, bool)>,
    current: usize,
    selected: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TextTarget {
    SaveName,
    Rename(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Focus {
    key: String,
    index: usize,
    cell: usize,
}

struct Row {
    key: String,
    cells: Vec<CellKind>,
    submenu: bool,
    heading: String,
    group: Option<usize>,
}

/// How long a toast stays.
pub const TOAST_MS: u32 = 3000;

/// The warp menu.
pub struct WarpUi {
    pub setup: Setup,
    /// The match's option values and per-figure values: apply every
    /// [`OptionChange`] here when the game applies it.
    pub options: OptionState,
    /// Each figure's values of [`Setup::figure_options`].
    pub figure_values: BTreeMap<SeatId, BTreeMap<String, String>>,
    seats: Seats,
    inputs: Vec<Input>,
    accounts: Vec<AccountChoice>,
    main: Option<PlayerId>,
    figures: BTreeMap<SeatId, FigureInfo>,
    saves: Vec<SaveEntry>,
    switch: SwitchList,
    switch_columns: usize,
    hidden_open: bool,
    open: bool,
    me: Option<PlayerId>,
    tab: Tab,
    focus: BTreeMap<Tab, Focus>,
    path: Vec<String>,
    dialog: Option<(DialogKind, Dialog, usize)>,
    list: Option<ValueList>,
    keyboard: Option<(TextTarget, TextKeyboard)>,
    save_name: String,
    cards: Option<Cards>,
    remap: Option<(String, Remap, String)>,
    map: MapDebounce,
    source: Source,
    toast: Option<(String, u32)>,
    events: Vec<UiEvent>,
}

fn t(id: &str) -> String {
    crate::i18n::text(id)
}
fn tn(id: &str, args: &[(&str, usize)]) -> String {
    let a: Vec<(&str, crate::i18n::Arg)> = args.iter().map(|(k, v)| (*k, crate::i18n::Arg::from(*v as u32))).collect();
    crate::i18n::format(id, &a)
}
fn tf(id: &str, args: &[(&str, &str)]) -> String {
    let a: Vec<(&str, crate::i18n::Arg)> = args.iter().map(|(k, v)| (*k, crate::i18n::Arg::from(*v))).collect();
    crate::i18n::format(id, &a)
}

impl WarpUi {
    pub fn new(setup: Setup) -> WarpUi {
        WarpUi {
            setup,
            options: OptionState::default(),
            figure_values: BTreeMap::new(),
            seats: Seats::new(SeatsConfig::default()),
            inputs: Vec::new(),
            accounts: Vec::new(),
            main: None,
            figures: BTreeMap::new(),
            saves: Vec::new(),
            switch: SwitchList::default(),
            switch_columns: 4,
            hidden_open: false,
            open: false,
            me: None,
            tab: Tab::Players,
            focus: BTreeMap::new(),
            path: Vec::new(),
            dialog: None,
            list: None,
            keyboard: None,
            save_name: String::new(),
            cards: None,
            remap: None,
            map: MapDebounce::default(),
            source: Source::Pad,
            toast: None,
            events: Vec::new(),
        }
    }

    // ------------------------------------------------------------ feeding

    /// The seat model as it is now (after every applied command).
    pub fn set_seats(&mut self, seats: &Seats) {
        self.seats = Seats::from_state(seats.snapshot());
        let removed: Vec<SeatId> = self.figure_values.keys().copied().filter(|s| seats.seat(*s).is_none()).collect();
        if let Some(c) = &mut self.cards {
            let ctx = cards::Ctx {
                seats: &self.seats,
                figure_options: &self.setup.figure_options,
                figure_values: &self.figure_values,
                tree: &self.setup.tree,
                values: &self.options.values,
                overrides: &self.options.overrides,
                ai_levels: self.setup.ai_levels.len(),
            };
            for s in &removed {
                c.seat_removed(&ctx, *s);
            }
        }
        for s in removed {
            self.figure_values.remove(&s);
            self.options.overrides.remove_seat(s);
        }
    }

    /// Every input of every device of the round.
    pub fn set_inputs(&mut self, inputs: Vec<Input>) {
        self.inputs = inputs;
    }

    /// This device's accounts, for "Wer spielt?".
    pub fn set_accounts(&mut self, accounts: Vec<AccountChoice>) {
        self.accounts = accounts;
    }

    /// The player who is the main account ("★ Hauptkonto · Spielstand").
    pub fn set_main(&mut self, player: Option<PlayerId>) {
        self.main = player;
    }

    /// Names and header values of the figures.
    pub fn set_figures(&mut self, figures: BTreeMap<SeatId, FigureInfo>) {
        self.figures = figures;
    }

    /// The save list (newest first, [`super::saves::SaveIndex::list`]).
    pub fn set_saves(&mut self, saves: Vec<SaveEntry>) {
        self.saves = saves;
    }

    /// The switch list ([`super::switch::switch_list`]) and how many covers
    /// the game fits in a row.
    pub fn set_switch(&mut self, list: SwitchList, columns: usize) {
        self.switch = list;
        self.switch_columns = columns.max(1);
    }

    /// Show a short message ("Neue Karte: … · Basis, Einheiten, Geld und
    /// Upgrades mitgenommen · alter Stand gespeichert").
    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), 0));
    }

    /// Figures set up at another device right now (online).
    pub fn set_remote_editing(&mut self, remote: BTreeMap<SeatId, String>) {
        if let Some(c) = &mut self.cards {
            c.remote = remote;
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The figure cards are open (tab bar and footer hidden; every
    /// controller drives its own cursor: pass each one's id to [`WarpUi::input`]).
    pub fn cards_open(&self) -> bool {
        self.cards.is_some()
    }

    /// Open the menu (START in the game, or a controller plugged in/out: then
    /// `tab = Some(Tab::Players)`). `player`: who opened it. Emits the pause.
    pub fn open(&mut self, player: Option<PlayerId>, tab: Option<Tab>) {
        if !self.open {
            self.open = true;
            self.me = player;
            if let Some(p) = player {
                self.events.push(UiEvent::Seat(SeatCommand::Pause { by: p }));
            }
        }
        if let Some(t) = tab {
            self.tab = t;
            self.path.clear();
        }
    }

    /// What happened since the last call.
    pub fn drain_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.events)
    }

    // ------------------------------------------------------------ rows

    fn ai(&self) -> bool {
        !self.setup.ai_levels.is_empty()
    }

    fn rows(&self) -> Vec<Row> {
        let row = |key: String, cells: Vec<CellKind>| Row { key, cells, submenu: false, heading: String::new(), group: None };
        match self.tab {
            Tab::Players => {
                let mut out = vec![row("toolbar".into(), {
                    let mut c = vec![CellKind::AddPlayer];
                    if self.ai() {
                        c.push(CellKind::AddAi);
                    }
                    c.extend([CellKind::EditFigures, CellKind::Invite]);
                    c
                })];
                let (groups, free) = roster::chain(&self.seats, &self.inputs);
                for (g, group) in groups.iter().enumerate() {
                    for (l, line) in roster::lines(group).into_iter().enumerate() {
                        let mut r = row(format!("g{}-{l}", group_key(group)), line.into_iter().map(|cell| CellKind::Chain { cell }).collect());
                        r.group = Some(g);
                        out.push(r);
                    }
                }
                if free > 0 {
                    out.push(row("free".into(), vec![CellKind::FreeSlots]));
                }
                out
            }
            Tab::Mode => {
                let mut out = Vec::new();
                if !self.path.is_empty() {
                    out.push(row("up".into(), vec![CellKind::Up]));
                }
                if self.path == ["ai"] {
                    out.push(row("ai-count".into(), vec![CellKind::AiCount]));
                    out.push(row("ai-all".into(), vec![CellKind::AiAll]));
                    return out;
                }
                for n in self.setup.tree.visible(&self.options.values, &self.path) {
                    match n {
                        Node::Option(o) => out.push(row(format!("o-{}", o.id), vec![CellKind::Value { option: o.id.clone() }])),
                        Node::Submenu(s) => {
                            let mut r = row(format!("s-{}", s.id), vec![CellKind::Submenu { id: s.id.clone() }]);
                            r.submenu = true;
                            out.push(r);
                        }
                    }
                }
                if self.path.is_empty() && self.ai() {
                    let mut r = row("s-ai".into(), vec![CellKind::Submenu { id: "ai".into() }]);
                    r.submenu = true;
                    out.push(r);
                }
                out
            }
            Tab::Saves => {
                let mut out = vec![row("save".into(), vec![CellKind::NameField, CellKind::SaveNow])];
                for s in &self.saves {
                    out.push(row(
                        format!("save-{}", s.id),
                        vec![CellKind::Load { save: s.id.clone() }, CellKind::Rename { save: s.id.clone() }, CellKind::Delete { save: s.id.clone() }],
                    ));
                }
                out
            }
            Tab::Switch => {
                let mut out = Vec::new();
                let cols = self.switch_columns;
                for (name, list) in [("recent", &self.switch.recent), ("others", &self.switch.others)] {
                    for (k, chunk) in list.chunks(cols).enumerate() {
                        let mut r = row(format!("{name}-{k}"), chunk.iter().map(|c| CellKind::Cover { game: c.id.clone() }).collect());
                        if k == 0 {
                            r.heading = t(if name == "recent" { "wz-ui-switch-recent" } else { "wz-ui-switch-others" });
                        }
                        out.push(r);
                    }
                }
                if !self.switch.hidden.is_empty() {
                    out.push(row("hidden".into(), vec![CellKind::HiddenToggle]));
                    if self.hidden_open {
                        for (k, chunk) in self.switch.hidden.chunks(cols).enumerate() {
                            out.push(row(format!("hidden-{k}"), chunk.iter().map(|c| CellKind::HiddenCover { game: c.id.clone() }).collect()));
                        }
                    }
                }
                out
            }
        }
    }

    fn selectable_row(r: &Row) -> bool {
        r.cells.iter().any(CellKind::selectable)
    }

    /// The focused (row, cell), resolved by key so a dialog's change does not
    /// move it; a vanished row keeps its place.
    fn resolve(&self, rows: &[Row]) -> (usize, usize) {
        if rows.is_empty() {
            return (0, 0);
        }
        let f = self.focus.get(&self.tab).cloned().unwrap_or_default();
        let mut i = rows.iter().position(|r| r.key == f.key).unwrap_or(f.index.min(rows.len() - 1));
        if !Self::selectable_row(&rows[i]) {
            i = (i..rows.len()).chain((0..i).rev()).find(|j| Self::selectable_row(&rows[*j])).unwrap_or(i);
        }
        let cells = &rows[i].cells;
        let mut c = f.cell.min(cells.len().saturating_sub(1));
        if !cells.get(c).is_some_and(CellKind::selectable) {
            c = (0..cells.len()).min_by_key(|j| (!cells[*j].selectable(), (*j as i64 - c as i64).abs())).unwrap_or(0);
        }
        (i, c)
    }

    fn set_focus(&mut self, rows: &[Row], i: usize, c: usize) {
        if let Some(r) = rows.get(i) {
            self.focus.insert(self.tab, Focus { key: r.key.clone(), index: i, cell: c });
        }
    }

    fn focus_key(&mut self, key: &str, cell: usize) {
        self.focus.insert(self.tab, Focus { key: key.to_string(), index: 0, cell });
        let rows = self.rows();
        let (i, c) = self.resolve(&rows);
        self.set_focus(&rows, i, c);
    }

    // ------------------------------------------------------------ input

    /// A press from controller `from` (its input key; any string for the
    /// keyboard). Outside the figure cards any controller drives the menu.
    pub fn input(&mut self, from: &str, intent: Intent, source: Source) {
        self.source = source;
        if !self.open {
            return;
        }
        if let Some((input, r, note)) = self.remap.take() {
            // While remapping, the controller's buttons do nothing else (the
            // game feeds its raw presses to `remap_press`). B on any other
            // input cancels: the old layout stays.
            if intent == Intent::Back && from != input {
                self.toast(t("wz-ui-remap-kept"));
                return;
            }
            self.remap = Some((input, r, note));
            return;
        }
        if let Some((target, mut k)) = self.keyboard.take() {
            match k.input(intent) {
                OskResult::Typing => self.keyboard = Some((target, k)),
                OskResult::Cancelled => {}
                OskResult::Done(text) => self.text_done(target, text),
            }
            return;
        }
        if self.dialog.is_some() {
            self.dialog_input(intent);
            return;
        }
        if self.list.is_some() {
            self.list_input(intent);
            return;
        }
        if self.cards.is_some() {
            self.cards_input(from, intent);
            return;
        }
        match intent {
            Intent::Start => self.resume(),
            Intent::Restart => self.confirm(Confirm::Restart),
            Intent::MainMenu => self.confirm(Confirm::MainMenu),
            Intent::View => self.confirm(Confirm::Quit),
            Intent::PrevTab | Intent::NextTab => {
                let n = Tab::ALL.len();
                let i = self.tab.index();
                self.tab = Tab::ALL[if intent == Intent::NextTab { (i + 1) % n } else { (i + n - 1) % n }];
                self.path.clear(); // LB/RB forget the level
            }
            Intent::Back => {
                if self.tab == Tab::Mode && !self.path.is_empty() {
                    self.go_up();
                } else {
                    self.resume();
                }
            }
            Intent::Up | Intent::Down => self.move_row(intent == Intent::Down),
            Intent::Left | Intent::Right => self.left_right(intent == Intent::Right),
            Intent::Accept => {
                let rows = self.rows();
                let (i, c) = self.resolve(&rows);
                if let Some(cell) = rows.get(i).and_then(|r| r.cells.get(c)).cloned() {
                    self.activate(&cell, Some(from));
                }
            }
        }
    }

    /// A raw press of the controller being remapped (`"button:1"`, `"axis:0+"`).
    pub fn remap_press(&mut self, physical: &str) {
        let Some((input, mut r, _)) = self.remap.take() else { return };
        let note = match r.press(physical) {
            Some(RemapEvent::Confirmed(m)) => {
                self.events.push(UiEvent::Remapped { input, remap: m });
                self.toast(t("wz-ui-remap-saved"));
                return;
            }
            Some(RemapEvent::Duplicate { function }) => tf("wz-ui-remap-duplicate", &[("function", &function)]),
            Some(RemapEvent::Set { function, physical }) => format!("{function} = {physical}"),
            _ => String::new(),
        };
        self.remap = Some((input, r, note));
    }

    /// The remapping dialog's buttons (mouse/touch and the other controllers):
    /// cancel, skip, again, back to the default layout.
    pub fn remap_button(&mut self, which: &str) {
        let Some((input, mut r, _)) = self.remap.take() else { return };
        match which {
            "skip" => {
                r.skip();
            }
            "again" => r.again(),
            "reset" => {
                self.events.push(UiEvent::Remapped { input, remap: BTreeMap::new() });
                return;
            }
            _ => {
                self.toast(t("wz-ui-remap-kept"));
                return;
            }
        }
        self.remap = Some((input, r, String::new()));
    }

    /// Typed text (a real keyboard, or the system keyboard after a tap on a
    /// field): goes to the focused name field.
    pub fn type_text(&mut self, text: &str) {
        if let Some((_, k)) = &mut self.keyboard {
            k.type_text(text);
        } else if self.tab == Tab::Saves {
            for c in text.chars().filter(|c| !c.is_control()) {
                if self.save_name.chars().count() < super::saves::NAME_MAX {
                    self.save_name.push(c);
                }
            }
        }
    }

    /// Backspace on a real keyboard in the name field.
    pub fn backspace(&mut self) {
        if let Some((_, k)) = &mut self.keyboard {
            k.backspace();
        } else {
            self.save_name.pop();
        }
    }

    /// Time passed: held actions, the map's quiet period, the remap clock, toasts.
    pub fn tick(&mut self, ms: u32) {
        if let Some((o, v)) = self.map.tick(ms) {
            self.events.push(UiEvent::Autosave(AutoReason::MapChange));
            self.events.push(UiEvent::Option(OptionChange::Game { id: o.clone(), value: v.clone() }));
            self.events.push(UiEvent::MapChange { option: o, value: v });
        }
        if let Some((input, mut r, note)) = self.remap.take() {
            match r.tick(ms) {
                Some(RemapEvent::Kept) => self.toast(t("wz-ui-remap-kept")),
                Some(RemapEvent::Skipped { function }) => self.remap = Some((input, r, tf("wz-ui-remap-skipped", &[("function", &function)]))),
                _ => self.remap = Some((input, r, note)),
            }
        }
        if let Some((_, age)) = &mut self.toast {
            *age += ms;
            if *age >= TOAST_MS {
                self.toast = None;
            }
        }
    }

    fn resume(&mut self) {
        self.open = false;
        self.cards = None;
        self.list = None;
        self.dialog = None;
        if let Some(p) = self.me {
            self.events.push(UiEvent::Seat(SeatCommand::CloseMenu { player: p }));
        }
        self.events.push(UiEvent::Resume);
    }

    fn move_row(&mut self, down: bool) {
        let rows = self.rows();
        let (i, c) = self.resolve(&rows);
        let next = if down { (i + 1..rows.len()).find(|j| Self::selectable_row(&rows[*j])) } else { (0..i).rev().find(|j| Self::selectable_row(&rows[*j])) };
        if let Some(j) = next {
            // Rows with buttons: ▲▼ go to the next row (on its main cell when
            // coming from a button, chain rows keep their column).
            let keep_col = matches!(rows[j].cells.first(), Some(CellKind::Chain { .. }) | Some(CellKind::Cover { .. }));
            self.set_focus(&rows, j, if keep_col { c } else { 0 });
        }
    }

    fn go_up(&mut self) {
        if let Some(id) = self.path.pop() {
            self.focus_key(&format!("s-{id}"), 0);
        }
    }

    fn left_right(&mut self, right: bool) {
        let rows = self.rows();
        let (i, c) = self.resolve(&rows);
        let Some(row) = rows.get(i) else { return };
        match &row.cells[c] {
            CellKind::Value { option } => {
                let option = option.clone();
                self.step_option(&option, right);
            }
            CellKind::AiCount | CellKind::AiAll => {
                let cell = row.cells[c].clone();
                self.step_ai(&cell, right);
            }
            CellKind::Submenu { id } if right => {
                let id = id.clone();
                self.path.push(id);
                self.focus.insert(Tab::Mode, Focus::default());
            }
            CellKind::Submenu { .. } | CellKind::Up if !right => self.go_up(),
            _ => {
                // Move between a row's own buttons (✕, Umbenennen) and back.
                let n = row.cells.len();
                let next = if right { (c + 1..n).find(|j| row.cells[*j].selectable()) } else { (0..c).rev().find(|j| row.cells[*j].selectable()) };
                if let Some(j) = next {
                    self.set_focus(&rows, i, j);
                }
            }
        }
    }

    fn step_option(&mut self, option: &str, forward: bool) {
        let tree = &self.setup.tree;
        let Some(o) = tree.option(option) else { return };
        let current = match (o.map, self.map.pending()) {
            (true, Some((id, v))) if id == option => v.to_string(),
            _ => self.options.values.get(tree, option),
        };
        let Some(next) = tree.step(option, &current, forward, &|_| false) else { return };
        self.set_option(option, &next);
    }

    fn set_option(&mut self, option: &str, value: &str) {
        let Some(o) = self.setup.tree.option(option).cloned() else { return };
        if o.map {
            // §6: wait for 1.2 s of quiet, then autosave and carry over.
            if self.options.values.get(&self.setup.tree, option) == value {
                self.map.cancel();
            } else {
                self.map.set(option, value);
                self.toast(tf("wz-ui-map-pending", &[("option", &o.label), ("value", &o.label_of(value))]));
            }
            return;
        }
        self.events.push(UiEvent::Option(OptionChange::Game { id: option.to_string(), value: value.to_string() }));
        let mut label = o.label.clone();
        let names = self.setup.tree.path_labels(&self.path);
        if !names.is_empty() {
            label = format!("{} · {label}", names.last().cloned().unwrap_or_default());
        }
        let key = match o.applies {
            super::options::Applies::Now => "wz-ui-applies-now",
            _ => "wz-ui-applies-next",
        };
        self.toast(tf(key, &[("option", &label), ("value", &o.label_of(value))]));
    }

    fn ai_seats(&self) -> usize {
        self.seats.seats().iter().filter(|s| matches!(s.control, Control::Ai { .. })).count()
    }

    fn step_ai(&mut self, cell: &CellKind, forward: bool) {
        match cell {
            CellKind::AiCount => {
                let n = self.ai_seats();
                let target = if forward { n + 1 } else { n.saturating_sub(1) };
                let cmds = self.seats.ai_count_commands(target);
                if cmds.is_empty() {
                    return;
                }
                self.events.extend(cmds.into_iter().map(UiEvent::Seat));
            }
            CellKind::AiAll => {
                let levels = self.setup.ai_levels.len() as u16;
                if levels == 0 {
                    return;
                }
                let l = self.seats.config().ai_level;
                let next = if forward { (l + 1) % levels } else { (l + levels - 1) % levels };
                self.events.push(UiEvent::Seat(SeatCommand::SetAiAll { level: next }));
            }
            _ => {}
        }
    }

    fn activate(&mut self, cell: &CellKind, from: Option<&str>) {
        if !self.cell_view(cell).2 {
            return; // ＋ Spieler / ＋ KI while every seat is taken
        }
        match cell {
            CellKind::AddPlayer => self.show(roster::add_player(&self.seats)),
            CellKind::AddAi => self.events.push(UiEvent::Seat(SeatCommand::AddSharedAi)),
            CellKind::EditFigures => self.open_cards(from, None),
            CellKind::Invite => self.events.push(UiEvent::Action(Action::Invite)),
            CellKind::FreeSlots => self.show(roster::add_player(&self.seats)),
            CellKind::Chain { cell } => match cell {
                Cell::Input(i) | Cell::WhoPlays(i) => {
                    if let Some(input) = self.inputs.get(*i) {
                        let d = roster::who_plays(&self.seats, input, &self.accounts);
                        self.show(d);
                    }
                }
                Cell::Player(p) => {
                    let p = *p;
                    let name = |s: SeatId| self.figures.get(&s).map(|f| f.name.clone()).unwrap_or_else(|| tn("wz-ui-seat", &[("n", s as usize + 1)]));
                    let has_account = self.seats.player(p).is_some_and(|x| x.account.is_some());
                    let text = if has_account { t("wz-ui-account") } else { t("wz-ui-guest-note") };
                    let d = roster::player_view(&self.seats, p, &text, &name, self.main == Some(p));
                    self.show(d);
                }
                Cell::Steer(s) => {
                    let name = self.figures.get(s).map(|f| f.name.clone()).unwrap_or_default();
                    let d = roster::who_controls(&self.seats, *s, &name, &self.setup.ai_levels);
                    self.show(d);
                }
                Cell::Figure(s) => self.open_cards(from, Some(*s)),
                Cell::Give(p) => self.perform(Action::GiveFigure { player: *p }),
                Cell::NoInput | Cell::Empty => {}
            },
            CellKind::Up => self.go_up(),
            CellKind::Value { option } => self.open_option_list(option),
            CellKind::Submenu { id } => {
                self.path.push(id.clone());
                self.focus.insert(Tab::Mode, Focus::default());
            }
            CellKind::AiCount | CellKind::AiAll => self.open_ai_list(cell),
            CellKind::NameField => {
                if self.source != Source::Pointer {
                    self.keyboard = Some((TextTarget::SaveName, TextKeyboard::new(&self.save_name)));
                }
            }
            CellKind::SaveNow => {
                let name = super::saves::clean_name(&self.save_name);
                self.save_name.clear();
                self.events.push(UiEvent::Save { name });
            }
            CellKind::Load { save } => self.confirm(Confirm::Load(save.clone())),
            CellKind::Rename { save } => {
                let current = self.saves.iter().find(|s| s.id == *save).and_then(|s| s.name.clone()).unwrap_or_default();
                self.keyboard = Some((TextTarget::Rename(save.clone()), TextKeyboard::new(&current)));
            }
            CellKind::Delete { save } => self.confirm(Confirm::Delete(save.clone())),
            CellKind::Cover { game } => {
                // A on a cover warps at once, without asking (§8).
                self.events.push(UiEvent::Autosave(AutoReason::Warp { to: game.clone() }));
                self.events.push(UiEvent::Warp { game: game.clone() });
                self.open = false;
            }
            CellKind::HiddenToggle => self.hidden_open = !self.hidden_open,
            CellKind::HiddenCover { .. } => {}
        }
    }

    fn text_done(&mut self, target: TextTarget, text: String) {
        match target {
            TextTarget::SaveName => self.save_name = text,
            TextTarget::Rename(save) => self.events.push(UiEvent::Rename { save, name: text }),
        }
    }

    // ------------------------------------------------------------ lists

    fn open_option_list(&mut self, option: &str) {
        let tree = &self.setup.tree;
        let Some(o) = tree.option(option) else { return };
        let cur = match (o.map, self.map.pending()) {
            (true, Some((id, v))) if id == option => v.to_string(),
            _ => self.options.values.get(tree, option),
        };
        let items: Vec<(String, String, bool)> = o.values.iter().map(|v| (v.id.clone(), v.label.clone(), false)).collect();
        let current = items.iter().position(|i| i.0 == cur).unwrap_or(0);
        self.list = Some(ValueList { target: ListTarget::Option(option.to_string()), title: o.label.clone(), items, current, selected: current });
    }

    fn open_ai_list(&mut self, cell: &CellKind) {
        let (target, title, items, current) = match cell {
            CellKind::AiCount => {
                let max = self.seats.config().max_seats as usize;
                let humans = self.seats.seats().len() - self.ai_seats();
                let most = if max == 0 { 16 } else { max.saturating_sub(humans) };
                let items = (0..=most).map(|n| (n.to_string(), n.to_string(), false)).collect();
                (ListTarget::AiCount, t("wz-ui-ai-count"), items, self.ai_seats())
            }
            _ => {
                let items = self.setup.ai_levels.iter().enumerate().map(|(i, l)| (i.to_string(), l.clone(), false)).collect();
                (ListTarget::AiAll, t("wz-ui-ai-all"), items, self.seats.config().ai_level as usize)
            }
        };
        self.list = Some(ValueList { target, title, items, current, selected: current });
    }

    fn list_input(&mut self, intent: Intent) {
        let Some(mut l) = self.list.take() else { return };
        let n = l.items.len().max(1);
        match intent {
            Intent::Up | Intent::Down => {
                let down = intent == Intent::Down;
                let next = (1..=n).map(|d| if down { (l.selected + d) % n } else { (l.selected + n - d) % n }).find(|j| !l.items.get(*j).is_some_and(|x| x.2));
                l.selected = next.unwrap_or(l.selected);
                self.list = Some(l);
            }
            Intent::Accept => {
                // Taking a value acts exactly like ◀▶; the focus stays on the row.
                if let Some((id, _, false)) = l.items.get(l.selected).cloned() {
                    match l.target {
                        ListTarget::Option(o) => self.set_option(&o, &id),
                        ListTarget::AiCount => {
                            let cmds = self.seats.ai_count_commands(id.parse().unwrap_or(0));
                            self.events.extend(cmds.into_iter().map(UiEvent::Seat));
                        }
                        ListTarget::AiAll => self.events.push(UiEvent::Seat(SeatCommand::SetAiAll { level: id.parse().unwrap_or(0) })),
                    }
                }
            }
            // Cancel is fixed on B (and START); the d-pad never reaches the cancel button.
            Intent::Back | Intent::Start => {}
            _ => self.list = Some(l),
        }
    }

    // ------------------------------------------------------------ dialogs

    fn show(&mut self, d: Dialog) {
        let first = d.choices.iter().position(|c| c.enabled && !c.current).or_else(|| d.choices.iter().position(|c| c.enabled)).unwrap_or(0);
        self.dialog = Some((DialogKind::Roster, d, first));
    }

    fn confirm(&mut self, what: Confirm) {
        let (title, yes) = match &what {
            Confirm::Restart => (t("wz-ui-confirm-restart"), t("wz-ui-restart")),
            Confirm::MainMenu => (t("wz-ui-confirm-main-menu"), t("wz-ui-main-menu")),
            Confirm::Quit => (t("wz-ui-confirm-quit"), t("wz-ui-quit")),
            Confirm::Load(_) => (t("wz-ui-confirm-load"), t("wz-ui-load")),
            Confirm::Delete(_) => (t("wz-ui-confirm-delete"), t("wz-ui-delete")),
            Confirm::RemoveSeat(_) => (t("wz-ui-confirm-remove"), t("wz-ui-remove")),
        };
        let text = match &what {
            Confirm::Delete(_) | Confirm::RemoveSeat(_) => String::new(),
            _ => t("wz-ui-confirm-autosave"),
        };
        let choice = roster::Choice { label: yes, detail: String::new(), current: false, enabled: true, action: Action::Close };
        self.dialog = Some((DialogKind::Confirm(what), Dialog { title, text, choices: vec![choice], table: vec![] }, 0));
    }

    fn dialog_input(&mut self, intent: Intent) {
        let Some((kind, d, mut sel)) = self.dialog.take() else { return };
        match intent {
            Intent::Up | Intent::Down => {
                let n = d.choices.len().max(1);
                let down = intent == Intent::Down;
                let next = (1..=n).map(|k| if down { (sel + k) % n } else { (sel + n - k) % n }).find(|j| d.choices.get(*j).is_some_and(|c| c.enabled));
                sel = next.unwrap_or(sel);
                self.dialog = Some((kind, d, sel));
            }
            Intent::Accept => {
                if let Some(c) = d.choices.get(sel).filter(|c| c.enabled) {
                    match kind {
                        DialogKind::Confirm(what) => self.confirmed(what),
                        DialogKind::Roster => self.perform(c.action.clone()),
                    }
                } else {
                    self.dialog = Some((kind, d, sel));
                }
            }
            // B and START cancel; the focus is still where the dialog was opened.
            Intent::Back | Intent::Start => {}
            _ => self.dialog = Some((kind, d, sel)),
        }
    }

    fn confirmed(&mut self, what: Confirm) {
        match what {
            Confirm::Restart => {
                self.events.push(UiEvent::Autosave(AutoReason::Restart));
                self.events.push(UiEvent::Restart);
                self.resume();
            }
            Confirm::MainMenu => {
                self.events.push(UiEvent::Autosave(AutoReason::MainMenu));
                self.events.push(UiEvent::MainMenu);
                self.open = false;
            }
            Confirm::Quit => {
                self.events.push(UiEvent::Autosave(AutoReason::Quit));
                self.events.push(UiEvent::Quit);
                self.open = false;
            }
            Confirm::Load(save) => {
                self.events.push(UiEvent::Autosave(AutoReason::Load));
                self.events.push(UiEvent::Load { save });
            }
            Confirm::Delete(save) => self.events.push(UiEvent::Delete { save }),
            Confirm::RemoveSeat(seat) => self.events.push(UiEvent::RemoveSeat { seat }),
        }
    }

    fn perform(&mut self, a: Action) {
        match a {
            Action::Seat(cmd) => self.events.push(UiEvent::Seat(cmd)),
            Action::OpenCards { seat } => self.open_cards(None, seat),
            Action::Close => {}
            Action::Remap { input } => {
                let current = warpzone_core::controllers::Controllers::open().remap(&warpzone_core::controllers::ControllerKey(input.clone()));
                self.remap = Some((input, Remap::new(current), String::new()));
            }
            // The game knows both accounts' progress: it answers with `show_main_switch`.
            Action::AskMain { player } => self.events.push(UiEvent::Action(Action::AskMain { player })),
            Action::SwitchMain { player, how } => {
                if how == Switch::Load {
                    self.events.push(UiEvent::Autosave(AutoReason::MainAccount));
                }
                self.events.push(UiEvent::Action(Action::SwitchMain { player, how }));
            }
            Action::GiveFigure { player } => {
                let max = self.seats.config().max_seats;
                if max > 0 && self.seats.seats().len() as u32 >= max {
                    // All seats full: the player's view, to take one over.
                    self.activate(&CellKind::Chain { cell: Cell::Player(player) }, None);
                } else {
                    self.events.push(UiEvent::Action(Action::GiveFigure { player }));
                }
            }
            other => self.events.push(UiEvent::Action(other)),
        }
    }

    /// Answer to [`Action::AskMain`]: "Hauptkonto: A → B" with what hangs on
    /// the main account in this game, A's and B's state side by side
    /// (`rows`: label, A, B), and whether B has any progress here.
    pub fn show_main_switch(&mut self, player: PlayerId, rows: Vec<[String; 3]>, b_has_progress: bool) {
        let from = self.main.and_then(|m| self.seats.player(m)).map(|p| p.name.clone()).unwrap_or_default();
        let to = self.player_name(player);
        self.show(roster::main_switch(&from, &to, player, rows, b_has_progress));
    }

    // ------------------------------------------------------------ cards

    fn cards_ctx(&self) -> cards::Ctx<'_> {
        cards::Ctx {
            seats: &self.seats,
            figure_options: &self.setup.figure_options,
            figure_values: &self.figure_values,
            tree: &self.setup.tree,
            values: &self.options.values,
            overrides: &self.options.overrides,
            ai_levels: self.setup.ai_levels.len(),
        }
    }

    /// Open the figure cards: a cursor for each input of this machine whose
    /// player has a figure; `from` (the controller that pressed A) starts on `seat`.
    fn open_cards(&mut self, from: Option<&str>, seat: Option<SeatId>) {
        let m = self.setup.machine;
        let ctrls: Vec<(String, PlayerId)> =
            self.inputs.iter().filter(|i| i.machine == m && i.here).filter_map(|i| i.player.map(|p| (i.key.clone(), p))).collect();
        let opener = from.filter(|f| ctrls.iter().any(|c| c.0 == *f)).map(str::to_string).or_else(|| ctrls.first().map(|c| c.0.clone()));
        let mut c = Cards::open(&self.cards_ctx(), &ctrls, opener.as_deref(), seat);
        if c.cursors.is_empty() {
            // Nobody here has a figure (or no inputs known): one cursor for the opener anyway.
            if let (Some(s), Some(p)) =
                (seat.or_else(|| self.seats.seats().first().map(|s| s.id)), self.me.or_else(|| self.seats.players().next().map(|p| p.id)))
            {
                c = Cards::open(&self.cards_ctx(), &[(from.unwrap_or("keyboard").to_string(), p)], Some(from.unwrap_or("keyboard")), Some(s));
            }
        }
        self.cards = Some(c);
    }

    fn cards_input(&mut self, from: &str, intent: Intent) {
        let Some(mut c) = self.cards.take() else { return };
        let ev = c.input(&self.cards_ctx(), from, intent);
        self.cards = Some(c);
        for e in ev {
            match e {
                CardEvent::Seat(cmd) => self.events.push(UiEvent::Seat(cmd)),
                CardEvent::Figure { seat, id, value } => self.events.push(UiEvent::Figure { seat, id, value }),
                CardEvent::Option(ch) => self.events.push(UiEvent::Option(ch)),
                CardEvent::AddSeatFor { player, .. } => self.events.push(UiEvent::Action(Action::GiveFigure { player })),
                CardEvent::RemoveSeat { seat } => {
                    let last_of_player = self.seats.seat(seat).is_some_and(|s| s.control.players().iter().any(|p| self.seats.seats_of(*p).len() == 1));
                    if last_of_player {
                        self.confirm(Confirm::RemoveSeat(seat));
                    } else {
                        self.events.push(UiEvent::RemoveSeat { seat });
                    }
                }
                CardEvent::Close { resume, last } => {
                    self.cards = None;
                    if resume {
                        self.resume();
                    } else {
                        self.tab = Tab::Players;
                        if let Some(s) = last {
                            let rows = self.rows();
                            if let Some((i, r)) = rows.iter().enumerate().find(|(_, r)| r.cells.iter().any(|c| *c == CellKind::Chain { cell: Cell::Figure(s) }))
                            {
                                let col = r.cells.iter().position(|c| *c == CellKind::Chain { cell: Cell::Figure(s) }).unwrap_or(0);
                                self.set_focus(&rows, i, col);
                            }
                        }
                    }
                }
            }
        }
    }

    /// After a "＋ Weiterer Platz" from the cards: put that controller's cursor on the new seat.
    pub fn cards_focus(&mut self, controller: &str, seat: SeatId) {
        if let Some(mut c) = self.cards.take() {
            c.focus(&self.cards_ctx(), controller, seat);
            self.cards = Some(c);
        }
    }

    // ------------------------------------------------------------ pointer

    /// A click or tap. Clicking a cell selects it and does what A does; the
    /// value's ‹ › step directly ([`WarpUi::click_step`]).
    pub fn click_tab(&mut self, tab: Tab) {
        self.source = Source::Pointer;
        if self.dialog.is_none() && self.cards.is_none() {
            self.tab = tab;
            self.path.clear();
        }
    }

    pub fn click_footer(&mut self, f: Footer) {
        self.source = Source::Pointer;
        if self.dialog.is_some() || self.cards.is_some() {
            return;
        }
        match f {
            Footer::Resume => self.resume(),
            Footer::Restart => self.confirm(Confirm::Restart),
            Footer::MainMenu => self.confirm(Confirm::MainMenu),
            Footer::Quit => self.confirm(Confirm::Quit),
        }
    }

    /// Click on cell `cell` of row `row` (indices into [`View::rows`]).
    pub fn click(&mut self, row: usize, cell: usize) {
        self.source = Source::Pointer;
        let rows = self.rows();
        let Some(k) = rows.get(row).and_then(|r| r.cells.get(cell)).cloned() else { return };
        if !k.selectable() {
            return;
        }
        self.set_focus(&rows, row, cell);
        self.activate(&k, None);
    }

    /// ‹ (`false`) or › on an option row.
    pub fn click_step(&mut self, row: usize, forward: bool) {
        self.source = Source::Pointer;
        let rows = self.rows();
        self.set_focus(&rows, row, 0);
        self.left_right(forward);
    }

    /// A dialog choice, a value-list item, or their cancel button (`None`).
    pub fn click_choice(&mut self, index: Option<usize>) {
        self.source = Source::Pointer;
        if let Some((k, d, _)) = self.dialog.take() {
            if let Some(i) = index {
                self.dialog = Some((k, d, i));
                self.dialog_input(Intent::Accept);
            }
            return;
        }
        if let Some(mut l) = self.list.take() {
            if let Some(i) = index {
                l.selected = i;
                self.list = Some(l);
                self.list_input(Intent::Accept);
            }
        }
    }

    // ------------------------------------------------------------ view

    fn player_name(&self, p: PlayerId) -> String {
        self.seats.player(p).map(|x| x.name.clone()).unwrap_or_default()
    }

    fn figure_name(&self, s: SeatId) -> String {
        self.figures.get(&s).map(|f| f.name.clone()).unwrap_or_else(|| tn("wz-ui-seat", &[("n", s as usize + 1)]))
    }

    fn cell_view(&self, k: &CellKind) -> (String, String, bool, bool) {
        // (label, detail, enabled, dashed)
        let full = self.seats.config().max_seats > 0 && self.seats.seats().len() as u32 >= self.seats.config().max_seats;
        match k {
            CellKind::AddPlayer => (t("wz-ui-add-player"), String::new(), !full, false),
            CellKind::AddAi => (t("wz-ui-add-ai"), String::new(), !full, false),
            CellKind::EditFigures => (t("wz-ui-edit-figures"), String::new(), true, false),
            CellKind::Invite => (t("wz-ui-invite"), String::new(), true, false),
            CellKind::FreeSlots => {
                let free = self.seats.config().max_seats as usize - self.seats.seats().len().min(self.seats.config().max_seats as usize);
                (tn("wz-ui-free-slots", &[("n", free)]), String::new(), true, true)
            }
            CellKind::Chain { cell } => match cell {
                Cell::Input(i) => {
                    let Some(x) = self.inputs.get(*i) else { return (String::new(), String::new(), false, true) };
                    let mut badges = vec![x.device.clone()];
                    if x.main {
                        badges.push(t("wz-ui-main-input"));
                    }
                    if x.remembered {
                        badges.push(t("wz-ui-remembered"));
                    }
                    if x.remapped {
                        badges.push(t("wz-ui-remapped"));
                    }
                    if !x.connected {
                        badges.push(t("wz-ui-unplugged"));
                    }
                    (x.label.clone(), badges.join(" · "), true, false)
                }
                Cell::NoInput => (if self.seats.seats().iter().any(|_| true) { t("wz-ui-no-controller") } else { String::new() }, String::new(), false, true),
                Cell::Player(p) => {
                    let n = self.seats.seats_of(*p).len();
                    let mut detail = Vec::new();
                    if self.main == Some(*p) {
                        detail.push(t("wz-ui-main-badge"));
                    }
                    if n > 1 {
                        detail.push(tn("wz-ui-figures-n", &[("n", n)]));
                    }
                    if self.seats.player(*p).is_some_and(|x| x.account.is_none()) {
                        detail.push(t("wz-ui-guest"));
                    }
                    (self.player_name(*p), detail.join(" · "), true, false)
                }
                Cell::Steer(s) => match self.seats.seat(*s).map(|x| (x.control.clone(), self.seats.ai_level_of(x))) {
                    Some((Control::Ai { .. }, l)) => (t("wz-ui-ai"), self.setup.ai_levels.get(l as usize).cloned().unwrap_or_default(), true, false),
                    _ => {
                        let when = self.seats.seat(*s).map(|x| x.when_idle);
                        let d = if when == Some(crate::seats::WhenIdle::Ai) { t("wz-ui-ai-takes-over") } else { t("wz-ui-stands-still") };
                        (t("wz-ui-nobody"), d, true, true)
                    }
                },
                Cell::WhoPlays(_) => (t("wz-ui-who-plays"), String::new(), true, true),
                Cell::Figure(s) => {
                    let mut d: Vec<String> = self.figures.get(s).map(|f| f.stats.clone()).unwrap_or_default();
                    let own = self.options.overrides.count(*s);
                    if own > 0 {
                        d.push(tn("wz-ui-own-rules", &[("n", own)]));
                    }
                    (self.figure_name(*s), d.join(" · "), true, false)
                }
                Cell::Give(_) => (t("wz-ui-give-figure"), String::new(), true, true),
                Cell::Empty => (String::new(), String::new(), false, true),
            },
            CellKind::Up => {
                let names = self.setup.tree.path_labels(&self.path);
                let above = if self.path.len() >= 2 { names.get(names.len() - 2).cloned().unwrap_or_default() } else { Tab::Mode.title() };
                (format!("‹ {above}"), String::new(), true, false)
            }
            CellKind::Value { option } => {
                let tree = &self.setup.tree;
                let Some(o) = tree.option(option) else { return (String::new(), String::new(), false, false) };
                let pending = self.map.pending().filter(|(id, _)| *id == option).map(|(_, v)| format!("{} …", o.label_of(v)));
                let mut value = pending.unwrap_or_else(|| o.label_of(&self.options.values.get(tree, option)));
                if o.per_player {
                    let n = self.options.overrides.deviating(option);
                    value = if n > 0 { format!("{value} · {}", tn("wz-ui-deviating", &[("n", n)])) } else { value };
                }
                (o.label.clone(), value, true, false)
            }
            CellKind::Submenu { id } if id == "ai" && self.path.is_empty() => {
                let l = self.setup.ai_levels.get(self.seats.config().ai_level as usize).cloned().unwrap_or_default();
                (t("wz-ui-ai-opponents"), format!("{} · {l}", self.ai_seats()), true, false)
            }
            CellKind::Submenu { id } => {
                let mut p = self.path.clone();
                p.push(id.clone());
                let label = self.setup.tree.path_labels(&p).last().cloned().unwrap_or_default();
                let sub = self
                    .setup
                    .tree
                    .submenu(&self.path)
                    .and_then(|n| n.iter().find_map(|x| if let Node::Submenu(s) = x { (s.id == *id).then_some(s) } else { None }));
                let summary = sub.map(|s| self.setup.tree.summary(&self.options.values, s).text()).unwrap_or_default();
                (label, summary, true, false)
            }
            CellKind::AiCount => (t("wz-ui-ai-count"), self.ai_seats().to_string(), true, false),
            CellKind::AiAll => (t("wz-ui-ai-all"), self.setup.ai_levels.get(self.seats.config().ai_level as usize).cloned().unwrap_or_default(), true, false),
            CellKind::NameField => (self.save_name.clone(), t("wz-ui-save-name-hint"), true, false),
            CellKind::SaveNow => (t("wz-ui-save"), String::new(), true, false),
            CellKind::Load { save } => {
                let s = self.saves.iter().find(|s| s.id == *save);
                let note = s.and_then(|s| s.auto.as_ref()).map(|a| a.text(&|g| self.switch_name(g))).unwrap_or_default();
                (s.map(|s| s.title().to_string()).unwrap_or_default(), note, true, false)
            }
            CellKind::Rename { .. } => (t("wz-ui-rename"), String::new(), true, false),
            CellKind::Delete { .. } => (t("wz-ui-delete"), String::new(), true, false),
            CellKind::Cover { game } => (self.switch_name(game), String::new(), true, false),
            CellKind::HiddenToggle => (tn("wz-ui-switch-hidden", &[("n", self.switch.hidden.len())]), String::new(), true, false),
            CellKind::HiddenCover { game } => {
                let why = self.switch.hidden.iter().find(|c| c.id == *game).and_then(|c| c.unfit.as_ref()).map(|u| u.text()).unwrap_or_default();
                (self.switch_name(game), why, false, false)
            }
        }
    }

    fn switch_name(&self, id: &str) -> String {
        self.switch
            .recent
            .iter()
            .chain(&self.switch.others)
            .chain(&self.switch.hidden)
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    fn tab_summary(&self, tab: Tab) -> String {
        match tab {
            Tab::Players => {
                let ai = self.ai_seats();
                let humans = self.seats.players().filter(|p| !self.seats.seats_of(p.id).is_empty()).count();
                if ai > 0 { tn("wz-ui-sum-players-ai", &[("n", humans), ("ai", ai)]) } else { tn("wz-ui-sum-players", &[("n", humans)]) }
            }
            Tab::Mode => self.setup.tree.tab_summary(&self.options.values),
            Tab::Saves => tn("wz-ui-sum-saves", &[("n", self.saves.len())]),
            Tab::Switch => tn("wz-ui-sum-switch", &[("n", self.switch.fitting())]),
        }
    }

    fn help_of(&self, row: &Row) -> String {
        match row.cells.first() {
            Some(CellKind::Value { option }) => {
                let Some(o) = self.setup.tree.option(option) else { return String::new() };
                let mut h = o.help.clone();
                let extra = match o.applies {
                    super::options::Applies::Now => None,
                    super::options::Applies::NextRound => Some(t("wz-ui-help-next-round")),
                    super::options::Applies::AtStart => Some(t("wz-ui-help-at-start")),
                };
                if o.per_player {
                    h = [h, t("wz-ui-per-player")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                }
                if let Some(e) = extra {
                    h = [h, e].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                }
                h
            }
            Some(CellKind::Submenu { id }) => {
                let sub = self
                    .setup
                    .tree
                    .submenu(&self.path)
                    .and_then(|n| n.iter().find_map(|x| if let Node::Submenu(s) = x { (s.id == *id).then_some(s) } else { None }));
                sub.map(|s| s.help.clone()).unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    fn hints(&self, rows: &[Row], focus: (usize, usize)) -> Vec<(String, String)> {
        if self.source != Source::Pad {
            return vec![];
        }
        let h = |g: &str, k: &str| (g.to_string(), t(k));
        if self.cards.is_some() {
            return vec![
                h("dpad", "wz-ui-hint-row-value"),
                h("south", "wz-ui-hint-list"),
                h("east", "wz-ui-hint-back-done"),
                h("lb", "wz-ui-hint-figure"),
                h("menu", "wz-ui-resume"),
            ];
        }
        let mut v = vec![h("dpad", "wz-ui-hint-move"), h("south", "wz-ui-hint-select"), h("east", "wz-ui-hint-back"), h("lb", "wz-ui-hint-tab")];
        if rows.get(focus.0).is_some_and(|r| r.cells.iter().filter(|c| c.selectable()).count() > 1 && !matches!(r.cells[0], CellKind::Chain { .. })) {
            v.push(h("dpad-leftright", "wz-ui-hint-row-buttons"));
        }
        v
    }

    fn cards_view(&self) -> Option<CardsView> {
        let c = self.cards.as_ref()?;
        let ctx = self.cards_ctx();
        let mut cards = Vec::new();
        for s in self.seats.seats() {
            let rows = c.rows(&ctx, s.id);
            let rv = rows
                .iter()
                .map(|r| {
                    let (label, depth, open) = match r {
                        CardRow::Header => (self.figure_name(s.id), 0, None),
                        CardRow::Control => (t("wz-ui-control"), 0, None),
                        CardRow::Option(id) => {
                            let o = self.setup.figure_options.iter().find(|o| o.id == *id);
                            (o.map(|o| o.label.clone()).unwrap_or_default(), u8::from(o.is_some_and(|o| o.place == cards::Place::Look)), None)
                        }
                        CardRow::Sub(x) => (
                            t(match x {
                                Sub::Rules => "wz-ui-card-rules",
                                Sub::Look => "wz-ui-card-look",
                                Sub::Seat => "wz-ui-card-seat",
                            }),
                            0,
                            Some(c.open.contains(&(s.id, *x))),
                        ),
                        CardRow::Rule(id) => (self.setup.tree.option(id).map(|o| o.label.clone()).unwrap_or_default(), 1, None),
                        CardRow::WhenIdle => (t("wz-ui-when-idle"), 1, None),
                        CardRow::AddSeat => {
                            (tf("wz-ui-add-seat-for", &[("player", &s.control.players().first().map(|p| self.player_name(*p)).unwrap_or_default())]), 1, None)
                        }
                        CardRow::RemoveSeat => (t("wz-ui-remove-seat"), 1, None),
                    };
                    let (value, own) = self.card_value(&ctx, c, s.id, r);
                    CardRowView { row: r.clone(), label, value, depth, open, own }
                })
                .collect();
            let controller = match &s.control {
                Control::Players(p) if !p.is_empty() => p.iter().map(|p| self.player_name(*p)).collect::<Vec<_>>().join(" + "),
                Control::Ai { .. } => {
                    let l = self.seats.ai_level_of(s);
                    format!("{} · {}", t("wz-ui-ai"), self.setup.ai_levels.get(l as usize).cloned().unwrap_or_default())
                }
                _ => t("wz-ui-nobody-steers"),
            };
            let mine: Vec<_> = c.cursors.iter().filter(|k| k.seat == s.id).collect();
            cards.push(CardView {
                seat: s.id,
                title: self.figure_name(s.id),
                controller,
                rows: rv,
                remote: c.remote.get(&s.id).cloned().unwrap_or_default(),
                done: !mine.is_empty() && mine.iter().all(|k| k.state == CursorState::Done),
            });
        }
        let cursors = c
            .cursors
            .iter()
            .enumerate()
            .map(|(n, k)| {
                let rows = c.rows(&ctx, k.seat);
                let list = k.list.map(|sel| {
                    let vals = c.list_values(&ctx, k.seat, &k.row);
                    let cur = c.current(&ctx, k.seat, &k.row);
                    ListView {
                        title: String::new(),
                        items: vals.iter().map(|(v, taken)| (self.card_value_label(&k.row, v), *taken, Some(v) == cur.as_ref())).collect(),
                        selected: sel,
                        cancel: t("wz-ui-cancel"),
                    }
                });
                CursorView {
                    controller: k.controller.clone(),
                    label: self.player_name(k.player),
                    number: n + 1,
                    player: k.player,
                    seat: k.seat,
                    row: rows.iter().position(|r| *r == k.row).unwrap_or(0),
                    state: k.state,
                    list,
                }
            })
            .collect();
        Some(CardsView { cards, cursors, back: t("wz-ui-overview") })
    }

    fn card_value_label(&self, row: &CardRow, v: &str) -> String {
        match row {
            CardRow::Control => match cards::parse_steer(v) {
                Some(cards::Steer::Player(p)) => self.player_name(p),
                Some(cards::Steer::AiShared) => t("wz-ui-ai-like-all"),
                Some(cards::Steer::Ai(l)) => format!("{} · {}", t("wz-ui-ai"), self.setup.ai_levels.get(l as usize).cloned().unwrap_or_default()),
                _ => t("wz-ui-nobody"),
            },
            CardRow::Option(id) => self
                .setup
                .figure_options
                .iter()
                .find(|o| o.id == *id)
                .and_then(|o| o.values.iter().find(|x| x.id == v))
                .map(|x| x.label.clone())
                .unwrap_or_default(),
            CardRow::Rule(id) => {
                let Some(o) = self.setup.tree.option(id) else { return String::new() };
                if v == cards::GAME_VALUE {
                    tf("wz-ui-like-game", &[("value", &o.label_of(&self.options.values.get(&self.setup.tree, id)))])
                } else {
                    o.label_of(v)
                }
            }
            CardRow::WhenIdle => t(if v == "ai" { "wz-ui-ai-takes-over" } else { "wz-ui-stands-still" }),
            _ => String::new(),
        }
    }

    fn card_value(&self, ctx: &cards::Ctx, c: &Cards, seat: SeatId, r: &CardRow) -> (String, bool) {
        match r {
            CardRow::Header => (self.figures.get(&seat).map(|f| f.stats.join(" · ")).unwrap_or_default(), false),
            CardRow::Sub(Sub::Rules) => {
                let n = self.options.overrides.count(seat);
                (if n == 0 { t("wz-ui-like-game-short") } else { tn("wz-ui-own-n", &[("n", n)]) }, false)
            }
            CardRow::Sub(Sub::Look) => {
                let v: Vec<String> = self
                    .setup
                    .figure_options
                    .iter()
                    .filter(|o| o.place == cards::Place::Look)
                    .filter_map(|o| c.current(ctx, seat, &CardRow::Option(o.id.clone())).map(|v| self.card_value_label(&CardRow::Option(o.id.clone()), &v)))
                    .collect();
                (v.join(" · "), false)
            }
            CardRow::Rule(id) => {
                let e = self.options.overrides.effective(&self.setup.tree, &self.options.values, seat, id);
                let own = matches!(e, Effective::Own(_));
                (self.card_value_label(r, if own { e.value() } else { cards::GAME_VALUE }), own)
            }
            CardRow::Sub(Sub::Seat) | CardRow::AddSeat | CardRow::RemoveSeat => (String::new(), false),
            _ => (c.current(ctx, seat, r).map(|v| self.card_value_label(r, &v)).unwrap_or_default(), false),
        }
    }

    /// Everything to draw now.
    pub fn view(&self) -> View {
        let rows = self.rows();
        let focus = self.resolve(&rows);
        let cards = self.cards_view();
        let in_cards = cards.is_some();
        let row_views: Vec<RowView> = if in_cards {
            vec![]
        } else {
            rows.iter()
                .enumerate()
                .map(|(i, r)| RowView {
                    key: r.key.clone(),
                    cells: r
                        .cells
                        .iter()
                        .enumerate()
                        .map(|(j, k)| {
                            let (label, detail, enabled, dashed) = self.cell_view(k);
                            CellView { kind: k.clone(), label, detail, enabled: enabled && k.selectable(), focused: (i, j) == focus, dashed }
                        })
                        .collect(),
                    submenu: r.submenu,
                    heading: r.heading.clone(),
                    help: if i == focus.0 { self.help_of(r) } else { String::new() },
                    group: r.group,
                })
                .collect()
        };
        let footer = if in_cards {
            vec![]
        } else {
            [
                (Footer::Resume, "wz-ui-resume", "menu"),
                (Footer::Restart, "wz-ui-restart", "west"),
                (Footer::MainMenu, "wz-ui-main-menu", "north"),
                (Footer::Quit, "wz-ui-quit", "view"),
            ]
            .into_iter()
            .map(|(a, k, g)| FooterView { action: a, label: t(k), glyph: g.into() })
            .collect()
        };
        let tabs = if in_cards {
            vec![]
        } else {
            Tab::ALL.iter().map(|tab| TabView { tab: *tab, title: tab.title(), summary: self.tab_summary(*tab), active: *tab == self.tab }).collect()
        };
        let mut path = vec![];
        if self.tab == Tab::Mode && !self.path.is_empty() {
            path.push(Tab::Mode.title());
            if self.path == ["ai"] {
                path.push(t("wz-ui-ai-opponents"));
            } else {
                path.extend(self.setup.tree.path_labels(&self.path));
            }
        }
        View {
            open: self.open,
            tabs,
            tab: self.tab,
            path,
            rows: row_views,
            show_focus: self.source != Source::Pointer,
            hints: self.hints(&rows, focus),
            footer,
            dialog: self.dialog.as_ref().map(|(_, d, sel)| DialogView {
                title: d.title.clone(),
                text: d.text.clone(),
                table: d.table.clone(),
                choices: d.choices.clone(),
                selected: *sel,
                cancel: t("wz-ui-cancel"),
            }),
            list: self.list.as_ref().map(|l| ListView {
                title: l.title.clone(),
                items: l.items.iter().enumerate().map(|(i, (_, label, taken))| (label.clone(), *taken, i == l.current)).collect(),
                selected: l.selected,
                cancel: t("wz-ui-cancel"),
            }),
            keyboard: self.keyboard.as_ref().map(|(_, k)| KeyboardView {
                text: k.text().to_string(),
                rows: TextKeyboard::rows(),
                cursor: k.cursor(),
                upper: k.upper(),
            }),
            cards,
            remap: self.remap.as_ref().map(|(input, r, note)| RemapView {
                input: input.clone(),
                phase: r.phase(),
                glyph: match r.phase() {
                    super::remap::Phase::Ask { step } => super::remap::FUNCTIONS[step].1.to_string(),
                    super::remap::Phase::Confirm => "south".into(),
                },
                left_ms: r.left_ms(),
                changes: r.changes().clone(),
                note: note.clone(),
            }),
            toast: self.toast.as_ref().map(|(s, _)| s.clone()),
        }
    }
}

fn group_key(g: &Group) -> String {
    match g {
        Group::Playing { player, .. } => format!("p{player}"),
        Group::Ai { seat } => format!("ai{seat}"),
        Group::Nobody { seat } => format!("n{seat}"),
        Group::NoFigure { player, .. } => format!("nf{player}"),
        Group::Unclaimed { input } => format!("u{input}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::JoinSeat;
    use crate::warp_ui::options::{Choice, OptionDef, Submenu};
    use crate::warp_ui::roster::InputKind;

    fn ui() -> (WarpUi, Seats) {
        crate::i18n::set_language("en");
        let tree = OptionTree::new(vec![
            OptionDef::new("mode", "Mode", vec![Choice::new("ffa", "Free for all"), Choice::new("teams", "Teams")], "ffa").into(),
            OptionDef::new("wins", "Wins", vec![Choice::new("3", "3"), Choice::new("5", "5"), Choice::new("7", "7")], "5").per_player().into(),
            OptionDef::new("map", "Map", vec![Choice::new("a", "Glacier Bay"), Choice::new("b", "Lake"), Choice::new("c", "Dunes")], "a").map().into(),
            Submenu::new(
                "mods",
                "Mods",
                vec![
                    Submenu::new(
                        "slow",
                        "Slow motion",
                        vec![
                            OptionDef::new("slow_on", "Mod", vec![Choice::new("off", "Off"), Choice::new("on", "On")], "off").into(),
                            OptionDef::new("dur", "Duration", vec![Choice::new("1", "1 s"), Choice::new("2", "2 s")], "1").when("slow_on", &["on"]).into(),
                        ],
                    )
                    .toggle("slow_on")
                    .into(),
                ],
            )
            .into(),
        ])
        .with_summary(&["mode", "wins"]);
        let fo = vec![FigureOption {
            id: "colour".into(),
            label: "Colour".into(),
            values: vec![Choice::new("red", "Red"), Choice::new("blue", "Blue")],
            place: cards::Place::Look,
            unique: true,
        }];
        let mut ui = WarpUi::new(Setup {
            game: "test".into(),
            tree,
            figure_options: fo,
            ai_levels: vec!["Easy".into(), "Normal".into()],
            main_account_holds: vec!["Campaign".into()],
            machine: 0,
        });
        let mut seats = Seats::new(SeatsConfig { max_seats: 4, ..Default::default() });
        seats.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        seats.apply(SeatCommand::AddSharedAi).unwrap();
        seats.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("a1".into()), name: "Robin".into(), seat: JoinSeat::Seat(0) }).unwrap();
        ui.set_seats(&seats);
        ui.set_inputs(vec![Input {
            key: "pad1".into(),
            machine: 0,
            device: "Laptop".into(),
            label: "Controller 1".into(),
            kind: InputKind::Pad,
            main: false,
            here: true,
            player: Some(0),
            remembered: true,
            remapped: false,
            connected: true,
        }]);
        ui.set_main(Some(0));
        ui.open(Some(0), None);
        assert_eq!(ui.drain_events(), [UiEvent::Seat(SeatCommand::Pause { by: 0 })]);
        (ui, seats)
    }

    fn press(ui: &mut WarpUi, i: Intent) {
        ui.input("pad1", i, Source::Pad);
    }

    #[test]
    fn tabs_cycle_with_lb_rb_and_the_dpad_stays_in_the_tab() {
        let (mut ui, _) = ui();
        assert_eq!(ui.view().tab, Tab::Players);
        press(&mut ui, Intent::PrevTab);
        assert_eq!(ui.view().tab, Tab::Switch, "in a circle");
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::NextTab);
        assert_eq!(ui.view().tab, Tab::Mode);
        for _ in 0..20 {
            press(&mut ui, Intent::Down);
        }
        let v = ui.view();
        assert_eq!(v.tab, Tab::Mode, "the d-pad never reaches the tabs or the footer");
        assert!(v.rows.last().unwrap().cells[0].focused, "last row: the AI submenu");
        assert_eq!(v.footer.len(), 4);
        assert_eq!(v.hints[0].0, "dpad");
    }

    #[test]
    fn options_change_with_left_right_and_the_value_list_keeps_the_row() {
        let (mut ui, _) = ui();
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::Down); // wins
        press(&mut ui, Intent::Right);
        let ev = ui.drain_events();
        assert_eq!(ev, [UiEvent::Option(OptionChange::Game { id: "wins".into(), value: "7".into() })]);
        ui.options.apply(&OptionChange::Game { id: "wins".into(), value: "7".into() });
        assert_eq!(ui.view().toast.as_deref(), Some("Wins: 7 – applies now"));
        press(&mut ui, Intent::Accept);
        let l = ui.view().list.unwrap();
        assert_eq!((l.title.as_str(), l.selected), ("Wins", 2));
        press(&mut ui, Intent::Up);
        press(&mut ui, Intent::Up);
        press(&mut ui, Intent::Accept);
        assert_eq!(ui.drain_events(), [UiEvent::Option(OptionChange::Game { id: "wins".into(), value: "3".into() })]);
        let v = ui.view();
        assert!(v.list.is_none());
        assert!(v.rows[1].cells[0].focused, "back on the same option row, not at the top");
        // B cancels a list: nothing happens, focus stays.
        press(&mut ui, Intent::Accept);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Back);
        assert!(ui.drain_events().is_empty());
        assert!(ui.view().rows[1].cells[0].focused);
        assert!(ui.view().rows[1].help.contains("per player"));
    }

    #[test]
    fn the_map_waits_then_autosaves_and_carries_over() {
        let (mut ui, _) = ui();
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Down); // map
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Right);
        assert!(ui.drain_events().is_empty());
        assert_eq!(ui.view().rows[2].cells[0].detail, "Dunes …");
        ui.tick(1000);
        assert!(ui.drain_events().is_empty());
        ui.tick(300);
        assert_eq!(
            ui.drain_events(),
            [
                UiEvent::Autosave(AutoReason::MapChange),
                UiEvent::Option(OptionChange::Game { id: "map".into(), value: "c".into() }),
                UiEvent::MapChange { option: "map".into(), value: "c".into() }
            ]
        );
    }

    #[test]
    fn submenus_go_in_with_a_and_out_with_b_onto_their_row() {
        let (mut ui, _) = ui();
        press(&mut ui, Intent::NextTab);
        for _ in 0..3 {
            press(&mut ui, Intent::Down);
        }
        let v = ui.view();
        assert!(v.rows[3].submenu && v.rows[3].cells[0].focused);
        assert_eq!(v.rows[3].cells[0].detail, "0 of 1 on");
        press(&mut ui, Intent::Accept);
        press(&mut ui, Intent::Down); // the "Slow motion" mod row (row 0 is "‹ Game mode")
        press(&mut ui, Intent::Right);
        assert_eq!(ui.view().path, ["Game mode", "Mods", "Slow motion"]);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Right); // the mod on
        assert_eq!(ui.drain_events(), [UiEvent::Option(OptionChange::Game { id: "slow_on".into(), value: "on".into() })]);
        ui.options.apply(&OptionChange::Game { id: "slow_on".into(), value: "on".into() });
        assert_eq!(ui.view().rows.len(), 3, "its setting appears");
        press(&mut ui, Intent::Back);
        press(&mut ui, Intent::Back);
        let v = ui.view();
        assert!(v.path.is_empty());
        assert!(v.rows[3].cells[0].focused, "on the submenu row we came from");
        press(&mut ui, Intent::Back);
        assert_eq!(ui.drain_events(), [UiEvent::Seat(SeatCommand::CloseMenu { player: 0 }), UiEvent::Resume]);
        assert!(!ui.is_open());
    }

    #[test]
    fn footer_buttons_ask_once_and_autosave_first() {
        let (mut ui, _) = ui();
        press(&mut ui, Intent::Restart);
        assert!(ui.view().dialog.is_some());
        press(&mut ui, Intent::Back);
        assert!(ui.view().dialog.is_none() && ui.drain_events().is_empty());
        press(&mut ui, Intent::View);
        press(&mut ui, Intent::Accept);
        assert_eq!(ui.drain_events(), [UiEvent::Autosave(AutoReason::Quit), UiEvent::Quit]);
    }

    #[test]
    fn ai_opponents_together_and_the_cards() {
        let (mut ui, mut seats) = ui();
        press(&mut ui, Intent::NextTab);
        for _ in 0..4 {
            press(&mut ui, Intent::Down);
        }
        assert_eq!(ui.view().rows[4].cells[0].detail, "1 · Easy");
        press(&mut ui, Intent::Accept);
        press(&mut ui, Intent::Down); // count
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Right);
        let ev = ui.drain_events();
        assert_eq!(ev, [UiEvent::Seat(SeatCommand::AddSharedAi), UiEvent::Seat(SeatCommand::SetAiAll { level: 1 })]);
        for e in ev {
            if let UiEvent::Seat(c) = e {
                seats.apply(c).unwrap();
            }
        }
        ui.set_seats(&seats);
        assert_eq!(seats.seats().iter().filter(|s| s.control == Control::Ai { level: 1 }).count(), 2);
        // The cards: tab bar and footer go, X/Y/View do nothing, START resumes.
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::NextTab);
        assert_eq!(ui.view().tab, Tab::Players);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Accept); // ✎ Figuren einstellen
        let v = ui.view();
        assert!(v.tabs.is_empty() && v.footer.is_empty());
        let c = v.cards.unwrap();
        assert_eq!((c.cards.len(), c.cursors.len()), (3, 1));
        press(&mut ui, Intent::MainMenu);
        assert!(ui.view().dialog.is_none() && ui.drain_events().is_empty());
        press(&mut ui, Intent::Start);
        assert_eq!(ui.drain_events(), [UiEvent::Seat(SeatCommand::CloseMenu { player: 0 }), UiEvent::Resume]);
    }

    #[test]
    fn warping_is_one_press_and_saves_first() {
        let (mut ui, _) = ui();
        let cover = |id: &str| super::super::switch::Cover { id: id.into(), name: id.to_uppercase(), installed: true, unfit: None };
        ui.set_switch(
            SwitchList {
                recent: vec![cover("brawl")],
                others: vec![cover("a"), cover("b")],
                hidden: vec![super::super::switch::Cover { unfit: Some(super::super::switch::Unfit::TooManyPlayers { max: 2 }), ..cover("duel") }],
                players: vec![],
            },
            2,
        );
        press(&mut ui, Intent::PrevTab);
        let v = ui.view();
        assert_eq!(v.rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>(), [1, 2, 1]);
        assert_eq!(v.rows[0].heading, "Played last with exactly you");
        assert_eq!(v.tabs[3].summary, "3 games fit");
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Accept); // unfold the hidden ones
        let v = ui.view();
        assert_eq!(v.rows[3].cells[0].detail, "only up to 2 players");
        assert!(!v.rows[3].cells[0].enabled);
        press(&mut ui, Intent::Up);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Accept);
        assert_eq!(ui.drain_events(), [UiEvent::Autosave(AutoReason::Warp { to: "b".into() }), UiEvent::Warp { game: "b".into() }]);
    }

    #[test]
    fn saves_rename_and_delete_are_reachable_with_left_right() {
        let (mut ui, _) = ui();
        ui.set_saves(vec![SaveEntry {
            id: "1".into(),
            name: None,
            summary: "Free for all · 1 player".into(),
            created: 1,
            auto: Some(AutoReason::MapChange),
            seats: vec![],
            player_set: String::new(),
        }]);
        press(&mut ui, Intent::NextTab);
        press(&mut ui, Intent::NextTab);
        assert_eq!(ui.view().rows[1].cells[0].detail, "automatic · before a map change");
        press(&mut ui, Intent::Accept); // the name field: the keyboard opens only on A
        assert!(ui.view().keyboard.is_some());
        press(&mut ui, Intent::Accept);
        press(&mut ui, Intent::Start);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Accept);
        assert_eq!(ui.drain_events(), [UiEvent::Save { name: Some("Q".into()) }]);
        press(&mut ui, Intent::Down);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Right);
        press(&mut ui, Intent::Accept);
        press(&mut ui, Intent::Accept);
        assert_eq!(ui.drain_events(), [UiEvent::Delete { save: "1".into() }]);
        press(&mut ui, Intent::Left);
        press(&mut ui, Intent::Accept); // rename: the keyboard at once
        press(&mut ui, Intent::Restart);
        press(&mut ui, Intent::Start);
        assert_eq!(ui.drain_events(), [UiEvent::Rename { save: "1".into(), name: String::new() }]);
    }
}
