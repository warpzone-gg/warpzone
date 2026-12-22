//! The controllers of this device and who they belong to (docs/warp-menu.md §4,
//! 2026-11-09).
//!
//! "Eingabe → Spieler wird auf dem Gerät gespeichert, an dem die Eingabe hängt":
//! which account plays with which input is kept **on the device the input is
//! attached to**, in `<home>/controllers.json`, until somebody actively changes
//! it — across warps into other games, the end of a game and restarts. Every
//! Warpzone program on the device (every game, the launcher) reads and writes
//! the same file, so the controller that was Robin's yesterday is Robin's in
//! any game today. The same file keeps each controller's button remapping,
//! which also holds for every Warpzone game on this device.
//!
//! Controllers are recognised by a **stable key**, never by plug order:
//! [`ControllerKey::pad`] from the SDL GUID plus the serial number or the
//! Bluetooth address where the platform reports one (SDL
//! `SDL_GameControllerGetSerial`, Android `InputDevice.getDescriptor()`); the
//! built-in input of a device (keyboard and mouse, touch, the Deck's own
//! controller) has a fixed key.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A stable name for one input of this device.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ControllerKey(pub String);

impl ControllerKey {
    /// Keyboard and mouse of this device (its main input on a PC/laptop).
    pub fn keyboard() -> ControllerKey {
        ControllerKey("keyboard".into())
    }

    /// The touch screen (main input of a phone or tablet).
    pub fn touch() -> ControllerKey {
        ControllerKey("touch".into())
    }

    /// The built-in controller of a handheld (Steam Deck), when the game can
    /// tell it from plugged-in ones (SDL: the Deck's own GUID / "Steam Deck"
    /// name).
    pub fn builtin() -> ControllerKey {
        ControllerKey("builtin".into())
    }

    /// A game controller: its SDL GUID (vendor, product, version) plus the
    /// most specific stable id there is — the serial number, else the
    /// Bluetooth address, else an Android input-device descriptor. With none
    /// of them, two identical controllers cannot be told apart; the key is
    /// then the model alone and [`Controllers::holder`] answers for the first
    /// of them.
    pub fn pad(guid: &str, serial: Option<&str>) -> ControllerKey {
        let guid = canonical_guid(guid);
        match serial.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => ControllerKey(format!("pad:{guid}/{s}")),
            None => ControllerKey(format!("pad:{guid}")),
        }
    }

    /// The controller model part (`pad:<guid>`), or the whole key for
    /// built-in inputs.
    pub fn model(&self) -> &str {
        self.0.split('/').next().unwrap_or(&self.0)
    }

    pub fn is_pad(&self) -> bool {
        self.0.starts_with("pad:")
    }

    /// The same key with its GUID in [`canonical_guid`] form (keys written
    /// before 0.3.67 by SDL games carry the name CRC).
    pub fn canonical(&self) -> ControllerKey {
        match self.0.strip_prefix("pad:") {
            Some(rest) => match rest.split_once('/') {
                Some((guid, tail)) => ControllerKey(format!("pad:{}/{tail}", canonical_guid(guid))),
                None => ControllerKey(format!("pad:{}", canonical_guid(rest))),
            },
            None => self.clone(),
        }
    }
}

/// A controller GUID as every Warpzone program writes it (2026-12-05): lower
/// case, and for SDL's vendor/product form (bytes 6-7 and 10-11 zero) with
/// the name CRC (bytes 2-3) and the driver bytes (14-15) zeroed. SDL 2.0.16+
/// and SDL3 put a CRC of the controller's name and, for HIDAPI, a driver
/// signature there; the launcher (gilrs) reads neither. Without this the
/// launcher's `pad:<guid>` and a game's never matched, and a game seated
/// players by connection order instead of the controller the launcher gave
/// them (Steam Deck with several controllers).
pub fn canonical_guid(guid: &str) -> String {
    let g = guid.trim().to_ascii_lowercase();
    let Some(mut b) = (g.len() == 32).then(|| hex::decode(&g).ok()).flatten() else { return g };
    if b[6] != 0 || b[7] != 0 || b[10] != 0 || b[11] != 0 {
        return g;
    }
    b[2] = 0;
    b[3] = 0;
    b[14] = 0;
    b[15] = 0;
    hex::encode(b)
}

impl std::fmt::Display for ControllerKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Who plays with an input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holder {
    /// A local account of this device (its id in `accounts`).
    Account(String),
    /// A guest: plays without an account; options last until the session ends.
    Guest,
    /// Explicitly nobody ("Niemand · Controller frei lassen").
    Nobody,
}

/// What this device remembers about one input.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerEntry {
    /// `None`: never assigned (the game asks "Wer spielt?" when it is used).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<Holder>,
    /// Button remapping: function → physical input, both as names the game
    /// understands (`"south"` → `"button:1"`, `"ls-x"` → `"axis:0"`), see
    /// `warpzone_kit::warp_ui::remap`. Missing functions keep the default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remap: BTreeMap<String, String>,
    /// What the player saw when it was last connected ("Xbox Controller").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Unix seconds of the last change.
    #[serde(default)]
    pub updated: i64,
    /// Unix milliseconds of the last change of `holder` (assigned or
    /// released); 0 in files from before 0.3.42, where `updated` stands in
    /// when there is a holder.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub assigned: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

impl ControllerEntry {
    /// When its holder was last set or released; `None`: never assigned.
    fn assigned_at(&self) -> Option<i64> {
        match (self.assigned, &self.holder) {
            (0, Some(_)) => Some(self.updated * 1000),
            (0, None) => None,
            (t, _) => Some(t),
        }
    }
}

/// `<home>/controllers.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Controllers {
    path: PathBuf,
    entries: BTreeMap<ControllerKey, ControllerEntry>,
}

#[derive(Serialize, Deserialize)]
struct File {
    #[serde(default)]
    controllers: BTreeMap<ControllerKey, ControllerEntry>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Controllers {
    /// The device's file (`<home>/controllers.json`).
    pub fn path() -> PathBuf {
        crate::paths::home().join("controllers.json")
    }

    /// Read the device's file; a missing or broken file is an empty memory.
    pub fn open() -> Controllers {
        Controllers::open_at(&Controllers::path())
    }

    pub fn open_at(path: &Path) -> Controllers {
        let read = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<File>(&b).ok()).map(|f| f.controllers).unwrap_or_default();
        // Keys from before canonical GUIDs: the newer entry of a controller wins.
        let mut entries: BTreeMap<ControllerKey, ControllerEntry> = BTreeMap::new();
        for (k, e) in read {
            let k = k.canonical();
            match entries.get(&k) {
                Some(have) if (have.assigned_at(), have.updated) >= (e.assigned_at(), e.updated) => {}
                _ => {
                    entries.insert(k, e);
                }
            }
        }
        Controllers { path: path.to_path_buf(), entries }
    }

    /// Read the file again (another game or the launcher may have changed it).
    pub fn reload(&mut self) {
        *self = Controllers::open_at(&self.path);
    }

    /// Write the file (atomically).
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let body = serde_json::to_vec_pretty(&File { controllers: self.entries.clone() }).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(&self.path, &body)
    }

    /// The entry of this input: its own, else — for a key with a serial —
    /// the model's entry without one (written by a program that cannot read
    /// serials, such as the launcher), else — for a key without a serial —
    /// the first remembered controller of the same model.
    pub fn get(&self, key: &ControllerKey) -> Option<&ControllerEntry> {
        let key = &key.canonical();
        self.entries.get(key).or_else(|| {
            if key.0.contains('/') {
                self.entries.get(&ControllerKey(key.model().to_string()))
            } else {
                self.entries.iter().find(|(k, _)| k.model() == key.0).map(|(_, e)| e)
            }
        })
    }

    /// Who plays with this input, if anybody was ever assigned. A program
    /// that reads serials and one that does not (the launcher, 2026-11-17)
    /// share one assignment: of the input's own entry and the model's entry
    /// without a serial, the newer one counts; a key without a serial takes
    /// the newest assignment among the remembered controllers of its model.
    pub fn holder(&self, key: &ControllerKey) -> Option<&Holder> {
        let key = &key.canonical();
        let model = key.model();
        let with_serial = key.0.contains('/');
        self.entries
            .iter()
            .filter(|(k, _)| *k == key || k.0 == model || (!with_serial && k.model() == model))
            .filter_map(|(k, e)| e.assigned_at().map(|t| (t, k == key, e)))
            .max_by_key(|(t, own, _)| (*t, *own))
            .and_then(|(_, _, e)| e.holder.as_ref())
    }

    /// Assign an input (an active change: "Wer spielt?"). A player may hold
    /// several inputs; nothing else is released here.
    pub fn assign(&mut self, key: &ControllerKey, holder: Holder, label: &str) {
        let key = &key.canonical();
        let e = self.entries.entry(key.clone()).or_default();
        e.holder = Some(holder);
        if !label.is_empty() {
            e.label = label.to_string();
        }
        e.updated = now();
        e.assigned = now_ms();
    }

    /// Forget who plays with it (it asks "Wer spielt?" again next time).
    /// Recorded as a change, so it also overrides an older assignment of the
    /// same controller kept under its other key (with or without serial).
    pub fn unassign(&mut self, key: &ControllerKey) {
        let key = &key.canonical();
        let e = self.entries.entry(key.clone()).or_default();
        e.holder = None;
        e.updated = now();
        e.assigned = now_ms();
    }

    /// The remapping of a controller (empty: the default layout).
    pub fn remap(&self, key: &ControllerKey) -> BTreeMap<String, String> {
        let key = &key.canonical();
        self.get(key).map(|e| e.remap.clone()).unwrap_or_default()
    }

    /// Store a confirmed remapping (empty map: back to the default layout).
    pub fn set_remap(&mut self, key: &ControllerKey, remap: BTreeMap<String, String>) {
        let key = &key.canonical();
        let e = self.entries.entry(key.clone()).or_default();
        e.remap = remap;
        e.updated = now();
    }

    /// Every input assigned to this account.
    pub fn of_account(&self, account: &str) -> Vec<&ControllerKey> {
        self.entries.iter().filter(|(_, e)| e.holder == Some(Holder::Account(account.to_string()))).map(|(k, _)| k).collect()
    }

    /// An account was removed from this device: its inputs ask again.
    pub fn forget_account(&mut self, account: &str) {
        for e in self.entries.values_mut() {
            if e.holder == Some(Holder::Account(account.to_string())) {
                e.holder = None;
                e.updated = now();
                e.assigned = now_ms();
            }
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&ControllerKey, &ControllerEntry)> {
        self.entries.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdl_and_launcher_guids_meet() {
        // SDL 2.0.16+: name CRC in bytes 2-3, HIDAPI driver 'h' in byte 14.
        let sdl = "03008fe45e0400008e02000014016800";
        let gilrs = "030000005e0400008e02000014010000";
        assert_eq!(canonical_guid(sdl), gilrs);
        assert_eq!(ControllerKey::pad(sdl, None), ControllerKey::pad(gilrs, None));
        // Not the vendor/product form: left alone.
        assert_eq!(canonical_guid("0300ABCD58626f782033363020576900"), "0300abcd58626f782033363020576900");
        assert_eq!(ControllerKey(format!("pad:{sdl}/#1")).canonical().0, format!("pad:{gilrs}/#1"));
    }

    #[test]
    fn old_keys_with_crc_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("controllers.json");
        let mut c = Controllers::open_at(&path);
        c.entries.insert(ControllerKey("pad:03008fe45e0400008e02000014016800/SER".into()), ControllerEntry { holder: Some(Holder::Account("ada".into())), assigned: 5, ..Default::default() });
        c.save().unwrap();
        let c = Controllers::open_at(&path);
        assert_eq!(c.holder(&ControllerKey::pad("030000005e0400008e02000014010000", None)), Some(&Holder::Account("ada".into())));
        assert_eq!(c.holder(&ControllerKey::pad("0300aaaa5e0400008e02000014010000", Some("SER"))), Some(&Holder::Account("ada".into())));
    }

    #[test]
    fn a_controller_stays_with_its_account_across_programs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("controllers.json");
        let pad = ControllerKey::pad("030000005E0400008E02000014010000", Some("ab:cd:ef:01:02:03"));
        let twin = ControllerKey::pad("030000005e0400008e02000014010000", Some("ab:cd:ef:01:02:04"));
        let mut a = Controllers::open_at(&path);
        a.assign(&pad, Holder::Account("a1".into()), "Xbox Controller");
        a.assign(&ControllerKey::keyboard(), Holder::Guest, "");
        a.save().unwrap();
        // Another game on the same device.
        let mut b = Controllers::open_at(&path);
        assert_eq!(b.holder(&pad), Some(&Holder::Account("a1".into())));
        assert_eq!(b.holder(&twin), None, "the same model with another serial is another controller");
        assert_eq!(b.holder(&ControllerKey::keyboard()), Some(&Holder::Guest));
        // No serial known: the model's first remembered controller.
        assert_eq!(b.holder(&ControllerKey::pad("030000005e0400008e02000014010000", None)), Some(&Holder::Account("a1".into())));
        b.set_remap(&pad, BTreeMap::from([("south".to_string(), "button:1".to_string())]));
        b.save().unwrap();
        a.reload();
        assert_eq!(a.remap(&pad)["south"], "button:1");
        assert_eq!(a.of_account("a1"), vec![&pad]);
        a.forget_account("a1");
        assert_eq!(a.holder(&pad), None);
        assert_eq!(a.remap(&pad).len(), 1, "the remapping belongs to the controller, not the account");
    }

    #[test]
    fn the_launcher_and_a_game_share_one_assignment() {
        // The launcher cannot read serials: it keeps the model's key; a game
        // with SDL's serial keeps its own. The newer assignment counts for both.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("controllers.json");
        let guid = "030000005e0400008e02000014010000";
        let game_key = ControllerKey::pad(guid, Some("SER1"));
        let launcher_key = ControllerKey::pad(guid, None);
        let mut c = Controllers::open_at(&path);
        c.assign(&game_key, Holder::Account("robin".into()), "Xbox Controller");
        c.set_remap(&game_key, BTreeMap::from([("south".to_string(), "button:1".to_string())]));
        c.entries.get_mut(&game_key).unwrap().assigned = 100_000;
        assert_eq!(c.holder(&launcher_key), Some(&Holder::Account("robin".into())), "the launcher sees the game's assignment");
        c.assign(&launcher_key, Holder::Account("kim".into()), "");
        c.entries.get_mut(&launcher_key).unwrap().assigned = 200_000;
        assert_eq!(c.holder(&game_key), Some(&Holder::Account("kim".into())), "the game sees the launcher's newer one");
        assert_eq!(c.remap(&game_key)["south"], "button:1", "the remapping stays with the game's key");
        c.unassign(&launcher_key);
        c.entries.get_mut(&launcher_key).unwrap().assigned = 300_000;
        assert_eq!(c.holder(&game_key), None, "released in the launcher: the game asks again");
        c.assign(&game_key, Holder::Guest, "");
        c.entries.get_mut(&game_key).unwrap().assigned = 400_000;
        assert_eq!(c.holder(&launcher_key), Some(&Holder::Guest));
        // Files from before 0.3.42 have no `assigned`: `updated` stands in.
        std::fs::write(&path, format!(r#"{{"controllers":{{"pad:{guid}/SER1":{{"holder":{{"account":"a1"}},"updated":5}}}}}}"#)).unwrap();
        let old = Controllers::open_at(&path);
        assert_eq!(old.holder(&launcher_key), Some(&Holder::Account("a1".into())));
    }
}
