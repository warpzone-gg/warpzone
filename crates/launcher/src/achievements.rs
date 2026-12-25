//! Achievements: what a game offers (its descriptor), what this computer knows an
//! account earned (its journal, which works offline) and what the server knows
//! (`/accounts/{name}/achievements`, public). [`rows`] puts the three together,
//! so a page can show locked, unlocked, hidden and whether the server has it yet.
//! The sending itself is `warpzone_core::sync::flush_all`, while the launcher runs.

use crate::app::{ACCENT2, App, GameState, MUTED, OK, WARN, badge, card, display};
use crate::tr::{t, tr};
use eframe::egui::{self, Color32, CornerRadius, RichText, TextureHandle, TextureOptions, Vec2};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use warpzone_core::achievements::Unlocked;
use warpzone_protocol::api::AchievementEntry;
use warpzone_protocol::descriptor::{AchievementScope, GameDescriptor};

/// Whether the server has an unlock.
#[derive(Clone, Debug, PartialEq)]
pub enum Sync {
    /// It does.
    Synced,
    /// It does, and this computer did not earn it: another device of the account did.
    OtherDevice,
    /// Not yet: it goes out the next time the journals do.
    Waiting,
    /// The server refused it (it may be a step behind the game), for this reason.
    Refused(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Locked,
    Unlocked { at: i64, sync: Sync },
}

/// One achievement of one account, ready to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub description: String,
    pub points: Option<u32>,
    /// Not shown by name until it is earned.
    pub hidden: bool,
    /// One player's, the group's who took part, or the whole game's.
    pub scope: AchievementScope,
    pub icon: Option<String>,
    pub state: State,
    /// Progress towards the descriptor's `goal`, as the server knows it (0.3.92).
    pub progress: Option<(u32, u32)>,
}

impl Row {
    pub fn unlocked(&self) -> bool {
        self.state != State::Locked
    }
}

/// What a page says about a game in one line.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Summary {
    pub unlocked: usize,
    pub total: usize,
    pub points: u32,
    pub points_total: u32,
    pub waiting: usize,
    pub refused: usize,
}

/// A descriptor's text in the first of `order` it has: the tag, its language
/// (`de` for `de-AT`), English, or whatever there is.
pub fn localized<'a>(texts: &'a BTreeMap<String, String>, order: &[String]) -> &'a str {
    warpzone_protocol::text::pick(texts, order).1
}

/// The achievements of `desc` for one account. `server` is `None` when the server
/// was not asked or did not answer: then what is on this computer is all there is.
/// Unlocked ones come first, newest on top, then locked ones as the game lists them,
/// hidden ones last. An id this catalog does not know yet (a game can be ahead of it)
/// still shows, under its id.
pub fn rows(desc: &GameDescriptor, local: &[Unlocked], server: Option<&[AchievementEntry]>, order: &[String]) -> Vec<Row> {
    // Entries with `unlocked` 0 carry only progress (0.3.92).
    let on_server = |id: &str| server.into_iter().flatten().find(|e| e.game == desc.id && e.id == id && e.unlocked > 0);
    let progress = |id: &str, goal: Option<u32>| {
        let p = server.into_iter().flatten().filter(|e| e.game == desc.id && e.id == id).map(|e| e.progress).max().unwrap_or(0);
        goal.map(|g| (p.min(g), g))
    };
    let state = |id: &str| -> State {
        let (mine, there) = (local.iter().find(|u| u.id == id), on_server(id));
        match (mine, there) {
            (Some(u), Some(e)) => State::Unlocked { at: u.at.min(e.unlocked), sync: Sync::Synced },
            (Some(u), None) => {
                let sync = match &u.refused {
                    Some(why) if !u.sent => Sync::Refused(why.clone()),
                    _ if u.sent => Sync::Synced,
                    _ => Sync::Waiting,
                };
                State::Unlocked { at: u.at, sync }
            }
            (None, Some(e)) => State::Unlocked { at: e.unlocked, sync: Sync::OtherDevice },
            (None, None) => State::Locked,
        }
    };
    let mut out: Vec<Row> = desc
        .achievements
        .iter()
        .map(|a| Row {
            id: a.id.clone(),
            name: localized(&a.name, order).to_string(),
            description: localized(&a.description, order).to_string(),
            points: a.points,
            hidden: a.hidden,
            scope: a.scope,
            icon: a.icon.clone(),
            state: state(&a.id),
            progress: progress(&a.id, a.goal),
        })
        .collect();
    let known: BTreeSet<&str> = desc.achievements.iter().map(|a| a.id.as_str()).collect();
    let mut extra: BTreeSet<&str> = local.iter().map(|u| u.id.as_str()).filter(|i| !known.contains(i)).collect();
    extra.extend(server.into_iter().flatten().filter(|e| e.game == desc.id && e.unlocked > 0 && !known.contains(e.id.as_str())).map(|e| e.id.as_str()));
    for id in extra {
        out.push(Row {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            points: None,
            hidden: false,
            scope: AchievementScope::Player,
            icon: None,
            state: state(id),
            progress: None,
        });
    }
    out.sort_by_key(|r| match &r.state {
        State::Unlocked { at, .. } => (0, -*at, r.hidden),
        State::Locked => (1, 0, r.hidden),
    });
    out
}

pub fn summary(rows: &[Row]) -> Summary {
    let mut s = Summary { total: rows.len(), ..Default::default() };
    for r in rows {
        s.points_total += r.points.unwrap_or(0);
        if let State::Unlocked { sync, .. } = &r.state {
            s.unlocked += 1;
            s.points += r.points.unwrap_or(0);
            s.waiting += (*sync == Sync::Waiting) as usize;
            s.refused += matches!(sync, Sync::Refused(_)) as usize;
        }
    }
    s
}

/// What the pages know about the account in view.
#[derive(Default)]
pub struct Trophies {
    /// Game → what this computer has.
    pub local: BTreeMap<String, Vec<Unlocked>>,
    /// All of the account's unlocks on the server, if it answered.
    pub server: Option<Vec<AchievementEntry>>,
    pub busy: bool,
    /// The game opened on the overview.
    pub open: Option<String>,
    /// Loaded icons, by `<game>/<id>` (`None`: loading, or none to be had).
    icons: HashMap<String, Option<TextureHandle>>,
}

impl Trophies {
    pub fn forget(&mut self) {
        self.local.clear();
        self.server = None;
    }

    pub fn rows_of(&self, desc: &GameDescriptor) -> Vec<Row> {
        let local = self.local.get(&desc.id).map(Vec::as_slice).unwrap_or(&[]);
        rows(desc, local, self.server.as_deref(), &crate::tr::order())
    }
}

/// Can `icon` (from a descriptor) be read from the game's folder? No way out of it.
fn safe_relative(icon: &str) -> bool {
    let p = std::path::Path::new(icon);
    !icon.contains('\\') && p.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
}

impl App {
    /// This account's achievements: its journals, and the server's list if it answers.
    pub fn load_achievements(&mut self) {
        let id = self.social.account.clone();
        let games: Vec<String> = self.games.iter().filter(|g| !g.desc.achievements.is_empty()).map(|g| g.desc.id.clone()).collect();
        let accounts = self.accounts.clone();
        let username = self.social_account().and_then(|a| a.username);
        self.trophies.busy = true;
        self.load_players(false);
        self.jobs.run(move || {
            let local = accounts.achievements(&id, &games);
            let server = username.and_then(|u| accounts.api(&id).ok().and_then(|api| api.achievements(&u, None).ok()));
            Box::new(move |app: &mut App| {
                if app.social.account != id {
                    return;
                }
                app.trophies.busy = false;
                match local {
                    Ok(l) => app.trophies.local = l,
                    Err(e) => app.toast(e),
                }
                app.trophies.server = server.map(|s| s.achievements.into_iter().chain(s.progress).collect());
            })
        });
    }

    /// Fetch an achievement's picture once: from the game's folder (else the
    /// server's copy), or its URL.
    fn achievement_icon(&mut self, game: &str, row: &Row) -> Option<TextureHandle> {
        let icon = row.icon.clone()?;
        let key = format!("{game}/{}", row.id);
        if let Some(t) = self.trophies.icons.get(&key) {
            return t.clone();
        }
        self.trophies.icons.insert(key.clone(), None);
        let dir = self.games.iter().find(|g| g.desc.id == game).and_then(|g| g.installed.as_ref()).map(|i| i.dir.clone());
        let api = self.api.clone();
        let (game_id, id) = (game.to_string(), row.id.clone());
        self.jobs.run(move || {
            let bytes = if icon.starts_with("https://") {
                api.fetch(&icon, 512 * 1024).ok()
            } else if safe_relative(&icon) {
                // The install folder first; else the copy `wz publish` put on the
                // server (2026-11-20), for games whose folder cannot be read here
                // (Android-only) or that are not installed.
                dir.and_then(|d| warpzone_core::install::find_file(&d, &icon)).and_then(|f| std::fs::read(f).ok()).or_else(|| {
                    let path = format!("/games/{}/achievements/{}/icon", warpzone_core::api::qs(&game_id), warpzone_core::api::qs(&id));
                    api.get_bytes_public(&path, 512 * 1024).ok().filter(|b| !b.is_empty())
                })
            } else {
                None
            };
            let img = bytes.and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.thumbnail(64, 64).to_rgba8());
            let image = img.map(|i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
            Box::new(move |app: &mut App| {
                if let Some(i) = image {
                    let tex = app.jobs_ctx().load_texture(format!("trophy-{key}"), i, TextureOptions::NEAREST);
                    app.trophies.icons.insert(key, Some(tex));
                }
            })
        });
        None
    }

    /// One game's list. `limit`: at most that many rows.
    fn trophy_rows(&mut self, ui: &mut egui::Ui, game: &str, rows: &[Row], limit: usize) {
        for r in rows.iter().take(limit) {
            let icon = self.achievement_icon(game, r);
            row(ui, r, icon.as_ref());
        }
    }

    /// The game page's card: the account's progress and the latest few.
    pub(crate) fn game_achievements(&mut self, ui: &mut egui::Ui, desc: &GameDescriptor) {
        const SHOWN: usize = 5;
        let rows = self.trophies.rows_of(desc);
        let s = summary(&rows);
        let mut all = false;
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-tab-achievements")).font(display(20.0)).color(Color32::WHITE));
            summary_line(ui, &s);
            ui.add_space(4.0);
            self.trophy_rows(ui, &desc.id, &rows, SHOWN);
            if rows.len() > SHOWN {
                all = ui.button(tr!("lc-achievements-all", count = rows.len())).clicked();
            }
        });
        if all {
            self.trophies.open = Some(desc.id.clone());
            self.switch_tab(crate::app::Tab::Achievements);
        }
    }

    pub(crate) fn achievements_tab(&mut self, ui: &mut egui::Ui) {
        let games: Vec<GameDescriptor> = self.games.iter().filter(|g| has_any(g, &self.trophies)).map(|g| g.desc.clone()).collect();
        let lists: Vec<(GameDescriptor, Vec<Row>)> = games.into_iter().map(|d| (self.trophies.rows_of(&d), d)).map(|(r, d)| (d, r)).collect();
        let waiting: usize = lists.iter().map(|(_, r)| summary(r).waiting).sum();
        let mut flush = false;
        let mut reload = false;
        ui.horizontal(|ui| {
            ui.heading(t("lc-tab-achievements"));
            if self.trophies.busy {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.pad.active() {
                    crate::pad::glyph(ui, crate::pad::Glyph::Lt, 20.0);
                }
                reload = ui.add(egui::Button::new(t("lc-refresh")).sense(egui::Sense::CLICK)).clicked();
                if waiting > 0 && self.online == Some(true) {
                    flush = ui.add(egui::Button::new(t("lc-achievements-send")).sense(egui::Sense::CLICK)).clicked();
                }
            });
        });
        self.account_picker(ui);
        if self.online != Some(true) {
            ui.label(RichText::new(t("lc-achievements-offline")).color(WARN).size(13.0));
        } else if self.social_account().is_some_and(|a| !a.linked()) {
            ui.label(RichText::new(t("lc-achievements-no-name")).color(WARN).size(13.0));
        }
        let focus = std::mem::take(&mut self.pad.wants_focus);
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            if lists.is_empty() {
                ui.label(RichText::new(t("lc-achievements-none")).color(MUTED));
            }
            for (i, (desc, rows)) in lists.iter().enumerate() {
                let open = self.trophies.open.as_deref() == Some(desc.id.as_str());
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let r = ui.button(if open { format!("− {}", desc.name) } else { format!("+ {}", desc.name) });
                        if focus && i == 0 {
                            r.request_focus();
                        }
                        if r.clicked() {
                            self.trophies.open = (!open).then(|| desc.id.clone());
                        }
                        summary_line(ui, &summary(rows));
                    });
                    if open {
                        ui.add_space(4.0);
                        self.trophy_rows(ui, &desc.id, rows, usize::MAX);
                    }
                });
                ui.add_space(6.0);
            }
        });
        if flush {
            self.flush_journals();
            self.load_achievements();
        }
        if reload {
            self.load_achievements();
        }
    }
}

/// Games the overview lists: with achievements in the catalog, or earned here.
fn has_any(g: &GameState, t: &Trophies) -> bool {
    !g.desc.hidden && !g.desc.achievements.is_empty() || t.local.get(&g.desc.id).is_some_and(|l| !l.is_empty())
}

fn summary_line(ui: &mut egui::Ui, s: &Summary) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr!("lc-achievements-progress", unlocked = s.unlocked, total = s.total)).color(MUTED).size(13.0));
        if s.points_total > 0 {
            ui.label(RichText::new(tr!("lc-achievements-points", points = s.points, total = s.points_total)).color(MUTED).size(13.0));
        }
        if s.waiting > 0 {
            badge(ui, &tr!("lc-achievements-waiting", count = s.waiting), WARN);
        }
        if s.refused > 0 {
            badge(ui, &tr!("lc-achievements-refused", count = s.refused), WARN);
        }
    });
}

/// One achievement. A locked hidden one gives nothing away, not even its icon.
fn row(ui: &mut egui::Ui, r: &Row, icon: Option<&TextureHandle>) {
    let secret = r.hidden && !r.unlocked();
    let unlocked = r.unlocked();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
        match icon.filter(|_| !secret) {
            Some(tex) => {
                let tint = if unlocked { Color32::WHITE } else { Color32::from_rgb(90, 90, 110) };
                egui::Image::new(tex).corner_radius(CornerRadius::same(6)).tint(tint).paint_at(ui, rect);
            }
            None => {
                let col = if unlocked { crate::app::WARP } else { Color32::from_rgb(92, 92, 120) };
                ui.painter().rect_filled(rect, 6, Color32::from_rgb(30, 30, 52));
                crate::features::icon(ui.painter(), rect.center(), 24.0, if secret { "fallback" } else { "achievements" }, col, Color32::from_rgb(30, 30, 52));
            }
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let name = if secret { t("lc-achievements-hidden") } else { r.name.clone() };
            ui.label(RichText::new(name).strong().color(if unlocked { Color32::WHITE } else { MUTED }));
            let about = if secret { t("lc-achievements-hidden-about") } else { r.description.clone() };
            if !about.is_empty() {
                ui.label(RichText::new(about).color(MUTED).size(13.0));
            }
            ui.horizontal_wrapped(|ui| {
                match &r.state {
                    State::Locked => match r.progress.filter(|(p, _)| *p > 0) {
                        Some((p, goal)) => badge(ui, &format!("{} · {p} / {goal}", t("lc-achievements-locked")), MUTED),
                        None => badge(ui, &t("lc-achievements-locked"), MUTED),
                    },
                    State::Unlocked { at, sync } => {
                        badge(ui, &tr!("lc-achievements-unlocked", date = crate::tr::date(*at)), OK);
                        match sync {
                            // Synced is the normal state: no chip on every row, only what still waits.
                            Sync::Synced => {}
                            Sync::OtherDevice => badge(ui, &t("lc-achievements-other-device"), ACCENT2),
                            Sync::Waiting => badge(ui, &t("lc-achievements-to-sync"), WARN),
                            Sync::Refused(why) => badge(ui, &tr!("lc-achievements-not-taken", reason = why), WARN),
                        }
                    }
                }
                match r.scope {
                    AchievementScope::Player => {}
                    AchievementScope::Group => badge(ui, &t("lc-achievements-scope-group"), ACCENT2),
                    AchievementScope::Game => badge(ui, &t("lc-achievements-scope-game"), ACCENT2),
                }
                if let Some(p) = r.points.filter(|_| !secret) {
                    badge(ui, &tr!("lc-achievements-worth", points = p), MUTED);
                }
            });
        });
    });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc() -> GameDescriptor {
        let t = r#"id = "g"
name = "G"
tagline = "t"
[[achievements]]
id = "first"
points = 10
name = { en = "First", de = "Erster", zh-Hans = "第一" }
description = { en = "Do it" }
[[achievements]]
id = "second"
points = 5
name = { en = "Second" }
description = { en = "Again" }
[[achievements]]
id = "secret"
hidden = true
name = { en = "Secret" }
description = { en = "Shh" }
[[achievements]]
id = "plain"
scope = "game"
name = { en = "Plain" }
description = { en = "Plain" }
"#;
        toml::from_str(t).unwrap()
    }

    fn mine(id: &str, at: i64, sent: bool, refused: Option<&str>) -> Unlocked {
        Unlocked { id: id.into(), at, sent, refused: refused.map(String::from) }
    }

    fn there(id: &str, at: i64) -> AchievementEntry {
        AchievementEntry { game: "g".into(), id: id.into(), unlocked: at, progress: 0 }
    }

    fn en() -> Vec<String> {
        vec!["en".to_string()]
    }

    #[test]
    fn locked_unlocked_and_every_sync_state() {
        let local = [mine("first", 100, false, None), mine("second", 90, false, Some("unknown achievement"))];
        let r = rows(&desc(), &local, None, &en());
        assert_eq!(r[0].id, "first");
        assert_eq!(r[0].state, State::Unlocked { at: 100, sync: Sync::Waiting });
        assert_eq!(r[1].state, State::Unlocked { at: 90, sync: Sync::Refused("unknown achievement".into()) });
        assert_eq!(r[2].state, State::Locked);
        // Sent, or the server says so: synced, and the earliest time counts.
        let r = rows(&desc(), &[mine("first", 100, true, None)], Some(&[there("first", 50)]), &en());
        assert_eq!(r[0].state, State::Unlocked { at: 50, sync: Sync::Synced });
        let r = rows(&desc(), &[mine("first", 100, true, None)], None, &en());
        assert_eq!(r[0].state, State::Unlocked { at: 100, sync: Sync::Synced });
        // Only the server has it: another device earned it.
        let r = rows(&desc(), &[], Some(&[there("second", 7)]), &en());
        assert_eq!(r[0].state, State::Unlocked { at: 7, sync: Sync::OtherDevice });
        // Another game's unlock with the same id is not ours.
        let other = AchievementEntry { game: "h".into(), id: "first".into(), unlocked: 1, progress: 0 };
        assert!(rows(&desc(), &[], Some(&[other]), &en()).iter().all(|r| !r.unlocked()));
    }

    #[test]
    fn hidden_ones_come_last_and_an_unknown_id_still_shows() {
        let r = rows(&desc(), &[mine("from-the-future", 5, false, None)], None, &en());
        assert_eq!(r.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["from-the-future", "first", "second", "plain", "secret"]);
        assert_eq!((r[0].name.as_str(), r[0].hidden), ("from-the-future", false));
        let earned = rows(&desc(), &[mine("secret", 5, true, None)], None, &en());
        assert_eq!(earned[0].id, "secret");
    }

    #[test]
    fn names_follow_the_language() {
        let d = desc();
        let name = |order: &[&str]| localized(&d.achievements[0].name, &order.iter().map(|s| s.to_string()).collect::<Vec<_>>()).to_string();
        assert_eq!(name(&["de", "en"]), "Erster");
        assert_eq!(name(&["de-AT", "en"]), "Erster");
        assert_eq!(name(&["zh-Hans", "en"]), "第一");
        assert_eq!(name(&["fr", "en"]), "First");
        assert_eq!(name(&["zh-Hant", "en"]), "First", "scripts do not stand in for each other");
    }

    #[test]
    fn sums_up_a_game() {
        let local = [mine("first", 1, false, None), mine("second", 2, true, None), mine("plain", 3, false, Some("no"))];
        let s = summary(&rows(&desc(), &local, None, &en()));
        assert_eq!(s, Summary { unlocked: 3, total: 4, points: 15, points_total: 15, waiting: 1, refused: 1 });
    }

    #[test]
    fn rows_say_who_earns_it() {
        let r = rows(&desc(), &[], None, &en());
        let scope = |id: &str| r.iter().find(|r| r.id == id).unwrap().scope;
        assert_eq!((scope("first"), scope("plain")), (AchievementScope::Player, AchievementScope::Game));
    }

    #[test]
    fn icons_stay_in_the_game_folder() {
        assert!(safe_relative("art/first.png") && safe_relative("./first.png"));
        assert!(!safe_relative("../../secret") && !safe_relative("/etc/passwd") && !safe_relative("a\\..\\b"));
    }
}
