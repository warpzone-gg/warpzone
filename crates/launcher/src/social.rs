//! The Friends page, and the local account the social pages work for: a
//! computer can have several accounts (Players), and friends, achievements and
//! uploads belong to one of them.
//!
//! While the launcher runs it long-polls `/events` for the account shown here.
//! That is also what makes the account "online" for its friends (the server
//! counts it for 70 s), so it is one account at a time: a family computer does
//! not show everybody online because the launcher is in the background.
//! The queue is read with a cursor of our own, so games of the same account lose nothing.
//!
//! There is no free text anywhere: names, codes, and nothing else.

use crate::app::{ACCENT2, App, MUTED, OK, Tab, WARN, card, display, keyboard_hint};
use crate::players::LocalAccount;
use crate::system;
use crate::tr::{t, tr};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use warpzone_core::accounts::PRIMARY;
use warpzone_core::api::Api;
use warpzone_protocol::api::{FriendInfo, FriendList, PresenceUpdate, RoomInfo, ServerEvent};
use warpzone_protocol::names::{FRIEND_CODE_LEN, normalize_code};

/// How long a failed long poll waits.
const RETRY: Duration = Duration::from_secs(15);

/// What is being asked before it happens.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    Remove(String),
    Block(String),
    Rotate,
}

/// The account in view and what the server said about it.
pub struct Social {
    /// A local account id ([`warpzone_core::accounts::PRIMARY`] or another).
    pub account: String,
    pub list: Option<FriendList>,
    pub code: Option<String>,
    /// Rooms as this account sees them, friends-only rooms too.
    pub rooms: Vec<RoomInfo>,
    /// Arrived with the controller: the first friend's game to join takes the focus once it
    /// shows (its room may come a moment after the list), until then.
    pub focus_join_until: Option<std::time::Instant>,
    pub add_input: String,
    pub busy: bool,
    pub error: Option<String>,
    pub confirm: Option<Confirm>,
    /// Bumped to end the running event thread.
    generation: Arc<AtomicU64>,
    polling: Option<String>,
}

impl Default for Social {
    fn default() -> Self {
        Social {
            focus_join_until: None,
            account: PRIMARY.to_string(),
            list: None,
            code: None,
            rooms: Vec::new(),
            add_input: String::new(),
            busy: false,
            error: None,
            confirm: None,
            generation: Arc::new(AtomicU64::new(0)),
            polling: None,
        }
    }
}

impl Social {
    fn forget(&mut self) {
        self.list = None;
        self.code = None;
        self.rooms.clear();
        self.error = None;
        self.confirm = None;
    }

    /// Is `name` a friend of the account in view?
    pub fn is_friend(&self, name: &str) -> bool {
        self.list.as_ref().is_some_and(|l| l.friends.iter().any(|f| f.username == name))
    }
}

/// A friend's room among those listed: hosted by them or with them in it.
pub fn room_of<'a>(rooms: &'a [RoomInfo], friend: &str) -> Option<&'a RoomInfo> {
    rooms.iter().find(|r| r.host == friend || r.members.iter().any(|m| m == friend))
}

/// Online first, then by name.
pub fn sort_friends(f: &mut [FriendInfo]) {
    f.sort_by_cached_key(|x| (!x.online, x.username.to_lowercase()));
}

/// What a friend is up to: `game_name` turns a game id into its name.
pub fn presence_line(f: &FriendInfo, game_name: impl Fn(&str) -> String) -> String {
    match (f.online, f.away, &f.game) {
        (true, false, Some(g)) => tr!("lc-friends-playing", game = game_name(g)),
        (true, true, Some(g)) => tr!("lc-friends-playing-away", game = game_name(g)),
        (true, false, None) => t("lc-friends-online"),
        (true, true, None) => t("lc-friends-away"),
        _ => t("lc-friends-offline"),
    }
}

/// What one's friends see of oneself: the three states, with the same words
/// everywhere (docs/guidelines.md#friends).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnState {
    Online,
    Away,
    Invisible,
}

impl OwnState {
    pub fn of(list: &FriendList) -> Self {
        if list.appear_offline {
            Self::Invisible
        } else if list.away {
            Self::Away
        } else {
            Self::Online
        }
    }

    /// The whole state goes out each time, so no device keeps a stale half.
    fn update(self, game: Option<String>) -> PresenceUpdate {
        PresenceUpdate { appear_offline: Some(self == Self::Invisible), away: Some(self == Self::Away), game }
    }
}

/// Which request the add box makes of what was typed, if it can be one: a friend
/// code has a fixed length and alphabet, and spaces and dashes do not count.
pub fn code_of(input: &str) -> Option<String> {
    let code = normalize_code(input);
    warpzone_protocol::names::is_code(&code, FRIEND_CODE_LEN).then_some(code)
}

/// Apply an event to the list. Returns whether the list needs loading again,
/// which the events that change who is on it do.
pub fn apply_event(list: &mut FriendList, e: &ServerEvent) -> bool {
    match e {
        ServerEvent::FriendPresence { username, online, game, away, .. } => {
            if let Some(f) = list.friends.iter_mut().find(|f| f.username == *username) {
                f.online = *online;
                f.game = game.clone().filter(|_| *online);
                f.away = *away && *online;
                sort_friends(&mut list.friends);
                return false;
            }
            true
        }
        ServerEvent::FriendRequest { .. } | ServerEvent::FriendAccepted { .. } => true,
        _ => false,
    }
}

#[derive(Debug)]
enum Act {
    Request { input: String, code: bool },
    Answer(i64, bool),
    Remove(String),
    Block(String),
    Unblock(String),
    Rotate,
    State(OwnState),
    Join(Box<RoomInfo>),
    PartyInvite(String),
}

impl App {
    /// The account the social pages show, if it is still on this computer.
    pub(crate) fn social_account(&self) -> Option<LocalAccount> {
        self.players.list.iter().find(|a| a.id == self.social.account).cloned()
    }

    /// Another account for the social pages: the computer's player switch
    /// (2026-11-06). Games started from now on play and save as this
    /// player, and the launcher's own settings are theirs.
    pub(crate) fn pick_account(&mut self, id: String) {
        // With two or more seated: the main player for this combination.
        self.remember_main(&id);
        if id == self.social.account {
            return;
        }
        if let Err(e) = self.accounts.set_active(&id) {
            self.toast(e);
            return;
        }
        self.switch_player_settings(&self.accounts.save_id(&id));
        if let Some(a) = self.players.list.iter().find(|a| a.id == id) {
            self.toast(tr!("lc-player-switched", name = a.name()));
        }
        self.social.account = id;
        self.social.forget();
        self.trophies.forget();
        match self.tab {
            Tab::Friends => self.load_friends(),
            Tab::Achievements => self.load_achievements(),
            Tab::Replays => self.load_replays(),
            _ => {}
        }
    }

    /// Choose the account, when there is more than one to choose from.
    pub(crate) fn account_picker(&mut self, ui: &mut egui::Ui) {
        if self.players.list.len() < 2 {
            return;
        }
        let list = self.players.list.clone();
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("lc-social-account")).color(MUTED));
            for a in &list {
                if ui.selectable_label(a.id == self.social.account, a.name()).clicked() {
                    pick = Some(a.id.clone());
                }
            }
        });
        if let Some(id) = pick {
            self.pick_account(id);
        }
    }

    /// Friends, code and rooms of the account in view.
    pub fn load_friends(&mut self) {
        let id = self.social.account.clone();
        self.load_players(false);
        if self.social_account().is_some_and(|a| !a.linked()) {
            self.social.forget();
            return;
        }
        self.social.busy = true;
        let accounts = self.accounts.clone();
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| {
                let mut list = api.friends().map_err(|e| e.to_string())?;
                sort_friends(&mut list.friends);
                let code = api.friend_code().ok().map(|c| c.code);
                let rooms = crate::app::rooms_for(&api).unwrap_or_default();
                Ok((list, code, rooms))
            });
            Box::new(move |app: &mut App| {
                if app.social.account != id {
                    return;
                }
                app.social.busy = false;
                match r {
                    Ok((list, code, rooms)) => {
                        app.social.list = Some(list);
                        app.social.code = code;
                        app.social.rooms = rooms;
                        app.social.error = None;
                    }
                    Err(e) => app.social.error = Some(e),
                }
            })
        });
    }

    /// Keep one long poll running for the account in view (called every frame).
    pub(crate) fn keep_polling(&mut self) {
        let want = (self.online == Some(true)).then(|| self.social_account()).flatten().filter(LocalAccount::linked).map(|a| a.id);
        if want == self.social.polling {
            return;
        }
        let generation = self.social.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.social.polling = want.clone();
        let Some(id) = want else {
            self.oparty = Default::default();
            return;
        };
        self.load_online_party();
        let (accounts, jobs, stop) = (self.accounts.clone(), self.jobs.clone(), self.social.generation.clone());
        std::thread::spawn(move || {
            let mut after = 0;
            // What is in the queue from before we started is old news: no toasts.
            let mut first = true;
            // One `Api` for as long as it works: it keeps its login.
            let mut api: Option<Api> = None;
            while stop.load(Ordering::SeqCst) == generation {
                if api.is_none() {
                    api = accounts.api(&id).map_err(|e| log::debug!("events: {e}")).ok();
                }
                let events = match &api {
                    Some(a) => a.events(after, 25).map_err(|e| e.to_string()),
                    None => Err(String::new()),
                };
                match events {
                    Ok(r) => {
                        after = r.next;
                        let list: Vec<ServerEvent> = r.events.into_iter().map(|e| e.event).filter(|e| !matches!(e, ServerEvent::Unknown)).collect();
                        if !list.is_empty() && stop.load(Ordering::SeqCst) == generation {
                            let (id, quiet) = (id.clone(), first);
                            jobs.send(Box::new(move |app: &mut App| app.friend_events(&id, list, quiet)));
                        }
                        first = false;
                    }
                    Err(e) => {
                        log::debug!("events: {e}");
                        api = None;
                        std::thread::sleep(RETRY);
                    }
                }
            }
        });
    }

    fn friend_events(&mut self, id: &str, events: Vec<ServerEvent>, quiet: bool) {
        if self.social.account != id {
            return;
        }
        let mut reload = false;
        for e in &events {
            self.party_event(e, quiet);
            let said = match e {
                ServerEvent::FriendRequest { username, .. } => Some(tr!("lc-friends-request-from", name = username)),
                ServerEvent::FriendAccepted { username, .. } => Some(tr!("lc-friends-accepted", name = username)),
                _ => None,
            };
            if let Some(s) = said.filter(|_| !quiet) {
                if self.hidden {
                    system::notify(&t("lc-tab-friends"), &s);
                } else {
                    self.toast(s);
                }
            }
            reload |= match self.social.list.as_mut() {
                Some(l) => apply_event(l, e),
                None => false,
            };
        }
        // A friend who starts playing may have opened a room.
        let presence = events.iter().any(|e| matches!(e, ServerEvent::FriendPresence { .. }));
        if reload || (presence && self.tab == Tab::Friends) {
            self.load_friends();
        }
    }

    /// The game this computer is playing, for the presence friends see.
    fn running_game(&self) -> Option<String> {
        self.games.iter().find(|g| g.running).map(|g| g.desc.id.clone())
    }

    /// Tell friends what the account in view plays now (a game started or ended).
    /// A missing game means not playing, so this is the one place that says it.
    pub(crate) fn report_presence(&mut self) {
        if self.online != Some(true) || self.shots.is_some() || !self.social_account().is_some_and(|a| a.linked()) {
            return;
        }
        let (accounts, id, game) = (self.accounts.clone(), self.social.account.clone(), self.running_game());
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.set_presence(&PresenceUpdate { appear_offline: None, away: None, game }).map_err(|e| e.to_string()));
            Box::new(move |_: &mut App| {
                if let Err(e) = r {
                    log::debug!("presence: {e}");
                }
            })
        });
    }

    fn game_name(&self, id: &str) -> String {
        self.games.iter().find(|g| g.desc.id == id).map(|g| g.desc.name.clone()).unwrap_or_else(|| id.to_string())
    }

    pub(crate) fn friends_tab(&mut self, ui: &mut egui::Ui) {
        let mut act: Option<Act> = None;
        let first_focus = std::mem::take(&mut self.pad.wants_focus);
        if first_focus {
            self.social.focus_join_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
        }
        ui.horizontal(|ui| {
            ui.heading(t("lc-tab-friends"));
            if self.social.busy {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.pad.active() {
                    crate::pad::glyph(ui, crate::pad::Glyph::Lt, 20.0);
                }
                if ui.add(egui::Button::new(t("lc-refresh")).sense(egui::Sense::CLICK)).clicked() {
                    self.load_friends();
                }
            });
        });
        self.account_picker(ui);
        let account = self.social_account();
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            if !self.players.loaded {
                ui.label(RichText::new(t("lc-loading")).color(MUTED));
                return;
            }
            let Some(account) = account.filter(LocalAccount::linked) else {
                card(ui, |ui| {
                    ui.label(RichText::new(t("lc-friends-need-name")).color(WARN));
                    if ui.button(t("lc-tab-players")).clicked() {
                        self.switch_tab(Tab::Players);
                    }
                });
                return;
            };
            if let Some(e) = &self.social.error {
                ui.label(RichText::new(tr!("lc-friends-failed", error = e)).color(WARN));
            }
            // The controller starts on a friend's game to join when there is one, not in the
            // name field (that needs the on-screen keyboard).
            let joinable = self.social.list.as_ref().is_some_and(|l| l.friends.iter().any(|f| room_of(&self.social.rooms, &f.username).is_some()));
            let pending = self.social.focus_join_until.is_some_and(|t| std::time::Instant::now() < t);
            // The online party (2026-11-17): invitations, and who is in it.
            self.party_card(ui);
            self.add_card(ui, first_focus && !joinable && !pending, &mut act);
            ui.add_space(6.0);
            self.incoming_card(ui, &mut act);
            let take = pending && joinable;
            if take {
                self.social.focus_join_until = None;
            }
            self.friends_card(ui, take, &mut act);
            ui.add_space(6.0);
            self.me_card(ui, &account, &mut act);
            self.outgoing_card(ui, &mut act);
            self.blocks_card(ui, &mut act);
        });
        if let Some(a) = act {
            self.friend_act(a);
        }
    }

    /// Invitations into a party, and the party this account is in.
    fn party_card(&mut self, ui: &mut egui::Ui) {
        let invites = self.oparty.invites.clone();
        let party = self.oparty.party.clone();
        if invites.is_empty() && party.is_none() {
            return;
        }
        let me = self.social_account().and_then(|a| a.username).unwrap_or_default();
        let mut answer: Option<(String, bool)> = None;
        let mut leave: Option<Option<String>> = None;
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-online-party-title")).font(display(18.0)).color(Color32::WHITE));
            for (id, from) in &invites {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr!("lc-online-invited", name = from)).color(ACCENT2).strong());
                    if crate::app::primary_button(ui, &t("lc-online-accept"), false).clicked() {
                        answer = Some((id.clone(), true));
                    }
                    if ui.button(t("lc-online-decline")).clicked() {
                        answer = Some((id.clone(), false));
                    }
                });
            }
            if let Some(p) = &party {
                let leader = p.leader == me;
                for m in &p.members {
                    ui.horizontal_wrapped(|ui| {
                        let players = if m.players.is_empty() { m.username.clone() } else { m.players.join(", ") };
                        let mut line = format!("{} · {players}", m.username);
                        if !m.device.is_empty() {
                            line += &format!(" · {}", m.device);
                        }
                        if m.username == p.leader {
                            line += &format!(" · {}", t("lc-online-leader"));
                        }
                        ui.label(RichText::new(line).color(if m.username == me { OK } else { Color32::WHITE }));
                        if leader && m.username != me && ui.small_button(t("lc-online-remove")).clicked() {
                            leave = Some(Some(m.username.clone()));
                        }
                    });
                }
                for n in &p.invited {
                    ui.label(RichText::new(tr!("lc-online-waiting", name = n)).color(MUTED));
                }
                ui.label(
                    RichText::new(if leader { t("lc-online-how-leader") } else { tr!("lc-online-how-member", name = p.leader.clone()) })
                        .color(MUTED)
                        .size(13.0),
                );
                if ui.button(t("lc-online-leave")).clicked() {
                    leave = Some(None);
                }
            }
        });
        ui.add_space(6.0);
        if let Some((id, yes)) = answer {
            self.party_answer(&id, yes);
        }
        if let Some(who) = leave {
            self.party_leave(who);
        }
    }

    fn add_card(&mut self, ui: &mut egui::Ui, focus: bool, act: &mut Option<Act>) {
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-friends-add")).font(display(18.0)).color(Color32::WHITE));
            ui.label(RichText::new(t("lc-friends-add-about")).color(MUTED).size(13.0));
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.social.add_input).hint_text(t("lc-friends-add-hint")).desired_width(240.0));
                if focus {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let typed = self.social.add_input.trim().to_string();
                let by_code = code_of(&typed).is_some();
                let by_name = !typed.is_empty();
                // One button: what was typed decides whether it is a friend code or a name.
                if ui.add_enabled(by_name, egui::Button::new(t("lc-friends-add-send"))).clicked() || (enter && by_name) {
                    *act = Some(Act::Request { input: typed.clone(), code: by_code });
                }
                if by_name {
                    ui.label(RichText::new(if by_code { t("lc-friends-add-as-code") } else { t("lc-friends-add-as-name") }).color(MUTED).size(13.0));
                }
                if crate::padcode::open_button(ui) {
                    self.open_pad_entry(crate::padcode::Target::Friend);
                }
            });
            keyboard_hint(ui);
        });
    }

    fn incoming_card(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let incoming = self.social.list.as_ref().map(|l| l.incoming.clone()).unwrap_or_default();
        if incoming.is_empty() {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-friends-incoming")).font(display(18.0)).color(ACCENT2));
            for r in &incoming {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&r.username).strong().size(16.0));
                    if ui.button(t("lc-friends-accept")).clicked() {
                        *act = Some(Act::Answer(r.id, true));
                    }
                    if ui.button(t("lc-friends-decline")).clicked() {
                        *act = Some(Act::Answer(r.id, false));
                    }
                    if ui.button(t("lc-friends-block")).clicked() {
                        self.social.confirm = Some(Confirm::Block(r.username.clone()));
                    }
                });
                self.confirm_row(ui, &r.username, act);
            }
        });
        ui.add_space(6.0);
    }

    /// "Really?" under the row it is about.
    fn confirm_row(&mut self, ui: &mut egui::Ui, name: &str, act: &mut Option<Act>) {
        let (text, then) = match &self.social.confirm {
            Some(Confirm::Remove(n)) if n == name => (tr!("lc-friends-remove-ask", name = name), Act::Remove(name.to_string())),
            Some(Confirm::Block(n)) if n == name => (tr!("lc-friends-block-ask", name = name), Act::Block(name.to_string())),
            _ => return,
        };
        ui.label(RichText::new(text).color(WARN));
        ui.horizontal(|ui| {
            if ui.button(t("lc-yes")).clicked() {
                *act = Some(then);
                self.social.confirm = None;
            }
            if ui.button(t("lc-cancel")).clicked() {
                self.social.confirm = None;
            }
        });
    }

    fn friends_card(&mut self, ui: &mut egui::Ui, focus_join: bool, act: &mut Option<Act>) {
        let mut focus_join = focus_join;
        let list = self.social.list.as_ref().map(|l| l.friends.clone()).unwrap_or_default();
        let online = list.iter().filter(|f| f.online).count();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("lc-tab-friends")).font(display(18.0)).color(Color32::WHITE));
                if !list.is_empty() {
                    ui.label(RichText::new(tr!("lc-friends-count", online = online, count = list.len())).color(MUTED).size(13.0));
                }
            });
            if list.is_empty() && self.social.list.is_some() {
                ui.label(RichText::new(t("lc-friends-none")).color(MUTED));
            }
            for f in &list {
                let room = room_of(&self.social.rooms, &f.username).cloned();
                ui.horizontal_wrapped(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    let col = match (f.online, f.away) {
                        (true, false) => OK,
                        (true, true) => WARN,
                        _ => Color32::from_rgb(92, 92, 120),
                    };
                    ui.painter().rect_filled(rect.shrink(2.0), 2, col);
                    ui.label(RichText::new(&f.username).strong().size(16.0).color(if f.online { Color32::WHITE } else { MUTED }));
                    ui.label(RichText::new(presence_line(f, |g| self.game_name(g))).color(if f.game.is_some() { ACCENT2 } else { MUTED }).size(13.0))
                        .on_hover_text(tr!("lc-friends-since", date = crate::tr::date(f.since)));
                    // Join is the thing to do; Remove and Block sit quietly at the right edge.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let quiet =
                            |ui: &mut egui::Ui, text: String| ui.add(egui::Button::new(RichText::new(text).size(13.0).color(crate::app::MUTED)).frame(false));
                        if quiet(ui, t("lc-friends-block")).clicked() {
                            self.social.confirm = Some(Confirm::Block(f.username.clone()));
                        }
                        if quiet(ui, t("lc-friends-remove")).clicked() {
                            self.social.confirm = Some(Confirm::Remove(f.username.clone()));
                        }
                        ui.add_space(12.0);
                        // Into this launcher's party: an online friend not in it yet.
                        let in_party =
                            self.oparty.party.as_ref().is_some_and(|p| p.members.iter().any(|m| m.username == f.username) || p.invited.contains(&f.username));
                        if f.online && !in_party && ui.button(t("lc-online-invite")).on_hover_text(t("lc-online-invite-tip")).clicked() {
                            *act = Some(Act::PartyInvite(f.username.clone()));
                        }
                        if let Some(r) = room {
                            // As on the Rooms tab: a game that is not here yet is installed first.
                            let have = self.games.iter().any(|g| g.desc.id == r.game && g.installed.is_some());
                            let b = if have {
                                crate::app::primary_button(ui, &t("lc-friends-join"), false)
                            } else {
                                ui.add(egui::Button::new(self.room_step(&r.game)).min_size(Vec2::new(110.0, 32.0)))
                            };
                            if std::mem::take(&mut focus_join) {
                                b.request_focus();
                            }
                            let clicked = b.clicked();
                            if clicked {
                                *act = Some(Act::Join(Box::new(r)));
                            }
                        }
                    });
                });
                self.confirm_row(ui, &f.username, act);
            }
        });
    }

    fn me_card(&mut self, ui: &mut egui::Ui, account: &LocalAccount, act: &mut Option<Act>) {
        card(ui, |ui| {
            ui.label(RichText::new(tr!("lc-friends-you", name = account.name())).font(display(18.0)).color(Color32::WHITE));
            if let Some(c) = self.social.code.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("lc-friends-your-code"));
                    ui.label(RichText::new(&c).font(display(22.0)).color(ACCENT2));
                    if ui.button(t("lc-friends-copy")).clicked() {
                        ui.ctx().copy_text(c.clone());
                        self.toast(t("lc-friends-copied"));
                    }
                    if ui.button(t("lc-friends-rotate")).clicked() {
                        self.social.confirm = Some(Confirm::Rotate);
                    }
                });
                crate::padcode::show(ui, &c, 22.0);
                ui.label(RichText::new(t("lc-friends-code-about")).color(MUTED).size(13.0));
            }
            if self.social.confirm == Some(Confirm::Rotate) {
                ui.label(RichText::new(t("lc-friends-rotate-ask")).color(WARN));
                ui.horizontal(|ui| {
                    if ui.button(t("lc-yes")).clicked() {
                        *act = Some(Act::Rotate);
                        self.social.confirm = None;
                    }
                    if ui.button(t("lc-cancel")).clicked() {
                        self.social.confirm = None;
                    }
                });
            }
            if let Some(now) = self.social.list.as_ref().map(OwnState::of) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("lc-friends-state"));
                    for (st, key) in [
                        (OwnState::Online, "lc-friends-state-online"),
                        (OwnState::Away, "lc-friends-state-away"),
                        (OwnState::Invisible, "lc-friends-state-invisible"),
                    ] {
                        if ui.selectable_label(now == st, t(key)).clicked() && now != st {
                            *act = Some(Act::State(st));
                        }
                    }
                });
                let about = match now {
                    OwnState::Online => "lc-friends-state-online-about",
                    OwnState::Away => "lc-friends-state-away-about",
                    OwnState::Invisible => "lc-friends-state-invisible-about",
                };
                ui.label(RichText::new(t(about)).color(MUTED).size(13.0));
            }
        });
        ui.add_space(6.0);
    }

    /// Requests that wait for an answer. Blocking stays silent, so one that will
    /// never get one looks the same.
    fn outgoing_card(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let outgoing = self.social.list.as_ref().map(|l| l.outgoing.clone()).unwrap_or_default();
        if outgoing.is_empty() {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-friends-outgoing")).font(display(18.0)).color(Color32::WHITE));
            for r in &outgoing {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&r.username).strong());
                    ui.label(RichText::new(tr!("lc-friends-sent-on", date = crate::tr::date(r.created))).color(MUTED).size(13.0));
                    if ui.button(t("lc-friends-withdraw")).clicked() {
                        *act = Some(Act::Answer(r.id, false));
                    }
                });
            }
        });
        ui.add_space(6.0);
    }

    fn blocks_card(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let blocks = self.social.list.as_ref().map(|l| l.blocks.clone()).unwrap_or_default();
        if blocks.is_empty() {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-friends-blocked")).font(display(18.0)).color(Color32::WHITE));
            ui.label(RichText::new(t("lc-friends-blocked-about")).color(MUTED).size(13.0));
            for b in &blocks {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&b.username).strong());
                    if ui.button(t("lc-friends-unblock")).clicked() {
                        *act = Some(Act::Unblock(b.username.clone()));
                    }
                });
            }
        });
    }

    /// A friend code entered with the controller (padcode.rs).
    pub fn friend_by_code(&mut self, code: String) {
        self.social.add_input = code.clone();
        self.friend_act(Act::Request { input: code, code: true });
    }

    fn friend_act(&mut self, a: Act) {
        let id = self.social.account.clone();
        if let Act::Join(r) = &a {
            let room = warpzone_core::federation::room_ref(r);
            self.join_as(Some(id), &r.game, &room, r.staged, None, None);
            return;
        }
        if let Act::PartyInvite(name) = &a {
            self.party_invite(name);
            return;
        }
        let game = self.running_game();
        let accounts = self.accounts.clone();
        self.social.busy = true;
        let say: fn(&Api, Act, Option<String>) -> warpzone_core::Result<Option<String>> = |api, a, game| {
            Ok(match a {
                Act::Request { input, code } => {
                    let r = if code { api.friend_request_by_code(&normalize_code(&input))? } else { api.friend_request(input.trim())? };
                    // A block shows as "sent" like anything else, on purpose.
                    Some(if r.status == "friends" { t("lc-friends-now") } else { t("lc-friends-sent") })
                }
                Act::Answer(id, accept) => {
                    api.answer_friend_request(id, accept)?;
                    None
                }
                Act::Remove(name) => {
                    api.remove_friend(&name)?;
                    None
                }
                Act::Block(name) => {
                    api.block(&name)?;
                    Some(tr!("lc-friends-blocked-done", name = name))
                }
                Act::Unblock(name) => {
                    api.unblock(&name)?;
                    None
                }
                Act::Rotate => {
                    api.rotate_friend_code()?;
                    Some(t("lc-friends-rotated"))
                }
                // The game goes with it: an update without one says "not playing".
                Act::State(st) => {
                    api.set_presence(&st.update(game))?;
                    None
                }
                Act::Join(_) | Act::PartyInvite(_) => None,
            })
        };
        let clear = matches!(a, Act::Request { .. });
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| say(&api, a, game).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| {
                app.social.busy = false;
                match r {
                    Ok(said) => {
                        if clear {
                            app.social.add_input.clear();
                        }
                        if let Some(s) = said {
                            app.toast(s);
                        }
                    }
                    Err(e) => app.toast(tr!("lc-friends-failed", error = e)),
                }
                app.load_friends();
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warpzone_protocol::api::{Audience, Entry, Spectators, Visibility};

    fn friend(name: &str, online: bool, game: Option<&str>) -> FriendInfo {
        FriendInfo { username: name.into(), server: None, since: 0, account_created: 0, online, game: game.map(String::from), away: false }
    }

    fn room(host: &str, members: &[&str]) -> RoomInfo {
        RoomInfo {
            since: Default::default(),
            id: "r1".into(),
            game: "g".into(),
            game_version: "1".into(),
            rules: None,
            name: "n".into(),
            host: host.into(),
            players: 1,
            max_players: 4,
            visibility: Visibility::Friends,
            entry: Entry::Open,
            audience: Audience::default(),
            ranked: false,
            staged: false,
            lockfile: None,
            preset: None,
            metadata: Default::default(),
            members: members.iter().map(|m| m.to_string()).collect(),
            created: 0,
            server: None,
            spectators: Spectators::Nobody,
            spectator_delay_s: 0,
            max_spectators: 16,
            spectator_count: 0,
            local_players: Vec::new(),
        }
    }

    #[test]
    fn online_friends_come_first() {
        let mut f = [friend("zed", true, None), friend("Amy", false, None), friend("bob", true, Some("g")), friend("adam", false, None)];
        sort_friends(&mut f);
        assert_eq!(f.map(|x| x.username), ["bob", "zed", "adam", "Amy"]);
    }

    #[test]
    fn a_friend_is_found_in_a_room_as_host_or_member() {
        let rooms = [room("ann", &["ann", "joe"])];
        assert!(room_of(&rooms, "ann").is_some() && room_of(&rooms, "joe").is_some() && room_of(&rooms, "sue").is_none());
    }

    #[test]
    fn says_what_a_friend_is_doing() {
        let name = |g: &str| format!("<{g}>");
        assert_eq!(presence_line(&friend("a", true, Some("g")), name), "playing <g>");
        assert_eq!(presence_line(&friend("a", true, None), name), "online");
        // A stale game does not outlive being online.
        assert_eq!(presence_line(&friend("a", false, Some("g")), name), "offline");
        let away = |game| FriendInfo { away: true, ..friend("a", true, game) };
        assert_eq!(presence_line(&away(None), name), "away");
        assert_eq!(presence_line(&away(Some("g")), name), "playing <g>, away");
    }

    #[test]
    fn three_states_of_ones_own() {
        let mut l = FriendList { friends: vec![], incoming: vec![], outgoing: vec![], blocks: vec![], appear_offline: false, away: false };
        assert_eq!(OwnState::of(&l), OwnState::Online);
        l.away = true;
        assert_eq!(OwnState::of(&l), OwnState::Away);
        l.appear_offline = true;
        assert_eq!(OwnState::of(&l), OwnState::Invisible, "invisible wins");
        let u = OwnState::Away.update(None);
        assert_eq!((u.appear_offline, u.away), (Some(false), Some(true)));
    }

    #[test]
    fn only_a_whole_code_is_a_code() {
        assert_eq!(code_of(" abcd-efgh-jkmn "), Some("ABCDEFGHJKMN".into()));
        assert_eq!(code_of("jan"), None);
        assert_eq!(code_of("ABCDEFGHJKM"), None);
    }

    #[test]
    fn presence_events_change_the_list_in_place() {
        let mut l = FriendList {
            friends: vec![friend("a", false, None), friend("b", true, None)],
            incoming: vec![],
            outgoing: vec![],
            blocks: vec![],
            appear_offline: false,
            away: false,
        };
        let on = ServerEvent::FriendPresence { username: "a".into(), server: None, online: true, game: Some("g".into()), away: true };
        assert!(!apply_event(&mut l, &on));
        assert_eq!((l.friends[0].username.as_str(), l.friends[0].game.as_deref(), l.friends[0].away), ("a", Some("g"), true));
        let off = ServerEvent::FriendPresence { username: "a".into(), server: None, online: false, game: Some("g".into()), away: true };
        assert!(!apply_event(&mut l, &off));
        let a = l.friends.iter().find(|f| f.username == "a").unwrap();
        assert_eq!((a.game.as_deref(), a.away), (None, false));
        // Somebody not on the list yet: load it.
        let new = ServerEvent::FriendPresence { username: "c".into(), server: None, online: true, game: None, away: false };
        assert!(apply_event(&mut l, &new));
        assert!(apply_event(&mut l, &ServerEvent::FriendRequest { id: 1, username: "d".into(), server: None }));
        assert!(!apply_event(&mut l, &ServerEvent::RoomClosed { room: "r".into() }));
    }
}
