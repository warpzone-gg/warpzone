//! Remapping one controller's buttons (docs/warp-menu.md §4, decided
//! 2026-11-09: small, at the bottom of "Wer spielt?"; kept on this device per
//! controller for every Warpzone game).
//!
//! Every function is asked for in turn and the player presses the button for
//! it. While it runs, the controller's buttons do nothing else. A step nobody
//! answers is skipped after [`ASK_MS`] (it stays as it was); a button already
//! used for another function is refused. At the end the new layout must be
//! confirmed with its own new A within [`CONFIRM_MS`], or the old one stays —
//! nobody locks themselves out. The result goes to
//! [`warpzone_core::controllers::Controllers::set_remap`]; the game applies it
//! to that controller's input in every game from then on.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How long a step waits before it is skipped.
pub const ASK_MS: u32 = 8000;
/// How long the new layout waits for its confirmation.
pub const CONFIRM_MS: u32 = 15000;

/// The functions asked for, in order: (id, glyph name). The ids are the
/// keys of the stored map; the glyph names draw with [`crate::input`].
pub const FUNCTIONS: [(&str, &str); 20] = [
    ("south", "south"),
    ("east", "east"),
    ("west", "west"),
    ("north", "north"),
    ("lb", "lb"),
    ("rb", "rb"),
    ("lt", "lt"),
    ("rt", "rt"),
    ("menu", "menu"),
    ("view", "view"),
    ("ls-press", "ls-press"),
    ("rs-press", "rs-press"),
    ("dpad-up", "dpad-up"),
    ("dpad-down", "dpad-down"),
    ("dpad-left", "dpad-left"),
    ("dpad-right", "dpad-right"),
    ("ls-x", "ls-leftright"),
    ("ls-y", "ls-updown"),
    ("rs-x", "rs-leftright"),
    ("rs-y", "rs-updown"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Asking for [`FUNCTIONS`]`[step]`.
    Ask { step: usize },
    /// Waiting for the new A.
    Confirm,
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemapEvent {
    /// `function` is now `physical`.
    Set { function: String, physical: String },
    /// Already used for `function`: press another.
    Duplicate { function: String },
    /// Nothing pressed in time: stays as it was.
    Skipped { function: String },
    /// Confirmed: store this (function → physical, only the changed ones).
    Confirmed(BTreeMap<String, String>),
    /// Not confirmed in time (or cancelled): the old layout stays.
    Kept,
}

/// One remapping session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remap {
    phase: Phase,
    /// The controller's current layout (function → physical), for "wie bisher"
    /// and to know the default physical input of each function.
    before: BTreeMap<String, String>,
    map: BTreeMap<String, String>,
    elapsed: u32,
}

impl Remap {
    /// Start from the controller's stored remapping (function → physical;
    /// empty for the default layout).
    pub fn new(current: BTreeMap<String, String>) -> Remap {
        Remap { phase: Phase::Ask { step: 0 }, before: current, map: BTreeMap::new(), elapsed: 0 }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The new layout so far (only the changed functions).
    pub fn changes(&self) -> &BTreeMap<String, String> {
        &self.map
    }

    /// Time left in this step / for the confirmation, in ms.
    pub fn left_ms(&self) -> u32 {
        let total = if self.phase == Phase::Confirm { CONFIRM_MS } else { ASK_MS };
        total.saturating_sub(self.elapsed)
    }

    fn next(&mut self) {
        self.elapsed = 0;
        self.phase = match self.phase {
            Phase::Ask { step } if step + 1 < FUNCTIONS.len() => Phase::Ask { step: step + 1 },
            _ => Phase::Confirm,
        };
    }

    fn physical_of(&self, function: &str) -> Option<String> {
        self.map.get(function).or_else(|| self.before.get(function)).cloned()
    }

    /// A physical input of this controller was pressed (`"button:1"`,
    /// `"axis:0+"` — whatever names the game uses for raw inputs).
    pub fn press(&mut self, physical: &str) -> Option<RemapEvent> {
        match self.phase {
            Phase::Ask { step } => {
                let f = FUNCTIONS[step].0;
                if let Some((other, _)) = self.map.iter().find(|(k, v)| *v == physical && k.as_str() != f) {
                    self.elapsed = 0;
                    return Some(RemapEvent::Duplicate { function: other.clone() });
                }
                self.map.insert(f.to_string(), physical.to_string());
                self.next();
                Some(RemapEvent::Set { function: f.to_string(), physical: physical.to_string() })
            }
            Phase::Confirm => {
                // Only the new A confirms.
                (self.physical_of("south").as_deref() == Some(physical)).then(|| RemapEvent::Confirmed(self.result()))
            }
        }
    }

    /// The full stored layout after confirmation: the old one with the changes on top.
    fn result(&self) -> BTreeMap<String, String> {
        let mut r = self.before.clone();
        r.extend(self.map.clone());
        r
    }

    /// "Überspringen": this function stays as it was.
    pub fn skip(&mut self) -> Option<RemapEvent> {
        if let Phase::Ask { step } = self.phase {
            self.next();
            return Some(RemapEvent::Skipped { function: FUNCTIONS[step].0.to_string() });
        }
        None
    }

    /// "Nochmal": start over.
    pub fn again(&mut self) {
        *self = Remap::new(self.before.clone());
    }

    /// Time passed.
    pub fn tick(&mut self, ms: u32) -> Option<RemapEvent> {
        self.elapsed += ms;
        match self.phase {
            Phase::Ask { .. } if self.elapsed >= ASK_MS => self.skip(),
            Phase::Confirm if self.elapsed >= CONFIRM_MS => Some(RemapEvent::Kept),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_a_and_b_and_confirm_with_the_new_a() {
        let mut r = Remap::new(BTreeMap::new());
        assert_eq!(r.press("button:1"), Some(RemapEvent::Set { function: "south".into(), physical: "button:1".into() }));
        assert_eq!(r.press("button:1"), Some(RemapEvent::Duplicate { function: "south".into() }));
        r.press("button:0");
        assert_eq!(r.tick(ASK_MS), Some(RemapEvent::Skipped { function: "west".into() }));
        while r.phase() != Phase::Confirm {
            r.skip();
        }
        assert_eq!(r.press("button:0"), None, "the old A does not confirm");
        let Some(RemapEvent::Confirmed(m)) = r.press("button:1") else { panic!() };
        assert_eq!((m["south"].as_str(), m["east"].as_str(), m.len()), ("button:1", "button:0", 2));
    }

    #[test]
    fn unconfirmed_keeps_the_old_layout() {
        let mut r = Remap::new(BTreeMap::new());
        while r.phase() != Phase::Confirm {
            r.skip();
        }
        assert_eq!(r.tick(CONFIRM_MS - 1), None);
        assert_eq!(r.tick(1), Some(RemapEvent::Kept));
    }
}
