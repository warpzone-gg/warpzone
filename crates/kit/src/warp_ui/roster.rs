//! The Players tab (docs/warp-menu.md §4): the chain **input → player →
//! figure** over every device of the round, as one list without headings,
//! and the dialogs behind its cells.
//!
//! The game reports every input of every device of the round ([`Input`]:
//! keyboard and mouse, touch, the Deck's controls, each plugged-in
//! controller; remote devices send theirs), the kit orders the groups and
//! builds the dialogs; picking a choice yields an [`Action`] for the game.

use super::main_account::Switch;
use crate::seats::{AiStrength, Control, MachineId, PlayerId, SeatCommand, SeatId, Seats};
use serde::{Deserialize, Serialize};
use warpzone_core::controllers::Holder;

/// What kind of input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    KeyboardMouse,
    Touch,
    /// A handheld's own controls (Steam Deck).
    Builtin,
    Pad,
}

/// One input of one device of the round.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    /// Its stable key ([`warpzone_core::controllers::ControllerKey`]),
    /// unique per machine.
    pub key: String,
    pub machine: MachineId,
    /// The device, as the input names it ("💻 Laptop (hier)", "Kims Handy").
    pub device: String,
    /// "Controller 2", "Tastatur + Maus".
    pub label: String,
    pub kind: InputKind,
    /// The device's main input (keyboard + mouse, touch, built-in controls).
    #[serde(default)]
    pub main: bool,
    /// On this machine.
    #[serde(default)]
    pub here: bool,
    /// The player using it now.
    #[serde(default)]
    pub player: Option<PlayerId>,
    /// "📌 gemerkt": its assignment is stored on its device.
    #[serde(default)]
    pub remembered: bool,
    /// "🎛 eigene Tasten".
    #[serde(default)]
    pub remapped: bool,
    /// `false`: "🔌 getrennt · wartet" (unplugged; its player keeps the seat).
    #[serde(default = "yes")]
    pub connected: bool,
}

fn yes() -> bool {
    true
}

/// One group of the chain, in the order shown (§4 "Aufbau des Tabs").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// 1. A player with figure(s), with their inputs (possibly none: dashed).
    Playing { player: PlayerId, inputs: Vec<usize>, seats: Vec<SeatId> },
    /// 2. An AI figure ("KI · kein Controller", "🤖 KI · Stärke").
    Ai { seat: SeatId },
    /// 3. A figure nobody controls ("niemand · steht still"; reddish).
    Nobody { seat: SeatId },
    /// 4. A player without a figure ("＋ Figur geben"; dashed).
    NoFigure { player: PlayerId, inputs: Vec<usize> },
    /// 5. A controller that belongs to nobody ("Wer spielt?"; dashed).
    Unclaimed { input: usize },
}

/// The groups in order, and how many seats are still free ("＋ 3 freie Plätze").
pub fn chain(seats: &Seats, inputs: &[Input]) -> (Vec<Group>, usize) {
    let inputs_of = |p: PlayerId| inputs.iter().enumerate().filter(|(_, i)| i.player == Some(p)).map(|(n, _)| n).collect::<Vec<_>>();
    let mut out = Vec::new();
    for p in seats.players() {
        let s = seats.seats_of(p.id);
        if !s.is_empty() {
            out.push(Group::Playing { player: p.id, inputs: inputs_of(p.id), seats: s });
        }
    }
    for s in seats.seats() {
        if let Control::Ai { .. } = s.control {
            out.push(Group::Ai { seat: s.id });
        }
    }
    for s in seats.seats() {
        if !s.control.is_human() && !matches!(s.control, Control::Ai { .. }) {
            out.push(Group::Nobody { seat: s.id });
        }
    }
    for p in seats.players() {
        if seats.seats_of(p.id).is_empty() {
            out.push(Group::NoFigure { player: p.id, inputs: inputs_of(p.id) });
        }
    }
    for (n, i) in inputs.iter().enumerate() {
        if i.player.is_none_or(|p| seats.player(p).is_none()) {
            out.push(Group::Unclaimed { input: n });
        }
    }
    let max = seats.config().max_seats as usize;
    let free = if max == 0 { 0 } else { max.saturating_sub(seats.seats().len()) };
    (out, free)
}

/// A cell of the chain: what A on it opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cell {
    /// Left: an input → "Wer spielt?" for it.
    Input(usize),
    /// Left, dashed: the player has no input / the figure is the AI's.
    NoInput,
    /// Middle: a player → their view (inputs, account options, take/give, main account).
    Player(PlayerId),
    /// Middle: an AI or nobody → "Wer steuert <Farbe>?".
    Steer(SeatId),
    /// Middle, dashed: "Wer spielt?" for an unclaimed input.
    WhoPlays(usize),
    /// Right: a figure → the figure cards, this controller's cursor on it.
    Figure(SeatId),
    /// Right, dashed: "＋ Figur geben".
    Give(PlayerId),
    /// Right of an unclaimed input: nothing to select.
    Empty,
}

impl Cell {
    pub fn selectable(&self) -> bool {
        !matches!(self, Cell::NoInput | Cell::Empty)
    }
}

/// The lines of a group (someone with two controllers or two figures gets
/// two lines): `[input, player, figure]` per line.
pub fn lines(g: &Group) -> Vec<[Cell; 3]> {
    match g {
        Group::Playing { player, inputs, seats } => {
            let n = inputs.len().max(seats.len()).max(1);
            (0..n)
                .map(|k| {
                    [inputs.get(k).map_or(Cell::NoInput, |i| Cell::Input(*i)), Cell::Player(*player), seats.get(k).map_or(Cell::Empty, |s| Cell::Figure(*s))]
                })
                .collect()
        }
        Group::Ai { seat } | Group::Nobody { seat } => vec![[Cell::NoInput, Cell::Steer(*seat), Cell::Figure(*seat)]],
        Group::NoFigure { player, inputs } => {
            let n = inputs.len().max(1);
            (0..n)
                .map(|k| {
                    [inputs.get(k).map_or(Cell::NoInput, |i| Cell::Input(*i)), Cell::Player(*player), if k == 0 { Cell::Give(*player) } else { Cell::Empty }]
                })
                .collect()
        }
        Group::Unclaimed { input } => vec![[Cell::Input(*input), Cell::WhoPlays(*input), Cell::Empty]],
    }
}

/// What a dialog choice does. Seat commands go through the game's network
/// channel like every other; the rest the game (or the menu) carries out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Seat(SeatCommand),
    /// Assign an input to an account / a guest / nobody. Stored on the
    /// device the input is attached to (online: send it there); the player
    /// plays with **their own** options from the account, the previous
    /// holder watches (decided 2026-11-09).
    AssignInput {
        machine: MachineId,
        input: String,
        holder: Holder,
    },
    /// "＋ Neues Konto anlegen" for this input (name on the keyboard).
    NewAccount {
        machine: MachineId,
        input: String,
    },
    /// "🔗 Eigenes Konto per Link-Code verbinden".
    LinkCode {
        machine: MachineId,
        input: String,
    },
    /// "Tasten dieses Controllers neu zuordnen" (only at the device itself).
    Remap {
        input: String,
    },
    /// A new figure for this player from their account options (or, when
    /// all seats are full, the player's view to take one over).
    GiveFigure {
        player: PlayerId,
    },
    /// The figure cards, the acting controller's cursor on `seat`.
    OpenCards {
        seat: Option<SeatId>,
    },
    /// "★ Zum Hauptkonto machen": the menu asks "Hauptkonto: A → B".
    AskMain {
        player: PlayerId,
    },
    /// Switch the main account: [`Switch::Copy`] or [`Switch::Load`].
    SwitchMain {
        player: PlayerId,
        how: Switch,
    },
    /// "🌐 Online einladen": make an invite code and link.
    Invite,
    /// Nothing (Cancel, Close).
    Close,
}

/// One choice of a dialog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// The current one (highlighted, ✓).
    #[serde(default)]
    pub current: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub action: Action,
}

impl Choice {
    fn new(label: String, detail: String, action: Action) -> Choice {
        Choice { label, detail, current: false, enabled: true, action }
    }
}

/// A dialog: title, text, choices. B (and START) cancel; the cancel button is
/// for mouse and touch only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialog {
    pub title: String,
    #[serde(default)]
    pub text: String,
    pub choices: Vec<Choice>,
    /// A two-column table ("Hauptkonto: A → B": what hangs on it, both accounts).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<[String; 3]>,
}

/// An account of this device, for "Wer spielt?".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountChoice {
    pub id: String,
    pub name: String,
}

fn t(id: &str) -> String {
    crate::i18n::text(id)
}
fn f(id: &str, args: &[(&str, &str)]) -> String {
    let a: Vec<(&str, crate::i18n::Arg)> = args.iter().map(|(k, v)| (*k, crate::i18n::Arg::from(*v))).collect();
    crate::i18n::format(id, &a)
}

/// "<input>: wer spielt?" — the accounts of the input's device, a new
/// account, a link code, a guest, "nobody" and, at the device itself for a
/// controller, remapping (small, at the bottom).
pub fn who_plays(seats: &Seats, input: &Input, accounts: &[AccountChoice]) -> Dialog {
    let cur = input.player.and_then(|p| seats.player(p));
    let mut choices: Vec<Choice> = accounts
        .iter()
        .map(|a| {
            let holder = seats.players().find(|p| p.account.as_deref() == Some(a.id.as_str()));
            let mut c = Choice::new(
                a.name.clone(),
                String::new(),
                Action::AssignInput { machine: input.machine, input: input.key.clone(), holder: Holder::Account(a.id.clone()) },
            );
            if holder.is_some() && holder.map(|h| h.id) == input.player {
                c.detail = t("wz-ui-who-holds");
                c.current = true;
                c.enabled = false;
            }
            c
        })
        .collect();
    let m = input.machine;
    choices.push(Choice::new(t("wz-ui-who-new"), String::new(), Action::NewAccount { machine: m, input: input.key.clone() }));
    choices.push(Choice::new(t("wz-ui-who-link"), String::new(), Action::LinkCode { machine: m, input: input.key.clone() }));
    choices.push(Choice::new(t("wz-ui-who-guest"), String::new(), Action::AssignInput { machine: m, input: input.key.clone(), holder: Holder::Guest }));
    if cur.is_some() {
        choices.push(Choice::new(t("wz-ui-who-nobody"), String::new(), Action::AssignInput { machine: m, input: input.key.clone(), holder: Holder::Nobody }));
    }
    if input.kind == InputKind::Pad && input.here {
        choices.push(Choice::new(t("wz-ui-who-remap"), String::new(), Action::Remap { input: input.key.clone() }));
    }
    let text = match cur {
        Some(p) => f("wz-ui-who-text-taken", &[("player", &p.name)]),
        None => t("wz-ui-who-text"),
    };
    Dialog { title: f("wz-ui-who-title", &[("input", &input.label)]), text, choices, table: vec![] }
}

/// "Wer steuert <figure>?": every player of the round, the AI, nobody, and Details.
pub fn who_controls(seats: &Seats, seat: SeatId, figure: &str, ai_levels: &[String]) -> Dialog {
    let Some(s) = seats.seat(seat) else { return Dialog { title: String::new(), text: String::new(), choices: vec![], table: vec![] } };
    let mut choices: Vec<Choice> = seats
        .players()
        .map(|p| {
            let n = seats.seats_of(p.id).len();
            let detail = if n > 0 { crate::i18n::format("wz-ui-steers-n", &[("n", crate::i18n::Arg::from(n as u32))]) } else { t("wz-ui-no-figure") };
            let mut c = Choice::new(p.name.clone(), detail, Action::Seat(SeatCommand::TakeAlso { player: p.id, seat }));
            c.current = s.control.players().contains(&p.id);
            c
        })
        .collect();
    let level = seats.ai_level_of(s);
    let ai = match s.ai {
        AiStrength::Own(l) => Action::Seat(SeatCommand::SetAi { seat, level: l }),
        _ => Action::Seat(SeatCommand::SetAiShared { seat }),
    };
    let mut c = Choice::new(t("wz-ui-ai"), ai_levels.get(level as usize).cloned().unwrap_or_default(), ai);
    c.current = matches!(s.control, Control::Ai { .. });
    choices.push(c);
    let mut c = Choice::new(t("wz-ui-nobody"), t("wz-ui-stands-still"), Action::Seat(SeatCommand::SetIdle { seat }));
    c.current = s.control == Control::Idle;
    choices.push(c);
    choices.push(Choice::new(t("wz-ui-details"), String::new(), Action::OpenCards { seat: Some(seat) }));
    Dialog { title: f("wz-ui-steer-title", &[("figure", figure)]), text: t("wz-ui-steer-text"), choices, table: vec![] }
}

/// A player's view: give a figure from the account, take over each AI figure
/// and each figure nobody controls, give back their own, make them main.
/// `figure_name` names a seat ("Orange"); `is_main`: they are the main account.
pub fn player_view(seats: &Seats, player: PlayerId, account_text: &str, figure_name: &dyn Fn(SeatId) -> String, is_main: bool) -> Dialog {
    let Some(p) = seats.player(player) else { return Dialog { title: String::new(), text: String::new(), choices: vec![], table: vec![] } };
    let full = seats.config().max_seats > 0 && seats.seats().len() as u32 >= seats.config().max_seats;
    let mut choices = Vec::new();
    if !full {
        choices.push(Choice::new(t("wz-ui-give-figure"), String::new(), Action::GiveFigure { player }));
    }
    for s in seats.seats().iter().filter(|s| !s.control.is_human()) {
        choices.push(Choice::new(
            f("wz-ui-take-over", &[("figure", &figure_name(s.id))]),
            String::new(),
            Action::Seat(SeatCommand::TakeAlso { player, seat: s.id }),
        ));
    }
    for s in seats.seats().iter().filter(|s| s.control.players().contains(&player)) {
        let after = match s.when_idle {
            crate::seats::WhenIdle::Ai => t("wz-ui-ai-takes-over"),
            crate::seats::WhenIdle::StandStill => t("wz-ui-stands-still"),
        };
        choices.push(Choice::new(f("wz-ui-let-go", &[("figure", &figure_name(s.id))]), after, Action::Seat(SeatCommand::LetGo { player, seat: s.id })));
    }
    if p.account.is_some() && !is_main {
        choices.push(Choice::new(t("wz-ui-make-main"), String::new(), Action::AskMain { player }));
    }
    Dialog { title: p.name.clone(), text: account_text.to_string(), choices, table: vec![] }
}

/// "＋ Spieler": who gets the new seat — every player (an extra figure for
/// those who already play) or an AI opponent.
pub fn add_player(seats: &Seats) -> Dialog {
    let mut choices: Vec<Choice> = seats.players().map(|p| Choice::new(p.name.clone(), String::new(), Action::GiveFigure { player: p.id })).collect();
    choices.push(Choice::new(t("wz-ui-ai-opponent"), String::new(), Action::Seat(SeatCommand::AddSharedAi)));
    Dialog { title: t("wz-ui-add-player-title"), text: String::new(), choices, table: vec![] }
}

/// "Hauptkonto: A → B" with what hangs on it (`rows`: label, A's state, B's
/// state) and the two ways. `b_has_progress`: B has a state in this game.
pub fn main_switch(from: &str, to: &str, player: PlayerId, rows: Vec<[String; 3]>, b_has_progress: bool) -> Dialog {
    let copy = Choice::new(f("wz-ui-main-copy", &[("from", from), ("to", to)]), t("wz-ui-main-copy-detail"), Action::SwitchMain { player, how: Switch::Copy });
    let load_detail = if b_has_progress { t("wz-ui-main-load-detail") } else { t("wz-ui-main-load-fresh") };
    let load = Choice::new(f("wz-ui-main-load", &[("to", to)]), load_detail, Action::SwitchMain { player, how: Switch::Load });
    let mut table = vec![[String::new(), from.to_string(), to.to_string()]];
    table.extend(rows);
    Dialog { title: f("wz-ui-main-title", &[("from", from), ("to", to)]), text: String::new(), choices: vec![copy, load], table }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::{JoinSeat, SeatsConfig};

    fn input(key: &str, player: Option<PlayerId>) -> Input {
        Input {
            key: key.into(),
            machine: 0,
            device: "Laptop".into(),
            label: key.into(),
            kind: InputKind::Pad,
            main: false,
            here: true,
            player,
            remembered: true,
            remapped: false,
            connected: true,
        }
    }

    #[test]
    fn one_list_in_the_documented_order() {
        let mut s = Seats::new(SeatsConfig { max_seats: 8, ..Default::default() });
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap(); // 0: Robin
        s.apply(SeatCommand::AddSharedAi).unwrap(); // 1: AI
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap(); // 2: nobody
        s.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("a1".into()), name: "Robin".into(), seat: JoinSeat::Seat(0) }).unwrap();
        s.apply(SeatCommand::Join { machine: 0, slot: 1, account: None, name: "Kim".into(), seat: JoinSeat::Spectate }).unwrap();
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap(); // 3
        s.apply(SeatCommand::TakeAlso { player: 0, seat: 3 }).unwrap(); // Robin on two figures
        let inputs = vec![input("pad-robin", Some(0)), input("pad-free", None), input("kbd-kim", Some(1))];
        let (groups, free) = chain(&s, &inputs);
        assert_eq!(
            groups,
            vec![
                Group::Playing { player: 0, inputs: vec![0], seats: vec![0, 3] },
                Group::Ai { seat: 1 },
                Group::Nobody { seat: 2 },
                Group::NoFigure { player: 1, inputs: vec![2] },
                Group::Unclaimed { input: 1 },
            ]
        );
        assert_eq!(free, 4);
        let l = lines(&groups[0]);
        assert_eq!(l.len(), 2, "two figures: two lines in the group");
        assert_eq!(l[1], [Cell::NoInput, Cell::Player(0), Cell::Figure(3)]);
        assert_eq!(lines(&groups[3])[0][2], Cell::Give(1));
    }

    #[test]
    fn taking_over_an_ai_keeps_the_figure_and_giving_it_back_returns_it_to_the_ai() {
        let mut s = Seats::new(SeatsConfig::default());
        s.apply(SeatCommand::AddSharedAi).unwrap();
        s.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("a1".into()), name: "Robin".into(), seat: JoinSeat::Spectate }).unwrap();
        let d = who_controls(&s, 0, "Grün", &["Leicht".into(), "Normal".into()]);
        let take = d.choices.iter().find(|c| c.label == "Robin").unwrap().action.clone();
        let Action::Seat(cmd) = take else { panic!() };
        s.apply(cmd).unwrap();
        assert_eq!(s.seats_of(0), [0]);
        let v = player_view(&s, 0, "", &|_| "Grün".into(), true);
        let give_back = v.choices.iter().find(|c| matches!(c.action, Action::Seat(SeatCommand::LetGo { .. }))).unwrap().action.clone();
        let Action::Seat(cmd) = give_back else { panic!() };
        s.apply(cmd).unwrap();
        assert_eq!(s.seat(0).unwrap().control, Control::Ai { level: 0 }, "created as AI: back to the AI");
        assert!(!v.choices.iter().any(|c| matches!(c.action, Action::AskMain { .. })), "already main");
    }

    #[test]
    fn who_plays_offers_accounts_new_link_guest_nobody_and_remap() {
        let mut s = Seats::new(SeatsConfig::default());
        s.apply(SeatCommand::Join { machine: 0, slot: 0, account: Some("a1".into()), name: "Robin".into(), seat: JoinSeat::Spectate }).unwrap();
        let accounts = vec![AccountChoice { id: "a1".into(), name: "Robin".into() }, AccountChoice { id: "a2".into(), name: "Kim".into() }];
        let d = who_plays(&s, &input("pad", Some(0)), &accounts);
        assert!(!d.choices[0].enabled && d.choices[0].current, "the holder is marked, not selectable");
        assert_eq!(d.choices.len(), 2 + 3 + 1 + 1);
        assert!(matches!(d.choices.last().unwrap().action, Action::Remap { .. }));
    }
}
