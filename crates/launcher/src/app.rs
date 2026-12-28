//! The launcher's UI and state.

use crate::art;
use crate::common_settings::{self, CommonSettings};
use crate::features;
use crate::jobs::{Apply, Jobs};
use crate::journals::{self, Journals};
use crate::lobby::{self, Lobby};
use crate::pad::{Btn, Glyph};
use crate::players::{self, Accounts, LocalAccount};
use crate::settings::{ArtChoice, Settings, TileAction};
use crate::steam;
use crate::system;
use crate::tileart;
use crate::tr::{t, tr};
use crate::warp;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, TextureHandle, TextureOptions, Vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use warpzone_core::api::Api;
use warpzone_core::gamedata::{self, Check, Found};
use warpzone_core::identity::Identity;
use warpzone_core::install::{self, Installed};
use warpzone_protocol::api::*;
use warpzone_protocol::descriptor::{DataRequirement, GameDescriptor};

pub const BG: Color32 = Color32::from_rgb(11, 11, 20);
pub const PANEL: Color32 = Color32::from_rgb(23, 23, 40);
pub const LINE: Color32 = Color32::from_rgb(42, 42, 68);
pub const ACCENT: Color32 = Color32::from_rgb(124, 92, 255);
pub const ACCENT2: Color32 = Color32::from_rgb(34, 211, 238);
pub const MUTED: Color32 = Color32::from_rgb(154, 154, 184);
pub const OK: Color32 = Color32::from_rgb(52, 211, 153);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
/// In a start's arguments (never passed on): the player chose to start the
/// game with its menus, not in warp mode.
pub const MENU_START: &str = "\u{0}menus";

/// The ⚡ of Warp.
pub const WARP: Color32 = Color32::from_rgb(255, 214, 64);

/// The top bar: what the logo and the name at the right take.
const LOGO_W: f32 = 170.0;
const STATUS_W: f32 = 230.0;

pub struct DataScan {
    pub req: DataRequirement,
    pub present: bool,
    pub found: Vec<(Found, Check)>,
    /// What the player picked (or the best automatic choice).
    pub chosen: Option<PathBuf>,
}

impl DataScan {
    /// Ready if already in place, a usable source was found, or the launcher
    /// can download it by itself (freeware with `fetch`).
    pub fn ready(&self) -> bool {
        self.present || self.chosen.is_some() || gamedata::fetchable(&self.req)
    }

    /// Nothing usable here yet, but the launcher can download it.
    pub fn needs_fetch(&self) -> bool {
        !self.present && self.chosen.is_none() && gamedata::fetchable(&self.req)
    }
}

/// Look for every requirement and pick the best automatic choice for each.
pub(crate) fn scan_reqs(reqs: Vec<DataRequirement>, inst_dir: Option<&Path>, extra: &[PathBuf]) -> Vec<DataScan> {
    reqs.into_iter()
        .map(|req| {
            let present = gamedata::present(&req, inst_dir);
            let found: Vec<(Found, Check)> = gamedata::find(&req, extra)
                .into_iter()
                .map(|f| {
                    let c = gamedata::check(&req, &f.path);
                    (f, c)
                })
                .collect();
            // Best automatic choice: verified first, then unchecked/unknown; never unsupported.
            let chosen = found
                .iter()
                .find(|(_, c)| matches!(c, Check::Verified(_)))
                .or_else(|| found.iter().find(|(_, c)| matches!(c, Check::Unchecked)))
                .map(|(f, _)| f.path.clone());
            DataScan { req, present, found, chosen }
        })
        .collect()
}

/// Progress of a data download, shown as the game's busy line (throttled).
fn progress_sender(jobs: &Jobs, gid: &str) -> impl FnMut(&str, u64, u64) + use<> {
    let (jobs, gid) = (jobs.clone(), gid.to_string());
    let mut last: Option<Instant> = None;
    move |label: &str, done: u64, total: u64| {
        if last.is_some_and(|l| l.elapsed() < Duration::from_millis(100)) {
            return;
        }
        last = Some(Instant::now());
        let (gid, busy) = (gid.clone(), tr!("lc-downloading", what = label));
        jobs.send(Box::new(move |app: &mut App| {
            if let Some(g) = app.game(&gid) {
                g.busy = Some(busy);
                g.progress = Some((done, total));
            }
        }));
    }
}

/// Download what `scans` can fetch and has nowhere else; returns the errors
/// ("label: reason"). `progress` gets (label, bytes so far, total).
fn fetch_missing(api: &Api, scans: &[DataScan], progress: &mut dyn FnMut(&str, u64, u64)) -> Vec<String> {
    let mut errors = Vec::new();
    for s in scans.iter().filter(|s| s.needs_fetch()) {
        let total = s.req.fetch.first().map(|f| f.size).unwrap_or(0);
        if let Err(e) = gamedata::fetch(api, &s.req, &mut |done| progress(crate::tr::text(&s.req.label), done, total)) {
            errors.push(tr!("lc-download-failed", what = crate::tr::text(&s.req.label), error = e.to_string()));
        }
    }
    errors
}

pub struct GameState {
    pub desc: GameDescriptor,
    pub release: Option<ReleaseInfo>,
    pub installed: Option<Installed>,
    pub changelog: Vec<ChangelogEntry>,
    pub data: Option<Vec<DataScan>>,
    pub busy: Option<String>,
    pub progress: Option<(u64, u64)>,
    pub error: Option<String>,
    /// The library tile (portrait art) and where it came from.
    pub portrait: Option<TextureHandle>,
    pub art_source: Option<tileart::Source>,
    /// The game's title on SteamGridDB: the library is sorted by it.
    pub sgdb_name: Option<String>,
    pub running: bool,
}

/// The name players see: "Some Game (some-game-port)" is "Some Game" — a
/// project id in brackets says nothing to them.
pub fn tidy_name(mut d: GameDescriptor) -> GameDescriptor {
    let suffix = format!(" ({})", d.id);
    if let Some(n) = d.name.strip_suffix(&suffix).filter(|n| !n.trim().is_empty()) {
        d.name = n.trim().to_string();
    }
    d
}

impl GameState {
    fn new(desc: GameDescriptor) -> GameState {
        let desc = tidy_name(desc);
        let installed = install::installed(&desc.id);
        GameState {
            desc,
            release: None,
            installed,
            changelog: Vec::new(),
            data: None,
            busy: None,
            progress: None,
            error: None,
            portrait: None,
            art_source: None,
            sgdb_name: None,
            running: false,
        }
    }

    /// The name the library is sorted by: SteamGridDB's title, else ours.
    pub fn sort_name(&self) -> &str {
        self.sgdb_name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&self.desc.name)
    }

    pub fn platform_asset(&self) -> bool {
        self.release.as_ref().is_some_and(|r| install::asset_for(r, install::platform()).is_some())
    }

    /// Can this game run here at all? Installed or installing, or its
    /// descriptor names a download for this platform (the Deck also takes
    /// the Linux build, Linux and the Deck an AppImage). A Windows-only game
    /// is not shown in the Linux launcher, an Android-only one nowhere.
    pub fn runs_here(&self) -> bool {
        self.installed.is_some() || self.busy.is_some() || self.desc.install.as_ref().is_some_and(|i| runs_on(&i.assets, install::platform()))
    }

    pub fn update_available(&self) -> bool {
        match (&self.installed, &self.release) {
            (Some(i), Some(r)) => i.version != r.version && install::asset_for(r, install::platform()).is_some(),
            _ => false,
        }
    }

    pub fn data_ready(&self) -> bool {
        self.data.as_ref().is_none_or(|d| d.iter().all(|s| s.ready() || s.req.optional))
    }

    /// Has any data block, optional or not, nothing found yet? An optional
    /// one does not hold up installing, but its files may still be elsewhere.
    pub fn data_missing(&self) -> bool {
        self.data.as_ref().is_some_and(|d| d.iter().any(|s| !s.ready()))
    }
}

/// Does a descriptor's `install.assets` have a build for `platform`?
fn runs_on(assets: &std::collections::BTreeMap<String, String>, platform: &str) -> bool {
    let ok: &[&str] = match platform {
        "deck" => &["deck", "linux", "appimage"],
        "linux" => &["linux", "appimage"],
        p => &[p],
    };
    ok.iter().any(|p| assets.contains_key(*p))
}

pub use features::warps;

/// The catalog as the server sent it last (`/api/v1/games`, raw, so keys
/// newer than this launcher survive): the library and `--warp` work before
/// the server answers and offline. Games read the copy
/// `warpzone_kit::warp::catalog::store` writes for them to list the games
/// they can switch to.
fn catalog_cache() -> PathBuf {
    let full = warpzone_kit::warp::catalog::full_path();
    if full.exists() { full } else { warpzone_kit::warp::catalog::path() }
}

/// The descriptors of a catalog this launcher can read (keys it does not
/// know are ignored, unreadable entries skipped, not the whole list).
fn parse_catalog(raw: &serde_json::Value) -> Vec<GameDescriptor> {
    raw.as_array().map(|l| l.iter().filter_map(|v| warpzone_kit::warp::catalog::descriptor(v.clone()).ok()).collect()).unwrap_or_default()
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Tab {
    Library,
    Rooms,
    Ladder,
    Mods,
    Moderation,
    /// The feedback box as a page of its own (controller mode; with mouse
    /// and keyboard it is the bar at the bottom).
    Feedback,
    /// The accounts on this computer.
    Players,
    Settings,
    /// Friends of a local account.
    Friends,
    /// What every local account earned, per game.
    Achievements,
    /// Recordings on this computer and on the server.
    Replays,
}

pub enum Primary {
    Busy(String),
    Running,
    Install,
    Update,
    Play,
    FindData,
    Unavailable(String),
}

pub struct Queue {
    pub game: String,
    pub queue: String,
    pub client: warpzone_core::client::Client,
    pub since: Instant,
    pub status: String,
}

/// "Change artwork": SteamGridDB grids of a game (or of another game the
/// player searched for), a local file, or the generated art.
pub struct Picker {
    pub game: String,
    /// The SteamGridDB game whose grids are shown, and its name.
    pub sgdb: Option<(u64, String)>,
    pub query: String,
    pub hits: Vec<warpzone_core::griddb::GameHit>,
    pub grids: Vec<warpzone_core::griddb::Grid>,
    pub page: u32,
    pub more: bool,
    pub thumbs: std::collections::HashMap<u64, TextureHandle>,
    pub loading: bool,
    pub error: Option<String>,
    /// The controller's focus was put on the first picture.
    pub focused: bool,
}

/// A screenshot step's page: the game the warp and feature shots show.
pub const SHOT_WARP_GAME: &str = "@warp-game";

/// A start through the Steam compatibility tool.
/// How long a Steam start may go without its game running before the
/// launcher's window comes up to say why.
const STEAM_COMPAT_PATIENCE: Duration = Duration::from_secs(20);

pub struct SteamCompat {
    /// The Steam game's install folder.
    pub dir: PathBuf,
    /// The original's command line, as Steam gave it.
    pub cmd: Vec<String>,
    /// The Warpzone game for it, once the catalog said.
    pub game: Option<String>,
    pub started: bool,
    /// When Steam started it: the hidden window comes up if nothing runs after a while.
    pub since: Instant,
}

pub struct ShotPlan {
    pub dir: PathBuf,
    pub steps: Vec<(String, Tab, Option<String>, bool)>,
    pub idx: usize,
    pub at: Instant,
    pub waiting: bool,
    /// The step whose controller script was started.
    pub scripted: Option<usize>,
    /// Keyboard and mouse only: no controller steps or scripts.
    pub mouse: bool,
}

pub struct App {
    pub jobs: Jobs,
    /// The zoom in effect at the last `apply_scale`: the one the next pass's
    /// viewport sizes are measured in.
    scale_input_zoom: Option<f32>,
    rx: Receiver<Apply>,
    pub api: Arc<Api>,
    pub settings: Settings,
    pub games: Vec<GameState>,
    pub tab: Tab,
    pub page: Option<String>,
    pub account: Option<Account>,
    pub roles: Vec<String>,
    pub online: Option<bool>,
    pub toasts: Vec<(String, Instant)>,
    pub rooms: Vec<RoomInfo>,
    /// The server's part of `rooms`; the rest are heard on the local network.
    pub server_rooms: Vec<RoomInfo>,
    /// Rooms hosted on the local network (no server needed).
    pub lan: warpzone_core::lan::Discovery,
    last_lan_merge: Instant,
    pub rooms_game: Option<String>,
    pub code_input: String,
    pub join_status: Option<String>,
    pub standings: Option<StandingsResponse>,
    pub ladder_pick: Option<(String, String)>,
    pub queue: Option<Queue>,
    pub mods_game: Option<String>,
    pub mods: Vec<ModSummary>,
    pub mods_query: String,
    pub mod_detail: Option<ModDetail>,
    pub moderation: Option<ModerationQueue>,
    pub reject_reason: String,
    pub show_hidden: bool,
    pub first_run: bool,
    pub lobby: Option<Lobby>,
    pub host_entry: Entry,
    pub host_visibility: Visibility,
    pub host_spectators: Spectators,
    pub data_folder_input: String,
    pub pad: crate::pad::Pad,
    pub shots: Option<ShotPlan>,
    pub args_rx: Option<Receiver<Vec<String>>>,
    /// Raised for every forwarded start handled: the listener answers the
    /// new start only then (`system::listen`).
    pub args_handled: Arc<std::sync::atomic::AtomicU64>,
    pub last_bg: Instant,
    pub hidden: bool,
    pub play_after: Option<String>,
    pub exit_after_launch: bool,
    /// Started by Steam through the compatibility tool (`--steam-compat`).
    pub steam_compat: Option<SteamCompat>,
    /// Frames since the start that re-hide a window meant to be hidden
    /// (eframe shows it after its first frame, whatever the builder said).
    pub hide_frames: u8,
    pub ctx: Option<egui::Context>,
    pub self_updated: Option<String>,
    /// The launcher's own file, as it was at start (an update replaces it).
    pub exe: Option<std::path::PathBuf>,
    /// "Delete account?" asked for this account (Players page).
    pub confirm_delete: Option<String>,
    /// Devices of the account in `confirm_delete` (0 = unknown).
    pub delete_devices: usize,
    /// Feedback box: text, picked game (`None`: the last one started) and
    /// whether it is an idea rather than a problem.
    pub feedback_text: String,
    pub feedback_game: Option<String>,
    pub feedback_idea: bool,
    /// The artwork picker, when open.
    pub picker: Option<Picker>,
    /// The beta key field in Settings (2026-12-21).
    pub beta_input: String,
    /// The widget focused in the last frame (to scroll a newly focused one into view).
    pub last_focus: Option<egui::Id>,
    /// The library tile to focus when coming back from a game page.
    pub focus_tile: Option<String>,
    /// RT on the controller: quit?
    pub confirm_quit: bool,
    /// An open controller-code entry (padcode.rs).
    pub pad_entry: Option<crate::padcode::Entry>,
    /// The local party: who plays with which controller (party.rs).
    pub party: crate::party::Party,
    /// Each account's button in the party picker.
    pub party_map: crate::party::ButtonMap,
    /// The party picker, when open.
    pub party_dialog: Option<crate::party::Dialog>,
    /// The controllers seen so far (`None` until the controller thread said):
    /// a new one is asked "Who plays?".
    pub seen_pads: Option<Vec<String>>,
    /// The online party (online.rs).
    pub oparty: crate::online::Online,
    /// The recent games of the current player set: (set key, games).
    pub recent_cache: Option<(String, Vec<String>)>,
    /// The library shows the games that do not fit the party.
    pub show_unfit: bool,
    /// Quitting for real (not hiding to the background).
    pub quit: bool,
    /// LT asked the page to load its data again (tabs that load by themselves).
    pub refresh: bool,
    /// Settings for all games (`<home>/settings.json`), and changed but not
    /// written yet (a volume slider is being dragged).
    pub common: CommonSettings,
    pub common_dirty: bool,
    /// Screenshots: scroll the game page to its feature list.
    pub shot_features: bool,
    /// The game page scrolls once to its hosting section (Rooms → Host a room).
    pub scroll_to_host: bool,
    /// Where the controller's hint bar was drawn (dialogs draw it again on top).
    pub hints_rect: Option<egui::Rect>,
    /// The library tile the controller's focus is on (for the hint bar's Y).
    pub focused_game: Option<String>,
    /// Arguments for the start that `play_after` waits for (warp mode).
    pub play_args: Vec<String>,
    /// A `--warp` request waiting for the catalog (and maybe an install),
    /// and since when.
    pub warp_after: Option<warp::Request>,
    pub warp_since: Option<Instant>,
    /// The catalog was fetched (or failed) at least once since the start.
    pub catalog_loaded: bool,
    /// The accounts on this computer and the Players page's state.
    pub accounts: Arc<dyn Accounts>,
    pub players: PlayersPage,
    /// Sends sync journals while the launcher runs, and when it did last.
    pub journals: Arc<dyn Journals>,
    pub last_flush: Option<Instant>,
    /// The local account the social pages show, and its friends.
    pub social: crate::social::Social,
    /// Achievements per account and game.
    pub trophies: crate::achievements::Trophies,
    /// The Replays page.
    pub replays: crate::replays::ReplaysPage,
    /// A build being fetched for a replay or for watching a room.
    pub fetching: Option<BuildFetch>,
    /// The game page whose rooms and achievements were asked for.
    pub page_loaded: Option<String>,
    /// When `<home>/settings.json` was last read, and the file's time then.
    pub common_seen: (Instant, Option<std::time::SystemTime>),
    /// Game files offered to and by the player's other devices.
    pub transfers: crate::transfers::Transfers,
}

/// An exact build on its way (Watch and Resume need the build a game was played with).
#[derive(Clone, Debug, PartialEq)]
pub struct BuildFetch {
    pub game: String,
    pub version: String,
    pub done: u64,
    pub total: u64,
}

/// The Players page: the accounts and what the player is doing with them.
#[derive(Default)]
pub struct PlayersPage {
    pub list: Vec<LocalAccount>,
    pub loaded: bool,
    pub new_name: String,
    pub link_input: String,
    /// A link code or recovery code shown for an account (id, code, recovery?).
    pub shown: Option<(String, String, bool)>,
    /// "Remove from this computer?" asked for this account, with what it would lose.
    pub confirm_remove: Option<(String, Option<String>)>,
    /// Another name being typed for an account (a taken or missing one).
    pub renaming: std::collections::HashMap<String, String>,
    pub busy: bool,
    /// The remove question just appeared: its button takes the focus.
    pub focus_confirm: bool,
    /// An account being deleted, left or removed (confirmed, the server not
    /// answered yet): its card is gone from the list already (2026-11-08).
    pub going: Option<String>,
    /// Counts the changes made here (delete, leave, remove): a load that
    /// started before one is stale when it ends and is dropped, so a removed
    /// account never comes back for a moment.
    pub generation: u64,
}

/// The fonts: Ubuntu Light for text and Russo One for titles, which both have
/// Latin and Cyrillic (a test here checks every catalog against them), then
/// Noto Sans SC for Chinese, also for Traditional text, in which case some
/// rarer characters may still be missing.
pub fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("display".into(), Arc::new(egui::FontData::from_static(art::DISPLAY_FONT)));
    fonts.font_data.insert("noto-sc".into(), Arc::new(egui::FontData::from_static(art::CJK_FONT)));
    fonts.families.insert(egui::FontFamily::Name("display".into()), vec!["display".into(), "Ubuntu-Light".into(), "noto-sc".into()]);
    for f in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(f).or_default().push("noto-sc".into());
    }
    fonts
}

fn style(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(18, 18, 31);
    v.faint_bg_color = Color32::from_rgb(20, 20, 34);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = Color32::from_rgb(30, 30, 52);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(30, 30, 52);
    v.widgets.hovered.bg_fill = Color32::from_rgb(45, 40, 90);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(45, 40, 90);
    // Plain text bright enough to read on the dark panels; muted text is MUTED.
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(214, 214, 230));
    // Check boxes and buttons keep a visible edge when unchecked / not hovered.
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(78, 78, 118));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(140, 120, 255));
    // A disabled button is plainly not one.
    v.disabled_alpha = 0.35;
    v.widgets.active.bg_fill = ACCENT;
    // Focused controls look active: the D-pad's focus must be plain to see.
    v.widgets.active.weak_bg_fill = ACCENT;
    // Whole pixels only: egui keeps a button's size when its stroke changes
    // by shrinking the padding, and padding is whole pixels — a 1.5 stroke
    // made a pressed tab 1 px narrower and the tabs after it jump.
    v.widgets.active.bg_stroke = Stroke::new(2.0, Color32::WHITE);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT2;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(8);
    }
    // The launcher is dark whatever the system says: set_visuals alone styles
    // only the theme active now, and a system in light mode switched to egui's
    // untouched light style on the first frame (black text on our dark panels).
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.item_spacing = Vec2::new(10.0, 8.0);
        // Dialogs (modals use the popup frame) get room around their content.
        s.spacing.menu_margin = Margin::same(16);
        // The D-pad's focus jumps the page at once: a glide behind it feels laggy.
        s.scroll_animation = egui::style::ScrollAnimation::none();
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(26.0, egui::FontFamily::Name("display".into())));
    });
}

/// Two texels, clear above and dark below: stretched with linear filtering
/// (uv 0.25..0.75, texel centre to centre) it is a vertical gradient.
fn shade_texture(ctx: &egui::Context) -> TextureHandle {
    let key = egui::Id::unique("tile-shade");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return t;
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([1, 2], &[0, 0, 0, 0, 0, 0, 0, 200]);
    let t = ctx.load_texture("tile-shade", img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, t.clone()));
    t
}

pub fn display(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("display".into()))
}

fn mb(b: u64) -> String {
    if b < 1_048_576 {
        return format!("{} KB", b.div_ceil(1024));
    }
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

impl App {
    pub fn new(cc: &eframe::CreationContext, args_rx: Option<Receiver<Vec<String>>>) -> App {
        style(&cc.egui_ctx);
        let settings = Settings::load();
        let settings_player = settings.player.clone();
        let identity = Arc::new(Identity::shared().unwrap_or_else(|_| Identity::generate()));
        // The beta key goes to the server this launcher is set to, too.
        warpzone_core::beta::allow_host(&settings.server());
        let api = Arc::new(Api::new(&settings.server(), identity));
        let server = settings.server();
        let (jobs, rx) = Jobs::new(cc.egui_ctx.clone());
        let first_run = settings.background.is_none();
        let mut app = App {
            jobs,
            scale_input_zoom: None,
            rx,
            api,
            settings,
            games: Vec::new(),
            tab: Tab::Library,
            page: None,
            account: None,
            roles: Vec::new(),
            online: None,
            toasts: Vec::new(),
            rooms: Vec::new(),
            server_rooms: Vec::new(),
            lan: warpzone_core::lan::Discovery::new(),
            last_lan_merge: Instant::now(),
            rooms_game: None,
            code_input: String::new(),
            join_status: None,
            standings: None,
            ladder_pick: None,
            queue: None,
            mods_game: None,
            mods: Vec::new(),
            mods_query: String::new(),
            mod_detail: None,
            moderation: None,
            reject_reason: REJECT_REASONS[0].to_string(),
            show_hidden: false,
            first_run,
            lobby: None,
            host_entry: Entry::Open,
            host_visibility: Visibility::Public,
            host_spectators: Spectators::Nobody,
            data_folder_input: String::new(),
            pad: crate::pad::Pad::start(cc.egui_ctx.clone()),
            shots: None,
            args_rx,
            args_handled: Default::default(),
            last_bg: Instant::now(),
            hidden: false,
            play_after: None,
            exit_after_launch: false,
            steam_compat: None,
            hide_frames: 0,
            ctx: Some(cc.egui_ctx.clone()),
            self_updated: None,
            confirm_delete: None,
            delete_devices: 0,
            feedback_text: String::new(),
            feedback_game: None,
            feedback_idea: false,
            picker: None,
            beta_input: String::new(),
            last_focus: None,
            focus_tile: None,
            confirm_quit: false,
            pad_entry: None,
            party: Default::default(),
            party_map: crate::party::ButtonMap::load(&crate::party::ButtonMap::path()),
            party_dialog: None,
            seen_pads: None,
            oparty: Default::default(),
            recent_cache: None,
            show_unfit: false,
            quit: false,
            refresh: false,
            exe: warpzone_core::install::launcher_path().ok(),
            common: CommonSettings::load_for(&settings_player),
            common_dirty: false,
            shot_features: false,
            scroll_to_host: false,
            hints_rect: None,
            focused_game: None,
            play_args: Vec::new(),
            warp_after: None,
            warp_since: None,
            catalog_loaded: false,
            accounts: Arc::new(players::Local { store: warpzone_core::accounts::Accounts::open(), server: server.clone() }),
            players: PlayersPage::default(),
            journals: Arc::new(journals::Local { accounts: warpzone_core::accounts::Accounts::open(), server }),
            last_flush: None,
            social: Default::default(),
            trophies: Default::default(),
            replays: Default::default(),
            fetching: None,
            page_loaded: None,
            common_seen: (Instant::now(), common_settings::modified()),
            transfers: Default::default(),
        };
        app.social.account = app.accounts.active();
        crate::tr::follow(&app.common.language);
        app.load_cached_catalog();
        app.login();
        app.refresh_catalog();
        app.check_self_update();
        app
    }

    /// Keep the launcher itself current (verified against GitHub, or a hosted
    /// release in a build with a server of its own): at start and every
    /// [`background_every`], whatever the games' auto-update setting says; only
    /// `WARPZONE_NO_SELF_UPDATE` turns it off.
    pub fn check_self_update(&mut self) {
        if self.self_updated.is_some() || std::env::var_os("WARPZONE_NO_SELF_UPDATE").is_some() {
            return;
        }
        let api = self.api.clone();
        self.jobs.run(move || {
            let current = env!("CARGO_PKG_VERSION");
            let r = api.updates("launcher", current).and_then(|u| match (u.update_available, u.latest) {
                (true, Some(rel)) => match install::running_appimage() {
                    // Running as an AppImage: replace the AppImage file itself.
                    Some(path) => install::self_update_appimage(&api, "warpzone-gg/warpzone", &rel, &path).map(Some),
                    None => {
                        let bin = if cfg!(windows) { "warpzone.exe" } else { "warpzone" };
                        install::self_update(&api, "warpzone-gg/warpzone", &rel, bin).map(Some)
                    }
                },
                _ => Ok(None),
            });
            Box::new(move |app: &mut App| match r {
                Ok(Some(v)) => {
                    app.self_updated = Some(v.clone());
                    app.toast(tr!("lc-self-updated", version = v));
                }
                Ok(None) => {}
                Err(e) => log::warn!("launcher self-update: {e}"),
            })
        });
    }

    pub fn toast(&mut self, m: impl Into<String>) {
        self.toasts.push((m.into(), Instant::now()));
    }

    pub fn game(&mut self, id: &str) -> Option<&mut GameState> {
        self.games.iter_mut().find(|g| g.desc.id == id)
    }

    pub(crate) fn login(&mut self) {
        let api = self.api.clone();
        self.jobs.run(move || {
            let r = api.login();
            // A newer signed known_servers.json (servers that moved), at most once a day.
            if let Err(e) = warpzone_core::federation::refresh_known_servers(&api) {
                log::debug!("known servers: {e}");
            }
            Box::new(move |app: &mut App| match r {
                Ok(l) => {
                    app.online = Some(true);
                    app.account = l.account;
                    app.roles = l.roles;
                    app.load_players(true);
                }
                Err(e) => {
                    app.online = Some(false);
                    app.load_players(false);
                    log::warn!("login: {e}");
                }
            })
        });
    }

    /// The accounts on this computer (`online`: ask the server too, which
    /// registers names chosen offline).
    pub fn load_players(&mut self, online: bool) {
        let accounts = self.accounts.clone();
        let generation = self.players.generation;
        self.jobs.run(move || {
            let r = if online { accounts.refresh().or_else(|_| accounts.list()) } else { accounts.list() };
            Box::new(move |app: &mut App| match r {
                // The list changed meanwhile (an account deleted): this one is old.
                Ok(_) if app.players.generation != generation => {}
                Ok(l) => app.set_players(l),
                Err(e) => log::warn!("accounts: {e}"),
            })
        });
    }

    /// The accounts on this computer are now `list`.
    pub(crate) fn set_players(&mut self, list: Vec<LocalAccount>) {
        self.players.list = list;
        self.players.loaded = true;
        self.sync_party_buttons();
        self.party_dialog_accounts();
        // The current player was removed (here or by a game).
        if !self.players.list.iter().any(|a| a.id == self.social.account) {
            let id = self.accounts.active();
            self.switch_player_settings(&self.accounts.save_id(&id));
            self.social.account = id;
        }
    }

    /// Send what games saved while offline (no daemon: only while the
    /// launcher runs, at start, every few minutes and when a game ends).
    pub fn flush_journals(&mut self) {
        if self.online != Some(true) {
            return;
        }
        self.last_flush = Some(Instant::now());
        if self.shots.is_some() {
            return;
        }
        let journals = self.journals.clone();
        self.jobs.run(move || {
            let r = journals.flush_all();
            Box::new(move |_app: &mut App| match r {
                Ok(f) if f.sent + f.conflicts > 0 => log::info!("sync: sent {}, {} waiting, {} conflicts", f.sent, f.waiting, f.conflicts),
                Ok(_) => {}
                Err(e) => log::warn!("sync: {e}"),
            })
        });
    }

    /// The catalog as fetched last time, so the library and `--warp` work
    /// before the server answers (and without it).
    fn load_cached_catalog(&mut self) {
        let Some(raw) = std::fs::read(catalog_cache()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return };
        self.games = parse_catalog(&raw).into_iter().map(GameState::new).collect();
        let ids: Vec<String> = self.games.iter().map(|g| g.desc.id.clone()).collect();
        for id in ids {
            self.load_portrait(&id, false);
            if self.games.iter().any(|g| g.desc.id == id && g.installed.is_some()) {
                self.scan_data(&id);
            }
        }
    }

    pub fn refresh_catalog(&mut self) {
        let api = self.api.clone();
        self.jobs.run(move || {
            let games = api.get_public::<serde_json::Value>("/games").map(|raw| {
                if let Err(e) = warpzone_kit::warp::catalog::store(&raw) {
                    log::warn!("catalog cache: {e}");
                }
                parse_catalog(&raw)
            });
            // Games with a new id (2026-12-21): their saves and replays move along.
            if games.is_ok()
                && let Ok(renames) = api.get_public::<std::collections::BTreeMap<String, String>>("/renames")
            {
                for (old, new) in renames {
                    move_renamed(&warpzone_core::paths::home(), &old, &new);
                }
            }
            let mut extra = Vec::new();
            if let Ok(g) = &games {
                for d in g {
                    extra.push((d.id.clone(), api.release(&d.id).ok(), api.changelog(&d.id).unwrap_or_default()));
                }
            }
            Box::new(move |app: &mut App| match games {
                Ok(list) => {
                    app.catalog_loaded = true;
                    let mut next = Vec::new();
                    let mut reload = Vec::new();
                    for d in list {
                        let mut g = app.games.iter().position(|x| x.desc.id == d.id).map(|i| app.games.remove(i)).unwrap_or_else(|| GameState::new(d.clone()));
                        if (&g.desc.tile, g.desc.steamgriddb) != (&d.tile, d.steamgriddb) {
                            reload.push(d.id.clone());
                        }
                        g.desc = tidy_name(d);
                        if let Some((_, r, c)) = extra.iter().find(|(id, _, _)| *id == g.desc.id) {
                            g.release = r.clone();
                            g.changelog = c.clone();
                        }
                        next.push(g);
                    }
                    app.games = next;
                    app.online = Some(true);
                    let ids: Vec<String> = app.games.iter().map(|g| g.desc.id.clone()).collect();
                    for id in ids {
                        // New tile or SteamGridDB id on the server: show it now.
                        app.load_portrait(&id, reload.contains(&id));
                        app.scan_data(&id);
                    }
                    app.background_updates();
                }
                Err(e) => {
                    app.catalog_loaded = true;
                    app.online = Some(false);
                    app.toast(tr!("lc-offline-because", error = e.to_string()));
                }
            })
        });
    }

    /// Load a game's library tile: the player's choice, else SteamGridDB's
    /// best portrait grid, else the generated art. `force`: reload after the
    /// player changed it.
    pub fn load_portrait(&mut self, id: &str, force: bool) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        if g.portrait.is_some() && !force {
            return;
        }
        let desc = g.desc.clone();
        let choice = self.settings.art.get(id).cloned();
        let key = self.settings.griddb_key.clone();
        let api = self.api.clone();
        self.jobs.run(move || {
            let (img, src) = tileart::resolve(&desc, choice.as_ref(), &key, Some(&api));
            let sgdb_name = tileart::griddb_name(&desc, &key);
            Box::new(move |app: &mut App| {
                let tex = app.jobs_ctx().load_texture(format!("portrait-{}", desc.id), img, TextureOptions::LINEAR);
                if let Some(g) = app.game(&desc.id) {
                    g.portrait = Some(tex);
                    g.art_source = Some(src);
                    g.sgdb_name = sgdb_name;
                }
            })
        });
    }

    /// The player picked new art for a game (`None`: back to the default).
    pub fn set_art(&mut self, id: &str, choice: Option<ArtChoice>) {
        match choice {
            Some(c) => self.settings.art.insert(id.to_string(), c),
            None => self.settings.art.remove(id),
        };
        self.settings.save();
        self.load_portrait(id, true);
    }

    /// Open "Change artwork" for a game: its SteamGridDB grids, if it has an id.
    pub fn open_picker(&mut self, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        let sgdb = match self.settings.art.get(id) {
            Some(ArtChoice::Griddb { game, .. }) => Some(*game),
            _ => g.desc.steamgriddb,
        };
        let name = g.desc.name.clone();
        let query = g.desc.steam.as_ref().and_then(|s| s.name.clone()).unwrap_or(name.clone());
        self.picker = Some(Picker {
            game: id.to_string(),
            sgdb: None,
            query,
            hits: Vec::new(),
            grids: Vec::new(),
            page: 0,
            more: false,
            thumbs: Default::default(),
            loading: false,
            error: None,
            focused: false,
        });
        match sgdb {
            Some(s) => self.picker_grids(s, name, 0),
            None => self.picker_search(),
        }
    }

    /// Search SteamGridDB for the picker's query.
    pub fn picker_search(&mut self) {
        let Some(p) = self.picker.as_mut() else { return };
        p.loading = true;
        p.error = None;
        let (q, key) = (p.query.clone(), self.settings.griddb_key.clone());
        self.jobs.run(move || {
            let r = warpzone_core::griddb::GridDb::new(Some(&key)).search(&q);
            Box::new(move |app: &mut App| {
                let Some(p) = app.picker.as_mut() else { return };
                p.loading = false;
                match r {
                    Ok(h) => {
                        if h.is_empty() {
                            p.error = Some(tr!("lc-art-nothing-found", query = q));
                        }
                        p.hits = h;
                    }
                    Err(e) => p.error = Some(e.to_string()),
                }
            })
        });
    }

    /// Show the grids of SteamGridDB game `sgdb` (`page` 0 replaces, later pages add).
    pub fn picker_grids(&mut self, sgdb: u64, name: String, page: u32) {
        let Some(p) = self.picker.as_mut() else { return };
        p.loading = true;
        p.error = None;
        p.hits.clear();
        p.sgdb = Some((sgdb, name));
        if page == 0 {
            p.grids.clear();
            p.thumbs.clear();
        }
        let key = self.settings.griddb_key.clone();
        let jobs = self.jobs.clone();
        self.jobs.run(move || {
            let db = warpzone_core::griddb::GridDb::new(Some(&key));
            let r = db.grids(sgdb, page);
            if let Ok(pg) = &r {
                // Thumbnails one after another, each shown as it arrives.
                let thumbs: Vec<(u64, String)> = pg.grids.iter().map(|g| (g.id, g.thumb.clone())).collect();
                let jobs2 = jobs.clone();
                std::thread::spawn(move || {
                    let cache = warpzone_core::griddb::Cache::default();
                    for (gid, url) in thumbs {
                        let Some(img) = cache.image(&db, &url).ok().and_then(|b| image::load_from_memory(&b).ok()) else { continue };
                        let img = img.thumbnail(240, 360).to_rgba8();
                        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                        jobs2.send(Box::new(move |app: &mut App| {
                            let ctx = app.jobs_ctx();
                            if let Some(p) = app.picker.as_mut().filter(|p| p.sgdb.as_ref().map(|s| s.0) == Some(sgdb)) {
                                p.thumbs.insert(gid, ctx.load_texture(format!("thumb-{gid}"), ci, TextureOptions::LINEAR));
                            }
                        }));
                    }
                });
            }
            Box::new(move |app: &mut App| {
                let Some(p) = app.picker.as_mut() else { return };
                p.loading = false;
                match r {
                    Ok(pg) => {
                        p.page = pg.page;
                        p.more = pg.more();
                        if pg.grids.is_empty() && page == 0 {
                            p.error = Some(t("lc-art-no-portrait"));
                        }
                        p.grids.extend(pg.grids);
                    }
                    Err(e) => p.error = Some(e.to_string()),
                }
            })
        });
    }

    /// "Choose a file…" in the picker.
    pub fn picker_file(&mut self) {
        let Some(p) = &self.picker else { return };
        let gid = p.game.clone();
        self.jobs.run(move || {
            let r = system::pick_file(&t("lc-art-file-title"), &["png", "jpg", "jpeg", "webp"]);
            Box::new(move |app: &mut App| match r {
                Ok(Some(f)) => {
                    let ok = std::fs::read(&f).ok().is_some_and(|b| tileart::decode(&b).is_some());
                    if ok {
                        app.picker = None;
                        app.set_art(&gid, Some(ArtChoice::File { path: f.display().to_string() }));
                    } else if let Some(p) = app.picker.as_mut() {
                        p.error = Some(tr!("lc-art-bad-file", file = f.display().to_string()));
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    log::warn!("file dialog: {e}");
                    app.toast(t("lc-no-file-dialog"));
                }
            })
        });
    }

    pub(crate) fn jobs_ctx(&self) -> egui::Context {
        self.ctx.clone().unwrap()
    }

    pub fn scan_data(&mut self, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        if g.desc.data.is_empty() {
            return;
        }
        let reqs = g.desc.data.clone();
        let inst_dir = g.installed.as_ref().map(|i| i.dir.clone());
        let extra: Vec<PathBuf> = self.settings.data_folders.iter().map(PathBuf::from).collect();
        let gid = id.to_string();
        self.jobs.run(move || {
            let scans = scan_reqs(reqs, inst_dir.as_deref(), &extra);
            Box::new(move |app: &mut App| {
                if let Some(g) = app.game(&gid) {
                    g.data = Some(scans);
                }
            })
        });
    }

    /// Download the freeware data the launcher can fetch itself, then search
    /// again (and start the game when `play` is set).
    pub fn fetch_data(&mut self, id: &str, play: bool) {
        let Some(g) = self.games.iter_mut().find(|g| g.desc.id == id) else { return };
        let Some(reqs) = g.data.as_ref().map(|d| d.iter().map(|s| s.req.clone()).collect::<Vec<_>>()) else { return };
        g.busy = Some(t("lc-downloading-files"));
        g.error = None;
        let inst_dir = g.installed.as_ref().map(|i| i.dir.clone());
        let extra: Vec<PathBuf> = self.settings.data_folders.iter().map(PathBuf::from).collect();
        let api = self.api.clone();
        let jobs = self.jobs.clone();
        let gid = id.to_string();
        self.jobs.run(move || {
            let before = scan_reqs(reqs.clone(), inst_dir.as_deref(), &extra);
            let errors = fetch_missing(&api, &before, &mut progress_sender(&jobs, &gid));
            let scans = scan_reqs(reqs, inst_dir.as_deref(), &extra);
            Box::new(move |app: &mut App| {
                let ready = scans.iter().all(|s| s.present || s.chosen.is_some() || s.req.optional);
                if let Some(g) = app.game(&gid) {
                    g.busy = None;
                    g.progress = None;
                    g.data = Some(scans);
                    if !errors.is_empty() {
                        g.error = Some(errors.join("\n"));
                    }
                }
                if play && ready {
                    let args = std::mem::take(&mut app.play_args);
                    app.play_with(&gid, args);
                }
            })
        });
    }

    /// Check installed games for updates and install them quietly, in the
    /// order the library shows them (2026-11-29): the games played last
    /// first, as the download queue takes them in the order asked.
    pub fn background_updates(&mut self) {
        if !self.settings.auto_update {
            return;
        }
        let ids: Vec<String> = self
            .library_order()
            .into_iter()
            .filter(|id| self.games.iter().any(|g| g.desc.id == *id && g.update_available() && g.busy.is_none() && !g.running))
            .collect();
        for id in ids {
            self.install(&id, true);
        }
    }

    pub fn primary(&self, g: &GameState) -> Primary {
        if let Some(b) = &g.busy {
            return Primary::Busy(b.clone());
        }
        if g.running {
            return Primary::Running;
        }
        if g.installed.is_some() {
            return if g.update_available() { Primary::Update } else { Primary::Play };
        }
        if g.desc.install.is_none() {
            return Primary::Unavailable(t("lc-no-downloads"));
        }
        if g.release.is_none() {
            return Primary::Unavailable(t("lc-no-release"));
        }
        if !g.platform_asset() {
            return Primary::Unavailable(tr!("lc-not-for-platform", platform = install::platform()));
        }
        if !g.data_ready() {
            return Primary::FindData;
        }
        Primary::Install
    }

    /// One click: download, verify, unpack, hand the game data over.
    pub fn install(&mut self, id: &str, quiet: bool) {
        let Some(g) = self.games.iter_mut().find(|g| g.desc.id == id) else { return };
        let Some(release) = g.release.clone() else { return };
        g.busy = Some(if g.installed.is_some() { t("lc-updating") } else { t("lc-installing") });
        g.progress = Some((0, install::asset_for(&release, install::platform()).map(|a| a.1.size).unwrap_or(0)));
        g.error = None;
        let desc = g.desc.clone();
        let mut choices: Vec<(DataRequirement, Option<PathBuf>, bool)> =
            g.data.as_ref().map(|d| d.iter().map(|s| (s.req.clone(), s.chosen.clone(), s.present)).collect()).unwrap_or_default();
        let needs_fetch = g.data.as_ref().is_some_and(|d| d.iter().any(DataScan::needs_fetch));
        let busy = g.busy.clone();
        let inst_dir = g.installed.as_ref().map(|i| i.dir.clone());
        let extra: Vec<PathBuf> = self.settings.data_folders.iter().map(PathBuf::from).collect();
        let api = self.api.clone();
        let jobs = self.jobs.clone();
        let gid = id.to_string();
        let turn = crate::jobs::Turn::next(quiet);
        self.jobs.run(move || {
            // Freeware data the launcher downloads itself comes first: it is small,
            // and the game is of no use without it.
            let mut fetch_errors = Vec::new();
            let mut rescanned = None;
            if needs_fetch {
                let reqs: Vec<DataRequirement> = choices.iter().map(|c| c.0.clone()).collect();
                let before = scan_reqs(reqs.clone(), inst_dir.as_deref(), &extra);
                fetch_errors = fetch_missing(&api, &before, &mut progress_sender(&jobs, &gid));
                let scans = scan_reqs(reqs, inst_dir.as_deref(), &extra);
                for (c, s) in choices.iter_mut().zip(&scans) {
                    if c.1.is_none() {
                        c.1 = s.chosen.clone();
                    }
                }
                rescanned = Some(scans);
                let (gid, busy) = (gid.clone(), busy.clone());
                jobs.send(Box::new(move |app: &mut App| {
                    if let Some(g) = app.game(&gid) {
                        g.busy = busy;
                        g.progress = None;
                    }
                }));
            }
            let total = install::asset_for(&release, install::platform()).map(|a| a.1.size).unwrap_or(0);
            // At most three game downloads at once (2026-11-19); the rest wait.
            let _slot = crate::jobs::download_slot(turn, || {
                let gid = gid.clone();
                jobs.send(Box::new(move |app: &mut App| {
                    if let Some(g) = app.game(&gid) {
                        g.busy = Some(t("lc-download-queued"));
                    }
                }));
            });
            {
                let (gid, busy) = (gid.clone(), busy.clone());
                jobs.send(Box::new(move |app: &mut App| {
                    if let Some(g) = app.game(&gid) {
                        g.busy = busy;
                    }
                }));
            }
            let mut last = Instant::now();
            let gid2 = gid.clone();
            let r = install::install(&api, &desc, &release, &mut |done| {
                if last.elapsed() > Duration::from_millis(100) {
                    last = Instant::now();
                    let gid3 = gid2.clone();
                    jobs.send(Box::new(move |app: &mut App| {
                        if let Some(g) = app.game(&gid3) {
                            g.progress = Some((done, total));
                        }
                    }));
                }
            });
            // Hand over found data (copy_to) right after installing.
            let mut handed = Vec::new();
            if let Ok(inst) = &r {
                for (req, chosen, present) in &choices {
                    if *present || req.copy_to.is_none() {
                        continue;
                    }
                    if let Some(p) = chosen {
                        handed.push((
                            crate::tr::text(&req.label).to_string(),
                            gamedata::hand_over(req, p, Some(&inst.dir)).map(|_| ()).map_err(|e| e.to_string()),
                        ));
                    }
                }
            }
            Box::new(move |app: &mut App| {
                let play_after = app.play_after.as_deref() == Some(gid.as_str());
                let mut toast = None;
                if let Some(g) = app.game(&gid) {
                    g.busy = None;
                    g.progress = None;
                    match r {
                        Ok(i) => {
                            toast = Some(tr!("lc-game-ready", game = g.desc.name, version = i.version));
                            g.installed = Some(i);
                        }
                        Err(e) => g.error = Some(e.to_string()),
                    }
                    if !fetch_errors.is_empty() {
                        let e = fetch_errors.join("\n");
                        g.error = Some(g.error.take().map(|x| format!("{x}\n{e}")).unwrap_or(e));
                    }
                    if rescanned.is_some() {
                        g.data = rescanned;
                    }
                }
                for (label, res) in handed {
                    if let Err(e) = res {
                        app.toast(tr!("lc-copy-failed", what = label, error = e));
                    }
                }
                if let Some(t) = toast {
                    if !quiet {
                        app.toast(t);
                    } else if app.hidden {
                        system::notify(&crate::tr::t("lc-game-updated"), &t);
                    }
                }
                app.scan_data(&gid);
                if play_after {
                    app.play_after = None;
                    let args = std::mem::take(&mut app.play_args);
                    app.play_with(&gid, args);
                }
            })
        });
    }

    /// Start a game (updating it first when an update is waiting).
    pub fn play(&mut self, id: &str) {
        self.play_with(id, Vec::new());
    }

    /// Start a game with its menus even when the player starts games in
    /// warp mode ("Start with menus").
    pub fn play_menus(&mut self, id: &str) {
        self.play_with(id, vec![MENU_START.to_string()]);
    }

    /// Start a game in vanilla mode (2026-11-19): the original's look, no
    /// warp, no Warpzone integration or other enhancements.
    pub fn play_vanilla(&mut self, id: &str) {
        self.play_with(id, vec![crate::compat::VANILLA_ARG.to_string()]);
    }

    /// Does the Play of this game warp ("Start games in warp mode" and the
    /// game has warp mode)?
    pub fn warps_by_default(&self, desc: &GameDescriptor) -> bool {
        self.common.warp_by_default && warps(desc)
    }

    /// ⚡ Warp: start the game straight into play (design §4) — the game
    /// resumes its players' last game or starts one with their last settings.
    pub fn warp(&mut self, id: &str) {
        let req = self.warp_request(id);
        self.play_with(id, req.game_args());
    }

    /// A warp start: with a party, straight into a game with exactly those
    /// players, each on their controller, and the inputs that answered (a
    /// hand-off, as from another game); leading an online party, the game
    /// hosts and the others follow.
    fn warp_request(&mut self, id: &str) -> warp::Request {
        let online = self.leads_online() && self.games.iter().any(|g| g.desc.id == id && g.desc.capabilities().online_now);
        let room = online.then(|| warpzone_kit::warp::HandoffRoom { id: String::new(), host: true, ..Default::default() });
        warp::Request { game: id.to_string(), handoff: self.party_handoff(id, room), players: None }
    }

    /// `warpzone --warp <game>`: another game hands its players over to
    /// this one. Install it if needed, start it in warp mode, then go
    /// (or stay in the background, when that is where the launcher lives).
    /// Steam started a game with the compatibility tool: `cmd` is the
    /// original's command line. The game is found once the catalog is here.
    pub fn start_steam_compat(&mut self, cmd: Vec<String>) {
        let cwd = std::env::current_dir().unwrap_or_default();
        let dir = crate::compat::install_dir(std::env::var("STEAM_COMPAT_INSTALL_PATH").ok().as_deref(), &cmd, &cwd);
        log::info!("Steam start in {} ({:?})", dir.display(), cmd);
        self.steam_compat = Some(SteamCompat { dir, cmd, game: None, started: false, since: Instant::now() });
    }

    fn continue_steam_compat(&mut self) {
        let Some(c) = &self.steam_compat else { return };
        // The window stays hidden: Steam shows the game, not the launcher
        // (2026-11-20). It comes up only when the player is needed: a
        // download (install or update) to wait for, a game that failed, or
        // nothing running after a while (game files missing, offline and
        // not installed, a slow catalog).
        if self.hidden && self.shots.is_none() {
            let game = c.game.as_ref().and_then(|id| self.games.iter().find(|g| &g.desc.id == id));
            let needed = game.is_some_and(|g| g.busy.is_some() || g.error.is_some())
                || (!self.games.iter().any(|g| g.running) && c.since.elapsed() > STEAM_COMPAT_PATIENCE);
            if needed {
                self.show_window();
            }
        }
        let Some(c) = &self.steam_compat else { return };
        if c.started {
            return;
        }
        match c.game.clone() {
            None if self.catalog_loaded => {
                let env_game = std::env::var("WARPZONE_GAME").ok();
                let id = crate::compat::resolve(self.games.iter().map(|g| &g.desc), &c.dir, &c.cmd, env_game.as_deref());
                let folder = c.dir.display().to_string();
                let Some(id) = id else {
                    // Not a game from a Steam library and nothing Warpzone
                    // knows: Steam's own business, not worth a window.
                    if !crate::compat::starts_a_library_game(&c.cmd) && std::env::var("STEAM_COMPAT_INSTALL_PATH").map_or(true, |p| p.is_empty()) {
                        log::info!("Steam start without a game ({:?}), exiting", c.cmd);
                        std::process::exit(0);
                    }
                    self.steam_compat = None;
                    self.show_window();
                    self.toast(tr!("lc-compat-no-game", folder = folder));
                    return;
                };
                // The Steam folder is where its game files are (for this run).
                if !self.settings.data_folders.contains(&folder) {
                    self.settings.data_folders.push(folder);
                }
                if let Some(g) = self.game(&id) {
                    g.data = None;
                }
                self.scan_data(&id);
                self.page = Some(id.clone());
                if let Some(c) = self.steam_compat.as_mut() {
                    c.game = Some(id);
                }
            }
            Some(id) => {
                let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
                if g.data.is_some() || g.desc.data.is_empty() {
                    self.play_after = Some(id);
                    self.play_args = crate::compat::passed_on(&c.cmd);
                    if let Some(c) = self.steam_compat.as_mut() {
                        c.started = true;
                    }
                }
            }
            None => {}
        }
    }

    pub fn start_warp(&mut self, w: warp::Request) {
        self.tab = Tab::Library;
        self.page = Some(w.game.clone());
        self.hidden = true;
        self.exit_after_launch = self.settings.background != Some(true);
        self.warp_after = Some(w);
    }

    /// Every setting is the player's (2026-11-07): the launcher's and those
    /// for all games follow a player switch.
    pub(crate) fn switch_player_settings(&mut self, player: &str) {
        if self.common_dirty {
            self.common_dirty = false;
            let _ = self.common.save_for(&self.settings.player);
        }
        self.settings.switch_player(player);
        let before = self.common.language.clone();
        self.common = CommonSettings::load_for(&self.settings.player);
        self.common_seen.1 = common_settings::modified();
        if self.common.language != before {
            crate::tr::follow(&self.common.language);
        }
    }

    /// Another program (`wz`, a game) changed the settings for all games: the
    /// language follows it here too, within a few seconds.
    fn follow_common_file(&mut self) {
        if self.common_seen.0.elapsed() < Duration::from_secs(3) || self.common_dirty {
            return;
        }
        self.common_seen.0 = Instant::now();
        let now = common_settings::modified();
        if now != self.common_seen.1 {
            self.common_seen.1 = now;
            let before = self.common.language.clone();
            self.common = CommonSettings::load();
            // The current player's own copy follows.
            if !self.settings.player.is_empty() {
                let _ = self.common.save_to(&common_settings::player_path(&self.settings.player));
            }
            if self.common.language != before {
                crate::tr::follow(&self.common.language);
                self.jobs_ctx().request_repaint();
            }
        }
    }

    /// Bring the hidden window up: a `--warp` needs the player after all.
    fn show_window(&mut self) {
        if self.shots.is_some() {
            return;
        }
        self.hidden = false;
        let ctx = self.jobs_ctx();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// A waiting `--warp`, once the catalog knows the game. Never waits
    /// for ever without a window: whatever stops the warp shows the
    /// launcher with the reason, and a catalog that takes long shows it too.
    fn continue_warp(&mut self) {
        let Some(w) = self.warp_after.clone() else {
            self.warp_since = None;
            return;
        };
        let since = *self.warp_since.get_or_insert_with(Instant::now);
        let Some(g) = self.games.iter().find(|g| g.desc.id == w.game) else {
            if self.catalog_loaded {
                self.end_warp(match self.online {
                    Some(false) => tr!("lc-warp-unreachable", game = w.game),
                    _ => tr!("lc-warp-unknown-game", game = w.game),
                });
            } else if self.hidden && since.elapsed() > Duration::from_secs(20) {
                self.show_window();
            }
            return;
        };
        if g.busy.is_some() {
            return;
        }
        // Only a game that says it has warp mode gets the arguments; others just start.
        let args = if warps(&g.desc) { w.game_args() } else { Vec::new() };
        let name = g.desc.name.clone();
        let installed = g.installed.is_some();
        let updating = g.update_available() && self.settings.auto_update;
        let scanned = g.desc.data.is_empty() || g.data.is_some();
        let released = g.release.is_some();
        let ready = g.data_ready() && g.platform_asset();
        if installed && !scanned && since.elapsed() < Duration::from_secs(15) {
            // The search for its game files is still running: a warp (a game
            // switch) that started it now would hand over no files
            // (`WARPZONE_DATA_*`, the import arguments), and the game would
            // ask for its original copy again (2026-11-07).
            return;
        }
        if installed {
            if updating {
                self.show_window();
            }
            self.warp_after = None;
            self.play_with(&w.game, args);
        } else if self.catalog_loaded && scanned {
            if !released {
                self.end_warp(match self.online {
                    Some(false) => tr!("lc-warp-unreachable", game = name),
                    _ => tr!("lc-warp-no-release", game = name),
                });
            } else if !ready {
                self.end_warp(tr!("lc-warp-needs-files", game = name));
            } else {
                self.warp_after = None;
                self.show_window();
                self.play_after = Some(w.game.clone());
                self.play_args = args;
                self.install(&w.game, false);
            }
        } else if self.hidden && since.elapsed() > Duration::from_secs(20) {
            self.show_window();
        }
    }

    /// The warp cannot go on: say why, with the window up.
    fn end_warp(&mut self, why: String) {
        self.warp_after = None;
        self.show_window();
        self.toast(why);
    }

    /// Start a game with `extra` arguments (updating it, or downloading its
    /// free game files, first).
    pub fn play_with(&mut self, id: &str, extra: Vec<String>) {
        self.start(id, extra, true);
    }

    /// "Play now" (2026-11-29: the request: "eine Möglichkeit …, ein Spiel
    /// sofort zu starten, egal ob es updated oder nicht"): the installed
    /// version starts at once, while its update waits, is queued or is
    /// downloading. The update goes on beside it (a version is its own
    /// directory, so the running one is not touched) and is there next time.
    pub fn play_now(&mut self, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        if g.installed.is_none() || g.running {
            return;
        }
        // A Play that waits for this update (warp mode, say) starts now, with its arguments.
        let args = if self.play_after.as_deref() == Some(id) {
            self.play_after = None;
            std::mem::take(&mut self.play_args)
        } else {
            Vec::new()
        };
        self.start(id, args, false);
    }

    /// Whether "Play now" is offered: installed, not running, and an update
    /// on its way or waiting (otherwise Play is the same).
    pub fn offers_play_now(&self, g: &GameState) -> bool {
        g.installed.is_some() && !g.running && (g.busy.is_some() || g.update_available())
    }

    fn start(&mut self, id: &str, extra: Vec<String>, update_first: bool) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        if update_first && g.update_available() && self.settings.auto_update && g.busy.is_none() {
            self.play_after = Some(id.to_string());
            self.play_args = extra;
            self.install(id, false);
            return;
        }
        if g.busy.is_none() && g.data.as_ref().is_some_and(|d| d.iter().any(|s| s.needs_fetch() && !s.req.optional)) {
            self.play_args = extra;
            self.fetch_data(id, true);
            return;
        }
        let mut args = Vec::new();
        if let Some(d) = &g.data {
            for s in d {
                if !s.present
                    && !s.req.import_args.is_empty()
                    && let Some(p) = &s.chosen
                    && let Ok(Some(a)) = gamedata::hand_over(&s.req, p, g.installed.as_ref().map(|i| i.dir.as_path()))
                {
                    args.extend(a);
                }
            }
        }
        args.extend(extra);
        self.launch_with(id, args);
    }

    pub fn launch_with(&mut self, id: &str, mut args: Vec<String>) {
        let mut env = self.game_env(id);
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        let Some(inst) = g.installed.clone() else { return };
        let menus = args.iter().any(|a| a == MENU_START);
        args.retain(|a| a != MENU_START);
        // A plain start (Play, a Steam shortcut's --play) warps when the player
        // starts games in warp mode; anything that says what to do does not.
        let told = args.iter().any(|a| a.starts_with("--warpzone-") || a.starts_with("warpzone://"));
        if !menus && !told && self.warps_by_default(&g.desc) {
            let req = self.warp_request(id);
            args.extend(req.game_args());
        }
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else { return };
        // Leading an online party (2026-11-17): the game hosts, and the room
        // it hosts reaches the others, who join with their own players.
        let joins = args.iter().any(|a| a.starts_with("--warpzone-join") || a.starts_with("warpzone://") || a.starts_with("--warpzone-host"));
        // Vanilla mode (the button, the Steam tool "Warpzone (vanilla)"): the
        // game is the original, so no party hosting and no warp.
        let vanilla = args.iter().any(|a| a == crate::compat::VANILLA_ARG);
        if vanilla {
            env.push((warpzone_kit::vanilla::ENV.to_string(), "1".to_string()));
        }
        if self.leads_online() && !joins && !vanilla && g.desc.capabilities().online_now {
            let warp = args.iter().any(|a| a == "--warpzone-warp");
            self.party_start(id, warp);
            if !warp {
                self.note_played(id);
                self.host(id);
                return;
            }
        }
        // The game reads the same setting when it starts on its own: tell it
        // this start was chosen as it is.
        if !args.iter().any(|a| a == "--warpzone-warp") {
            env.push((warpzone_kit::warp::WARP_ENV.to_string(), "0".to_string()));
        }
        // The local party (2026-11-12): its accounts, and every seat with its
        // controller for the games that hand them out.
        // A hand-off names the players itself (guests too): nothing over it.
        let handoff = args.iter().any(|a| a.starts_with("--warpzone-handoff"));
        let ids: Vec<String> = self.players.list.iter().map(|a| a.id.clone()).collect();
        self.party.retain_accounts(&ids);
        // The main player first, the others by name (2026-11-22): the game
        // loads and saves as the first.
        if !self.party.is_empty() {
            let party = self.party_for_games();
            let players = party.players_arg();
            if !handoff && !players.is_empty() && !args.iter().any(|a| a.starts_with("--warpzone-players")) {
                args.extend(["--warpzone-players".to_string(), players]);
            }
            env.push((crate::party::ENV.to_string(), party.env_json()));
        }
        // Every input that answered "Who plays?": the game asks only new ones.
        let inputs = self.party.inputs();
        if !inputs.is_empty() {
            env.push((warpzone_kit::warp::INPUTS_ENV.to_string(), serde_json::to_string(&inputs).unwrap_or_default()));
        }
        self.note_played(id);
        // The game plays and saves as the launcher's player — also when that is
        // the primary account, or a game that remembered another seat 1 would
        // show someone else than the launcher (2026-11-07).
        if !handoff && !self.social.account.is_empty() && !args.iter().any(|a| a.starts_with("--warpzone-players")) {
            args.extend(["--warpzone-players".to_string(), self.social.account.clone()]);
        }
        self.launch_game(id, &inst, args, env);
    }

    /// What every game gets from the launcher: where its files are, where the
    /// settings for all games are, and how to reach the launcher to switch games.
    fn game_env(&self, id: &str) -> Vec<(String, String)> {
        let mut env: Vec<(String, String)> = self
            .games
            .iter()
            .find(|g| g.desc.id == id)
            .and_then(|g| g.data.as_ref())
            .map(|d| d.iter().filter_map(|s| s.chosen.as_ref().map(|p| (install::data_env_name(&s.req.id), p.display().to_string()))).collect())
            .unwrap_or_default();
        env.push((common_settings::ENV.to_string(), CommonSettings::ensure_file().display().to_string()));
        if let Some(exe) = &self.exe {
            env.push(("WARPZONE_LAUNCHER".to_string(), exe.display().to_string()));
        }
        // The player's crash-report choice, for a game that follows it (2026-12-27).
        env.push(("WARPZONE_CRASH_REPORTS".to_string(), if self.settings.crash_reports { "1" } else { "0" }.to_string()));
        env
    }

    /// Start `version` of a game, fetching that build first if it is not here: a
    /// replay or a live game can only be followed with the build that made it.
    /// With `lockfile`, the mods it ran with go active first, as for a modded room.
    pub fn launch_build(&mut self, id: &str, version: &str, args: Vec<String>, extra_env: Vec<(String, String)>, lockfile: Option<String>) {
        if self.fetching.is_some() {
            self.toast(t("lc-build-busy"));
            return;
        }
        self.replays.problem = None;
        let Some(g) = self.games.iter().find(|g| g.desc.id == id) else {
            self.build_failed(tr!("lc-build-no-game", game = id));
            return;
        };
        if !g.data_ready() {
            self.build_failed(tr!("lc-warp-needs-files", game = g.desc.name));
            return;
        }
        let desc = g.desc.clone();
        let choices: Vec<(DataRequirement, PathBuf)> =
            g.data.iter().flatten().filter(|s| s.req.copy_to.is_some()).filter_map(|s| s.chosen.clone().map(|p| (s.req.clone(), p))).collect();
        let mut env = self.game_env(id);
        env.extend(extra_env);
        let (api, jobs) = (self.api.clone(), self.jobs.clone());
        let (gid, ver) = (id.to_string(), version.to_string());
        let here = install::installed_version(id, version).is_some();
        self.fetching = Some(BuildFetch { game: desc.name.clone(), version: ver.clone(), done: 0, total: 0 });
        let turn = crate::jobs::Turn::next(false);
        self.jobs.run(move || {
            // A download shows how far it is: the size comes with the release.
            let total = if here {
                0
            } else {
                install::release_of(&api, &desc, &ver).ok().and_then(|r| install::asset_for(&r, install::platform()).map(|a| a.1.size)).unwrap_or(0)
            };
            let _slot = crate::jobs::download_slot(turn, || {});
            let mut last = Instant::now();
            let r = install::install_build(&api, &desc, &ver, &mut |done| {
                if last.elapsed() > Duration::from_millis(100) {
                    last = Instant::now();
                    jobs.send(Box::new(move |app: &mut App| {
                        if let Some(f) = app.fetching.as_mut() {
                            f.done = done;
                            f.total = total;
                        }
                    }));
                }
            });
            // A build of its own has none of the data another build was given.
            if let Ok(inst) = &r {
                for (req, found) in &choices {
                    if !gamedata::present(req, Some(&inst.dir))
                        && let Err(e) = gamedata::hand_over(req, found, Some(&inst.dir))
                    {
                        log::warn!("{}: {e}", req.label.en());
                    }
                }
            }
            let mods = match (&r, lockfile) {
                (Ok(_), Some(hash)) => {
                    let extract = desc.mods.as_ref().is_some_and(|m| m.install == "extract");
                    let store = warpzone_core::modstore::ModStore::new(&desc.id, extract);
                    api.lockfile(&desc.id, &hash).and_then(|l| store.sync(&api, &l, &mut |_, _| {})).map(|_| ()).map_err(|e| e.to_string())
                }
                _ => Ok(()),
            };
            Box::new(move |app: &mut App| {
                let name = app.fetching.take().map(|f| f.game).unwrap_or_else(|| gid.clone());
                match (r, mods) {
                    (Ok(inst), Ok(())) => app.launch_game(&gid, &inst, args, env),
                    (Ok(_), Err(e)) => app.build_failed(tr!("lc-build-mods-failed", error = e)),
                    (Err(e), _) => app.build_failed(tr!("lc-build-failed", game = name, version = ver, error = e.to_string())),
                }
            })
        });
    }

    /// Why a game could not be started for a replay or a room: it stays on the
    /// Replays page, and a toast says so wherever the player is.
    fn build_failed(&mut self, why: String) {
        self.replays.problem = Some(why.clone());
        self.toast(why);
    }

    /// Start a game and follow it: the launcher steps aside while it runs,
    /// comes back when it ends, and explains a start that failed.
    fn launch_game(&mut self, id: &str, inst: &Installed, args: Vec<String>, env: Vec<(String, String)>) {
        let ctx = self.jobs_ctx();
        let current = self.games.iter().find(|g| g.desc.id == id).and_then(|g| g.installed.as_ref()).is_some_and(|i| i.version == inst.version);
        let Some(g) = self.games.iter_mut().find(|g| g.desc.id == id) else { return };
        g.error = None;
        match install::launch_env(&g.desc, inst, &args, &env) {
            Ok(mut child) => {
                g.running = true;
                let name = g.desc.name.clone();
                let seen = inst.version.clone();
                let gid = id.to_string();
                // An old build for a replay says nothing about what the player has seen.
                if current {
                    self.settings.seen_versions.insert(gid.clone(), seen.clone());
                }
                self.settings.last_game = Some(gid.clone());
                self.settings.save();
                if self.exit_after_launch {
                    std::process::exit(0);
                }
                self.report_presence();
                self.toast(tr!("lc-starting", game = name));
                // Step aside so the game's window (and its first-start dialogs) is in front.
                if !self.hidden {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                let started = Instant::now();
                self.jobs.run(move || {
                    let status = child.wait();
                    let ran = started.elapsed();
                    Box::new(move |app: &mut App| {
                        // Back in front — unless the launcher lives in the background
                        // (a game warped to another one through it).
                        if !app.hidden {
                            let ctx = app.jobs_ctx();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                        // What the game saved while offline, if it could not send it itself.
                        app.flush_journals();
                        if app.tab == Tab::Achievements {
                            app.load_achievements();
                        }
                        let failed = match &status {
                            Ok(s) if !s.success() => Some(s.code().map(|c| tr!("lc-exit-code", code = c)).unwrap_or_else(|| t("lc-exit-killed"))),
                            Err(e) => Some(e.to_string()),
                            _ => None,
                        };
                        if let Ok(st) = &status
                            && let Some(how) = crash(st)
                            && app.settings.crash_reports
                        {
                            app.report_crash(&gid, &seen, &how, ran);
                        }
                        if let Some(g) = app.game(&gid) {
                            g.running = false;
                            if let Some(why) = failed.filter(|_| ran < Duration::from_secs(30)) {
                                let tail = install::log_tail(&gid, 6);
                                let line = tr!("lc-stopped-at-start", game = name, why = why);
                                g.error = Some(if tail.is_empty() { line } else { format!("{line}\n{tail}") });
                            }
                        }
                        app.report_presence();
                        app.scan_data(&gid);
                        // An update it skipped while it ran comes now.
                        app.background_updates();
                        // Steam waits for this launcher: done once the game is
                        // (a start that failed stays on screen to say why).
                        if app.steam_compat.is_some() && !app.games.iter().any(|g| g.running) && app.game(&gid).is_some_and(|g| g.error.is_none()) {
                            std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(0));
                        }
                    })
                });
            }
            Err(e) => {
                g.error = Some(tr!("lc-start-failed", game = g.desc.name, error = e.to_string()));
                // Started for this one game (--play, --warp), maybe without a
                // window: show why instead of waiting unseen.
                if self.exit_after_launch && self.hidden {
                    self.show_window();
                }
            }
        }
    }

    /// Tell the server (and so the game's developers) that a game crashed,
    /// with the end of its log. Fire-and-forget.
    fn report_crash(&mut self, id: &str, version: &str, how: &str, ran: Duration) {
        let tail = install::log_tail(id, 60);
        let detail = format!("The game ended with {how} after {} s.\n\nLast lines of its output:\n{tail}", ran.as_secs());
        let client = warpzone_core::feedback::client_name("warpzone-launcher", env!("CARGO_PKG_VERSION"));
        let req = warpzone_core::feedback::request(id, "crash", &format!("ended with {how}"), &detail, Some(version), &client);
        warpzone_core::feedback::send_in_background(self.api.clone(), req);
    }

    /// Send what the player typed into the feedback box.
    pub fn send_feedback(&mut self) {
        let text = self.feedback_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let game = self.feedback_target();
        let version = match self.games.iter().find(|g| g.desc.id == game) {
            Some(g) => g.installed.as_ref().map(|i| i.version.clone()),
            None => Some(env!("CARGO_PKG_VERSION").to_string()),
        };
        let kind = if self.feedback_idea { "idea" } else { "bug" };
        let mut detail = format!("Written by a player in the launcher:\n\n{text}");
        if !self.feedback_idea && game != FEEDBACK_WARPZONE {
            let tail = install::log_tail(&game, 40);
            if !tail.is_empty() {
                detail.push_str(&format!("\n\nLast lines of the game's output (last run):\n{tail}"));
            }
        }
        let client = warpzone_core::feedback::client_name("warpzone-launcher", env!("CARGO_PKG_VERSION"));
        let req = warpzone_core::feedback::request(&game, kind, &text, &detail, version.as_deref(), &client);
        let api = self.api.clone();
        self.feedback_text.clear();
        self.feedback_game = None;
        self.jobs.run(move || {
            let r = api.feedback(&req);
            Box::new(move |app: &mut App| match r {
                Ok(_) => app.toast(t("lc-feedback-sent")),
                Err(e) => {
                    app.toast(tr!("lc-feedback-failed", error = e.to_string()));
                    if app.feedback_text.is_empty() {
                        app.feedback_text = text;
                    }
                }
            })
        });
    }

    /// The game the feedback box is about: picked, else the last one started
    /// (if it is still in the catalog), else Warpzone.
    /// What a room's button says for a game that is not installed: what comes first.
    pub fn room_step(&self, game: &str) -> String {
        match self.games.iter().find(|g| g.desc.id == game).map(|g| self.primary(g)) {
            Some(Primary::FindData) => t("lc-room-files"),
            _ => t("lc-room-install"),
        }
    }

    pub fn feedback_target(&self) -> String {
        self.feedback_game
            .clone()
            .or_else(|| self.settings.last_game.clone().filter(|g| self.games.iter().any(|x| x.desc.id == *g)))
            .unwrap_or_else(|| FEEDBACK_WARPZONE.to_string())
    }

    /// Join `room` of `game`: install if needed, then hand over to the game
    /// (tier ≥ 1, and a tier-0 game's own running-match room) or open the
    /// launcher lobby (tier 0, `staged` rooms).
    pub fn join(&mut self, game: &str, room: &str, staged: bool, code: Option<String>, secret: Option<String>) {
        self.join_as(None, game, room, staged, code, secret);
    }

    /// [`App::join`] as a local account of this computer (`None`: its first). A
    /// friends-only room can only be entered as the friend.
    pub fn join_as(&mut self, account: Option<String>, game: &str, room: &str, staged: bool, code: Option<String>, secret: Option<String>) {
        let account = account.filter(|a| a != warpzone_core::accounts::PRIMARY);
        let identity = match &account {
            Some(a) => match self.accounts.api(a) {
                Ok(api) => Some(api),
                Err(e) => {
                    self.toast(e);
                    return;
                }
            },
            None => None,
        };
        let Some(g) = self.games.iter().find(|g| g.desc.id == game) else {
            self.toast(t("lc-join-no-game"));
            return;
        };
        if g.installed.is_none() {
            self.page = Some(game.to_string());
            self.tab = Tab::Library;
            self.toast(tr!("lc-join-install-first", game = g.desc.name));
            return;
        }
        if joins_in_lobby(&g.desc, staged) {
            if g.desc.tier0.is_none() {
                self.toast(tr!("lc-join-no-online", game = g.desc.name));
                return;
            }
            let mut cfg = warpzone_core::client::Config::new(game, &g.installed.as_ref().unwrap().version);
            cfg.server = self.settings.server();
            cfg.identity = identity.as_ref().map(|a| a.identity_shared());
            self.lobby =
                Some(Lobby::start(cfg, g.desc.clone(), g.installed.clone().unwrap(), lobby::Mode::Join { room: room.into(), code, secret }, self.jobs_ctx()));
            return;
        }
        // A LAN room has no server to ask: the game finds it itself. A code
        // goes along as the invite secret (LAN hosts take it as one).
        if warpzone_core::lan::is_lan_room(room) {
            let target = match code.or(secret) {
                Some(c) => format!("warpzone://join/{room}#{c}"),
                None => room.to_string(),
            };
            let args = self.join_args(game, &target, account.as_deref());
            self.launch_with(game, args);
            return;
        }
        // Tier ≥ 1: join with our shared identity, then the game joins as the same account.
        self.join_status = Some(t("lc-joining"));
        let api = identity.map(Arc::new).unwrap_or_else(|| self.api.clone());
        let (gid, rid) = (game.to_string(), room.to_string());
        self.jobs.run(move || {
            let req = JoinRequest { code, invite: secret, ..Default::default() };
            // `rid` may be `<server>/<room>`: a room on another server, joined there.
            let (api, id) = match warpzone_core::federation::api_for(&api, &rid) {
                Ok(x) => x,
                Err(e) => {
                    return Box::new(move |app: &mut App| {
                        app.join_status = None;
                        app.toast(tr!("lc-join-failed", error = e.to_string()));
                    });
                }
            };
            // The room's rules number, once in: a build with other rules fetches one with these.
            let mut rules = None;
            let mut result = api.join_room(&id, &req).map(|r| match r {
                JoinResponse::Joined(j) => {
                    rules = j.room.rules;
                    true
                }
                _ => false,
            });
            if let Ok(false) = result {
                // Knocking: wait for the host (up to five minutes).
                let waiting = Instant::now();
                let mut after = 0;
                result = Err(warpzone_core::Error::Other(t("lc-join-no-answer")));
                while waiting.elapsed() < Duration::from_secs(300) {
                    match api.events(after, 25) {
                        Ok(r) => {
                            after = r.next;
                            if let Some(ok) = r.events.iter().find_map(|e| match &e.event {
                                ServerEvent::KnockResult { room, accepted, joined } if *room == id => {
                                    rules = joined.as_ref().and_then(|j| j.room.rules.clone());
                                    Some(*accepted)
                                }
                                _ => None,
                            }) {
                                result = if ok { Ok(true) } else { Err(warpzone_core::Error::Other(t("lc-join-declined"))) };
                                break;
                            }
                        }
                        Err(_) => std::thread::sleep(Duration::from_secs(2)),
                    }
                }
            }
            if result.is_ok() {
                let _ = api.leave_room(&id);
            }
            let build = rules.and_then(|r| build_for_rules(&api, &gid, &r));
            Box::new(move |app: &mut App| {
                app.join_status = None;
                match result {
                    Ok(_) => {
                        let args = app.join_args(&gid, &rid, account.as_deref());
                        match build {
                            Some(version) => app.launch_build(&gid, &version, args, Vec::new(), None),
                            None => app.launch_with(&gid, args),
                        }
                    }
                    Err(e) => app.toast(tr!("lc-join-failed", error = e.to_string())),
                }
            })
        });
    }

    /// What a game is started with to join `room`: as `account`, if that is not
    /// the first account of this computer.
    fn join_args(&self, game: &str, room: &str, account: Option<&str>) -> Vec<String> {
        let mut args: Vec<String> = self
            .games
            .iter()
            .find(|g| g.desc.id == game)
            .and_then(|g| g.desc.launch.as_ref())
            .map(|l| l.join.iter().map(|a| a.replace("{room}", room)).collect())
            .unwrap_or_default();
        if let Some(a) = account {
            args.extend(["--warpzone-players".to_string(), a.to_string()]);
        }
        args
    }

    /// Whether this room has a Watch button: `Some(false)` when it is full. The
    /// game must say it can follow a stream; the server has the last word on who
    /// may watch, so a friend's room shows it even before the friend list is in.
    pub(crate) fn watch_state(&self, r: &RoomInfo, desc: &GameDescriptor) -> Option<bool> {
        let friend = self.social.is_friend(&r.host) || self.account.as_ref().is_some_and(|a| a.username == r.host);
        watch_button(r, desc.features.as_ref().is_some_and(|f| f.supports("spectators")), friend)
    }

    /// Watch a room: ask the server, then start the build it is played with,
    /// which joins as a spectator (`WARPZONE_SPECTATE`, as `warpzone_core::launch` reads it).
    pub fn watch(&mut self, r: &RoomInfo) {
        self.watch_room(r, warpzone_core::federation::room_ref(r), None);
    }

    /// Watch the room of a link (`…/join/<room>?as=spectator#<secret>`):
    /// `rid` as the link names it, the secret lets a private room's
    /// spectators in.
    fn watch_room(&mut self, r: &RoomInfo, rid: String, secret: Option<String>) {
        let (api, game, mut version, lockfile) = (self.api.clone(), r.game.clone(), r.game_version.clone(), r.lockfile.clone());
        let rules = r.rules.clone();
        self.join_status = Some(t("lc-joining"));
        self.jobs.run(move || {
            // Any build with the room's rules number plays it, the current one first.
            if let Some(rules) = &rules {
                match build_for_rules(&api, &game, rules) {
                    Some(v) => version = v,
                    None => {
                        if let Some(i) = install::installed(&game).filter(|i| i.rules.contains(rules)) {
                            version = i.version;
                        }
                    }
                }
            }
            let r = warpzone_core::federation::api_for(&api, &rid).and_then(|(api, id)| {
                let joined = api.watch_room(&id, None, secret.as_deref(), Vec::new());
                if joined.is_ok() {
                    let _ = api.leave_room(&id);
                }
                joined
            });
            Box::new(move |app: &mut App| {
                app.join_status = None;
                match r {
                    Ok(_) => {
                        let args = app.join_args(&game, &rid, None);
                        app.launch_build(&game, &version, args, vec![("WARPZONE_SPECTATE".to_string(), "1".to_string())], lockfile);
                    }
                    Err(e) => app.toast(tr!("lc-watch-failed", error = e.to_string())),
                }
            })
        });
    }

    pub fn host(&mut self, game: &str) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == game) else { return };
        let Some(inst) = g.installed.clone() else { return };
        let spectators = if hosts_spectators(&g.desc) { self.host_spectators } else { Spectators::Nobody };
        if g.desc.tier >= 2 {
            let args = g.desc.launch.as_ref().map(|l| l.host.clone()).unwrap_or_default();
            // The game's own host screen decides; this is what the player chose here.
            let mut env = self.game_env(game);
            env.push(("WARPZONE_HOST_OPTIONS".to_string(), host_options(self.host_visibility, self.host_entry, spectators)));
            self.launch_game(game, &inst, args, env);
        } else if g.desc.tier0.is_some() {
            let mut cfg = warpzone_core::client::Config::new(game, &inst.version);
            cfg.server = self.settings.server();
            let max = g.desc.rooms.as_ref().map(|r| r.max_players).unwrap_or(8);
            self.lobby = Some(Lobby::start(
                cfg,
                g.desc.clone(),
                inst,
                lobby::Mode::Host {
                    visibility: self.host_visibility,
                    entry: host_entry_for(self.host_visibility, self.host_entry),
                    spectators,
                    audience: Audience::default(),
                    max_players: max,
                },
                self.jobs_ctx(),
            ));
        }
    }

    /// Windows: Steam's launch options of every installed Steam game with a
    /// Warpzone version start it through this launcher (compat.rs). Closes
    /// Steam while writing and starts it again.
    pub fn set_steam_launch_options(&mut self) {
        let games: Vec<GameDescriptor> = self.games.iter().map(|g| g.desc.clone()).collect();
        self.jobs.run(move || {
            let r = (|| {
                let exe = install::launcher_path()?;
                let was_running = steam::steam_running();
                if was_running {
                    steam::close_steam();
                    if steam::steam_running() {
                        return Err(std::io::Error::other(t("lc-steam-running")));
                    }
                }
                let r = crate::compat::set_launch_options(&games, &exe);
                if was_running {
                    steam::start_steam();
                }
                r
            })();
            Box::new(move |app: &mut App| match r {
                Ok(r) if r.set.is_empty() && r.skipped.is_empty() => app.toast(t("lc-compat-win-none")),
                Ok(r) => {
                    let mut msg = tr!("lc-compat-win-done", games = r.set.join(", "));
                    if !r.skipped.is_empty() {
                        msg = format!("{msg} {}", tr!("lc-compat-win-skipped", games = r.skipped.join(", ")));
                    }
                    app.toast(msg)
                }
                Err(e) => app.toast(tr!("lc-compat-failed", error = e.to_string())),
            })
        });
    }

    /// Put the compatibility tool "Warpzone" into Steam (Linux, Deck).
    pub fn install_steam_compat(&mut self) {
        let r = install::launcher_path().and_then(|exe| crate::compat::install(&exe));
        match r {
            Ok(_) => self.toast(t("lc-compat-installed")),
            Err(e) => self.toast(tr!("lc-compat-failed", error = e.to_string())),
        }
    }

    pub fn add_to_steam(&mut self, game: Option<String>) {
        let job = match &game {
            Some(gid) => {
                let Some(g) = self.games.iter().find(|g| &g.desc.id == gid) else { return };
                let s = g.desc.steam.clone().unwrap_or_default();
                SteamJob {
                    api: self.api.clone(),
                    name: s.name.clone().unwrap_or(g.desc.name.clone()),
                    id: gid.clone(),
                    accent: g.desc.accent.clone(),
                    motif: g.desc.motif.clone().unwrap_or("waves".into()),
                    launch: format!("--play {gid}"),
                    urls: s,
                    // The library tile's art (SteamGridDB or the player's) becomes the portrait capsule.
                    tile: Some((g.desc.clone(), self.settings.art.get(gid).cloned())),
                    key: self.settings.griddb_key.clone(),
                }
            }
            None => SteamJob::warpzone(self.api.clone()),
        };
        let name = job.name.clone();
        self.jobs.run(move || {
            let r = job.run();
            Box::new(move |app: &mut App| match r {
                // Steam kept running (see `SteamJob::run`): it shows the shortcut after a restart.
                Ok(n) if system::started_by_steam() => app.toast(tr!("lc-steam-added-restart", name = name, count = n)),
                Ok(n) => app.toast(tr!("lc-steam-added", name = name, count = n)),
                Err(e) => app.toast(tr!("lc-steam-failed", error = e)),
            })
        });
    }

    pub fn load_rooms(&mut self) {
        self.lan.open();
        self.lan.probe();
        let api = self.api.clone();
        self.jobs.run(move || {
            let r = rooms_for(&api);
            Box::new(move |app: &mut App| {
                match r {
                    Ok(v) => app.server_rooms = v,
                    // No server: the rooms of the local network are all there is.
                    Err(e) if e.code() == "network" => app.server_rooms.clear(),
                    Err(e) => app.toast(tr!("lc-rooms-failed", error = e.to_string())),
                }
                app.merge_lan_rooms();
            })
        });
    }

    /// `rooms` = the server's rooms and the ones heard on the local network.
    fn merge_lan_rooms(&mut self) {
        self.lan.poll();
        self.last_lan_merge = Instant::now();
        let mut v = self.server_rooms.clone();
        for r in self.lan.listed(None) {
            if !v.iter().any(|x| x.id == r.id) {
                v.push(r);
            }
        }
        if v != self.rooms {
            self.rooms = v;
        }
    }

    pub fn join_code(&mut self) {
        let code = warpzone_protocol::names::normalize_code(&self.code_input);
        if code.is_empty() {
            return;
        }
        if let Some((room, secret)) = warpzone_core::launch::parse_invite(self.code_input.trim()) {
            let watch = warpzone_core::launch::invite_spectates(self.code_input.trim());
            self.open_invite(&room, secret, watch);
            return;
        }
        // A room on the local network with this code: no server needed.
        self.lan.open();
        self.lan.poll();
        if let Some(s) = self.lan.by_code(&code) {
            let (game, room) = (s.beacon.room.game.clone(), s.beacon.room.id.clone());
            let staged = s.beacon.room.staged;
            self.join(&game, &room, staged, Some(code), None);
            return;
        }
        self.lan.probe();
        // Find the room's game first: a code join decides the room on the server.
        // A code of another server's room (or `CODE@server`) is joined there.
        let api = self.api.clone();
        let typed = self.code_input.trim().to_string();
        let code = warpzone_protocol::federation::parse_code_ref(&typed).0;
        self.join_status = Some(t("lc-code-looking"));
        self.jobs.run(move || {
            let elsewhere = |api: &Arc<Api>| -> warpzone_core::Result<Option<(Arc<Api>, String)>> {
                let Some(r) = warpzone_core::federation::locate_code(api, &typed)? else { return Ok(None) };
                let auth = warpzone_core::federation::authority(&r.server).unwrap_or_default();
                Ok(Some((warpzone_core::federation::foreign_api(api, &r.server)?, auth)))
            };
            let local = if typed.contains('@') { None } else { Some(api.join_code(&code, vec![])) };
            let r = match local {
                Some(Err(e)) if e.code() == "not_found" => match elsewhere(&api) {
                    Ok(Some((fa, auth))) => fa.join_code(&code, vec![]).map(|j| (fa, Some(auth), j)),
                    Ok(None) => Err(e),
                    Err(e2) => Err(e2),
                },
                None => match elsewhere(&api) {
                    Ok(Some((fa, auth))) => fa.join_code(&code, vec![]).map(|j| (fa, Some(auth), j)),
                    Ok(None) => api.join_code(&code, vec![]).map(|j| (api.clone(), None, j)),
                    Err(e) => Err(e),
                },
                Some(r) => r.map(|j| (api.clone(), None, j)),
            };
            Box::new(move |app: &mut App| {
                app.join_status = None;
                let at = |server: &Option<String>, id: &str| server.as_ref().map(|s| format!("{s}/{id}")).unwrap_or(id.to_string());
                match r {
                    Ok((via, server, JoinResponse::Joined(j))) => {
                        let _ = via.leave_room(&j.room.id);
                        app.join(&j.room.game.clone(), &at(&server, &j.room.id), j.room.staged, Some(code.clone()), None);
                    }
                    Ok((_, server, JoinResponse::Knocking { room, .. })) => {
                        app.join(&room.game.clone(), &at(&server, &room.id), room.staged, Some(code.clone()), None);
                    }
                    Err(e) => {
                        // No server: maybe a host on the local network answered the probe since.
                        app.lan.poll();
                        if let Some(s) = app.lan.by_code(&code) {
                            let (game, room, staged) = (s.beacon.room.game.clone(), s.beacon.room.id.clone(), s.beacon.room.staged);
                            app.join(&game, &room, staged, Some(code.clone()), None);
                        } else {
                            app.toast(tr!("lc-code-failed", error = e.to_string()))
                        }
                    }
                }
            })
        });
    }

    /// `room` may be `<server>/<room>` (an invite to another server's room).
    /// `watch`: the link asks to look on (`?as=spectator`).
    pub fn open_invite(&mut self, room: &str, secret: Option<String>, watch: bool) {
        let api = self.api.clone();
        let (rid, sec) = (room.to_string(), secret.clone());
        self.jobs.run(move || {
            let r = warpzone_core::federation::api_for(&api, &rid).and_then(|(api, id)| api.room(&id, sec.as_deref()));
            Box::new(move |app: &mut App| match r {
                Ok(info) => {
                    let id = if rid.contains('/') { rid.clone() } else { info.id.clone() };
                    if watch { app.watch_room(&info, id, secret) } else { app.join(&info.game, &id, info.staged, None, secret) }
                }
                Err(e) => app.toast(tr!("lc-invite-failed", error = e.to_string())),
            })
        });
    }

    pub fn handle_args(&mut self, args: &[String]) {
        self.args_handled.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // A start by Steam takes over (Game Mode shows only the window of the
        // process Steam started, 2026-11-23): end, unless something goes on here.
        if args.iter().any(|a| a == system::HAND_OVER) {
            let idle = self.lobby.is_none() && self.queue.is_none() && !self.games.iter().any(|g| g.running || g.busy.is_some());
            if idle {
                log::info!("a launcher started by Steam takes over; ending this one");
                self.quit = true;
                self.jobs_ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        // A game switching to another: no window unless the player is needed.
        if let Some(w) = warp::Request::from_args(args) {
            self.warp_after = Some(w);
            return;
        }
        self.hidden = false;
        let ctx = self.jobs_ctx();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if a == "--play" {
                if let Some(g) = it.next() {
                    self.page = Some(g.clone());
                    self.play_after = Some(g.clone());
                }
            } else if let Some((room, secret)) = warpzone_core::launch::parse_invite(a) {
                self.open_invite(&room, secret, warpzone_core::launch::invite_spectates(a));
            } else if crate::replays::parse_link(a).is_some() {
                self.open_replay_link(a);
            } else if warpzone_protocol::replay::is_replay_file(std::path::Path::new(a)) {
                self.open_replay_file(a.into());
            }
        }
    }

    fn apply_pending(&mut self) {
        while let Ok(f) = self.rx.try_recv() {
            f(self);
        }
        if let Some(rx) = &self.args_rx {
            let v: Vec<Vec<String>> = rx.try_iter().collect();
            for a in v {
                self.handle_args(&a);
            }
        }
        self.continue_steam_compat();
        // --play once the catalog knows the game.
        if let Some(g) = self.play_after.clone()
            && let Some(s) = self.games.iter().find(|x| x.desc.id == g)
            && s.busy.is_none()
            && s.release.is_some()
        {
            if s.installed.is_some() {
                self.play_after = None;
                let args = std::mem::take(&mut self.play_args);
                self.play_with(&g, args);
            } else if s.data_ready() && (s.data.is_some() || s.desc.data.is_empty()) {
                self.install(&g, false);
            }
        }
        self.continue_warp();
        // Matchmaking client.
        let mut launch: Option<(String, String)> = None;
        if let Some(q) = self.queue.as_mut() {
            q.client.poll();
            while let Some(e) = q.client.next_event() {
                match e {
                    warpzone_core::client::Event::MatchFound { room, .. } => launch = Some((q.game.clone(), room)),
                    warpzone_core::client::Event::Queued(s) => q.status = tr!("lc-queue-waiting", count = s.waiting),
                    warpzone_core::client::Event::Error { message, .. } => q.status = message,
                    _ => {}
                }
            }
        }
        if let Some((game, room)) = launch {
            self.queue = None;
            let args = self.join_args(&game, &room, None);
            system::notify(&t("lc-match-found"), &t("lc-match-starting"));
            self.launch_with(&game, args);
        }
        // Long enough to read: 6 s, a long one (the Steam restart hint) a second per 15 characters.
        self.toasts.retain(|(m, t)| t.elapsed() < Duration::from_secs(6.max(m.chars().count() as u64 / 15)));
    }
}

// Store the context for jobs that need it (textures).
impl App {
    pub fn set_ctx(&mut self, ctx: &egui::Context) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
    }
}

/// "Add to Steam": a shortcut with a complete artwork set.
pub struct SteamJob {
    pub api: Arc<Api>,
    pub name: String,
    pub id: String,
    pub accent: String,
    pub motif: String,
    pub launch: String,
    pub urls: warpzone_protocol::descriptor::SteamShortcut,
    pub tile: Option<(GameDescriptor, Option<ArtChoice>)>,
    pub key: String,
}

impl SteamJob {
    /// The launcher itself (Settings, and `warpzone --add-to-steam`).
    pub fn warpzone(api: Arc<Api>) -> SteamJob {
        SteamJob {
            api,
            name: "Warpzone".into(),
            id: "warpzone".into(),
            accent: "#7c5cff".into(),
            motif: "waves".into(),
            launch: String::new(),
            urls: Default::default(),
            tile: None,
            key: String::new(),
        }
    }

    /// Close Steam if it runs, write the shortcut and its artwork for every
    /// Steam user here. Blocks: run it in a job. Started by Steam (a Steam
    /// shortcut, the Deck's Game Mode) Steam stays open: closing it would end
    /// this launcher too (2026-11-23); Steam shows the shortcut once restarted.
    pub fn run(&self) -> Result<usize, String> {
        let keep_steam = system::started_by_steam();
        if !keep_steam && steam::steam_running() {
            steam::close_steam();
        }
        let mut art_set = Vec::new();
        for (suffix, kind, url) in [
            ("p", art::Kind::Capsule, self.urls.capsule.clone()),
            ("", art::Kind::Tile, self.urls.wide.clone()),
            ("_hero", art::Kind::Hero, self.urls.hero.clone()),
            ("_logo", art::Kind::Logo, self.urls.logo.clone()),
            ("_icon", art::Kind::Icon, self.urls.icon.clone()),
        ] {
            let provided = url.and_then(|u| self.api.fetch(&u, 16 * 1024 * 1024).ok()).and_then(|b| image::load_from_memory(&b).ok());
            if provided.is_none()
                && suffix == "p"
                && let Some((d, choice)) = &self.tile
                && let Some(png) = tileart::capsule_png(d, choice.as_ref(), &self.key, Some(&self.api))
            {
                art_set.push((suffix, png));
                continue;
            }
            let png = match provided {
                Some(img) => {
                    let mut out = std::io::Cursor::new(Vec::new());
                    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                    out.into_inner()
                }
                None => {
                    let (w, h, px) = art::render(&art::Spec { id: &self.id, name: &self.name, accent: &self.accent, motif: &self.motif }, kind);
                    let mut out = std::io::Cursor::new(Vec::new());
                    image::write_buffer_with_format(&mut out, &px, w, h, image::ColorType::Rgba8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                    out.into_inner()
                }
            };
            art_set.push((suffix, png));
        }
        let exe = install::launcher_path().map_err(|e| e.to_string())?;
        let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        steam::add(&steam::Shortcut { name: &self.name, exe: &exe, start_dir: &dir, launch_options: &self.launch, art: art_set }, keep_steam)
            .map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------- drawing

/// How a game that crashed ended (`None` for a normal end, or when the
/// player or the system stopped it: SIGINT, SIGTERM, SIGKILL, SIGHUP).
fn crash(status: &std::process::ExitStatus) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            let name = match sig {
                4 => "SIGILL",
                5 => "SIGTRAP",
                6 => "SIGABRT",
                7 => "SIGBUS",
                8 => "SIGFPE",
                11 => "SIGSEGV",
                _ => return None,
            };
            return Some(format!("signal {sig} ({name})"));
        }
    }
    match status.code() {
        None | Some(0) => None,
        #[cfg(windows)]
        Some(c) if (c as u32) >= 0xC000_0000 => Some(format!("exception 0x{:08X}", c as u32)),
        Some(c) => Some(format!("exit code {c}")),
    }
}

/// Has this widget the keyboard (controller) focus? Unlike
/// `Response::has_focus`, also while the window itself is not focused, so the
/// highlight does not flicker away behind Steam's overlay.
fn focused(r: &egui::Response) -> bool {
    r.ctx.memory(|m| m.has_focus(r.id))
}

/// On a Deck: how to type without a keyboard.
pub(crate) fn keyboard_hint(ui: &mut egui::Ui) {
    if crate::pad::steam_deck() {
        ui.label(RichText::new(t("lc-keyboard-hint")).color(MUTED).size(13.0));
    }
}

pub(crate) fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// What a room says beside its name, here and on the game page.
fn room_marks(ui: &mut egui::Ui, r: &RoomInfo) {
    if r.visibility == Visibility::Friends {
        badge(ui, &t("lc-badge-friends-only"), ACCENT2);
    }
    if r.entry == Entry::Approve {
        badge(ui, &t("lc-badge-host-approves"), WARN);
    }
    if r.lockfile.is_some() {
        badge(ui, &t("lc-badge-modded"), ACCENT2);
    }
    if r.spectator_count > 0 {
        badge(ui, &tr!("lc-badge-spectators", count = r.spectator_count), MUTED);
    }
}

fn visibility_label(v: Visibility) -> String {
    t(match v {
        Visibility::Public => "lc-vis-public",
        Visibility::Unlisted => "lc-vis-unlisted",
        Visibility::Friends => "lc-vis-friends",
    })
}

fn entry_label(e: Entry, friends_only: bool) -> String {
    t(match e {
        Entry::Open if friends_only => "lc-entry-open-friends",
        Entry::Open => "lc-entry-open",
        Entry::Code => "lc-entry-code",
        Entry::Approve => "lc-entry-approve",
    })
}

fn spectators_label(s: Spectators) -> String {
    t(match s {
        Spectators::Nobody => "lc-spectators-nobody",
        Spectators::Friends => "lc-spectators-friends",
        Spectators::Everyone => "lc-spectators-everyone",
    })
}

fn skill_label(s: Skill) -> String {
    t(match s {
        Skill::Beginners => "lc-skill-beginners",
        Skill::Mixed => "lc-skill-mixed",
        Skill::Experienced => "lc-skill-experienced",
    })
}

fn style_label(s: Style) -> String {
    t(match s {
        Style::Casual => "lc-style-casual",
        Style::Serious => "lc-style-serious",
        Style::Learning => "lc-style-learning",
    })
}

/// A reason for a report or a rejection, by its token.
pub(crate) fn reason_label(r: &str) -> String {
    let key = format!("lc-reason-{r}");
    let s = t(&key);
    if s == key { r.to_string() } else { s }
}

/// `online`, `ranked`, ... of a descriptor as a badge says it.
fn feature_word(f: &str) -> String {
    let key = format!("lc-badge-{f}");
    let s = t(&key);
    if s == key { f.to_string() } else { s }
}

/// A friends-only room has no code: friends join directly or ask.
pub(crate) fn host_entry_for(v: Visibility, e: Entry) -> Entry {
    if v == Visibility::Friends && e == Entry::Code { Entry::Open } else { e }
}

/// The site's page on what is stored, of the server in use.
pub(crate) fn legal_url(server: &str) -> String {
    format!("{}/legal", server.trim_end_matches('/'))
}

/// Rooms as this account sees them: friends-only rooms too, once it has a name.
pub(crate) fn rooms_for(api: &Api) -> warpzone_core::Result<Vec<RoomInfo>> {
    match api.rooms_with_friends(None, false) {
        Err(e) if e.code() == "needs_account" => api.rooms(None, false),
        r => r,
    }
}

/// Whether a room this launcher hosts for the game may take spectators. The
/// game must stream its state and be in the room itself (tier 2): the tier-0
/// lobby holds the room for a game that is not in it, so a spectator there
/// would get no stream (2026-11-10).
pub(crate) fn hosts_spectators(desc: &GameDescriptor) -> bool {
    desc.tier >= 2 && desc.features.as_ref().is_some_and(|f| f.supports("spectators"))
}

/// The version to start for a room with rules number `rules`: `None` when the
/// current build has it (or the room's rules are unknown to every release, so
/// the current build is the best guess); else an installed build with it, else
/// the newest the server keeps.
fn build_for_rules(api: &warpzone_core::api::Api, game: &str, rules: &str) -> Option<String> {
    let current = install::installed(game)?;
    build_with_rules(api, game, rules).filter(|v| *v != current.version)
}

/// A version of `game` with rules number `rules`: the current build when it
/// has it, else the installed one installed last, else the newest the server
/// keeps; `None` when no release has it.
pub(crate) fn build_with_rules(api: &warpzone_core::api::Api, game: &str, rules: &str) -> Option<String> {
    let has = |i: &install::Installed| i.rules.iter().any(|r| r == rules);
    if let Some(current) = install::installed(game).filter(|c| has(c)) {
        return Some(current.version);
    }
    let mut here: Vec<_> = install::installed_versions(game).into_iter().filter(|i| has(i)).collect();
    here.sort_by_key(|i| std::cmp::Reverse(i.installed));
    if let Some(i) = here.first() {
        return Some(i.version.clone());
    }
    api.release_for_rules(game, rules).ok().flatten().map(|r| r.version)
}

/// See [`App::watch_state`].
pub(crate) fn watch_button(r: &RoomInfo, game_can: bool, friend_of_host: bool) -> Option<bool> {
    let allowed = match r.spectators {
        Spectators::Nobody => false,
        Spectators::Friends => friend_of_host,
        Spectators::Everyone => true,
    };
    // A tier-0 lobby room (staged) has no game in it to stream, whatever it says.
    (game_can && allowed && !r.staged).then_some(r.spectator_count < r.max_spectators)
}

/// Whether joining a room of this game opens the launcher lobby: a tier-0
/// game's staged room, or any room of a tier-0 game without `[launch] join`.
/// A tier-0 game that hosts its own room once the lobby match runs (drop-in,
/// rejoin) and says how to join it is handed over to like tier ≥ 1.
pub(crate) fn joins_in_lobby(desc: &GameDescriptor, staged: bool) -> bool {
    desc.tier == 0 && (staged || desc.launch.as_ref().is_none_or(|l| l.join.is_empty()))
}

/// `WARPZONE_HOST_OPTIONS`: the same JSON `wz_host` takes, for a game with a host
/// screen of its own to start from, or for a tier-0 game that hosts its own
/// running-match room once the lobby starts it (lobby.rs).
pub(crate) fn host_options(visibility: Visibility, entry: Entry, spectators: Spectators) -> String {
    serde_json::json!({ "visibility": visibility, "entry": host_entry_for(visibility, entry), "spectators": spectators }).to_string()
}

pub(crate) fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    Frame::new()
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).size(13.0).color(color)));
}

#[derive(Clone, Copy)]
enum Cap {
    Pad,
    Globe,
    Puzzle,
    Trophy,
}

/// Draw a capability icon (not a font glyph) centred on `c`; `hole` is the
/// colour of the cut-outs (the background it sits on).
fn draw_glyph(p: &egui::Painter, c: egui::Pos2, glyph: Cap, col: Color32, hole: Color32) {
    let v = |x: f32, y: f32| c + Vec2::new(x, y);
    let thin = Stroke::new(1.4, col);
    match glyph {
        Cap::Pad => {
            p.rect_filled(egui::Rect::from_center_size(v(0.0, -0.5), Vec2::new(15.0, 8.0)), CornerRadius::same(4), col);
            p.circle_filled(v(-5.0, 2.5), 3.2, col);
            p.circle_filled(v(5.0, 2.5), 3.2, col);
            p.rect_filled(egui::Rect::from_center_size(v(-4.0, -0.5), Vec2::new(4.0, 1.4)), CornerRadius::ZERO, hole);
            p.rect_filled(egui::Rect::from_center_size(v(-4.0, -0.5), Vec2::new(1.4, 4.0)), CornerRadius::ZERO, hole);
            p.circle_filled(v(3.3, -1.6), 1.0, hole);
            p.circle_filled(v(5.2, 0.3), 1.0, hole);
        }
        Cap::Globe => {
            p.circle_stroke(c, 7.0, thin);
            let pts: Vec<egui::Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    v(3.2 * a.cos(), 7.0 * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, thin));
            p.line_segment([v(-7.0, 0.0), v(7.0, 0.0)], thin);
            p.line_segment([v(-5.8, -3.6), v(5.8, -3.6)], Stroke::new(1.0, col));
            p.line_segment([v(-5.8, 3.6), v(5.8, 3.6)], Stroke::new(1.0, col));
        }
        Cap::Puzzle => {
            p.rect_filled(egui::Rect::from_center_size(v(-1.0, 1.5), Vec2::new(11.0, 11.0)), CornerRadius::same(2), col);
            p.circle_filled(v(-1.0, -5.0), 2.7, col);
            p.circle_filled(v(5.6, 1.5), 2.7, col);
            p.circle_filled(v(-1.0, 8.0), 2.0, hole);
        }
        Cap::Trophy => {
            p.rect_filled(egui::Rect::from_min_max(v(-4.5, -7.0), v(4.5, 0.5)), CornerRadius { nw: 1, ne: 1, sw: 5, se: 5 }, col);
            p.circle_stroke(v(-5.0, -4.2), 2.3, thin);
            p.circle_stroke(v(5.0, -4.2), 2.3, thin);
            p.rect_filled(egui::Rect::from_min_max(v(-1.0, 0.0), v(1.0, 4.0)), CornerRadius::ZERO, col);
            p.rect_filled(egui::Rect::from_min_max(v(-4.5, 4.0), v(4.5, 6.5)), CornerRadius::same(1), col);
        }
    }
}

/// One capability icon with an optional number.
fn cap_icon(ui: &mut egui::Ui, glyph: Cap, label: &str, active: bool, tip: &str) {
    let col = if active { Color32::from_rgb(226, 226, 244) } else { Color32::from_rgb(92, 92, 120) };
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), egui::Sense::hover());
            draw_glyph(ui.painter(), rect.center(), glyph, col, PANEL);
            if !label.is_empty() {
                ui.label(RichText::new(label).size(13.0).color(col).strong());
            }
        })
        .response;
    resp.on_hover_text(tip);
}

/// How wide the tile's capability icons are (where its feature badges may start).
fn tile_caps_width(d: &GameDescriptor) -> f32 {
    let c = d.capabilities();
    let num = |n: u32| 22.0 + n.to_string().len() as f32 * 7.6 + 6.0;
    c.local_players.map(num).unwrap_or(0.0) + c.online_players.map(num).unwrap_or(0.0) + if c.mods { 22.0 } else { 0.0 } + if c.ladder { 22.0 } else { 0.0 }
}

/// "⚡ Warp" (the bolt drawn, not a font glyph), big next to Play or small.
fn warp_button(ui: &mut egui::Ui, big: bool) -> egui::Response {
    let text =
        RichText::new(format!("{}{}", if big { "      " } else { "     " }, t("lc-warp"))).color(Color32::WHITE).strong().size(if big { 18.0 } else { 15.0 });
    let b = egui::Button::new(text)
        .fill(Color32::from_rgb(58, 46, 120))
        .stroke(Stroke::new(1.0, ACCENT))
        .corner_radius(CornerRadius::same(10))
        .min_size(if big { Vec2::new(150.0, 44.0) } else { Vec2::new(100.0, 32.0) });
    let r = ui.add(b);
    let s = if big { 20.0 } else { 16.0 };
    features::icon(ui.painter(), r.rect.left_center() + Vec2::new(s * 1.1, 0.0), s, "warp", WARP, Color32::from_rgb(58, 46, 120));
    r.on_hover_text(t("lc-warp-tip"))
}

/// The icon row: controllers, online, mods, ladder — bright when the game can
/// do it today, dim when it is declared but still coming.
fn capability_row(ui: &mut egui::Ui, d: &GameDescriptor) {
    let c = d.capabilities();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if let Some(n) = c.local_players {
            let tip = if n == 1 { t("lc-cap-single") } else { tr!("lc-cap-local", count = n) };
            cap_icon(ui, Cap::Pad, &n.to_string(), true, &tip);
        }
        if let Some(n) = c.online_players {
            let tip = if c.online_now { tr!("lc-cap-online", count = n) } else { tr!("lc-cap-online-soon", count = n) };
            cap_icon(ui, Cap::Globe, &n.to_string(), c.online_now, &tip);
        }
        if c.mods {
            cap_icon(ui, Cap::Puzzle, "", c.mods_now, &if c.mods_now { t("lc-cap-mods") } else { t("lc-cap-mods-soon") });
        }
        if c.ladder {
            cap_icon(ui, Cap::Trophy, "", c.ladder_now, &if c.ladder_now { t("lc-cap-ladder") } else { t("lc-cap-ladder-soon") });
        }
    });
}

pub(crate) fn primary_button(ui: &mut egui::Ui, text: &str, big: bool) -> egui::Response {
    let t = RichText::new(text).color(Color32::WHITE).strong().size(if big { 18.0 } else { 15.0 });
    let b = egui::Button::new(t).fill(ACCENT).corner_radius(CornerRadius::same(10)).min_size(if big { Vec2::new(180.0, 44.0) } else { Vec2::new(110.0, 32.0) });
    ui.add(b)
}

impl App {
    fn tabs(&self) -> Vec<(Tab, String)> {
        let mut tabs = vec![
            (Tab::Library, t("lc-tab-library")),
            (Tab::Rooms, t("lc-tab-rooms")),
            (Tab::Friends, t("lc-tab-friends")),
            (Tab::Achievements, t("lc-tab-achievements")),
            (Tab::Replays, t("lc-tab-replays")),
            (Tab::Ladder, t("lc-tab-ladder")),
            (Tab::Mods, t("lc-tab-mods")),
        ];
        if !self.roles.is_empty() {
            tabs.push((Tab::Moderation, t("lc-tab-moderation")));
        }
        if self.pad.active() {
            tabs.push((Tab::Feedback, t("lc-tab-feedback")));
        }
        tabs.push((Tab::Players, t("lc-tab-players")));
        tabs.push((Tab::Settings, t("lc-tab-settings")));
        tabs
    }

    pub fn switch_tab(&mut self, t: Tab) {
        self.tab = t;
        self.page = None;
        match t {
            Tab::Rooms => self.load_rooms(),
            Tab::Moderation => self.load_moderation(),
            Tab::Players => {
                self.players.shown = None;
                self.players.confirm_remove = None;
                self.load_players(false);
            }
            Tab::Friends => self.load_friends(),
            Tab::Achievements => self.load_achievements(),
            Tab::Replays => self.load_replays(),
            _ => {}
        }
    }

    /// LB/RB (and Ctrl+PageUp/PageDown): the tab before or after this one.
    fn step_tab(&mut self, by: isize) {
        let tabs = self.tabs();
        let i = tabs.iter().position(|(t, _)| *t == self.tab).unwrap_or(0) as isize;
        let n = tabs.len() as isize;
        self.switch_tab(tabs[((i + by) % n + n) as usize % n as usize].0);
        // The new page picks its own first control for the controller.
        self.pad.focus_next = self.pad.active();
    }

    /// The controller hints at the bottom: what each button does here.
    fn hint_bar(&mut self, ui: &mut egui::Ui) {
        // A question over the page: only its own answers.
        if self.confirm_quit || self.first_run {
            let items: Vec<(Glyph, String)> = if self.confirm_quit {
                vec![(Glyph::B, t("lc-quit-stay")), (Glyph::Rt, t("lc-quit"))]
            } else {
                vec![(Glyph::Dpad, t("lc-hint-move")), (Glyph::A, t("lc-hint-choose"))]
            };
            let items: Vec<(Glyph, &str)> = items.iter().map(|(g, s)| (*g, s.as_str())).collect();
            ui.horizontal(|ui| crate::pad::hints(ui, &items));
            return;
        }
        let mut items: Vec<(Glyph, String)> = vec![(Glyph::Dpad, t("lc-hint-move"))];
        if self.picker.is_some() {
            items.extend([(Glyph::A, t("lc-hint-choose")), (Glyph::B, t("lc-close"))]);
        } else if self.tab == Tab::Library && self.page.is_none() {
            // Y says what it does for the focused game.
            let y_details = match self.focused_game.as_deref().and_then(|id| self.games.iter().find(|g| g.desc.id == id)).map(|g| self.primary(g)) {
                Some(Primary::Play) => t("lc-play"),
                Some(Primary::Update) => t("lc-update"),
                Some(Primary::Install) => t("lc-install"),
                _ => t("lc-hint-play-install"),
            };
            let (a, y) = match self.settings.tile_action {
                TileAction::Details => (t("lc-hint-open"), y_details),
                TileAction::Play => (t("lc-play"), t("lc-hint-details")),
                TileAction::Warp => (t("lc-warp"), t("lc-hint-details")),
            };
            items.extend([(Glyph::A, a), (Glyph::Y, y), (Glyph::Menu, t("lc-hint-artwork"))]);
            if self.games.iter().any(|g| g.installed.is_some()) {
                items.push((Glyph::X, if self.settings.show_all_games { t("lc-hint-installed-only") } else { t("lc-all-games") }));
            }
        } else if let Some(g) = self.page.as_ref().filter(|_| self.tab == Tab::Library).and_then(|id| self.games.iter().find(|g| g.desc.id == *id)) {
            items.extend([(Glyph::A, t("lc-hint-select")), (Glyph::B, t("lc-hint-back"))]);
            if g.installed.is_some() && warps(&g.desc) {
                items.push((Glyph::X, if self.common.warp_by_default { t("lc-play-menus") } else { t("lc-warp") }));
            }
        } else {
            items.push((Glyph::A, t("lc-hint-select")));
            // B only where it goes somewhere: a replay back to the list.
            if self.tab == Tab::Replays && self.replays.open.is_some() {
                items.push((Glyph::B, t("lc-hint-back")));
            }
        }
        // A dialog over the page: the tabs stay where they are.
        if self.picker.is_none() {
            items.push((Glyph::Lb, String::new()));
            items.push((Glyph::Rb, t("lc-hint-tab")));
        }
        let items: Vec<(Glyph, &str)> = items.iter().map(|(g, s)| (*g, s.as_str())).collect();
        // LT only on the pages it refreshes.
        let refreshes = !matches!(self.tab, Tab::Feedback | Tab::Players | Tab::Settings)
            && !(self.tab == Tab::Library && self.page.is_some())
            && !(self.tab == Tab::Replays && self.replays.open.is_some());
        let mut right = Vec::new();
        if refreshes {
            right.push((Glyph::Lt, t("lc-refresh")));
        }
        let view = t("lc-party-title");
        right.extend([(Glyph::View, view), (Glyph::Rt, t("lc-quit"))]);
        // Long words (German, Russian) on a small screen: two rows, not an overlap.
        let wide = |ui: &egui::Ui, l: &[(Glyph, &str)]| -> f32 {
            l.iter().map(|(_, s)| ui.painter().layout_no_wrap(s.to_string(), egui::FontId::proportional(14.0), Color32::WHITE).size().x + 22.0 + 19.0).sum()
        };
        let right: Vec<(Glyph, &str)> = right.iter().map(|(g, s)| (*g, s.as_str())).collect();
        let show_right = self.picker.is_none();
        if show_right && wide(ui, &items) + wide(ui, &right) > ui.available_width() {
            crate::pad::hints(ui, &items);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| crate::pad::hints(ui, &right));
            return;
        }
        ui.horizontal(|ui| {
            crate::pad::hints(ui, &items);
            if show_right {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    crate::pad::hints(ui, &right);
                });
            }
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let pad = self.pad.active();
        let tabs = self.tabs();
        // Eleven tabs in Russian or German do not fit next to the name on a
        // Steam Deck, let alone in a small window: then they get a row of their own.
        let button = ui.spacing().button_padding.x * 2.0 + ui.spacing().item_spacing.x;
        let tabs_w: f32 =
            tabs.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.clone(), egui::FontId::proportional(16.0), Color32::WHITE).size().x + button).sum();
        let pads_w = if pad { 2.0 * (22.0 + ui.spacing().item_spacing.x) } else { 0.0 };
        let one_row = LOGO_W + tabs_w + pads_w + STATUS_W <= ui.available_width();
        let tab_row = |app: &mut App, ui: &mut egui::Ui| {
            if pad {
                crate::pad::glyph(ui, Glyph::Lb, 22.0);
            }
            for (t, label) in tabs.clone() {
                let sel = app.tab == t;
                let txt = RichText::new(label).size(16.0).color(if sel { Color32::WHITE } else { MUTED });
                if ui.add(egui::Button::selectable(sel, txt).corner_radius(CornerRadius::same(8))).clicked() {
                    app.switch_tab(t);
                }
            }
            if pad {
                crate::pad::glyph(ui, Glyph::Rb, 22.0);
            }
        };
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("WARPZONE").font(display(22.0)).color(Color32::WHITE));
            ui.add_space(18.0);
            if one_row {
                tab_row(self, ui);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match self.online {
                    Some(true) => ui.label(RichText::new(t("lc-status-online")).color(OK).size(13.0)),
                    Some(false) => ui.label(RichText::new(t("lc-status-offline")).color(WARN).size(13.0)),
                    None => ui.label(RichText::new(t("lc-status-connecting")).color(MUTED).size(13.0)),
                };
                // The party, when there is one: how many (online ones too), and a click opens it.
                let total = self.round().total() as usize;
                let online = self.oparty.party.is_some();
                if (!self.party.is_empty() || online)
                    && ui
                        .button(
                            RichText::new(if online {
                                format!("{} · {}", tr!("lc-party-count", count = total), t("lc-online-title"))
                            } else {
                                tr!("lc-party-count", count = total)
                            })
                            .strong(),
                        )
                        .on_hover_text(t("lc-party-title"))
                        .clicked()
                {
                    self.open_party();
                }
                // An invitation into an online party: the Friends tab answers it.
                if let Some((_, from)) = self.oparty.invites.first().cloned()
                    && ui.button(RichText::new(tr!("lc-online-invited", name = from)).color(ACCENT2)).clicked()
                {
                    self.switch_tab(Tab::Friends);
                }
                match &self.account {
                    // Several players: the name is the switch (2026-11-06).
                    _ if self.players.list.len() > 1 => self.player_switch(ui),
                    Some(a) => {
                        ui.label(RichText::new(&a.username).strong());
                    }
                    None if pad => {
                        ui.label(RichText::new(t("lc-choose-player-name")).color(ACCENT2));
                    }
                    None => {
                        if ui.link(t("lc-choose-username")).clicked() {
                            self.switch_tab(Tab::Players);
                        }
                    }
                }
                if pad {
                    crate::pad::glyph(ui, Glyph::View, 22.0);
                }
            });
        });
        if !one_row {
            ui.horizontal_wrapped(|ui| tab_row(self, ui));
        }
    }

    /// The current player's name as a menu of the others: one click switches.
    fn player_switch(&mut self, ui: &mut egui::Ui) {
        let list = self.players.list.clone();
        let cur = list.iter().find(|a| a.id == self.social.account).map(|a| a.name()).unwrap_or_default();
        let mut pick = None;
        // The person and the arrow are drawn, not font glyphs: egui's fonts have
        // neither, and they showed as boxes around the name (2026-11-20).
        let font = egui::TextStyle::Button.resolve(ui.style());
        let space = ui.painter().layout_no_wrap(" ".into(), font.clone(), Color32::WHITE).size().x.max(1.0);
        let gap = |w: f32| " ".repeat((w / space).ceil() as usize);
        let icon = font.size + 2.0;
        let label = format!("{}{cur}{}", gap(icon + 4.0), gap(font.size * 0.6 + 6.0));
        let menu = ui.menu_button(RichText::new(label).strong(), |ui| {
            for a in &list {
                if ui.selectable_label(a.id == self.social.account, a.name()).clicked() {
                    pick = Some(a.id.clone());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(t("lc-party-title")).clicked() {
                pick = Some("\u{1}party".into());
                ui.close();
            }
            if ui.button(t("lc-tab-players")).clicked() {
                pick = Some(String::new());
                ui.close();
            }
        });
        let r = menu.response.rect;
        let pad = ui.spacing().button_padding.x;
        let col = ui.visuals().widgets.inactive.fg_stroke.color;
        let p = ui.painter();
        features::icon(p, egui::pos2(r.left() + pad + icon / 2.0, r.center().y), icon, "singleplayer", col, PANEL);
        let (h, cx) = (font.size * 0.3, r.right() - pad - font.size * 0.3);
        let tri = vec![egui::pos2(cx - h, r.center().y - h * 0.5), egui::pos2(cx + h, r.center().y - h * 0.5), egui::pos2(cx, r.center().y + h * 0.6)];
        p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        match pick {
            Some(id) if id.is_empty() => self.switch_tab(Tab::Players),
            Some(id) if id == "\u{1}party" => self.open_party(),
            Some(id) => self.pick_account(id),
            None => {}
        }
    }

    /// Always at the bottom: tell us about a problem or an idea.
    fn feedback_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("lc-tab-feedback")).strong());
            let target = self.feedback_target();
            let name = |id: &str| self.games.iter().find(|g| g.desc.id == id).map(|g| g.desc.name.clone()).unwrap_or_else(|| "Warpzone".into());
            let mut pick = target.clone();
            egui::ComboBox::from_id_salt("feedbackgame").selected_text(name(&target)).width(170.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, FEEDBACK_WARPZONE.to_string(), t("lc-feedback-warpzone"));
                for g in self.games.iter().filter(|g| !g.desc.hidden) {
                    ui.selectable_value(&mut pick, g.desc.id.clone(), &g.desc.name);
                }
            });
            if pick != target {
                self.feedback_game = Some(pick);
            }
            ui.selectable_value(&mut self.feedback_idea, false, t("lc-feedback-problem"));
            ui.selectable_value(&mut self.feedback_idea, true, t("lc-feedback-idea"));
            let send_w = 70.0;
            // Log lines go only with a problem about a game.
            let about_game = self.feedback_target() != FEEDBACK_WARPZONE;
            let hint = if self.feedback_idea {
                t("lc-feedback-hint-idea")
            } else if about_game {
                t("lc-feedback-hint-bar")
            } else {
                t("lc-feedback-hint-tab")
            };
            let edit = ui.add(egui::TextEdit::singleline(&mut self.feedback_text).hint_text(hint).desired_width((ui.available_width() - send_w).max(120.0)));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can = !self.feedback_text.trim().is_empty();
            if (ui.add_enabled(can, egui::Button::new(t("lc-send"))).clicked() || enter) && can {
                self.send_feedback();
            }
        });
    }

    /// The feedback box as a tab (controller mode): the same, roomier.
    fn feedback_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("lc-tab-feedback"));
        ui.label(RichText::new(t("lc-feedback-about")).color(MUTED));
        ui.add_space(6.0);
        let target = self.feedback_target();
        let name = |id: &str| self.games.iter().find(|g| g.desc.id == id).map(|g| g.desc.name.clone()).unwrap_or_else(|| "Warpzone".into());
        let mut pick = target.clone();
        ui.horizontal(|ui| {
            ui.label(t("lc-feedback-subject"));
            egui::ComboBox::from_id_salt("feedbackgame-tab").selected_text(name(&target)).width(260.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, FEEDBACK_WARPZONE.to_string(), t("lc-feedback-warpzone"));
                for g in self.games.iter().filter(|g| !g.desc.hidden) {
                    ui.selectable_value(&mut pick, g.desc.id.clone(), &g.desc.name);
                }
            });
            ui.add_space(12.0);
            ui.selectable_value(&mut self.feedback_idea, false, t("lc-feedback-problem"));
            ui.selectable_value(&mut self.feedback_idea, true, t("lc-feedback-idea"));
        });
        if pick != target {
            self.feedback_game = Some(pick);
        }
        let hint = if self.feedback_idea { t("lc-feedback-hint-idea") } else { t("lc-feedback-hint-tab") };
        ui.add(egui::TextEdit::multiline(&mut self.feedback_text).hint_text(hint).desired_rows(5).desired_width(f32::INFINITY));
        keyboard_hint(ui);
        let can = !self.feedback_text.trim().is_empty();
        if ui.add_enabled(can, egui::Button::new(RichText::new(t("lc-send")).size(16.0))).clicked() && can {
            self.send_feedback();
        }
    }

    /// A build on its way, whichever page the player went to meanwhile.
    fn fetch_bar(&mut self, ctx: &egui::Context) {
        let Some(f) = self.fetching.clone() else { return };
        ctx.request_repaint_after(Duration::from_millis(200));
        egui::Area::new(egui::Id::unique("fetching")).anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0)).show(ctx, |ui| {
            Frame::new().fill(PANEL).stroke(Stroke::new(1.0, ACCENT)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(360.0);
                ui.label(tr!("lc-build-fetching", game = f.game, version = f.version));
                if f.total > 0 {
                    ui.add(egui::ProgressBar::new(f.done as f32 / f.total as f32).show_percentage());
                    ui.label(RichText::new(format!("{} / {}", mb(f.done), mb(f.total))).color(MUTED).size(13.0));
                } else if f.done > 0 {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(mb(f.done)).color(MUTED).size(13.0));
                    });
                } else {
                    ui.spinner();
                }
            });
        });
    }

    /// RT on the controller: quit Warpzone (asks first).
    fn quit_modal(&mut self, ctx: &egui::Context) {
        // A quits and B stays, whichever button the D-pad is on (Escape
        // closes the dialog, see `should_close` below).
        // With a controller A only presses the focused button (Stay comes first and has the
        // focus): quitting takes RT again, so a quick double press of A never closes Warpzone.
        let pad = self.pad.active();
        let mut answer = if pad {
            self.pad.take(Btn::Rt).then_some(true)
        } else {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)).then_some(true)
        };
        let resp = egui::Modal::new(egui::Id::unique("quit")).backdrop_color(Color32::from_black_alpha(170)).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(t("lc-quit-title")).font(display(22.0)).color(Color32::WHITE));
            ui.label(RichText::new(t("lc-quit-about")).color(MUTED).size(13.5));
            ui.add_space(4.0);
            if self.settings.background == Some(true) {
                ui.label(RichText::new(t("lc-quit-background")).color(MUTED));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // The row as high as the buttons from the start: else the first
                // glyph is centred on the still lower row and sits too high.
                ui.set_min_height(40.0);
                if pad {
                    crate::pad::glyph(ui, Glyph::B, 22.0);
                    let stay = ui.add(egui::Button::new(RichText::new(t("lc-quit-stay")).size(16.0)).min_size(Vec2::new(140.0, 40.0)));
                    if ui.ctx().memory(|m| m.focused().is_none()) {
                        stay.request_focus();
                    }
                    if stay.clicked() {
                        answer = Some(false);
                    }
                    ui.add_space(10.0);
                    crate::pad::glyph(ui, Glyph::Rt, 22.0);
                    if ui.add(egui::Button::new(RichText::new(t("lc-quit")).size(16.0)).min_size(Vec2::new(140.0, 40.0))).clicked() {
                        answer = Some(true);
                    }
                    return;
                }
                // The same order as with a controller: Stay, then Quit (Enter quits).
                if ui.add(egui::Button::new(RichText::new(t("lc-quit-stay")).size(16.0)).min_size(Vec2::new(140.0, 40.0))).clicked() {
                    answer = Some(false);
                }
                ui.add_space(10.0);
                if ui.add(egui::Button::new(RichText::new(t("lc-quit")).size(16.0)).min_size(Vec2::new(140.0, 40.0))).clicked() {
                    answer = Some(true);
                }
            });
        });
        if resp.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                self.quit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(false) => self.confirm_quit = false,
            None => {}
        }
    }

    /// Move the focus with this frame's D-pad presses, within `scope` (the
    /// page or the dialog on top). Nothing there focused yet: a page picks
    /// its natural first control next frame (`wants_focus`), else the
    /// top-left one; a dialog starts at its top-left one at once.
    fn navigate(&mut self, ctx: &egui::Context, scope: &[crate::nav::Target], dialog: bool) {
        let moves = self.pad.take_moves();
        let focused = ctx.memory(|m| m.focused());
        if self.pad.wants_focus && !crate::nav::inside(scope, focused) {
            // Nobody took it this frame (a page without a natural first control).
            self.pad.wants_focus = false;
            if let Some(id) = crate::nav::first(scope) {
                ctx.memory_mut(|m| m.request_focus(id));
                ctx.request_repaint();
            }
            return;
        }
        let mut cur = focused;
        for d in moves {
            if !crate::nav::inside(scope, cur) {
                if dialog {
                    cur = crate::nav::first(scope);
                    break;
                }
                self.pad.focus_next = true;
                ctx.request_repaint();
                return;
            }
            if let Some(id) = crate::nav::step(scope, cur, d) {
                cur = Some(id);
            }
        }
        if cur != focused
            && let Some(id) = cur
        {
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        }
    }

    /// LT: load the page's data again.
    fn refresh_page(&mut self) {
        match self.tab {
            Tab::Rooms => self.load_rooms(),
            Tab::Moderation => self.load_moderation(),
            Tab::Friends => self.load_friends(),
            Tab::Achievements => self.load_achievements(),
            Tab::Replays => self.load_replays(),
            Tab::Mods | Tab::Ladder => self.refresh = true,
            _ => self.refresh_catalog(),
        }
    }

    /// Interface size: the player's choice, else the desktop's scale but
    /// never so big that the 1280×800 layout (the Steam Deck's screen) no
    /// longer fits the monitor. A Deck in desktop mode or Game Mode often
    /// reports a scale of 1.5 or more, which made everything far too big.
    /// In gamescope the window is fullscreen and the layout scales to fill it.
    fn apply_scale(&mut self, ctx: &egui::Context) {
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        let want = match self.settings.ui_scale {
            Some(s) => s.clamp(0.5, 3.0),
            None => {
                // The monitor (else the window) in screen pixels. egui gives
                // them in points at the zoom the input was gathered with: the
                // previous pass's, as a new zoom takes effect only at the next
                // pass and leaves monitor_size and inner_rect in the old one.
                // Converting with the new zoom made a Deck at 1920×1080 in
                // Game Mode jump between two sizes several times a second
                // (2026-12-09).
                let ppp = native * self.scale_input_zoom.unwrap_or_else(|| ctx.zoom_factor());
                let px = ctx.input(|i| i.viewport().monitor_size.or(i.viewport().inner_rect.map(|r| r.size()))).map(|s| s * ppp);
                match px {
                    // Fullscreen in gamescope (2026-12-05): the 1280×800 layout
                    // fills the output at whatever resolution Steam gives it.
                    Some(px) if px.x > 0.0 && px.y > 0.0 && crate::pad::gamescope() => (px.x / 1280.0).min(px.y / 800.0).clamp(0.5, 3.0),
                    Some(px) if px.x > 0.0 && px.y > 0.0 => (px.x / 1280.0).min(px.y / 800.0).clamp(1.0, native.max(1.0)).min(native),
                    _ => native,
                }
            }
        };
        let zoom = want / native;
        self.scale_input_zoom = Some(ctx.zoom_factor());
        if (ctx.zoom_factor() - zoom).abs() > 0.01 {
            ctx.set_zoom_factor(zoom);
        }
    }

    /// Games the library shows: every visible game, or with games installed
    /// (and "All games" off) only those.
    /// In the library: not hidden (by the descriptor or the player) and
    /// able to run on this platform.
    fn listed(&self, g: &GameState) -> bool {
        !g.desc.hidden && (self.show_hidden || !self.settings.hidden_games.contains(&g.desc.id)) && g.runs_here()
    }

    fn library_ids(&self) -> (Vec<String>, usize) {
        let mut visible: Vec<&GameState> = self.games.iter().filter(|g| self.listed(g)).collect();
        // By the title SteamGridDB has for the game (its own name without one).
        visible.sort_by_cached_key(|g| (g.sort_name().to_lowercase(), g.desc.id.clone()));
        let installed = visible.iter().filter(|g| g.installed.is_some()).count();
        let only_installed = installed > 0 && !self.settings.show_all_games;
        let ids = visible.iter().filter(|g| !only_installed || g.installed.is_some() || g.busy.is_some()).map(|g| g.desc.id.clone()).collect();
        (ids, installed)
    }

    /// The library's sections for `ids`: the games played last with these
    /// players, the others that fit the round, and those that do not (with
    /// the reason). Each keeps the order of `ids`, the recent ones their own.
    #[allow(clippy::type_complexity)]
    fn library_sections(&self, ids: &[String]) -> (Vec<String>, Vec<String>, Vec<(String, warpzone_kit::warp_ui::switch::Unfit)>) {
        let round = self.round();
        let mut unfit = Vec::new();
        let mut fit: Vec<String> = Vec::new();
        for id in ids {
            match self.games.iter().find(|g| &g.desc.id == id).and_then(|g| round.filters().then(|| round.unfit(id, &g.desc)).flatten()) {
                Some(why) => unfit.push((id.clone(), why)),
                None => fit.push(id.clone()),
            }
        }
        let recent: Vec<String> = self.recent_games().into_iter().filter(|r| fit.contains(r)).collect();
        fit.retain(|id| !recent.contains(id));
        (recent, fit, unfit)
    }

    /// Every game in the order the library shows it (recent, fitting, not
    /// fitting), then the ones it does not show, by name: the order updates
    /// go in.
    pub fn library_order(&self) -> Vec<String> {
        let (ids, _) = self.library_ids();
        let (recent, fit, unfit) = self.library_sections(&ids);
        let mut order: Vec<String> = recent.into_iter().chain(fit).chain(unfit.into_iter().map(|(id, _)| id)).collect();
        let mut rest: Vec<&GameState> = self.games.iter().filter(|g| !order.contains(&g.desc.id)).collect();
        rest.sort_by_cached_key(|g| (g.sort_name().to_lowercase(), g.desc.id.clone()));
        order.extend(rest.into_iter().map(|g| g.desc.id.clone()));
        order
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let (ids, installed) = self.library_ids();
        let total = self.games.iter().filter(|g| self.listed(g)).count();
        let pad = self.pad.active();
        let mut toggle = installed > 0 && self.pad.take(Btn::X);
        ui.horizontal(|ui| {
            ui.heading(t("lc-tab-library"));
            if installed > 0 {
                ui.add_space(12.0);
                // The filter: installed games only, or everything there is to install.
                // Not focusable, so the D-pad never climbs up to it (X toggles it).
                for (all, label) in [(false, tr!("lc-filter-installed", count = installed)), (true, tr!("lc-filter-all", count = total))] {
                    let sel = self.settings.show_all_games == all;
                    let b = egui::Button::selectable(sel, RichText::new(label).size(15.0)).corner_radius(CornerRadius::same(8)).sense(egui::Sense::CLICK);
                    if ui.add(b).clicked() && !sel {
                        toggle = true;
                    }
                }
                if pad {
                    crate::pad::glyph(ui, Glyph::X, 20.0);
                }
            }
            let hidden = self.games.iter().filter(|g| g.runs_here() && self.settings.hidden_games.contains(&g.desc.id)).count();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if hidden > 0 {
                    ui.checkbox(&mut self.show_hidden, tr!("lc-show-hidden", count = hidden));
                }
                if pad {
                    crate::pad::glyph(ui, Glyph::Lt, 20.0);
                }
                // LT refreshes: the D-pad does not go up here either.
                if ui.add(egui::Button::new(t("lc-refresh")).sense(egui::Sense::CLICK)).clicked() {
                    self.refresh_catalog();
                }
            });
        });
        if toggle {
            self.settings.show_all_games = !self.settings.show_all_games;
            self.settings.save();
        }
        ui.add_space(6.0);
        if self.games.is_empty() {
            ui.label(RichText::new(if self.online == Some(false) { t("lc-library-unreachable") } else { t("lc-library-loading") }).color(MUTED));
        }
        // Portrait tiles, about 170 px wide, but never so tall that two rows
        // do not fit without scrolling (the Steam Deck's 1280×800 screen).
        let gap = 14.0;
        let avail = ui.available_width() - 16.0;
        let fit_w = (((ui.available_height() - gap * 2.0 - 4.0) / 2.0) / 1.5).max(70.0);
        let cols = ((avail + gap) / (172.0_f32.min(fit_w) + gap)).floor().max(1.0) as usize;
        let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).min(fit_w);
        let h = w * 1.5;
        let more = total - ids.len();
        // A controller came in with nothing focused: start at the game we came
        // back from, else the first one shown (picked below, once the party's
        // sections have put the list in order).
        let focus = if self.pad.wants_focus || self.focus_tile.is_some() {
            self.pad.wants_focus = false;
            Some(self.focus_tile.take().filter(|t| ids.contains(t)))
        } else {
            None
        };
        // The party's list (2026-11-17, like the warp menu's switch list):
        // the games played last with exactly these players first, then the
        // ones they can play together, the others folded away with the reason.
        let round = self.round();
        let (recent, fit, unfit) = self.library_sections(&ids);
        let names = round.total();
        let mut sections: Vec<(Option<String>, Vec<Option<String>>)> = Vec::new();
        if !recent.is_empty() {
            let head = if names > 1 { t("lc-library-recent-party") } else { t("lc-library-recent") };
            sections.push((Some(head), recent.iter().cloned().map(Some).collect()));
        }
        let mut rest: Vec<Option<String>> = fit.iter().cloned().map(Some).collect();
        if more > 0 {
            rest.push(None);
        }
        let rest_head = if round.filters() {
            Some(tr!("lc-library-party-fit", count = names))
        } else if !recent.is_empty() {
            Some(t("lc-library-others"))
        } else {
            None
        };
        sections.push((rest_head, rest));
        let unfit_ids: Vec<String> = unfit.iter().map(|(id, _)| id.clone()).collect();
        // The first game shown, not the catalogue's first: with a party the
        // recent and fitting games come first (2026-11-20).
        let focus: Option<String> = focus.and_then(|tile| {
            tile.or_else(|| sections.iter().flat_map(|(_, cells)| cells.iter().flatten()).next().cloned())
                .or_else(|| unfit_ids.first().filter(|_| self.show_unfit).cloned())
        });
        // The filter changed (installed only ⇄ all): back to the top, or a list
        // that got much shorter showed only the empty space below its end
        // (2026-11-19).
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if toggle {
            area = area.vertical_scroll_offset(0.0);
        }
        crate::nav::scroll(ui, area, |ui| {
            ui.add_space(2.0);
            let grid = |app: &mut App, ui: &mut egui::Ui, cells: &[Option<String>], reasons: &[(String, warpzone_kit::warp_ui::switch::Unfit)]| {
                for row in cells.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        ui.add_space(2.0);
                        ui.spacing_mut().item_spacing.x = gap;
                        for c in row {
                            match c {
                                Some(id) => {
                                    let at = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(w, h));
                                    app.tile(ui, id, Vec2::new(w, h), focus.as_ref() == Some(id));
                                    if let Some((_, why)) = reasons.iter().find(|(x, _)| x == id) {
                                        // Not for this round: dimmed, with the reason, still reachable.
                                        let p = ui.painter_at(at);
                                        p.rect_filled(at, CornerRadius::same(12), Color32::from_black_alpha(130));
                                        let band =
                                            egui::Rect::from_min_max(egui::pos2(at.left(), at.center().y - 18.0), egui::pos2(at.right(), at.center().y + 18.0));
                                        p.rect_filled(band, CornerRadius::ZERO, Color32::from_black_alpha(200));
                                        p.text(band.center(), egui::Align2::CENTER_CENTER, why.text(), egui::FontId::proportional(13.0), WARN);
                                    }
                                }
                                None => {
                                    // "+ N more": the way to the games that are not installed yet.
                                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());
                                    // Hover lightens it; only the controller's focus draws a ring (cyan, as everywhere).
                                    let fill = if resp.hovered() && !app.pad.pointer_hidden { Color32::from_rgb(32, 30, 56) } else { PANEL };
                                    let stroke = if focused(&resp) { Stroke::new(3.0, ACCENT2) } else { Stroke::new(1.0, LINE) };
                                    ui.painter().rect(r, CornerRadius::same(12), fill, stroke, egui::StrokeKind::Inside);
                                    ui.painter().text(r.center() - Vec2::new(0.0, 14.0), egui::Align2::CENTER_CENTER, "+", display(44.0), MUTED);
                                    ui.painter().text(
                                        r.center() + Vec2::new(0.0, 26.0),
                                        egui::Align2::CENTER_CENTER,
                                        tr!("lc-more-to-install", count = more),
                                        egui::FontId::proportional(14.0),
                                        MUTED,
                                    );
                                    if resp.clicked() {
                                        app.settings.show_all_games = true;
                                        app.settings.save();
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            };
            for (i, (head, cells)) in sections.iter().enumerate() {
                // The first section from the very top (the space above it too).
                let top = if i == 0 { ui.min_rect().top() } else { ui.cursor().top() };
                if let Some(head) = head {
                    ui.label(RichText::new(head).color(MUTED).size(14.0).strong());
                    ui.add_space(4.0);
                }
                let first_row_bottom = ui.cursor().top() + h + 2.0;
                grid(self, ui, cells, &[]);
                // Up to a section's first row: its heading comes into view too.
                crate::nav::reveal_with_heading(ui, egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=first_row_bottom));
            }
            if !unfit.is_empty() {
                let label = tr!("lc-library-unfit", count = unfit.len());
                let arrow = if self.show_unfit { "−" } else { "+" };
                if ui.add(egui::Button::new(RichText::new(format!("{arrow} {label}")).color(MUTED).size(14.0)).frame(false)).clicked() {
                    self.show_unfit = !self.show_unfit;
                }
                ui.add_space(4.0);
                if self.show_unfit {
                    let cells: Vec<Option<String>> = unfit_ids.iter().cloned().map(Some).collect();
                    grid(self, ui, &cells, &unfit);
                }
            }
            // What the tiles' icons mean, once, under them.
            if !self.games.is_empty() {
                ui.label(RichText::new(t("lc-library-legend")).color(MUTED).size(13.0));
            }
        });
    }

    /// One library tile: the game's portrait art and, over it, icons for what
    /// it offers (players on one screen, online, mods, ladder) and its state.
    fn tile(&mut self, ui: &mut egui::Ui, id: &str, size: Vec2, focus: bool) {
        let Some(gi) = self.games.iter().position(|g| g.desc.id == id) else { return };
        let primary = self.primary(&self.games[gi]);
        let play_now = self.offers_play_now(&self.games[gi]);
        let installed_version = self.games[gi].installed.as_ref().map(|i| i.version.clone()).unwrap_or_default();
        let hidden = self.settings.hidden_games.contains(&id.to_string());
        let mut open = false;
        let mut act: Option<&str> = None;
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if focus {
            resp.request_focus();
        }
        let g = &self.games[gi];
        let hl = resp.hovered() || resp.contains_pointer() || focused(&resp);
        let p = ui.painter_at(rect.expand(4.0));
        let round = CornerRadius::same(12);
        match &g.portrait {
            Some(t) => {
                egui::Image::new(t).corner_radius(round).paint_at(ui, rect);
            }
            None => {
                p.rect_filled(rect, round, Color32::from_rgb(30, 30, 52));
                p.text(rect.center(), egui::Align2::CENTER_CENTER, &g.desc.name, egui::FontId::proportional(15.0), MUTED);
            }
        }
        // Shade under the icons so they read on any artwork. Painted like the
        // artwork (an image with the same round corners), so its edges get the
        // same anti-aliasing: a plain mesh left the artwork's soft bottom edge
        // uncovered, a bright line under the shade.
        // Unsupported baseline features: badges at the right of the bottom
        // edge, a second row above when the capability icons need the room.
        let missing = features::missing(&g.desc);
        let caps_w = tile_caps_width(&g.desc);
        let (bs, bgap) = (18.0, 3.0);
        let fit = |w: f32| ((w + bgap) / (bs + bgap)).floor().max(0.0) as usize;
        let beside = fit(rect.width() - 18.0 - caps_w - 6.0).min(missing.len());
        let rows = if missing.len() > beside { 2 } else { 1 };
        let band = if rows == 2 { 60.0 } else { 40.0 };
        let shade = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - band), rect.max);
        egui::Image::new(&shade_texture(ui.ctx()))
            .uv(egui::Rect::from_min_max(egui::pos2(0.0, 0.25), egui::pos2(1.0, 0.75)))
            .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 })
            .paint_at(ui, shade);
        let c = g.desc.capabilities();
        let mut x = rect.left() + 9.0;
        let y = rect.bottom() - 15.0;
        let mut icon = |glyph: Cap, n: Option<u32>, on: bool| {
            // Opaque: a glyph is several overlapping strokes and fills, so a
            // translucent colour darkens/brightens wherever they cross.
            let col = if on { Color32::WHITE } else { Color32::from_rgb(132, 132, 148) };
            draw_glyph(&p, egui::pos2(x + 9.0, y), glyph, col, Color32::from_rgb(16, 16, 24));
            x += 22.0;
            if let Some(n) = n {
                let r = p.text(egui::pos2(x - 2.0, y), egui::Align2::LEFT_CENTER, n.to_string(), egui::FontId::proportional(13.5), col);
                x = r.right() + 8.0;
            }
        };
        if let Some(n) = c.local_players {
            icon(Cap::Pad, Some(n), true);
        }
        if let Some(n) = c.online_players {
            icon(Cap::Globe, Some(n), c.online_now);
        }
        if c.mods {
            icon(Cap::Puzzle, None, c.mods_now);
        }
        if c.ladder {
            icon(Cap::Trophy, None, c.ladder_now);
        }
        if !missing.is_empty() {
            // Bottom row beside the icons (if they leave room), else a row of
            // its own above them; "+N" when even that is full.
            // At most three chips (two icons and "+N"): a tile is not a feature list.
            let per_row = fit(rect.width() - 18.0).min(3);
            let (first, second) = if rows == 1 { (missing.len(), 0) } else { (0, missing.len()) };
            let draw_row = |items: &[&features::Baseline], y: f32, cap: usize| {
                let over = items.len() > cap;
                let shown = if over { cap.saturating_sub(1) } else { items.len() };
                let mut x = rect.right() - 9.0;
                if over {
                    let r = egui::Rect::from_min_max(egui::pos2(x - bs - 4.0, y - bs / 2.0), egui::pos2(x, y + bs / 2.0));
                    p.rect_filled(r, CornerRadius::same(5), features::CHIP);
                    p.text(r.center(), egui::Align2::CENTER_CENTER, format!("+{}", items.len() - shown), egui::FontId::proportional(11.0), features::MISSING);
                    x = r.left() - bgap;
                }
                for f in items[..shown].iter().rev() {
                    let r = egui::Rect::from_min_size(egui::pos2(x - bs, y - bs / 2.0), Vec2::splat(bs));
                    features::badge(&p, r, f.key);
                    x -= bs + bgap;
                }
            };
            if first > 0 {
                draw_row(&missing, y, beside.clamp(1, 3));
            }
            if second > 0 {
                draw_row(&missing, y - 22.0, per_row);
            }
        }
        // ⚡ Warp, top left, for the mouse (the controller: A, then X on the game page).
        let warp_rect = egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(62.0, 22.0));
        let can_warp = g.installed.is_some() && warps(&g.desc) && matches!(primary, Primary::Play | Primary::Update);
        let warp_hit = can_warp && resp.contains_pointer() && !self.pad.pointer_hidden;
        // State, top right: update ready, running, not installed.
        let chip = match (&g.installed, &primary) {
            (_, Primary::Running) => Some((t("lc-chip-playing"), OK)),
            (_, Primary::Update) => Some((t("lc-update"), ACCENT2)),
            (None, Primary::Install) => Some((t("lc-chip-not-installed"), MUTED)),
            (_, Primary::FindData) => Some((t("lc-chip-files-needed"), WARN)),
            // Among all games, the installed ones say so too.
            (Some(_), Primary::Play) if self.settings.show_all_games => Some((t("lc-chip-installed"), OK)),
            _ => None,
        };
        if let Some((t, col)) = chip {
            let galley = p.layout_no_wrap(t, egui::FontId::proportional(12.0), col);
            let r = egui::Rect::from_min_size(egui::pos2(rect.right() - galley.size().x - 18.0, rect.top() + 8.0), galley.size() + Vec2::new(12.0, 5.0));
            p.rect_filled(r, CornerRadius::same(8), Color32::from_black_alpha(190));
            p.galley(r.min + Vec2::new(6.0, 2.5), galley, col);
        }
        if let Primary::Busy(_) = primary {
            let frac = g.progress.filter(|(_, t)| *t > 0).map(|(d, t)| d as f32 / t as f32);
            let bar = egui::Rect::from_min_max(egui::pos2(rect.left() + 8.0, rect.bottom() - 34.0), egui::pos2(rect.right() - 8.0, rect.bottom() - 29.0));
            p.rect_filled(bar, CornerRadius::same(3), Color32::from_black_alpha(160));
            let t = ui.input(|i| i.time) as f32;
            let fill = match frac {
                Some(f) => egui::Rect::from_min_max(bar.min, egui::pos2(bar.left() + bar.width() * f, bar.bottom())),
                // Unknown size: a moving stripe.
                None => {
                    let x0 = bar.left() + (t * 0.6).fract() * bar.width() * 0.75;
                    egui::Rect::from_min_max(egui::pos2(x0, bar.top()), egui::pos2(x0 + bar.width() * 0.25, bar.bottom()))
                }
            };
            p.rect_filled(fill, CornerRadius::same(3), ACCENT2);
        }
        if let Some(e) = &g.error {
            p.circle_filled(egui::pos2(rect.left() + 14.0, rect.top() + 14.0), 7.0, WARN);
            p.text(egui::pos2(rect.left() + 14.0, rect.top() + 14.0), egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(12.0), Color32::BLACK);
            let _ = e;
        }
        if hl {
            p.rect_stroke(rect.expand(2.0), CornerRadius::same(14), Stroke::new(3.0, if focused(&resp) { ACCENT2 } else { ACCENT }), egui::StrokeKind::Outside);
        }
        if hidden {
            p.rect_filled(rect, round, Color32::from_black_alpha(140));
        }
        let mut warp_clicked = false;
        if warp_hit {
            let wr = ui.interact(warp_rect, resp.id.with("warp"), egui::Sense::CLICK);
            let on = wr.hovered();
            p.rect(
                warp_rect,
                CornerRadius::same(11),
                if on { ACCENT } else { features::CHIP },
                Stroke::new(1.0, if on { Color32::WHITE } else { ACCENT }),
                egui::StrokeKind::Inside,
            );
            features::icon(&p, warp_rect.left_center() + Vec2::new(12.0, 0.0), 13.0, "warp", WARP, if on { ACCENT } else { features::CHIP });
            p.text(warp_rect.left_center() + Vec2::new(22.0, 0.0), egui::Align2::LEFT_CENTER, t("lc-warp"), egui::FontId::proportional(13.0), Color32::WHITE);
            warp_clicked = wr.on_hover_text(t("lc-warp-tile-tip")).clicked();
        }
        // When choosing the tile starts the game, an "i" beside it opens the page.
        let mut info_clicked = false;
        if self.settings.tile_action != TileAction::Details && resp.contains_pointer() && !self.pad.pointer_hidden {
            let x = if warp_hit { warp_rect.right() + 6.0 } else { rect.left() + 8.0 };
            let ir = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 8.0), Vec2::splat(22.0));
            let r = ui.interact(ir, resp.id.with("info"), egui::Sense::CLICK);
            let on = r.hovered();
            p.circle(ir.center(), 11.0, if on { ACCENT } else { features::CHIP }, Stroke::new(1.0, if on { Color32::WHITE } else { ACCENT }));
            p.text(ir.center(), egui::Align2::CENTER_CENTER, "i", egui::FontId::proportional(14.0), Color32::WHITE);
            info_clicked = r.on_hover_text(t("lc-open-game-page")).clicked();
        }
        if focused(&resp) {
            self.focused_game = Some(g.desc.id.clone());
        }
        // The focused tile says which game it is; what it lacks only its
        // page says (2026-11-22: the badges stay, the text went).
        if focused(&resp) && (self.pad.pointer_hidden || self.pad.active()) {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = rect.width() - 24.0;
            job.append(&g.desc.name, 0.0, egui::TextFormat { color: Color32::WHITE, font_id: egui::FontId::proportional(14.0), ..Default::default() });
            let galley = p.layout_job(job);
            let top = rect.bottom() - band - galley.size().y - 14.0;
            let r = egui::Rect::from_min_size(egui::pos2(rect.left() + 6.0, top), Vec2::new(rect.width() - 12.0, galley.size().y + 10.0));
            p.rect_filled(r, CornerRadius::same(8), features::CHIP);
            p.galley(r.min + Vec2::new(6.0, 5.0), galley, Color32::WHITE);
        }
        let name = g.desc.name.clone();
        let tip = match (&g.error, &primary) {
            (Some(e), _) => format!("{name}\n{e}"),
            (_, Primary::Busy(b)) => format!("{name}\n{b}"),
            _ => match &g.installed {
                Some(i) => tr!("lc-tile-installed", game = name, version = i.version),
                None => name.clone(),
            },
        };
        let resp = resp.on_hover_text(tip);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let chosen = match self.settings.tile_action {
            TileAction::Details => None,
            TileAction::Warp if can_warp => Some("warp"),
            // Play on a tile starts with the menus, also when Play warps by
            // default (2026-11-30): ⚡ Warp is the tile choice for that.
            TileAction::Play if self.warps_by_default(&g.desc) => matches!(primary, Primary::Play | Primary::Update).then_some("play-menus"),
            TileAction::Play | TileAction::Warp => matches!(primary, Primary::Play | Primary::Update).then_some("play"),
        };
        if warp_clicked {
            act = Some("warp");
        } else if info_clicked {
            open = true;
        } else if resp.clicked() {
            match chosen {
                Some(a) => act = Some(a),
                None => open = true,
            }
        }
        if focused(&resp) {
            if self.pad.take(Btn::Y) {
                act = Some(if self.settings.tile_action != TileAction::Details {
                    // A starts the game: Y is the way to its page.
                    "open"
                } else {
                    match primary {
                        Primary::Play => "play",
                        Primary::Install | Primary::Update => "install",
                        _ => "open",
                    }
                });
            }
            if self.pad.take(Btn::Start) {
                act = Some("art");
            }
        }
        resp.context_menu(|ui| {
            let label = match primary {
                Primary::Play => Some((t("lc-play"), "play")),
                Primary::Install => Some((t("lc-install"), "install")),
                Primary::Update => Some((t("lc-update"), "install")),
                _ => None,
            };
            let warp_default = can_warp && self.common.warp_by_default;
            if let Some((l, what)) = label
                && !(warp_default && what == "play")
                && ui.button(l).clicked()
            {
                act = Some(what);
            }
            if can_warp && ui.button(t("lc-warp")).clicked() {
                act = Some("warp");
            }
            if warp_default && matches!(primary, Primary::Play) && ui.button(t("lc-play-menus")).clicked() {
                act = Some("play-menus");
            }
            if matches!(primary, Primary::Play)
                && self.games.iter().any(|g| g.desc.id == id && features::has_vanilla(&g.desc))
                && ui.button(t("lc-play-vanilla")).clicked()
            {
                act = Some("play-vanilla");
            }
            if play_now && ui.button(t("lc-play-now")).on_hover_text(tr!("lc-play-now-tip", version = installed_version.as_str())).clicked() {
                act = Some("play-now");
            }
            if ui.button(t("lc-open-game-page")).clicked() {
                open = true;
            }
            if ui.button(t("lc-change-artwork")).clicked() {
                act = Some("art");
            }
            if ui.button(if hidden { t("lc-show-in-library") } else { t("lc-hide-from-library") }).clicked() {
                act = Some("hide");
            }
        });
        if open || act == Some("open") {
            self.page = Some(id.to_string());
            self.pad.focus_next = self.pad.active();
        }
        match act {
            Some("play") => self.play(id),
            Some("play-menus") => self.play_menus(id),
            Some("play-vanilla") => self.play_vanilla(id),
            Some("play-now") => self.play_now(id),
            Some("warp") => self.warp(id),
            Some("install") => self.install(id, false),
            Some("art") => self.open_picker(id),
            Some("hide") => {
                if hidden {
                    self.settings.hidden_games.retain(|g| g != id);
                } else {
                    self.settings.hidden_games.push(id.to_string());
                    self.toast(t("lc-hidden-toast"));
                }
                self.settings.save();
            }
            _ => {}
        }
    }

    /// Remember an extra folder to search for game files and search again.
    fn add_data_folder(&mut self, id: &str, f: String) {
        if !f.is_empty() && !self.settings.data_folders.contains(&f) {
            self.settings.data_folders.push(f);
            self.settings.save();
        }
        self.scan_data(id);
    }

    fn game_page(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(gi) = self.games.iter().position(|g| g.desc.id == id) else {
            self.page = None;
            return;
        };
        // What the page shows of the server is fetched when it comes up.
        if self.page_loaded.as_deref() != Some(id) {
            self.page_loaded = Some(id.to_string());
            self.load_rooms();
            self.load_achievements();
        }
        if self.games[gi].data.as_ref().is_some_and(|d| d.iter().any(|s| !s.present)) {
            self.poll_offers(id);
        }
        let back = ui
            .horizontal(|ui| {
                let b = ui.button(format!("< {}", t("lc-tab-library")));
                if self.pad.active() {
                    crate::pad::glyph(ui, Glyph::B, 20.0);
                }
                b.clicked()
            })
            .inner;
        if back || (self.picker.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.page = None;
            self.page_loaded = None;
            if self.pad.active() {
                self.focus_tile = Some(id.to_string());
            }
            return;
        }
        let primary = self.primary(&self.games[gi]);
        let mut act: Option<String> = None;
        let focus_primary = std::mem::take(&mut self.pad.wants_focus);
        if self.pad.take(Btn::Start) {
            act = Some("art".into());
        }
        let can_warp = self.games[gi].installed.is_some() && warps(&self.games[gi].desc) && matches!(primary, Primary::Play | Primary::Update);
        // Starting in warp mode by default: the big button warps, the second one starts with the menus.
        let warp_default = can_warp && self.common.warp_by_default;
        if self.pad.take(Btn::X) && can_warp {
            act = Some(if warp_default { "play-menus" } else { "warp" }.into());
        }
        let pad = self.pad.active();
        let play_now = self.offers_play_now(&self.games[gi]);
        let installed_version = self.games[gi].installed.as_ref().map(|i| i.version.clone()).unwrap_or_default();
        let mut achievements: Option<GameDescriptor> = None;
        // Set when the big button took the D-pad's first focus. A game without
        // one (its files are needed first, unavailable, busy) hands the focus
        // back to `navigate`, which then picks the page's first control —
        // else every D-pad press asked again and the focus never came.
        let mut primary_focused = false;
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            let g = &self.games[gi];
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(portrait) = &g.portrait {
                    let r = ui.add(
                        // Clickable but never the D-pad's stop: "Change artwork…" below is.
                        egui::Image::new(portrait).fit_to_exact_size(Vec2::new(150.0, 225.0)).corner_radius(CornerRadius::same(12)).sense(egui::Sense::CLICK),
                    );
                    if r.on_hover_text(t("lc-change-artwork-tip")).clicked() {
                        act = Some("art".into());
                    }
                    ui.add_space(8.0);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(&g.desc.name).font(display(32.0)).color(Color32::WHITE));
                    if let Some(p) = &g.desc.plays {
                        ui.label(RichText::new(tr!("lc-plays", what = p)).color(MUTED).size(13.5));
                    }
                    ui.label(RichText::new(crate::tr::text(&g.desc.tagline)).color(MUTED));
                    ui.horizontal_wrapped(|ui| {
                        if let Some(s) = &g.desc.status {
                            badge(ui, s, WARN);
                        }
                        if g.desc.tier >= 2 {
                            for f in g.desc.features() {
                                badge(ui, &feature_word(f), OK);
                            }
                        } else if g.desc.tier0.is_some() {
                            badge(ui, &t("lc-badge-lobby"), OK);
                        } else {
                            badge(ui, &t("lc-badge-support-coming"), MUTED);
                        }
                    });
                    capability_row(ui, &g.desc);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(t("lc-change-artwork")).clicked() {
                            act = Some("art".into());
                        }
                        if self.pad.active() {
                            crate::pad::glyph(ui, Glyph::Menu, 20.0);
                        }
                    });
                    // The main action right under the title, where the eye already is.
                    ui.add_space(8.0);
                    let mut warp_clicked = false;
                    let mut menus_clicked = false;
                    let mut warp_focused = false;
                    let mut big = |ui: &mut egui::Ui, text: &str, what: &str| {
                        let r = primary_button(ui, text, true);
                        if focus_primary {
                            r.request_focus();
                            primary_focused = true;
                        }
                        if r.clicked() {
                            act = Some(what.into());
                        }
                    };
                    let mut vanilla_clicked = false;
                    let mut now_clicked = false;
                    let now_button = |ui: &mut egui::Ui| {
                        ui.add_space(6.0);
                        let b = egui::Button::new(RichText::new(t("lc-play-now")).size(15.0)).min_size(Vec2::new(100.0, 44.0));
                        ui.add(b).on_hover_text(tr!("lc-play-now-tip", version = installed_version.as_str())).clicked()
                    };
                    ui.horizontal(|ui| {
                        match &primary {
                            Primary::Play | Primary::Update if can_warp => {
                                if matches!(primary, Primary::Play) {
                                    if warp_default {
                                        let r = warp_button(ui, true);
                                        if focus_primary {
                                            r.request_focus();
                                            warp_focused = true;
                                        }
                                        warp_clicked |= r.clicked();
                                    } else {
                                        big(ui, &t("lc-play"), "play");
                                    }
                                } else {
                                    big(ui, &t("lc-update"), "install");
                                    now_clicked |= play_now && now_button(ui);
                                }
                                ui.add_space(6.0);
                                if warp_default {
                                    let b = egui::Button::new(RichText::new(t("lc-play-menus")).size(15.0)).min_size(Vec2::new(100.0, 44.0));
                                    menus_clicked = ui.add(b).on_hover_text(t("lc-play-menus-tip")).clicked();
                                } else {
                                    warp_clicked = warp_button(ui, true).clicked();
                                }
                                // X belongs to the button it follows.
                                if pad {
                                    crate::pad::glyph(ui, Glyph::X, 24.0);
                                }
                            }
                            Primary::Play => big(ui, &t("lc-play"), "play"),
                            Primary::Install => {
                                let size =
                                    g.release.as_ref().and_then(|r| install::asset_for(r, install::platform())).map(|a| mb(a.1.size)).unwrap_or_default();
                                big(ui, &tr!("lc-install-size", size = size), "install");
                            }
                            Primary::Update => {
                                big(ui, &t("lc-update"), "install");
                                now_clicked |= play_now && now_button(ui);
                            }
                            Primary::Busy(b) => {
                                // Updating (or queued for it): the installed version can still start.
                                if play_now {
                                    big(ui, &t("lc-play-now"), "play-now");
                                    ui.add_space(10.0);
                                }
                                ui.vertical(|ui| {
                                    ui.label(b);
                                    if let Some((d, t)) = g.progress
                                        && t > 0
                                    {
                                        ui.add(egui::ProgressBar::new(d as f32 / t as f32).desired_width(220.0).show_percentage());
                                    }
                                });
                            }
                            Primary::FindData => {
                                // The Install button where it always is, greyed, with its reason under it.
                                ui.vertical(|ui| {
                                    let size =
                                        g.release.as_ref().and_then(|r| install::asset_for(r, install::platform())).map(|a| mb(a.1.size)).unwrap_or_default();
                                    // Flat grey: plainly not a button to press yet.
                                    let flat = egui::Button::new(RichText::new(tr!("lc-install-size", size = size)).size(18.0).color(Color32::from_gray(120)))
                                        .fill(Color32::from_rgb(34, 34, 48))
                                        .corner_radius(CornerRadius::same(10))
                                        .min_size(Vec2::new(180.0, 44.0));
                                    ui.add_enabled(false, flat);
                                    ui.label(RichText::new(t("lc-files-needed-first")).color(WARN).size(13.5));
                                });
                            }
                            Primary::Running => {
                                ui.add_enabled(false, egui::Button::new(RichText::new(t("lc-running")).size(18.0)).min_size(Vec2::new(180.0, 44.0)));
                            }
                            Primary::Unavailable(s) => {
                                ui.label(RichText::new(s).color(MUTED));
                            }
                        }
                        // Vanilla mode (2026-11-19): the original's look, nothing Warpzone adds.
                        if matches!(primary, Primary::Play) && features::has_vanilla(&g.desc) {
                            ui.add_space(6.0);
                            let b = egui::Button::new(RichText::new(t("lc-play-vanilla")).size(15.0)).min_size(Vec2::new(100.0, 44.0));
                            vanilla_clicked = ui.add(b).on_hover_text(t("lc-play-vanilla-tip")).clicked();
                        }
                    });
                    if warp_clicked {
                        act = Some("warp".into());
                    }
                    if vanilla_clicked {
                        act = Some("play-vanilla".into());
                    }
                    if menus_clicked {
                        act = Some("play-menus".into());
                    }
                    if now_clicked {
                        act = Some("play-now".into());
                    }
                    primary_focused |= warp_focused;
                });
            });
            if let Some(e) = &g.error {
                ui.label(RichText::new(e).color(WARN));
            }
            ui.add_space(8.0);
            // Game data.
            if let Some(scans) = &g.data {
                for (si, s) in scans.iter().enumerate() {
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(crate::tr::text(&s.req.label)).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if s.present {
                                    ui.label(RichText::new(t("lc-data-in-place")).color(OK));
                                } else if s.chosen.is_some() {
                                    ui.label(RichText::new(t("lc-data-found")).color(OK));
                                } else if s.needs_fetch() {
                                    ui.label(RichText::new(t("lc-data-free")).color(OK));
                                } else if s.req.optional {
                                    ui.label(RichText::new(t("lc-data-optional")).color(MUTED));
                                } else {
                                    ui.label(RichText::new(t("lc-data-needed")).color(WARN));
                                }
                            });
                        });
                        if let Some(d) = &s.req.description {
                            ui.label(RichText::new(crate::tr::text(d)).color(MUTED).size(13.5));
                        }
                        for (f, c) in &s.found {
                            ui.horizontal(|ui| {
                                let chosen = s.chosen.as_ref() == Some(&f.path);
                                let (txt, col) = match c {
                                    Check::Verified(l) => (tr!("lc-data-verified", version = l), OK),
                                    Check::Unsupported(l) => (tr!("lc-data-not-usable", version = l), WARN),
                                    Check::Unknown => (t("lc-data-unknown"), WARN),
                                    Check::Unchecked => (String::new(), MUTED),
                                };
                                if ui.radio(chosen, format!("{}  ({})", tilde(&f.path), f.source)).clicked() && !matches!(c, Check::Unsupported(_)) {
                                    act = Some(format!("choose:{si}:{}", f.path.display()));
                                }
                                if !txt.is_empty() {
                                    ui.label(RichText::new(txt).color(col).size(13.0));
                                }
                            });
                        }
                        if s.needs_fetch()
                            && let Some(f) = s.req.fetch.first()
                        {
                            ui.label(
                                RichText::new(tr!("lc-data-will-fetch", size = mb(f.size), source = f.label, license = f.license)).color(MUTED).size(13.5),
                            );
                        } else if !s.present && s.found.is_empty() {
                            ui.label(RichText::new(t("lc-data-not-found")).color(MUTED).size(13.5));
                        }
                        if let Some((offer, st)) = self.transfers.sending(&g.desc.id, &s.req.id) {
                            ui.label(RichText::new(crate::transfers::offer_line(&g.desc.name, &offer.device, &st)).color(ACCENT2).size(13.5));
                        } else if self.transfers.preparing(&g.desc.id, &s.req.id) {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(t("lc-data-preparing")).color(MUTED).size(13.5));
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            if !s.present && s.chosen.is_none() && g.busy.is_none() {
                                for (oi, o) in self.transfers.offers_for(&g.desc.id, &s.req.id).iter().enumerate() {
                                    if ui
                                        .button(RichText::new(tr!("lc-data-get", device = o.device, size = mb(o.size))).color(ACCENT2))
                                        .on_hover_text(t("lc-data-get-tip"))
                                        .clicked()
                                    {
                                        act = Some(format!("get:{si}:{oi}"));
                                    }
                                }
                            }
                            if s.chosen.is_some() && self.account.is_some() {
                                if self.transfers.sending(&g.desc.id, &s.req.id).is_some() {
                                    if ui.button(t("lc-data-offer-stop")).clicked() {
                                        act = Some(format!("stopsend:{si}"));
                                    }
                                } else if !self.transfers.preparing(&g.desc.id, &s.req.id)
                                    && ui.button(t("lc-data-send")).on_hover_text(t("lc-data-send-tip")).clicked()
                                {
                                    act = Some(format!("send:{si}"));
                                }
                            }
                            let again = ui.button(t("lc-data-search-again"));
                            // No Install yet because files are missing: the controller starts on finding them.
                            if focus_primary && !primary_focused && matches!(primary, Primary::FindData) {
                                again.request_focus();
                                primary_focused = true;
                            }
                            if again.clicked() {
                                act = Some("rescan".into());
                            }
                            if s.needs_fetch() && g.busy.is_none() && ui.button(t("lc-data-download-now")).clicked() {
                                act = Some("fetch".into());
                            }
                            for l in &s.req.free {
                                if ui.button(tr!("lc-data-free-link", label = l.label)).clicked() {
                                    system::open(&l.url);
                                }
                            }
                            for l in &s.req.buy {
                                if ui.button(tr!("lc-data-buy-link", label = l.label)).clicked() {
                                    system::open(&l.url);
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
                // Only while something is still missing, optional blocks too
                // (2026-12-25): found files need no other folder.
                if g.data_missing() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("lc-data-elsewhere")).color(MUTED).size(13.5));
                        if ui.button(t("lc-data-browse")).on_hover_text(t("lc-data-browse-tip")).clicked() {
                            act = Some("browse".into());
                        }
                        ui.label(RichText::new(t("lc-data-or-type")).color(MUTED).size(13.5));
                        ui.add(egui::TextEdit::singleline(&mut self.data_folder_input).hint_text(t("lc-data-path-hint")).desired_width(280.0));
                        if ui.button(t("lc-data-add-search")).clicked() {
                            act = Some("addfolder".into());
                        }
                    });
                }
            }
            if !g.desc.description.is_empty() {
                ui.add_space(8.0);
                ui.label(crate::tr::text(&g.desc.description));
            }
            if let Some(r) = &g.desc.requires {
                ui.label(RichText::new(tr!("lc-needs", what = crate::tr::text(r))).color(MUTED).size(13.5));
            }
            if g.desc.features.is_some() {
                ui.add_space(10.0);
                if self.shot_features {
                    ui.scroll_to_cursor(Some(egui::Align::TOP));
                }
                App::features_card(ui, &g.desc);
            }
            // What's new.
            if !g.changelog.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(t("lc-whats-new")).font(display(20.0)).color(Color32::WHITE));
                let seen = self.settings.seen_versions.get(&g.desc.id).cloned();
                for e in g.changelog.iter().take(3) {
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if e.name.is_empty() { &e.version } else { &e.name }).strong());
                            if e.prerelease {
                                badge(ui, &t("lc-badge-preview"), WARN);
                            }
                            if seen.as_deref().is_some_and(|s| s != e.version) && g.installed.as_ref().is_some_and(|i| i.version == e.version) {
                                badge(ui, &t("lc-badge-new"), ACCENT2);
                            }
                            ui.label(RichText::new(crate::tr::date_time(&e.published)).color(MUTED).size(13.0));
                        });
                        release_notes(ui, warpzone_protocol::api::notes_in(&e.notes, &e.notes_i18n, &crate::tr::order()), 16);
                    });
                    ui.add_space(4.0);
                }
            }
            // Online.
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if std::mem::take(&mut self.scroll_to_host) {
                    ui.scroll_to_cursor(Some(egui::Align::TOP));
                }
                ui.label(RichText::new(t("lc-online-title")).font(display(20.0)).color(Color32::WHITE));
                let can_host = g.installed.is_some() && (g.desc.tier >= 2 || g.desc.tier0.is_some());
                if can_host {
                    egui::ComboBox::from_id_salt("vis").selected_text(visibility_label(self.host_visibility)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.host_visibility, Visibility::Public, visibility_label(Visibility::Public));
                        ui.selectable_value(&mut self.host_visibility, Visibility::Unlisted, visibility_label(Visibility::Unlisted));
                        // Needs a name: friends belong to an account.
                        let named = self.account.is_some();
                        let friends = ui
                            .add_enabled(named, egui::Button::selectable(self.host_visibility == Visibility::Friends, visibility_label(Visibility::Friends)))
                            .on_disabled_hover_text(t("lc-host-friends-needs-name"));
                        if friends.clicked() {
                            self.host_visibility = Visibility::Friends;
                        }
                    });
                    // A friends-only room has no code: friends join directly.
                    self.host_entry = host_entry_for(self.host_visibility, self.host_entry);
                    let friends_only = self.host_visibility == Visibility::Friends;
                    egui::ComboBox::from_id_salt("entry").selected_text(entry_label(self.host_entry, friends_only)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.host_entry, Entry::Open, entry_label(Entry::Open, friends_only));
                        if !friends_only {
                            ui.selectable_value(&mut self.host_entry, Entry::Code, entry_label(Entry::Code, false));
                        }
                        ui.selectable_value(&mut self.host_entry, Entry::Approve, entry_label(Entry::Approve, friends_only));
                    });
                    // Only a game that can stream its state, and is in the room itself, can be watched.
                    if hosts_spectators(&g.desc) {
                        egui::ComboBox::from_id_salt("spectators").selected_text(spectators_label(self.host_spectators)).show_ui(ui, |ui| {
                            for s in [Spectators::Nobody, Spectators::Friends, Spectators::Everyone] {
                                ui.selectable_value(&mut self.host_spectators, s, spectators_label(s));
                            }
                        });
                    }
                    if ui.button(t("lc-host-game")).on_hover_text(if g.desc.tier >= 2 { t("lc-host-own-screen") } else { String::new() }).clicked() {
                        act = Some("host".into());
                    }
                }
            });
            let rooms: Vec<&RoomInfo> = self.rooms.iter().filter(|r| r.game == g.desc.id).collect();
            if rooms.is_empty() {
                ui.label(RichText::new(t("lc-rooms-none-for-game")).color(MUTED));
            }
            for r in rooms {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr!("lc-room-line", name = r.name, players = r.players, max = r.max_players));
                    room_marks(ui, r);
                    if ui.button(t("lc-join")).clicked() {
                        act = Some(format!("join:{}", warpzone_core::federation::room_ref(r)));
                    }
                    if let Some(open) = self.watch_state(r, &g.desc)
                        && ui.add_enabled(open, egui::Button::new(t("lc-watch"))).on_disabled_hover_text(t("lc-watch-full")).clicked()
                    {
                        act = Some(format!("watch:{}", r.id));
                    }
                });
            }
            if !g.desc.achievements.is_empty() {
                ui.add_space(10.0);
                achievements = Some(g.desc.clone());
            }
            if let Some(d) = achievements.take() {
                self.game_achievements(ui, &d);
            }
            // Manage.
            let g = &self.games[gi];
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if steam::steam_installed() && g.installed.is_some() {
                    let name = g.desc.steam.as_ref().and_then(|s| s.name.clone()).unwrap_or(g.desc.name.clone());
                    let label = if steam::has(&name) { t("lc-steam-update") } else { t("lc-steam-add") };
                    if ui.button(label).clicked() {
                        act = Some("steam".into());
                    }
                }
                if let Some(h) = &g.desc.homepage
                    && ui.button(t("lc-project-page")).clicked()
                {
                    system::open(h);
                }
                if let Some(i) = &g.installed {
                    if ui.button(t("lc-open-folder")).clicked() {
                        system::open(&i.dir.display().to_string());
                    }
                    if ui.button(t("lc-previous-version")).clicked() {
                        act = Some("rollback".into());
                    }
                    if ui.button(t("lc-uninstall")).clicked() {
                        act = Some("uninstall".into());
                    }
                }
            });
        });
        if focus_primary && !primary_focused {
            self.pad.wants_focus = true;
        }
        let Some(a) = act else { return };
        match a.as_str() {
            "play" => self.play(id),
            "play-menus" => self.play_menus(id),
            "play-vanilla" => self.play_vanilla(id),
            "play-now" => self.play_now(id),
            "warp" => self.warp(id),
            "install" => self.install(id, false),
            "host" => self.host(id),
            "rescan" => self.scan_data(id),
            a if a.starts_with("send:") => {
                if let Ok(si) = a[5..].parse() {
                    self.send_data(id, si);
                }
            }
            a if a.starts_with("stopsend:") => {
                let data = a[9..].parse::<usize>().ok().and_then(|si| self.games[gi].data.as_ref()?.get(si).map(|s| s.req.id.clone()));
                if let Some(d) = data {
                    self.stop_sending(id, &d);
                }
            }
            a if a.starts_with("get:") => {
                let mut it = a[4..].split(':').filter_map(|x| x.parse::<usize>().ok());
                let (si, oi) = (it.next(), it.next());
                let offer = si.zip(oi).and_then(|(si, oi)| {
                    let data = self.games[gi].data.as_ref()?.get(si)?.req.id.clone();
                    self.transfers.offers_for(id, &data).get(oi).cloned()
                });
                if let Some(o) = offer {
                    self.get_data(id, o);
                }
            }
            "fetch" => self.fetch_data(id, false),
            "steam" => self.add_to_steam(Some(id.to_string())),
            "art" => self.open_picker(id),
            "addfolder" => {
                let f = self.data_folder_input.trim().to_string();
                self.data_folder_input.clear();
                self.add_data_folder(id, f);
            }
            "browse" => {
                let gid = id.to_string();
                let title = tr!("lc-data-folder-title", game = self.games[gi].desc.name);
                self.jobs.run(move || {
                    let r = system::pick_folder(&title);
                    Box::new(move |app: &mut App| match r {
                        Ok(Some(p)) => app.add_data_folder(&gid, p.display().to_string()),
                        Ok(None) => {}
                        Err(e) => {
                            log::warn!("folder dialog: {e}");
                            app.toast(t("lc-no-folder-dialog"));
                        }
                    })
                });
            }
            "rollback" => match install::rollback(id) {
                Ok(i) => {
                    self.toast(tr!("lc-back-on", version = i.version));
                    if let Some(g) = self.game(id) {
                        g.installed = Some(i);
                    }
                }
                Err(e) => self.toast(e.to_string()),
            },
            "uninstall" => {
                let _ = install::uninstall(id);
                if let Some(g) = self.game(id) {
                    g.installed = None;
                }
                self.scan_data(id);
            }
            other => {
                if let Some(rest) = other.strip_prefix("join:") {
                    // The game page's room list: the room says whether it is a lobby room.
                    let staged = self.rooms.iter().find(|x| warpzone_core::federation::room_ref(x) == rest).is_none_or(|x| x.staged);
                    self.join(id, rest, staged, None, None);
                } else if let Some(room) = other.strip_prefix("watch:").and_then(|r| self.rooms.iter().find(|x| x.id == r).cloned()) {
                    self.watch(&room);
                } else if let Some(rest) = other.strip_prefix("choose:") {
                    let mut parts = rest.splitn(2, ':');
                    let si: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                    let path = PathBuf::from(parts.next().unwrap_or(""));
                    if let Some(g) = self.game(id)
                        && let Some(d) = g.data.as_mut()
                        && let Some(s) = d.get_mut(si)
                    {
                        s.chosen = Some(path);
                    }
                }
            }
        }
    }

    fn rooms_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t("lc-rooms-title"));
            // As on every page: "Refresh [LT]", the button out of the D-pad's way.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.pad.active() {
                    crate::pad::glyph(ui, Glyph::Lt, 20.0);
                }
                if ui.add(egui::Button::new(t("lc-refresh")).sense(egui::Sense::CLICK)).clicked() {
                    self.load_rooms();
                }
                // Hosting starts on the game's page (its room settings live there).
                let hostable: Vec<(String, String)> =
                    self.games.iter().filter(|g| g.installed.is_some() && g.desc.rooms.is_some()).map(|g| (g.desc.id.clone(), g.desc.name.clone())).collect();
                if !hostable.is_empty() {
                    ui.add_space(8.0);
                    ui.menu_button(t("lc-rooms-host"), |ui| {
                        for (id, name) in &hostable {
                            if ui.button(name).clicked() {
                                self.page = Some(id.clone());
                                self.tab = Tab::Library;
                                self.scroll_to_host = true;
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("lc-rooms-join-code"));
                let r = ui.add(egui::TextEdit::singleline(&mut self.code_input).hint_text(t("lc-code-hint")).desired_width(260.0));
                if (ui.add_enabled(!self.code_input.trim().is_empty(), egui::Button::new(t("lc-join"))).clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                    && !self.code_input.trim().is_empty()
                {
                    self.join_code();
                }
                if crate::padcode::open_button(ui) {
                    self.open_pad_entry(crate::padcode::Target::Room);
                }
                if let Some(s) = &self.join_status {
                    ui.spinner();
                    ui.label(s);
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(t("lc-rooms-game"));
            let current =
                self.rooms_game.clone().and_then(|g| self.games.iter().find(|x| x.desc.id == g).map(|x| x.desc.name.clone())).unwrap_or(t("lc-all-games"));
            egui::ComboBox::from_id_salt("roomgame").selected_text(current).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.rooms_game, None, t("lc-all-games"));
                for g in &self.games {
                    ui.selectable_value(&mut self.rooms_game, Some(g.desc.id.clone()), &g.desc.name);
                }
            });
        });
        let mut join: Option<(String, String, bool)> = None;
        let mut watch: Option<RoomInfo> = None;
        let any = self.rooms.iter().any(|r| self.rooms_game.as_ref().is_none_or(|g| *g == r.game));
        let mut focus_first = any && std::mem::take(&mut self.pad.wants_focus);
        // The first room the player can join right away gets that focus (else the first one).
        let first_joinable = self
            .rooms
            .iter()
            .filter(|r| self.rooms_game.as_ref().is_none_or(|g| *g == r.game))
            .position(|r| self.games.iter().any(|g| g.desc.id == r.game && g.installed.is_some()))
            .unwrap_or(0);
        let shown: Vec<&RoomInfo> = self.rooms.iter().filter(|r| self.rooms_game.as_ref().is_none_or(|g| *g == r.game)).collect();
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            if shown.is_empty() {
                ui.label(RichText::new(t("lc-rooms-empty")).color(MUTED));
            }
            for (ri, r) in shown.into_iter().enumerate() {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let gname = self.games.iter().find(|g| g.desc.id == r.game).map(|g| g.desc.name.clone()).unwrap_or(r.game.clone());
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&r.name).strong().size(16.0));
                            ui.label(
                                RichText::new(tr!("lc-room-details", game = gname, players = r.players, max = r.max_players, version = r.game_version))
                                    .color(MUTED)
                                    .size(13.0),
                            );
                            // Who plays there, and since when their accounts exist (2026-12-24).
                            if !r.since.is_empty() {
                                let who: Vec<String> = r
                                    .members
                                    .iter()
                                    .chain(&r.local_players)
                                    .map(|m| match r.since.get(m) {
                                        Some(&t) if t > 0 => tr!("lc-room-member-since", name = m.as_str(), month = crate::tr::month(t)),
                                        _ => m.clone(),
                                    })
                                    .collect();
                                ui.label(RichText::new(who.join(", ")).color(MUTED).size(13.0));
                            }
                            // Rooms of other servers (federation): where it is hosted.
                            if let Some(server) = r.server.as_deref().and_then(warpzone_core::federation::authority) {
                                ui.label(RichText::new(tr!("lc-room-on-server", server = server)).color(MUTED).size(13.0));
                            } else if warpzone_core::lan::is_lan_room(&r.id) {
                                ui.label(RichText::new(t("lc-room-on-lan")).color(MUTED).size(13.0));
                            }
                            // Only what sets a room apart: any language, mixed skill and casual are the default.
                            ui.horizontal_wrapped(|ui| {
                                if !r.audience.languages.is_empty() {
                                    badge(ui, &r.audience.languages.join(", ").to_uppercase(), MUTED);
                                }
                                if r.audience.skill != Skill::Mixed {
                                    badge(ui, &skill_label(r.audience.skill), MUTED);
                                }
                                if r.audience.style != Style::Casual {
                                    badge(ui, &style_label(r.audience.style), MUTED);
                                }
                                room_marks(ui, r);
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // A game that is not here yet: the button says so (it opens the game's page to install it).
                            let have = self.games.iter().any(|g| g.desc.id == r.game && g.installed.is_some());
                            let b = if have {
                                primary_button(ui, &t("lc-join"), false)
                            } else {
                                // The real next step: install, or first the player's own game files.
                                let label = self.room_step(&r.game);
                                ui.add(egui::Button::new(label).min_size(Vec2::new(110.0, 32.0)))
                                    .on_hover_text(tr!("lc-join-install-first", game = gname.clone()))
                            };
                            // Arriving with the controller: the first room, not the code field (that needs a keyboard).
                            if ri == first_joinable && std::mem::take(&mut focus_first) {
                                b.request_focus();
                            }
                            let clicked = b.clicked();
                            if clicked {
                                join = Some((r.game.clone(), warpzone_core::federation::room_ref(r), r.staged));
                            }
                            if let Some(open) = self.games.iter().find(|g| g.desc.id == r.game).and_then(|g| self.watch_state(r, &g.desc))
                                && ui.add_enabled(open, egui::Button::new(t("lc-watch"))).on_disabled_hover_text(t("lc-watch-full")).clicked()
                            {
                                watch = Some(r.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
        if let Some((g, r, staged)) = join {
            self.join(&g, &r, staged, None, None);
        }
        if let Some(r) = watch {
            self.watch(&r);
        }
    }

    fn ladder_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("lc-tab-ladder"));
        ui.label(RichText::new(t("lc-ladder-about")).color(MUTED));
        let mut load: Option<(String, String)> = if std::mem::take(&mut self.refresh) { self.ladder_pick.clone() } else { None };
        // The page opens on a queue (installed games first), never on an empty screen.
        let mut queues: Vec<(usize, String, String)> = self
            .games
            .iter()
            .enumerate()
            .flat_map(|(i, g)| g.desc.ladder.iter().map(move |q| (i, q.id.clone(), crate::tr::text(&q.title).to_string())))
            .collect();
        queues.sort_by_key(|(i, _, _)| self.games[*i].installed.is_none());
        if self.ladder_pick.is_none()
            && load.is_none()
            && let Some((i, q, _)) = queues.first()
        {
            load = Some((self.games[*i].desc.id.clone(), q.clone()));
        }
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            // Left: one card per ranked queue, the chosen one lit.
            ui.vertical(|ui| {
                ui.set_width(300.0);
                crate::nav::scroll(ui, egui::ScrollArea::vertical().id_salt("ladder-queues").auto_shrink([false, false]), |ui| {
                    // One card per game, its ranked modes as buttons in it.
                    let mut order: Vec<usize> = Vec::new();
                    for (i, _, _) in &queues {
                        if !order.contains(i) {
                            order.push(*i);
                        }
                    }
                    for i in order {
                        let g = &self.games[i];
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                if let Some(p) = &g.portrait {
                                    ui.add(egui::Image::new(p).fit_to_exact_size(Vec2::new(36.0, 54.0)).corner_radius(CornerRadius::same(4)));
                                }
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&g.desc.name).color(Color32::WHITE).size(15.0));
                                    // Missing files keep a game out of ranked play as much as a missing install.
                                    let state = match self.primary(g) {
                                        Primary::FindData => Some((t("lc-chip-files-needed"), WARN)),
                                        Primary::Install | Primary::Unavailable(_) => Some((t("lc-chip-not-installed"), MUTED)),
                                        _ => None,
                                    };
                                    if let Some((st, c)) = state {
                                        ui.label(RichText::new(st).color(c).size(13.0));
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        for (_, qid, title) in queues.iter().filter(|(j, _, _)| *j == i) {
                                            let sel = self.ladder_pick.as_ref() == Some(&(g.desc.id.clone(), qid.clone()));
                                            // Framed like buttons, the chosen one lit.
                                            if ui.add(egui::Button::new(RichText::new(title).size(14.0)).selected(sel)).clicked() {
                                                load = Some((g.desc.id.clone(), qid.clone()));
                                            }
                                        }
                                    });
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| self.ladder_detail(ui, load.take()));
        });
    }

    /// The chosen queue: Find a match, the season's standings.
    fn ladder_detail(&mut self, ui: &mut egui::Ui, load: Option<(String, String)>) {
        if let Some((g, q)) = load {
            self.ladder_pick = Some((g.clone(), q.clone()));
            let api = self.api.clone();
            self.jobs.run(move || {
                let r = api.standings(&g, &q, None);
                Box::new(move |app: &mut App| match r {
                    Ok(s) => app.standings = Some(s),
                    Err(e) => app.toast(tr!("lc-ladder-failed", error = e.to_string())),
                })
            });
        }
        let Some((gid, qid)) = self.ladder_pick.clone() else { return };
        let tier = self.games.iter().find(|g| g.desc.id == gid).map(|g| g.desc.tier).unwrap_or(0);
        let installed = self.games.iter().find(|g| g.desc.id == gid).and_then(|g| g.installed.clone());
        ui.add_space(6.0);
        ui.horizontal(|ui| match &self.queue {
            Some(q) => {
                ui.spinner();
                ui.label(tr!("lc-ladder-searching", queue = q.queue, status = q.status, seconds = q.since.elapsed().as_secs()));
                if ui.button(t("lc-cancel")).clicked() {
                    self.queue.as_ref().unwrap().client.leave_queue();
                    self.queue = None;
                }
            }
            None => {
                if tier >= 2
                    && let Some(inst) = &installed
                {
                    let qname = self
                        .games
                        .iter()
                        .find(|g| g.desc.id == gid)
                        .and_then(|g| g.desc.ladder.iter().find(|q| q.id == qid).map(|q| format!("{} · {}", g.desc.name, crate::tr::text(&q.title))))
                        .unwrap_or_default();
                    if primary_button(ui, &format!("{}  ({qname})", t("lc-ladder-find")), false).clicked() {
                        let mut cfg = warpzone_core::client::Config::new(&gid, &inst.version);
                        cfg.server = self.settings.server();
                        cfg.auto_join_matches = false;
                        if let Ok(c) = warpzone_core::client::Client::new(cfg) {
                            c.queue(&qid, "stock");
                            self.queue = Some(Queue { game: gid.clone(), queue: qid.clone(), client: c, since: Instant::now(), status: String::new() });
                        }
                    }
                } else {
                    ui.label(RichText::new(t("lc-ladder-not-yet")).color(MUTED));
                }
            }
        });
        if let Some(s) = &self.standings {
            card(ui, |ui| {
                ui.label(
                    RichText::new(if s.placing > 0 {
                        tr!("lc-season-placing", season = s.season, count = s.placing)
                    } else {
                        tr!("lc-season", season = s.season)
                    })
                    .color(MUTED),
                );
                if s.standings.is_empty() {
                    ui.label(t("lc-ladder-empty"));
                }
                // Across the card: four columns that share its width.
                let colw = ((ui.available_width() - 40.0) / 4.0).max(60.0);
                egui::Grid::new("standings").striped(true).num_columns(4).min_col_width(colw).show(ui, |ui| {
                    ui.label(RichText::new("#").color(MUTED));
                    ui.label(RichText::new(t("lc-ladder-player")).color(MUTED));
                    ui.label(RichText::new(t("lc-ladder-rating")).color(MUTED));
                    ui.label(RichText::new(t("lc-ladder-games")).color(MUTED));
                    ui.end_row();
                    // The player's own row stands out.
                    let me = self.account.as_ref().map(|a| a.username.clone());
                    for r in &s.standings {
                        let col = if me.as_deref() == Some(r.username.as_str()) { ACCENT2 } else { Color32::from_rgb(214, 214, 230) };
                        let mine = me.as_deref() == Some(r.username.as_str());
                        let cell = |ui: &mut egui::Ui, text: String| {
                            ui.label(if mine { RichText::new(text).color(col).strong() } else { RichText::new(text).color(col) });
                        };
                        cell(ui, r.rank.to_string());
                        cell(ui, if mine { format!("{}  ({})", r.username, t("lc-ladder-you")) } else { r.username.clone() });
                        cell(ui, r.rating.to_string());
                        let pct = if r.games > 0 { r.wins * 100 / r.games } else { 0 };
                        cell(ui, format!("{} · {pct} %", tr!("lc-ladder-record", games = r.games, wins = r.wins)));
                        ui.end_row();
                    }
                });
            });
        }
    }

    fn mods_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("lc-tab-mods"));
        ui.label(RichText::new(t("lc-mods-about")).color(MUTED));
        let mut load = std::mem::take(&mut self.refresh);
        // An installed game with mods first: that is where the player can use them.
        if self.mods_game.is_none()
            && let Some(g) =
                self.games.iter().find(|g| g.desc.mods.is_some() && g.installed.is_some()).or_else(|| self.games.iter().find(|g| g.desc.mods.is_some()))
        {
            self.mods_game = Some(g.desc.id.clone());
            load = true;
        }
        ui.horizontal(|ui| {
            let current =
                self.mods_game.clone().and_then(|g| self.games.iter().find(|x| x.desc.id == g).map(|x| x.desc.name.clone())).unwrap_or(t("lc-choose-game"));
            egui::ComboBox::from_id_salt("modgame").selected_text(current).show_ui(ui, |ui| {
                for g in self.games.iter().filter(|g| g.desc.mods.is_some()) {
                    load |= ui.selectable_value(&mut self.mods_game, Some(g.desc.id.clone()), &g.desc.name).clicked();
                }
            });
            let r = ui.add(egui::TextEdit::singleline(&mut self.mods_query).hint_text(t("lc-mods-search-hint")).desired_width(220.0));
            load |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            load |= ui.button(t("lc-search")).clicked();
        });
        let Some(gid) = self.mods_game.clone() else { return };
        if load {
            let api = self.api.clone();
            let q = self.mods_query.trim().to_string();
            let g = gid.clone();
            self.jobs.run(move || {
                let r = api.mods(&g, None, if q.is_empty() { None } else { Some(&q) });
                Box::new(move |app: &mut App| match r {
                    Ok(v) => app.mods = v,
                    Err(e) => app.toast(tr!("lc-mods-failed", error = e.to_string())),
                })
            });
        }
        let store = warpzone_core::modstore::ModStore::new(&gid, false);
        let active = store.active();
        let mut act: Option<(String, bool)> = None;
        let mut detail: Option<String> = None;
        ui.columns(2, |cols| {
            crate::nav::scroll(&mut cols[0], egui::ScrollArea::vertical().id_salt("modlist"), |ui| {
                if self.mods.is_empty() {
                    ui.label(RichText::new(t("lc-mods-none")).color(MUTED));
                }
                for m in &self.mods {
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                if ui.link(RichText::new(&m.title).strong()).clicked() {
                                    detail = Some(m.name.clone());
                                }
                                ui.label(
                                    RichText::new(if m.downloads == 0 {
                                        tr!("lc-mod-line-new", version = m.latest, category = m.category, author = m.author)
                                    } else {
                                        tr!("lc-mod-line", version = m.latest, category = m.category, author = m.author, count = m.downloads)
                                    })
                                    .color(MUTED)
                                    .size(13.0),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let on = active.as_ref().is_some_and(|l| l.mods.iter().any(|e| e.name == m.name));
                                if on {
                                    if ui.button(t("lc-remove")).clicked() {
                                        act = Some((m.name.clone(), false));
                                    }
                                } else if primary_button(ui, &t("lc-add"), false).clicked() {
                                    act = Some((m.name.clone(), true));
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            });
            let ui = &mut cols[1];
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-mods-active")).strong());
                match &active {
                    Some(l) if !l.mods.is_empty() => {
                        for name in &l.order {
                            let v = l.mods.iter().find(|m| &m.name == name).map(|m| m.version.clone()).unwrap_or_default();
                            ui.label(format!("{name} {v}"));
                        }
                    }
                    _ => {
                        ui.label(RichText::new(t("lc-mods-stock")).color(MUTED));
                    }
                }
            });
            if let Some(d) = &self.mod_detail {
                card(ui, |ui| {
                    ui.label(RichText::new(&d.summary.title).font(display(18.0)).color(Color32::WHITE));
                    ui.label(RichText::new(tr!("lc-mod-by", author = d.summary.author, license = d.license)).color(MUTED));
                    if d.contains_code {
                        ui.label(RichText::new(t("lc-mods-code")).color(WARN));
                    }
                    ui.label(&d.summary.description);
                    for v in d.versions.iter().take(5) {
                        ui.label(
                            RichText::new(tr!(
                                "lc-mod-version",
                                version = v.version,
                                game = v.game_version,
                                deps = if v.dependencies.is_empty() { t("lc-mod-no-deps") } else { v.dependencies.join(", ") }
                            ))
                            .size(13.0),
                        );
                    }
                });
            }
        });
        if let Some(name) = detail {
            let api = self.api.clone();
            let g = gid.clone();
            self.jobs.run(move || {
                let r = api.mod_detail(&g, &name);
                Box::new(move |app: &mut App| {
                    if let Ok(d) = r {
                        app.mod_detail = Some(d);
                    }
                })
            });
        }
        if let Some((name, add)) = act {
            let version = self
                .games
                .iter()
                .find(|g| g.desc.id == gid)
                .and_then(|g| g.installed.as_ref().map(|i| i.version.clone()).or(g.release.as_ref().map(|r| r.version.clone())))
                .unwrap_or_else(|| "0.0.0".into());
            let extract = self.games.iter().find(|g| g.desc.id == gid).and_then(|g| g.desc.mods.as_ref()).is_some_and(|m| m.install == "extract");
            let api = self.api.clone();
            let g = gid.clone();
            self.toast(t("lc-mods-updating"));
            self.jobs.run(move || {
                let store = warpzone_core::modstore::ModStore::new(&g, extract);
                let r = store.change(&api, &version, &name, add).map(|(_, p)| p.len());
                Box::new(move |app: &mut App| match r {
                    Ok(n) => app.toast(tr!("lc-mods-ready", count = n)),
                    Err(e) => app.toast(tr!("lc-mods-failed", error = e.to_string())),
                })
            });
        }
    }

    pub fn load_moderation(&mut self) {
        let api = self.api.clone();
        self.jobs.run(move || {
            let r = api.moderation_queue();
            Box::new(move |app: &mut App| match r {
                Ok(q) => app.moderation = Some(q),
                Err(e) => app.toast(tr!("lc-moderation-failed", error = e.to_string())),
            })
        });
    }

    fn moderation_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t("lc-tab-moderation"));
            if ui.button(t("lc-refresh")).clicked() {
                self.load_moderation();
            }
        });
        let is_mod = self.roles.iter().any(|r| r == "moderator");
        let mut decide: Option<(String, String, String, String)> = None;
        let mut download: Option<PendingMod> = None;
        ui.horizontal(|ui| {
            ui.label(t("lc-moderation-reason"));
            egui::ComboBox::from_id_salt("reason").selected_text(reason_label(&self.reject_reason)).show_ui(ui, |ui| {
                for r in REJECT_REASONS {
                    ui.selectable_value(&mut self.reject_reason, r.to_string(), reason_label(r));
                }
            });
        });
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            let Some(q) = &self.moderation else {
                ui.label(t("lc-loading"));
                return;
            };
            if q.pending.is_empty() && q.reports.is_empty() {
                ui.label(RichText::new(t("lc-moderation-empty")).color(OK));
            }
            for p in &q.pending {
                card(ui, |ui| {
                    ui.label(RichText::new(format!("{} — {} {}", p.title, p.name, p.version)).strong());
                    ui.label(
                        RichText::new(tr!(
                            "lc-moderation-pending",
                            game = p.game,
                            category = p.category,
                            author = p.author,
                            size = p.size / 1024,
                            code = if p.contains_code { t("lc-moderation-has-code") } else { String::new() }
                        ))
                        .color(MUTED),
                    );
                    for n in &p.notes {
                        ui.label(RichText::new(format!("{}: {}", n.role, n.text)).size(13.0));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t("lc-moderation-download")).clicked() {
                            download = Some(p.clone());
                        }
                        if is_mod {
                            if primary_button(ui, &t("lc-moderation-approve"), false).clicked() {
                                decide = Some((p.game.clone(), p.name.clone(), p.version.clone(), "approve".into()));
                            }
                            if ui.button(tr!("lc-moderation-reject", reason = reason_label(&self.reject_reason))).clicked() {
                                decide = Some((p.game.clone(), p.name.clone(), p.version.clone(), "reject".into()));
                            }
                        }
                    });
                });
                ui.add_space(6.0);
            }
            for r in &q.reports {
                card(ui, |ui| {
                    ui.label(tr!(
                        "lc-moderation-report",
                        id = r.id,
                        target = r.target,
                        game = r.game.as_deref().unwrap_or(""),
                        name = r.name,
                        reason = reason_label(&r.reason)
                    ));
                    if let Some(d) = &r.detail {
                        ui.label(RichText::new(d).color(MUTED));
                    }
                });
            }
        });
        if let Some((g, n, v, d)) = decide {
            let api = self.api.clone();
            let reason = (d == "reject").then(|| self.reject_reason.clone());
            self.jobs.run(move || {
                let r = api.decide(&g, &n, &v, &d, reason.as_deref());
                Box::new(move |app: &mut App| {
                    match r {
                        Ok(_) => app.toast(if d == "approve" {
                            tr!("lc-moderation-approved", name = n, version = v)
                        } else {
                            tr!("lc-moderation-rejected", name = n, version = v)
                        }),
                        Err(e) => app.toast(e.to_string()),
                    }
                    app.load_moderation();
                })
            });
        }
        if let Some(p) = download {
            let api = self.api.clone();
            self.jobs.run(move || {
                let dir = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default().join("Downloads");
                let dest = dir.join(format!("{}_{}.review.zip", p.name, p.version));
                let r = api.download_mod(&p.game, &p.name, &p.version, &p.sha256, &dest);
                Box::new(move |app: &mut App| match r {
                    Ok(_) => {
                        app.toast(tr!("lc-saved-file", file = dest.display().to_string()));
                        system::open(&dir.display().to_string());
                    }
                    Err(e) => app.toast(e.to_string()),
                })
            });
        }
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        crate::nav::scroll(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            ui.heading(t("lc-tab-settings"));
            self.all_games_card(ui);
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-bg-title")).font(display(18.0)).color(Color32::WHITE));
                ui.label(RichText::new(t("lc-bg-about")).color(MUTED));
                let mut on = self.settings.background.unwrap_or(false);
                if ui.checkbox(&mut on, RichText::new(t("lc-bg-keep")).size(16.0)).changed() {
                    self.settings.background = Some(on);
                    let _ = system::set_autostart(on);
                    self.settings.save();
                }
                if on && !system::autostart_enabled() {
                    ui.label(RichText::new(t("lc-bg-autostart-missing")).color(WARN).size(13.0));
                }
                if ui.checkbox(&mut self.settings.auto_update, t("lc-auto-update")).changed() {
                    self.settings.save();
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-tab-library")).font(display(18.0)).color(Color32::WHITE));
                // How the library behaves and looks, then the games hidden from it.
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("lc-tile-action"));
                    for a in TileAction::ALL {
                        let label = match a {
                            TileAction::Details => t("lc-tile-action-details"),
                            TileAction::Play => t("lc-play"),
                            TileAction::Warp => t("lc-warp"),
                        };
                        if ui.selectable_label(self.settings.tile_action == a, label).clicked() && self.settings.tile_action != a {
                            self.settings.tile_action = a;
                            self.settings.save();
                        }
                    }
                });
                if self.settings.tile_action != TileAction::Details {
                    ui.label(RichText::new(t("lc-tile-action-note")).color(MUTED).size(13.0));
                }
                ui.horizontal(|ui| {
                    ui.label(t("lc-interface-size"));
                    let auto = t("lc-interface-auto");
                    for (v, l) in
                        [(None, auto.as_str()), (Some(0.75), "75 %"), (Some(1.0), "100 %"), (Some(1.25), "125 %"), (Some(1.5), "150 %"), (Some(2.0), "200 %")]
                    {
                        if ui.selectable_label(self.settings.ui_scale == v, l).clicked() && self.settings.ui_scale != v {
                            self.settings.ui_scale = v;
                            self.settings.save();
                        }
                    }
                });
                if self.settings.hidden_games.is_empty() {
                    ui.label(RichText::new(t("lc-no-hidden")).color(MUTED));
                }
                let mut unhide = None;
                for h in &self.settings.hidden_games {
                    ui.horizontal(|ui| {
                        let name = self.games.iter().find(|g| &g.desc.id == h).map(|g| g.desc.name.clone()).unwrap_or(h.clone());
                        ui.label(name);
                        if ui.button(t("lc-show-again")).clicked() {
                            unhide = Some(h.clone());
                        }
                    });
                }
                if let Some(h) = unhide {
                    self.settings.hidden_games.retain(|x| *x != h);
                    self.settings.save();
                }
                ui.label(
                    RichText::new(tr!(
                        "lc-extra-folders",
                        folders = if self.settings.data_folders.is_empty() { t("lc-extra-folders-none") } else { self.settings.data_folders.join(", ") }
                    ))
                    .color(MUTED)
                    .size(13.0),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(t("lc-griddb-about")).color(MUTED).size(13.0));
                ui.horizontal(|ui| {
                    ui.label(t("lc-griddb-key"));
                    ui.add(egui::TextEdit::singleline(&mut self.settings.griddb_key).password(true).hint_text(t("lc-optional")).desired_width(260.0));
                    if ui.button(t("lc-save")).clicked() {
                        self.settings.save();
                        self.toast(t("lc-saved"));
                    }
                });
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-desktop-title")).font(display(18.0)).color(Color32::WHITE));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t("lc-uri-button")).clicked() {
                        match system::register_uri_handler() {
                            Ok(()) => self.toast(t("lc-uri-done")),
                            Err(e) => self.toast(e.to_string()),
                        }
                    }
                    if steam::steam_installed() && ui.button(t("lc-steam-add-launcher")).clicked() {
                        self.add_to_steam(None);
                    }
                    if cfg!(target_os = "linux") && steam::steam_installed() {
                        let label = if crate::compat::installed() { t("lc-compat-update") } else { t("lc-compat-install") };
                        if ui.button(label).clicked() {
                            self.install_steam_compat();
                        }
                    }
                    if cfg!(windows) && steam::steam_installed() {
                        if ui.button(t("lc-compat-win-set")).clicked() {
                            self.set_steam_launch_options();
                        }
                        if ui.button(t("lc-compat-win-copy")).clicked()
                            && let Ok(exe) = install::launcher_path()
                        {
                            ui.ctx().copy_text(crate::compat::launch_option(&exe));
                            self.toast(t("lc-compat-win-copied"));
                        }
                    }
                });
                if steam::steam_installed() {
                    ui.label(RichText::new(t("lc-steam-about")).color(MUTED).size(13.0));
                }
                if cfg!(target_os = "linux") && steam::steam_installed() {
                    ui.label(RichText::new(t("lc-compat-about")).color(MUTED).size(13.0));
                }
                if cfg!(windows) && steam::steam_installed() {
                    ui.label(RichText::new(t("lc-compat-win-about")).color(MUTED).size(13.0));
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.label(RichText::new(t("lc-about-title")).font(display(18.0)).color(Color32::WHITE));
                // What leaves this computer when something breaks, with the rest about Warpzone.
                if ui.checkbox(&mut self.settings.crash_reports, t("lc-crash-reports")).changed() {
                    self.settings.save();
                }
                // Not in a tooltip: nobody should have to hover to learn what leaves the computer.
                ui.label(RichText::new(t("lc-crash-reports-about")).color(MUTED).size(13.0));
                if ui.link(t("lc-legal-link")).clicked() {
                    system::open(&legal_url(&self.settings.server()));
                }

                ui.label(tr!("lc-about-version", version = env!("CARGO_PKG_VERSION"), server = self.settings.server()));
                ui.label(RichText::new(tr!("lc-about-data", folder = warpzone_core::paths::home().display().to_string())).color(MUTED).size(13.0));
                ui.horizontal(|ui| {
                    ui.label(t("lc-about-server"));
                    ui.add(egui::TextEdit::singleline(&mut self.settings.server).hint_text(warpzone_core::DEFAULT_SERVER).desired_width(320.0));
                    if ui.button(t("lc-save")).clicked() {
                        self.settings.save();
                        self.toast(t("lc-saved-restart"));
                    }
                });
                self.beta_ui(ui);
                if ui.link(t("lc-about-source")).clicked() {
                    system::open("https://github.com/warpzone-gg/warpzone");
                }
            });
        });
    }

    /// The private beta (2026-12-21): the key that unlocks the games that are
    /// not public yet, kept for every Warpzone program of this user
    /// (`warpzone_core::beta`). It is checked with the server before it stays.
    fn beta_ui(&mut self, ui: &mut egui::Ui) {
        let have = warpzone_core::beta::key().is_some();
        ui.horizontal(|ui| {
            ui.label(t("lc-beta-key"));
            let field = ui.add(egui::TextEdit::singleline(&mut self.beta_input).password(true).hint_text(t("lc-beta-hint")).desired_width(240.0));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button(t("lc-beta-unlock")).clicked() || enter) && !self.beta_input.trim().is_empty() {
                self.enter_beta_key();
            }
            if have && ui.button(t("lc-beta-forget")).clicked() {
                if let Err(e) = warpzone_core::beta::set(None) {
                    self.toast(e.to_string());
                }
                self.toast(t("lc-beta-forgotten"));
                self.refresh_catalog();
            }
        });
        ui.label(RichText::new(t(if have { "lc-beta-on" } else { "lc-beta-about" })).color(MUTED).size(13.0));
    }

    fn enter_beta_key(&mut self) {
        let key = std::mem::take(&mut self.beta_input);
        let before = warpzone_core::beta::key();
        if let Err(e) = warpzone_core::beta::set(Some(&key)) {
            self.toast(e.to_string());
            return;
        }
        let api = self.api.clone();
        self.jobs.run(move || {
            let accepted = api.fresh_info().map(|i| i.beta);
            Box::new(move |app: &mut App| match accepted {
                Ok(Some(true)) => {
                    app.toast(t("lc-beta-accepted"));
                    app.refresh_catalog();
                }
                Ok(_) => {
                    let _ = warpzone_core::beta::set(before.as_deref());
                    app.toast(t("lc-beta-wrong"));
                }
                Err(e) => {
                    let _ = warpzone_core::beta::set(before.as_deref());
                    app.toast(tr!("lc-offline-because", error = e.to_string()));
                }
            })
        });
    }

    /// "Change artwork": SteamGridDB pictures, a search for another game,
    /// a local file or the generated art.
    fn picker_modal(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.picker else { return };
        let game = p.game.clone();
        let gname = self.games.iter().find(|g| g.desc.id == game).map(|g| g.desc.name.clone()).unwrap_or_default();
        let current = self.settings.art.get(&game).cloned();
        let pad = self.pad.active();
        let mut choose: Option<Option<ArtChoice>> = None;
        let mut search = false;
        let mut file = false;
        let mut open_hit: Option<(u64, String)> = None;
        let mut more = false;
        let width = (ctx.content_rect().width() - 80.0).clamp(560.0, 940.0);
        let height = (ctx.content_rect().height() - 220.0).max(240.0);
        let p = self.picker.as_mut().unwrap();
        let resp = egui::Modal::new(egui::Id::unique("art-picker")).backdrop_color(Color32::from_black_alpha(170)).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr!("lc-art-title", game = gname)).font(display(22.0)).color(Color32::WHITE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("lc-close")).clicked() {
                        choose = Some(current.clone());
                    }
                    if pad {
                        crate::pad::glyph(ui, Glyph::B, 20.0);
                    }
                });
            });
            match &p.sgdb {
                Some((id, n)) => ui.label(RichText::new(tr!("lc-art-pictures", name = n, id = id)).color(MUTED)),
                None => ui.label(RichText::new(t("lc-art-search-prompt")).color(MUTED)),
            };
            ui.horizontal(|ui| {
                let edit = ui.add(egui::TextEdit::singleline(&mut p.query).hint_text(t("lc-art-search-hint")).desired_width(260.0));
                if (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) | ui.button(t("lc-search")).clicked() {
                    search = true;
                }
                ui.separator();
                if ui.button(t("lc-art-choose-file")).clicked() {
                    file = true;
                }
                if ui.button(t("lc-art-generated")).on_hover_text(t("lc-art-generated-tip")).clicked() {
                    choose = Some(Some(ArtChoice::Generated));
                }
                if current.is_some() && ui.button(t("lc-art-default")).on_hover_text(t("lc-art-default-tip")).clicked() {
                    choose = Some(None);
                }
            });
            if let Some(e) = &p.error {
                ui.label(RichText::new(e).color(WARN));
            }
            if !p.hits.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for h in p.hits.iter().take(12) {
                        if ui.button(h.label()).clicked() {
                            open_hit = Some((h.id, h.name.clone()));
                        }
                    }
                });
            }
            ui.add_space(4.0);
            crate::nav::scroll(ui, egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]), |ui| {
                let (tw, th) = (120.0, 180.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                    for (i, g) in p.grids.iter().enumerate() {
                        // The picture the tile shows now: the chosen one, or by default the best rated (first).
                        let chosen = matches!(&current, Some(ArtChoice::Griddb { url, .. }) if *url == g.url) || (current.is_none() && i == 0);
                        let (rect, r) = ui.allocate_exact_size(Vec2::new(tw, th), egui::Sense::click());
                        match p.thumbs.get(&g.id) {
                            Some(t) => egui::Image::new(t).corner_radius(CornerRadius::same(8)).paint_at(ui, rect),
                            None => {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(30, 30, 52));
                            }
                        }
                        // Focus cyan as everywhere, the current picture green with a label, hover grey.
                        if chosen || r.hovered() || focused(&r) {
                            let col = if focused(&r) {
                                ACCENT2
                            } else if chosen {
                                OK
                            } else {
                                Color32::from_gray(150)
                            };
                            ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(3.0, col), egui::StrokeKind::Outside);
                        }
                        if chosen {
                            let galley = ui.painter().layout_no_wrap(t("lc-art-current"), egui::FontId::proportional(12.5), Color32::BLACK);
                            let chip = egui::Rect::from_min_size(
                                egui::pos2(rect.left() + 6.0, rect.bottom() - galley.size().y - 12.0),
                                galley.size() + Vec2::new(10.0, 6.0),
                            );
                            ui.painter().rect_filled(chip, CornerRadius::same(6), OK);
                            ui.painter().galley(chip.min + Vec2::new(5.0, 3.0), galley, Color32::BLACK);
                        }
                        if i == 0 && pad && !p.focused {
                            r.request_focus();
                            p.focused = true;
                        }
                        let by = g.author.as_ref().map(|a| tr!("lc-art-by", name = a.name)).unwrap_or_default();
                        if r.on_hover_text(format!("{}×{} {by}", g.width, g.height)).clicked() {
                            choose = Some(Some(ArtChoice::Griddb { game: p.sgdb.as_ref().map(|s| s.0).unwrap_or(0), url: g.url.clone() }));
                        }
                    }
                    if p.more && !p.loading && ui.add_sized([tw, th], egui::Button::new(t("lc-art-more"))).clicked() {
                        more = true;
                    }
                });
                if p.loading {
                    ui.spinner();
                }
            });
            ui.label(RichText::new(t("lc-art-credit")).color(MUTED).size(13.0));
        });
        if resp.should_close() && choose.is_none() {
            choose = Some(current.clone());
        }
        let sgdb = p.sgdb.clone();
        if search {
            self.picker_search();
        }
        if let Some((id, n)) = open_hit {
            if let Some(p) = self.picker.as_mut() {
                p.focused = false;
            }
            self.picker_grids(id, n, 0);
        }
        if more && let Some((id, n)) = sgdb {
            let page = self.picker.as_ref().map(|p| p.page + 1).unwrap_or(0);
            self.picker_grids(id, n, page);
        }
        if file {
            self.picker_file();
        }
        if let Some(c) = choose {
            self.picker = None;
            if self.pad.active() && self.page.is_none() {
                self.focus_tile = Some(game.clone());
            }
            if c != current {
                self.set_art(&game, c);
            }
        }
    }

    fn first_run_modal(&mut self, ctx: &egui::Context) {
        egui::Modal::new(egui::Id::unique("first-run")).backdrop_color(Color32::from_black_alpha(170)).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new(t("lc-welcome")).font(display(26.0)).color(Color32::WHITE));
            ui.add_space(6.0);
            ui.label(t("lc-welcome-question"));
            ui.label(RichText::new(t("lc-welcome-about")).color(MUTED));
            ui.add_space(10.0);
            ui.columns(2, |c| {
                if c[0].add_sized([250.0, 44.0], egui::Button::new(RichText::new(t("lc-welcome-background")).size(16.0))).clicked() {
                    self.settings.background = Some(true);
                    let _ = system::set_autostart(true);
                    self.settings.save();
                    self.first_run = false;
                }
                if c[1].add_sized([250.0, 44.0], egui::Button::new(RichText::new(t("lc-welcome-open")).size(16.0))).clicked() {
                    self.settings.background = Some(false);
                    let _ = system::set_autostart(false);
                    self.settings.save();
                    self.first_run = false;
                }
            });
        });
    }

    fn lobby_view(&mut self, ui: &mut egui::Ui) {
        let Some(l) = &self.lobby else { return };
        let v = l.snapshot();
        let game = l.game.clone();
        let desc = self.games.iter().find(|g| g.desc.id == game).map(|g| g.desc.clone());
        let mut leave = false;
        let mut cmds = Vec::new();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr!("lc-lobby-title", game = desc.as_ref().map(|d| d.name.as_str()).unwrap_or(&game)))
                        .font(display(22.0))
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if v.running { t("lc-lobby-leave-after") } else { t("lc-lobby-leave") }).clicked() {
                        leave = true;
                    }
                });
            });
            ui.label(RichText::new(&v.status).color(MUTED));
            if let Some(e) = &v.error {
                ui.label(RichText::new(e).color(WARN));
            }
            if let Some(c) = &v.code {
                ui.horizontal(|ui| {
                    ui.label(t("lc-lobby-code"));
                    ui.label(RichText::new(c).font(display(26.0)).color(ACCENT2));
                    if let Some(i) = &v.invite
                        && ui.button(t("lc-lobby-copy-invite")).clicked()
                    {
                        ui.ctx().copy_text(i.clone());
                    }
                });
                crate::padcode::show(ui, c, 24.0);
            }
            ui.label(RichText::new(t("lc-tab-players")).strong());
            for p in &v.players {
                let conn = v
                    .connections
                    .iter()
                    .find(|(n, _)| *n == p.name)
                    .map(|(_, r)| if *r { t("lc-lobby-relayed") } else { t("lc-lobby-direct") })
                    .unwrap_or_default();
                ui.label(tr!("lc-lobby-seat", seat = p.seat + 1, name = p.name, connection = conn));
            }
            if let Some(t0) = desc.as_ref().and_then(|d| d.tier0.as_ref()) {
                ui.add_space(6.0);
                for s in &t0.settings {
                    let cur = v.settings.get(&s.key).cloned().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(&s.label);
                        if v.host && !v.running {
                            egui::ComboBox::from_id_salt(format!("t0-{}", s.key)).selected_text(cur.clone()).show_ui(ui, |ui| {
                                for o in &s.options {
                                    if ui.selectable_label(*o == cur, o).clicked() {
                                        cmds.push(lobby::Cmd::Setting(s.key.clone(), o.clone()));
                                    }
                                }
                            });
                        } else {
                            ui.label(RichText::new(cur).strong());
                        }
                    });
                }
            }
            if v.host && !v.running && v.players.len() >= 2 && primary_button(ui, &t("lc-lobby-start"), true).clicked() {
                cmds.push(lobby::Cmd::Start);
            }
        });
        if let Some(l) = &self.lobby {
            for c in cmds {
                l.send(c);
            }
            if leave {
                l.send(lobby::Cmd::Leave);
            }
        }
        if leave || v.ended {
            if v.ended && v.error.is_some() {
                self.toast(v.error.clone().unwrap());
            }
            self.lobby = None;
        }
    }

    fn screenshots(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.shots.as_mut() else { return };
        if plan.idx >= plan.steps.len() {
            std::process::exit(0);
        }
        let (name, tab, page, modal) = plan.steps[plan.idx].clone();
        self.tab = tab;
        // The warp and feature shots: an installed game with warp mode, else any with [features].
        self.page = match page.as_deref() {
            Some(SHOT_WARP_GAME) => self
                .games
                .iter()
                .find(|g| g.installed.is_some() && warps(&g.desc))
                .or_else(|| self.games.iter().find(|g| g.desc.features.is_some()))
                .or(self.games.first())
                .map(|g| g.desc.id.clone()),
            _ => page,
        };
        self.first_run = modal;
        self.confirm_quit = name == "quit";
        if name == "party" && self.party_dialog.is_none() {
            self.shot_party();
        } else if name == "party-done" && self.party_dialog.is_some() {
            // Start on the controller: the picker closes, the focus comes back by itself.
            self.shot_party_done();
        } else if name != "party" && self.party_dialog.is_some() {
            self.party_dialog = None;
            self.pad.party = false;
        }
        // Controller navigation, as a player would do it.
        let idx = self.shots.as_ref().unwrap().idx;
        if self.shots.as_ref().unwrap().scripted != Some(idx) {
            self.shots.as_mut().unwrap().scripted = Some(idx);
            use crate::pad::Dir::*;
            let mouse = self.shots.as_ref().unwrap().mouse;
            self.pad.script = match name.as_str() {
                _ if mouse => Vec::new(),
                "library-pad" => vec![Right, Right, Right],
                "art-picker" => vec![Right, Right, Down],
                "rooms-pad" => vec![Down, Down, Down, Right],
                "library-down" => vec![Down, Down, Down],
                "library-up" => vec![Right, Up, Up],
                "settings-pad" => vec![Down, Down, Down, Down, Down],
                _ => Vec::new(),
            };
            if !mouse && self.pad.script.is_empty() && name != "quit" && name != "library-badges" && name != "party-done" {
                self.pad.focus_next = true;
            }
            if !self.pad.script.is_empty() {
                ctx.memory_mut(|m| {
                    if let Some(f) = m.focused() {
                        m.surrender_focus(f)
                    }
                });
            }
        }
        // In memory only: shots never write launcher.json.
        self.settings.show_all_games = name == "library-all";
        // The feature list sits low on the game page: scroll to it.
        self.shot_features = name == "game-features";
        if name == "library-badges" && self.shots.as_ref().is_some_and(|p| !p.waiting && p.at.elapsed() < Duration::from_millis(200)) {
            // Focus the first tile with badges, as the D-pad would.
            self.focus_tile = self.games.iter().find(|g| !features::missing(&g.desc).is_empty()).map(|g| g.desc.id.clone());
            self.pad.pointer_hidden = true;
            self.pad.last_used = Some(Instant::now());
        }
        // Loaded once when their page comes up, as a tab change does; the stats
        // shot opens the newest replay.
        if self.shots.as_ref().is_some_and(|p| !p.waiting && p.at.elapsed() < Duration::from_millis(120)) {
            match name.as_str() {
                "rooms" => self.load_rooms(),
                "friends" => self.load_friends(),
                "achievements" => {
                    self.trophies.open = self.games.iter().find(|g| !g.desc.achievements.is_empty()).map(|g| g.desc.id.clone());
                    self.load_achievements();
                }
                "replays" => {
                    self.replays.open = None;
                    self.load_replays();
                }
                _ => {}
            }
        }
        if name == "replay-stats"
            && self.replays.open.is_none()
            && !self.replays.busy
            && let Some(p) = self.replays.local.iter().find(|l| l.header.is_some()).map(|l| l.path.clone())
        {
            self.replays.busy = true;
            self.jobs.run(move || {
                let d = crate::replays::read_detail(&p, None);
                Box::new(move |app: &mut App| {
                    app.replays.busy = false;
                    if let Ok(mut d) = d {
                        d.tick = d.start + (d.end - d.start) * 2 / 3;
                        app.replays.open = Some(d);
                    }
                })
            });
        }
        if name == "art-picker" && self.picker.is_none() {
            // A game the library shows (installed first), so the picker opens over its tile.
            let pick = self
                .games
                .iter()
                .find(|g| g.desc.steamgriddb.is_some() && g.installed.is_some())
                .or_else(|| self.games.iter().find(|g| g.desc.steamgriddb.is_some()));
            if let Some(id) = pick.map(|g| g.desc.id.clone()) {
                self.open_picker(&id);
            }
        } else if name != "art-picker" {
            self.picker = None;
        }
        let plan = self.shots.as_mut().unwrap();
        // The artwork picker fetches its pictures from SteamGridDB: give them the time.
        let wait = if name == "art-picker" { 8000 } else { 2500 };
        if !plan.waiting && plan.at.elapsed() > Duration::from_millis(wait) {
            plan.waiting = true;
            let path = plan.dir.join(format!("{:02}-{name}.png", plan.idx));
            let ctx2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let px: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = image::save_buffer(&path, &px, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8);
                ctx2.request_repaint();
            });
            let jobs = self.jobs.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                jobs.send(Box::new(|app: &mut App| {
                    if let Some(p) = app.shots.as_mut() {
                        p.idx += 1;
                        p.at = Instant::now();
                        p.waiting = false;
                    }
                }));
            });
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

/// How often the catalog and the launcher itself are looked at while the
/// launcher runs. A build with a server of its own has that server for itself
/// and its previews should arrive soon; the public one has everybody polling.
fn background_every() -> Duration {
    Duration::from_secs(if warpzone_core::OWN_DEFAULT_SERVER { 300 } else { 1800 })
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.set_ctx(ctx);
        // Hidden (--background, --warp, a Steam start) means no window: eframe
        // makes the window visible once it painted its first frame, so hide it
        // again then, and whenever it reports itself shown (2026-11-20: a Steam
        // start opened the launcher next to the game).
        if self.hidden && self.shots.is_none() {
            let shown = ctx.input(|i| i.viewport().visible());
            if self.hide_frames < 10 || shown == Some(true) {
                self.hide_frames = self.hide_frames.saturating_add(1);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        self.apply_pending();
        // Background work, visible or not.
        if self.last_bg.elapsed() > background_every() {
            self.last_bg = Instant::now();
            self.refresh_catalog();
            self.check_self_update();
        }
        // Sync journals and names chosen offline go out while the launcher runs
        // (at start, then every few minutes), never from a daemon.
        if self.online == Some(true) && self.last_flush.is_none_or(|t| t.elapsed() > journals::EVERY) {
            self.flush_journals();
            if self.players.list.iter().any(|a| !a.linked() && a.pending_name.is_some()) {
                self.load_players(true);
            }
        }
        // Rooms on the local network come and go without the server.
        if self.lan.is_open() && self.last_lan_merge.elapsed() > Duration::from_secs(1) {
            self.merge_lan_rooms();
            if self.tab == Tab::Rooms && !self.hidden {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        // The events of friends, for the account in view.
        self.keep_polling();
        // Another device misses game files it got from here: offer them again.
        self.poll_wants();
        // A controller plugged in: who plays with it?
        self.watch_controllers();
        // In an online party: the others learn what this device brings (sent only on a change).
        if self.oparty.party.is_some() {
            self.party_changed();
        }
        self.follow_common_file();
        ctx.request_repaint_after(Duration::from_secs(4));
        // Running in the background with a new version installed: restart
        // into it once nothing is going on (no window, game, room or queue).
        if self.self_updated.is_some()
            && self.hidden
            && self.lobby.is_none()
            && self.queue.is_none()
            && self.shots.is_none()
            && self.steam_compat.is_none()
            && !self.games.iter().any(|g| g.running || g.busy.is_some())
        {
            system::restart_in_background(&self.exe);
            // Still here: it could not start; do not try again every frame.
            self.exe = None;
        }
        // A hidden Steam start keeps going (and watching) at the normal pace.
        let compat_waits = self.steam_compat.is_some() && !self.games.iter().any(|g| g.running);
        if self.hidden || self.queue.is_some() || self.games.iter().any(|g| g.busy.is_some()) || self.lobby.is_some() {
            ctx.request_repaint_after(Duration::from_millis(if self.hidden && !compat_waits { 30_000 } else { 100 }));
        }
        // Background mode: the window's X hides instead of quitting.
        if ctx.input(|i| i.viewport().close_requested()) && self.settings.background == Some(true) && !self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
            if !self.settings.hinted_background {
                self.settings.hinted_background = true;
                self.settings.save();
                system::notify(&t("lc-bg-notify-title"), &t("lc-bg-notify"));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.set_ctx(&ctx);
        self.screenshots(&ctx);
        self.apply_scale(&ctx);
        let dialog = self.picker.is_some() || self.first_run || self.confirm_quit || self.party_dialog.is_some();
        // LB/RB and Ctrl+PageUp/PageDown switch tabs, LT refreshes, View
        // chooses the player name, RT quits (not while a dialog is open).
        if !dialog {
            let (prev, next) =
                ctx.input(|i| (i.modifiers.command && i.key_pressed(egui::Key::PageUp), i.modifiers.command && i.key_pressed(egui::Key::PageDown)));
            if self.pad.take(Btn::Lb) || prev {
                self.step_tab(-1);
            }
            if self.pad.take(Btn::Rb) || next {
                self.step_tab(1);
            }
            if self.pad.take(Btn::Lt) {
                self.refresh_page();
            }
            // View (Back): who plays with which controller (2026-11-12).
            if self.pad.take(Btn::View) {
                self.open_party();
            }
            if self.pad.take(Btn::Rt) {
                self.confirm_quit = true;
            }
        }
        // Without a controller there is no Feedback tab (the bar at the bottom is it).
        if self.tab == Tab::Feedback && !self.pad.active() {
            self.tab = Tab::Library;
        }
        // A control focused by the D-pad scrolls into view.
        let focused = ctx.memory(|m| m.focused());
        if focused != self.last_focus {
            self.last_focus = focused;
            if let Some(id) = focused
                && self.pad.last_used.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                crate::nav::want_reveal(&ctx, id);
            }
        }
        egui::Panel::top("top").frame(Frame::new().fill(Color32::from_rgb(14, 14, 25)).inner_margin(Margin::symmetric(14, 10))).show(ui, |ui| self.top_bar(ui));
        // With a controller the feedback box is a tab of its own.
        if !self.pad.active() {
            egui::Panel::bottom("feedback")
                .frame(Frame::new().fill(Color32::from_rgb(14, 14, 25)).inner_margin(Margin::symmetric(14, 8)))
                .show(ui, |ui| self.feedback_bar(ui));
        } else if self.party_dialog.is_some() {
            // "Who plays?" fills the window and shows its own buttons per
            // controller: the page's hints would only be wrong (2026-11-20).
            self.hints_rect = None;
        } else {
            let r = egui::Panel::bottom("hints")
                .frame(Frame::new().fill(Color32::from_rgb(18, 18, 31)).inner_margin(Margin::symmetric(14, 6)))
                .show(ui, |ui| self.hint_bar(ui));
            self.hints_rect = Some(r.response.rect);
        }
        // The D-pad moves only among what the page (or a dialog) draws.
        let before = crate::nav::mark(&ctx);
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(18))).show(ui, |ui| {
            if self.lobby.is_some() {
                self.lobby_view(ui);
                ui.add_space(10.0);
            }
            match (self.tab, self.page.clone()) {
                (Tab::Library, Some(id)) => self.game_page(ui, &id),
                (Tab::Library, None) => self.library(ui),
                (Tab::Rooms, _) => self.rooms_tab(ui),
                (Tab::Ladder, _) => self.ladder_tab(ui),
                (Tab::Mods, _) => self.mods_tab(ui),
                (Tab::Moderation, _) => self.moderation_tab(ui),
                (Tab::Feedback, _) => self.feedback_tab(ui),
                (Tab::Players, _) => self.players_tab(ui),
                (Tab::Settings, _) => self.settings_tab(ui),
                (Tab::Friends, _) => self.friends_tab(ui),
                (Tab::Achievements, _) => self.achievements_tab(ui),
                (Tab::Replays, _) => self.replays_tab(ui),
            }
        });
        let mut scope = crate::nav::since(&ctx, &before);
        let mut in_dialog = false;
        if !self.toasts.is_empty() {
            egui::Area::new(egui::Id::unique("toasts")).anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0)).show(&ctx, |ui| {
                for (t, _) in &self.toasts {
                    Frame::new()
                        .fill(Color32::from_rgb(36, 32, 70))
                        .stroke(Stroke::new(1.0, ACCENT))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(RichText::new(t).color(Color32::WHITE));
                        });
                    ui.add_space(6.0);
                }
            });
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.fetch_bar(&ctx);
        // A dialog on top takes the D-pad.
        type Modal = fn(&mut App, &egui::Context);
        let modals: [(bool, Modal); 5] = [
            (self.first_run, App::first_run_modal),
            (self.picker.is_some(), App::picker_modal),
            (self.confirm_quit, App::quit_modal),
            (self.party_dialog.is_some(), App::party_modal),
            (self.pad_entry.is_some(), App::pad_code_modal),
        ];
        for (open, show) in modals {
            if open {
                let before = crate::nav::mark(&ctx);
                show(self, &ctx);
                scope = crate::nav::since(&ctx, &before);
                in_dialog = true;
            }
        }
        // A dialog dims the page, but its hints stay bright: the bar again, above the dimming.
        if in_dialog
            && self.pad.active()
            && self.party_dialog.is_none()
            && let Some(r) = self.hints_rect
        {
            egui::Area::new(egui::Id::unique("hints-over-dialog")).order(egui::Order::Tooltip).fixed_pos(r.min).interactable(false).show(&ctx, |ui| {
                Frame::new().fill(Color32::from_rgb(18, 18, 31)).inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| {
                    ui.set_width(r.width() - 28.0);
                    ui.set_height(r.height() - 12.0);
                    self.hint_bar(ui);
                });
            });
        }
        crate::nav::forget_reveal(&ctx);
        self.navigate(&ctx, &scope, in_dialog);
        // A ring around what the D-pad focused: text fields and check boxes
        // show their focus too faintly to follow from the couch.
        // From the first frame in controller layout (a Deck), not only after the first press.
        if (self.pad.last_used.is_some() || self.pad.active())
            && let Some(f) = ctx.memory(|m| m.focused())
            && let Some(t) = scope.iter().find(|t| t.id == f)
        {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("pad-focus"))).with_clip_rect(t.ring_clip(6.0));
            p.rect_stroke(t.rect.expand(3.0), CornerRadius::same(10), Stroke::new(2.0, ACCENT2), egui::StrokeKind::Outside);
        }
        // Driving with the controller: no mouse pointer over it all.
        if self.pad.pointer_hidden {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.pad.feed(raw);
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [11.0 / 255.0, 11.0 / 255.0, 20.0 / 255.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::{host_entry_for, host_options, joins_in_lobby, legal_url, parse_catalog, runs_on, watch_button};
    use warpzone_protocol::api::{Audience, Entry, RoomInfo, Spectators, Visibility};
    use warpzone_protocol::descriptor::GameDescriptor;

    #[test]
    fn a_catalog_entry_it_cannot_read_skips_only_that_game() {
        let raw = serde_json::json!([
            {"id": "a", "name": "A", "tagline": "t", "features": {"warp": true}},
            {"id": "b", "name": "B", "tagline": "t", "from_the_future": 1},
            {"id": "broken", "tagline": "no name"},
            {"id": "c", "name": "C", "tagline": "t"}
        ]);
        // A key from a newer server costs the key, not the game.
        let ids: Vec<String> = parse_catalog(&raw).into_iter().map(|d| d.id).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert!(super::warps(&parse_catalog(&raw)[0]));
        assert!(parse_catalog(&serde_json::json!({"not": "a list"})).is_empty());
    }

    #[test]
    fn pressing_a_button_keeps_its_size() {
        // egui pays for a frame's stroke out of its padding, which is whole
        // pixels: a fractional stroke resizes the button when it is pressed
        // (the tabs jumped).
        let ctx = eframe::egui::Context::default();
        super::style(&ctx);
        let v = ctx.global_style().visuals.clone();
        for w in [&v.widgets.noninteractive, &v.widgets.inactive, &v.widgets.hovered, &v.widgets.active, &v.widgets.open] {
            assert_eq!(w.bg_stroke.width.fract(), 0.0, "{w:?}");
            assert_eq!(w.expansion.fract(), 0.0, "{w:?}");
        }
    }

    fn room(spectators: Spectators) -> RoomInfo {
        RoomInfo {
            since: Default::default(),
            id: "r".into(),
            game: "g".into(),
            game_version: "1".into(),
            rules: None,
            name: "n".into(),
            host: "h".into(),
            players: 1,
            max_players: 4,
            visibility: Visibility::Public,
            entry: Entry::Open,
            audience: Audience::default(),
            ranked: false,
            staged: false,
            lockfile: None,
            preset: None,
            metadata: Default::default(),
            members: vec!["h".into()],
            created: 0,
            server: None,
            spectators,
            spectator_delay_s: 0,
            max_spectators: 2,
            spectator_count: 0,
            local_players: Vec::new(),
        }
    }

    #[test]
    fn who_gets_a_watch_button() {
        assert_eq!(watch_button(&room(Spectators::Nobody), true, true), None);
        assert_eq!(watch_button(&room(Spectators::Everyone), true, false), Some(true));
        assert_eq!(watch_button(&room(Spectators::Everyone), false, true), None, "the game must be able to");
        assert_eq!(watch_button(&room(Spectators::Friends), true, false), None);
        assert_eq!(watch_button(&room(Spectators::Friends), true, true), Some(true));
        let full = RoomInfo { spectator_count: 2, ..room(Spectators::Everyone) };
        assert_eq!(watch_button(&full, true, false), Some(false));
        let lobby = RoomInfo { staged: true, ..room(Spectators::Everyone) };
        assert_eq!(watch_button(&lobby, true, true), None, "a tier-0 lobby room streams nothing");
    }

    #[test]
    fn a_tier0_games_own_room_is_joined_in_the_game() {
        let base = "id = \"g\"\nname = \"G\"\ntagline = \"t\"\ntier = 0\n";
        let plain: GameDescriptor = toml::from_str(base).unwrap();
        let joins: GameDescriptor = toml::from_str(&format!("{base}[launch]\njoin = [\"--warpzone-join\", \"{{room}}\"]\n")).unwrap();
        assert!(joins_in_lobby(&plain, true));
        assert!(joins_in_lobby(&plain, false), "no [launch] join: nothing to hand over to");
        assert!(joins_in_lobby(&joins, true), "the launcher's lobby room");
        assert!(!joins_in_lobby(&joins, false), "the game's own running-match room (VERA20k)");
        let tier1: GameDescriptor = toml::from_str("id = \"g\"\nname = \"G\"\ntagline = \"t\"\ntier = 1\n").unwrap();
        assert!(!joins_in_lobby(&tier1, false));
    }

    #[test]
    fn host_options_carry_the_lobby_choice() {
        let v: serde_json::Value = serde_json::from_str(&host_options(Visibility::Friends, Entry::Open, Spectators::Friends)).unwrap();
        assert_eq!(v["visibility"], "friends");
        assert_eq!(v["spectators"], "friends");
    }

    #[test]
    fn a_friends_only_room_has_no_code() {
        assert_eq!(host_entry_for(Visibility::Friends, Entry::Code), Entry::Open);
        assert_eq!(host_entry_for(Visibility::Friends, Entry::Approve), Entry::Approve);
        assert_eq!(host_entry_for(Visibility::Unlisted, Entry::Code), Entry::Code);
        let o: serde_json::Value = serde_json::from_str(&host_options(Visibility::Friends, Entry::Code, Spectators::Everyone)).unwrap();
        assert_eq!(o, serde_json::json!({"visibility": "friends", "entry": "open", "spectators": "everyone"}));
    }

    #[test]
    fn the_legal_page_is_on_the_server_in_use() {
        assert_eq!(legal_url("https://warpzone.gg/"), "https://warpzone.gg/legal");
        assert_eq!(legal_url("http://127.0.0.1:2998"), "http://127.0.0.1:2998/legal");
    }

    /// Every character of every catalog has a glyph in the fonts of its family: no
    /// tofu in any language, in plain text or in titles. Cyrillic must not depend on
    /// the Chinese font, whose Cyrillic would look out of place.
    #[test]
    fn no_text_of_ours_is_missing_from_the_fonts() {
        use ab_glyph::{Font, FontRef};
        let defs = eframe::egui::FontDefinitions::default();
        let ubuntu = defs.font_data["Ubuntu-Light"].font.clone();
        let ubuntu = FontRef::try_from_slice((*ubuntu).as_ref()).unwrap();
        let russo = FontRef::try_from_slice(crate::art::DISPLAY_FONT).unwrap();
        let noto = FontRef::try_from_slice(crate::art::CJK_FONT).unwrap();
        let has = |f: &FontRef<'_>, c: char| f.glyph_id(c).0 != 0;
        let mut texts: Vec<(String, String)> = crate::tr::CATALOGS.iter().map(|(l, s)| (l.to_string(), s.to_string())).collect();
        texts.extend(
            [
                ("kit-de", include_str!("../../kit/i18n/de.ftl")),
                ("kit-ru", include_str!("../../kit/i18n/ru.ftl")),
                ("kit-zh", include_str!("../../kit/i18n/zh-Hans.ftl")),
            ]
            .map(|(l, s)| (l.to_string(), s.to_string())),
        );
        texts.push(("names".to_string(), crate::common_settings::LANGUAGES.iter().map(|l| l.1).collect::<Vec<_>>().join(" ")));
        // What Who plays? paints itself: any font of the proportional family (the emoji fonts too).
        let fonts = super::font_definitions();
        let family: Vec<FontRef<'_>> = fonts.families[&eframe::egui::FontFamily::Proportional]
            .iter()
            .filter_map(|n| fonts.font_data.get(n))
            .filter_map(|d| FontRef::try_from_slice((*d.font).as_ref()).ok())
            .collect();
        for c in crate::party::DRAWN_SYMBOLS.chars() {
            assert!(family.iter().any(|f| has(f, c)), "Who plays?: {c} (U+{:04X}) has no glyph", c as u32);
        }
        for (lang, text) in texts {
            // Comments are not shown; what is in a value is.
            let shown: String = text.lines().filter(|l| !l.starts_with('#')).collect();
            for c in shown.chars().filter(|c| !c.is_control()) {
                assert!(has(&ubuntu, c) || has(&noto, c), "{lang}: {c} (U+{:04X}) has no glyph in the text fonts", c as u32);
                assert!(has(&russo, c) || has(&ubuntu, c) || has(&noto, c), "{lang}: {c} (U+{:04X}) has no glyph for titles", c as u32);
                if ('\u{400}'..='\u{4FF}').contains(&c) {
                    assert!(has(&ubuntu, c) && has(&russo, c), "{lang}: {c} needs Ubuntu Light and Russo One");
                }
            }
        }
        // What Traditional Chinese looks like: the font stands in for it too.
        assert!("繁體中文遊戲設定".chars().all(|c| has(&noto, c)));
    }

    /// No symbol the code writes into a label is missing from the fonts either
    /// (2026-11-20: "👤 name ⏷" on the player switch showed as boxes). Drawn
    /// icons go through the painter; a character outside a comment must have a glyph.
    #[test]
    fn no_symbol_in_the_code_is_missing_from_the_fonts() {
        use ab_glyph::{Font, FontRef};
        let fonts = super::font_definitions();
        let family: Vec<FontRef<'_>> = fonts.families[&eframe::egui::FontFamily::Proportional]
            .iter()
            .filter_map(|n| fonts.font_data.get(n))
            .filter_map(|d| FontRef::try_from_slice((*d.font).as_ref()).ok())
            .collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for (i, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                // A trailing comment, unless the // is inside a string.
                let code = match line.find("//") {
                    Some(k) if !line[..k].contains('"') => &line[..k],
                    _ => line,
                };
                for c in code.chars().filter(|c| !c.is_ascii() && !c.is_control()) {
                    if !family.iter().any(|f| f.glyph_id(c).0 != 0) {
                        missing.push(format!("{}:{} {c} (U+{:04X})", path.file_name().unwrap().to_string_lossy(), i + 1, c as u32));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "no glyph for: {missing:?}");
    }

    #[test]
    fn every_font_is_loaded_for_every_family() {
        let f = super::font_definitions();
        for fam in [eframe::egui::FontFamily::Proportional, eframe::egui::FontFamily::Monospace, eframe::egui::FontFamily::Name("display".into())] {
            assert!(f.families[&fam].iter().any(|n| n == "noto-sc"), "{fam:?}");
        }
    }

    #[test]
    fn only_games_with_a_build_for_here() {
        let a = |ks: &[&str]| ks.iter().map(|k| (k.to_string(), "x".to_string())).collect();
        // OpenTS: Windows only.
        assert!(!runs_on(&a(&["windows"]), "linux") && !runs_on(&a(&["windows"]), "deck") && runs_on(&a(&["windows"]), "windows"));
        // The Deck takes the Linux build; Linux and the Deck an AppImage.
        assert!(runs_on(&a(&["linux"]), "deck") && runs_on(&a(&["appimage"]), "linux") && runs_on(&a(&["appimage"]), "deck"));
        assert!(!runs_on(&a(&["deck"]), "linux"));
        // Android-only: on no desktop.
        assert!(!runs_on(&a(&["android"]), "linux") && !runs_on(&a(&["android"]), "windows"));
        // macOS takes only a macOS build.
        assert!(runs_on(&a(&["macos"]), "macos") && !runs_on(&a(&["linux", "appimage", "windows"]), "macos") && !runs_on(&a(&["macos"]), "linux"));
    }
}

/// Markdown release notes, readable: headings bold, bullets as •, links by
/// their label, `**`/`` ` `` dropped. At most `max` lines, then "…".
/// A path as players write it: the home folder as `~`.
pub fn tilde(p: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(h) if !h.as_os_str().is_empty() && p.starts_with(&h) => format!("~/{}", p.strip_prefix(&h).unwrap().display()),
        _ => p.display().to_string(),
    }
}

fn release_notes(ui: &mut egui::Ui, md: &str, max: usize) {
    // Notes are often wrapped by hand: a line that continues the one before
    // (no bullet, no heading) joins it, so the text uses the card's width.
    let mut joined: Vec<String> = Vec::new();
    for l in md.trim().lines() {
        let b = l.trim_start();
        let cont = !b.is_empty()
            && !b.starts_with("- ")
            && !b.starts_with("* ")
            && !b.starts_with('#')
            && joined.last().is_some_and(|p| !p.trim().is_empty() && !p.trim_start().starts_with('#'));
        if cont {
            let p = joined.last_mut().unwrap();
            p.push(' ');
            p.push_str(b.trim_end());
        } else {
            joined.push(l.to_string());
        }
    }
    let lines: Vec<&str> = joined.iter().map(|s| s.as_str()).collect();
    for (i, line) in lines.iter().enumerate() {
        if i == max {
            ui.label(RichText::new("…").size(13.5).color(MUTED));
            break;
        }
        let t = line.trim_end();
        if t.trim().is_empty() {
            ui.add_space(3.0);
            continue;
        }
        if let Some(h) = t.strip_prefix('#') {
            ui.label(RichText::new(notes_inline(h.trim_start_matches('#').trim())).size(14.0).strong());
            continue;
        }
        let indent = t.len() - t.trim_start().len();
        let body = t.trim_start();
        if let Some(item) = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0 + 6.0 * indent as f32);
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("•").size(13.5));
                ui.label(RichText::new(notes_inline(item)).size(13.5));
            });
        } else {
            ui.label(RichText::new(notes_inline(body)).size(13.5));
        }
    }
}

/// Inline Markdown as plain text: `[label](url)` becomes label, `**` and `` ` `` go.
fn notes_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        match after.find("](").and_then(|close| after[close + 2..].find(')').map(|end| (close, close + 2 + end))) {
            Some((close, end)) => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..close]);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..open + 1]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

#[cfg(test)]
mod theme_tests {
    use eframe::egui;

    /// A system in light mode keeps the launcher's dark style and bright text.
    #[test]
    fn light_system_keeps_the_dark_style() {
        for system in [None, Some(egui::Theme::Light), Some(egui::Theme::Dark)] {
            let ctx = egui::Context::default();
            super::style(&ctx);
            let input = || egui::RawInput { system_theme: system, ..Default::default() };
            for _ in 0..2 {
                ctx.run_ui(input(), |_| {}).textures_delta.clear();
            }
            let v = ctx.global_style().visuals.clone();
            assert!(v.dark_mode, "{system:?}");
            assert_eq!(v.panel_fill, super::BG, "{system:?}");
            assert_eq!(v.text_color(), egui::Color32::from_rgb(214, 214, 230), "{system:?}");
        }
    }
}

#[cfg(test)]
mod notes_tests {
    #[test]
    fn inline_markdown_reads_as_text() {
        assert_eq!(super::notes_inline("See [the guide](https://x/y) and **this** `code`"), "See the guide and this code");
        assert_eq!(super::notes_inline("a [b] c"), "a [b] c");
    }
}

/// A game that got a new id: `saves/<player>/<old>` and `replays/<old>` under
/// `home` become `<new>`, unless the new one is there already.
fn move_renamed(home: &std::path::Path, old: &str, new: &str) {
    let ok = |id: &str| warpzone_protocol::names::valid_game_id(id);
    if !ok(old) || !ok(new) || old == new {
        return;
    }
    let mut pairs = vec![(home.join("replays").join(old), home.join("replays").join(new))];
    if let Ok(players) = std::fs::read_dir(home.join("saves")) {
        pairs.extend(players.flatten().map(|p| (p.path().join(old), p.path().join(new))));
    }
    for (from, to) in pairs {
        if from.is_dir() && !to.exists() {
            match std::fs::rename(&from, &to) {
                Ok(()) => log::info!("{} -> {}", from.display(), to.display()),
                Err(e) => log::warn!("{}: {e}", from.display()),
            }
        }
    }
}

#[cfg(test)]
mod rename_tests {
    #[test]
    fn saves_and_replays_follow_a_new_game_id() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        for d in ["saves/p1/old-game", "saves/p2/new-game", "saves/p2/old-game", "replays/old-game"] {
            std::fs::create_dir_all(h.join(d)).unwrap();
        }
        super::move_renamed(h, "old-game", "new-game");
        assert!(h.join("saves/p1/new-game").is_dir() && !h.join("saves/p1/old-game").exists());
        // p2 has the new one already: nothing is overwritten.
        assert!(h.join("saves/p2/old-game").is_dir());
        assert!(h.join("replays/new-game").is_dir());
    }
}
