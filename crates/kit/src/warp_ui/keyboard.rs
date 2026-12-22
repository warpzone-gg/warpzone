//! The warp menu's own on-screen keyboard for text fields (save names,
//! renaming; docs/warp-menu.md §3). It opens only on **A** on the field (or a
//! tap on it); never because the focus landed on a field.
//!
//! Layout: digits, QWERTZ with umlauts and ß, the marks `- . !`, then ⇧,
//! space, ⌫ and Fertig. The first character is upper case, then it goes on in
//! lower case. **A** types the key, **X** deletes a character, **START** is
//! "Fertig", **B** cancels. At most 40 characters; left empty, the automatic
//! name applies. (The account picker's name/code keyboard,
//! [`crate::accounts::OnScreenKeyboard`], keeps its own stricter alphabet.)

use super::Intent;
use serde::{Deserialize, Serialize};

/// Longest text.
pub const MAX_CHARS: usize = 40;

/// A key of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OskKey {
    Char(char),
    Shift,
    Space,
    Backspace,
    Done,
}

const ROWS: [&str; 4] = ["1234567890", "qwertzuiopü", "asdfghjklöä", "yxcvbnmß-.!"];

/// What a key press did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OskResult {
    /// Still typing.
    Typing,
    /// "Fertig": the text (trimmed; empty = the automatic name).
    Done(String),
    Cancelled,
}

/// The keyboard and its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextKeyboard {
    text: String,
    row: usize,
    col: usize,
    /// ⇧ pressed for the next character.
    shift: bool,
}

impl TextKeyboard {
    /// Open on `initial` (renaming starts from the current name).
    pub fn new(initial: &str) -> TextKeyboard {
        TextKeyboard { text: initial.chars().take(MAX_CHARS).collect(), row: 1, col: 0, shift: false }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The rows of keys to draw.
    pub fn rows() -> Vec<Vec<OskKey>> {
        let mut rows: Vec<Vec<OskKey>> = ROWS.iter().map(|r| r.chars().map(OskKey::Char).collect()).collect();
        rows.push(vec![OskKey::Shift, OskKey::Space, OskKey::Backspace, OskKey::Done]);
        rows
    }

    /// (row, column) of the highlighted key.
    pub fn cursor(&self) -> (usize, usize) {
        (self.row, self.col)
    }

    /// Whether letters come out upper case now: the first character, or after ⇧.
    pub fn upper(&self) -> bool {
        self.shift || self.text.is_empty()
    }

    /// What a key types now (with case).
    pub fn char_of(&self, k: OskKey) -> Option<char> {
        match k {
            OskKey::Char(c) if self.upper() => Some(if c == 'ß' { 'ß' } else { c.to_uppercase().next().unwrap_or(c) }),
            OskKey::Char(c) => Some(c),
            OskKey::Space => Some(' '),
            _ => None,
        }
    }

    fn key(&self) -> OskKey {
        let rows = Self::rows();
        rows[self.row][self.col.min(rows[self.row].len() - 1)]
    }

    fn type_char(&mut self, c: char) {
        if self.text.chars().count() < MAX_CHARS {
            self.text.push(c);
            self.shift = false;
        }
    }

    /// Typed on a real keyboard (or the system keyboard on touch).
    pub fn type_text(&mut self, s: &str) {
        for c in s.chars().filter(|c| !c.is_control()) {
            self.type_char(c);
        }
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    /// Controller input.
    pub fn input(&mut self, i: Intent) -> OskResult {
        let rows = Self::rows();
        match i {
            Intent::Up | Intent::Down => {
                let n = rows.len();
                let x = self.col as f32 / rows[self.row].len() as f32;
                self.row = if i == Intent::Up { (self.row + n - 1) % n } else { (self.row + 1) % n };
                self.col = ((x * rows[self.row].len() as f32).round() as usize).min(rows[self.row].len() - 1);
            }
            Intent::Left | Intent::Right => {
                let n = rows[self.row].len();
                self.col = if i == Intent::Left { (self.col + n - 1) % n } else { (self.col + 1) % n };
            }
            Intent::Accept => match self.key() {
                OskKey::Shift => self.shift = !self.shift,
                OskKey::Backspace => self.backspace(),
                OskKey::Done => return OskResult::Done(self.text.trim().to_string()),
                k => {
                    if let Some(c) = self.char_of(k) {
                        self.type_char(c);
                    }
                }
            },
            Intent::Restart => self.backspace(),
            Intent::Start => return OskResult::Done(self.text.trim().to_string()),
            Intent::Back => return OskResult::Cancelled,
            _ => {}
        }
        OskResult::Typing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_letter_upper_then_lower_x_deletes_start_is_done() {
        let mut k = TextKeyboard::new("");
        // Row 1 starts at q.
        assert_eq!(k.input(Intent::Accept), OskResult::Typing);
        assert_eq!(k.input(Intent::Accept), OskResult::Typing);
        assert_eq!(k.text(), "Qq");
        k.input(Intent::Restart);
        assert_eq!(k.text(), "Q");
        k.input(Intent::Left); // wraps to ü
        k.input(Intent::Accept);
        assert_eq!(k.text(), "Qü");
        k.type_text(&"x".repeat(60));
        assert_eq!(k.text().chars().count(), MAX_CHARS);
        assert_eq!(k.input(Intent::Start), OskResult::Done(k.text().to_string()));
        assert_eq!(TextKeyboard::new("Alt").input(Intent::Back), OskResult::Cancelled);
        assert_eq!(TextKeyboard::new("  ").input(Intent::Start), OskResult::Done(String::new()), "empty: the automatic name");
    }

    #[test]
    fn the_bottom_row_has_shift_space_delete_done() {
        let mut k = TextKeyboard::new("ab");
        for _ in 0..3 {
            k.input(Intent::Down);
        }
        assert_eq!(k.cursor().0, 4);
        k.input(Intent::Left);
        k.input(Intent::Left);
        k.input(Intent::Left);
        k.input(Intent::Left);
        assert_eq!(TextKeyboard::rows()[4][k.cursor().1], OskKey::Shift);
        k.input(Intent::Accept);
        assert!(k.upper());
        k.input(Intent::Up);
        k.input(Intent::Accept);
        assert_eq!(k.text(), "abY");
        assert!(!k.upper());
    }
}
