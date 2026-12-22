//! The online party (2026-11-17): friends on other devices join this
//! launcher's party before a game starts. The leader (who asked them)
//! starts a game; the room it hosts reaches every member's launcher, which
//! joins it at once with its own local players — in warp mode when the
//! leader warped. Server side: `crates/server/src/party.rs`.
//!
//! The party's game list follows the same rules as the warp menu's switch
//! list (docs/warp-menu.md §8): only games all these players can play
//! together (players in all, players at one device, every device has the
//! game), the ones played last with exactly these players first, the rest
//! folded away with the reason — reachable, not removed.

use crate::app::{App, warps};
use crate::tr::{t, tr};
use std::path::PathBuf;
use warpzone_kit::warp::{FileKv, Handoff, HandoffPlayer, HandoffRoom, KvStore, player_set_key};
use warpzone_kit::warp_ui::switch::{Unfit, recent_games, record_played};
use warpzone_protocol::api::{PartyInfo, PartyStart, PartyUpdate, ServerEvent};
use warpzone_protocol::descriptor::GameDescriptor;

/// The online party as this launcher knows it.
#[derive(Default)]
pub struct Online {
    pub party: Option<PartyInfo>,
    /// Invitations not answered yet: (party, from).
    pub invites: Vec<(String, String)>,
    /// What was last sent with `PUT /party/me` (sent again only when it changes).
    sent: Option<PartyUpdate>,
}

impl Online {
    /// The other devices of the party (not this account's).
    pub fn others<'a>(&'a self, me: &'a str) -> impl Iterator<Item = &'a warpzone_protocol::api::PartyMember> + 'a {
        self.party.iter().flat_map(|p| p.members.iter()).filter(move |m| m.username != me)
    }
}

/// Who plays, for the game list: players per device and the games of the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    /// Players at this device (at least the current player).
    pub here: u32,
    /// The other devices: (players there, names, their games).
    pub remote: Vec<(u32, Vec<String>, Vec<String>)>,
}

impl Round {
    pub fn total(&self) -> u32 {
        self.here + self.remote.iter().map(|r| r.0).sum::<u32>()
    }

    /// Worth sorting the library for: more than one player.
    pub fn filters(&self) -> bool {
        self.total() > 1
    }

    /// Why `d` does not fit this round (`None`: it fits).
    pub fn unfit(&self, id: &str, d: &GameDescriptor) -> Option<Unfit> {
        let c = d.capabilities();
        let local = c.local_players.unwrap_or(1);
        if self.remote.is_empty() {
            return (self.here > local).then_some(Unfit::TooManyLocal { max: local });
        }
        let online = c.online_players.filter(|_| c.online_now);
        let Some(max) = online else { return Some(Unfit::NotOnline) };
        if self.total() > max {
            return Some(Unfit::TooManyPlayers { max });
        }
        let most_local = self.remote.iter().map(|r| r.0).chain([self.here]).max().unwrap_or(1);
        if most_local > local {
            return Some(Unfit::TooManyLocal { max: local });
        }
        let missing: Vec<String> = self.remote.iter().filter(|r| !r.2.iter().any(|g| g == id)).flat_map(|r| r.1.clone()).collect();
        (!missing.is_empty()).then_some(Unfit::Missing { players: missing })
    }
}

fn recent_path() -> PathBuf {
    warpzone_core::paths::home().join("launcher-recent.json")
}

/// The games this exact set of players played last from this launcher, newest first.
pub fn recent_for(set: &[String]) -> Vec<String> {
    let kv = FileKv::open(&recent_path());
    recent_games(&[&kv as &dyn KvStore], set)
}

pub fn record(set: &[String], game: &str) {
    let mut kv = FileKv::open(&recent_path());
    if let Err(e) = record_played(&mut [&mut kv as &mut dyn KvStore], set, game) {
        log::warn!("recent games: {e}");
    }
}

impl App {
    /// The players of this round, as the game list and the recent games see them.
    pub fn round(&self) -> Round {
        let me = self.my_username();
        let remote = self
            .oparty
            .others(&me)
            .map(|m| {
                let names = if m.players.is_empty() { vec![m.username.clone()] } else { m.players.clone() };
                (names.len() as u32, names, m.games.clone())
            })
            .collect();
        Round { here: (self.party.seats.len() as u32).max(1), remote }
    }

    /// The player set's key parts: local account ids (guests as ""), and
    /// `@name` for every player at another device.
    pub fn player_set(&self) -> Vec<String> {
        let mut v: Vec<String> = if self.party.is_empty() { vec![self.social.account.clone()] } else { self.party.seats.iter().map(|s| s.account.clone().unwrap_or_default()).collect() };
        for (_, names, _) in self.round().remote {
            v.extend(names.into_iter().map(|n| format!("@{n}")));
        }
        v
    }

    pub fn recent_games(&self) -> Vec<String> {
        let set = self.player_set();
        let key = player_set_key(&set);
        if self.recent_cache.as_ref().is_some_and(|(k, _)| *k == key) {
            return self.recent_cache.as_ref().map(|(_, v)| v.clone()).unwrap_or_default();
        }
        recent_for(&set)
    }

    pub fn note_played(&mut self, game: &str) {
        let set = self.player_set();
        record(&set, game);
        self.recent_cache = Some((player_set_key(&set), recent_for(&set)));
    }

    fn my_username(&self) -> String {
        self.social_account().and_then(|a| a.username.clone()).unwrap_or_default()
    }

    /// Leading an online party with someone else in it.
    pub fn leads_online(&self) -> bool {
        let me = self.my_username();
        self.oparty.party.as_ref().is_some_and(|p| p.leader == me && p.members.len() > 1)
    }

    /// The local party changed (or the games here did): the server learns
    /// what this device brings, and the recent list is read again.
    pub fn party_changed(&mut self) {
        self.recent_cache = None;
        if self.oparty.party.is_none() {
            return;
        }
        let players: Vec<String> =
            self.party.seats.iter().map(|s| s.account.as_deref().map_or_else(|| t("lc-party-guest"), |a| self.account_name(a))).collect();
        let games: Vec<String> = self.games.iter().filter(|g| g.runs_here()).map(|g| g.desc.id.clone()).collect();
        let u = PartyUpdate { players, games, device: warpzone_core::sync::device_name() };
        if self.oparty.sent.as_ref() == Some(&u) {
            return;
        }
        self.oparty.sent = Some(u.clone());
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.party_update(&u).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| match r {
                Ok(p) => app.oparty.party = Some(p),
                Err(e) => log::debug!("party update: {e}"),
            })
        });
    }

    /// The account's party as the server has it (polling started, account switched).
    pub fn load_online_party(&mut self) {
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.party().map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| {
                if app.social.account != id {
                    return;
                }
                if let Ok(p) = r {
                    app.oparty.party = p;
                    app.oparty.sent = None;
                    app.party_changed();
                }
            })
        });
    }

    /// Party events from the long poll.
    pub fn party_event(&mut self, e: &ServerEvent, quiet: bool) {
        match e {
            ServerEvent::PartyInvite { party, from } => {
                if !self.oparty.invites.iter().any(|(p, _)| p == party) {
                    self.oparty.invites.push((party.clone(), from.clone()));
                }
                if !quiet {
                    let s = tr!("lc-online-invited", name = from);
                    if self.hidden { crate::system::notify(&t("lc-party-title"), &s) } else { self.toast(s) }
                }
            }
            ServerEvent::PartyChanged { party } => {
                let joined = self.oparty.party.as_ref().map(|p| p.members.len()).unwrap_or(0) < party.members.len();
                self.oparty.party = Some(party.clone());
                self.oparty.invites.retain(|(p, _)| *p != party.id);
                if joined {
                    self.oparty.sent = None;
                    self.party_changed();
                }
                self.recent_cache = None;
            }
            ServerEvent::PartyEnded { party } => {
                if self.oparty.party.as_ref().is_some_and(|p| p.id == *party) {
                    self.oparty.party = None;
                    self.oparty.sent = None;
                    if !quiet {
                        self.toast(t("lc-online-ended"));
                    }
                }
                self.oparty.invites.retain(|(p, _)| p != party);
                self.recent_cache = None;
            }
            ServerEvent::PartyRoom { game, room, code, invite, warp, .. } if !quiet => self.follow_leader(game, room, code, invite, *warp),
            _ => {}
        }
    }

    /// The leader hosted a room: join it with this device's players.
    fn follow_leader(&mut self, game: &str, room: &str, code: &str, invite: &str, warp: bool) {
        if self.games.iter().any(|g| g.running) {
            self.toast(tr!("lc-online-room-busy", game = self.game_title(game)));
            return;
        }
        self.note_played(game);
        let can_warp = self.games.iter().find(|g| g.desc.id == game).is_some_and(|g| g.installed.is_some() && warps(&g.desc));
        if warp && can_warp {
            let room = HandoffRoom { id: room.to_string(), host: false, code: code.to_string(), invite: invite.to_string() };
            let path = self.party_handoff(game, Some(room));
            self.launch_with(game, crate::warp::Request { game: game.to_string(), handoff: path, players: None }.game_args());
            return;
        }
        let secret = warpzone_core::launch::parse_invite(invite).and_then(|(_, s)| s);
        let code = (!code.is_empty()).then(|| code.to_string());
        let account = Some(self.social.account.clone());
        self.join_as(account, game, room, false, code, secret);
    }

    fn game_title(&self, id: &str) -> String {
        self.games.iter().find(|g| g.desc.id == id).map(|g| g.desc.name.clone()).unwrap_or_else(|| id.to_string())
    }

    /// A hand-off with the local party (or the current player), every answered
    /// input, and `room`. `None` when there is nothing to hand over.
    pub fn party_handoff(&mut self, game: &str, room: Option<HandoffRoom>) -> Option<String> {
        let ids: Vec<String> = self.account_ids_here();
        self.party.retain_accounts(&ids);
        if self.party.is_empty() && room.is_none() {
            return None;
        }
        let players: Vec<HandoffPlayer> = if self.party.is_empty() {
            vec![HandoffPlayer { account: self.social.account.clone(), device: "keyboard".into(), seat: 0 }]
        } else {
            self.party_for_games().players().into_iter().map(|p| HandoffPlayer { account: p.account, device: p.device, seat: p.seat }).collect()
        };
        let h = Handoff { from: "warpzone".into(), to: game.to_string(), players, room, created: warpzone_protocol::now(), seamless: None, inputs: self.party.inputs() };
        match h.write() {
            Ok(path) => Some(path.display().to_string()),
            Err(e) => {
                log::warn!("party hand-off: {e}");
                None
            }
        }
    }

    fn account_ids_here(&self) -> Vec<String> {
        self.players.list.iter().map(|a| a.id.clone()).collect()
    }

    /// The leader starts `game`: the server is told first, so the room the
    /// game hosts reaches the others.
    pub fn party_start(&mut self, game: &str, warp: bool) {
        let (accounts, id, s) = (self.accounts.clone(), self.social.account.clone(), PartyStart { game: game.to_string(), warp });
        // The game's room comes seconds later; this is quicker.
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.party_start(&s).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| {
                if let Err(e) = r {
                    app.toast(tr!("lc-online-failed", error = e));
                }
            })
        });
    }

    /// Ask a friend into the party.
    pub fn party_invite(&mut self, name: &str) {
        let (accounts, id, name) = (self.accounts.clone(), self.social.account.clone(), name.to_string());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.party_invite(&name).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| match r {
                Ok(p) => {
                    app.oparty.party = Some(p);
                    app.toast(tr!("lc-online-asked", name = name));
                    app.party_changed();
                }
                Err(e) => app.toast(tr!("lc-online-failed", error = e)),
            })
        });
    }

    /// Answer an invitation.
    pub fn party_answer(&mut self, party: &str, yes: bool) {
        self.oparty.invites.retain(|(p, _)| p != party);
        let (accounts, id, party) = (self.accounts.clone(), self.social.account.clone(), party.to_string());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| {
                if yes { api.party_join(&party).map(Some) } else { api.party_decline(&party).map(|_| None) }.map_err(|e| e.to_string())
            });
            Box::new(move |app: &mut App| match r {
                Ok(Some(p)) => {
                    app.toast(tr!("lc-online-joined", name = p.leader.clone()));
                    app.oparty.party = Some(p);
                    app.oparty.sent = None;
                    app.party_changed();
                }
                Ok(None) => {}
                Err(e) => app.toast(tr!("lc-online-failed", error = e)),
            })
        });
    }

    /// Leave the party, or as its leader take `name` out.
    pub fn party_leave(&mut self, name: Option<String>) {
        if name.is_none() {
            self.oparty.party = None;
            self.oparty.sent = None;
            self.recent_cache = None;
        }
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.party_leave(name.as_deref()).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| {
                if let Err(e) = r {
                    app.toast(tr!("lc-online-failed", error = e));
                }
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `local` players on one screen; `online`: a tier-2 game with rooms of that size.
    fn desc(local: u32, online: Option<u32>) -> GameDescriptor {
        let mut toml = format!("id = \"g\"\nname = \"G\"\ntagline = \"t\"\nlocal_players = {local}\n");
        if let Some(n) = online {
            toml += &format!("tier = 2\n[rooms]\nmax_players = {n}\n");
        }
        toml::from_str(&toml).unwrap()
    }

    #[test]
    fn which_games_fit_the_round() {
        let couch4 = desc(4, Some(8));
        let solo = desc(1, None);
        let two = Round { here: 2, remote: vec![] };
        assert_eq!(two.unfit("g", &couch4), None);
        assert_eq!(two.unfit("g", &solo), Some(Unfit::TooManyLocal { max: 1 }));
        // Online: every device must have it, and all players must fit.
        let online = Round { here: 2, remote: vec![(3, vec!["Kim".into(), "Mo".into(), "Lu".into()], vec!["g".into()]), (1, vec!["Robin".into()], vec![])] };
        assert_eq!(online.total(), 6);
        assert_eq!(online.unfit("g", &couch4), Some(Unfit::Missing { players: vec!["Robin".into()] }));
        assert_eq!(online.unfit("g", &solo), Some(Unfit::NotOnline));
        let small = desc(4, Some(4));
        assert_eq!(online.unfit("g", &small), Some(Unfit::TooManyPlayers { max: 4 }));
        let one = Round { here: 1, remote: vec![] };
        assert!(!one.filters());
    }

    #[test]
    fn recent_games_per_player_set() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("r.json");
        let mut kv = FileKv::open(&path);
        let set = vec!["a".to_string(), "@kim".to_string()];
        record_played(&mut [&mut kv as &mut dyn KvStore], &set, "x").unwrap();
        record_played(&mut [&mut kv as &mut dyn KvStore], &set, "y").unwrap();
        let kv = FileKv::open(&path);
        assert_eq!(recent_games(&[&kv as &dyn KvStore], &["@kim".to_string(), "a".to_string()]), ["y", "x"]);
        assert!(recent_games(&[&kv as &dyn KvStore], &["a".to_string()]).is_empty());
    }
}
