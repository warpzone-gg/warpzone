//! The warp menu (docs/warp-menu.md): the same menu in every Warpzone game,
//! drawn by the game in its own style.
//!
//! The kit owns **what the menu is and how it behaves**: its tabs, rows and
//! their order, where the focus goes on every button, the value lists, the
//! dialogs and their choices, the figure cards with one cursor per
//! controller, the on-screen keyboard, the remapping steps, the save list and
//! its retention, the list of games the round can switch to, and the seat
//! commands and option changes all of that produces. The game owns **what it
//! looks like and what it means for the match**: it draws [`menu::View`], feeds
//! input, routes the commands and changes through its network channel,
//! applies them at once (mid-game, never asking for a restart), carries a
//! match over to a new map, saves and loads its own state, and switches
//! games with [`crate::warp`].
//!
//! * [`options`]: the option tree (tab Spielmodus), per-figure values, map debounce.
//! * [`roster`]: the Players tab's chain input → player → figure, its dialogs.
//! * [`cards`]: the figure cards: everyone sets up their figure at once.
//! * [`saves`]: the save list (tab Spielstand) with automatic saves.
//! * [`switch`]: the games this round can switch to (tab Spiel wechseln).
//! * [`keyboard`]: the on-screen keyboard for text fields.
//! * [`remap`]: remapping one controller's buttons.
//! * [`main_account`]: the main account and switching it (copy or load).
//! * [`net`]: what the devices of an online round tell each other for the menu.
//! * [`who_plays`]: "Who plays?" as one big controller for everybody (2026-11-18).
//! * [`menu`]: the whole menu: [`menu::WarpUi`].

pub mod cards;
pub mod keyboard;
pub mod main_account;
pub mod menu;
pub mod net;
pub mod options;
pub mod remap;
pub mod roster;
pub mod saves;
pub mod switch;
pub mod who_plays;

pub use menu::{UiEvent, View, WarpUi};

use crate::input::glyphs::{Key, PadButton};
use serde::{Deserialize, Serialize};

/// What a button means in the warp menu. The same buttons in every game
/// (docs/warp-menu.md §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Up,
    Down,
    Left,
    Right,
    /// A: select, open a value list, open the keyboard on a text field.
    Accept,
    /// B: back (dialog → value list/submenu → card "done" → close the menu).
    Back,
    /// X: restart (asks first). On the keyboard: delete a character.
    Restart,
    /// Y: main menu (asks first).
    MainMenu,
    /// LB: previous tab (in the cards: previous figure).
    PrevTab,
    /// RB: next tab (in the cards: next figure).
    NextTab,
    /// START (☰): opens the menu in the game; in the menu: resume; in a dialog: cancel; on the keyboard: done.
    Start,
    /// View (⧉): quit the game (asks first).
    View,
}

impl Intent {
    /// A controller button (by position: South is A on Xbox).
    pub fn from_pad(b: PadButton) -> Option<Intent> {
        Some(match b {
            PadButton::South => Intent::Accept,
            PadButton::East => Intent::Back,
            PadButton::West => Intent::Restart,
            PadButton::North => Intent::MainMenu,
            PadButton::LeftBumper => Intent::PrevTab,
            PadButton::RightBumper => Intent::NextTab,
            PadButton::Menu => Intent::Start,
            PadButton::View => Intent::View,
            _ => return None,
        })
    }

    /// The keyboard is only a spare controller (§3): arrows, Enter, Esc, Q/E
    /// for the tabs. No key is ever written on a button (rule 2).
    pub fn from_key(k: &Key) -> Option<Intent> {
        Some(match k {
            Key::Up => Intent::Up,
            Key::Down => Intent::Down,
            Key::Left => Intent::Left,
            Key::Right => Intent::Right,
            Key::Enter | Key::Space => Intent::Accept,
            Key::Esc => Intent::Back,
            Key::Char('q' | 'Q') => Intent::PrevTab,
            Key::Char('e' | 'E') => Intent::NextTab,
            _ => return None,
        })
    }

    fn repeats(self) -> bool {
        matches!(self, Intent::Up | Intent::Down | Intent::Left | Intent::Right)
    }
}

/// First repeat of a held direction after this long ...
pub const REPEAT_FIRST_MS: u32 = 320;
/// ... then one every this long.
pub const REPEAT_MS: u32 = 140;
/// A stick counts as a d-pad press from this much deflection on (0..1).
pub const STICK_THRESHOLD: f32 = 0.6;

/// Held d-pad and stick directions repeat (§3): one press at once, the first
/// repeat after [`REPEAT_FIRST_MS`], then every [`REPEAT_MS`]. One per
/// controller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repeat {
    held: Option<(Intent, u32, bool)>,
    stick: Option<Intent>,
}

impl Repeat {
    /// A button went down: the intent to act on now.
    pub fn press(&mut self, i: Intent) -> Intent {
        if i.repeats() {
            self.held = Some((i, 0, false));
        }
        i
    }

    pub fn release(&mut self, i: Intent) {
        if self.held.is_some_and(|h| h.0 == i) {
            self.held = None;
        }
    }

    /// The left stick's position (-1..1, y down). A new direction past
    /// [`STICK_THRESHOLD`] acts like a press; back to the middle like a release.
    pub fn stick(&mut self, x: f32, y: f32) -> Option<Intent> {
        let dir = if x.abs() >= y.abs() && x.abs() >= STICK_THRESHOLD {
            Some(if x > 0.0 { Intent::Right } else { Intent::Left })
        } else if y.abs() >= STICK_THRESHOLD {
            Some(if y > 0.0 { Intent::Down } else { Intent::Up })
        } else {
            None
        };
        if dir == self.stick {
            return None;
        }
        if let Some(old) = self.stick.take() {
            self.release(old);
        }
        self.stick = dir;
        dir.map(|d| self.press(d))
    }

    /// Time passed: the repeats due now.
    pub fn tick(&mut self, ms: u32) -> Vec<Intent> {
        let mut out = Vec::new();
        if let Some((i, t, started)) = &mut self.held {
            *t += ms;
            loop {
                let due = if *started { REPEAT_MS } else { REPEAT_FIRST_MS };
                if *t < due {
                    break;
                }
                *t -= due;
                *started = true;
                out.push(*i);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_directions_repeat_after_320_then_every_140_ms() {
        let mut r = Repeat::default();
        assert_eq!(r.press(Intent::Down), Intent::Down);
        assert!(r.tick(300).is_empty());
        assert_eq!(r.tick(20), [Intent::Down]);
        assert!(r.tick(139).is_empty());
        assert_eq!(r.tick(1 + 140), [Intent::Down, Intent::Down]);
        r.release(Intent::Down);
        assert!(r.tick(1000).is_empty());
        assert_eq!(r.press(Intent::Accept), Intent::Accept);
        assert!(r.tick(1000).is_empty(), "A does not repeat");
    }

    #[test]
    fn the_stick_counts_from_60_percent() {
        let mut r = Repeat::default();
        assert_eq!(r.stick(0.5, 0.0), None);
        assert_eq!(r.stick(0.7, 0.1), Some(Intent::Right));
        assert_eq!(r.stick(0.9, 0.0), None, "still the same direction");
        assert_eq!(r.tick(320), [Intent::Right]);
        assert_eq!(r.stick(0.0, -0.8), Some(Intent::Up));
        assert_eq!(r.stick(0.0, 0.0), None);
        assert!(r.tick(1000).is_empty());
    }

    #[test]
    fn buttons_are_the_same_everywhere() {
        assert_eq!(Intent::from_pad(PadButton::West), Some(Intent::Restart));
        assert_eq!(Intent::from_pad(PadButton::North), Some(Intent::MainMenu));
        assert_eq!(Intent::from_pad(PadButton::View), Some(Intent::View));
        assert_eq!(Intent::from_key(&Key::Char('e')), Some(Intent::NextTab));
        assert_eq!(Intent::from_key(&Key::Esc), Some(Intent::Back));
    }
}
