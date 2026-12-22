//! Online parties (2026-11-17): players on different devices who play
//! together. The launcher's *Who plays?* adds friends to its party; the
//! leader's launcher then starts a game, and the room the leader hosts for it
//! reaches every member as [`ServerEvent::PartyRoom`], so their launchers
//! join it at once with their own local players.
//!
//! Memory only, like rooms and presence. A member who stops polling for
//! events is dropped after [`MEMBER_TTL`]; a party ends when its leader
//! leaves or is dropped, or when nobody but the leader is left in it and
//! nobody is asked any more. Only friends of the leader can be asked.

use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};
use crate::state::{AppState, principal_account};
use axum::Json;
use axum::extract::{Path, State};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use warpzone_protocol::api::*;

/// A member counts as here this long after its last poll or update.
pub const MEMBER_TTL: Duration = Duration::from_secs(90);
/// An unanswered invitation.
pub const INVITE_TTL: Duration = Duration::from_secs(600);
/// The leader's start waits this long for its room.
pub const START_TTL: Duration = Duration::from_secs(300);
/// Devices in one party (members and open invitations).
pub const MAX_MEMBERS: usize = 12;

#[derive(Clone, Debug)]
struct Member {
    account: i64,
    info: PartyMember,
    seen: Instant,
}

#[derive(Clone, Debug)]
struct Party {
    id: String,
    leader: i64,
    members: Vec<Member>,
    /// (account, username, when)
    invited: Vec<(i64, String, Instant)>,
    /// The leader's start: (game, warp, when).
    start: Option<(String, bool, Instant)>,
}

impl Party {
    fn info(&self) -> PartyInfo {
        PartyInfo {
            id: self.id.clone(),
            leader: self.members.iter().find(|m| m.account == self.leader).map(|m| m.info.username.clone()).unwrap_or_default(),
            members: self.members.iter().map(|m| m.info.clone()).collect(),
            invited: self.invited.iter().map(|(_, n, _)| n.clone()).collect(),
        }
    }

    fn accounts(&self) -> Vec<i64> {
        self.members.iter().map(|m| m.account).collect()
    }

    fn over(&self) -> bool {
        !self.members.iter().any(|m| m.account == self.leader) || (self.members.len() < 2 && self.invited.is_empty())
    }
}

/// Events to send: (account, event).
pub type Out = Vec<(i64, ServerEvent)>;

#[derive(Default)]
pub struct Parties {
    by_id: HashMap<String, Party>,
    of: HashMap<i64, String>,
    next: u64,
}

impl Parties {
    fn changed(p: &Party, out: &mut Out) {
        let info = p.info();
        for a in p.accounts() {
            out.push((a, ServerEvent::PartyChanged { party: info.clone() }));
        }
    }

    fn end(&mut self, id: &str, out: &mut Out) {
        if let Some(p) = self.by_id.remove(id) {
            for a in p.accounts() {
                self.of.remove(&a);
                out.push((a, ServerEvent::PartyEnded { party: id.to_string() }));
            }
        }
    }

    /// After a member went: end the party when it is over, else tell the rest.
    fn settle(&mut self, id: &str, out: &mut Out) {
        let Some(p) = self.by_id.get(id) else { return };
        if p.over() {
            self.end(id, out);
        } else {
            Self::changed(p, out);
        }
    }

    pub fn info_of(&self, account: i64) -> Option<PartyInfo> {
        self.of.get(&account).and_then(|id| self.by_id.get(id)).map(Party::info)
    }

    /// `leader` asks `target` (a friend; checked by the caller). Makes the
    /// party when the leader has none.
    pub fn invite(&mut self, leader: i64, leader_name: &str, target: i64, target_name: &str, now: Instant) -> Result<(PartyInfo, Out), ApiError> {
        let mut out = Vec::new();
        let id = match self.of.get(&leader) {
            Some(id) => id.clone(),
            None => {
                self.next += 1;
                let id = format!("p{}{:x}", self.next, rand::random::<u32>());
                let me = Member { account: leader, info: PartyMember { username: leader_name.to_string(), ..Default::default() }, seen: now };
                self.by_id.insert(id.clone(), Party { id: id.clone(), leader, members: vec![me], invited: Vec::new(), start: None });
                self.of.insert(leader, id.clone());
                id
            }
        };
        let p = self.by_id.get_mut(&id).expect("party");
        if p.leader != leader {
            return Err(ApiError::forbidden("only the party's leader invites"));
        }
        if p.members.iter().any(|m| m.account == target) {
            return Ok((p.info(), out));
        }
        if !p.invited.iter().any(|(a, _, _)| *a == target) {
            if p.members.len() + p.invited.len() >= MAX_MEMBERS {
                return Err(ApiError::conflict("the party is full"));
            }
            p.invited.push((target, target_name.to_string(), now));
        }
        out.push((target, ServerEvent::PartyInvite { party: id.clone(), from: leader_name.to_string() }));
        Self::changed(p, &mut out);
        Ok((p.info(), out))
    }

    pub fn join(&mut self, account: i64, username: &str, id: &str, now: Instant) -> Result<(PartyInfo, Out), ApiError> {
        let mut out = Vec::new();
        let asked = self.by_id.get(id).is_some_and(|p| p.invited.iter().any(|(a, _, _)| *a == account));
        if !asked {
            return Err(ApiError::not_found("no invitation to that party"));
        }
        if self.of.get(&account).is_some_and(|mine| mine != id) {
            self.leave(account, &mut out);
        }
        let p = self.by_id.get_mut(id).ok_or_else(|| ApiError::not_found("that party is over"))?;
        p.invited.retain(|(a, _, _)| *a != account);
        p.members.push(Member { account, info: PartyMember { username: username.to_string(), ..Default::default() }, seen: now });
        self.of.insert(account, id.to_string());
        Self::changed(p, &mut out);
        Ok((p.info(), out))
    }

    pub fn decline(&mut self, account: i64, id: &str) -> Out {
        let mut out = Vec::new();
        if let Some(p) = self.by_id.get_mut(id) {
            let n = p.invited.len();
            p.invited.retain(|(a, _, _)| *a != account);
            if p.invited.len() != n {
                self.settle(id, &mut out);
            }
        }
        out
    }

    /// `account` leaves its party (the leader leaving ends it).
    pub fn leave(&mut self, account: i64, out: &mut Out) {
        let Some(id) = self.of.remove(&account) else { return };
        let Some(p) = self.by_id.get_mut(&id) else { return };
        p.members.retain(|m| m.account != account);
        out.push((account, ServerEvent::PartyEnded { party: id.clone() }));
        self.settle(&id, out);
    }

    /// The leader takes `target` out (a member or an open invitation).
    pub fn remove(&mut self, leader: i64, target: i64) -> Result<Out, ApiError> {
        let mut out = Vec::new();
        let id = self.of.get(&leader).cloned().ok_or_else(|| ApiError::not_found("you are in no party"))?;
        let p = self.by_id.get_mut(&id).expect("party");
        if p.leader != leader {
            return Err(ApiError::forbidden("only the party's leader takes players out"));
        }
        p.invited.retain(|(a, _, _)| *a != target);
        if p.members.iter().any(|m| m.account == target) && target != leader {
            self.leave(target, &mut out);
        } else {
            self.settle(&id, &mut out);
        }
        Ok(out)
    }

    pub fn update(&mut self, account: i64, u: PartyUpdate, now: Instant) -> Result<(PartyInfo, Out), ApiError> {
        let mut out = Vec::new();
        let id = self.of.get(&account).cloned().ok_or_else(|| ApiError::not_found("you are in no party"))?;
        let p = self.by_id.get_mut(&id).expect("party");
        let m = p.members.iter_mut().find(|m| m.account == account).expect("member");
        m.seen = now;
        let before = m.info.clone();
        m.info.players = u.players.into_iter().take(16).map(|n| n.chars().take(40).collect()).collect();
        m.info.games = u.games.into_iter().take(500).filter(|g| warpzone_protocol::names::valid_slug(g)).collect();
        m.info.device = u.device.chars().take(40).collect();
        if m.info != before {
            Self::changed(p, &mut out);
        }
        Ok((p.info(), out))
    }

    pub fn start(&mut self, account: i64, s: PartyStart, now: Instant) -> Result<(), ApiError> {
        let id = self.of.get(&account).ok_or_else(|| ApiError::not_found("you are in no party"))?;
        let p = self.by_id.get_mut(id).expect("party");
        if p.leader != account {
            return Err(ApiError::forbidden("only the party's leader starts games"));
        }
        p.start = Some((s.game, s.warp, now));
        Ok(())
    }

    /// `host` hosted a room of `game`: when it leads a party that started that
    /// game from the launcher, the others join.
    pub fn room_hosted(&mut self, host: i64, game: &str, room: &str, code: &str, invite: &str, now: Instant) -> Out {
        let Some(p) = self.of.get(&host).and_then(|id| self.by_id.get_mut(id)) else { return Vec::new() };
        if p.leader != host {
            return Vec::new();
        }
        let Some((_, warp, _)) = p.start.take_if(|(g, _, at)| g == game && now.duration_since(*at) < START_TTL) else { return Vec::new() };
        p.accounts()
            .into_iter()
            .filter(|a| *a != host)
            .map(|a| {
                (a, ServerEvent::PartyRoom { party: p.id.clone(), game: game.to_string(), room: room.to_string(), code: code.to_string(), invite: invite.to_string(), warp })
            })
            .collect()
    }

    pub fn touch(&mut self, account: i64, now: Instant) {
        if let Some(m) = self.of.get(&account).and_then(|id| self.by_id.get_mut(id)).and_then(|p| p.members.iter_mut().find(|m| m.account == account)) {
            m.seen = now;
        }
    }

    pub fn sweep(&mut self, now: Instant) -> Out {
        let mut out = Vec::new();
        let ids: Vec<String> = self.by_id.keys().cloned().collect();
        for id in ids {
            let Some(p) = self.by_id.get_mut(&id) else { continue };
            let n = p.invited.len();
            p.invited.retain(|(_, _, at)| now.duration_since(*at) < INVITE_TTL);
            let gone: Vec<i64> = p.members.iter().filter(|m| now.duration_since(m.seen) >= MEMBER_TTL).map(|m| m.account).collect();
            let invites_changed = p.invited.len() != n;
            for a in &gone {
                self.leave(*a, &mut out);
            }
            if gone.is_empty() && invites_changed {
                self.settle(&id, &mut out);
            }
        }
        out
    }
}

fn send(state: &AppState, out: Out) {
    for (a, e) in out {
        state.events.push(&principal_account(a), e);
    }
}

fn local_account(auth: &Auth) -> Result<&Account, ApiError> {
    let acc = auth.account()?;
    if acc.username.contains('@') {
        return Err(ApiError::forbidden("parties stay on your home server"));
    }
    Ok(acc)
}

pub async fn get(State(state): State<AppState>, auth: Auth) -> ApiResult<Option<PartyInfo>> {
    let acc = auth.account()?;
    Ok(Json(state.parties.lock().unwrap().info_of(acc.id)))
}

pub async fn invite(State(state): State<AppState>, auth: Auth, Json(req): Json<PartyInviteRequest>) -> ApiResult<PartyInfo> {
    let acc = local_account(&auth)?.clone();
    let (target, name) = crate::friends::friend_by_name(&state, acc.id, &req.username)?;
    let (info, out) = state.parties.lock().unwrap().invite(acc.id, &acc.username, target, &name, Instant::now())?;
    send(&state, out);
    Ok(Json(info))
}

pub async fn join(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<PartyInfo> {
    let acc = local_account(&auth)?.clone();
    let (info, out) = state.parties.lock().unwrap().join(acc.id, &acc.username, &id, Instant::now())?;
    send(&state, out);
    Ok(Json(info))
}

pub async fn decline(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?;
    let out = state.parties.lock().unwrap().decline(acc.id, &id);
    send(&state, out);
    Ok(Json(serde_json::json!({})))
}

pub async fn leave(State(state): State<AppState>, auth: Auth, Json(req): Json<PartyLeave>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?.clone();
    let out = match req.username {
        None => {
            let mut out = Vec::new();
            state.parties.lock().unwrap().leave(acc.id, &mut out);
            out
        }
        Some(name) => {
            let target = crate::friends::account_by_name(&state, &name)?;
            state.parties.lock().unwrap().remove(acc.id, target)?
        }
    };
    send(&state, out);
    Ok(Json(serde_json::json!({})))
}

pub async fn update(State(state): State<AppState>, auth: Auth, Json(req): Json<PartyUpdate>) -> ApiResult<PartyInfo> {
    let acc = auth.account()?;
    let (info, out) = state.parties.lock().unwrap().update(acc.id, req, Instant::now())?;
    send(&state, out);
    Ok(Json(info))
}

pub async fn start(State(state): State<AppState>, auth: Auth, Json(req): Json<PartyStart>) -> ApiResult<serde_json::Value> {
    let acc = auth.account()?;
    state.parties.lock().unwrap().start(acc.id, req, Instant::now())?;
    Ok(Json(serde_json::json!({})))
}

/// rooms::create: a room the leader hosted.
pub fn room_hosted(state: &AppState, host: i64, game: &str, room: &str, code: &str, invite: &str) {
    let out = state.parties.lock().unwrap().room_hosted(host, game, room, code, invite, Instant::now());
    send(state, out);
}

pub fn touch(state: &AppState, account: i64) {
    state.parties.lock().unwrap().touch(account, Instant::now());
}

pub fn sweep(state: &AppState) {
    let out = state.parties.lock().unwrap().sweep(Instant::now());
    send(state, out);
}

/// Account deletion.
pub fn purge_account(state: &AppState, account: i64) {
    let mut out = Vec::new();
    state.parties.lock().unwrap().leave(account, &mut out);
    send(state, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events_for(out: &Out, a: i64) -> Vec<&ServerEvent> {
        out.iter().filter(|(x, _)| *x == a).map(|(_, e)| e).collect()
    }

    #[test]
    fn invite_join_start_and_room() {
        let mut ps = Parties::default();
        let t0 = Instant::now();
        let (info, out) = ps.invite(1, "ada", 2, "kim", t0).unwrap();
        assert_eq!((info.leader.as_str(), info.invited.clone()), ("ada", vec!["kim".to_string()]));
        assert!(matches!(events_for(&out, 2)[0], ServerEvent::PartyInvite { from, .. } if from == "ada"));
        // Kim is not a member yet: Kim cannot start or update.
        assert!(ps.update(2, PartyUpdate::default(), t0).is_err());
        assert!(ps.join(3, "robin", &info.id, t0).is_err(), "not asked");
        let (info, out) = ps.join(2, "kim", &info.id, t0).unwrap();
        assert_eq!(info.members.len(), 2);
        assert!(info.invited.is_empty());
        assert_eq!(events_for(&out, 1).len(), 1, "the leader hears it");
        assert!(ps.start(2, PartyStart { game: "g".into(), warp: true }, t0).is_err(), "only the leader starts");
        // A room before any start: nobody follows (a game hosting by itself).
        assert!(ps.room_hosted(1, "g", "r0", "", "", t0).is_empty());
        ps.start(1, PartyStart { game: "g".into(), warp: true }, t0).unwrap();
        assert!(ps.room_hosted(1, "other", "r1", "", "", t0).is_empty(), "another game's room");
        let out = ps.room_hosted(1, "g", "r2", "abcd", "warpzone://join/r2#s", t0);
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0], (2, ServerEvent::PartyRoom { room, warp: true, .. }) if room == "r2"));
        assert!(ps.room_hosted(1, "g", "r3", "", "", t0).is_empty(), "a start is used once");
        // Kim tells what Kim brings.
        let (info, out) = ps.update(2, PartyUpdate { players: vec!["Kim".into(), "Mo".into()], games: vec!["g".into(), "Bad Slug!".into()], device: "Deck".into() }, t0).unwrap();
        assert_eq!(info.members[1].games, vec!["g".to_string()]);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn leaving_and_going_quiet() {
        let mut ps = Parties::default();
        let t0 = Instant::now();
        let (info, _) = ps.invite(1, "ada", 2, "kim", t0).unwrap();
        ps.join(2, "kim", &info.id, t0).unwrap();
        ps.invite(1, "ada", 3, "robin", t0).unwrap();
        ps.join(3, "robin", &info.id, t0).unwrap();
        // Kim leaves: the others hear it.
        let mut out = Vec::new();
        ps.leave(2, &mut out);
        assert!(matches!(events_for(&out, 2)[0], ServerEvent::PartyEnded { .. }));
        assert_eq!(ps.info_of(1).unwrap().members.len(), 2);
        // Robin stops polling: dropped; the leader alone ends the party.
        ps.touch(1, t0 + MEMBER_TTL);
        let out = ps.sweep(t0 + MEMBER_TTL + Duration::from_secs(1));
        assert!(events_for(&out, 3).iter().any(|e| matches!(e, ServerEvent::PartyEnded { .. })));
        assert!(ps.info_of(1).is_none(), "nobody left but the leader");
        // A leader who leaves ends it for everybody.
        let (info, _) = ps.invite(1, "ada", 2, "kim", t0).unwrap();
        ps.join(2, "kim", &info.id, t0).unwrap();
        let mut out = Vec::new();
        ps.leave(1, &mut out);
        assert!(ps.info_of(2).is_none());
        assert!(events_for(&out, 2).iter().any(|e| matches!(e, ServerEvent::PartyEnded { .. })));
        // Joining another party leaves the old one; a declined invite ends a party of one.
        let (a, _) = ps.invite(1, "ada", 2, "kim", t0).unwrap();
        let (b, _) = ps.invite(3, "robin", 2, "kim", t0).unwrap();
        ps.join(2, "kim", &a.id, t0).unwrap();
        ps.join(2, "kim", &b.id, t0).unwrap();
        assert!(ps.info_of(1).is_none());
        assert_eq!(ps.info_of(2).unwrap().leader, "robin");
        let (c, _) = ps.invite(5, "mo", 6, "lu", t0).unwrap();
        ps.decline(6, &c.id);
        assert!(ps.info_of(5).is_none());
        // The leader takes a member out.
        let out = ps.remove(3, 2).unwrap();
        assert!(events_for(&out, 2).iter().any(|e| matches!(e, ServerEvent::PartyEnded { .. })));
        assert!(ps.info_of(3).is_none());
    }
}
