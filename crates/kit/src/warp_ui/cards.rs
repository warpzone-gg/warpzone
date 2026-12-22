//! The figure cards (docs/warp-menu.md §4 "Figuren einstellen: alle
//! gleichzeitig", 2026-11-15/16): one card per figure, everyone sets up their
//! figure at the same time, each controller with its own cursor.
//!
//! The kit keeps the cursors, the open submenus and the inline value lists,
//! decides each card's rows, and turns every press into [`CardEvent`]s; the
//! game draws the cards (in the size [`fit_grid`] gives) and applies the
//! events at once. Tab bar and footer are hidden while the cards are open.

use super::Intent;
use super::options::{Choice, OptionTree, Overrides, Values};
use crate::seats::{AiStrength, Control, PlayerId, SeatCommand, SeatId, Seats, WhenIdle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Where a figure option goes on its card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Directly on the card: the player's decisive choice in the original
    /// (people, faction, archer, character).
    #[default]
    Main,
    /// Directly on the card, after the main choice.
    Team,
    /// In › Aussehen: colour and cosmetic variants.
    Look,
}

/// A figure option (what a player sets for their figure in the original).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FigureOption {
    pub id: String,
    pub label: String,
    pub values: Vec<Choice>,
    #[serde(default)]
    pub place: Place,
    /// No two figures may have the same value (colours): other figures'
    /// values are "vergeben", shown pale and skipped.
    #[serde(default)]
    pub unique: bool,
}

/// A submenu of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sub {
    /// › Spielregeln: the figure's own values of per-player options.
    Rules,
    /// › Aussehen.
    Look,
    /// › Platz: when nobody controls it, another seat for the player, remove.
    Seat,
}

/// A row of a card.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRow {
    /// "◀ Figur ▶".
    Header,
    /// Steuerung: who controls it and how strong the AI is.
    Control,
    /// A figure option (main, team or, inside › Aussehen, look).
    Option(String),
    Sub(Sub),
    /// Inside › Spielregeln: an option of the game's tree.
    Rule(String),
    /// Inside › Platz.
    WhenIdle,
    /// Inside › Platz: "＋ Weiterer Platz für <Name>".
    AddSeat,
    /// Inside › Platz: "Platz entfernen".
    RemoveSeat,
}

/// One value of the Steuerung row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Steer {
    Player(PlayerId),
    /// "KI · wie alle".
    AiShared,
    /// "KI · <level>".
    Ai(u16),
    Nobody,
}

/// How far a controller is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorState {
    /// Has not pressed anything in the cards yet: dashed, holds nobody up.
    Waiting,
    /// "bearbeitet".
    Editing,
    /// "✓ fertig".
    Done,
}

/// One controller's cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    /// The input key ([`super::roster::Input::key`]).
    pub controller: String,
    pub player: PlayerId,
    pub seat: SeatId,
    pub row: CardRow,
    /// An open value list under the row: the highlighted index.
    pub list: Option<usize>,
    pub state: CursorState,
}

/// What the game sees of the round while the cards are open.
pub struct Ctx<'a> {
    pub seats: &'a Seats,
    pub figure_options: &'a [FigureOption],
    /// Each figure's values of the figure options.
    pub figure_values: &'a BTreeMap<SeatId, BTreeMap<String, String>>,
    pub tree: &'a OptionTree,
    pub values: &'a Values,
    pub overrides: &'a Overrides,
    /// How many AI levels the game has ("Leicht" … "Gnadenlos").
    pub ai_levels: usize,
}

/// What a press did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardEvent {
    Seat(SeatCommand),
    /// A figure option changed. When the figure is the acting player's own,
    /// the game also stores it in their account ("Gilt sofort · in <Name>s
    /// Konto gespeichert"); a figure taken over from the AI is not theirs.
    Figure {
        seat: SeatId,
        id: String,
        value: String,
    },
    Option(super::options::OptionChange),
    /// "＋ Weiterer Platz": a new seat for this player from their account;
    /// the game answers with [`Cards::focus`] on it.
    AddSeatFor {
        player: PlayerId,
        controller: String,
    },
    /// "Platz entfernen": the menu asks first when it is a player's last figure.
    RemoveSeat {
        seat: SeatId,
    },
    /// Everybody is done, or START: back to the overview (with START: resume).
    Close {
        resume: bool,
        last: Option<SeatId>,
    },
}

/// The open figure cards.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cards {
    pub cursors: Vec<Cursor>,
    /// Open submenus, per card (shared by every cursor on that card).
    pub open: BTreeSet<(SeatId, Sub)>,
    /// Online: figures set up at another device ("🌐 Kim stellt an Kims Handy ein").
    pub remote: BTreeMap<SeatId, String>,
    last: Option<SeatId>,
}

/// Columns and rows of the card grid: the layout that gives every card the
/// most room (6 figures at 1280×720: 6×1; 12: 6×2). The whole view never
/// scrolls; only rows inside a card do. `aspect` is the card's preferred
/// width/height (0.5: twice as tall as wide).
pub fn fit_grid(n: usize, width: f32, height: f32, aspect: f32) -> (usize, usize) {
    let n = n.max(1);
    (1..=n)
        .map(|cols| {
            let rows = n.div_ceil(cols);
            let (cw, ch) = (width / cols as f32, height / rows as f32);
            ((cw.min(ch * aspect) * 1000.0) as i64, cols, rows)
        })
        .max_by_key(|(score, cols, _)| (*score, -(*cols as i64)))
        .map(|(_, c, r)| (c, r))
        .unwrap_or((1, 1))
}

impl Cards {
    /// Open with a cursor for each `(controller, player)` of this machine whose
    /// player has a figure: on the first own figure — or on `focus` for
    /// the controller that pressed A (`opener`) — on the main choice row
    /// (else Team), never on Steuerung.
    pub fn open(ctx: &Ctx, controllers: &[(String, PlayerId)], opener: Option<&str>, focus: Option<SeatId>) -> Cards {
        let mut c = Cards::default();
        for (ctrl, p) in controllers {
            let seat = if Some(ctrl.as_str()) == opener { focus.or_else(|| ctx.seats.seat_of(*p)) } else { ctx.seats.seat_of(*p) };
            let Some(seat) = seat else { continue };
            let state = if Some(ctrl.as_str()) == opener { CursorState::Editing } else { CursorState::Waiting };
            c.cursors.push(Cursor { controller: ctrl.clone(), player: *p, seat, row: start_row(ctx), list: None, state });
        }
        c
    }

    /// Put a controller's cursor on a seat (after "＋ Weiterer Platz").
    pub fn focus(&mut self, ctx: &Ctx, controller: &str, seat: SeatId) {
        if let Some(k) = self.cursors.iter_mut().find(|k| k.controller == controller) {
            k.seat = seat;
            k.row = start_row(ctx);
            k.list = None;
        }
    }

    /// The rows of a card, submenus folded as they are now.
    pub fn rows(&self, ctx: &Ctx, seat: SeatId) -> Vec<CardRow> {
        let mut r = vec![CardRow::Header, CardRow::Control];
        let opts = |p: Place| ctx.figure_options.iter().filter(move |o| o.place == p).map(|o| CardRow::Option(o.id.clone()));
        r.extend(opts(Place::Main));
        r.extend(opts(Place::Team));
        let rules = ctx.tree.per_player();
        if !rules.is_empty() {
            r.push(CardRow::Sub(Sub::Rules));
            if self.open.contains(&(seat, Sub::Rules)) {
                r.extend(rules.iter().filter(|o| ctx.tree.shown(ctx.values, &o.id)).map(|o| CardRow::Rule(o.id.clone())));
            }
        }
        if ctx.figure_options.iter().any(|o| o.place == Place::Look) {
            r.push(CardRow::Sub(Sub::Look));
            if self.open.contains(&(seat, Sub::Look)) {
                r.extend(opts(Place::Look));
            }
        }
        r.push(CardRow::Sub(Sub::Seat));
        if self.open.contains(&(seat, Sub::Seat)) {
            r.extend([CardRow::WhenIdle, CardRow::AddSeat, CardRow::RemoveSeat]);
        }
        r
    }

    /// The values a row's list offers: (id, label-less value, taken).
    pub fn list_values(&self, ctx: &Ctx, seat: SeatId, row: &CardRow) -> Vec<(String, bool)> {
        match row {
            CardRow::Control => steer_values(ctx).iter().map(|s| (steer_id(s), false)).collect(),
            CardRow::Option(id) => {
                let Some(o) = ctx.figure_options.iter().find(|o| o.id == *id) else { return vec![] };
                o.values.iter().map(|v| (v.id.clone(), o.unique && taken_by_other(ctx, seat, id, &v.id))).collect()
            }
            CardRow::Rule(id) => {
                let Some(o) = ctx.tree.option(id) else { return vec![] };
                std::iter::once((GAME_VALUE.to_string(), false)).chain(o.values.iter().map(|v| (v.id.clone(), false))).collect()
            }
            CardRow::WhenIdle => vec![("stand_still".into(), false), ("ai".into(), false)],
            _ => vec![],
        }
    }

    /// The current value of a row (in the ids of [`Cards::list_values`]).
    pub fn current(&self, ctx: &Ctx, seat: SeatId, row: &CardRow) -> Option<String> {
        let s = ctx.seats.seat(seat)?;
        match row {
            CardRow::Control => Some(steer_id(&match &s.control {
                Control::Players(p) if !p.is_empty() => Steer::Player(p[0]),
                Control::Ai { .. } if s.ai == AiStrength::Shared => Steer::AiShared,
                Control::Ai { level } => Steer::Ai(*level),
                _ => Steer::Nobody,
            })),
            CardRow::Option(id) => {
                let o = ctx.figure_options.iter().find(|o| o.id == *id)?;
                Some(
                    ctx.figure_values.get(&seat).and_then(|m| m.get(id)).cloned().unwrap_or_else(|| o.values.first().map(|v| v.id.clone()).unwrap_or_default()),
                )
            }
            CardRow::Rule(id) => Some(ctx.overrides.0.get(&seat).and_then(|m| m.get(id)).cloned().unwrap_or_else(|| GAME_VALUE.to_string())),
            CardRow::WhenIdle => Some(if s.when_idle == WhenIdle::Ai { "ai" } else { "stand_still" }.to_string()),
            _ => None,
        }
    }

    fn set(&mut self, ctx: &Ctx, seat: SeatId, row: &CardRow, value: &str) -> Vec<CardEvent> {
        self.last = Some(seat);
        match row {
            CardRow::Control => match parse_steer(value) {
                Some(Steer::Player(p)) => vec![CardEvent::Seat(SeatCommand::TakeAlso { player: p, seat })],
                Some(Steer::AiShared) => vec![CardEvent::Seat(SeatCommand::SetAiShared { seat })],
                Some(Steer::Ai(level)) => vec![CardEvent::Seat(SeatCommand::SetAi { seat, level })],
                Some(Steer::Nobody) => vec![CardEvent::Seat(SeatCommand::SetIdle { seat })],
                None => vec![],
            },
            CardRow::Option(id) => {
                let unique = ctx.figure_options.iter().any(|o| o.id == *id && o.unique);
                if unique && taken_by_other(ctx, seat, id, value) {
                    return vec![]; // whoever pressed first got it
                }
                vec![CardEvent::Figure { seat, id: id.clone(), value: value.to_string() }]
            }
            CardRow::Rule(id) => {
                vec![CardEvent::Option(super::options::OptionChange::Seat { seat, id: id.clone(), value: (value != GAME_VALUE).then(|| value.to_string()) })]
            }
            CardRow::WhenIdle => {
                vec![CardEvent::Seat(SeatCommand::SetWhenIdle { seat, when: if value == "ai" { WhenIdle::Ai } else { WhenIdle::StandStill } })]
            }
            _ => vec![],
        }
    }

    fn step(&mut self, ctx: &Ctx, seat: SeatId, row: &CardRow, forward: bool) -> Vec<CardEvent> {
        let vals = self.list_values(ctx, seat, row);
        let n = vals.len();
        if n == 0 {
            return vec![];
        }
        let cur = self.current(ctx, seat, row).unwrap_or_default();
        let start = vals.iter().position(|(v, _)| *v == cur).unwrap_or(0);
        let next = (1..n).map(|k| if forward { (start + k) % n } else { (start + n - k) % n }).find(|i| !vals[*i].1);
        match next {
            Some(i) => {
                let v = vals[i].0.clone();
                self.set(ctx, seat, row, &v)
            }
            None => vec![],
        }
    }

    /// A press on one controller. Only its own cursor moves.
    pub fn input(&mut self, ctx: &Ctx, controller: &str, intent: Intent) -> Vec<CardEvent> {
        // START from any controller: resume, the cards close for everybody.
        if intent == Intent::Start {
            return vec![CardEvent::Close { resume: true, last: self.last }];
        }
        // X, Y and View do nothing here: their buttons are hidden with the footer.
        if matches!(intent, Intent::Restart | Intent::MainMenu | Intent::View) {
            return vec![];
        }
        let Some(k) = self.cursors.iter().position(|c| c.controller == controller) else { return vec![] };
        let was = self.cursors[k].state;
        self.cursors[k].state = CursorState::Editing;
        if was == CursorState::Done && intent != Intent::Back {
            return vec![]; // any other button only takes "done" back
        }
        let seat = self.cursors[k].seat;
        let row = self.cursors[k].row.clone();
        let rows = self.rows(ctx, seat);
        let mut out = Vec::new();
        // An inline value list is open.
        if let Some(i) = self.cursors[k].list {
            let vals = self.list_values(ctx, seat, &row);
            let n = vals.len().max(1);
            match intent {
                Intent::Up | Intent::Down => {
                    let fwd = intent == Intent::Down;
                    let next = (1..=n).map(|d| if fwd { (i + d) % n } else { (i + n - d) % n }).find(|j| !vals.get(*j).is_some_and(|v| v.1));
                    self.cursors[k].list = next.or(Some(i));
                }
                Intent::Accept => {
                    self.cursors[k].list = None;
                    if let Some((v, false)) = vals.get(i).cloned() {
                        out.extend(self.set(ctx, seat, &row, &v));
                    }
                }
                Intent::Back => self.cursors[k].list = None,
                Intent::PrevTab | Intent::NextTab => {
                    self.cursors[k].list = None;
                    self.move_figure(ctx, k, intent == Intent::NextTab);
                }
                _ => {}
            }
            return out;
        }
        let sub_of = |r: &CardRow| match r {
            CardRow::Rule(_) => Some(Sub::Rules),
            CardRow::Option(id) if ctx.figure_options.iter().any(|o| o.id == *id && o.place == Place::Look) => Some(Sub::Look),
            CardRow::WhenIdle | CardRow::AddSeat | CardRow::RemoveSeat => Some(Sub::Seat),
            _ => None,
        };
        match intent {
            Intent::Up | Intent::Down => {
                let i = rows.iter().position(|r| *r == row).unwrap_or(0);
                let n = rows.len();
                self.cursors[k].row = rows[if intent == Intent::Down { (i + 1) % n } else { (i + n - 1) % n }].clone();
            }
            Intent::Left | Intent::Right => {
                let fwd = intent == Intent::Right;
                match &row {
                    CardRow::Header => self.move_figure(ctx, k, fwd),
                    CardRow::Sub(s) => {
                        if fwd {
                            self.open.insert((seat, *s));
                        } else {
                            self.fold(ctx, seat, *s);
                        }
                    }
                    CardRow::Control => {
                        let s = ctx.seats.seat(seat);
                        if s.is_some_and(|s| matches!(s.control, Control::Ai { .. })) {
                            // ◀▶ only changes the AI's strength.
                            let ai_only: Vec<String> = steer_values(ctx).iter().filter(|v| matches!(v, Steer::AiShared | Steer::Ai(_))).map(steer_id).collect();
                            let cur = self.current(ctx, seat, &row).unwrap_or_default();
                            let n = ai_only.len();
                            let i = ai_only.iter().position(|v| *v == cur).unwrap_or(0);
                            let v = ai_only[if fwd { (i + 1) % n } else { (i + n - 1) % n }].clone();
                            out.extend(self.set(ctx, seat, &row, &v));
                        } else {
                            // A player's figure: never given away by accident.
                            self.open_list(ctx, k);
                        }
                    }
                    CardRow::AddSeat | CardRow::RemoveSeat => {}
                    r => out.extend(self.step(ctx, seat, r, fwd)),
                }
            }
            Intent::Accept => match &row {
                CardRow::Sub(s) => {
                    if self.open.contains(&(seat, *s)) {
                        self.fold(ctx, seat, *s);
                    } else {
                        self.open.insert((seat, *s));
                    }
                }
                CardRow::Header => {}
                CardRow::AddSeat => out.push(CardEvent::AddSeatFor { player: self.cursors[k].player, controller: controller.to_string() }),
                CardRow::RemoveSeat => out.push(CardEvent::RemoveSeat { seat }),
                _ => self.open_list(ctx, k),
            },
            Intent::Back => match sub_of(&row) {
                Some(s) => {
                    self.fold(ctx, seat, s);
                    self.cursors[k].row = CardRow::Sub(s);
                }
                None => {
                    self.cursors[k].state = CursorState::Done;
                    let joined: Vec<&Cursor> = self.cursors.iter().filter(|c| c.state != CursorState::Waiting).collect();
                    if !joined.is_empty() && joined.iter().all(|c| c.state == CursorState::Done) {
                        out.push(CardEvent::Close { resume: false, last: self.last.or(Some(seat)) });
                    }
                }
            },
            Intent::PrevTab | Intent::NextTab => self.move_figure(ctx, k, intent == Intent::NextTab),
            _ => {}
        }
        out
    }

    fn open_list(&mut self, ctx: &Ctx, k: usize) {
        let (seat, row) = (self.cursors[k].seat, self.cursors[k].row.clone());
        let vals = self.list_values(ctx, seat, &row);
        let cur = self.current(ctx, seat, &row);
        self.cursors[k].list = Some(vals.iter().position(|(v, _)| Some(v) == cur.as_ref()).unwrap_or(0));
    }

    /// Fold a submenu of a card: every cursor inside goes to its row.
    fn fold(&mut self, ctx: &Ctx, seat: SeatId, s: Sub) {
        self.open.remove(&(seat, s));
        let rows = self.rows(ctx, seat);
        for c in self.cursors.iter_mut().filter(|c| c.seat == seat) {
            if !rows.contains(&c.row) {
                c.row = CardRow::Sub(s);
                c.list = None;
            }
        }
    }

    /// LB/RB (and ◀▶ on the header): the previous/next figure, in a circle,
    /// AI and other players' figures included; same row where it has one.
    fn move_figure(&mut self, ctx: &Ctx, k: usize, forward: bool) {
        let ids: Vec<SeatId> = ctx.seats.seats().iter().map(|s| s.id).collect();
        if ids.is_empty() {
            return;
        }
        let i = ids.iter().position(|s| *s == self.cursors[k].seat).unwrap_or(0);
        let n = ids.len();
        let seat = ids[if forward { (i + 1) % n } else { (i + n - 1) % n }];
        let row = self.cursors[k].row.clone();
        let rows = self.rows(ctx, seat);
        let new_row = if rows.contains(&row) {
            row
        } else {
            let sub = match &row {
                CardRow::Rule(_) => Some(Sub::Rules),
                CardRow::WhenIdle | CardRow::AddSeat | CardRow::RemoveSeat => Some(Sub::Seat),
                CardRow::Option(_) => Some(Sub::Look),
                _ => None,
            };
            match sub.map(CardRow::Sub).filter(|r| rows.contains(r)) {
                Some(r) => r,
                None => start_row(ctx),
            }
        };
        let c = &mut self.cursors[k];
        c.seat = seat;
        c.row = new_row;
        c.list = None;
    }

    /// A seat was removed: cursors on it move to their player's first figure.
    pub fn seat_removed(&mut self, ctx: &Ctx, seat: SeatId) {
        let first = ctx.seats.seats().first().map(|s| s.id);
        for c in self.cursors.iter_mut().filter(|c| c.seat == seat) {
            match ctx.seats.seat_of(c.player).or(first) {
                Some(s) => {
                    c.seat = s;
                    c.row = start_row(ctx);
                    c.list = None;
                }
                None => c.state = CursorState::Done,
            }
        }
        self.open.retain(|(s, _)| *s != seat);
    }
}

/// The id of "wie im Spiel" in a Rule row's list (always first).
pub const GAME_VALUE: &str = "=game";

fn start_row(ctx: &Ctx) -> CardRow {
    ctx.figure_options
        .iter()
        .find(|o| o.place == Place::Main)
        .or_else(|| ctx.figure_options.iter().find(|o| o.place == Place::Team))
        .map(|o| CardRow::Option(o.id.clone()))
        .unwrap_or(CardRow::Header)
}

fn taken_by_other(ctx: &Ctx, seat: SeatId, id: &str, value: &str) -> bool {
    ctx.figure_values.iter().any(|(s, m)| *s != seat && m.get(id).map(String::as_str) == Some(value))
}

fn steer_values(ctx: &Ctx) -> Vec<Steer> {
    let mut v: Vec<Steer> = ctx.seats.players().map(|p| Steer::Player(p.id)).collect();
    v.push(Steer::AiShared);
    v.extend((0..ctx.ai_levels as u16).map(Steer::Ai));
    v.push(Steer::Nobody);
    v
}

/// "p3", "ai", "ai:2", "nobody".
pub fn steer_id(s: &Steer) -> String {
    match s {
        Steer::Player(p) => format!("p{p}"),
        Steer::AiShared => "ai".into(),
        Steer::Ai(l) => format!("ai:{l}"),
        Steer::Nobody => "nobody".into(),
    }
}

pub fn parse_steer(v: &str) -> Option<Steer> {
    Some(match v {
        "ai" => Steer::AiShared,
        "nobody" => Steer::Nobody,
        _ if v.starts_with("ai:") => Steer::Ai(v[3..].parse().ok()?),
        _ if v.starts_with('p') => Steer::Player(v[1..].parse().ok()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::{JoinSeat, SeatsConfig};
    use crate::warp_ui::options::OptionDef;

    struct World {
        seats: Seats,
        fo: Vec<FigureOption>,
        fv: BTreeMap<SeatId, BTreeMap<String, String>>,
        tree: OptionTree,
        values: Values,
        ov: Overrides,
    }

    impl World {
        fn ctx(&self) -> Ctx<'_> {
            Ctx {
                seats: &self.seats,
                figure_options: &self.fo,
                figure_values: &self.fv,
                tree: &self.tree,
                values: &self.values,
                overrides: &self.ov,
                ai_levels: 3,
            }
        }
        fn apply(&mut self, ev: &[CardEvent]) {
            for e in ev {
                match e {
                    CardEvent::Seat(c) => self.seats.apply(c.clone()).unwrap(),
                    CardEvent::Figure { seat, id, value } => {
                        self.fv.entry(*seat).or_default().insert(id.clone(), value.clone());
                    }
                    CardEvent::Option(super::super::options::OptionChange::Seat { seat, id, value }) => self.ov.set(*seat, id, value.as_deref()),
                    _ => {}
                }
            }
        }
    }

    fn world() -> World {
        let mut seats = Seats::new(SeatsConfig::default());
        for _ in 0..3 {
            seats.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        }
        seats.apply(SeatCommand::AddSharedAi).unwrap();
        for (slot, name) in ["Robin", "Kim", "Sam"].iter().enumerate() {
            seats.apply(SeatCommand::Join { machine: 0, slot: slot as u8, account: None, name: name.to_string(), seat: JoinSeat::Seat(slot as u32) }).unwrap();
        }
        let colours: Vec<Choice> = ["red", "blue", "green", "pink", "gold"].iter().map(|c| Choice::new(*c, *c)).collect();
        let fo = vec![
            FigureOption {
                id: "faction".into(),
                label: "Fraktion".into(),
                values: vec![Choice::new("allies", "Alliierte"), Choice::new("soviets", "Sowjets")],
                place: Place::Main,
                unique: false,
            },
            FigureOption {
                id: "team".into(),
                label: "Team".into(),
                values: vec![Choice::new("-", "-"), Choice::new("1", "1"), Choice::new("2", "2")],
                place: Place::Team,
                unique: false,
            },
            FigureOption { id: "colour".into(), label: "Farbe".into(), values: colours, place: Place::Look, unique: true },
        ];
        let fv = BTreeMap::from([
            (0, BTreeMap::from([("colour".to_string(), "red".to_string())])),
            (1, BTreeMap::from([("colour".to_string(), "blue".to_string())])),
            (2, BTreeMap::from([("colour".to_string(), "green".to_string())])),
            (3, BTreeMap::from([("colour".to_string(), "pink".to_string())])),
        ]);
        let tree = OptionTree::new(vec![
            OptionDef::new("money", "Startgeld", vec![Choice::new("10k", "10.000"), Choice::new("20k", "20.000")], "10k").per_player().into(),
        ]);
        World { seats, fo, fv, tree, values: Values::default(), ov: Overrides::default() }
    }

    #[test]
    fn everyone_edits_at_once_and_colours_are_first_come() {
        let mut w = world();
        let ctrls = vec![("pad0".to_string(), 0), ("pad1".to_string(), 1), ("pad2".to_string(), 2)];
        let mut c = Cards::open(&w.ctx(), &ctrls, Some("pad1"), Some(1));
        assert_eq!(c.cursors.iter().map(|k| k.state).collect::<Vec<_>>(), [CursorState::Waiting, CursorState::Editing, CursorState::Waiting]);
        assert!(c.cursors.iter().all(|k| k.row == CardRow::Option("faction".into())), "start on the main choice, never on Steuerung");
        // pad0 changes the faction while pad1 opens Aussehen and its colour list.
        let e = c.input(&w.ctx(), "pad0", Intent::Right);
        assert_eq!(e, [CardEvent::Figure { seat: 0, id: "faction".into(), value: "soviets".into() }]);
        w.apply(&e);
        c.input(&w.ctx(), "pad1", Intent::Down); // team
        c.input(&w.ctx(), "pad1", Intent::Down); // › Spielregeln
        c.input(&w.ctx(), "pad1", Intent::Down); // › Aussehen
        assert_eq!(c.cursors[1].row, CardRow::Sub(Sub::Look));
        c.input(&w.ctx(), "pad1", Intent::Accept);
        c.input(&w.ctx(), "pad1", Intent::Down);
        assert_eq!(c.cursors[1].row, CardRow::Option("colour".into()));
        // pad2 wants gold too and is faster.
        let e = c.input(&w.ctx(), "pad1", Intent::Accept); // list opens on blue
        assert!(e.is_empty() && c.cursors[1].list == Some(1));
        w.apply(&[CardEvent::Figure { seat: 2, id: "colour".into(), value: "gold".into() }]);
        let v = c.list_values(&w.ctx(), 1, &CardRow::Option("colour".into()));
        assert!(v[4].1 && !v[2].1, "gold is taken now, green came free");
        c.input(&w.ctx(), "pad1", Intent::Down);
        assert_eq!(c.cursors[1].list, Some(2));
        c.input(&w.ctx(), "pad1", Intent::Down);
        assert_eq!(c.cursors[1].list, Some(1), "pink, gold and red are skipped: back on its own blue");
        c.input(&w.ctx(), "pad1", Intent::Up);
        let e = c.input(&w.ctx(), "pad1", Intent::Accept);
        assert_eq!(e, [CardEvent::Figure { seat: 1, id: "colour".into(), value: "green".into() }]);
        // B inside Aussehen folds it; B again: done. pad0 done too. pad2 never joined: holds nobody up.
        c.input(&w.ctx(), "pad1", Intent::Back);
        assert_eq!(c.cursors[1].row, CardRow::Sub(Sub::Look));
        assert!(c.input(&w.ctx(), "pad1", Intent::Back).is_empty(), "pad0 is still editing");
        let e = c.input(&w.ctx(), "pad0", Intent::Back);
        assert!(matches!(e[..], [CardEvent::Close { resume: false, .. }]));
    }

    #[test]
    fn steering_rows_never_give_a_figure_away_by_accident() {
        let mut w = world();
        let mut c = Cards::open(&w.ctx(), &[("pad0".into(), 0)], Some("pad0"), None);
        c.input(&w.ctx(), "pad0", Intent::Up); // Steuerung
        assert_eq!(c.cursors[0].row, CardRow::Control);
        assert!(c.input(&w.ctx(), "pad0", Intent::Right).is_empty());
        assert!(c.cursors[0].list.is_some(), "a player's figure: ◀▶ opens the list");
        c.input(&w.ctx(), "pad0", Intent::Back);
        // LB/RB: to the AI figure (seat 3), same row; ◀▶ there only changes strength.
        c.input(&w.ctx(), "pad0", Intent::PrevTab);
        assert_eq!((c.cursors[0].seat, &c.cursors[0].row), (3, &CardRow::Control));
        let e = c.input(&w.ctx(), "pad0", Intent::Right);
        assert_eq!(e, [CardEvent::Seat(SeatCommand::SetAi { seat: 3, level: 0 })]);
        w.apply(&e);
        assert_eq!(w.seats.seat(3).unwrap().ai, AiStrength::Own(0));
        // X, Y, View do nothing; START resumes for everybody.
        assert!(c.input(&w.ctx(), "pad0", Intent::MainMenu).is_empty());
        assert!(matches!(c.input(&w.ctx(), "pad0", Intent::Start)[..], [CardEvent::Close { resume: true, .. }]));
    }

    #[test]
    fn own_rules_start_as_the_game_value() {
        let mut w = world();
        let mut c = Cards::open(&w.ctx(), &[("pad0".into(), 0)], Some("pad0"), None);
        c.input(&w.ctx(), "pad0", Intent::Down);
        c.input(&w.ctx(), "pad0", Intent::Down);
        assert_eq!(c.cursors[0].row, CardRow::Sub(Sub::Rules));
        c.input(&w.ctx(), "pad0", Intent::Right);
        c.input(&w.ctx(), "pad0", Intent::Down);
        assert_eq!(c.current(&w.ctx(), 0, &CardRow::Rule("money".into())).as_deref(), Some(GAME_VALUE));
        let e = c.input(&w.ctx(), "pad0", Intent::Right);
        w.apply(&e);
        assert_eq!(w.ov.count(0), 1);
        let e = c.input(&w.ctx(), "pad0", Intent::Right);
        w.apply(&e);
        let e = c.input(&w.ctx(), "pad0", Intent::Right);
        w.apply(&e);
        assert_eq!(w.ov.count(0), 0, "around the list: back to the game value");
    }

    #[test]
    fn the_grid_fills_the_screen() {
        assert_eq!(fit_grid(6, 1280.0, 720.0, 0.5), (6, 1));
        assert_eq!(fit_grid(12, 1280.0, 720.0, 0.5), (6, 2));
        assert_eq!(fit_grid(12, 854.0, 480.0, 0.5), (6, 2));
        assert_eq!(fit_grid(1, 1280.0, 720.0, 0.5), (1, 1));
    }
}
