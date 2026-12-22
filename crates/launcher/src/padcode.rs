//! Controller codes (2026-11-04): every code the launcher shows — room
//! join code, friend code, link code — is also shown as a row of controller
//! buttons, and every field that takes one has a button to enter it with the
//! controller instead of the on-screen keyboard. The button code is the same
//! code in another notation (`warpzone_protocol::names::to_pad`), so the
//! server never sees it.
//!
//! Entering: the dialog captures the D-pad and A/B/X/Y (`Pad::capture`);
//! View deletes the last press, Start (or Escape) closes. The keyboard's
//! arrow keys and A/B/X/Y keys work too. Once the presses are complete the
//! code is decoded and used at once.

use crate::app::{ACCENT2, App, MUTED, WARN, display};
use crate::pad::{Btn, Glyph, glyph};
use crate::tr::{t, tr};
use eframe::egui::{self, RichText};
use warpzone_protocol::names::{self, FRIEND_CODE_LEN, LINK_CODE_LEN, ROOM_CODE_LEN};

/// Which field the code is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Room,
    Friend,
    Link,
}

impl Target {
    pub fn code_len(self) -> usize {
        match self {
            Target::Room => ROOM_CODE_LEN,
            Target::Friend => FRIEND_CODE_LEN,
            Target::Link => LINK_CODE_LEN,
        }
    }
}

/// An open controller-code entry.
pub struct Entry {
    pub target: Target,
    pub presses: Vec<u8>,
    pub error: bool,
}

impl Entry {
    pub fn new(target: Target) -> Entry {
        Entry { target, presses: Vec::new(), error: false }
    }

    /// Add a press; the decoded code once the presses are complete
    /// (a sequence that is no code starts over, with `error` set).
    pub fn press(&mut self, sym: u8) -> Option<String> {
        let len = names::pad_len(self.target.code_len());
        if self.presses.len() >= len {
            self.presses.clear();
        }
        self.error = false;
        self.presses.push(sym & 7);
        if self.presses.len() < len {
            return None;
        }
        let code = names::from_pad(&self.presses, self.target.code_len());
        if code.is_none() {
            self.error = true;
            self.presses.clear();
        }
        code
    }
}

/// The code's buttons as glyphs, in groups of five (nothing if it is no code).
pub fn show(ui: &mut egui::Ui, code: &str, size: f32) {
    let Some(p) = names::to_pad(&names::normalize_code(code)) else { return };
    presses(ui, &p, size);
}

fn presses(ui: &mut egui::Ui, p: &[u8], size: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (i, s) in p.iter().enumerate() {
            if i > 0 && i % 5 == 0 {
                ui.add_space(size * 0.5);
            }
            glyph(ui, Glyph::of_code(*s), size).on_hover_text(t("lc-padcode-about"));
        }
    });
}

/// The small button beside a code field that opens the entry.
pub fn open_button(ui: &mut egui::Ui) -> bool {
    ui.button(t("lc-padcode-enter")).on_hover_text(t("lc-padcode-enter-about")).clicked()
}

impl App {
    pub fn open_pad_entry(&mut self, target: Target) {
        self.pad_entry = Some(Entry::new(target));
        self.pad.capture = true;
    }

    pub fn pad_code_modal(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.pad_entry.take() else { return };
        let mut done = None;
        let mut close = false;
        let mut syms = self.pad.take_codes();
        // The keyboard: arrows and the letters of the face buttons.
        ctx.input_mut(|i| {
            for (k, s) in [
                (egui::Key::ArrowUp, 0),
                (egui::Key::ArrowRight, 1),
                (egui::Key::ArrowDown, 2),
                (egui::Key::ArrowLeft, 3),
                (egui::Key::A, 4),
                (egui::Key::B, 5),
                (egui::Key::X, 6),
                (egui::Key::Y, 7),
            ] {
                if i.consume_key(egui::Modifiers::NONE, k) {
                    syms.push(s);
                }
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) {
                e.presses.pop();
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                close = true;
            }
        });
        for s in syms {
            if let Some(c) = e.press(s) {
                done = Some(c);
            }
        }
        if self.pad.take(Btn::View) {
            e.presses.pop();
        }
        if self.pad.take(Btn::Start) {
            close = true;
        }
        let len = names::pad_len(e.target.code_len());
        egui::Modal::new(egui::Id::unique("pad-code")).backdrop_color(egui::Color32::from_black_alpha(170)).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new(t("lc-padcode-title")).font(display(22.0)).color(egui::Color32::WHITE));
            ui.label(RichText::new(tr!("lc-padcode-how", count = len)).color(MUTED));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for i in 0..len {
                    if i > 0 && i % 5 == 0 {
                        ui.add_space(14.0);
                    }
                    match e.presses.get(i) {
                        Some(s) => {
                            glyph(ui, Glyph::of_code(*s), 28.0);
                        }
                        None => {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                            ui.painter().circle_stroke(r.center(), 13.0, egui::Stroke::new(1.0, MUTED));
                        }
                    }
                }
            });
            if e.error {
                ui.label(RichText::new(t("lc-padcode-wrong")).color(WARN));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                glyph(ui, Glyph::View, 22.0);
                if ui.button(t("lc-padcode-delete")).clicked() {
                    e.presses.pop();
                }
                ui.add_space(10.0);
                glyph(ui, Glyph::Menu, 22.0);
                if ui.button(t("lc-padcode-cancel")).clicked() {
                    close = true;
                }
            });
            ui.label(RichText::new(t("lc-padcode-sides")).color(ACCENT2).size(13.0));
        });
        if let Some(code) = done {
            self.pad.capture = false;
            match e.target {
                Target::Room => {
                    self.code_input = code;
                    self.join_code();
                }
                Target::Friend => self.friend_by_code(code),
                Target::Link => self.link_with_code(code),
            }
            return;
        }
        if !close {
            self.pad_entry = Some(e);
        }
        self.pad.capture = self.pad_entry.is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_become_the_code() {
        let mut e = Entry::new(Target::Room);
        let p = names::to_pad("K7QM3X").unwrap();
        let mut got = None;
        for s in &p {
            assert!(got.is_none());
            got = e.press(*s);
        }
        assert_eq!(got.as_deref(), Some("K7QM3X"));
        // Past the last code: starts over and says so.
        let mut e = Entry::new(Target::Room);
        for _ in 0..names::pad_len(ROOM_CODE_LEN) {
            assert!(e.press(7).is_none());
        }
        assert!(e.error && e.presses.is_empty());
    }
}
