//! The game's options (tab Spielmodus) and the per-player values on top of
//! them (docs/warp-menu.md §5).
//!
//! The game declares its options once as an [`OptionTree`]: every option of
//! the original's lobby or game menu, in submenus as deep as it needs, each
//! with the values it can take, whether it can differ per player, and which
//! other options it depends on. The kit keeps the values ([`Values`], one per
//! option, hidden ones kept), the explicit per-figure values ([`Overrides`])
//! and decides what is shown, what a submenu row says and which value comes
//! next on ◀▶. The game applies every [`OptionChange`] the moment it arrives —
//! mid-game, without a restart — and says how it applies ([`Applies`]).

use crate::seats::SeatId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// When a change takes effect. Never "after a restart": nothing in the warp
/// menu asks for one (rule 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applies {
    /// At once, mid-game.
    #[default]
    Now,
    /// At the next round change (e.g. how the next level is picked); the help
    /// line says "Gilt ab der nächsten Runde".
    NextRound,
    /// Only matters at the start of a round or game (start money): applies
    /// from the next round or restart; the help line says so.
    AtStart,
}

/// One value an option can take.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// Stable id, stored in saves and sent over the network.
    pub id: String,
    /// What the player reads (the game's language).
    pub label: String,
}

impl Choice {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Choice {
        Choice { id: id.into(), label: label.into() }
    }
}

/// "Show this only while option `option` has one of `any_of`."
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub option: String,
    pub any_of: Vec<String>,
}

/// One option.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionDef {
    pub id: String,
    pub label: String,
    /// One line of help, shown while the option is focused.
    #[serde(default)]
    pub help: String,
    pub values: Vec<Choice>,
    /// The id of the default value (the original's default).
    pub default: String,
    #[serde(default)]
    pub applies: Applies,
    /// "👤 optional auch pro Spieler": a figure may have its own value
    /// (set in its card, › Spielregeln). Offer it for every option where the
    /// original knows it per player or where it can differ per player without
    /// changing the map or the simulation for everybody (2026-11-16).
    #[serde(default)]
    pub per_player: bool,
    /// The map / level / arena / tower: a change waits for [`MAP_DEBOUNCE_MS`]
    /// of quiet, then the game autosaves and carries the match over (§6).
    #[serde(default)]
    pub map: bool,
    /// Shown only while all of these hold. Hidden options keep their value
    /// and apply it again when they come back.
    #[serde(default)]
    pub when: Vec<When>,
}

impl OptionDef {
    pub fn new(id: impl Into<String>, label: impl Into<String>, values: Vec<Choice>, default: impl Into<String>) -> OptionDef {
        OptionDef {
            id: id.into(),
            label: label.into(),
            help: String::new(),
            values,
            default: default.into(),
            applies: Applies::Now,
            per_player: false,
            map: false,
            when: Vec::new(),
        }
    }
    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = h.into();
        self
    }
    pub fn per_player(mut self) -> Self {
        self.per_player = true;
        self
    }
    pub fn map(mut self) -> Self {
        self.map = true;
        self
    }
    pub fn applies(mut self, a: Applies) -> Self {
        self.applies = a;
        self
    }
    pub fn when(mut self, option: impl Into<String>, any_of: &[&str]) -> Self {
        self.when.push(When { option: option.into(), any_of: any_of.iter().map(|s| s.to_string()).collect() });
        self
    }

    pub fn label_of(&self, value: &str) -> String {
        self.values.iter().find(|c| c.id == value).map(|c| c.label.clone()).unwrap_or_else(|| value.to_string())
    }

    fn index_of(&self, value: &str) -> Option<usize> {
        self.values.iter().position(|c| c.id == value)
    }
}

/// A submenu ("Modifier", "Mods › Mehr Pfeiltypen").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submenu {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    pub children: Vec<Node>,
    #[serde(default)]
    pub when: Vec<When>,
    /// A mod's submenu: this child option (values `"on"`/`"off"`) switches
    /// the mod; the row's summary is then "An"/"Aus", and the mod's other
    /// options show only while it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle: Option<String>,
}

impl Submenu {
    pub fn new(id: impl Into<String>, label: impl Into<String>, children: Vec<Node>) -> Submenu {
        Submenu { id: id.into(), label: label.into(), help: String::new(), children, when: Vec::new(), toggle: None }
    }
    pub fn toggle(mut self, option: impl Into<String>) -> Self {
        self.toggle = Some(option.into());
        self
    }
    pub fn when(mut self, option: impl Into<String>, any_of: &[&str]) -> Self {
        self.when.push(When { option: option.into(), any_of: any_of.iter().map(|s| s.to_string()).collect() });
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Node {
    Option(OptionDef),
    Submenu(Submenu),
}

impl Node {
    pub fn id(&self) -> &str {
        match self {
            Node::Option(o) => &o.id,
            Node::Submenu(s) => &s.id,
        }
    }
    fn when(&self) -> &[When] {
        match self {
            Node::Option(o) => &o.when,
            Node::Submenu(s) => &s.when,
        }
    }
}

impl From<OptionDef> for Node {
    fn from(o: OptionDef) -> Node {
        Node::Option(o)
    }
}
impl From<Submenu> for Node {
    fn from(s: Submenu) -> Node {
        Node::Submenu(s)
    }
}

/// How long the map must stay unchanged before the switch happens (§6: who
/// pages through five maps does not load five times).
pub const MAP_DEBOUNCE_MS: u32 = 1200;

/// All options of a game. The most important ones (mode, rule, wins, map)
/// come first, the submenus below them (§5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionTree {
    pub nodes: Vec<Node>,
    /// The one or two options the Spielmodus tab names under its title
    /// ("Jeder gegen jeden · 5 Siege"); each game picks its own.
    #[serde(default)]
    pub summary: Vec<String>,
}

/// What a submenu row says on its right.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmenuSummary {
    /// Everything at its default ("Standard").
    Default,
    /// `n` visible options differ from their default ("3 geändert").
    Changed(usize),
    /// A mod: on or off.
    Toggle(bool),
    /// A submenu of mods: `on` of `of` are on ("2 von 3 an").
    Mods { on: usize, of: usize },
}

impl SubmenuSummary {
    pub fn text(&self) -> String {
        use crate::i18n::{Arg, format, text};
        match self {
            SubmenuSummary::Default => text("wz-ui-sub-default"),
            SubmenuSummary::Changed(n) => format("wz-ui-sub-changed", &[("n", Arg::from(*n as u32))]),
            SubmenuSummary::Toggle(true) => text("wz-ui-on"),
            SubmenuSummary::Toggle(false) => text("wz-ui-off"),
            SubmenuSummary::Mods { on, of } => format("wz-ui-sub-mods", &[("on", Arg::from(*on as u32)), ("of", Arg::from(*of as u32))]),
        }
    }
}

impl OptionTree {
    pub fn new(nodes: Vec<Node>) -> OptionTree {
        OptionTree { nodes, summary: Vec::new() }
    }
    pub fn with_summary(mut self, ids: &[&str]) -> Self {
        self.summary = ids.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Every option, depth first.
    pub fn options(&self) -> Vec<&OptionDef> {
        fn walk<'a>(n: &'a [Node], out: &mut Vec<&'a OptionDef>) {
            for x in n {
                match x {
                    Node::Option(o) => out.push(o),
                    Node::Submenu(s) => walk(&s.children, out),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.nodes, &mut out);
        out
    }

    pub fn option(&self, id: &str) -> Option<&OptionDef> {
        self.options().into_iter().find(|o| o.id == id)
    }

    /// The options a figure may have its own value for.
    pub fn per_player(&self) -> Vec<&OptionDef> {
        self.options().into_iter().filter(|o| o.per_player).collect()
    }

    /// The submenu at `path` (submenu ids from the top); `None` if the path
    /// does not exist.
    pub fn submenu(&self, path: &[String]) -> Option<&[Node]> {
        let mut nodes: &[Node] = &self.nodes;
        for id in path {
            nodes = match nodes.iter().find(|n| n.id() == id)? {
                Node::Submenu(s) => &s.children,
                Node::Option(_) => return None,
            };
        }
        Some(nodes)
    }

    /// The labels along `path` ("Mods", "Mehr Pfeiltypen") for the path line.
    pub fn path_labels(&self, path: &[String]) -> Vec<String> {
        let mut nodes: &[Node] = &self.nodes;
        let mut out = Vec::new();
        for id in path {
            match nodes.iter().find(|n| n.id() == id) {
                Some(Node::Submenu(s)) => {
                    out.push(s.label.clone());
                    nodes = &s.children;
                }
                _ => break,
            }
        }
        out
    }

    fn holds(&self, values: &Values, when: &[When]) -> bool {
        when.iter().all(|w| w.any_of.iter().any(|v| *v == values.get(self, &w.option)))
    }

    /// What is shown at `path`: options whose conditions hold, submenus that
    /// hold and are not empty. Hidden, not greyed out (§5).
    pub fn visible<'a>(&'a self, values: &Values, path: &[String]) -> Vec<&'a Node> {
        let Some(nodes) = self.submenu(path) else { return Vec::new() };
        nodes.iter().filter(|n| self.node_visible(values, n)).collect()
    }

    fn node_visible(&self, values: &Values, n: &Node) -> bool {
        if !self.holds(values, n.when()) {
            return false;
        }
        match n {
            Node::Option(_) => true,
            Node::Submenu(s) => s.children.iter().any(|c| self.node_visible(values, c)),
        }
    }

    /// Whether option `id` is shown now: its conditions and those of every
    /// submenu above it hold.
    pub fn shown(&self, values: &Values, id: &str) -> bool {
        fn walk(t: &OptionTree, v: &Values, nodes: &[Node], id: &str) -> Option<bool> {
            for n in nodes {
                let ok = t.holds(v, n.when());
                match n {
                    Node::Option(o) if o.id == id => return Some(ok),
                    Node::Submenu(s) => {
                        if let Some(r) = walk(t, v, &s.children, id) {
                            return Some(ok && r);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        walk(self, values, &self.nodes, id).unwrap_or(false)
    }

    /// The deepest prefix of `path` that still shows something: where the
    /// view goes when a change empties the open submenu (§5).
    pub fn valid_path(&self, values: &Values, path: &[String]) -> Vec<String> {
        let mut p = path.to_vec();
        while !p.is_empty() && self.visible(values, &p).is_empty() {
            p.pop();
        }
        // A submenu hidden by its own condition is gone too.
        let mut ok = Vec::new();
        let mut nodes: &[Node] = &self.nodes;
        for id in &p {
            match nodes.iter().find(|n| n.id() == id) {
                Some(n @ Node::Submenu(s)) if self.node_visible(values, n) => {
                    ok.push(id.clone());
                    nodes = &s.children;
                }
                _ => break,
            }
        }
        ok
    }

    /// The summary of a submenu row.
    pub fn summary(&self, values: &Values, sub: &Submenu) -> SubmenuSummary {
        if let Some(t) = &sub.toggle {
            return SubmenuSummary::Toggle(values.get(self, t) == "on");
        }
        let mods: Vec<&Submenu> = sub.children.iter().filter_map(|c| if let Node::Submenu(s) = c { s.toggle.as_ref().map(|_| s) } else { None }).collect();
        if !mods.is_empty() && mods.len() == sub.children.len() {
            let on = mods.iter().filter(|m| values.get(self, m.toggle.as_deref().unwrap_or("")) == "on").count();
            return SubmenuSummary::Mods { on, of: mods.len() };
        }
        fn changed(t: &OptionTree, v: &Values, n: &[Node]) -> usize {
            n.iter()
                .filter(|x| t.node_visible(v, x))
                .map(|x| match x {
                    Node::Option(o) => usize::from(v.get(t, &o.id) != o.default),
                    Node::Submenu(s) => changed(t, v, &s.children),
                })
                .sum()
        }
        match changed(self, values, &sub.children) {
            0 => SubmenuSummary::Default,
            n => SubmenuSummary::Changed(n),
        }
    }

    /// The tab's mini summary: the labels of the [`OptionTree::summary`]
    /// options' values, joined with " · ".
    pub fn tab_summary(&self, values: &Values) -> String {
        self.summary.iter().filter_map(|id| self.option(id).map(|o| o.label_of(&values.get(self, id)))).collect::<Vec<_>>().join(" · ")
    }

    /// The value after (or before) `current` for ◀▶, skipping values
    /// `taken` refuses (colours of other figures). Wraps around. `None` when
    /// no other value is free.
    pub fn step(&self, id: &str, current: &str, forward: bool, taken: &dyn Fn(&str) -> bool) -> Option<String> {
        let o = self.option(id)?;
        let n = o.values.len();
        let start = o.index_of(current).unwrap_or(0);
        (1..n).map(|k| if forward { (start + k) % n } else { (start + n - k) % n }).map(|i| &o.values[i].id).find(|v| !taken(v)).cloned()
    }
}

/// The game-wide value of every option (hidden ones included).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Values(pub BTreeMap<String, String>);

impl Values {
    /// The value of `id`, else its default.
    pub fn get(&self, tree: &OptionTree, id: &str) -> String {
        self.0.get(id).cloned().or_else(|| tree.option(id).map(|o| o.default.clone())).unwrap_or_default()
    }
    pub fn set(&mut self, id: &str, value: &str) {
        self.0.insert(id.to_string(), value.to_string());
    }
}

/// A figure's own value of an option, or the game's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effective {
    /// "wie im Spiel": follows the game value (and the game's special rules,
    /// such as an AI bonus, which the game adds itself).
    Game(String),
    /// "eigener Wert": explicit; stays when the game value changes, even if
    /// equal to it; special rules do not apply on top.
    Own(String),
}

impl Effective {
    pub fn value(&self) -> &str {
        match self {
            Effective::Game(v) | Effective::Own(v) => v,
        }
    }
}

/// The explicit per-figure values (§5 "Pro Spieler überschreiben"). They
/// belong to the figure in this match and are saved with the match, not in
/// the account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Overrides(pub BTreeMap<SeatId, BTreeMap<String, String>>);

impl Overrides {
    pub fn effective(&self, tree: &OptionTree, values: &Values, seat: SeatId, id: &str) -> Effective {
        match self.0.get(&seat).and_then(|m| m.get(id)) {
            Some(v) => Effective::Own(v.clone()),
            None => Effective::Game(values.get(tree, id)),
        }
    }
    /// "✎ n eigene Regeln" of a figure.
    pub fn count(&self, seat: SeatId) -> usize {
        self.0.get(&seat).map_or(0, |m| m.len())
    }
    /// "2 abweichend" on the game-wide row.
    pub fn deviating(&self, id: &str) -> usize {
        self.0.values().filter(|m| m.contains_key(id)).count()
    }
    pub fn set(&mut self, seat: SeatId, id: &str, value: Option<&str>) {
        match value {
            Some(v) => {
                self.0.entry(seat).or_default().insert(id.to_string(), v.to_string());
            }
            None => {
                if let Some(m) = self.0.get_mut(&seat) {
                    m.remove(id);
                    if m.is_empty() {
                        self.0.remove(&seat);
                    }
                }
            }
        }
    }
    /// A removed figure takes its values along.
    pub fn remove_seat(&mut self, seat: SeatId) {
        self.0.remove(&seat);
    }
}

/// A change, as plain data: route it like a seat command (every machine of
/// the round applies it at the same frame) and apply it at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionChange {
    /// The game-wide value.
    Game { id: String, value: String },
    /// A figure's own value; `None` = back to "wie im Spiel".
    Seat { seat: SeatId, id: String, value: Option<String> },
}

/// Values + overrides: what a game keeps in its match state and saves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionState {
    #[serde(default)]
    pub values: Values,
    #[serde(default)]
    pub overrides: Overrides,
}

impl OptionState {
    /// Apply a change (from this machine or the network). Returns whether it
    /// changed anything.
    pub fn apply(&mut self, change: &OptionChange) -> bool {
        match change {
            OptionChange::Game { id, value } => {
                let before = self.values.0.insert(id.clone(), value.clone());
                before.as_deref() != Some(value)
            }
            OptionChange::Seat { seat, id, value } => {
                let before = self.overrides.0.get(seat).and_then(|m| m.get(id)).cloned();
                self.overrides.set(*seat, id, value.as_deref());
                before != *value
            }
        }
    }
}

/// The map's quiet period (§6.1). Feed it every map value the player steps
/// to and the frame time; it says when (and to what) to switch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapDebounce {
    pending: Option<(String, String, u32)>,
}

impl MapDebounce {
    /// The player stepped option `id` (a [`OptionDef::map`] option) to `value`.
    pub fn set(&mut self, id: &str, value: &str) {
        self.pending = Some((id.to_string(), value.to_string(), 0));
    }
    /// "Karte: X …" while waiting: the option and value waited for.
    pub fn pending(&self) -> Option<(&str, &str)> {
        self.pending.as_ref().map(|(i, v, _)| (i.as_str(), v.as_str()))
    }
    /// Time passed. `Some((id, value))` once the value has been left alone for
    /// [`MAP_DEBOUNCE_MS`]: now autosave ("automatisch · vor Kartenwechsel")
    /// and carry the match over to the new map.
    pub fn tick(&mut self, ms: u32) -> Option<(String, String)> {
        let (_, _, t) = self.pending.as_mut()?;
        *t += ms;
        if *t >= MAP_DEBOUNCE_MS {
            let (i, v, _) = self.pending.take().expect("checked");
            return Some((i, v));
        }
        None
    }
    pub fn cancel(&mut self) {
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn onoff() -> Vec<Choice> {
        vec![Choice::new("off", "Aus"), Choice::new("on", "An")]
    }

    pub(crate) fn sample() -> OptionTree {
        OptionTree::new(vec![
            OptionDef::new(
                "mode",
                "Spielart",
                vec![Choice::new("versus", "Versus"), Choice::new("coop", "Koop"), Choice::new("dark", "Koop Dark World")],
                "versus",
            )
            .into(),
            OptionDef::new("wins", "Siege", vec![Choice::new("3", "3"), Choice::new("5", "5"), Choice::new("7", "7")], "5").when("mode", &["versus"]).into(),
            OptionDef::new("lives", "Extra-Leben", vec![Choice::new("1", "1"), Choice::new("3", "3")], "1").when("mode", &["coop", "dark"]).per_player().into(),
            OptionDef::new("map", "Turm", vec![Choice::new("a", "Heiliger Grund"), Choice::new("b", "Wolkenburg")], "a").map().into(),
            Submenu::new(
                "modifiers",
                "Modifier",
                vec![
                    OptionDef::new("arrows", "Startpfeile", vec![Choice::new("3", "3"), Choice::new("5", "5")], "3").per_player().into(),
                    OptionDef::new("extreme", "Extrem", onoff(), "off").when("mode", &["dark"]).into(),
                ],
            )
            .into(),
            Submenu::new(
                "mods",
                "Mods",
                vec![
                    Submenu::new(
                        "more",
                        "Mehr Pfeiltypen",
                        vec![
                            OptionDef::new("more_on", "Mod", onoff(), "off").into(),
                            OptionDef::new("slow", "Zeitlupe", onoff(), "off").when("more_on", &["on"]).into(),
                        ],
                    )
                    .toggle("more_on")
                    .into(),
                    Submenu::new("big", "Große Köpfe", vec![OptionDef::new("big_on", "Mod", onoff(), "on").into()]).toggle("big_on").into(),
                ],
            )
            .into(),
        ])
        .with_summary(&["mode", "wins"])
    }

    #[test]
    fn dependent_options_hide_and_keep_their_values() {
        let t = sample();
        let mut v = Values::default();
        let ids = |v: &Values| t.visible(v, &[]).iter().map(|n| n.id().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&v), ["mode", "wins", "map", "modifiers", "mods"]);
        v.set("wins", "7");
        v.set("mode", "coop");
        assert_eq!(ids(&v), ["mode", "lives", "map", "modifiers", "mods"]);
        v.set("mode", "versus");
        assert_eq!(v.get(&t, "wins"), "7", "a hidden value comes back");
        assert_eq!(t.tab_summary(&v), "Versus · 7");
    }

    #[test]
    fn submenu_rows_summarise_and_empty_submenus_go_up() {
        let t = sample();
        let mut v = Values::default();
        let sub = |id: &str| match t.nodes.iter().find(|n| n.id() == id) {
            Some(Node::Submenu(s)) => s.clone(),
            _ => panic!(),
        };
        assert_eq!(t.summary(&v, &sub("modifiers")), SubmenuSummary::Default);
        assert_eq!(t.summary(&v, &sub("mods")), SubmenuSummary::Mods { on: 1, of: 2 });
        v.set("arrows", "5");
        assert_eq!(t.summary(&v, &sub("modifiers")), SubmenuSummary::Changed(1));
        let path = vec!["mods".to_string(), "more".to_string()];
        assert_eq!(t.visible(&v, &path).len(), 1, "the mod's setting shows only while it is on");
        v.set("more_on", "on");
        assert_eq!(t.visible(&v, &path).len(), 2);
        assert_eq!(t.path_labels(&path), ["Mods", "Mehr Pfeiltypen"]);
        let mut only_dark = OptionTree::new(vec![Submenu::new("x", "X", vec![OptionDef::new("e", "E", onoff(), "off").when("m", &["dark"]).into()]).into()]);
        only_dark.nodes.push(OptionDef::new("m", "M", vec![Choice::new("dark", "D"), Choice::new("v", "V")], "dark").into());
        let mut w = Values::default();
        assert_eq!(only_dark.valid_path(&w, &["x".into()]), ["x"]);
        w.set("m", "v");
        assert!(only_dark.valid_path(&w, &["x".into()]).is_empty(), "emptied by a change: one level up");
    }

    #[test]
    fn own_values_are_explicit_and_stay() {
        let t = sample();
        let mut s = OptionState::default();
        assert_eq!(s.overrides.effective(&t, &s.values, 2, "arrows"), Effective::Game("3".into()));
        s.apply(&OptionChange::Seat { seat: 2, id: "arrows".into(), value: Some("3".into()) });
        assert_eq!(s.overrides.effective(&t, &s.values, 2, "arrows"), Effective::Own("3".into()), "equal to the game value, still its own");
        s.apply(&OptionChange::Game { id: "arrows".into(), value: "5".into() });
        assert_eq!(s.overrides.effective(&t, &s.values, 2, "arrows"), Effective::Own("3".into()));
        assert_eq!(s.overrides.effective(&t, &s.values, 1, "arrows"), Effective::Game("5".into()));
        assert_eq!((s.overrides.count(2), s.overrides.deviating("arrows")), (1, 1));
        s.apply(&OptionChange::Seat { seat: 2, id: "arrows".into(), value: None });
        assert_eq!(s.overrides.effective(&t, &s.values, 2, "arrows"), Effective::Game("5".into()));
        assert_eq!(s.overrides.count(2), 0);
    }

    #[test]
    fn stepping_skips_taken_values_and_maps_wait() {
        let t =
            OptionTree::new(vec![OptionDef::new("c", "Farbe", ["red", "blue", "green", "pink"].iter().map(|c| Choice::new(*c, *c)).collect(), "red").into()]);
        let taken = |v: &str| v == "blue" || v == "green";
        assert_eq!(t.step("c", "red", true, &taken).as_deref(), Some("pink"));
        assert_eq!(t.step("c", "red", false, &taken).as_deref(), Some("pink"));
        assert_eq!(t.step("c", "pink", true, &taken).as_deref(), Some("red"));
        let mut d = MapDebounce::default();
        d.set("map", "b");
        assert_eq!(d.tick(1000), None);
        d.set("map", "c");
        assert_eq!(d.tick(1000), None, "every step starts the wait again");
        assert_eq!(d.pending(), Some(("map", "c")));
        assert_eq!(d.tick(200), Some(("map".into(), "c".into())));
        assert_eq!(d.tick(5000), None);
    }
}
