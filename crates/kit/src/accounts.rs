//! The per-seat account picker (design §1, warpzone-game.md §5): "one
//! controller, one player, one Warpzone account".
//!
//! In the game's setup screen each controller's **first option is the
//! account**. Cycling it ([`AccountPicker::next`]/[`AccountPicker::prev`])
//! goes through every account on this machine that no other seat uses, then
//! *Enter link code* and *New account*. Every step returns a [`Selection`]
//! with that account's stored player settings for this game, which the game
//! applies **immediately** (colour, character, controls). Changes the player
//! makes to their settings go back with [`AccountPicker::save_settings`].
//!
//! *Enter link code* and *New account* open a [`TextEntry`] with an
//! on-screen keyboard a controller can type on (and a real keyboard too).
//!
//! The picker works on any [`AccountStore`]: `core_store::HomeAccounts`
//! (feature `core-sync`) is the real one — the accounts of this machine's
//! Warpzone home (`warpzone_core::accounts`), registered and linked against
//! the server; [`MemoryAccounts`] is for tests and demos.

use serde_json::Value;
use std::collections::BTreeMap;

/// A Warpzone account on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalAccount {
    /// Local id (`"primary"` for the machine's first account).
    pub id: String,
    /// The username, or the chosen name while it is not registered yet.
    pub name: String,
    /// Registered with the server (has its username).
    pub registered: bool,
    /// The chosen name was taken: ask for another one next time.
    pub name_conflict: bool,
    /// Unix seconds of the last use; the picker lists recent ones first.
    pub last_used: i64,
}

/// Where accounts and their per-game player settings live.
pub trait AccountStore {
    /// Every account on this machine, most recently used first.
    fn accounts(&self) -> Vec<LocalAccount>;
    /// A new account (works offline; registered when a server is reachable).
    fn create(&mut self, name: &str) -> crate::Result<LocalAccount>;
    /// Add the account behind a link code (made on another device) to this
    /// machine. Needs the server; may block for a few seconds.
    fn link(&mut self, code: &str) -> crate::Result<LocalAccount>;
    /// Choose another name for an account that is not registered yet (its
    /// name was taken: `name_conflict`).
    fn rename(&mut self, id: &str, name: &str) -> crate::Result<LocalAccount> {
        let _ = (id, name);
        Err(crate::Error::Other("this account store cannot rename".into()))
    }
    /// Mark as just used.
    fn touch(&mut self, id: &str);
    /// The account's player settings for `game` (JSON the game defines).
    fn player_settings(&self, id: &str, game: &str) -> Option<Value>;
    fn set_player_settings(&mut self, id: &str, game: &str, settings: &Value) -> crate::Result<()>;
}

/// An in-memory store for tests, demos and games without a Warpzone home.
#[derive(Clone, Debug, Default)]
pub struct MemoryAccounts {
    pub list: Vec<LocalAccount>,
    pub settings: BTreeMap<(String, String), Value>,
    /// Link codes [`AccountStore::link`] accepts, and the name each gives.
    pub link_codes: BTreeMap<String, String>,
    clock: i64,
}

impl MemoryAccounts {
    pub fn with_names(names: &[&str]) -> MemoryAccounts {
        let mut m = MemoryAccounts::default();
        for (i, n) in names.iter().enumerate() {
            m.list.push(LocalAccount {
                id: if i == 0 { "primary".into() } else { format!("a{i}") },
                name: n.to_string(),
                registered: true,
                name_conflict: false,
                last_used: (names.len() - i) as i64,
            });
        }
        m.clock = names.len() as i64;
        m
    }
}

impl AccountStore for MemoryAccounts {
    fn accounts(&self) -> Vec<LocalAccount> {
        let mut v = self.list.clone();
        v.sort_by(|a, b| b.last_used.cmp(&a.last_used).then(a.id.cmp(&b.id)));
        v
    }
    fn create(&mut self, name: &str) -> crate::Result<LocalAccount> {
        if !valid_name(name) {
            return Err(crate::Error::Invalid(format!("\"{name}\" is not a valid name")));
        }
        self.clock += 1;
        let a = LocalAccount { id: format!("m{}", self.clock), name: name.into(), registered: false, name_conflict: false, last_used: self.clock };
        self.list.push(a.clone());
        Ok(a)
    }
    fn link(&mut self, code: &str) -> crate::Result<LocalAccount> {
        let code = warpzone_protocol::names::normalize_code(code);
        let name = self.link_codes.remove(&code).ok_or_else(|| crate::Error::Invalid("unknown or expired link code".into()))?;
        let mut a = self.create(&name)?;
        a.registered = true;
        if let Some(x) = self.list.iter_mut().find(|x| x.id == a.id) {
            x.registered = true;
        }
        Ok(a)
    }
    fn rename(&mut self, id: &str, name: &str) -> crate::Result<LocalAccount> {
        if !valid_name(name) {
            return Err(crate::Error::Invalid(format!("\"{name}\" is not a valid name")));
        }
        let a = self.list.iter_mut().find(|a| a.id == id).ok_or_else(|| crate::Error::Other(format!("no account {id}")))?;
        a.name = name.into();
        a.name_conflict = false;
        Ok(a.clone())
    }
    fn touch(&mut self, id: &str) {
        self.clock += 1;
        if let Some(a) = self.list.iter_mut().find(|a| a.id == id) {
            a.last_used = self.clock;
        }
    }
    fn player_settings(&self, id: &str, game: &str) -> Option<Value> {
        self.settings.get(&(id.to_string(), game.to_string())).cloned()
    }
    fn set_player_settings(&mut self, id: &str, game: &str, settings: &Value) -> crate::Result<()> {
        self.settings.insert((id.to_string(), game.to_string()), settings.clone());
        Ok(())
    }
}

/// Whether a player may pick this name (the server's username rule).
pub fn valid_name(name: &str) -> bool {
    warpzone_protocol::names::valid_username(name)
}

/// One entry of the account cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerItem {
    Account(LocalAccount),
    /// Play without an account (nothing is synced). Only when enabled.
    Guest,
    EnterLinkCode,
    NewAccount,
}

/// The account a seat now plays as, with its stored settings for the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    /// `None` = guest.
    pub account: Option<LocalAccount>,
    /// Apply these right away (`None`: the account has no settings for
    /// this game yet — keep the seat's current ones).
    pub settings: Option<Value>,
}

/// Picker options.
#[derive(Clone, Debug, Default)]
pub struct PickerOptions {
    /// Offer "Guest" (play without an account).
    pub guest: bool,
    /// Start on this account id (e.g. the one handed over by warp).
    pub initial: Option<String>,
}

/// What the picker shows right now.
#[derive(Clone, Debug, PartialEq)]
pub enum PickerMode {
    /// Cycling through [`PickerItem`]s.
    Browse,
    /// Typing a link code or a new name.
    Entry(TextEntry),
}

/// One seat's account picker.
#[derive(Clone, Debug)]
pub struct AccountPicker {
    game: String,
    options: PickerOptions,
    items: Vec<PickerItem>,
    index: usize,
    mode: PickerMode,
    error: Option<String>,
}

impl AccountPicker {
    /// `taken`: account ids other seats already use (skipped while cycling).
    pub fn new(store: &dyn AccountStore, game: &str, options: PickerOptions, taken: &[String]) -> AccountPicker {
        let mut p = AccountPicker { game: game.into(), options, items: Vec::new(), index: 0, mode: PickerMode::Browse, error: None };
        p.reload(store);
        let initial = p.options.initial.clone();
        p.index = initial
            .and_then(|id| p.items.iter().position(|i| matches!(i, PickerItem::Account(a) if a.id == id)))
            .or_else(|| p.items.iter().position(|i| p.allowed(i, taken)))
            .unwrap_or(0);
        p
    }

    /// Re-read the store (another seat created an account).
    pub fn reload(&mut self, store: &dyn AccountStore) {
        let current = self.current_account_id();
        self.items = store.accounts().into_iter().map(PickerItem::Account).collect();
        if self.options.guest {
            self.items.push(PickerItem::Guest);
        }
        self.items.push(PickerItem::EnterLinkCode);
        self.items.push(PickerItem::NewAccount);
        if let Some(id) = current {
            self.index = self.items.iter().position(|i| matches!(i, PickerItem::Account(a) if a.id == id)).unwrap_or(0);
        }
        self.index = self.index.min(self.items.len() - 1);
    }

    pub fn items(&self) -> &[PickerItem] {
        &self.items
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn current(&self) -> &PickerItem {
        &self.items[self.index]
    }

    pub fn mode(&self) -> &PickerMode {
        &self.mode
    }

    /// The last error (bad code, server unreachable), until the next action.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn current_account_id(&self) -> Option<String> {
        match self.items.get(self.index) {
            Some(PickerItem::Account(a)) => Some(a.id.clone()),
            _ => None,
        }
    }

    fn allowed(&self, item: &PickerItem, taken: &[String]) -> bool {
        match item {
            PickerItem::Account(a) => !taken.contains(&a.id),
            _ => true,
        }
    }

    /// What the seat plays as now: an account (with its settings) or guest.
    /// `None` while on *Enter link code* / *New account*.
    pub fn selection(&self, store: &dyn AccountStore) -> Option<Selection> {
        match self.current() {
            PickerItem::Account(a) => Some(Selection { account: Some(a.clone()), settings: store.player_settings(&a.id, &self.game) }),
            PickerItem::Guest => Some(Selection { account: None, settings: None }),
            _ => None,
        }
    }

    fn step(&mut self, store: &dyn AccountStore, taken: &[String], forward: bool) -> Option<Selection> {
        if self.mode != PickerMode::Browse {
            return None;
        }
        self.error = None;
        let n = self.items.len();
        for k in 1..=n {
            let i = if forward { (self.index + k) % n } else { (self.index + n * 2 - k) % n };
            if self.allowed(&self.items[i], taken) {
                self.index = i;
                return self.selection(store);
            }
        }
        None
    }

    /// Next entry (skipping accounts of other seats). Returns the new
    /// selection to apply, or `None` on the link-code / new-account entries.
    pub fn next(&mut self, store: &dyn AccountStore, taken: &[String]) -> Option<Selection> {
        self.step(store, taken, true)
    }

    pub fn prev(&mut self, store: &dyn AccountStore, taken: &[String]) -> Option<Selection> {
        self.step(store, taken, false)
    }

    /// Confirm (A / Enter) on the current entry: opens the text entry on
    /// *Enter link code* / *New account*, and on an account whose name was
    /// taken (`name_conflict`: "choose another name"). Returns whether it
    /// opened one.
    pub fn activate(&mut self) -> bool {
        if self.mode != PickerMode::Browse {
            return false;
        }
        self.error = None;
        match self.current() {
            PickerItem::EnterLinkCode => self.mode = PickerMode::Entry(TextEntry::link_code()),
            PickerItem::NewAccount => self.mode = PickerMode::Entry(TextEntry::name()),
            PickerItem::Account(a) if a.name_conflict => self.mode = PickerMode::Entry(TextEntry::rename(&a.id, &a.name)),
            _ => return false,
        }
        true
    }

    /// The open text entry, to feed input and draw.
    pub fn entry_mut(&mut self) -> Option<&mut TextEntry> {
        match &mut self.mode {
            PickerMode::Entry(e) => Some(e),
            PickerMode::Browse => None,
        }
    }

    /// Close the text entry without doing anything.
    pub fn cancel(&mut self) {
        self.mode = PickerMode::Browse;
        self.error = None;
    }

    /// Feed one input to the open text entry; on `Done` it creates or links
    /// the account (blocking for linking) and selects it. Returns the new
    /// selection when that happened.
    pub fn entry_input(&mut self, store: &mut dyn AccountStore, input: EntryInput) -> Option<Selection> {
        let PickerMode::Entry(e) = &mut self.mode else { return None };
        match e.input(input) {
            EntryAction::None => None,
            EntryAction::Cancel => {
                self.cancel();
                None
            }
            EntryAction::Done => self.submit(store).ok(),
        }
    }

    /// Create / link with the entry's text and select the result.
    pub fn submit(&mut self, store: &mut dyn AccountStore) -> crate::Result<Selection> {
        let PickerMode::Entry(e) = &self.mode else { return Err(crate::Error::Other("nothing to submit".into())) };
        let text = e.text().to_string();
        let res = match e.kind() {
            EntryKind::Name => store.create(&text),
            EntryKind::LinkCode => store.link(&text),
            EntryKind::Rename => store.rename(e.renaming.as_deref().unwrap_or(""), &text),
        };
        match res {
            Ok(acc) => {
                store.touch(&acc.id);
                self.mode = PickerMode::Browse;
                self.error = None;
                self.reload(store);
                self.index = self.items.iter().position(|i| matches!(i, PickerItem::Account(a) if a.id == acc.id)).unwrap_or(0);
                Ok(Selection { settings: store.player_settings(&acc.id, &self.game), account: Some(acc) })
            }
            Err(err) => {
                self.error = Some(err.to_string());
                Err(err)
            }
        }
    }

    /// Store the seat's current player settings with its account (call when
    /// the player changes colour etc., or when leaving the setup screen).
    pub fn save_settings(&self, store: &mut dyn AccountStore, settings: &Value) -> crate::Result<()> {
        match self.current() {
            PickerItem::Account(a) => store.set_player_settings(&a.id, &self.game, settings),
            _ => Ok(()),
        }
    }

    /// The player starts playing with the selected account: marks it used.
    pub fn commit(&self, store: &mut dyn AccountStore) {
        if let PickerItem::Account(a) = self.current() {
            store.touch(&a.id);
        }
    }

    /// Label for the current entry ("Ada", "Guest", "Enter link code", "New account").
    pub fn label(&self) -> String {
        match self.current() {
            PickerItem::Account(a) => a.name.clone(),
            PickerItem::Guest => crate::i18n::text("wz-account-guest"),
            PickerItem::EnterLinkCode => crate::i18n::text("wz-account-link"),
            PickerItem::NewAccount => crate::i18n::text("wz-account-new"),
        }
    }
}

/// What is being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// A new account's name (3–16 of `A-Z a-z 0-9 _ -`).
    Name,
    /// A link code (8 characters of the code alphabet).
    LinkCode,
    /// Another name for an account whose name was taken.
    Rename,
}

/// One input to a [`TextEntry`]. Suggested bindings (the same in every
/// game, and in the warp menu, docs/warp-menu.md §3): d-pad/stick = `Move`,
/// A = `Press`, X = `Backspace`, B = `Cancel`, Y = `Shift`, Menu/START =
/// `Done`; keyboard: typing = `Char`, Backspace, Enter = `Done`, Esc = `Cancel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryInput {
    Move(Dir),
    Press,
    Backspace,
    Shift,
    Done,
    Cancel,
    Char(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// What an input did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryAction {
    None,
    /// Valid text confirmed.
    Done,
    Cancel,
}

/// A key of the on-screen keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OskKey {
    Char(char),
    Shift,
    Backspace,
    Done,
}

/// The on-screen keyboard: rows of keys and a cursor. Draw
/// [`OnScreenKeyboard::rows`] with the key at [`OnScreenKeyboard::cursor`]
/// highlighted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnScreenKeyboard {
    rows: Vec<Vec<OskKey>>,
    row: usize,
    col: usize,
    shift: bool,
}

impl OnScreenKeyboard {
    fn from_rows(rows: &[&str], shift_key: bool) -> OnScreenKeyboard {
        let mut rows: Vec<Vec<OskKey>> = rows.iter().map(|r| r.chars().map(OskKey::Char).collect()).collect();
        let mut last = Vec::new();
        if shift_key {
            last.push(OskKey::Shift);
        }
        last.push(OskKey::Backspace);
        last.push(OskKey::Done);
        rows.push(last);
        OnScreenKeyboard { rows, row: 0, col: 0, shift: false }
    }

    /// Letters, digits, `_` and `-` (names).
    pub fn names() -> OnScreenKeyboard {
        OnScreenKeyboard::from_rows(&["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM_"], true)
    }

    /// The code alphabet (no 0/O, 1/I/L look-alikes).
    pub fn codes() -> OnScreenKeyboard {
        OnScreenKeyboard::from_rows(&["ABCDEFGH", "JKMNPQRS", "TUVWXYZ2", "3456789"], false)
    }

    pub fn rows(&self) -> &[Vec<OskKey>] {
        &self.rows
    }

    /// (row, column) of the highlighted key.
    pub fn cursor(&self) -> (usize, usize) {
        (self.row, self.col)
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn current(&self) -> OskKey {
        self.rows[self.row][self.col]
    }

    /// The character a key types now (shift applied).
    pub fn char_of(&self, key: OskKey) -> Option<char> {
        match key {
            OskKey::Char(c) if self.shift => Some(c),
            OskKey::Char(c) if self.has_shift() => Some(c.to_ascii_lowercase()),
            OskKey::Char(c) => Some(c),
            _ => None,
        }
    }

    fn has_shift(&self) -> bool {
        self.rows.iter().flatten().any(|k| *k == OskKey::Shift)
    }

    /// Move the cursor (wraps around; up/down keep the relative column).
    pub fn move_cursor(&mut self, dir: Dir) {
        let rows = self.rows.len();
        match dir {
            Dir::Left => {
                let n = self.rows[self.row].len();
                self.col = (self.col + n - 1) % n;
            }
            Dir::Right => {
                let n = self.rows[self.row].len();
                self.col = (self.col + 1) % n;
            }
            Dir::Up | Dir::Down => {
                let from = self.rows[self.row].len();
                self.row = if dir == Dir::Up { (self.row + rows - 1) % rows } else { (self.row + 1) % rows };
                let to = self.rows[self.row].len();
                // Same relative position, so moving onto the short bottom row and back is stable.
                self.col = ((self.col * 2 + 1) * to / (from * 2)).min(to - 1);
            }
        }
    }

    pub fn toggle_shift(&mut self) {
        if self.has_shift() {
            self.shift = !self.shift;
        }
    }
}

/// A text field with its on-screen keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEntry {
    kind: EntryKind,
    text: String,
    keyboard: OnScreenKeyboard,
    /// [`EntryKind::Rename`]: the account.
    renaming: Option<String>,
}

impl TextEntry {
    pub fn name() -> TextEntry {
        let mut keyboard = OnScreenKeyboard::names();
        keyboard.shift = true; // names usually start with a capital
        TextEntry { kind: EntryKind::Name, text: String::new(), keyboard, renaming: None }
    }

    /// Choose another name for account `id`, starting from its current one.
    pub fn rename(id: &str, current: &str) -> TextEntry {
        TextEntry { kind: EntryKind::Rename, text: current.chars().take(16).collect(), keyboard: OnScreenKeyboard::names(), renaming: Some(id.into()) }
    }

    pub fn link_code() -> TextEntry {
        TextEntry { kind: EntryKind::LinkCode, text: String::new(), keyboard: OnScreenKeyboard::codes(), renaming: None }
    }

    pub fn kind(&self) -> EntryKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn keyboard(&self) -> &OnScreenKeyboard {
        &self.keyboard
    }

    pub fn max_len(&self) -> usize {
        match self.kind {
            EntryKind::Name | EntryKind::Rename => 16,
            EntryKind::LinkCode => warpzone_protocol::names::LINK_CODE_LEN,
        }
    }

    /// Whether `Done` would be accepted.
    pub fn valid(&self) -> bool {
        match self.kind {
            EntryKind::Name | EntryKind::Rename => valid_name(&self.text),
            EntryKind::LinkCode => warpzone_protocol::names::is_code(&self.text, warpzone_protocol::names::LINK_CODE_LEN),
        }
    }

    /// Type a character (from a real keyboard or the on-screen one).
    /// Returns whether it was accepted.
    pub fn type_char(&mut self, c: char) -> bool {
        if self.text.len() >= self.max_len() {
            return false;
        }
        let c = match self.kind {
            EntryKind::Name | EntryKind::Rename if c.is_ascii_alphanumeric() || c == '_' || c == '-' => c,
            EntryKind::LinkCode => {
                let up = c.to_ascii_uppercase();
                if !warpzone_protocol::names::CODE_ALPHABET.contains(&(up as u8)) || !up.is_ascii() {
                    return false;
                }
                up
            }
            _ => return false,
        };
        if self.kind != EntryKind::LinkCode && self.text.is_empty() && !c.is_ascii_alphanumeric() {
            return false;
        }
        self.text.push(c);
        // After the first letter of a name, continue in lower case.
        if self.kind == EntryKind::Name && self.text.len() == 1 && self.keyboard.shift {
            self.keyboard.shift = false;
        }
        true
    }

    pub fn backspace(&mut self) -> bool {
        self.text.pop().is_some()
    }

    pub fn input(&mut self, input: EntryInput) -> EntryAction {
        match input {
            EntryInput::Move(d) => self.keyboard.move_cursor(d),
            EntryInput::Shift => self.keyboard.toggle_shift(),
            EntryInput::Char(c) => {
                self.type_char(c);
            }
            EntryInput::Backspace => {
                if !self.backspace() {
                    return EntryAction::Cancel;
                }
            }
            EntryInput::Cancel => return EntryAction::Cancel,
            EntryInput::Done => return if self.valid() { EntryAction::Done } else { EntryAction::None },
            EntryInput::Press => match self.keyboard.current() {
                OskKey::Char(_) => {
                    let c = self.keyboard.char_of(self.keyboard.current()).expect("char key");
                    self.type_char(c);
                }
                OskKey::Shift => self.keyboard.toggle_shift(),
                OskKey::Backspace => {
                    self.backspace();
                }
                OskKey::Done => return if self.valid() { EntryAction::Done } else { EntryAction::None },
            },
        }
        EntryAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cycles_and_applies_settings() {
        let mut store = MemoryAccounts::with_names(&["Ada", "Mia", "Tom"]);
        store.set_player_settings("a1", "tf", &json!({"color": "red"})).unwrap();
        let taken = vec!["primary".to_string()];
        let mut p = AccountPicker::new(&store, "tf", PickerOptions::default(), &taken);
        assert_eq!(p.label(), "Mia", "skips the account another seat uses");
        assert_eq!(p.selection(&store).unwrap().settings, Some(json!({"color": "red"})));
        let s = p.next(&store, &taken).unwrap();
        assert_eq!(s.account.unwrap().name, "Tom");
        assert_eq!(s.settings, None);
        assert_eq!(p.next(&store, &taken), None);
        assert_eq!(p.current(), &PickerItem::EnterLinkCode);
        assert_eq!(p.next(&store, &taken), None);
        assert_eq!(p.current(), &PickerItem::NewAccount);
        assert_eq!(p.next(&store, &taken).unwrap().account.unwrap().name, "Mia", "wraps, skipping Ada");
        assert_eq!(p.prev(&store, &taken), None);
        assert_eq!(p.current(), &PickerItem::NewAccount);
    }

    #[test]
    fn new_account_with_the_on_screen_keyboard() {
        let mut store = MemoryAccounts::with_names(&["Ada"]);
        let mut p = AccountPicker::new(&store, "g", PickerOptions { guest: true, initial: None }, &[]);
        assert_eq!(p.items().len(), 4);
        while p.current() != &PickerItem::NewAccount {
            p.next(&store, &[]);
        }
        assert!(p.activate());
        // Type "Ab" with the pad: Q row -> A row, press (capital), right -> S... use real keys for the rest.
        p.entry_input(&mut store, EntryInput::Move(Dir::Down));
        p.entry_input(&mut store, EntryInput::Move(Dir::Down));
        p.entry_input(&mut store, EntryInput::Press);
        assert_eq!(p.entry_mut().unwrap().text(), "A");
        assert!(!p.entry_mut().unwrap().keyboard().shift(), "lower case after the first letter");
        p.entry_input(&mut store, EntryInput::Press);
        assert_eq!(p.entry_mut().unwrap().text(), "Aa");
        assert_eq!(p.entry_input(&mut store, EntryInput::Done), None, "too short");
        p.entry_input(&mut store, EntryInput::Char('x'));
        p.entry_input(&mut store, EntryInput::Char('!'));
        assert_eq!(p.entry_mut().unwrap().text(), "Aax");
        let sel = p.entry_input(&mut store, EntryInput::Done).unwrap();
        assert_eq!(sel.account.as_ref().unwrap().name, "Aax");
        assert_eq!(p.mode(), &PickerMode::Browse);
        assert_eq!(p.label(), "Aax");
        assert_eq!(store.accounts()[0].name, "Aax", "most recent first");
    }

    #[test]
    fn link_code_entry() {
        let mut store = MemoryAccounts::with_names(&["Ada"]);
        store.link_codes.insert("ABCD2345".into(), "Lea".into());
        let mut p = AccountPicker::new(&store, "g", PickerOptions::default(), &[]);
        p.next(&store, &[]);
        assert!(p.activate());
        for c in "abcd-2345".chars() {
            p.entry_input(&mut store, EntryInput::Char(c));
        }
        assert_eq!(p.entry_mut().unwrap().text(), "ABCD2345");
        let sel = p.entry_input(&mut store, EntryInput::Done).unwrap();
        assert_eq!(sel.account.unwrap().name, "Lea");
        // A wrong code shows an error and stays in the entry.
        p.next(&store, &[]);
        while p.current() != &PickerItem::EnterLinkCode {
            p.next(&store, &[]);
        }
        p.activate();
        for c in "ZZZZZZZZ".chars() {
            p.entry_input(&mut store, EntryInput::Char(c));
        }
        assert_eq!(p.entry_input(&mut store, EntryInput::Done), None);
        assert!(p.error().is_some());
        assert!(p.entry_mut().is_some());
        // B on an empty field cancels.
        for _ in 0..8 {
            p.entry_input(&mut store, EntryInput::Backspace);
        }
        p.entry_input(&mut store, EntryInput::Backspace);
        assert_eq!(p.mode(), &PickerMode::Browse);
    }

    #[test]
    fn taken_name_asks_for_another() {
        let mut store = MemoryAccounts::with_names(&["Ada", "Mia"]);
        store.list[1].name_conflict = true;
        store.list[1].registered = false;
        let mut p = AccountPicker::new(&store, "g", PickerOptions { guest: false, initial: Some("a1".into()) }, &[]);
        assert!(p.activate(), "an account with a taken name opens the name entry");
        assert_eq!(p.entry_mut().unwrap().text(), "Mia");
        p.entry_input(&mut store, EntryInput::Char('2'));
        let sel = p.entry_input(&mut store, EntryInput::Done).unwrap();
        assert_eq!(sel.account.unwrap().name, "Mia2");
        assert!(!store.list[1].name_conflict);
        assert!(!p.activate(), "a fine account opens nothing");
    }

    #[test]
    fn keyboard_navigation_wraps() {
        let mut k = OnScreenKeyboard::names();
        k.move_cursor(Dir::Left);
        assert_eq!(k.cursor(), (0, 9));
        k.move_cursor(Dir::Up);
        assert_eq!(k.rows()[k.cursor().0][k.cursor().1], OskKey::Done);
        k.move_cursor(Dir::Down);
        assert_eq!(k.cursor().0, 0);
        assert!(k.cursor().1 >= 7);
        let mut c = OnScreenKeyboard::codes();
        c.toggle_shift();
        assert!(!c.shift(), "codes have no shift");
    }

    #[test]
    fn save_settings_goes_to_the_selected_account() {
        let mut store = MemoryAccounts::with_names(&["Ada", "Mia"]);
        let p = AccountPicker::new(&store, "g", PickerOptions { guest: false, initial: Some("a1".into()) }, &[]);
        assert_eq!(p.label(), "Mia");
        p.save_settings(&mut store, &json!({"hat": 3})).unwrap();
        assert_eq!(store.player_settings("a1", "g"), Some(json!({"hat": 3})));
        p.commit(&mut store);
        assert_eq!(store.accounts()[0].id, "a1");
    }
}
