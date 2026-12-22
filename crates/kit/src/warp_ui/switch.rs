//! The Spiel wechseln tab (docs/warp-menu.md §8): the covers of every other
//! warp game the whole round can play together, the ones last played with
//! exactly these players first, and the ones that do not fit, with the reason.

use crate::warp::{Availability, KvStore, player_set_key};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Who is in the round, per machine, as the switch list needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// The names of the players at this machine who play (control a figure).
    /// Players who only watch do not count (§8).
    pub players: Vec<String>,
    /// The games this machine can play ([`crate::warp::WarpMessage::Playable`]);
    /// `None` for this machine (its [`Availability`] list is used).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub games: Option<Vec<String>>,
}

/// Why a game is not offered for this round.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "why")]
pub enum Unfit {
    /// More players than the game takes ("nur bis 4 Spieler").
    TooManyPlayers { max: u32 },
    /// More players at one machine than the game plays locally.
    TooManyLocal { max: u32 },
    /// These players (their machines) do not have it ("Robin fehlt das Spiel").
    Missing { players: Vec<String> },
    /// Cannot take over an online round (`warp_online = false`).
    NotOnline,
    /// Not playable on this machine (no build, no game files).
    NotHere,
}

impl Unfit {
    pub fn text(&self) -> String {
        use crate::i18n::{Arg, format, text};
        match self {
            Unfit::TooManyPlayers { max } => format("wz-ui-unfit-players", &[("max", Arg::from(*max))]),
            Unfit::TooManyLocal { max } => format("wz-ui-unfit-local", &[("max", Arg::from(*max))]),
            Unfit::Missing { players } => format("wz-ui-unfit-missing", &[("players", Arg::from(&players.join(", ")))]),
            Unfit::NotOnline => text("wz-ui-unfit-online"),
            Unfit::NotHere => text("wz-ui-unfit-here"),
        }
    }
}

/// One cover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    pub id: String,
    pub name: String,
    /// Installed here (else the launcher installs it on the way).
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfit: Option<Unfit>,
}

/// The tab's content.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchList {
    /// "Zuletzt mit genau euch gespielt", the newest first.
    pub recent: Vec<Cover>,
    /// "Alle anderen", by name.
    pub others: Vec<Cover>,
    /// Folded away at the end, each with its reason, not selectable.
    pub hidden: Vec<Cover>,
    /// The players who count ("alle N (Namen)").
    pub players: Vec<String>,
}

impl SwitchList {
    /// "wie viele Spiele für diese Runde passen" (the tab's mini summary).
    pub fn fitting(&self) -> usize {
        self.recent.len() + self.others.len()
    }
}

/// Build the list. `here`: this machine's [`crate::warp::local_availability`];
/// `machines[0]` is this machine (its `games` ignored), the others report
/// their playable games; `recent`: [`recent_games`] of this player set.
pub fn switch_list(here: &[Availability], machines: &[Machine], current: &str, recent: &[String]) -> SwitchList {
    let online = machines.len() > 1;
    let players: Vec<String> = machines.iter().flat_map(|m| m.players.iter().cloned()).collect();
    let total = players.len() as u32;
    let max_of = |a: &Availability| if online { a.online_players } else { a.local_players };
    let most_local = machines.iter().map(|m| m.players.len() as u32).max().unwrap_or(0);
    let mut fit = Vec::new();
    let mut hidden = Vec::new();
    for a in here.iter().filter(|a| a.id != current && a.warp == Some(true)) {
        let unfit = if !a.playable() {
            Some(Unfit::NotHere)
        } else if online && a.warp_online == Some(false) {
            Some(Unfit::NotOnline)
        } else if let Some(max) = max_of(a).filter(|m| total > *m) {
            Some(Unfit::TooManyPlayers { max })
        } else if let Some(max) = a.local_players.filter(|m| most_local > *m) {
            Some(Unfit::TooManyLocal { max })
        } else {
            let missing: Vec<String> = machines
                .iter()
                .skip(1)
                .filter(|m| !m.games.as_ref().is_some_and(|g| g.iter().any(|x| *x == a.id)))
                .flat_map(|m| m.players.iter().cloned())
                .collect();
            (!missing.is_empty()).then_some(Unfit::Missing { players: missing })
        };
        let cover = Cover { id: a.id.clone(), name: a.name.clone(), installed: a.installed, unfit: unfit.clone() };
        if unfit.is_some() { hidden.push(cover) } else { fit.push(cover) }
    }
    let by_name = |a: &Cover, b: &Cover| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id));
    fit.sort_by(by_name);
    hidden.sort_by(by_name);
    let mut recent_covers = Vec::new();
    for id in recent {
        if let Some(i) = fit.iter().position(|c| c.id == *id) {
            recent_covers.push(fit.remove(i));
        }
    }
    SwitchList { recent: recent_covers, others: fit, hidden, players }
}

const RECENT_KEY: &str = "_wz.warp-recent";
/// How many games a player set remembers.
pub const RECENT_KEEP: usize = 8;

/// The games this exact player set played last, the newest first. Read from
/// every player's store; the newest record wins.
pub fn recent_games<S: AsRef<str>>(stores: &[&dyn KvStore], players: &[S]) -> Vec<String> {
    let key = player_set_key(players);
    stores
        .iter()
        .filter_map(|s| s.get(RECENT_KEY))
        .filter_map(|v| v.get(&key).cloned())
        .max_by_key(|v| v.get("updated_at").and_then(Value::as_i64).unwrap_or(0))
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.get("games").cloned().unwrap_or(Value::Null)).ok())
        .unwrap_or_default()
}

/// Record that this player set plays `game` now (on every warp and start).
pub fn record_played<S: AsRef<str>>(stores: &mut [&mut dyn KvStore], players: &[S], game: &str) -> crate::Result<()> {
    let key = player_set_key(players);
    let ro: Vec<&dyn KvStore> = stores.iter().map(|s| &**s as &dyn KvStore).collect();
    let mut games = recent_games(&ro, players);
    games.retain(|g| g != game);
    games.insert(0, game.to_string());
    games.truncate(RECENT_KEEP);
    let entry = json!({ "games": games, "updated_at": crate::unix_now() });
    for s in stores.iter_mut() {
        let mut all = s.get(RECENT_KEY).filter(Value::is_object).unwrap_or_else(|| json!({}));
        all[&key] = entry.clone();
        s.set(RECENT_KEY, all)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn a(id: &str, online: Option<u32>, local: Option<u32>) -> Availability {
        Availability {
            id: id.into(),
            name: id.to_uppercase(),
            installed: true,
            version: None,
            data_present: true,
            runs_here: true,
            warp: Some(true),
            warp_online: None,
            online_players: online,
            local_players: local,
        }
    }

    #[test]
    fn only_games_the_whole_round_can_play() {
        let here = vec![
            a("archers", Some(8), Some(4)),
            a("brawl", Some(12), Some(12)),
            a("yr", Some(8), Some(1)),
            a("duel", Some(2), Some(2)),
            a("self", None, None),
        ];
        let me = Machine { players: vec!["Robin".into(), "Kim".into(), "Sam".into()], games: None };
        let lone = Machine { players: vec!["Noa".into()], games: Some(vec!["brawl".into(), "yr".into()]) };
        let watcher = Machine { players: vec![], games: Some(vec![]) };
        let l = switch_list(&here, &[me, lone, watcher], "self", &["brawl".into(), "gone".into()]);
        assert_eq!(l.recent.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["brawl"]);
        assert!(l.others.is_empty());
        let why: BTreeMap<&str, Unfit> = l.hidden.iter().map(|c| (c.id.as_str(), c.unfit.clone().unwrap())).collect();
        assert_eq!(why["duel"], Unfit::TooManyPlayers { max: 2 });
        assert_eq!(why["yr"], Unfit::TooManyLocal { max: 1 }, "three at one machine");
        assert_eq!(why["archers"], Unfit::Missing { players: vec!["Noa".into()] }, "a watcher without the game does not count");
        assert_eq!(l.players.len(), 4);
        assert_eq!(l.fitting(), 1);
    }

    #[test]
    fn recent_games_per_player_set() {
        let mut s1: BTreeMap<String, Value> = BTreeMap::new();
        let mut s2: BTreeMap<String, Value> = BTreeMap::new();
        {
            let mut st: Vec<&mut dyn KvStore> = vec![&mut s1, &mut s2];
            record_played(&mut st, &["a", "b"], "brawl").unwrap();
            record_played(&mut st, &["a", "b"], "archers").unwrap();
            record_played(&mut st, &["b", "a"], "brawl").unwrap();
            record_played(&mut st, &["a"], "yr").unwrap();
        }
        let ro: Vec<&dyn KvStore> = vec![&s2];
        assert_eq!(recent_games(&ro, &["a", "b"]), ["brawl", "archers"]);
        assert_eq!(recent_games(&ro, &["a"]), ["yr"]);
    }
}
