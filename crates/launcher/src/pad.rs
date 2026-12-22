//! Controller navigation, so the launcher feels native on the Steam Deck and
//! from the couch. A thread owns the gamepads and wakes the UI, so buttons
//! work even while nothing else is happening on screen.
//!
//! | Pad | Does |
//! |---|---|
//! | D-pad / left stick | move the focus to the next control in that direction, within the page (held: repeats) |
//! | A (south) | activate (Enter) |
//! | B (east) | back (Escape) |
//! | X (west) | page action: library filter *Installed / All games* |
//! | Y (north) | page action: play or install the focused game |
//! | LB / RB | previous / next tab |
//! | LT | refresh the page |
//! | RT | quit (asks first) |
//! | View (select) | player name |
//! | Start (menu) | options of the focused game (change artwork) |
//!
//! While a controller code is being entered (`capture`, see `padcode.rs`),
//! the D-pad and A/B/X/Y are the code's symbols instead, View deletes the
//! last one and Start closes the entry.
//!
//! The D-pad never reaches the tab bar or the bars at the bottom: the app
//! moves the focus itself (`nav.rs`) among the controls of the page or the
//! open dialog. The hint bar at the bottom shows the buttons as glyphs
//! whenever a controller is connected. Any button hides the mouse pointer and
//! its hover highlight until the mouse moves again.

use eframe::egui::{self, Event, Key, Modifiers, RawInput};
use gilrs::{Axis, Button, EventType, Gilrs};
use warpzone_core::controllers::canonical_guid;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Buttons with a meaning of their own (A and B become Enter and Escape).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    View,
    Start,
}

enum Msg {
    Dir(Dir),
    Key(Key),
    Btn(Btn),
    /// A press of one of the eight code buttons (sent next to its usual
    /// meaning; `feed` keeps one of the two).
    Code(u8),
    Connected(usize),
    /// The connected controllers, `(device, label)` as in [`PadEvent`].
    Devices(Vec<(String, String)>),
    /// A press on a particular controller (the party picker, party.rs).
    Raw(PadEvent),
}

/// A physical input of one controller, for the party picker: every button
/// and each stick's four directions ([`crate::party::wp_button`] makes them
/// the kit's `WpButton`s of the one big controller).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Raw {
    A,
    B,
    X,
    Y,
    Up,
    Right,
    Down,
    Left,
    Lb,
    Rb,
    Lt,
    Rt,
    View,
    Start,
    /// A stick pressed in.
    Ls,
    Rs,
    /// A stick tilted (in "Who plays?" the stick is a button; while typing
    /// the left one moves the cursor).
    LsTilt(Dir),
    RsTilt(Dir),
}

/// [`Raw`] with the controller it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadEvent {
    /// `pad:<SDL GUID>#<n>`: the n-th connected controller of that model.
    pub device: String,
    /// "1 · Steam Deck Controller".
    pub label: String,
    pub raw: Raw,
}

pub struct Pad {
    rx: Option<Receiver<Msg>>,
    /// Controllers connected now.
    pub connected: usize,
    /// When a controller was last used (the hint bar and focus follow it).
    pub last_used: Option<Instant>,
    /// Buttons pressed since the last frame, for the pages to consume.
    pressed: Vec<Btn>,
    /// Directions since the last frame, for the app to move the focus with.
    moves: Vec<Dir>,
    /// A direction came in while nothing on the page had the focus: the
    /// page should focus its natural first control.
    pub wants_focus: bool,
    /// Set by a page change made with the controller: focus the new page's
    /// first control in the next frame.
    pub focus_next: bool,
    /// Scripted directions (screenshots of controller navigation), one
    /// every 400 ms.
    pub script: Vec<Dir>,
    script_at: Option<Instant>,
    /// The controller was used after the mouse: the pointer is gone (no
    /// hover highlights) and hidden until the mouse or touch moves again.
    pub pointer_hidden: bool,
    /// A controller code is being entered: the D-pad and face buttons are
    /// its symbols (`codes`), not navigation.
    pub capture: bool,
    /// Code symbols (names::PAD_SYMBOLS) pressed since the last frame.
    codes: Vec<u8>,
    /// The party picker is open: every controller's presses are its own
    /// ([`Pad::take_raw`]), nothing navigates.
    pub party: bool,
    raws: Vec<PadEvent>,
    /// The controllers connected now, `(device, label)`, in gilrs order.
    pub devices: Vec<(String, String)>,
    /// The controller thread has said which are connected.
    pub devices_known: bool,
}

const REPEAT_DELAY: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(120);

fn stick(v: f32, neg: Dir, pos: Dir) -> Option<Dir> {
    if v > 0.6 {
        Some(pos)
    } else if v < -0.6 {
        Some(neg)
    } else {
        None
    }
}

fn run(tx: Sender<Msg>, wake: impl Fn()) {
    let Ok(mut g) = Gilrs::new() else { return };
    let devices = |g: &Gilrs| Msg::Devices(g.gamepads().filter(|(_, p)| seen(g, p)).map(|(id, _)| describe(g, id)).collect());
    let _ = tx.send(Msg::Connected(g.gamepads().filter(|(_, p)| seen(&g, p)).count()));
    let _ = tx.send(devices(&g));
    wake();
    // The direction being held and when it repeats next.
    let mut held: Option<(Dir, Instant)> = None;
    let (mut sx, mut sy): (Option<Dir>, Option<Dir>) = (None, None);
    // Each controller's sticks, for the party picker: [LX, LY, RX, RY].
    let mut sticks: std::collections::HashMap<gilrs::GamepadId, [Option<Dir>; 4]> = Default::default();
    loop {
        let wait = held.map(|(_, at)| at.saturating_duration_since(Instant::now())).unwrap_or(Duration::from_secs(1));
        let mut out: Vec<Msg> = Vec::new();
        if let Some(ev) = g.next_event_blocking(Some(wait))
            && (matches!(ev.event, EventType::Connected | EventType::Disconnected) || seen(&g, &g.gamepad(ev.id)))
        {
            let press = |d: Dir, held: &mut Option<(Dir, Instant)>, out: &mut Vec<Msg>| {
                out.push(Msg::Dir(d));
                *held = Some((d, Instant::now() + REPEAT_DELAY));
            };
            if let EventType::ButtonPressed(b, _) = ev.event
                && let Some(sym) = code_symbol(b)
            {
                out.push(Msg::Code(sym));
            }
            let raw = match ev.event {
                EventType::ButtonPressed(b, _) => raw_button(b),
                EventType::AxisChanged(axis, v, _) => {
                    let i = match axis {
                        Axis::LeftStickX => 0,
                        Axis::LeftStickY => 1,
                        Axis::RightStickX => 2,
                        Axis::RightStickY => 3,
                        _ => 4,
                    };
                    let slot = sticks.entry(ev.id).or_default();
                    match i {
                        4 => None,
                        _ => {
                            let now = if i % 2 == 0 { stick(v, Dir::Left, Dir::Right) } else { stick(v, Dir::Down, Dir::Up) };
                            if now.is_some() && now != slot[i] {
                                slot[i] = now;
                                now.map(|d| if i < 2 { Raw::LsTilt(d) } else { Raw::RsTilt(d) })
                            } else {
                                if now.is_none() && v.abs() < 0.3 {
                                    slot[i] = None;
                                }
                                None
                            }
                        }
                    }
                }
                _ => None,
            };
            if let Some(raw) = raw {
                let (device, label) = describe(&g, ev.id);
                out.push(Msg::Raw(PadEvent { device, label, raw }));
            }
            match ev.event {
                EventType::ButtonPressed(b, _) => match b {
                    Button::DPadUp => press(Dir::Up, &mut held, &mut out),
                    Button::DPadDown => press(Dir::Down, &mut held, &mut out),
                    Button::DPadLeft => press(Dir::Left, &mut held, &mut out),
                    Button::DPadRight => press(Dir::Right, &mut held, &mut out),
                    Button::South => out.push(Msg::Key(Key::Enter)),
                    Button::East => out.push(Msg::Key(Key::Escape)),
                    Button::West => out.push(Msg::Btn(Btn::X)),
                    Button::North => out.push(Msg::Btn(Btn::Y)),
                    Button::LeftTrigger => out.push(Msg::Btn(Btn::Lb)),
                    Button::RightTrigger => out.push(Msg::Btn(Btn::Rb)),
                    Button::LeftTrigger2 => out.push(Msg::Btn(Btn::Lt)),
                    Button::RightTrigger2 => out.push(Msg::Btn(Btn::Rt)),
                    Button::Select => out.push(Msg::Btn(Btn::View)),
                    Button::Start => out.push(Msg::Btn(Btn::Start)),
                    _ => {}
                },
                EventType::ButtonReleased(b, _) => {
                    let d = match b {
                        Button::DPadUp => Some(Dir::Up),
                        Button::DPadDown => Some(Dir::Down),
                        Button::DPadLeft => Some(Dir::Left),
                        Button::DPadRight => Some(Dir::Right),
                        _ => None,
                    };
                    if d.is_some() && held.map(|h| h.0) == d {
                        held = None;
                    }
                }
                EventType::AxisChanged(axis @ (Axis::LeftStickX | Axis::LeftStickY), v, _) => {
                    // gilrs: up and right are positive.
                    let (slot, now) = match axis {
                        Axis::LeftStickX => (&mut sx, stick(v, Dir::Left, Dir::Right)),
                        _ => (&mut sy, stick(v, Dir::Down, Dir::Up)),
                    };
                    // Hysteresis: a direction ends only once the stick is back near the middle.
                    if let Some(d) = now
                        && now != *slot
                    {
                        *slot = now;
                        press(d, &mut held, &mut out);
                    } else if now.is_none() && v.abs() < 0.3 && slot.is_some() {
                        if held.map(|h| h.0) == *slot {
                            held = None;
                        }
                        *slot = None;
                    }
                }
                EventType::Connected | EventType::Disconnected => {
                    out.push(Msg::Connected(g.gamepads().filter(|(_, p)| seen(&g, p)).count()));
                    out.push(devices(&g));
                }
                _ => {}
            }
        }
        if let Some((d, at)) = held
            && Instant::now() >= at
        {
            out.push(Msg::Dir(d));
            held = Some((d, Instant::now() + REPEAT_EVERY));
        }
        if !out.is_empty() {
            for m in out {
                if tx.send(m).is_err() {
                    return;
                }
            }
            wake();
        }
    }
}

/// A button as the party picker sees it.
fn raw_button(b: Button) -> Option<Raw> {
    Some(match b {
        Button::South => Raw::A,
        Button::East => Raw::B,
        Button::West => Raw::X,
        Button::North => Raw::Y,
        Button::DPadUp => Raw::Up,
        Button::DPadRight => Raw::Right,
        Button::DPadDown => Raw::Down,
        Button::DPadLeft => Raw::Left,
        Button::LeftThumb => Raw::Ls,
        Button::RightThumb => Raw::Rs,
        Button::LeftTrigger => Raw::Lb,
        Button::RightTrigger => Raw::Rb,
        Button::LeftTrigger2 => Raw::Lt,
        Button::RightTrigger2 => Raw::Rt,
        Button::Select => Raw::View,
        Button::Start => Raw::Start,
        _ => return None,
    })
}

/// A controller's device id (`pad:<SDL GUID>#<n>`, n counting the connected
/// controllers of the same model) and its name for the picker.
///
/// The id is the one the games make for the same controller (2026-12-05: on
/// a Steam Deck with several controllers a game sometimes played with
/// another one than the launcher had seated): the GUID canonical (SDL's
/// name CRC zeroed, [`canonical_guid`]), and n counted in the order of the
/// event nodes, as SDL numbers Steam's virtual gamepads (all one GUID).
fn describe(g: &Gilrs, id: gilrs::GamepadId) -> (String, String) {
    let pad = g.gamepad(id);
    let guid = canonical_guid(&hex::encode(pad.uuid()));
    let order = |id: gilrs::GamepadId| (node_number(g, id), usize::from(id));
    let n = g.gamepads().filter(|(other, p)| seen(g, p) && order(*other) < order(id) && canonical_guid(&hex::encode(p.uuid())) == guid).count();
    (format!("pad:{guid}#{n}"), format!("{} · {}", usize::from(id) + 1, pad.name()))
}

/// The number of a controller's event node (`/dev/input/event12` → 12).
#[cfg(target_os = "linux")]
fn node_number(g: &Gilrs, id: gilrs::GamepadId) -> u32 {
    use gilrs::LinuxGamepadExt;
    let pad = g.gamepad(id);
    pad.devpath().to_str().and_then(|p| p.rsplit_once("event")).and_then(|(_, n)| n.parse().ok()).unwrap_or(u32::MAX)
}

#[cfg(not(target_os = "linux"))]
fn node_number(_: &Gilrs, _: gilrs::GamepadId) -> u32 {
    0
}

/// SDL's `SDL_GAMECONTROLLER_IGNORE_DEVICES` / `…_EXCEPT` lists
/// (`0x28DE/0x1205,…`): Steam sets them for the programs it starts, so
/// that games see only its virtual gamepads and not the physical
/// controllers behind them as well.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ignore {
    ignore: Vec<(u16, u16)>,
    except: Option<Vec<(u16, u16)>>,
}

impl Ignore {
    fn from_env() -> Ignore {
        Ignore::parse(std::env::var("SDL_GAMECONTROLLER_IGNORE_DEVICES").ok().as_deref(), std::env::var("SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT").ok().as_deref())
    }

    fn parse(ignore: Option<&str>, except: Option<&str>) -> Ignore {
        fn list(s: &str) -> Vec<(u16, u16)> {
            let hex = |x: &str| u16::from_str_radix(x.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
            s.split(',').filter_map(|e| e.split_once('/')).filter_map(|(v, p)| Some((hex(v)?, hex(p)?))).collect()
        }
        Ignore { ignore: ignore.map(list).unwrap_or_default(), except: except.map(list).filter(|l| !l.is_empty()) }
    }

    fn ignores(&self, vid_pid: Option<(u16, u16)>) -> bool {
        let Some(v) = vid_pid else { return false };
        match &self.except {
            Some(keep) => !keep.contains(&v),
            None => self.ignore.contains(&v),
        }
    }
}

static IGNORE: std::sync::OnceLock<Ignore> = std::sync::OnceLock::new();

/// A controller the games see too: not one Steam hides from them (unless
/// it hides every one there is, when the virtual gamepads cannot be read).
fn seen(g: &Gilrs, p: &gilrs::Gamepad) -> bool {
    let ig = IGNORE.get_or_init(Ignore::from_env);
    let hidden = |p: &gilrs::Gamepad| ig.ignores(p.vendor_id().zip(p.product_id()));
    !hidden(p) || g.gamepads().all(|(_, q)| hidden(&q))
}

/// The controller-code symbol of a button (names::PAD_SYMBOLS order).
fn code_symbol(b: Button) -> Option<u8> {
    Some(match b {
        Button::DPadUp => 0,
        Button::DPadRight => 1,
        Button::DPadDown => 2,
        Button::DPadLeft => 3,
        Button::South => 4,
        Button::East => 5,
        Button::West => 6,
        Button::North => 7,
        _ => return None,
    })
}

/// Is this a Steam Deck (or Steam's Game Mode)? Then the hints show from the start.
pub fn steam_deck() -> bool {
    std::env::var("SteamDeck").is_ok_and(|v| v == "1")
        || std::env::var_os("SteamGamepadUI").is_some()
        || std::fs::read_to_string("/sys/devices/virtual/dmi/id/board_vendor").is_ok_and(|v| v.trim() == "Valve")
}

/// Running in gamescope (the Steam Deck's Game Mode)? There the window is
/// fullscreen (2026-12-05): gamescope scales a window to its output keeping
/// the aspect, so the 1280×800 window filled a 1920×1080 output set for
/// Warpzone only as 16:10 with black bars, where the games, fullscreen,
/// fill all of it.
pub fn gamescope() -> bool {
    std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() || std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.eq_ignore_ascii_case("gamescope"))
}

impl Pad {
    /// Start reading controllers; `ctx` is woken for every button.
    pub fn start(ctx: egui::Context) -> Pad {
        let (tx, rx) = channel();
        std::thread::Builder::new().name("gamepads".into()).spawn(move || run(tx, move || ctx.request_repaint())).ok();
        Pad {
            rx: Some(rx),
            connected: 0,
            last_used: None,
            pressed: Vec::new(),
            moves: Vec::new(),
            wants_focus: false,
            focus_next: false,
            script: Vec::new(),
            script_at: None,
            pointer_hidden: false,
            capture: false,
            codes: Vec::new(),
            party: false,
            raws: Vec::new(),
            devices: Vec::new(),
            devices_known: false,
        }
    }

    /// Code symbols pressed since the last frame (consumes them).
    pub fn take_codes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.codes)
    }

    /// Presses on particular controllers since the last frame (consumes them).
    pub fn take_raw(&mut self) -> Vec<PadEvent> {
        std::mem::take(&mut self.raws)
    }

    /// Show controller hints: a controller is connected, or this is a Deck.
    pub fn active(&self) -> bool {
        self.connected > 0 || self.last_used.is_some() || steam_deck()
    }

    /// Was `b` pressed this frame? (Consumes it.)
    pub fn take(&mut self, b: Btn) -> bool {
        let n = self.pressed.len();
        self.pressed.retain(|x| *x != b);
        self.pressed.len() != n
    }

    /// The directions pressed since the last frame (consumes them).
    pub fn take_moves(&mut self) -> Vec<Dir> {
        std::mem::take(&mut self.moves)
    }

    fn key(raw: &mut RawInput, key: Key) {
        for pressed in [true, false] {
            raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
        }
    }

    /// Turn this frame's controller input into keys, page buttons and moves.
    pub fn feed(&mut self, raw: &mut RawInput) {
        self.pressed.clear();
        self.moves.clear();
        self.codes.clear();
        self.raws.clear();
        self.wants_focus = std::mem::take(&mut self.focus_next);
        if raw.events.iter().any(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. } | Event::Touch { .. })) {
            self.pointer_hidden = false;
        }
        let used = self.last_used;
        if !self.script.is_empty() && self.script_at.is_none_or(|t| t.elapsed() > Duration::from_millis(400)) {
            self.script_at = Some(Instant::now());
            let d = self.script.remove(0);
            self.last_used = Some(Instant::now());
            self.moves.push(d);
        }
        let Some(rx) = self.rx.take() else { return };
        // The pad is shared with the games: while another window has the
        // focus (a game is running), its buttons are not for us.
        let mine = raw.focused;
        while let Ok(m) = rx.try_recv() {
            if !mine && !matches!(m, Msg::Connected(_) | Msg::Devices(_)) {
                continue;
            }
            if !matches!(m, Msg::Connected(_) | Msg::Devices(_)) {
                self.last_used = Some(Instant::now());
            }
            match m {
                Msg::Raw(e) if self.party => self.raws.push(e),
                Msg::Raw(_) => {}
                // The party picker: only the controllers' own presses.
                Msg::Code(_) | Msg::Dir(_) | Msg::Key(_) | Msg::Btn(_) if self.party => {}
                Msg::Code(c) if self.capture => self.codes.push(c),
                Msg::Code(_) => {}
                // While capturing, the code buttons mean nothing else.
                Msg::Dir(_) | Msg::Key(Key::Enter | Key::Escape) | Msg::Btn(Btn::X | Btn::Y) if self.capture => {}
                Msg::Connected(n) => self.connected = n,
                Msg::Devices(d) => {
                    self.devices = d;
                    self.devices_known = true;
                }
                Msg::Key(k) => Self::key(raw, k),
                Msg::Btn(b) => self.pressed.push(b),
                Msg::Dir(d) => self.moves.push(d),
            }
        }
        self.rx = Some(rx);
        // A button was pressed: egui forgets where the pointer is, so what
        // it rests on no longer lights up next to the focus.
        if self.last_used != used && !self.pointer_hidden {
            self.pointer_hidden = true;
            raw.events.push(Event::PointerGone);
        }
    }
}

/// A controller button as the Deck and Xbox pads label it.
#[derive(Clone, Copy)]
pub enum Glyph {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    Menu,
    View,
    Dpad,
    /// D-pad directions, for controller codes.
    Up,
    Right,
    Down,
    Left,
}

impl Glyph {
    /// The glyph of a controller-code symbol (names::PAD_SYMBOLS order).
    pub fn of_code(sym: u8) -> Glyph {
        [Glyph::Up, Glyph::Right, Glyph::Down, Glyph::Left, Glyph::A, Glyph::B, Glyph::X, Glyph::Y][sym as usize & 7]
    }
}

/// Draw a button glyph (a filled disc or a shoulder-button pill).
pub fn glyph(ui: &mut egui::Ui, g: Glyph, size: f32) -> egui::Response {
    use egui::Vec2;
    let w = match g {
        Glyph::Lb | Glyph::Rb | Glyph::Lt | Glyph::Rt => size * 1.7,
        _ => size,
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, size), egui::Sense::hover());
    paint_glyph(ui.painter(), rect, g, size);
    resp
}

/// Draw a glyph into `rect` (as [`glyph`] does), for widgets that lay out
/// their own buttons (the party picker's controller).
pub fn paint_glyph(p: &egui::Painter, rect: egui::Rect, g: Glyph, size: f32) {
    use egui::{Color32, CornerRadius, FontId, Stroke, Vec2, pos2};
    let (letter, ring) = match g {
        Glyph::A => ("A", Color32::from_rgb(88, 196, 96)),
        Glyph::B => ("B", Color32::from_rgb(232, 84, 84)),
        Glyph::X => ("X", Color32::from_rgb(80, 140, 240)),
        Glyph::Y => ("Y", Color32::from_rgb(240, 196, 60)),
        Glyph::Lb => ("LB", Color32::from_rgb(170, 170, 200)),
        Glyph::Rb => ("RB", Color32::from_rgb(170, 170, 200)),
        Glyph::Lt => ("LT", Color32::from_rgb(170, 170, 200)),
        Glyph::Rt => ("RT", Color32::from_rgb(170, 170, 200)),
        _ => ("", Color32::from_rgb(170, 170, 200)),
    };
    let fill = Color32::from_rgb(38, 38, 58);
    let c = rect.center();
    match g {
        Glyph::Lb | Glyph::Rb | Glyph::Lt | Glyph::Rt => {
            p.rect(rect, CornerRadius::same((size / 2.0) as u8), fill, Stroke::new(1.5, ring), egui::StrokeKind::Inside);
        }
        _ => {
            p.circle(c, size / 2.0 - 0.5, fill, Stroke::new(1.5, ring));
        }
    }
    match g {
        Glyph::Menu => {
            for dy in [-3.5, 0.0, 3.5] {
                p.line_segment([pos2(c.x - 4.5, c.y + dy), pos2(c.x + 4.5, c.y + dy)], Stroke::new(1.6, Color32::WHITE));
            }
        }
        Glyph::View => {
            // Two overlapping windows, as on the Deck's and Xbox pads' View button.
            let s = size * 0.2;
            p.rect_stroke(
                egui::Rect::from_center_size(c + Vec2::new(-s * 0.4, -s * 0.4), Vec2::splat(s * 1.9)),
                CornerRadius::same(1),
                Stroke::new(1.4, Color32::WHITE),
                egui::StrokeKind::Middle,
            );
            p.rect_filled(egui::Rect::from_center_size(c + Vec2::new(s * 0.5, s * 0.5), Vec2::splat(s * 1.9)), CornerRadius::same(1), Color32::WHITE);
        }
        Glyph::Dpad => {
            let a = size * 0.16;
            let l = size * 0.34;
            p.rect_filled(egui::Rect::from_center_size(c, Vec2::new(a * 2.0, l * 2.0)), CornerRadius::same(1), Color32::WHITE);
            p.rect_filled(egui::Rect::from_center_size(c, Vec2::new(l * 2.0, a * 2.0)), CornerRadius::same(1), Color32::WHITE);
        }
        Glyph::Up | Glyph::Right | Glyph::Down | Glyph::Left => {
            // A filled arrow head pointing that way.
            let (dx, dy) = match g {
                Glyph::Up => (0.0, -1.0),
                Glyph::Right => (1.0, 0.0),
                Glyph::Down => (0.0, 1.0),
                _ => (-1.0, 0.0),
            };
            let r = size * 0.26;
            let tip = c + Vec2::new(dx, dy) * r;
            let back = c - Vec2::new(dx, dy) * r * 0.8;
            let side = Vec2::new(-dy, dx) * r * 0.95;
            p.add(egui::Shape::convex_polygon(vec![tip, back + side, back - side], Color32::WHITE, Stroke::NONE));
        }
        _ => {
            p.text(c, egui::Align2::CENTER_CENTER, letter, FontId::proportional(size * if letter.len() > 1 { 0.48 } else { 0.62 }), Color32::WHITE);
        }
    }
}

/// "(A) Open  (Y) Play ..." — a row of glyphs with their meaning (also
/// right-aligned, in a right-to-left layout, reading the same way).
pub fn hints(ui: &mut egui::Ui, items: &[(Glyph, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let rtl = ui.layout().prefer_right_to_left();
        let label = |ui: &mut egui::Ui, l: &str| {
            ui.label(egui::RichText::new(l).size(14.0).color(egui::Color32::from_rgb(214, 214, 236)));
        };
        let mut order: Vec<&(Glyph, &str)> = items.iter().collect();
        if rtl {
            order.reverse();
        }
        for (g, l) in order {
            // An empty label pairs a glyph with the next one ("LB RB Switch tab").
            if rtl {
                if !l.is_empty() {
                    ui.add_space(14.0);
                    label(ui, l);
                }
                glyph(ui, *g, 22.0);
            } else {
                glyph(ui, *g, 22.0);
                if !l.is_empty() {
                    label(ui, l);
                    ui.add_space(14.0);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_hidden_controllers() {
        let ig = Ignore::parse(Some("0x28DE/0x1205, 0x045e/0x028e,"), None);
        assert!(ig.ignores(Some((0x28de, 0x1205))) && ig.ignores(Some((0x045e, 0x028e))));
        assert!(!ig.ignores(Some((0x28de, 0x11ff))) && !ig.ignores(None));
        let only = Ignore::parse(None, Some("0x28de/0x11ff"));
        assert!(only.ignores(Some((0x045e, 0x028e))) && !only.ignores(Some((0x28de, 0x11ff))));
        assert_eq!(Ignore::parse(None, None), Ignore::default());
    }

    #[test]
    fn sticks_need_a_clear_push() {
        assert_eq!(stick(0.7, Dir::Down, Dir::Up), Some(Dir::Up));
        assert_eq!(stick(-0.7, Dir::Down, Dir::Up), Some(Dir::Down));
        assert_eq!(stick(0.4, Dir::Down, Dir::Up), None);
    }

    #[test]
    fn directions_become_moves_not_keys() {
        let (tx, rx) = channel();
        let mut p = Pad {
            rx: Some(rx),
            connected: 1,
            last_used: None,
            pressed: Vec::new(),
            moves: Vec::new(),
            wants_focus: false,
            focus_next: false,
            script: Vec::new(),
            script_at: None,
            pointer_hidden: false,
            capture: false,
            codes: Vec::new(),
            party: false,
            raws: Vec::new(),
            devices: Vec::new(),
            devices_known: false,
        };
        // Arrow keys would let egui move the focus anywhere, even into the
        // tab bar; the app moves it itself, within the page.
        tx.send(Msg::Dir(Dir::Down)).unwrap();
        tx.send(Msg::Btn(Btn::X)).unwrap();
        tx.send(Msg::Key(Key::Enter)).unwrap();
        let mut raw = RawInput { focused: true, ..Default::default() };
        p.feed(&mut raw);
        assert!(raw.events.iter().all(|e| matches!(e, Event::Key { key: Key::Enter, .. } | Event::PointerGone)));
        assert_eq!(p.take_moves(), vec![Dir::Down]);
        assert!(p.take_moves().is_empty());
        assert!(p.take(Btn::X) && !p.take(Btn::X));
        // The pad was used: the pointer goes, until the mouse moves.
        assert!(p.pointer_hidden && raw.events.iter().any(|e| matches!(e, Event::PointerGone)));
        let mut raw = RawInput { focused: true, events: vec![Event::PointerMoved(egui::pos2(1.0, 1.0))], ..Default::default() };
        p.feed(&mut raw);
        assert!(!p.pointer_hidden);
        // A game window has the focus: the pad is not for us.
        tx.send(Msg::Dir(Dir::Up)).unwrap();
        p.feed(&mut RawInput { focused: false, ..Default::default() });
        assert!(p.take_moves().is_empty());
        // Entering a controller code: the same buttons are its symbols.
        p.capture = true;
        for m in [Msg::Code(0), Msg::Dir(Dir::Up), Msg::Code(4), Msg::Key(Key::Enter), Msg::Btn(Btn::View)] {
            tx.send(m).unwrap();
        }
        let mut raw = RawInput { focused: true, ..Default::default() };
        p.feed(&mut raw);
        assert_eq!(p.take_codes(), vec![0, 4]);
        assert!(p.take_moves().is_empty() && !raw.events.iter().any(|e| matches!(e, Event::Key { .. })));
        assert!(p.take(Btn::View));
        p.capture = false;
        tx.send(Msg::Code(5)).unwrap();
        p.feed(&mut RawInput { focused: true, ..Default::default() });
        assert!(p.take_codes().is_empty());
        // The party picker: each controller's own presses, nothing else.
        let ev = |raw| PadEvent { device: "pad:abc#1".into(), label: "2 · Pad".into(), raw };
        tx.send(Msg::Raw(ev(Raw::Y))).unwrap();
        p.feed(&mut RawInput { focused: true, ..Default::default() });
        assert!(p.take_raw().is_empty(), "only while the picker is open");
        p.party = true;
        for m in [Msg::Raw(ev(Raw::Y)), Msg::Btn(Btn::Y), Msg::Dir(Dir::Up), Msg::Key(Key::Enter)] {
            tx.send(m).unwrap();
        }
        let mut raw = RawInput { focused: true, ..Default::default() };
        p.feed(&mut raw);
        assert_eq!(p.take_raw(), vec![ev(Raw::Y)]);
        assert!(!p.take(Btn::Y) && p.take_moves().is_empty() && !raw.events.iter().any(|e| matches!(e, Event::Key { .. })));
        // Which controllers are there: known once the thread said.
        tx.send(Msg::Devices(vec![("pad:abc#0".into(), "1 · Pad".into())])).unwrap();
        p.feed(&mut RawInput { focused: false, ..Default::default() });
        assert!(p.devices_known && p.devices.len() == 1);
        assert_eq!(raw_button(Button::LeftThumb), Some(Raw::Ls));
    }
}
