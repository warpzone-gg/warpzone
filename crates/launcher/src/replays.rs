//! The Replays page: the recordings on this computer and on the server, and what
//! is in them. Everything here works without the game: the header says what was
//! played, and the kit's reader gives the numeric series the game declared and its
//! timeline, which the page charts itself.
//!
//! Watch and Resume start the game itself, with the exact build the replay was
//! recorded with (`App::launch_build`): a replay is only inputs, so another build
//! would show another game.

use crate::app::{ACCENT2, App, MUTED, OK, WARN, badge, card, display, primary_button};
use crate::tr::{t, tr};
use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Stroke, Vec2, pos2, vec2};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use warpzone_kit::i18n::Catalogs;
use warpzone_kit::replay::{ReplayLaunch, ReplayReader, StatPoint, TimelineEvent, local_files_ending};
use warpzone_protocol::api::{REPLAY_BOT, REPLAY_DELETED_PLAYER, REPLAY_GUEST, REPORT_REASONS, ReplayInfo, ReportRequest};
use warpzone_protocol::features::Features;
use warpzone_protocol::replay::{ReplayError, ReplayHeader};

/// One page of the server's list.
const PAGE: u32 = 50;
/// More than this many points in a series are thinned out: a chart is a few
/// hundred pixels wide.
const MAX_POINTS: usize = 1200;
/// Timeline entries shown at a time.
const MAX_EVENTS: usize = 300;
/// Replays from the server kept on this computer.
const KEEP_CACHED: usize = 32;

/// A replay file on this computer. A file that cannot be read still shows, with why.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalReplay {
    pub path: PathBuf,
    pub header: Option<ReplayHeader>,
    pub duration_ticks: u64,
    pub truncated: bool,
    pub size: u64,
    pub problem: Option<String>,
}

/// One declared series, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub key: String,
    pub label: String,
    pub unit: Option<String>,
    pub points: Vec<(u64, f64)>,
}

/// A replay being looked at.
pub struct Detail {
    /// The file to read and to give the game. Server replays are in the cache.
    pub file: PathBuf,
    /// When it came from the server, or is known to be there.
    pub server: Option<ReplayInfo>,
    pub header: ReplayHeader,
    pub start: u64,
    pub end: u64,
    pub truncated: bool,
    pub keyframes: Vec<u64>,
    pub series: Vec<Series>,
    pub events: Vec<TimelineEvent>,
    /// Timeline kinds, each with its name.
    pub kinds: Vec<(String, String)>,
    /// What part of the file could not be read.
    pub unread: Option<String>,
    /// The moment chosen on the timeline.
    pub tick: u64,
    pub filter: Option<String>,
}

/// What is being asked before it happens.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    DeleteServer(String),
    DeleteLocal(PathBuf),
    Report(String),
}

#[derive(Default)]
pub struct ReplaysPage {
    pub game: Option<String>,
    pub local: Vec<LocalReplay>,
    pub server: Vec<ReplayInfo>,
    /// The server has more than the list shows.
    pub more: bool,
    pub busy: bool,
    /// Why the server's list is not here.
    pub server_note: Option<String>,
    /// The last thing that went wrong, until the next try.
    pub problem: Option<String>,
    pub open: Option<Detail>,
    pub link_input: String,
    pub confirm: Option<Confirm>,
}

/// Is this a replay id? It ends up in a file name, and it comes from a server.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `12:34`, or `1:02:03` for a long game.
pub fn clock(ticks: u64, rate: u32) -> String {
    let s = ticks / rate.max(1) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A chart's number: no decimals on whole numbers, thousands shortened.
pub fn number(v: f64) -> String {
    let a = v.abs();
    if a >= 1_000_000.0 {
        format!("{:.1}M", v / 1_000_000.0)
    } else if a >= 10_000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// `army_size` → `Army size`, for a key the game's catalogs do not name.
pub fn plain_name(key: &str) -> String {
    let words = key.replace(['_', '-', '.', ':', '/'], " ");
    let mut c = words.trim().chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => key.to_string(),
    }
}

/// The link to a shared replay: like an invite, it opens in the launcher.
pub fn share_link(server: &str, id: &str, token: &str) -> String {
    let at = warpzone_protocol::federation::authority(server).unwrap_or_default();
    format!("warpzone://replay/{at}/{id}#{token}")
}

/// A shared link: (server, replay id, token). Also takes the API's own URLs, which
/// is what somebody may have from `wz replays share`.
pub fn parse_link(s: &str) -> Option<(Option<String>, String, Option<String>)> {
    let s = s.trim();
    let (server, rest, token) = if let Some(r) = s.strip_prefix("warpzone://replay/") {
        let (path, token) = r.split_once('#').map(|(p, t)| (p, Some(t))).unwrap_or((r, None));
        let (server, id) = path.rsplit_once('/').map(|(a, i)| (Some(a), i)).unwrap_or((None, path));
        (server.filter(|a| !a.is_empty()).map(String::from), id.to_string(), token.map(String::from))
    } else if let Some((site, rest)) = s.split_once("://").and_then(|(scheme, r)| {
        let (site, rest) = r.split_once("/replay/")?;
        (!site.contains('/')).then(|| (format!("{scheme}://{site}"), rest))
    }) {
        // The website's page (0.3.94): `https://<server>/replay/<id>#<token>`.
        let (path, token) = rest.split_once('#').map(|(p, t)| (p, Some(t))).unwrap_or((rest, None));
        let id = path.split(['?', '/']).next().unwrap_or("").to_string();
        (Some(site), id, token.map(String::from))
    } else {
        let (scheme, r) = s.split_once("://")?;
        let (site, rest) = r.split_once("/api/v1/replays/")?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let id = path.trim_end_matches("/file").to_string();
        let token = query.split('&').find_map(|q| q.strip_prefix("token=")).map(String::from);
        (Some(format!("{scheme}://{site}")), id, token)
    };
    let token = token.filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')));
    valid_id(&rest).then_some((server, rest, token))
}

/// Why a replay file cannot be read, for the player.
fn unreadable(e: &warpzone_kit::Error) -> String {
    match e {
        warpzone_kit::Error::Replay(ReplayError::BadMagic) => t("lc-replay-not-a-replay"),
        warpzone_kit::Error::Replay(ReplayError::UnsupportedVersion(_)) => t("lc-replay-newer-format"),
        warpzone_kit::Error::Replay(ReplayError::Truncated) => t("lc-replay-cut-short"),
        e => tr!("lc-replay-unreadable", error = e.to_string()),
    }
}

/// What the list shows of a file. The reader only indexes it: this stays fast.
pub fn read_local(path: &Path) -> LocalReplay {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    match ReplayReader::open(path) {
        Ok(r) => LocalReplay {
            path: path.to_path_buf(),
            header: Some(r.header().clone()),
            duration_ticks: r.duration_ticks(),
            truncated: r.truncated(),
            size,
            problem: None,
        },
        Err(e) => LocalReplay { path: path.to_path_buf(), header: None, duration_ticks: 0, truncated: false, size, problem: Some(unreadable(&e)) },
    }
}

/// At most `max` points, keeping each stretch's lowest and highest value, so that
/// a short spike is still on the chart.
pub fn thin(points: Vec<(u64, f64)>, max: usize) -> Vec<(u64, f64)> {
    if points.len() <= max || max < 4 {
        return points;
    }
    let per = (points.len() * 2).div_ceil(max);
    let mut out = Vec::with_capacity(max + 2);
    for chunk in points.chunks(per) {
        let lo = chunk.iter().cloned().fold(chunk[0], |a, b| if b.1 < a.1 { b } else { a });
        let hi = chunk.iter().cloned().fold(chunk[0], |a, b| if b.1 > a.1 { b } else { a });
        if lo.0 <= hi.0 {
            out.push(lo);
            out.push(hi);
        } else {
            out.push(hi);
            out.push(lo);
        }
    }
    out.dedup();
    out
}

/// The series the header declares, in its order: anything else in the file, and
/// anything that is not a number, stays out.
pub fn series_of(header: &ReplayHeader, stats: &[StatPoint], names: Option<&Catalogs>) -> Vec<Series> {
    let mut by_key: BTreeMap<&str, Vec<(u64, f64)>> = header.stats.iter().map(|s| (s.key.as_str(), Vec::new())).collect();
    for p in stats.iter().filter(|p| p.value.is_finite()) {
        if let Some(v) = by_key.get_mut(p.key.as_str()) {
            v.push((p.tick, p.value));
        }
    }
    header
        .stats
        .iter()
        .map(|s| {
            let (label, unit) = named(&s.key, names);
            let mut points = by_key.remove(s.key.as_str()).unwrap_or_default();
            points.sort_by_key(|p| p.0);
            Series { key: s.key.clone(), label, unit, points: thin(points, MAX_POINTS) }
        })
        .collect()
}

/// A key's name and unit from the game's catalogs, else made from the key.
fn named(key: &str, names: Option<&Catalogs>) -> (String, Option<String>) {
    match names.filter(|c| c.has(key)) {
        Some(c) => {
            let attr = format!("{key}.unit");
            (c.text(key), Some(c.text(&attr)).filter(|u| *u != attr))
        }
        None => (plain_name(key), None),
    }
}

/// Everything the detail view shows. Blocks: the file may be large.
pub fn read_detail(path: &Path, server: Option<ReplayInfo>) -> Result<Detail, String> {
    let mut r = ReplayReader::open(path).map_err(|e| unreadable(&e))?;
    let header = r.header().clone();
    // The game's own words for its series, from the build that recorded it, if it is here.
    let build = warpzone_core::install::installed_version(&header.game, &header.game_version).or_else(|| warpzone_core::install::installed(&header.game));
    let names = build.and_then(|b| {
        let mut c = Catalogs::for_languages(&crate::tr::order());
        c.add_dir(&b.dir.join("i18n")).ok().map(|_| c)
    });
    let mut unread = None;
    let stats = r.stats().unwrap_or_else(|e| {
        unread = Some(e.to_string());
        Vec::new()
    });
    let events = r.events().unwrap_or_else(|e| {
        unread = Some(e.to_string());
        Vec::new()
    });
    let mut kinds: Vec<(String, String)> = Vec::new();
    for e in &events {
        if !kinds.iter().any(|k| k.0 == e.kind) {
            kinds.push((e.kind.clone(), named(&e.kind, names.as_ref()).0));
        }
    }
    let (start, end) = (r.start_tick(), r.end_tick());
    Ok(Detail {
        file: path.to_path_buf(),
        series: series_of(&header, &stats, names.as_ref()),
        events,
        kinds,
        keyframes: r.keyframe_ticks(),
        truncated: r.truncated(),
        unread,
        server,
        tick: start,
        start,
        end,
        header,
        filter: None,
    })
}

/// Where a replay from the server is kept. Not among the player's own, which are
/// theirs to manage: these go when newer ones come.
fn cache_file(id: &str) -> PathBuf {
    warpzone_core::paths::home().join("cache").join("replays").join(format!("{id}.{}", warpzone_kit::replay::EXTENSION))
}

fn prune_cache(keep: &Path) {
    let Some(dir) = keep.parent() else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        .filter(|(_, p)| p != keep)
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, p) in files.into_iter().skip(KEEP_CACHED) {
        let _ = std::fs::remove_file(p);
    }
}

/// The people of a replay as the list says it, from the file's own header.
fn people(h: &ReplayHeader) -> String {
    let mut names: Vec<String> = h.participants.iter().filter_map(|p| p.name.clone()).collect();
    names.dedup();
    if names.is_empty() { tr!("lc-replay-seats", count = h.seats.len()) } else { names.join(", ") }
}

/// A name the server gives for a seat without one, in the player's language.
fn seat_name(name: &str, account: Option<i64>) -> String {
    match (name, account) {
        (REPLAY_BOT, None) => t("lc-replay-bot"),
        (REPLAY_GUEST, None) => t("lc-replay-guest"),
        (REPLAY_DELETED_PLAYER, None) => t("lc-replay-deleted-player"),
        _ => name.to_string(),
    }
}

fn who(r: &ReplayInfo) -> String {
    let mut names: Vec<String> = r.players.iter().map(|p| seat_name(&p.name, p.account)).collect();
    names.dedup();
    names.join(", ")
}

fn size_text(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// What the buttons of the detail view asked for.
enum Act {
    Back,
    Start(ReplayLaunch),
    Upload,
    Share(String),
    Unshare(String),
    Delete(String),
    DeleteLocal(PathBuf),
    Report(String, String),
    CopyLink,
}

impl App {
    /// The games to choose from: those with replays here, or that say they record any.
    fn replay_games(&self) -> Vec<(String, String)> {
        let dir = warpzone_core::paths::home().join("replays");
        let here: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str().map(String::from)).collect();
        let name = |id: &str| self.games.iter().find(|g| g.desc.id == id).map(|g| g.desc.name.clone()).unwrap_or_else(|| id.to_string());
        let mut v: Vec<(String, String)> = self
            .games
            .iter()
            .filter(|g| !g.desc.hidden && g.desc.features.as_ref().is_some_and(|f| f.supports("replays")))
            .map(|g| (g.desc.id.clone(), g.desc.name.clone()))
            .collect();
        for id in here.iter().filter(|id| warpzone_protocol::names::valid_game_id(id)) {
            if !v.iter().any(|(g, _)| g == id) {
                v.push((id.clone(), name(id)));
            }
        }
        v.sort_by_key(|(_, n)| n.to_lowercase());
        v
    }

    /// The list of the chosen game: the files, then what the server has.
    pub fn load_replays(&mut self) {
        if self.replays.game.is_none() {
            let games = self.replay_games();
            let last = self.settings.last_game.clone().filter(|l| games.iter().any(|(g, _)| g == l));
            self.replays.game = last.or_else(|| games.first().map(|(g, _)| g.clone()));
        }
        let Some(game) = self.replays.game.clone() else { return };
        self.replays.busy = true;
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        let named = self.social_account().is_some_and(|a| a.linked());
        // The game's own ending (`[replays] extension`) and .wzreplay always.
        let ext = self.games.iter().find(|g| g.desc.id == game).map_or(warpzone_kit::replay::EXTENSION.to_string(), |g| g.desc.replay_extension().to_string());
        self.jobs.run(move || {
            let local: Vec<LocalReplay> = local_files_ending(&game, &ext).iter().map(|p| read_local(p)).collect();
            let server = if named {
                accounts.api(&id).and_then(|api| api.replays(&game, None, Some(PAGE)).map_err(|e| e.to_string()))
            } else {
                Err(t("lc-replay-no-name"))
            };
            Box::new(move |app: &mut App| {
                if app.replays.game.as_deref() != Some(game.as_str()) {
                    return;
                }
                app.replays.busy = false;
                // Real recordings first, newest first as read; files that are no replay last.
                let mut local = local;
                local.sort_by_key(|l| l.header.is_none());
                app.replays.local = local;
                match server {
                    Ok(v) => {
                        app.replays.more = v.len() as u32 == PAGE;
                        app.replays.server = v.into_iter().filter(|r| valid_id(&r.id)).collect();
                        app.replays.server_note = None;
                    }
                    Err(e) => {
                        app.replays.server.clear();
                        app.replays.more = false;
                        app.replays.server_note = Some(e);
                    }
                }
            })
        });
    }

    fn load_more_replays(&mut self) {
        let (Some(game), Some(before)) = (self.replays.game.clone(), self.replays.server.last().map(|r| r.created)) else { return };
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.replays.busy = true;
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| api.replays(&game, Some(before), Some(PAGE)).map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| {
                app.replays.busy = false;
                match r {
                    Ok(v) => {
                        app.replays.more = v.len() as u32 == PAGE;
                        app.replays.server.extend(v.into_iter().filter(|r| valid_id(&r.id)));
                    }
                    Err(e) => app.replays.problem = Some(e),
                }
            })
        });
    }

    fn open_local(&mut self, path: PathBuf) {
        self.replays.busy = true;
        self.replays.problem = None;
        let known = self.settings.uploaded_replays.get(&path.display().to_string()).cloned();
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.jobs.run(move || {
            // Uploaded before: the buttons for the server's copy are there too.
            let server = known.and_then(|k| accounts.api(&id).ok().and_then(|api| api.replay(&k, None).ok()));
            let d = read_detail(&path, server);
            Box::new(move |app: &mut App| app.show_detail(d))
        });
    }

    fn show_detail(&mut self, d: Result<Detail, String>) {
        self.replays.busy = false;
        self.pad.focus_next = self.pad.active();
        match d {
            Ok(d) => self.replays.open = Some(d),
            Err(e) => self.replays.problem = Some(e),
        }
    }

    /// Fetch a replay from `api` into the cache and open it.
    fn fetch_and_open(&mut self, api: std::sync::Arc<warpzone_core::api::Api>, info: Option<ReplayInfo>, id: String, token: Option<String>) {
        self.replays.busy = true;
        self.replays.problem = None;
        self.jobs.run(move || {
            let d = (|| {
                let info = match info {
                    Some(i) => i,
                    None => api.replay(&id, token.as_deref()).map_err(|e| e.to_string())?,
                };
                let file = cache_file(&id);
                let fresh = std::fs::metadata(&file).is_ok_and(|m| m.len() == info.size);
                if !fresh {
                    std::fs::create_dir_all(file.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
                    api.download_replay(&id, token.as_deref(), &file).map_err(|e| e.to_string())?;
                }
                prune_cache(&file);
                read_detail(&file, Some(info))
            })();
            Box::new(move |app: &mut App| app.show_detail(d))
        });
    }

    fn open_server(&mut self, r: ReplayInfo) {
        match self.accounts.api(&self.social.account) {
            Ok(api) => self.fetch_and_open(std::sync::Arc::new(api), Some(r.clone()), r.id, None),
            Err(e) => self.replays.problem = Some(e),
        }
    }

    /// A file the launcher was started with: a recording is known by its first
    /// bytes, whatever its ending (`.wuselreplay`, `.wzreplay`, none).
    pub fn open_replay_file(&mut self, path: PathBuf) {
        self.tab = crate::app::Tab::Replays;
        self.page = None;
        self.open_local(path);
    }

    /// A shared link, pasted or from the `warpzone://` handler.
    pub fn open_replay_link(&mut self, link: &str) {
        self.tab = crate::app::Tab::Replays;
        self.page = None;
        let Some((server, id, token)) = parse_link(link) else {
            self.replays.problem = Some(t("lc-replay-bad-link"));
            return;
        };
        let here = warpzone_protocol::federation::authority(&self.settings.server());
        let elsewhere = server.filter(|s| warpzone_protocol::federation::authority(s).as_ref().or(Some(s)) != here.as_ref());
        // Another server hears nothing of this account for a link without a token.
        if elsewhere.is_some() && token.is_none() {
            self.replays.problem = Some(t("lc-replay-bad-link"));
            return;
        }
        let api = match elsewhere {
            Some(s) => {
                let url = if s.contains("://") { s } else { format!("https://{s}") };
                warpzone_core::federation::foreign_api(&self.api, &url)
            }
            None => Ok(self.api.clone()),
        };
        match api {
            Ok(api) => self.fetch_and_open(api, None, id, token),
            Err(e) => self.replays.problem = Some(e.to_string()),
        }
    }

    pub(crate) fn replays_tab(&mut self, ui: &mut egui::Ui) {
        if self.replays.open.is_some() {
            self.replay_detail(ui);
            return;
        }
        let focus = std::mem::take(&mut self.pad.wants_focus);
        ui.horizontal(|ui| {
            ui.heading(t("lc-tab-replays"));
            if self.replays.busy {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.pad.active() {
                    crate::pad::glyph(ui, crate::pad::Glyph::Lt, 20.0);
                }
                if ui.add(egui::Button::new(t("lc-refresh")).sense(egui::Sense::CLICK)).clicked() {
                    self.load_replays();
                }
            });
        });
        self.account_picker(ui);
        let games = self.replay_games();
        let mut changed = false;
        let mut open_link = false;
        ui.horizontal_wrapped(|ui| {
            let current =
                self.replays.game.as_ref().and_then(|g| games.iter().find(|(id, _)| id == g)).map(|(_, n)| n.clone()).unwrap_or_else(|| t("lc-choose-game"));
            egui::ComboBox::from_id_salt("replaygame").selected_text(current).width(220.0).show_ui(ui, |ui| {
                for (id, name) in &games {
                    changed |= ui.selectable_value(&mut self.replays.game, Some(id.clone()), name).clicked();
                }
            });
            let r = ui.add(egui::TextEdit::singleline(&mut self.replays.link_input).hint_text(t("lc-replay-link-hint")).desired_width(260.0));
            open_link = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            open_link |= ui.add_enabled(!self.replays.link_input.trim().is_empty(), egui::Button::new(t("lc-replay-open"))).clicked();
        });
        if changed {
            self.replays.local.clear();
            self.replays.server.clear();
            self.load_replays();
        }
        if open_link && !self.replays.link_input.trim().is_empty() {
            let link = std::mem::take(&mut self.replays.link_input);
            self.open_replay_link(&link);
        }
        if let Some(p) = &self.replays.problem {
            ui.label(RichText::new(p).color(WARN));
        }
        let rate = |h: &ReplayHeader| h.tick_rate;
        let mut open: Option<PathBuf> = None;
        let mut open_server: Option<ReplayInfo> = None;
        let mut delete: Option<PathBuf> = None;
        let mut more = false;
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            ui.label(RichText::new(t("lc-replay-here")).font(display(18.0)).color(Color32::WHITE));
            if self.replays.local.is_empty() {
                ui.label(RichText::new(t("lc-replay-none-here")).color(MUTED));
            }
            for (i, l) in self.replays.local.iter().enumerate() {
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let name = l.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        match &l.header {
                            Some(h) => {
                                let r = ui.button(t("lc-replay-open"));
                                if focus && i == 0 {
                                    r.request_focus();
                                }
                                if r.clicked() {
                                    open = Some(l.path.clone());
                                }
                                ui.label(RichText::new(crate::tr::date(h.started)).strong());
                                ui.label(
                                    RichText::new(tr!("lc-replay-line", time = clock(l.duration_ticks, rate(h)), version = h.game_version, who = people(h)))
                                        .color(MUTED)
                                        .size(13.0),
                                );
                                if h.ranked {
                                    badge(ui, &t("lc-replay-ranked"), ACCENT2);
                                }
                                if h.parent.is_some() {
                                    badge(ui, &t("lc-replay-resumed"), ACCENT2);
                                }
                                if l.truncated {
                                    badge(ui, &t("lc-replay-cut-badge"), WARN);
                                }
                                if self.settings.uploaded_replays.contains_key(&l.path.display().to_string()) {
                                    badge(ui, &t("lc-replay-uploaded"), OK);
                                }
                            }
                            None => {
                                ui.label(RichText::new(name).strong());
                                ui.label(RichText::new(l.problem.clone().unwrap_or_default()).color(WARN).size(13.0));
                                if ui.button(t("lc-remove")).clicked() {
                                    delete = Some(l.path.clone());
                                }
                            }
                        }
                    });
                });
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
            ui.label(RichText::new(t("lc-replay-on-server")).font(display(18.0)).color(Color32::WHITE));
            if let Some(n) = &self.replays.server_note {
                ui.label(RichText::new(n).color(MUTED));
            } else if self.replays.server.is_empty() {
                ui.label(RichText::new(t("lc-replay-none-server")).color(MUTED));
            }
            for r in &self.replays.server {
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("lc-replay-open")).clicked() {
                            open_server = Some(r.clone());
                        }
                        ui.label(RichText::new(crate::tr::date(r.created)).strong());
                        ui.label(
                            RichText::new(tr!("lc-replay-server-line", version = r.version, size = size_text(r.size), who = who(r))).color(MUTED).size(13.0),
                        );
                        if r.ranked {
                            badge(ui, &t("lc-replay-ranked"), ACCENT2);
                        }
                        if r.share_token.is_some() {
                            badge(ui, &t("lc-replay-shared"), OK);
                        }
                    });
                });
                ui.add_space(4.0);
            }
            if self.replays.more && ui.button(t("lc-replay-more")).clicked() {
                more = true;
            }
        });
        if let Some(p) = open {
            self.open_local(p);
        }
        if let Some(r) = open_server {
            self.open_server(r);
        }
        if let Some(p) = delete {
            let _ = std::fs::remove_file(&p);
            self.load_replays();
        }
        if more {
            self.load_more_replays();
        }
    }

    /// One replay: what it is, its timeline and charts, and what can be done with it.
    fn replay_detail(&mut self, ui: &mut egui::Ui) {
        let mut act: Option<Act> = None;
        let focus = std::mem::take(&mut self.pad.wants_focus);
        let back = ui
            .horizontal(|ui| {
                let b = ui.button(format!("< {}", t("lc-tab-replays")));
                if self.pad.active() {
                    crate::pad::glyph(ui, crate::pad::Glyph::B, 20.0);
                }
                b.clicked()
            })
            .inner;
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            act = Some(Act::Back);
        }
        let game = self
            .replays
            .open
            .as_ref()
            .and_then(|d| self.games.iter().find(|g| g.desc.id == d.header.game))
            .map(|g| (g.desc.name.clone(), g.desc.features.clone()));
        let username = self.social_account().and_then(|a| a.username);
        let fetching = self.fetching.is_some();
        let uploaded = self.replays.open.as_ref().is_some_and(|d| d.server.is_some());
        let online = self.online == Some(true);
        let problem = self.replays.problem.clone();
        let confirm = self.replays.confirm.clone();
        let server = self.settings.server();
        let Some(d) = self.replays.open.as_mut() else { return };
        let name = game.as_ref().map(|g| g.0.clone()).unwrap_or_else(|| d.header.game.clone());
        let features: Option<Features> = game.as_ref().and_then(|g| g.1.clone());
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            ui.label(RichText::new(tr!("lc-replay-title", game = name, date = crate::tr::date(d.header.started))).font(display(24.0)).color(Color32::WHITE));
            facts(ui, d);
            if d.truncated {
                ui.label(RichText::new(tr!("lc-replay-truncated", time = clock(d.end.saturating_sub(d.start), d.header.tick_rate))).color(WARN));
            }
            if let Some(e) = &d.unread {
                ui.label(RichText::new(tr!("lc-replay-part-unread", error = e)).color(WARN));
            }
            if let Some(p) = &problem {
                ui.label(RichText::new(p).color(WARN));
            }
            ui.add_space(4.0);
            // Watch and Resume.
            let can_watch = game.is_some() && !fetching;
            let resumable = features.as_ref().is_some_and(|f| f.supports("replay_resume"));
            let has_keyframe = d.keyframes.iter().any(|k| *k <= d.tick);
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add_enabled_ui(can_watch, |ui| primary_button(ui, &t("lc-replay-watch"), false)).inner;
                    if focus {
                        r.request_focus();
                    }
                    if r.clicked() {
                        act = Some(Act::Start(ReplayLaunch::Watch { file: d.file.clone() }));
                    }
                    // A game that can never play on from a replay gets no Resume button at all;
                    // one that can, but not from this moment, gets it greyed with the reason.
                    if resumable {
                        let resume = ui.add_enabled(
                            can_watch && has_keyframe,
                            egui::Button::new(tr!("lc-replay-resume-at", time = clock(d.tick.saturating_sub(d.start), d.header.tick_rate))),
                        );
                        if can_watch && !has_keyframe {
                            ui.label(RichText::new(t("lc-replay-no-keyframe")).color(crate::app::MUTED).size(13.0));
                        }
                        if resume.clicked() {
                            act = Some(Act::Start(ReplayLaunch::Resume { file: d.file.clone(), tick: d.tick }));
                        }
                    }
                });
                if game.is_none() {
                    ui.label(RichText::new(tr!("lc-replay-unknown-game", game = d.header.game)).color(WARN).size(13.0));
                }
                ui.label(RichText::new(tr!("lc-replay-needs-build", version = d.header.game_version)).color(MUTED).size(13.0));
                timeline(ui, d);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(clock(d.tick.saturating_sub(d.start), d.header.tick_rate)).strong());
                    let rate = d.header.tick_rate.max(1) as i64;
                    for (s, label) in [
                        (-30, tr!("lc-replay-back", seconds = 30)),
                        (-5, tr!("lc-replay-back", seconds = 5)),
                        (5, tr!("lc-replay-forward", seconds = 5)),
                        (30, tr!("lc-replay-forward", seconds = 30)),
                    ] {
                        if ui.button(label).clicked() {
                            d.tick = (d.tick as i64 + s * rate).clamp(d.start as i64, d.end as i64) as u64;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            // What can be done with the file and the server's copy.
            card(ui, |ui| {
                let mine = d.server.as_ref().is_some_and(|s| username.as_deref() == Some(s.owner.as_str()));
                let player = d.server.as_ref().is_some_and(|s| s.players.iter().any(|p| Some(p.name.as_str()) == username.as_deref()));
                ui.horizontal_wrapped(|ui| {
                    if !uploaded && ui.add_enabled(online && username.is_some(), egui::Button::new(t("lc-replay-upload"))).clicked() {
                        act = Some(Act::Upload);
                    }
                    if let Some(s) = &d.server {
                        if mine || player {
                            if s.share_token.is_none() {
                                if ui.button(t("lc-replay-share")).clicked() {
                                    act = Some(Act::Share(s.id.clone()));
                                }
                            } else {
                                if ui.button(t("lc-replay-copy-link")).clicked() {
                                    act = Some(Act::CopyLink);
                                }
                                if ui.button(t("lc-replay-unshare")).clicked() {
                                    act = Some(Act::Unshare(s.id.clone()));
                                }
                            }
                        }
                        if mine && ui.add(egui::Button::new(RichText::new(t("lc-replay-delete-server")).color(crate::features::MISSING))).clicked() {
                            self.replays.confirm = Some(Confirm::DeleteServer(s.id.clone()));
                        }
                        if !mine && ui.button(t("lc-replay-report")).clicked() {
                            self.replays.confirm = Some(Confirm::Report(s.id.clone()));
                        }
                    }
                    if d.file.starts_with(warpzone_core::paths::home().join("replays"))
                        && ui.add(egui::Button::new(RichText::new(t("lc-replay-delete-local")).color(crate::features::MISSING))).clicked()
                    {
                        self.replays.confirm = Some(Confirm::DeleteLocal(d.file.clone()));
                    }
                });
                if let Some(link) = d.server.as_ref().and_then(|s| s.share_token.as_ref().map(|tok| share_link(&server, &s.id, tok))) {
                    ui.label(RichText::new(link).monospace().size(13.0).color(MUTED));
                    ui.label(RichText::new(t("lc-replay-share-about")).color(MUTED).size(13.0));
                }
                match &confirm {
                    Some(Confirm::DeleteServer(id)) => {
                        ui.label(RichText::new(t("lc-replay-delete-server-ask")).color(WARN));
                        ask(ui, &mut self.replays.confirm, || Act::Delete(id.clone()), &mut act);
                    }
                    Some(Confirm::DeleteLocal(p)) => {
                        ui.label(RichText::new(t("lc-replay-delete-local-ask")).color(WARN));
                        ask(ui, &mut self.replays.confirm, || Act::DeleteLocal(p.clone()), &mut act);
                    }
                    Some(Confirm::Report(id)) => {
                        ui.label(RichText::new(t("lc-replay-report-ask")).color(WARN));
                        ui.horizontal_wrapped(|ui| {
                            for r in REPORT_REASONS {
                                if ui.button(crate::app::reason_label(r)).clicked() {
                                    act = Some(Act::Report(id.clone(), r.to_string()));
                                    self.replays.confirm = None;
                                }
                            }
                            if ui.button(t("lc-cancel")).clicked() {
                                self.replays.confirm = None;
                            }
                        });
                    }
                    None => {}
                }
            });
            ui.add_space(6.0);
            // The game's numbers: one chart each, since their units differ.
            if d.series.is_empty() {
                ui.label(RichText::new(t("lc-replay-no-stats")).color(MUTED));
            } else {
                ui.label(RichText::new(t("lc-replay-stats")).font(display(18.0)).color(Color32::WHITE));
            }
            let mut pick = None;
            for s in &d.series {
                card(ui, |ui| pick = chart(ui, s, d).or(pick));
                ui.add_space(4.0);
            }
            if let Some(tick) = pick {
                d.tick = tick;
            }
            events_list(ui, d);
        });
        if let Some(a) = act {
            self.replay_act(a);
        }
    }

    fn replay_act(&mut self, a: Act) {
        let (accounts, id) = (self.accounts.clone(), self.social.account.clone());
        self.replays.problem = None;
        match a {
            Act::Back => {
                self.replays.open = None;
                self.replays.confirm = None;
                self.load_replays();
            }
            Act::Start(how) => {
                let Some(d) = &self.replays.open else { return };
                let (game, version, lock) = (d.header.game.clone(), d.header.game_version.clone(), d.header.lockfile.clone());
                let Some(rules) = d.header.rules.clone() else {
                    self.launch_build(&game, &version, how.args(), Vec::new(), lock);
                    return;
                };
                // Any build with the replay's rules number plays it back
                // (2026-12-27); the exact build only when none has it.
                let api = self.api.clone();
                self.jobs.run(move || {
                    let version = crate::app::build_with_rules(&api, &game, &rules).unwrap_or(version);
                    Box::new(move |app: &mut App| app.launch_build(&game, &version, how.args(), Vec::new(), lock))
                });
            }
            Act::CopyLink => {
                let Some(link) = self
                    .replays
                    .open
                    .as_ref()
                    .and_then(|d| d.server.as_ref())
                    .and_then(|s| s.share_token.as_ref().map(|tok| share_link(&self.settings.server(), &s.id, tok)))
                else {
                    return;
                };
                self.jobs_ctx().copy_text(link);
                self.toast(t("lc-friends-copied"));
            }
            Act::Upload => {
                let Some(d) = &self.replays.open else { return };
                let (file, game) = (d.file.clone(), d.header.game.clone());
                self.replays.busy = true;
                self.jobs.run(move || {
                    let r = accounts.api(&id).and_then(|api| {
                        let ticks = ReplayReader::open(&file).map_err(|e| e.to_string())?.duration_ticks();
                        api.upload_replay(&game, &file, ticks).map_err(|e| e.to_string())
                    });
                    Box::new(move |app: &mut App| {
                        app.replays.busy = false;
                        match r {
                            Ok(info) => {
                                app.settings.uploaded_replays.insert(file.display().to_string(), info.id.clone());
                                app.settings.save();
                                if let Some(d) = app.replays.open.as_mut() {
                                    d.server = Some(info);
                                }
                                app.toast(t("lc-replay-upload-done"));
                            }
                            Err(e) => app.replays.problem = Some(tr!("lc-replay-upload-failed", error = e)),
                        }
                    })
                });
            }
            Act::Share(rid) => self.share(accounts, id, rid, true),
            Act::Unshare(rid) => self.share(accounts, id, rid, false),
            Act::Delete(rid) => {
                self.jobs.run(move || {
                    let r = accounts.api(&id).and_then(|api| api.delete_replay(&rid).map_err(|e| e.to_string()));
                    Box::new(move |app: &mut App| match r {
                        Ok(_) => {
                            app.settings.uploaded_replays.retain(|_, v| *v != rid);
                            app.settings.save();
                            let gone_file = app.replays.open.as_ref().is_some_and(|d| !d.file.starts_with(warpzone_core::paths::home().join("replays")));
                            if let Some(d) = app.replays.open.as_mut() {
                                d.server = None;
                            }
                            if gone_file {
                                app.replays.open = None;
                            }
                            app.toast(t("lc-replay-deleted"));
                            app.load_replays();
                        }
                        Err(e) => app.replays.problem = Some(e),
                    })
                });
            }
            Act::DeleteLocal(p) => match std::fs::remove_file(&p) {
                Ok(()) => {
                    self.settings.uploaded_replays.remove(&p.display().to_string());
                    self.settings.save();
                    self.replays.open = None;
                    self.toast(t("lc-replay-deleted"));
                    self.load_replays();
                }
                Err(e) => self.replays.problem = Some(e.to_string()),
            },
            Act::Report(rid, reason) => {
                let game = self.replays.open.as_ref().map(|d| d.header.game.clone());
                let req = ReportRequest { target: format!("replay:{rid}"), game, name: String::new(), version: None, reason, detail: None };
                self.jobs.run(move || {
                    let r = accounts.api(&id).and_then(|api| api.report(&req).map_err(|e| e.to_string()));
                    Box::new(move |app: &mut App| match r {
                        Ok(_) => app.toast(t("lc-replay-reported")),
                        Err(e) => app.replays.problem = Some(e),
                    })
                });
            }
        }
    }

    fn share(&mut self, accounts: std::sync::Arc<dyn crate::players::Accounts>, id: String, rid: String, on: bool) {
        self.jobs.run(move || {
            let r = accounts.api(&id).and_then(|api| if on { api.share_replay(&rid) } else { api.unshare_replay(&rid) }.map_err(|e| e.to_string()));
            Box::new(move |app: &mut App| match r {
                Ok(s) => {
                    if let Some(info) = app.replays.open.as_mut().and_then(|d| d.server.as_mut()) {
                        info.share_token = s.token;
                    }
                    app.toast(if on { t("lc-replay-share-done") } else { t("lc-replay-unshare-done") });
                }
                Err(e) => app.replays.problem = Some(e),
            })
        });
    }
}

/// Yes or Cancel under a question.
fn ask(ui: &mut egui::Ui, confirm: &mut Option<Confirm>, then: impl FnOnce() -> Act, act: &mut Option<Act>) {
    ui.horizontal(|ui| {
        if ui.button(t("lc-yes")).clicked() {
            *act = Some(then());
            *confirm = None;
        }
        if ui.button(t("lc-cancel")).clicked() {
            *confirm = None;
        }
    });
}

/// The header in a few words.
fn facts(ui: &mut egui::Ui, d: &Detail) {
    let h = &d.header;
    let who = d.server.as_ref().map(who).filter(|w| !w.is_empty()).unwrap_or_else(|| people(h));
    let rate = h.tick_rate;
    ui.label(
        RichText::new(tr!("lc-replay-facts", time = clock(d.end.saturating_sub(d.start), rate), version = h.game_version, build = h.build, rate = rate))
            .color(MUTED)
            .size(13.0),
    );
    ui.label(RichText::new(who).color(MUTED).size(13.0));
    ui.horizontal_wrapped(|ui| {
        if h.ranked {
            badge(ui, &t("lc-replay-ranked"), ACCENT2);
        }
        if h.lockfile.is_some() {
            badge(ui, &t("lc-badge-modded"), ACCENT2);
        }
        if let Some(p) = &h.parent {
            badge(ui, &tr!("lc-replay-parent", time = clock(p.tick, rate)), ACCENT2);
        }
    });
}

/// x position of `tick` in `rect`.
fn x_of(tick: u64, d: &Detail, rect: Rect) -> f32 {
    let span = d.end.saturating_sub(d.start).max(1) as f32;
    rect.left() + tick.saturating_sub(d.start) as f32 / span * rect.width()
}

/// The tick under `x`.
fn tick_at(x: f32, d: &Detail, rect: Rect) -> u64 {
    let f = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    d.start + (f as f64 * d.end.saturating_sub(d.start) as f64).round() as u64
}

/// Whole pixels: lines stay crisp, as the launcher's pixel art does.
fn snap(ui: &egui::Ui, v: f32) -> f32 {
    let p = ui.pixels_per_point();
    (v * p).round() / p
}

/// The whole game as a strip: click or drag to choose a moment. Small marks are
/// the keyframes (where a game can start from), dots what the timeline has.
fn timeline(ui: &mut egui::Ui, d: &mut Detail) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), egui::Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(18, 18, 31));
    let mid = rect.center().y;
    p.rect_filled(Rect::from_min_max(pos2(rect.left(), mid - 1.0), pos2(rect.right(), mid + 1.0)), 0, crate::app::LINE);
    for k in &d.keyframes {
        let x = snap(ui, x_of(*k, d, rect));
        p.rect_filled(Rect::from_min_max(pos2(x, mid - 5.0), pos2(x + 1.0, mid + 5.0)), 0, Color32::from_rgb(92, 92, 120));
    }
    for e in d.events.iter().take(2000) {
        let x = snap(ui, x_of(e.tick, d, rect));
        p.rect_filled(Rect::from_center_size(pos2(x, mid - 10.0), Vec2::splat(3.0)), 0, MUTED);
    }
    let x = snap(ui, x_of(d.tick, d, rect));
    p.rect_filled(Rect::from_min_max(pos2(x - 1.0, rect.top()), pos2(x + 1.0, rect.bottom())), 0, ACCENT2);
    if (r.clicked() || r.dragged())
        && let Some(pos) = r.interact_pointer_pos()
    {
        d.tick = tick_at(pos.x, d, rect);
    }
    r.on_hover_text(t("lc-replay-timeline-tip"));
}

/// The value of a series at `tick`: the last one recorded by then.
fn value_at(s: &Series, tick: u64) -> Option<f64> {
    let i = s.points.partition_point(|p| p.0 <= tick);
    i.checked_sub(1).map(|i| s.points[i].1)
}

/// One series as a stepped line: it held each value until the next one came. The
/// title names it, so there is no legend; hovering shows the value, clicking
/// chooses the moment.
fn chart(ui: &mut egui::Ui, s: &Series, d: &Detail) -> Option<u64> {
    let at_cursor = value_at(s, d.tick).map(number).unwrap_or_else(|| "–".into());
    ui.horizontal(|ui| {
        ui.label(RichText::new(&s.label).strong());
        if let Some(u) = &s.unit {
            ui.label(RichText::new(u).color(MUTED).size(13.0));
        }
        ui.label(RichText::new(at_cursor).color(Color32::WHITE));
    });
    if s.points.is_empty() {
        ui.label(RichText::new(t("lc-replay-series-empty")).color(MUTED).size(13.0));
        return None;
    }
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), egui::Sense::click());
    let plot = Rect::from_min_max(rect.min + vec2(46.0, 4.0), rect.max - vec2(4.0, 16.0));
    let p = ui.painter_at(rect);
    let (mut lo, mut hi) = s.points.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v.1), h.max(v.1)));
    // Amounts start at zero, or a small change looks like a big one.
    if lo > 0.0 {
        lo = 0.0;
    }
    if hi <= lo {
        hi = lo + 1.0;
    }
    let y = |v: f64| snap(ui, plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height());
    let hair = crate::app::LINE;
    for f in [0.0, 0.5, 1.0] {
        let yy = y(lo + (hi - lo) * f);
        p.rect_filled(Rect::from_min_max(pos2(plot.left(), yy), pos2(plot.right(), yy + 1.0)), 0, hair);
        p.text(pos2(plot.left() - 6.0, yy), egui::Align2::RIGHT_CENTER, number(lo + (hi - lo) * f), egui::FontId::proportional(11.0), MUTED);
    }
    let rate = d.header.tick_rate;
    p.text(pos2(plot.left(), plot.bottom() + 3.0), egui::Align2::LEFT_TOP, clock(0, rate), egui::FontId::proportional(11.0), MUTED);
    p.text(
        pos2(plot.right(), plot.bottom() + 3.0),
        egui::Align2::RIGHT_TOP,
        clock(d.end.saturating_sub(d.start), rate),
        egui::FontId::proportional(11.0),
        MUTED,
    );
    let mut last: Option<(f32, f32)> = None;
    for (tick, v) in &s.points {
        let (x, yy) = (snap(ui, x_of(*tick, d, plot)), y(*v));
        if let Some((lx, ly)) = last {
            p.rect_filled(Rect::from_min_max(pos2(lx, ly - 1.0), pos2(x.max(lx + 1.0), ly + 1.0)), 0, ACCENT2);
            p.rect_filled(Rect::from_min_max(pos2(x - 1.0, ly.min(yy) - 1.0), pos2(x + 1.0, ly.max(yy) + 1.0)), 0, ACCENT2);
        }
        last = Some((x, yy));
    }
    if s.points.len() == 1
        && let Some((x, yy)) = last
    {
        p.rect_filled(Rect::from_center_size(pos2(x, yy), Vec2::splat(8.0)), 0, ACCENT2);
    }
    let cursor = snap(ui, x_of(d.tick, d, plot));
    p.rect_filled(Rect::from_min_max(pos2(cursor, plot.top()), pos2(cursor + 1.0, plot.bottom())), 0, Color32::WHITE);
    let hover = resp.hover_pos().filter(|h| plot.expand(4.0).contains(*h));
    if let Some(h) = hover {
        let tick = tick_at(h.x, d, plot);
        p.rect_filled(Rect::from_min_max(pos2(snap(ui, h.x), plot.top()), pos2(snap(ui, h.x) + 1.0, plot.bottom())), 0, MUTED);
        if let Some(v) = value_at(s, tick) {
            resp.clone().on_hover_text_at_pointer(format!("{}  {}", clock(tick.saturating_sub(d.start), rate), number(v)));
        }
        if resp.clicked() {
            return Some(tick);
        }
    }
    None
}

/// The game's timeline: what happened when, by kind. Numbers and ids only.
fn data_text(v: &serde_json::Value) -> String {
    let word = |v: &serde_json::Value| match v {
        serde_json::Value::String(s) => s.clone(),
        o => o.to_string(),
    };
    let text = match v {
        serde_json::Value::Object(m) => m.iter().map(|(k, v)| format!("{k}: {}", word(v))).collect::<Vec<_>>().join(", "),
        serde_json::Value::Null => String::new(),
        o => word(o),
    };
    if text.chars().count() > 90 { text.chars().take(90).chain(['…']).collect() } else { text }
}

fn events_list(ui: &mut egui::Ui, d: &mut Detail) {
    if d.events.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(t("lc-replay-events")).font(display(18.0)).color(Color32::WHITE));
    let kinds = d.kinds.clone();
    let filter = d.filter.clone();
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(filter.is_none(), t("lc-replay-all-kinds")).clicked() {
                d.filter = None;
            }
            for (k, n) in kinds.iter().take(16) {
                if ui.selectable_label(filter.as_deref() == Some(k), n).clicked() {
                    d.filter = Some(k.clone());
                }
            }
        });
        let label = |kind: &str| kinds.iter().find(|(k, _)| k == kind).map(|(_, n)| n.as_str()).unwrap_or(kind).to_string();
        let matching: Vec<&TimelineEvent> = d.events.iter().filter(|e| filter.as_ref().is_none_or(|f| *f == e.kind)).collect();
        let mut pick = None;
        for e in matching.iter().take(MAX_EVENTS) {
            let text = format!("{}  {}  {}", clock(e.tick.saturating_sub(d.start), d.header.tick_rate), label(&e.kind), data_text(&e.data));
            if ui.add(egui::Button::new(RichText::new(text).size(13.0)).frame(false).stroke(Stroke::NONE)).on_hover_text(t("lc-replay-event-tip")).clicked() {
                pick = Some(e.tick);
            }
        }
        if matching.len() > MAX_EVENTS {
            ui.label(RichText::new(tr!("lc-replay-events-more", shown = MAX_EVENTS, count = matching.len())).color(MUTED).size(13.0));
        }
        if let Some(tick) = pick {
            d.tick = tick.clamp(d.start, d.end);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use warpzone_protocol::replay::ReplayStat;

    fn header(keys: &[&str]) -> ReplayHeader {
        ReplayHeader {
            game: "demo-game".into(),
            game_version: "1.0".into(),
            build: "b".into(),
            tick_rate: 60,
            stats: keys.iter().map(|k| ReplayStat { key: k.to_string() }).collect(),
            ..Default::default()
        }
    }

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn ids_cannot_leave_the_cache() {
        assert!(valid_id(ID));
        assert!(!valid_id("../../etc/passwd") && !valid_id("") && !valid_id(&"g".repeat(32)));
    }

    #[test]
    fn times_read_like_a_game_clock() {
        assert_eq!(clock(0, 60), "0:00");
        assert_eq!(clock(3660, 60), "1:01");
        assert_eq!(clock(7322 * 60, 60), "2:02:02");
        assert_eq!(clock(90, 0), "1:30", "a header without a rate does not divide by zero");
    }

    #[test]
    fn numbers_stay_short() {
        assert_eq!((number(12.0), number(12.25), number(12_345.0), number(2_500_000.0)), ("12".into(), "12.2".into(), "12.3k".into(), "2.5M".into()));
    }

    #[test]
    fn keys_become_names() {
        assert_eq!(plain_name("army_size"), "Army size");
        assert_eq!(plain_name("apm"), "Apm");
        assert_eq!(plain_name("_"), "_");
    }

    #[test]
    fn share_links_go_there_and_back() {
        let l = share_link("https://warpzone.example.org", ID, "tok-1");
        assert_eq!(l, format!("warpzone://replay/warpzone.example.org/{ID}#tok-1"));
        assert_eq!(parse_link(&l), Some((Some("warpzone.example.org".into()), ID.into(), Some("tok-1".into()))));
        assert_eq!(parse_link(&format!(" warpzone://replay/{ID} ")), Some((None, ID.into(), None)));
        let api = format!("https://a.org/api/v1/replays/{ID}/file?x=1&token=abc");
        assert_eq!(parse_link(&api), Some((Some("https://a.org".into()), ID.into(), Some("abc".into()))));
        assert_eq!(parse_link("warpzone://replay/../../x#t"), None);
        assert_eq!(parse_link("warpzone://join/abc"), None);
        assert_eq!(
            parse_link(&format!("https://warpzone.example.org/replay/{ID}#tok-1")),
            Some((Some("https://warpzone.example.org".into()), ID.into(), Some("tok-1".into())))
        );
        assert_eq!(parse_link(&format!("https://warpzone.example.org/replay/{ID}")), Some((Some("https://warpzone.example.org".into()), ID.into(), None)));
        assert_eq!(parse_link("nonsense"), None);
        // A token is only ever letters, digits, - and _.
        assert_eq!(parse_link(&format!("warpzone://replay/{ID}#a b")).unwrap().2, None);
    }

    #[test]
    fn only_declared_series_are_charted() {
        let h = header(&["income", "army"]);
        let stats = vec![
            StatPoint { tick: 20, key: "income".into(), value: 2.0 },
            StatPoint { tick: 10, key: "income".into(), value: 1.0 },
            StatPoint { tick: 10, key: "undeclared".into(), value: 9.0 },
            StatPoint { tick: 11, key: "army".into(), value: f64::NAN },
        ];
        let s = series_of(&h, &stats, None);
        assert_eq!(s.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(), ["income", "army"]);
        assert_eq!(s[0].points, vec![(10, 1.0), (20, 2.0)]);
        assert_eq!(s[0].label, "Income");
        assert!(s[1].points.is_empty());
    }

    #[test]
    fn a_spike_survives_thinning() {
        let mut p: Vec<(u64, f64)> = (0..100_000).map(|i| (i, 1.0)).collect();
        p[54_321].1 = 500.0;
        let t = thin(p, 1000);
        assert!(t.len() <= 1002, "{}", t.len());
        assert!(t.iter().any(|x| x.1 == 500.0));
        assert!(t.windows(2).all(|w| w[0].0 <= w[1].0));
        let few = vec![(1, 1.0), (2, 2.0)];
        assert_eq!(thin(few.clone(), 1000), few);
    }

    #[test]
    fn the_value_at_a_moment_is_the_last_one_recorded() {
        let s = Series { key: "k".into(), label: "K".into(), unit: None, points: vec![(10, 1.0), (20, 2.0)] };
        assert_eq!((value_at(&s, 5), value_at(&s, 10), value_at(&s, 19), value_at(&s, 99)), (None, Some(1.0), Some(1.0), Some(2.0)));
    }

    #[test]
    fn a_file_that_is_no_replay_says_so_in_the_list() {
        let dir = std::env::temp_dir().join(format!("wz-replays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.wzreplay");
        std::fs::write(&f, b"not a replay at all, nothing like it").unwrap();
        let l = read_local(&f);
        assert!(l.header.is_none());
        assert_eq!(l.problem, Some(t("lc-replay-not-a-replay")));
        std::fs::write(&f, b"WZREPLAY\x01\0\0\0").unwrap();
        assert_eq!(read_local(&f).problem, Some(t("lc-replay-cut-short")));
        assert!(read_detail(&f, None).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A real file, cut in the middle: it opens, says so, and shows what is left.
    #[test]
    fn a_truncated_file_still_opens() {
        use warpzone_kit::replay::{ReplayGame, ReplayOptions, ReplayWriter};
        struct Game(u64);
        impl ReplayGame for Game {
            fn snapshot(&self) -> Vec<u8> {
                self.0.to_le_bytes().to_vec()
            }
            fn restore(&mut self, s: &[u8]) -> warpzone_kit::Result<()> {
                self.0 = u64::from_le_bytes(s.try_into().map_err(|_| warpzone_kit::Error::Invalid("state".into()))?);
                Ok(())
            }
            fn step(&mut self, _: u64, _: &[warpzone_kit::replay::SeatInput<'_>]) {
                self.0 += 1;
            }
            fn checksum(&self) -> u64 {
                self.0
            }
        }
        let dir = std::env::temp_dir().join(format!("wz-replays-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wzreplay");
        let game = Game(0);
        let opts = ReplayOptions { keyframe_ticks: 60, ..Default::default() };
        let mut w = ReplayWriter::start(std::fs::File::create(&f).unwrap(), header(&["income"]), opts, &game, None).unwrap();
        for i in 0..600 {
            w.record_stat("income", i as f64).unwrap();
            w.end_tick(&game, None).unwrap();
        }
        w.finish().unwrap();
        let whole = std::fs::read(&f).unwrap();
        let d = read_detail(&f, None).unwrap();
        assert!(!d.truncated && !d.series[0].points.is_empty() && !d.keyframes.is_empty());
        std::fs::write(&f, &whole[..whole.len() * 3 / 4]).unwrap();
        let l = read_local(&f);
        assert!(l.truncated && l.problem.is_none());
        let cut = read_detail(&f, None).unwrap();
        assert!(cut.truncated && cut.end < d.end, "{} {}", cut.end, d.end);
        let _ = std::fs::remove_dir_all(dir);
    }
}
