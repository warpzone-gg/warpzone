//! C ABI over `warpzone-kit`: glyphs, input mode, common settings, warp
//! launch/switch and the seat model. Declared in the "warpzone-kit" section
//! of `include/warpzone.h`.

use super::{copy_out, s, set_error};
use serde_json::{Value, json};
use std::ffi::{c_char, c_int};
use warpzone_kit::input::glyphs::{FaceStyle, Glyph, GlyphAtlas, GlyphStyle};
use warpzone_kit::input::{AtlasBuilder, Hints, InputMode, InputModeTracker, PadFamily};
use warpzone_kit::seats::{DeviceAction, DeviceId, LocalDevices, SeatCommand, SeatState, Seats, SeatsConfig};

pub(crate) unsafe fn args(argc: c_int, argv: *const *const c_char) -> Vec<String> {
    let mut v = Vec::new();
    if argv.is_null() {
        return v;
    }
    for i in 0..argc.max(0) as usize {
        if let Some(a) = unsafe { s(*argv.add(i)) } {
            v.push(a.to_string());
        }
    }
    v
}

fn family(f: u32) -> PadFamily {
    match f {
        1 => PadFamily::PlayStation,
        2 => PadFamily::Nintendo,
        _ => PadFamily::Xbox,
    }
}

fn family_id(f: PadFamily) -> u32 {
    match f {
        PadFamily::Xbox => 0,
        PadFamily::PlayStation => 1,
        PadFamily::Nintendo => 2,
    }
}

// ------------------------------------------------------------------ glyphs

#[repr(C)]
pub struct WzGlyphStyle {
    pub family: u32,
    pub pixel_art: c_int,
    pub dark: c_int,
    pub pressed: c_int,
}

unsafe fn style(p: *const WzGlyphStyle) -> GlyphStyle {
    if p.is_null() {
        return GlyphStyle::default();
    }
    let st = unsafe { &*p };
    GlyphStyle {
        family: family(st.family),
        pixel_art: st.pixel_art != 0,
        face: if st.dark != 0 { FaceStyle::Dark } else { FaceStyle::Colored },
        pressed: st.pressed != 0,
    }
}

unsafe fn glyph(name: *const c_char) -> Option<Glyph> {
    let g = unsafe { s(name) }.and_then(Glyph::from_name);
    if g.is_none() {
        set_error("unknown glyph name");
    }
    g
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_width(name: *const c_char, height: u32, st: *const WzGlyphStyle) -> u32 {
    let Some(g) = (unsafe { glyph(name) }) else { return 0 };
    warpzone_kit::input::glyph_width(&g, height, &unsafe { style(st) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_render(name: *const c_char, height: u32, st: *const WzGlyphStyle, rgba: *mut u8, cap: usize) -> u32 {
    let Some(g) = (unsafe { glyph(name) }) else { return 0 };
    let img = warpzone_kit::input::rasterize(&g, height, &unsafe { style(st) });
    if rgba.is_null() || cap < img.rgba.len() {
        set_error(format!("the buffer needs {} bytes", img.rgba.len()));
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(img.rgba.as_ptr(), rgba, img.rgba.len()) };
    img.width
}

pub struct WzGlyphAtlas(GlyphAtlas);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_atlas_build(names: *const c_char, height: u32, st: *const WzGlyphStyle) -> *mut WzGlyphAtlas {
    let mut b = AtlasBuilder::new(height, unsafe { style(st) });
    match unsafe { s(names) } {
        None => b = b.add_pad(),
        Some(list) => {
            for n in list.split([',', '\n']).map(str::trim).filter(|n| !n.is_empty()) {
                match Glyph::from_name(n) {
                    Some(g) => b = b.add_glyph(g),
                    None => {
                        set_error(format!("unknown glyph name {n:?}"));
                        return std::ptr::null_mut();
                    }
                }
            }
        }
    }
    Box::into_raw(Box::new(WzGlyphAtlas(b.build())))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_atlas_free(a: *mut WzGlyphAtlas) {
    if !a.is_null() {
        drop(unsafe { Box::from_raw(a) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_atlas_size(a: *const WzGlyphAtlas, width: *mut u32, height: *mut u32) {
    let Some(a) = (unsafe { a.as_ref() }) else { return };
    unsafe {
        if !width.is_null() {
            *width = a.0.image.width;
        }
        if !height.is_null() {
            *height = a.0.image.height;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_atlas_pixels(a: *const WzGlyphAtlas) -> *const u8 {
    unsafe { a.as_ref() }.map(|a| a.0.image.rgba.as_ptr()).unwrap_or(std::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_glyph_atlas_find(a: *const WzGlyphAtlas, name: *const c_char, x: *mut u32, y: *mut u32, w: *mut u32, h: *mut u32) -> c_int {
    let (Some(a), Some(g)) = (unsafe { a.as_ref() }, unsafe { glyph(name) }) else { return 0 };
    let Some(e) = a.0.get(&g) else { return 0 };
    unsafe {
        for (p, v) in [(x, e.x), (y, e.y), (w, e.w), (h, e.h)] {
            if !p.is_null() {
                *p = v;
            }
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_pad_family_from_guid(guid: *const c_char) -> u32 {
    family_id(unsafe { s(guid) }.map(PadFamily::from_sdl_guid).unwrap_or_default())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_pad_family_from_name(name: *const c_char) -> u32 {
    family_id(unsafe { s(name) }.map(PadFamily::from_name).unwrap_or_default())
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_pad_family_from_ids(vendor: u16, product: u16) -> u32 {
    family_id(PadFamily::from_vid_pid(vendor, product))
}

// ------------------------------------------------------------------ input mode

pub struct WzInputMode(InputModeTracker);

macro_rules! tracker {
    ($m:expr) => {
        match unsafe { $m.as_mut() } {
            Some(m) => &mut m.0,
            None => return Default::default(),
        }
    };
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_input_tracker_new(touch_device: c_int) -> *mut WzInputMode {
    Box::into_raw(Box::new(WzInputMode(InputModeTracker::new(touch_device != 0))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_tracker_free(m: *mut WzInputMode) {
    if !m.is_null() {
        drop(unsafe { Box::from_raw(m) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_pad_connected(m: *mut WzInputMode, fam: u32) {
    tracker!(m).pad_connected(family(fam));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_pad_disconnected(m: *mut WzInputMode) {
    tracker!(m).pad_disconnected();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_pad(m: *mut WzInputMode, fam: u32) {
    tracker!(m).pad_input(family(fam));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_key(m: *mut WzInputMode) {
    tracker!(m).key_input();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_mouse_moved(m: *mut WzInputMode, dx: f32, dy: f32) {
    tracker!(m).mouse_moved(dx, dy);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_mouse_button(m: *mut WzInputMode) {
    tracker!(m).mouse_button();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_touch(m: *mut WzInputMode) {
    tracker!(m).touch();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_mode(m: *mut WzInputMode) -> c_int {
    match tracker!(m).mode() {
        InputMode::Controller => 0,
        InputMode::KeyboardMouse => 1,
        InputMode::Touch => 2,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_hints(m: *mut WzInputMode) -> c_int {
    match tracker!(m).hints() {
        Hints::None => 0,
        Hints::Keys => 1,
        Hints::Pad(_) => 2,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_family(m: *mut WzInputMode) -> u32 {
    family_id(tracker!(m).family())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_input_changed(m: *mut WzInputMode) -> c_int {
    tracker!(m).take_changed() as c_int
}

// ------------------------------------------------------------------ settings

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_settings_json(buf: *mut c_char, cap: usize) -> usize {
    copy_out(&serde_json::to_string(&warpzone_kit::settings::common()).unwrap_or_default(), buf, cap)
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_volume_gain(volume: f32) -> f32 {
    warpzone_kit::settings::gain(volume)
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_settings_music_gain() -> f32 {
    warpzone_kit::settings::common().volume.music_gain()
}

#[unsafe(no_mangle)]
pub extern "C" fn wz_settings_effects_gain() -> f32 {
    warpzone_kit::settings::common().volume.effects_gain()
}

// ------------------------------------------------------------------ warp

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_launch_json(argc: c_int, argv: *const *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let a = unsafe { args(argc, argv) };
    let w = warpzone_kit::warp::WarpLaunch::from_args(&a)
        .with_party(std::env::var(warpzone_kit::warp::PARTY_ENV).ok().as_deref())
        .with_inputs(std::env::var(warpzone_kit::warp::INPUTS_ENV).ok().as_deref())
        .with_default(&a, warpzone_kit::settings::common().warp_by_default, std::env::var(warpzone_kit::warp::WARP_ENV).ok().as_deref())
        .with_vanilla(std::env::var(warpzone_kit::vanilla::ENV).ok().as_deref());
    if w.warp {
        // The switch list's data scan, done before anybody opens it.
        warpzone_kit::warp::warm_up();
    }
    let v = json!({
        "warp": w.warp,
        "players": w.players,
        "handoff_path": w.handoff_path.map(|p| p.display().to_string()),
        "handoff": w.handoff,
        "join": w.intent.join,
        "host": w.intent.host,
        "code": w.intent.code,
        "party": w.party,
        "inputs": w.inputs,
        "vanilla": w.vanilla,
    });
    copy_out(&v.to_string(), buf, cap)
}

/// Vanilla mode (2026-11-19): 1 when the game was started with
/// `--warpzone-vanilla` (in `argv`; `argc` 0 / `argv` `NULL` = only the
/// environment) or `WARPZONE_VANILLA=1`, else 0. The game then looks like
/// the original: no warp UI, no Warpzone integration, no enhancements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_vanilla(argc: c_int, argv: *const *const c_char) -> c_int {
    let mut a = unsafe { args(argc, argv) };
    // Android: the launcher's `warpzone.args`, as the activity left them.
    a.extend(std::env::var(warpzone_kit::vanilla::ANDROID_ARGS_ENV).unwrap_or_default().lines().map(String::from));
    warpzone_kit::vanilla::requested(&a, std::env::var(warpzone_kit::vanilla::ENV).ok().as_deref()) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_switch(from: *const c_char, to: *const c_char, players_json: *const c_char, room_json: *const c_char) -> c_int {
    unsafe { wz_warp_switch_with_inputs(from, to, players_json, room_json, std::ptr::null()) }
}

/// Android (2026-11-29): the Java VM and the game's activity, so
/// `wz_warp_switch` can send the launcher its intent. 0, or -1 off Android
/// and on bad arguments.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_android_set_context(java_vm: *mut std::ffi::c_void, activity: *mut std::ffi::c_void) -> c_int {
    #[cfg(target_os = "android")]
    {
        match unsafe { warpzone_kit::warp::android::set_context(java_vm, activity) } {
            Ok(()) => 0,
            Err(e) => {
                set_error(e.to_string());
                -1
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (java_vm, activity);
        set_error("wz_android_set_context is for Android");
        -1
    }
}

/// The answered inputs to hand on (`[{"device","key","label","plays":"account","account"}]`,
/// `NULL` = none).
fn handoff_inputs(json: Option<&str>) -> Result<Vec<warpzone_kit::warp::HandoffInput>, ()> {
    match json.map(serde_json::from_str::<Option<Vec<warpzone_kit::warp::HandoffInput>>>) {
        Some(Ok(v)) => Ok(v.unwrap_or_default()),
        None => Ok(Vec::new()),
        Some(Err(e)) => {
            set_error(format!("inputs: {e}"));
            Err(())
        }
    }
}

/// [`wz_warp_switch`] that hands the answered inputs on (0.3.46): the target
/// asks "Who plays?" only of inputs that are not in `inputs_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_switch_with_inputs(
    from: *const c_char,
    to: *const c_char,
    players_json: *const c_char,
    room_json: *const c_char,
    inputs_json: *const c_char,
) -> c_int {
    let Ok(inputs) = handoff_inputs(unsafe { s(inputs_json) }) else { return -1 };
    let (Some(from), Some(to)) = (unsafe { s(from) }, unsafe { s(to) }) else {
        set_error("from and to are required");
        return -1;
    };
    let players = match unsafe { s(players_json) }.map(serde_json::from_str::<Vec<warpzone_kit::warp::HandoffPlayer>>) {
        Some(Ok(p)) => p,
        None => Vec::new(),
        Some(Err(e)) => {
            set_error(format!("players: {e}"));
            return -1;
        }
    };
    let room = match unsafe { s(room_json) }.map(serde_json::from_str::<Option<warpzone_kit::warp::HandoffRoom>>) {
        Some(Ok(r)) => r,
        None => None,
        Some(Err(e)) => {
            set_error(format!("room: {e}"));
            return -1;
        }
    };
    match warpzone_kit::warp::switch_to_with_inputs(from, to, players, room, inputs) {
        Ok(_) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_switchable_json(current: *const c_char, remote_json: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let remote: Vec<Vec<String>> = unsafe { s(remote_json) }.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let local = warpzone_kit::warp::local_availability(&warpzone_kit::warp::catalog::load());
    let games = warpzone_kit::warp::switchable_games(&local, &remote, unsafe { s(current) }.unwrap_or(""));
    let v: Vec<Value> = games.iter().map(|g| json!({"id": g.id, "name": g.name, "installed": g.installed})).collect();
    copy_out(&Value::Array(v).to_string(), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_playable_json(buf: *mut c_char, cap: usize) -> usize {
    let local = warpzone_kit::warp::local_availability(&warpzone_kit::warp::catalog::load());
    let ids: Vec<&str> = local.iter().filter(|a| a.playable_online()).map(|a| a.id.as_str()).collect();
    copy_out(&json!(ids).to_string(), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_player_set_key(accounts_csv: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let ids: Vec<&str> = unsafe { s(accounts_csv) }.unwrap_or("").split(',').map(str::trim).collect();
    copy_out(&warpzone_kit::warp::player_set_key(&ids), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_menu_bindings_json(buf: *mut c_char, cap: usize) -> usize {
    let v: Vec<Value> = warpzone_kit::warp::bindings()
        .iter()
        .map(|b| {
            json!({
                "action": serde_json::to_value(b.action).unwrap_or_default(),
                "label": b.text(),
                "button": Glyph::Button(b.button).name(),
                "key": Glyph::Key(b.key.clone()).name(),
                "hold": b.hold,
            })
        })
        .collect();
    copy_out(&json!({"bindings": v, "hold_ms": warpzone_kit::warp::HOLD_MS}).to_string(), buf, cap)
}

// ------------------------------------------------------------------ seats

pub struct WzSeats {
    pub(crate) seats: Seats,
    local: LocalDevices,
    events: std::collections::VecDeque<String>,
}

macro_rules! seats {
    ($p:expr, $err:expr) => {
        match unsafe { $p.as_mut() } {
            Some(s) => s,
            None => {
                set_error("no seats");
                return $err;
            }
        }
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_new(machine: u16, config_json: *const c_char) -> *mut WzSeats {
    let config = match unsafe { s(config_json) }.map(serde_json::from_str::<SeatsConfig>) {
        None => SeatsConfig::default(),
        Some(Ok(c)) => c,
        Some(Err(e)) => {
            set_error(format!("config: {e}"));
            return std::ptr::null_mut();
        }
    };
    Box::into_raw(Box::new(WzSeats { seats: Seats::new(config), local: LocalDevices::new(machine), events: Default::default() }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_free(p: *mut WzSeats) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

impl WzSeats {
    fn collect(&mut self) {
        for e in self.seats.drain_events() {
            self.events.push_back(serde_json::to_string(&e).unwrap_or_default());
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_apply(p: *mut WzSeats, command_json: *const c_char) -> c_int {
    let st = seats!(p, -1);
    let cmd = match unsafe { s(command_json) }.map(serde_json::from_str::<SeatCommand>) {
        Some(Ok(c)) => c,
        Some(Err(e)) => {
            set_error(format!("command: {e}"));
            return -1;
        }
        None => {
            set_error("command required");
            return -1;
        }
    };
    let r = st.seats.apply(cmd);
    st.collect();
    match r {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_next_event(p: *mut WzSeats, buf: *mut c_char, cap: usize) -> usize {
    let st = seats!(p, 0);
    let Some(e) = st.events.front() else { return 0 };
    let n = e.len();
    if !buf.is_null() && cap > n {
        copy_out(e, buf, cap);
        st.events.pop_front();
    }
    n
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_state_json(p: *mut WzSeats, buf: *mut c_char, cap: usize) -> usize {
    let st = seats!(p, 0);
    copy_out(&serde_json::to_string(st.seats.state()).unwrap_or_default(), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_restore(p: *mut WzSeats, state_json: *const c_char) -> c_int {
    let st = seats!(p, -1);
    match unsafe { s(state_json) }.map(serde_json::from_str::<SeatState>) {
        Some(Ok(state)) => {
            st.seats.restore(state);
            st.events.clear();
            0
        }
        Some(Err(e)) => {
            set_error(format!("state: {e}"));
            -1
        }
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_checksum(p: *mut WzSeats) -> u64 {
    seats!(p, 0).seats.state().checksum()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_paused(p: *mut WzSeats) -> c_int {
    seats!(p, 0).seats.paused() as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_next_player_id(p: *mut WzSeats) -> u32 {
    seats!(p, 0).seats.next_player_id()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_seat_of(p: *mut WzSeats, player: u32) -> i64 {
    seats!(p, -1).seats.seat_of(player).map(|s| s as i64).unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_player_at(p: *mut WzSeats, machine: u16, slot: u8) -> i64 {
    seats!(p, -1).seats.player_at(machine, slot).map(|p| p.id as i64).unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_device_connected(p: *mut WzSeats, device: *const c_char, slot: *mut u8, cmd: *mut c_char, cap: usize) -> c_int {
    let st = seats!(p, -1);
    let Some(d) = (unsafe { s(device) }) else { return -1 };
    match st.local.connected(&DeviceId(d.into()), &st.seats) {
        DeviceAction::Known => 0,
        DeviceAction::Join { slot: n } => {
            if !slot.is_null() {
                unsafe { *slot = n };
            }
            1
        }
        DeviceAction::Back(c) => {
            copy_out(&serde_json::to_string(&c).unwrap_or_default(), cmd, cap);
            2
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_device_disconnected(p: *mut WzSeats, device: *const c_char, cmd: *mut c_char, cap: usize) -> c_int {
    let st = seats!(p, -1);
    let Some(d) = (unsafe { s(device) }) else { return -1 };
    match st.local.disconnected(&DeviceId(d.into()), &st.seats) {
        Some(c) => {
            copy_out(&serde_json::to_string(&c).unwrap_or_default(), cmd, cap);
            1
        }
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_player_of_device(p: *mut WzSeats, device: *const c_char) -> i64 {
    let st = seats!(p, -1);
    let Some(d) = (unsafe { s(device) }) else { return -1 };
    st.local.player_of(&DeviceId(d.into()), &st.seats).map(|p| p as i64).unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_seats_merge_buttons(p: *mut WzSeats, seat: u32, players: *const u32, buttons: *const u64, n: usize) -> u64 {
    let st = seats!(p, 0);
    if n > 0 && (players.is_null() || buttons.is_null()) {
        return 0;
    }
    let (ps, bs) = if n == 0 { (&[][..], &[][..]) } else { unsafe { (std::slice::from_raw_parts(players, n), std::slice::from_raw_parts(buttons, n)) } };
    st.seats.merge_input::<u64>(seat, |pl| ps.iter().position(|x| *x == pl).map(|i| bs[i]))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::ffi::{CStr, CString};

    /// The language is one for the whole program, and tests run at once.
    pub(crate) static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn out(f: impl Fn(*mut c_char, usize) -> usize) -> String {
        let n = f(std::ptr::null_mut(), 0);
        let mut buf = vec![0 as c_char; n + 1];
        f(buf.as_mut_ptr(), buf.len());
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
    }

    #[test]
    fn glyphs_from_c() {
        let name = CString::new("dpad-up").unwrap();
        let st = WzGlyphStyle { family: 1, pixel_art: 1, dark: 0, pressed: 0 };
        let w = unsafe { wz_glyph_width(name.as_ptr(), 20, &st) };
        assert_eq!(w, 20);
        let mut px = vec![0u8; (w * 20 * 4) as usize];
        assert_eq!(unsafe { wz_glyph_render(name.as_ptr(), 20, &st, px.as_mut_ptr(), px.len()) }, 20);
        assert!(px.chunks(4).any(|p| p[3] == 255));
        assert_eq!(unsafe { wz_glyph_render(name.as_ptr(), 20, &st, px.as_mut_ptr(), 10) }, 0, "too small");
        let bad = CString::new("nope").unwrap();
        assert_eq!(unsafe { wz_glyph_width(bad.as_ptr(), 20, std::ptr::null()) }, 0);
        let list = CString::new("south, east,key:esc").unwrap();
        let a = unsafe { wz_glyph_atlas_build(list.as_ptr(), 24, std::ptr::null()) };
        let (mut x, mut y, mut gw, mut gh) = (0, 0, 0, 0);
        let esc = CString::new("key:esc").unwrap();
        assert_eq!(unsafe { wz_glyph_atlas_find(a, esc.as_ptr(), &mut x, &mut y, &mut gw, &mut gh) }, 1);
        assert!(gw > 24 && gh == 24);
        assert!(!unsafe { wz_glyph_atlas_pixels(a) }.is_null());
        unsafe { wz_glyph_atlas_free(a) };
    }

    #[test]
    fn input_mode_from_c() {
        let m = wz_input_tracker_new(0);
        unsafe {
            wz_input_pad_connected(m, 2);
            assert_eq!((wz_input_mode(m), wz_input_hints(m), wz_input_family(m)), (0, 2, 2));
            assert_eq!(wz_input_changed(m), 1);
            wz_input_key(m);
            assert_eq!((wz_input_mode(m), wz_input_hints(m)), (1, 1));
            wz_input_tracker_free(m);
        }
        assert_eq!(unsafe { wz_pad_family_from_guid(CString::new("030000004c050000cc09000011810000").unwrap().as_ptr()) }, 1);
    }

    #[test]
    fn seats_from_c() {
        let p = unsafe { wz_seats_new(0, std::ptr::null()) };
        let apply = |j: &str| unsafe { wz_seats_apply(p, CString::new(j).unwrap().as_ptr()) };
        assert_eq!(apply(r#"{"add_seat":{"control":"idle"}}"#), 0);
        let dev = CString::new("pad:abc#0").unwrap();
        let mut slot = 9u8;
        assert_eq!(unsafe { wz_seats_device_connected(p, dev.as_ptr(), &mut slot, std::ptr::null_mut(), 0) }, 1);
        assert_eq!(apply(&format!(r#"{{"join":{{"machine":0,"slot":{slot},"account":null,"name":"Ada","seat":"auto"}}}}"#)), 0);
        assert_eq!(unsafe { wz_seats_seat_of(p, 0) }, 0);
        let mut events = Vec::new();
        loop {
            let e = out(|b, c| unsafe { wz_seats_next_event(p, b, c) });
            if e.is_empty() {
                break;
            }
            events.push(e);
        }
        assert_eq!(events[0], r#"{"seat_added":0}"#);
        assert!(events.iter().any(|e| e == r#"{"player_joined":0}"#), "{events:?}");
        let lost = out(|b, c| {
            let mut buf = vec![0 as c_char; 256];
            let r = unsafe { wz_seats_device_disconnected(p, dev.as_ptr(), buf.as_mut_ptr(), buf.len()) };
            assert_eq!(r, 1);
            let t = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_bytes().to_vec();
            copy_out(std::str::from_utf8(&t).unwrap(), b, c)
        });
        assert_eq!(lost, r#"{"lost":{"device":0}}"#);
        assert_eq!(apply(&lost), 0);
        assert_eq!(unsafe { wz_seats_paused(p) }, 1);
        let state = out(|b, c| unsafe { wz_seats_state_json(p, b, c) });
        let sum = unsafe { wz_seats_checksum(p) };
        assert_eq!(apply(r#""resume""#), 0);
        assert_eq!(unsafe { wz_seats_restore(p, CString::new(state).unwrap().as_ptr()) }, 0);
        assert_eq!(unsafe { wz_seats_checksum(p) }, sum);
        assert_eq!(apply("{bad"), -1);
        unsafe { wz_seats_free(p) };
    }

    #[test]
    fn warp_from_c() {
        let _shared = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let a: Vec<CString> = ["game", "--warpzone-warp", "--warpzone-players", "primary,a1"].iter().map(|s| CString::new(*s).unwrap()).collect();
        let ptrs: Vec<*const c_char> = a.iter().map(|c| c.as_ptr()).collect();
        let j = out(|b, c| unsafe { wz_warp_launch_json(ptrs.len() as c_int, ptrs.as_ptr(), b, c) });
        let v: Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["warp"], true);
        assert_eq!(v["players"], json!(["primary", "a1"]));
        assert!(v["inputs"].is_array() && v["party"].is_array());
        assert_eq!(v["vanilla"], false);
        let va: Vec<CString> = ["game", "--warpzone-vanilla"].iter().map(|s| CString::new(*s).unwrap()).collect();
        let vp: Vec<*const c_char> = va.iter().map(|c| c.as_ptr()).collect();
        assert_eq!(unsafe { wz_vanilla(vp.len() as c_int, vp.as_ptr()) }, 1);
        assert_eq!(unsafe { wz_vanilla(1, vp.as_ptr()) }, 0);
        let i = handoff_inputs(Some(
            r#"[{"device":"pad:g#0","key":"pad:g","plays":"account","account":"a1"},{"device":"keyboard","key":"keyboard","plays":"nobody"}]"#,
        ))
        .unwrap();
        assert_eq!(i[0].plays, warpzone_kit::warp::InputPlays::Account { account: "a1".into() });
        assert_eq!(i[1].plays, warpzone_kit::warp::InputPlays::Nobody);
        assert_eq!(handoff_inputs(Some("null")).unwrap(), []);
        assert!(handoff_inputs(Some("[{}]")).is_err());
        let b = out(|b, c| unsafe { wz_warp_menu_bindings_json(b, c) });
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["bindings"][0]["action"], "resume");
        assert_eq!(v["bindings"][0]["button"], "south");
        assert_eq!(v["bindings"][4]["hold"], true);
        let k1 = out(|b, c| unsafe { wz_warp_player_set_key(CString::new("b,a").unwrap().as_ptr(), b, c) });
        assert_eq!(k1, warpzone_kit::warp::player_set_key(&["a", "b"]));
        assert!((wz_volume_gain(0.5) - 0.25).abs() < 1e-6);
    }
}

// ------------------------------------------------------------------ seamless warp

use warpzone_kit::warp::seamless::{self, Group, GroupEvent, Order, Outgoing, Phase, Progress, Standby};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_seamless_declare(game: *const c_char, version: *const c_char) -> c_int {
    let Some(game) = (unsafe { s(game) }) else {
        set_error("game is required");
        return -1;
    };
    match seamless::declare(game, unsafe { s(version) }.unwrap_or("")) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_seamless_supported(game: *const c_char) -> c_int {
    unsafe { s(game) }.is_some_and(seamless::supports) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_seamless_save_pending(game: *const c_char) -> c_int {
    unsafe { s(game) }.is_some_and(seamless::save_pending) as c_int
}

pub struct WzWarpOut {
    inner: Outgoing,
    error: String,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_begin(
    from: *const c_char,
    to: *const c_char,
    players_json: *const c_char,
    room_json: *const c_char,
    switch_id: *const c_char,
) -> *mut WzWarpOut {
    unsafe { wz_warp_out_begin_with_inputs(from, to, players_json, room_json, switch_id, std::ptr::null()) }
}

/// [`wz_warp_out_begin`] that hands the answered inputs on (0.3.46).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_begin_with_inputs(
    from: *const c_char,
    to: *const c_char,
    players_json: *const c_char,
    room_json: *const c_char,
    switch_id: *const c_char,
    inputs_json: *const c_char,
) -> *mut WzWarpOut {
    let Ok(inputs) = handoff_inputs(unsafe { s(inputs_json) }) else { return std::ptr::null_mut() };
    let (Some(from), Some(to)) = (unsafe { s(from) }, unsafe { s(to) }) else {
        set_error("from and to are required");
        return std::ptr::null_mut();
    };
    let players = match unsafe { s(players_json) }.map(serde_json::from_str::<Vec<warpzone_kit::warp::HandoffPlayer>>) {
        Some(Ok(p)) => p,
        None => Vec::new(),
        Some(Err(e)) => {
            set_error(format!("players: {e}"));
            return std::ptr::null_mut();
        }
    };
    let room = match unsafe { s(room_json) }.map(serde_json::from_str::<Option<warpzone_kit::warp::HandoffRoom>>) {
        Some(Ok(r)) => r,
        None => None,
        Some(Err(e)) => {
            set_error(format!("room: {e}"));
            return std::ptr::null_mut();
        }
    };
    match Outgoing::begin_with_inputs(from, to, players, room, unsafe { s(switch_id) }, inputs) {
        Ok(o) => Box::into_raw(Box::new(WzWarpOut { inner: o, error: String::new() })),
        Err(e) => {
            set_error(e.to_string());
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_poll(o: *mut WzWarpOut) -> c_int {
    let Some(o) = (unsafe { o.as_mut() }) else { return -1 };
    match o.inner.poll() {
        Progress::Preparing(_) => 0,
        Progress::Ready => 1,
        Progress::Active => 2,
        Progress::Failed(r) => {
            o.error = r;
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_error(o: *const WzWarpOut, buf: *mut c_char, cap: usize) -> usize {
    unsafe { o.as_ref() }.map(|o| copy_out(&o.error, buf, cap)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_id(o: *const WzWarpOut, buf: *mut c_char, cap: usize) -> usize {
    unsafe { o.as_ref() }.map(|o| copy_out(&o.inner.id, buf, cap)).unwrap_or(0)
}

/// Host: B's room id once its B hosted it ("" meanwhile).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_room(o: *const WzWarpOut, buf: *mut c_char, cap: usize) -> usize {
    let r = unsafe { o.as_ref() }.and_then(|o| o.inner.room()).map(|r| r.room).unwrap_or_default();
    copy_out(&r, buf, cap)
}

/// Guest: B's room from the host's "room" message, for its B.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_set_room(o: *mut WzWarpOut, room: *const c_char, code: *const c_char) -> c_int {
    let (Some(o), Some(room)) = (unsafe { o.as_mut() }, unsafe { s(room) }) else {
        set_error("room is required");
        return -1;
    };
    match o.inner.set_room(room, unsafe { s(code) }.unwrap_or("")) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// B's room as `{"room","code","invite"}` ("" meanwhile).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_room_json(o: *const WzWarpOut, buf: *mut c_char, cap: usize) -> usize {
    let r = unsafe { o.as_ref() }.and_then(|o| o.inner.room()).map(|r| json!(r).to_string()).unwrap_or_default();
    copy_out(&r, buf, cap)
}

fn live_room(room: *const c_char, code: *const c_char, invite: *const c_char) -> Option<seamless::LiveRoom> {
    let room = unsafe { s(room) }?;
    Some(seamless::LiveRoom { room: room.into(), code: unsafe { s(code) }.unwrap_or("").into(), invite: unsafe { s(invite) }.unwrap_or("").into() })
}

fn set_result(r: warpzone_kit::Result<()>) -> c_int {
    match r {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// Guest: B's room with its code and invite from the host's "room" message
/// (code, invite may be NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_set_live_room(o: *mut WzWarpOut, room: *const c_char, code: *const c_char, invite: *const c_char) -> c_int {
    let (Some(o), Some(r)) = (unsafe { o.as_mut() }, live_room(room, code, invite)) else {
        set_error("room is required");
        return -1;
    };
    set_result(o.inner.set_live_room(&r))
}

/// Guest: hand a received "room" (or room-naming "prepare") message straight
/// to B. 0 / -1 (not such a message).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_room_message(o: *mut WzWarpOut, data: *const u8, len: usize) -> c_int {
    let Some(o) = (unsafe { o.as_mut() }) else { return -1 };
    let bytes = if data.is_null() || len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data, len) } };
    let Some(r) = warpzone_kit::warp::WarpMessage::decode(bytes).and_then(|m| m.live_room()) else {
        set_error("not a room message");
        return -1;
    };
    set_result(o.inner.set_live_room(&r))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_take_over(o: *mut WzWarpOut) {
    if let Some(o) = unsafe { o.as_mut() } {
        o.inner.take_over();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_abort(o: *mut WzWarpOut, reason: *const c_char) {
    if let Some(o) = unsafe { o.as_mut() } {
        o.inner.abort(unsafe { s(reason) }.unwrap_or("cancelled"));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_saving(o: *mut WzWarpOut, detail: *const c_char, progress: f32) {
    if let Some(o) = unsafe { o.as_mut() } {
        o.inner.saving();
        let d = unsafe { s(detail) }.unwrap_or("");
        if !d.is_empty() || progress >= 0.0 {
            o.inner.saving_progress(d, (progress >= 0.0).then_some(progress));
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_status_line(o: *const WzWarpOut, buf: *mut c_char, cap: usize) -> usize {
    unsafe { o.as_ref() }.and_then(|o| o.inner.status_line()).map(|l| copy_out(&l, buf, cap)).unwrap_or_else(|| copy_out("", buf, cap))
}

/// Saved (or given up): writes "done" unless the switch failed, frees `o`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_out_done(o: *mut WzWarpOut) {
    if !o.is_null() {
        let o = unsafe { Box::from_raw(o) };
        if o.error.is_empty() {
            o.inner.done();
        }
    }
}

pub struct WzWarpStandby {
    inner: Standby,
    reason: String,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_open(argc: c_int, argv: *const *const c_char, game: *const c_char) -> *mut WzWarpStandby {
    let Some(game) = (unsafe { s(game) }) else { return std::ptr::null_mut() };
    let a = unsafe { args(argc, argv) };
    let launch = warpzone_kit::warp::WarpLaunch::from_args(&a);
    match Standby::from_launch(&launch, game) {
        Some(sb) => Box::into_raw(Box::new(WzWarpStandby { inner: sb, reason: String::new() })),
        None => std::ptr::null_mut(),
    }
}

fn phase(p: &str) -> Option<Phase> {
    serde_json::from_value(serde_json::Value::String(p.into())).ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_report(sb: *mut WzWarpStandby, phase_name: *const c_char, detail: *const c_char, progress: f32) -> c_int {
    let Some(sb) = (unsafe { sb.as_mut() }) else { return -1 };
    let Some(p) = unsafe { s(phase_name) }.and_then(phase) else {
        set_error("phase: starting, waiting_for_save, loading, connecting, waiting_for_players");
        return -1;
    };
    sb.inner.report(p, unsafe { s(detail) }.unwrap_or(""), (progress >= 0.0).then_some(progress));
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_previous_save_pending(sb: *const WzWarpStandby) -> c_int {
    unsafe { sb.as_ref() }.is_some_and(|sb| sb.inner.previous_save_pending()) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_hosts_room(sb: *const WzWarpStandby) -> c_int {
    unsafe { sb.as_ref() }.is_some_and(|sb| sb.inner.hosts_room()) as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_room(sb: *const WzWarpStandby, buf: *mut c_char, cap: usize) -> usize {
    let r = unsafe { sb.as_ref() }.and_then(|sb| sb.inner.room()).map(|r| r.room).unwrap_or_default();
    copy_out(&r, buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_set_room(sb: *mut WzWarpStandby, room: *const c_char, code: *const c_char) -> c_int {
    let (Some(sb), Some(room)) = (unsafe { sb.as_mut() }, unsafe { s(room) }) else {
        set_error("room is required");
        return -1;
    };
    match sb.inner.set_room(room, unsafe { s(code) }.unwrap_or("")) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e.to_string());
            -1
        }
    }
}

/// The room to join as `{"room","code","invite"}`, "" meanwhile.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_room_json(sb: *const WzWarpStandby, buf: *mut c_char, cap: usize) -> usize {
    let r = unsafe { sb.as_ref() }.and_then(|sb| sb.inner.room()).map(|r| json!(r).to_string()).unwrap_or_default();
    copy_out(&r, buf, cap)
}

/// The host's B hosted B's room: id, join code and invite from ROOM_HOSTED.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_set_live_room(sb: *mut WzWarpStandby, room: *const c_char, code: *const c_char, invite: *const c_char) -> c_int {
    let (Some(sb), Some(r)) = (unsafe { sb.as_mut() }, live_room(room, code, invite)) else {
        set_error("room is required");
        return -1;
    };
    set_result(sb.inner.set_live_room(&r))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_ready(sb: *mut WzWarpStandby) {
    if let Some(sb) = unsafe { sb.as_mut() } {
        sb.inner.ready();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_fail(sb: *mut WzWarpStandby, reason: *const c_char) {
    if let Some(sb) = unsafe { sb.as_mut() } {
        sb.inner.fail(unsafe { s(reason) }.unwrap_or("failed"));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_poll(sb: *mut WzWarpStandby) -> c_int {
    let Some(sb) = (unsafe { sb.as_mut() }) else { return 2 };
    match sb.inner.poll() {
        Order::Wait => 0,
        Order::TakeOver => 1,
        Order::Abort(r) => {
            sb.reason = r;
            2
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_abort_reason(sb: *const WzWarpStandby, buf: *mut c_char, cap: usize) -> usize {
    unsafe { sb.as_ref() }.map(|sb| copy_out(&sb.reason, buf, cap)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_active(sb: *mut WzWarpStandby) {
    if let Some(sb) = unsafe { sb.as_mut() } {
        sb.inner.active();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_status_line(sb: *const WzWarpStandby, buf: *mut c_char, cap: usize) -> usize {
    unsafe { sb.as_ref() }.and_then(|sb| sb.inner.status_line()).map(|l| copy_out(&l, buf, cap)).unwrap_or_else(|| copy_out("", buf, cap))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_standby_free(sb: *mut WzWarpStandby) {
    if !sb.is_null() {
        drop(unsafe { Box::from_raw(sb) });
    }
}

pub struct WzWarpGroup(Group);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_new(
    to: *const c_char,
    room: *const c_char,
    peers_csv: *const c_char,
    prepare: *mut c_char,
    cap: usize,
) -> *mut WzWarpGroup {
    let Some(to) = (unsafe { s(to) }) else {
        set_error("to is required");
        return std::ptr::null_mut();
    };
    let room = unsafe { s(room) }.unwrap_or("");
    let peers = unsafe { s(peers_csv) }.unwrap_or("").split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>();
    let (g, msg) = Group::new(to, room, peers);
    copy_out(&String::from_utf8_lossy(&msg.encode()), prepare, cap);
    Box::into_raw(Box::new(WzWarpGroup(g)))
}

fn group_event(e: Option<GroupEvent>) -> c_int {
    match e {
        None => 0,
        Some(GroupEvent::AllReady) => 1,
        Some(GroupEvent::Aborted(_)) => 2,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_id(g: *const WzWarpGroup, buf: *mut c_char, cap: usize) -> usize {
    unsafe { g.as_ref() }.map(|g| copy_out(&g.0.switch, buf, cap)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_message(g: *mut WzWarpGroup, peer: *const c_char, data: *const u8, len: usize) -> c_int {
    let (Some(g), Some(peer)) = (unsafe { g.as_mut() }, unsafe { s(peer) }) else { return 0 };
    if data.is_null() {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    match warpzone_kit::warp::WarpMessage::decode(bytes) {
        Some(m) => group_event(g.0.on_message(peer, &m)),
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_local_ready(g: *mut WzWarpGroup) -> c_int {
    unsafe { g.as_mut() }.map(|g| group_event(g.0.local_ready())).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_peer_left(g: *mut WzWarpGroup, peer: *const c_char) -> c_int {
    let (Some(g), Some(peer)) = (unsafe { g.as_mut() }, unsafe { s(peer) }) else { return 0 };
    group_event(g.0.peer_left(peer))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_is_classic(g: *const WzWarpGroup, peer: *const c_char) -> c_int {
    let (Some(g), Some(peer)) = (unsafe { g.as_ref() }, unsafe { s(peer) }) else { return 0 };
    g.0.classic.contains(peer) as c_int
}

/// Host: B's room is hosted now; writes the "room" message for all peers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_set_room(g: *mut WzWarpGroup, room: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let (Some(g), Some(room)) = (unsafe { g.as_mut() }, unsafe { s(room) }) else { return 0 };
    copy_out(&String::from_utf8_lossy(&g.0.set_room(room).encode()), buf, cap)
}

/// B's room with its code and invite (wz_warp_out_room_json): writes the
/// "room" message to send to all peers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_send_room(
    g: *mut WzWarpGroup,
    room: *const c_char,
    code: *const c_char,
    invite: *const c_char,
    buf: *mut c_char,
    cap: usize,
) -> usize {
    let (Some(g), Some(r)) = (unsafe { g.as_mut() }, live_room(room, code, invite)) else { return 0 };
    copy_out(&String::from_utf8_lossy(&g.0.send_room(&r).encode()), buf, cap)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_go_json(g: *const WzWarpGroup, buf: *mut c_char, cap: usize) -> usize {
    unsafe { g.as_ref() }.map(|g| copy_out(&String::from_utf8_lossy(&g.0.go().encode()), buf, cap)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_abort_json(g: *mut WzWarpGroup, reason: *const c_char, buf: *mut c_char, cap: usize) -> usize {
    let r = unsafe { s(reason) }.unwrap_or("cancelled");
    unsafe { g.as_mut() }.map(|g| copy_out(&String::from_utf8_lossy(&g.0.abort(r).encode()), buf, cap)).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_status_line(g: *const WzWarpGroup, buf: *mut c_char, cap: usize) -> usize {
    unsafe { g.as_ref() }.and_then(|g| g.0.status_line()).map(|l| copy_out(&l, buf, cap)).unwrap_or_else(|| copy_out("", buf, cap))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_group_free(g: *mut WzWarpGroup) {
    if !g.is_null() {
        drop(unsafe { Box::from_raw(g) });
    }
}

/// Guests: `{"type":"ready","switch":..,"seamless":..}` for the host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wz_warp_ready_json(switch_id: *const c_char, seamless_switch: c_int, buf: *mut c_char, cap: usize) -> usize {
    let m = warpzone_kit::warp::WarpMessage::Ready { switch: unsafe { s(switch_id) }.unwrap_or("").into(), seamless: seamless_switch != 0 };
    copy_out(&String::from_utf8_lossy(&m.encode()), buf, cap)
}
