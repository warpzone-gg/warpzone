//! A descriptor text in several languages (`docs/descriptors.md#languages`).
//!
//! In a descriptor file a text is a plain string (English) or a map of
//! language tags (`tagline = { en = "…", de = "…" }`, `en` required). On the
//! API the plain field stays the English string for clients that know no
//! maps, and the map goes beside it as `<field>_i18n` ([`to_wire`]); clients
//! of this version put it back ([`from_wire`]). Achievements had maps before
//! this and keep theirs as they are.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Language tag → text. Reads as its English text wherever a `&str` is
/// wanted; [`Text::pick`] gives the reader's language.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Text(BTreeMap<String, String>);

impl Text {
    /// The English text (`""` when there is none).
    pub fn en(&self) -> &str {
        self.0.get("en").map(String::as_str).unwrap_or("")
    }

    /// Every language it has, `en` among them.
    pub fn languages(&self) -> &BTreeMap<String, String> {
        &self.0
    }

    /// More than English.
    pub fn translated(&self) -> bool {
        self.0.keys().any(|k| k != "en")
    }

    /// The text in the first of `order` it has, and that language's tag:
    /// see [`pick`].
    pub fn pick<S: AsRef<str>>(&self, order: &[S]) -> (&str, &str) {
        pick(&self.0, order)
    }

    /// The text in `lang`, its language (`de` for `de-AT`) or English.
    pub fn get(&self, lang: &str) -> &str {
        self.pick(&[lang]).1
    }
}

/// The text in the first of `order` `texts` has — the tag, its language
/// (`de` for `de-AT`; Chinese scripts never stand in for each other) — else
/// English, else whatever there is. Returns (tag, text).
pub fn pick<'a, S: AsRef<str>>(texts: &'a BTreeMap<String, String>, order: &[S]) -> (&'a str, &'a str) {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    for tag in order {
        let tag = tag.as_ref();
        if let Some((k, v)) = texts.iter().find(|(k, _)| same(k, tag)) {
            return (k, v);
        }
        let lang = tag.split('-').next().unwrap_or(tag);
        if !same(lang, "zh")
            && let Some((k, v)) = texts.iter().find(|(k, _)| same(k.split('-').next().unwrap_or(k), lang))
        {
            return (k, v);
        }
    }
    texts.get_key_value("en").or_else(|| texts.iter().next()).map(|(k, v)| (k.as_str(), v.as_str())).unwrap_or(("en", ""))
}

impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        self.en()
    }
}

impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        self.en()
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.en())
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Text {
        Text::from(s.to_string())
    }
}

impl From<String> for Text {
    fn from(s: String) -> Text {
        Text(BTreeMap::from([("en".to_string(), s)]))
    }
}

impl From<BTreeMap<String, String>> for Text {
    fn from(m: BTreeMap<String, String>) -> Text {
        Text(m)
    }
}

impl PartialEq<str> for Text {
    fn eq(&self, o: &str) -> bool {
        self.en() == o
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, o: &&str) -> bool {
        self.en() == *o
    }
}

/// English only: a plain string, as before there were maps.
impl Serialize for Text {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0.len() == 1 && self.0.contains_key("en") { s.serialize_str(self.en()) } else { self.0.serialize(s) }
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Text, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Plain(String),
            Map(BTreeMap<String, String>),
        }
        match Raw::deserialize(d) {
            Ok(Raw::Plain(s)) => Ok(Text::from(s)),
            Ok(Raw::Map(m)) => Ok(Text(m)),
            Err(_) => Err(serde::de::Error::custom("a text is a string or a map of language tags to strings")),
        }
    }
}

/// What a descriptor check says about one text, `None` when it is fine:
/// a map needs `en`, language tags and no empty translation.
pub fn check(field: &str, t: &Text) -> Option<String> {
    if !t.translated() {
        return None;
    }
    if !t.0.contains_key("en") {
        return Some(format!("{field} needs en"));
    }
    for (lang, text) in &t.0 {
        if !crate::names::valid_language_tag(lang) {
            return Some(format!("{field}: {lang} is not a language tag"));
        }
        if lang != "en" && text.trim().is_empty() {
            return Some(format!("{field}.{lang} is empty"));
        }
    }
    None
}

/// The descriptor's texts as (path to a list of objects or one object, fields).
/// An empty path is the descriptor itself.
const FIELDS: [(&[&str], &[&str]); 6] = [
    (&[], &["tagline", "description", "requires"]),
    (&["data"], &["label", "description"]),
    (&["rooms", "display"], &["label"]),
    (&["ladder"], &["title"]),
    (&["leaderboards"], &["title"]),
    (&["mods", "categories"], &["label", "description"]),
];

/// The suffix of the map beside a plain field on the API.
pub const SUFFIX: &str = "_i18n";

fn each(v: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>, &str)) {
    fn walk(v: &mut Value, path: &[&str], fields: &[&str], f: &mut dyn FnMut(&mut Map<String, Value>, &str)) {
        match (v, path.split_first()) {
            (Value::Array(list), _) => list.iter_mut().for_each(|x| walk(x, path, fields, f)),
            (Value::Object(o), Some((first, rest))) => {
                if let Some(x) = o.get_mut(*first) {
                    walk(x, rest, fields, f)
                }
            }
            (Value::Object(o), None) => fields.iter().for_each(|k| f(o, k)),
            _ => {}
        }
    }
    for (path, fields) in FIELDS {
        walk(v, path, fields, f);
    }
}

/// A descriptor's JSON (one, or a list) for the API: every text with
/// languages becomes its text in `lang` (English without one) and keeps the
/// map beside it as `<field>_i18n`.
pub fn to_wire(v: &mut Value, lang: Option<&str>) {
    each(v, &mut |o, k| {
        let Some(Value::Object(m)) = o.get(k) else { return };
        let texts: BTreeMap<String, String> = m.iter().filter_map(|(l, t)| Some((l.clone(), t.as_str()?.to_string()))).collect();
        let shown = pick(&texts, &[lang.unwrap_or("en")]).1.to_string();
        let map = o.remove(k).expect("there");
        o.insert(k.to_string(), Value::String(shown));
        o.insert(format!("{k}{SUFFIX}"), map);
    });
}

/// The other way: the maps back into their fields, so a descriptor of this
/// version reads them.
pub fn from_wire(v: &mut Value) {
    each(v, &mut |o, k| {
        if let Some(m) = o.remove(&format!("{k}{SUFFIX}"))
            && m.is_object()
        {
            o.insert(k.to_string(), m);
        }
    });
}

/// Leave the maps out, for clients that refuse keys they do not know.
pub fn strip(v: &mut Value) {
    each(v, &mut |o, k| {
        o.remove(&format!("{k}{SUFFIX}"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_string_is_english_and_a_map_has_languages() {
        let t: Text = serde_json::from_value(json!("Hello")).unwrap();
        assert_eq!((t.en(), t.translated()), ("Hello", false));
        assert_eq!(serde_json::to_value(&t).unwrap(), json!("Hello"));
        let t: Text = serde_json::from_value(json!({"en": "Hello", "de": "Hallo", "zh-Hans": "你好"})).unwrap();
        assert_eq!((t.get("de-AT"), t.get("fr"), t.get("zh-Hant"), t.get("zh-Hans")), ("Hallo", "Hello", "Hello", "你好"));
        assert_eq!(t.pick(&["fr", "de"]), ("de", "Hallo"));
        assert_eq!(&*t, "Hello");
        assert!(serde_json::from_value::<Text>(json!(3)).is_err());
        assert!(check("tagline", &t).is_none());
        let no_en: Text = serde_json::from_value(json!({"de": "Hallo"})).unwrap();
        assert_eq!(check("tagline", &no_en).unwrap(), "tagline needs en");
    }

    #[test]
    fn the_wire_keeps_old_clients_reading_strings() {
        let file = json!({"id": "g", "tagline": {"en": "A game", "de": "Ein Spiel"}, "description": "Only English",
            "data": [{"label": {"en": "Files", "de": "Dateien"}}], "mods": {"categories": [{"label": "Maps", "description": {"en": "x", "de": "y"}}]},
            "achievements": [{"name": {"en": "N"}}]});
        let mut v = file.clone();
        to_wire(&mut v, None);
        assert_eq!(v["tagline"], "A game");
        assert_eq!(v["tagline_i18n"]["de"], "Ein Spiel");
        assert_eq!(v["description"], "Only English");
        assert!(v.get("description_i18n").is_none());
        assert_eq!((&v["data"][0]["label"], &v["mods"]["categories"][0]["description"]), (&json!("Files"), &json!("x")));
        assert_eq!(v["achievements"][0]["name"], json!({"en": "N"}), "achievements keep their maps");
        let mut back = v.clone();
        from_wire(&mut back);
        assert_eq!(back, file);
        strip(&mut v);
        assert!(!v.to_string().contains("_i18n"));
        let mut de = file.clone();
        to_wire(&mut de, Some("de"));
        assert_eq!((&de["tagline"], &de["description"], &de["data"][0]["label"]), (&json!("Ein Spiel"), &json!("Only English"), &json!("Dateien")));
        let mut list = json!([file.clone(), file]);
        to_wire(&mut list, None);
        assert_eq!(list[1]["tagline_i18n"]["en"], "A game");
    }
}
