//! Pages and cards of the baseline work (October 2026): settings for all
//! games, the Players page, the game page's feature list.

use crate::app::{ACCENT2, App, MUTED, OK, WARN, badge, card, display, keyboard_hint};
use crate::common_settings::{self as cs, Display, Resolution};
use crate::features::{self, BASELINE, Status};
use crate::players::{self, LocalAccount};
use crate::tr::{t, tr};
use eframe::egui::{self, Color32, RichText, Vec2};
use warpzone_protocol::descriptor::GameDescriptor;

/// "Desktop (1920 × 1080)", "1280 × 800".
fn resolution_label(r: Resolution, screen: Option<(u32, u32)>) -> String {
    match (r, screen) {
        (Resolution::Desktop, Some((w, h))) => tr!("lc-resolution-desktop-size", width = w, height = h),
        _ => r.label(),
    }
}

/// A volume: [−] slider [+] and the value. The slider is for the mouse (the
/// D-pad passes it by), the buttons for the controller. Returns (changed,
/// settled): settled is false while the slider is being dragged, so the
/// file is written once at the end of a drag, not every frame.
fn volume(ui: &mut egui::Ui, v: &mut f32, what: &str) -> (bool, bool) {
    let mut pct = (*v * 100.0).round() as i32;
    let before = pct;
    let mut dragging = false;
    ui.horizontal(|ui| {
        if ui
            // At the end of the scale the button stays (the D-pad's focus may be on it), dimmed.
            .add(
                egui::Button::new(RichText::new("−").size(16.0).color(if pct <= 0 { Color32::from_gray(80) } else { Color32::WHITE }))
                    .min_size(Vec2::new(30.0, 26.0)),
            )
            .on_hover_text(tr!("lc-volume-quieter", what = what))
            .clicked()
        {
            pct = if pct % 5 == 0 { pct - 5 } else { pct - pct % 5 };
        }
        ui.spacing_mut().slider_width = 200.0;
        let r = ui.add(egui::Slider::new(&mut pct, 0..=100).show_value(false));
        dragging = r.dragged();
        if ui
            .add(
                egui::Button::new(RichText::new("+").size(16.0).color(if pct >= 100 { Color32::from_gray(80) } else { Color32::WHITE }))
                    .min_size(Vec2::new(30.0, 26.0)),
            )
            .on_hover_text(tr!("lc-volume-louder", what = what))
            .clicked()
        {
            pct = pct - pct % 5 + 5;
        }
        ui.add_sized([48.0, 20.0], egui::Label::new(if pct == 0 { t("lc-volume-off") } else { format!("{pct} %") }));
    });
    let pct = pct.clamp(0, 100);
    if pct != before {
        *v = pct as f32 / 100.0;
    }
    (pct != before, !dragging)
}

/// What the Players page asked for.
enum PlayerAct {
    Create(String),
    Link(String),
    Rename(String, String),
    /// "Remove from this computer…": find out what it would lose first.
    AskRemove(String),
    Remove(String),
    LinkCode(String),
    Recovery(String),
    /// "Delete…": find out how many devices share the account first.
    AskDelete(String),
    Delete(String),
    /// This device leaves a shared account.
    Leave(String),
}

fn valid_name(n: &str) -> bool {
    let n = n.trim();
    (3..=16).contains(&n.chars().count()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl App {
    /// Settings → For all games: display, resolution, vsync, volumes and
    /// language, written to `<home>/settings.json` for every game.
    pub(crate) fn all_games_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let screen = ctx.input(|i| i.viewport().monitor_size).map(|s| s * ctx.pixels_per_point()).map(|s| (s.x.round() as u32, s.y.round() as u32));
        let mut changed = false;
        let mut language = false;
        let mut settled = true;
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-all-games-title")).font(display(18.0)).color(Color32::WHITE));
            ui.label(RichText::new(t("lc-all-games-about")).color(MUTED));
            ui.add_space(4.0);
            egui::Grid::new("all-games").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label(t("lc-display"));
                ui.horizontal(|ui| {
                    for d in Display::ALL {
                        if ui.selectable_label(self.common.display == d, d.label()).clicked() && self.common.display != d {
                            self.common.display = d;
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label(t("lc-resolution"));
                let cur = self.common.resolution;
                egui::ComboBox::from_id_salt("resolution").selected_text(resolution_label(cur, screen)).width(220.0).show_ui(ui, |ui| {
                    for r in cs::offered(screen, cur) {
                        if ui.selectable_label(r == cur, resolution_label(r, screen)).clicked() && r != cur {
                            self.common.resolution = r;
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label("");
                changed |= ui.checkbox(&mut self.common.vsync, t("lc-vsync")).changed();
                ui.end_row();
                for (label, what) in [(t("lc-volume"), 0), (t("lc-music"), 1), (t("lc-effects"), 2)] {
                    ui.label(label.as_str());
                    let v = match what {
                        0 => &mut self.common.volume.master,
                        1 => &mut self.common.volume.music,
                        _ => &mut self.common.volume.effects,
                    };
                    let (c, s) = volume(ui, v, &label);
                    changed |= c;
                    settled &= s;
                    ui.end_row();
                }
                ui.label(t("lc-language"));
                egui::ComboBox::from_id_salt("language").selected_text(cs::language_name(&self.common.language)).width(220.0).show_ui(ui, |ui| {
                    for (tag, _) in cs::LANGUAGES {
                        if ui.selectable_label(self.common.language == tag, cs::language_name(tag)).clicked() && self.common.language != tag {
                            self.common.language = tag.to_string();
                            changed = true;
                            language = true;
                        }
                    }
                });
                ui.end_row();
                ui.label(t("lc-warp"));
                ui.vertical(|ui| {
                    changed |= ui.checkbox(&mut self.common.warp_by_default, t("lc-warp-by-default")).changed();
                    ui.label(RichText::new(t("lc-warp-by-default-about")).color(MUTED).size(13.0));
                });
                ui.end_row();
            });
            ui.label(RichText::new(t("lc-all-games-note")).color(MUTED).size(13.0));
        });
        if changed {
            self.common_dirty = true;
        }
        if self.common_dirty && settled {
            self.common_dirty = false;
            if let Err(e) = self.common.save_for(&self.settings.player) {
                self.toast(tr!("lc-all-games-save-failed", error = e.to_string()));
            }
            self.common_seen.1 = cs::modified();
        }
        // After the save: "auto" is read back from the file. Every text is asked
        // for anew each frame, so the whole launcher changes at once.
        if language {
            crate::tr::follow(&self.common.language);
        }
    }

    /// The accounts on this computer: names, link codes, recovery codes,
    /// new accounts (offline too), accounts from other devices, removing.
    pub(crate) fn players_tab(&mut self, ui: &mut egui::Ui) {
        let now = warpzone_protocol::now();
        let mut act: Option<PlayerAct> = None;
        let first_focus = std::mem::take(&mut self.pad.wants_focus);
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            ui.horizontal(|ui| {
                ui.heading(t("lc-tab-players"));
                if self.players.busy {
                    ui.spinner();
                }
            });
            ui.label(RichText::new(t("lc-players-about")).color(MUTED));
            ui.add_space(6.0);
            if !self.players.loaded {
                ui.label(RichText::new(t("lc-loading")).color(MUTED));
            }
            // The account being deleted is gone the moment it is confirmed.
            let list: Vec<_> = self.players.list.iter().filter(|a| self.players.going.as_deref() != Some(a.id.as_str())).cloned().collect();
            for (i, a) in list.iter().enumerate() {
                card(ui, |ui| self.account_card(ui, a, now, first_focus && i == 0, &mut act));
                ui.add_space(6.0);
            }
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-players-new")).font(display(18.0)).color(Color32::WHITE));
                ui.label(RichText::new(t("lc-players-new-about")).color(MUTED));
                let taken: Vec<String> = self.players.list.iter().map(|a| a.name()).collect();
                let problem = if self.players.new_name.trim().is_empty() { None } else { crate::party::name_problem(&self.players.new_name, &taken) };
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.players.new_name).hint_text(t("lc-player-name-hint")).desired_width(260.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let ok = valid_name(&self.players.new_name) && problem.is_none();
                    if (ui.add_enabled(ok, egui::Button::new(t("lc-players-create"))).clicked() || enter) && ok {
                        act = Some(PlayerAct::Create(self.players.new_name.trim().to_string()));
                    }
                });
                if let Some(p) = &problem {
                    ui.label(RichText::new(p).color(WARN).size(13.0));
                }
                keyboard_hint(ui);
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-players-other-device")).font(display(18.0)).color(Color32::WHITE));
                ui.label(RichText::new(t("lc-players-other-device-about")).color(MUTED));
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.players.link_input).hint_text(t("lc-link-code-hint")).desired_width(260.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let ok = !self.players.link_input.trim().is_empty();
                    if (ui.add_enabled(ok, egui::Button::new(t("lc-players-link"))).clicked() || enter) && ok {
                        act = Some(PlayerAct::Link(self.players.link_input.trim().to_string()));
                    }
                    if crate::padcode::open_button(ui) {
                        self.open_pad_entry(crate::padcode::Target::Link);
                    }
                });
            });
        });
        if let Some(a) = act {
            self.player_act(a);
        }
    }

    fn account_card(&mut self, ui: &mut egui::Ui, a: &LocalAccount, now: i64, focus: bool, act: &mut Option<PlayerAct>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(a.name()).font(display(21.0)).color(Color32::WHITE));
            if a.name_conflict {
                badge(ui, &t("lc-players-name-taken"), WARN);
            } else if a.linked() {
                badge(ui, &t("lc-players-linked"), OK);
            } else if a.pending_name.is_some() {
                badge(ui, &t("lc-players-waiting"), WARN);
            }
            if a.primary() && self.players.list.len() > 1 {
                badge(ui, &t("lc-players-first"), MUTED);
            }
        });
        ui.label(RichText::new(players::ago(a.last_used, now)).color(MUTED).size(13.0));
        if a.name_conflict {
            ui.label(RichText::new(tr!("lc-players-conflict", name = a.pending_name.clone().unwrap_or_default())).color(WARN));
        } else if !a.linked() && a.pending_name.is_some() {
            ui.label(RichText::new(t("lc-players-offline-note")).color(MUTED).size(13.0));
        }
        // Not registered yet (no name, a taken one, or one still waiting):
        // choose (another). Why a name does not do is said at once, under
        // the field (2026-11-11: on the Deck a greyed-out button read as
        // "choose a name first" and the account was stuck).
        let mut focused_first = false;
        if !a.linked() {
            let taken: Vec<String> = self.players.list.iter().filter(|o| o.id != a.id).map(|o| o.name()).collect();
            let entry = self.players.renaming.entry(a.id.clone()).or_default();
            let problem = if entry.trim().is_empty() { None } else { crate::party::name_problem(entry, &taken) };
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(entry)
                        .hint_text(if a.name_conflict || a.pending_name.is_some() { t("lc-player-other-name-hint") } else { t("lc-player-name-hint") })
                        .desired_width(240.0),
                );
                if focus && (a.name_conflict || a.pending_name.is_none()) {
                    r.request_focus();
                    focused_first = true;
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ok = !entry.trim().is_empty() && problem.is_none();
                let label = if a.pending_name.is_some() && !a.name_conflict { t("lc-players-rename") } else { t("lc-players-choose-name") };
                if (ui.add_enabled(ok, egui::Button::new(label)).clicked() || enter) && ok {
                    *act = Some(PlayerAct::Rename(a.id.clone(), entry.trim().to_string()));
                }
            });
            if let Some(p) = problem {
                ui.label(RichText::new(p).color(WARN).size(13.0));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if a.linked() {
                let r = ui.button(t("lc-players-show-link")).on_hover_text(t("lc-players-show-link-tip"));
                if focus && !focused_first {
                    r.request_focus();
                    focused_first = true;
                }
                if r.clicked() {
                    *act = Some(PlayerAct::LinkCode(a.id.clone()));
                }
            }
            let r = ui.button(t("lc-players-show-recovery")).on_hover_text(t("lc-players-recovery-note"));
            if focus && !focused_first {
                r.request_focus();
            }
            if r.clicked() {
                *act = Some(PlayerAct::Recovery(a.id.clone()));
            }
            // The main account too while it has only a name that is not
            // registered (taken, or still waiting): removing drops the name
            // (2026-11-19: the request: "I still can't remove my account
            // with "name taken" name").
            let removable = !a.primary() || (!a.linked() && (a.pending_name.is_some() || a.name_conflict));
            if removable && ui.button(t("lc-players-remove")).clicked() {
                *act = Some(PlayerAct::AskRemove(a.id.clone()));
            }
            // Deleting is set apart and red: it cannot be undone.
            if a.linked() && self.confirm_delete.as_deref() != Some(a.id.as_str()) {
                ui.add_space(24.0);
                if ui.add(egui::Button::new(RichText::new(t("lc-players-delete")).color(crate::features::MISSING))).clicked() {
                    *act = Some(PlayerAct::AskDelete(a.id.clone()));
                }
            }
        });
        if let Some((id, code, recovery)) = &self.players.shown
            && *id == a.id
        {
            if *recovery {
                ui.label(RichText::new(code).monospace().size(13.0));
                ui.label(RichText::new(t("lc-players-recovery-note")).color(WARN).size(13.0));
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(code).font(display(24.0)).color(ACCENT2));
                    ui.label(RichText::new(t("lc-players-valid")).color(MUTED));
                });
                crate::padcode::show(ui, code, 22.0);
            }
        }
        if let Some((id, warning)) = self.players.confirm_remove.clone()
            && id == a.id
        {
            let text = match warning {
                Some(w) => tr!("lc-players-remove-warn", name = a.name(), warning = w),
                None => tr!("lc-players-remove-ask", name = a.name()),
            };
            ui.label(RichText::new(text).color(WARN));
            ui.horizontal(|ui| {
                let r = ui.button(t("lc-remove"));
                // The question is where the controller is now.
                if std::mem::take(&mut self.players.focus_confirm) {
                    r.request_focus();
                }
                if r.clicked() {
                    *act = Some(PlayerAct::Remove(a.id.clone()));
                }
                if ui.button(t("lc-cancel")).clicked() {
                    self.players.confirm_remove = None;
                }
            });
        }
        if self.confirm_delete.as_deref() == Some(a.id.as_str()) {
            ui.label(RichText::new(tr!("lc-players-delete-ask", name = a.name())).color(WARN));
            let others = self.delete_devices.saturating_sub(1);
            if others > 0 {
                ui.label(RichText::new(tr!("lc-players-delete-shared", name = a.name(), count = others)).color(WARN));
            }
            ui.horizontal(|ui| {
                if others > 0 && ui.button(t("lc-players-leave")).clicked() {
                    *act = Some(PlayerAct::Leave(a.id.clone()));
                }
                if ui.button(t("lc-players-delete-yes")).clicked() {
                    *act = Some(PlayerAct::Delete(a.id.clone()));
                }
                if ui.button(t("lc-cancel")).clicked() {
                    self.confirm_delete = None;
                }
            });
        }
    }

    /// A link code entered with the controller (padcode.rs).
    pub fn link_with_code(&mut self, code: String) {
        self.players.link_input = code.clone();
        self.player_act(PlayerAct::Link(code));
    }

    fn player_act(&mut self, a: PlayerAct) {
        let accounts = self.accounts.clone();
        self.players.busy = true;
        // Every answer: not busy any more, and either the result or the error.
        fn done<T: Send + 'static>(r: Result<T, String>, ok: impl FnOnce(&mut App, T) + Send + 'static) -> crate::jobs::Apply {
            Box::new(move |app: &mut App| {
                app.players.busy = false;
                match r {
                    Ok(v) => ok(app, v),
                    Err(e) => app.toast(e),
                }
            })
        }
        // An account deleted, left or removed: the list as it is now, at once
        // (2026-11-08: a second round through the jobs left the card standing
        // on the Steam Deck), and no load from before may bring it back. The
        // main account stays, nameless; any other is gone. On an error the
        // card comes back with the message.
        fn gone(r: Result<Vec<LocalAccount>, String>, toast: Option<&'static str>) -> crate::jobs::Apply {
            Box::new(move |app: &mut App| {
                app.players.busy = false;
                app.players.going = None;
                match r {
                    Ok(list) => {
                        app.players.generation += 1;
                        app.set_players(list);
                        if let Some(k) = toast {
                            app.toast(t(k));
                        }
                        app.account_changed();
                    }
                    Err(e) => app.toast(e),
                }
            })
        }
        match a {
            PlayerAct::Create(name) => self.jobs.run(move || {
                done(accounts.create(&name), |app, a| {
                    app.players.new_name.clear();
                    app.toast(if a.linked() { tr!("lc-players-welcome", name = a.name()) } else { tr!("lc-players-created-offline", name = a.name()) });
                    app.account_changed();
                })
            }),
            PlayerAct::Link(code) => self.jobs.run(move || {
                done(accounts.link(&code), |app, a| {
                    app.players.link_input.clear();
                    app.toast(tr!("lc-players-linked-here", name = a.name()));
                    app.account_changed();
                })
            }),
            PlayerAct::Rename(id, name) => self.jobs.run(move || {
                done(accounts.rename(&id, &name), move |app, _| {
                    app.players.renaming.remove(&id);
                    app.account_changed();
                })
            }),
            PlayerAct::AskRemove(id) => self.jobs.run(move || {
                done(accounts.remove_warning(&id), move |app, w| {
                    app.players.focus_confirm = true;
                    app.players.confirm_remove = Some((id, w));
                })
            }),
            PlayerAct::Remove(id) => {
                self.players.confirm_remove = None;
                self.players.going = Some(id.clone());
                self.jobs.run(move || gone(accounts.remove(&id).and_then(|()| accounts.list()), None))
            }
            PlayerAct::LinkCode(id) => self.jobs.run(move || done(accounts.link_code(&id), move |app, c| app.players.shown = Some((id, c, false)))),
            PlayerAct::Recovery(id) => self.jobs.run(move || done(accounts.recovery_code(&id), move |app, c| app.players.shown = Some((id, c, true)))),
            PlayerAct::AskDelete(id) => self.jobs.run(move || {
                // Offline the count is unknown: ask without it (delete needs the server anyway).
                let n = accounts.devices(&id).unwrap_or(0);
                Box::new(move |app: &mut App| {
                    app.players.busy = false;
                    app.delete_devices = n;
                    app.confirm_delete = Some(id);
                })
            }),
            PlayerAct::Leave(id) => {
                self.confirm_delete = None;
                self.players.going = Some(id.clone());
                self.jobs.run(move || gone(accounts.leave(&id).and_then(|()| accounts.list()), Some("lc-players-left")));
            }
            PlayerAct::Delete(id) => {
                self.confirm_delete = None;
                self.players.going = Some(id.clone());
                self.jobs.run(move || gone(accounts.delete(&id).and_then(|()| accounts.list()), Some("lc-players-deleted")));
            }
        }
    }

    /// An account was added, named, linked or removed: show it everywhere
    /// (the top bar shows this computer's first account, the launcher's own
    /// session: log in again to learn its name).
    fn account_changed(&mut self) {
        self.players.shown = None;
        self.load_players(false);
        self.login();
        if self.social_account().is_none() {
            self.social.account = warpzone_core::accounts::PRIMARY.to_string();
        }
    }

    /// The game page's list of the Warpzone baseline: what the game
    /// supports, partly, not at all, what does not apply, what it does not say.
    pub(crate) fn features_card(ui: &mut egui::Ui, d: &GameDescriptor) {
        if d.features.is_none() {
            return;
        }
        let lines = d.checklist();
        card(ui, |ui| {
            ui.label(RichText::new(t("lc-features-title")).font(display(20.0)).color(Color32::WHITE));
            ui.label(RichText::new(t("lc-features-about")).color(MUTED).size(13.0));
            // What the colours mean, once, in the card's own words.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for (k, c) in [("lc-features-yes", OK), ("lc-features-partly", WARN), ("lc-features-no", features::MISSING), ("lc-features-na", Color32::from_rgb(110, 110, 135))] {
                    ui.label(RichText::new(format!("● {}", t(k))).color(c).size(13.0));
                }
            });
            ui.add_space(4.0);
            let cols = if ui.available_width() > 760.0 { 2 } else { 1 };
            // What the game does not say goes on one line at the end, not a row each.
            let stated: Vec<_> = BASELINE.iter().filter(|f| lines.iter().any(|l| l.feature.key == f.key)).collect();
            let unstated: Vec<&str> = BASELINE
                .iter()
                .filter(|f| !lines.iter().any(|l| l.feature.key == f.key))
                .map(|f| features::localized(f.key, &crate::tr::language()).0)
                .collect();
            let per = stated.len().div_ceil(cols).max(1);
            let dim = Color32::from_rgb(110, 110, 135);
            let lang = crate::tr::language();
            ui.columns(cols, |c| {
                for (ci, chunk) in stated.chunks(per).enumerate() {
                    let ui = &mut c[ci];
                    for f in chunk {
                        let line = lines.iter().find(|l| l.feature.key == f.key);
                        let detail = line.map(|l| l.detail_in(&lang)).filter(|d| !d.is_empty());
                        let (col, text) = match line.map(|l| l.status) {
                            Some(Status::Yes) => (OK, detail.unwrap_or_else(|| t("lc-features-yes"))),
                            // A count below the baseline says what the goal is, so "up to 8" is not read as a full mark.
                            Some(Status::Partial) => (
                                WARN,
                                match (f.key, detail) {
                                    ("local_players", Some(d)) => format!("{d} · {}", tr!("lc-features-goal", n = warpzone_protocol::features::LOCAL_BASELINE)),
                                    ("online_players", Some(d)) => format!("{d} · {}", tr!("lc-features-goal", n = warpzone_protocol::features::ONLINE_BASELINE)),
                                    (_, d) => d.unwrap_or_else(|| t("lc-features-partly")),
                                },
                            ),
                            Some(Status::No) => (features::MISSING, t("lc-features-no")),
                            Some(Status::NotApplicable) => (dim, t("lc-features-na")),
                            None => (dim, t("lc-features-unstated")),
                        };
                        let (label, about) = features::localized(f.key, &lang);
                        let resp = ui
                            .horizontal_wrapped(|ui| {
                                let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                                features::icon(ui.painter(), rect.center(), 18.0, f.key, col, crate::app::PANEL);
                                let bright = matches!(line.map(|l| l.status), Some(Status::Yes | Status::Partial));
                                ui.label(RichText::new(label).color(if bright { Color32::WHITE } else { MUTED }));
                                ui.label(RichText::new(text).color(col).size(13.0));
                            })
                            .response;
                        let mut tip = about.to_string();
                        if let Some(r) = line.and_then(|l| l.reason.clone()) {
                            // Indented under the name and wrapped inside its column (a long
                            // reason must never run into the other column).
                            egui::Frame::NONE.inner_margin(egui::Margin { left: 28, ..Default::default() }).show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(r.clone()).color(MUTED).size(13.0)).wrap());
                            });
                            tip.push_str(&format!("\n{r}"));
                        }
                        resp.on_hover_text(tip);
                    }
                }
            });
            if !unstated.is_empty() {
                ui.add_space(4.0);
                ui.add(egui::Label::new(RichText::new(tr!("lc-features-unstated-list", names = unstated.join(", "))).color(MUTED).size(13.0)).wrap());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_server_wants_them() {
        assert!(valid_name("jan") && valid_name(" Mia_2-x ") && valid_name("abcdefghijklmnop"));
        assert!(!valid_name("ab") && !valid_name("abcdefghijklmnopq") && !valid_name("a b c") && !valid_name("jän"));
    }

    #[test]
    fn desktop_shows_its_size() {
        assert_eq!(resolution_label(Resolution::Desktop, Some((1280, 800))), "Desktop (1280 × 800)");
        assert_eq!(resolution_label(Resolution::Desktop, None), "Desktop");
        assert_eq!(resolution_label(Resolution::Size(1920, 1080), Some((2560, 1440))), "1920 × 1080");
    }
}
