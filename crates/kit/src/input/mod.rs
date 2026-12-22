//! Input mode and button glyphs.
//!
//! * [`InputModeTracker`]: which kind of input the player uses right now —
//!   controller, keyboard+mouse or touch — and therefore which hints to show.
//!   Rule (warpzone-game.md §5): a connected controller shows controller
//!   glyphs until the player touches keyboard or mouse; afterwards the last
//!   used kind wins. Mouse and touch need no button hints.
//! * [`glyphs`]: Xbox-style button glyphs (coloured circles with letters,
//!   bumpers, triggers, sticks, d-pad, View/Menu), PlayStation and Nintendo
//!   variants and keyboard keycaps, rasterised into RGBA8 at any size — no
//!   image files.

mod draw;
mod font;
pub mod glyphs;
mod raster;

pub use glyphs::{
    AtlasBuilder, AtlasEntry, DPadDir, FaceStyle, Glyph, GlyphAtlas, GlyphStyle, Image, Key, MouseButton, PadButton, StickDir, glyph_width, pad_glyphs,
    rasterize,
};

use serde::{Deserialize, Serialize};

/// Controller families, for the glyph set (labels, shapes, layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadFamily {
    /// Xbox and every controller we cannot tell (Steam Deck, generic XInput).
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

impl PadFamily {
    /// From the USB vendor and product id (SDL: `SDL_GameControllerGetVendor`).
    pub fn from_vid_pid(vendor: u16, product: u16) -> PadFamily {
        let _ = product;
        match vendor {
            0x054c => PadFamily::PlayStation,
            0x057e => PadFamily::Nintendo,
            _ => PadFamily::Xbox,
        }
    }

    /// From an SDL2 joystick GUID (32 hex digits): bytes 4–5 are the vendor,
    /// 8–9 the product, both little-endian, when byte 0–1 is a bus type.
    pub fn from_sdl_guid(guid: &str) -> PadFamily {
        sdl_guid_vid_pid(guid).map(|(v, p)| PadFamily::from_vid_pid(v, p)).unwrap_or_default()
    }

    /// From the controller's name (SDL: `SDL_GameControllerName`).
    pub fn from_name(name: &str) -> PadFamily {
        let n = name.to_ascii_lowercase();
        if ["playstation", "dualshock", "dualsense", "ps3", "ps4", "ps5", "sony"].iter().any(|k| n.contains(k)) {
            PadFamily::PlayStation
        } else if ["nintendo", "switch", "joy-con", "joycon", "pro controller"].iter().any(|k| n.contains(k)) {
            PadFamily::Nintendo
        } else {
            PadFamily::Xbox
        }
    }
}

/// Vendor and product id from an SDL2 GUID string, when it carries them.
pub fn sdl_guid_vid_pid(guid: &str) -> Option<(u16, u16)> {
    let b = hex::decode(guid.get(..32)?).ok()?;
    // SDL >= 2.0.5: bytes 0-1 bus (LE), 2-3 CRC or 0, 4-5 vendor, 6-7 0, 8-9 product, 10-11 0.
    if b[6] != 0 || b[7] != 0 || b[10] != 0 || b[11] != 0 {
        return None;
    }
    let vendor = u16::from_le_bytes([b[4], b[5]]);
    let product = u16::from_le_bytes([b[8], b[9]]);
    (vendor != 0).then_some((vendor, product))
}

/// What the player uses right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    Controller,
    KeyboardMouse,
    Touch,
}

/// Which button hints to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hints {
    /// Controller glyphs of this family.
    Pad(PadFamily),
    /// Keycaps (the player is using the keyboard).
    Keys,
    /// Nothing: mouse and touch are pointed, not hinted.
    None,
}

/// Tracks the active input mode. Feed it every input event; ask
/// [`InputModeTracker::hints`] when drawing.
#[derive(Clone, Debug)]
pub struct InputModeTracker {
    mode: InputMode,
    pads: u32,
    kbm_used: bool,
    last_kbm_was_key: bool,
    family: PadFamily,
    mouse_travel: f32,
    changed: bool,
}

/// Mouse movement (in pixels) that counts as "the player uses the mouse";
/// smaller jitter (a bumped desk) does not switch away from the controller.
pub const MOUSE_SWITCH_DISTANCE: f32 = 6.0;

impl Default for InputModeTracker {
    fn default() -> Self {
        InputModeTracker::new(false)
    }
}

impl InputModeTracker {
    /// `touch_device`: the game runs on a touch screen (Android), so it
    /// starts in touch mode instead of keyboard+mouse.
    pub fn new(touch_device: bool) -> InputModeTracker {
        InputModeTracker {
            mode: if touch_device { InputMode::Touch } else { InputMode::KeyboardMouse },
            pads: 0,
            kbm_used: false,
            last_kbm_was_key: false,
            family: PadFamily::Xbox,
            mouse_travel: 0.0,
            changed: false,
        }
    }

    pub fn mode(&self) -> InputMode {
        self.mode
    }

    /// The family of the controller used last (or connected last).
    pub fn family(&self) -> PadFamily {
        self.family
    }

    pub fn controllers_connected(&self) -> u32 {
        self.pads
    }

    /// Show controller glyphs?
    pub fn show_pad_glyphs(&self) -> bool {
        self.mode == InputMode::Controller
    }

    pub fn hints(&self) -> Hints {
        match self.mode {
            InputMode::Controller => Hints::Pad(self.family),
            InputMode::KeyboardMouse if self.last_kbm_was_key => Hints::Keys,
            _ => Hints::None,
        }
    }

    /// Whether the mode (or family) changed since the last call: relayout hints.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    fn set(&mut self, mode: InputMode) {
        if self.mode != mode {
            self.mode = mode;
            self.changed = true;
        }
    }

    /// A controller was connected (also call it for every controller present at start).
    pub fn pad_connected(&mut self, family: PadFamily) {
        self.pads += 1;
        if !self.kbm_used && self.mode != InputMode::Touch {
            if self.family != family {
                self.changed = true;
            }
            self.family = family;
            self.set(InputMode::Controller);
        }
    }

    pub fn pad_disconnected(&mut self) {
        self.pads = self.pads.saturating_sub(1);
        if self.pads == 0 && self.mode == InputMode::Controller {
            self.set(InputMode::KeyboardMouse);
        }
    }

    /// A controller button press or a stick/trigger beyond its dead zone.
    pub fn pad_input(&mut self, family: PadFamily) {
        if self.family != family {
            self.family = family;
            self.changed = true;
        }
        self.set(InputMode::Controller);
    }

    pub fn key_input(&mut self) {
        self.kbm_used = true;
        if !self.last_kbm_was_key {
            self.last_kbm_was_key = true;
            self.changed = true;
        }
        self.set(InputMode::KeyboardMouse);
    }

    pub fn mouse_moved(&mut self, dx: f32, dy: f32) {
        if self.mode == InputMode::KeyboardMouse && !self.last_kbm_was_key {
            return;
        }
        self.mouse_travel += (dx * dx + dy * dy).sqrt();
        if self.mouse_travel >= MOUSE_SWITCH_DISTANCE {
            self.mouse_travel = 0.0;
            self.mouse_used();
        }
    }

    pub fn mouse_button(&mut self) {
        self.mouse_used();
    }

    fn mouse_used(&mut self) {
        self.kbm_used = true;
        if self.last_kbm_was_key {
            self.last_kbm_was_key = false;
            self.changed = true;
        }
        self.set(InputMode::KeyboardMouse);
    }

    pub fn touch(&mut self) {
        self.set(InputMode::Touch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_until_keyboard_or_mouse() {
        let mut t = InputModeTracker::new(false);
        assert_eq!(t.hints(), Hints::None);
        t.pad_connected(PadFamily::PlayStation);
        assert_eq!(t.hints(), Hints::Pad(PadFamily::PlayStation));
        assert!(t.take_changed());
        t.mouse_moved(1.0, 1.0);
        assert!(t.show_pad_glyphs(), "jitter does not switch");
        t.mouse_moved(5.0, 5.0);
        assert_eq!(t.mode(), InputMode::KeyboardMouse);
        assert_eq!(t.hints(), Hints::None);
        t.key_input();
        assert_eq!(t.hints(), Hints::Keys);
        t.pad_input(PadFamily::Xbox);
        assert_eq!(t.hints(), Hints::Pad(PadFamily::Xbox));
        // Once keyboard/mouse were used, a newly connected pad does not switch by itself.
        t.key_input();
        t.pad_connected(PadFamily::Nintendo);
        assert_eq!(t.mode(), InputMode::KeyboardMouse);
        t.pad_disconnected();
        t.pad_input(PadFamily::Nintendo);
        t.pad_disconnected();
        assert_eq!(t.mode(), InputMode::KeyboardMouse, "last pad gone");
    }

    #[test]
    fn touch_device() {
        let mut t = InputModeTracker::new(true);
        assert_eq!(t.mode(), InputMode::Touch);
        t.pad_connected(PadFamily::Xbox);
        assert_eq!(t.mode(), InputMode::Touch, "touch is not a keyboard, but the player chose to touch");
        t.pad_input(PadFamily::Xbox);
        assert_eq!(t.mode(), InputMode::Controller);
        t.touch();
        assert_eq!(t.hints(), Hints::None);
    }

    #[test]
    fn families() {
        // DualShock 4 (054c:09cc) on USB, Xbox 360 (045e:028e), Switch Pro (057e:2009).
        assert_eq!(PadFamily::from_sdl_guid("030000004c050000cc09000011810000"), PadFamily::PlayStation);
        assert_eq!(PadFamily::from_sdl_guid("030000005e0400008e02000014010000"), PadFamily::Xbox);
        assert_eq!(PadFamily::from_sdl_guid("050000007e0500000920000001800000"), PadFamily::Nintendo);
        assert_eq!(sdl_guid_vid_pid("030000004c050000cc09000011810000"), Some((0x054c, 0x09cc)));
        assert_eq!(sdl_guid_vid_pid("xinput"), None);
        assert_eq!(PadFamily::from_name("PS5 Controller"), PadFamily::PlayStation);
        assert_eq!(PadFamily::from_name("Nintendo Switch Pro Controller"), PadFamily::Nintendo);
        assert_eq!(PadFamily::from_name("Steam Deck"), PadFamily::Xbox);
    }
}
