//! Languages, on [Project Fluent](https://projectfluent.org/).
//!
//! The language comes from the launcher's common setting (`language` in
//! [`crate::settings::common`], the same `settings.json`), then the system, then
//! English; the first of those there is a catalog for is the language. A key the
//! language does not have comes from English, one by one, so a half-translated
//! catalog still works. A key nobody has shows as itself.
//!
//! The kit embeds [`LANGUAGES`], for everything it draws or labels: the warp menu,
//! seat tiles, the pause screen, the account picker, the sync prompts and the
//! default bot levels. Their keys start with `wz-`. A game adds its own from `i18n/<lang>.ftl`
//! ([`add_catalog_dir`]) and may reword any of ours that way. A game's text never
//! includes the original's: that comes from the player's copy, in whatever
//! languages it has.
//!
//! ```
//! use warpzone_kit::i18n::{self, Arg, Catalogs};
//! let c = Catalogs::for_languages(&["de"]);
//! assert_eq!(c.text("wz-menu-resume"), "Weiterspielen");
//! assert_eq!(c.format("wz-tile-seat", &[("seat", Arg::from(2))]), "Platz 2");
//! // The shared catalogs, which also hold what the game added:
//! let _ = i18n::text("wz-menu-resume");
//! ```

use fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{OnceLock, RwLock};
use unic_langid::LanguageIdentifier;

/// The languages every Warpzone text exists in.
pub const LANGUAGES: [&str; 6] = ["en", "de", "fr", "es", "zh-Hans", "ru"];

/// What the kit brings along.
pub(crate) const EMBEDDED: [(&str, &str); 6] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("de", include_str!("../i18n/de.ftl")),
    ("fr", include_str!("../i18n/fr.ftl")),
    ("es", include_str!("../i18n/es.ftl")),
    ("zh-Hans", include_str!("../i18n/zh-Hans.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];

/// A value for a placeholder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg<'a> {
    Text(&'a str),
    Number(f64),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(v: &'a str) -> Self {
        Arg::Text(v)
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(v: &'a String) -> Self {
        Arg::Text(v)
    }
}

macro_rules! number_args {
    ($($t:ty),*) => {$(
        impl From<$t> for Arg<'_> {
            fn from(v: $t) -> Self {
                Arg::Number(v as f64)
            }
        }
    )*};
}
number_args!(i32, i64, u16, u32, u64, usize, f64);

/// A language setting or system locale as a tag to look up: `de_AT.UTF-8` is
/// `de-AT`, every Chinese is `zh-Hans` or `zh-Hant`, and `C` is nothing.
fn normalise(tag: &str) -> Option<String> {
    let t = tag.trim().split(['.', '@']).next()?.replace('_', "-");
    if t.is_empty() || t.eq_ignore_ascii_case("c") || t.eq_ignore_ascii_case("posix") {
        return None;
    }
    let id: LanguageIdentifier = t.parse().ok()?;
    if id.language.as_str() != "zh" {
        return Some(id.to_string());
    }
    let traditional = match id.script {
        Some(s) => s.as_str() == "Hant",
        None => id.region.is_some_and(|r| matches!(r.as_str(), "TW" | "HK" | "MO")),
    };
    Some(if traditional { "zh-Hant" } else { "zh-Hans" }.to_string())
}

/// Languages to try, in order: `setting` (`"auto"` or empty: none), `system`,
/// English.
pub fn language_order(setting: &str, system: Option<&str>) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let setting = Some(setting).filter(|s| !s.is_empty() && *s != "auto").and_then(normalise);
    for tag in [setting, system.and_then(normalise), Some("en".to_string())].into_iter().flatten() {
        if !order.contains(&tag) {
            order.push(tag);
        }
    }
    order
}

/// The language order of this machine, from the common settings file.
pub fn system_order() -> Vec<String> {
    language_order(&crate::settings::common().language, sys_locale::get_locale().as_deref())
}

/// Which of `available` serves `wanted`: itself, or `de` for `de-AT`, or `pt-BR`
/// for `pt`. Simplified and Traditional Chinese do not stand in for each other.
fn serving<'a>(wanted: &str, available: impl Iterator<Item = &'a String> + Clone) -> Option<&'a String> {
    let language = |t: &str| t.split('-').next().unwrap_or("").to_ascii_lowercase();
    if let Some(same) = available.clone().find(|a| a.eq_ignore_ascii_case(wanted)) {
        return Some(same);
    }
    if language(wanted) == "zh" {
        return None;
    }
    let mut near: Vec<&String> = available.filter(|a| language(a) == language(wanted)).collect();
    near.sort_by_key(|a| a.len());
    near.first().copied()
}

/// Catalogs in any number of languages, and which one to show.
pub struct Catalogs {
    order: Vec<String>,
    active: String,
    bundles: BTreeMap<String, FluentBundle<FluentResource>>,
}

impl Default for Catalogs {
    fn default() -> Self {
        Catalogs::for_languages(&system_order())
    }
}

impl Catalogs {
    /// The embedded catalogs, for the language this machine asks for.
    pub fn new() -> Catalogs {
        Catalogs::default()
    }

    /// The embedded catalogs, for the first of `order` there is one for.
    pub fn for_languages<S: AsRef<str>>(order: &[S]) -> Catalogs {
        let mut c = Catalogs { order: Vec::new(), active: "en".into(), bundles: BTreeMap::new() };
        for (lang, ftl) in EMBEDDED {
            c.add(lang, ftl).expect("the embedded catalogs parse");
        }
        c.set_languages(order);
        c
    }

    /// Another language order. English always comes last.
    pub fn set_languages<S: AsRef<str>>(&mut self, order: &[S]) {
        self.order = order.iter().filter_map(|t| normalise(t.as_ref())).collect();
        self.choose();
    }

    fn choose(&mut self) {
        self.active = self.order.iter().find_map(|w| serving(w, self.bundles.keys())).cloned().unwrap_or_else(|| "en".to_string());
    }

    /// The language text comes from.
    pub fn language(&self) -> &str {
        &self.active
    }

    /// The languages there are catalogs for.
    pub fn languages(&self) -> Vec<&str> {
        self.bundles.keys().map(String::as_str).collect()
    }

    /// Add a catalog: Fluent source for language `lang`, which may be a new one. Its
    /// keys replace ones that exist. A catalog with mistakes is added as far as it
    /// parses, and the error says what is wrong.
    pub fn add(&mut self, lang: &str, ftl: &str) -> crate::Result<()> {
        let tag = normalise(lang)
            .filter(|t| warpzone_protocol::names::valid_language_tag(t))
            .ok_or_else(|| crate::Error::Invalid(format!("{lang:?} is not a language tag")))?;
        let id: LanguageIdentifier = tag.parse().map_err(|_| crate::Error::Invalid(format!("{lang:?} is not a language tag")))?;
        let bundle = self.bundles.entry(tag).or_insert_with(|| {
            let mut b = FluentBundle::new_concurrent(vec![id]);
            // Bidi isolation marks would draw as boxes in game fonts.
            b.set_use_isolating(false);
            b
        });
        let (resource, problems) = match FluentResource::try_new(ftl.to_string()) {
            Ok(r) => (r, None),
            Err((r, e)) => (r, Some(e)),
        };
        bundle.add_resource_overriding(resource);
        self.choose();
        match problems {
            None => Ok(()),
            Some(e) => Err(crate::Error::Invalid(format!("{lang}: {} mistakes in the catalog, the first: {:?}", e.len(), e[0]))),
        }
    }

    /// Add every `<lang>.ftl` of a directory (a game's `i18n/`). Returns how many.
    /// Files with mistakes count: see [`Catalogs::add`].
    pub fn add_dir(&mut self, dir: &Path) -> crate::Result<usize> {
        let mut files: Vec<std::path::PathBuf> =
            std::fs::read_dir(dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "ftl")).collect();
        files.sort();
        let mut added = 0;
        let mut first_problem = None;
        for f in files {
            let Some(lang) = f.file_stem().and_then(|s| s.to_str()) else { continue };
            match self.add(lang, &std::fs::read_to_string(&f)?) {
                Ok(()) => added += 1,
                Err(crate::Error::Invalid(m)) if m.contains("not a language tag") => log::debug!("{}: {m}", f.display()),
                Err(e) => {
                    added += 1;
                    first_problem.get_or_insert(e);
                }
            }
        }
        match first_problem {
            Some(e) => Err(e),
            None => Ok(added),
        }
    }

    /// Whether any catalog the lookup would use has `id`.
    pub fn has(&self, id: &str) -> bool {
        [self.active.as_str(), "en"].iter().filter_map(|l| self.bundles.get(*l)).any(|b| b.has_message(id.split('.').next().unwrap_or(id)))
    }

    fn lookup(&self, language: &str, id: &str, args: Option<&FluentArgs<'_>>) -> Option<(String, bool)> {
        let bundle = self.bundles.get(language)?;
        let (name, attribute) = match id.split_once('.') {
            Some((n, a)) => (n, Some(a)),
            None => (id, None),
        };
        let message = bundle.get_message(name)?;
        let pattern = match attribute {
            Some(a) => message.get_attribute(a)?.value(),
            None => message.value()?,
        };
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors).into_owned();
        if !errors.is_empty() {
            log::warn!("{language}: {id}: {errors:?}");
        }
        Some((text, errors.is_empty()))
    }

    fn render(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        let mut broken = None;
        for language in [self.active.as_str(), "en"] {
            match self.lookup(language, id, args) {
                Some((text, true)) => return text,
                Some((text, false)) => broken = broken.or(Some(text)),
                None => {}
            }
        }
        broken.unwrap_or_else(|| id.to_string())
    }

    /// The text of `id` (or `id.attribute`).
    pub fn text(&self, id: &str) -> String {
        self.render(id, None)
    }

    /// The text of `id` with its placeholders filled in.
    pub fn format(&self, id: &str, args: &[(&str, Arg<'_>)]) -> String {
        let mut a = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::Text(t) => a.set(*k, FluentValue::from(t.to_string())),
                Arg::Number(n) => a.set(*k, FluentValue::from(*n)),
            }
        }
        self.render(id, Some(&a))
    }
}

fn shared() -> &'static RwLock<Catalogs> {
    static SHARED: OnceLock<RwLock<Catalogs>> = OnceLock::new();
    SHARED.get_or_init(|| RwLock::new(Catalogs::new()))
}

fn read<T>(f: impl FnOnce(&Catalogs) -> T) -> T {
    f(&shared().read().unwrap_or_else(|e| e.into_inner()))
}

fn write<T>(f: impl FnOnce(&mut Catalogs) -> T) -> T {
    f(&mut shared().write().unwrap_or_else(|e| e.into_inner()))
}

/// [`Catalogs::text`] of the shared catalogs, which all of the kit's own text uses.
pub fn text(id: &str) -> String {
    read(|c| c.text(id))
}

/// [`Catalogs::format`] of the shared catalogs.
pub fn format(id: &str, args: &[(&str, Arg<'_>)]) -> String {
    read(|c| c.format(id, args))
}

/// The language the shared catalogs show.
pub fn language() -> String {
    read(|c| c.language().to_string())
}

/// [`Catalogs::add`] on the shared catalogs.
pub fn add_catalog(lang: &str, ftl: &str) -> crate::Result<()> {
    write(|c| c.add(lang, ftl))
}

/// [`Catalogs::add_dir`] on the shared catalogs: a game's `i18n/`.
pub fn add_catalog_dir(dir: &Path) -> crate::Result<usize> {
    write(|c| c.add_dir(dir))
}

/// Show `tag` from now on, or what this machine asks for with `"auto"`: a game's
/// own language option. It goes in front of the usual order.
pub fn set_language(tag: &str) {
    let order = if tag == "auto" { system_order() } else { language_order(tag, sys_locale::get_locale().as_deref()) };
    write(|c| c.set_languages(&order));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The keys of a catalog, and the placeholders of each, from its source.
    fn parse(ftl: &str) -> BTreeMap<String, BTreeSet<String>> {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut key = String::new();
        for line in ftl.lines() {
            if line.starts_with(|c: char| c.is_ascii_alphabetic())
                && let Some((k, _)) = line.split_once(" =")
            {
                key = k.trim().to_string();
                out.entry(key.clone()).or_default();
            }
            let mut rest = line;
            while let Some(i) = rest.find("$") {
                rest = &rest[i + 1..];
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                out.get_mut(&key).expect("a key before any text").insert(name);
            }
        }
        out
    }

    #[test]
    fn all_six_catalogs_have_the_same_keys_and_placeholders() {
        let en = parse(EMBEDDED[0].1);
        assert!(en.len() > 40, "{}", en.len());
        for (lang, ftl) in EMBEDDED {
            let this = parse(ftl);
            let (a, b): (BTreeSet<_>, BTreeSet<_>) = (en.keys().collect(), this.keys().collect());
            assert_eq!(a.difference(&b).collect::<Vec<_>>(), Vec::<&&String>::new(), "{lang} lacks these");
            assert_eq!(b.difference(&a).collect::<Vec<_>>(), Vec::<&&String>::new(), "{lang} has extra keys");
            for (k, vars) in &en {
                assert_eq!(&this[k], vars, "{lang}: {k}");
            }
            // And they all parse, and the catalog says what it should.
            FluentResource::try_new(ftl.to_string()).unwrap_or_else(|(_, e)| panic!("{lang}: {e:?}"));
        }
        assert_eq!(EMBEDDED.map(|e| e.0), LANGUAGES);
    }

    #[test]
    fn every_key_renders_in_every_language() {
        let en = parse(EMBEDDED[0].1);
        for lang in LANGUAGES {
            let c = Catalogs::for_languages(&[lang]);
            assert_eq!(c.language(), lang);
            for (k, vars) in &en {
                let args: Vec<(&str, Arg<'_>)> = vars.iter().map(|v| (v.as_str(), if v == "count" { Arg::from(3) } else { Arg::from("X") })).collect();
                let text = c.format(k, &args);
                assert!(!text.is_empty() && !text.contains("{$") && !text.contains('\u{2068}'), "{lang}: {k}: {text}");
            }
        }
        // Every language says it in its own words.
        let words: BTreeSet<String> = LANGUAGES.iter().map(|l| Catalogs::for_languages(&[*l]).text("wz-menu-players")).collect();
        assert_eq!(words.len(), 6);
    }

    #[test]
    fn plurals_follow_each_language() {
        let ago = |lang: &str, n: u32| Catalogs::for_languages(&[lang]).format("wz-ago-hours", &[("count", Arg::from(n))]);
        assert_eq!(ago("en", 1), "an hour ago");
        assert_eq!(ago("en", 2), "2 hours ago");
        assert_eq!(ago("de", 1), "vor einer Stunde");
        assert_eq!(ago("ru", 1), "1 час назад");
        assert_eq!(ago("ru", 3), "3 часа назад");
        assert_eq!(ago("ru", 5), "5 часов назад");
        assert_eq!(ago("ru", 21), "21 час назад");
        assert_eq!(ago("zh-Hans", 1), "1 小时前");
    }

    #[test]
    fn the_order_is_setting_system_english() {
        assert_eq!(language_order("de", Some("fr-FR")), vec!["de", "fr-FR", "en"]);
        assert_eq!(language_order("auto", Some("fr_FR.UTF-8")), vec!["fr-FR", "en"]);
        assert_eq!(language_order("", Some("C")), vec!["en"]);
        assert_eq!(language_order("auto", Some("POSIX")), vec!["en"]);
        assert_eq!(language_order("auto", None), vec!["en"]);
        assert_eq!(language_order("en", Some("en-US")), vec!["en", "en-US"]);
        assert_eq!(language_order("zh-Hans", Some("zh_CN.UTF-8")), vec!["zh-Hans", "en"]);
        assert_eq!(language_order("auto", Some("zh_TW")), vec!["zh-Hant", "en"]);
        assert_eq!(language_order("auto", Some("zh-Hant-HK")), vec!["zh-Hant", "en"]);
        assert_eq!(language_order("auto", Some("sr_RS@latin")), vec!["sr-RS", "en"]);
        assert_eq!(language_order("not a tag!", Some("de")), vec!["de", "en"]);
    }

    #[test]
    fn a_language_comes_from_the_first_catalog_there_is() {
        let lang = |order: &[&str]| Catalogs::for_languages(order).language().to_string();
        assert_eq!(lang(&["de-AT", "en"]), "de");
        assert_eq!(lang(&["pt-BR", "fr-CA", "en"]), "fr", "the launcher's language has no catalog: the system's");
        assert_eq!(lang(&["pt-BR", "en"]), "en");
        assert_eq!(lang(&["zh-Hant", "en"]), "en", "Simplified does not stand in for Traditional");
        assert_eq!(lang(&["zh-CN"]), "zh-Hans");
        assert_eq!(lang(&[] as &[&str]), "en");
        // A game can bring a language the kit has not.
        let mut c = Catalogs::for_languages(&["pt-BR", "en"]);
        c.add("pt-BR", "my-title = Olá").unwrap();
        assert_eq!(c.language(), "pt-BR");
    }

    #[test]
    fn a_missing_key_falls_back_to_english_alone() {
        let mut c = Catalogs::for_languages(&["de", "fr"]);
        c.add("en", "only-english = Hello { $who }\nboth = Both\nattr = Base\n    .hint = A hint").unwrap();
        c.add("de", "both = Beide").unwrap();
        c.add("fr", "only-english = Bonjour").unwrap();
        assert_eq!(c.text("both"), "Beide");
        // Not from the next language in the order: one language on the screen.
        assert_eq!(c.format("only-english", &[("who", Arg::from("Ada"))]), "Hello Ada");
        assert_eq!(c.text("attr.hint"), "A hint");
        assert_eq!(c.text("nobody-has-this"), "nobody-has-this");
        assert!(c.has("both") && c.has("only-english") && !c.has("nobody-has-this"));
        // A translation that is broken by a missing placeholder shows English.
        c.add("de", "broken = { $a } { NOPE() }").unwrap();
        c.add("en", "broken = Fine").unwrap();
        assert_eq!(c.text("broken"), "Fine");
    }

    #[test]
    fn games_add_their_own_catalogs() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("en.ftl"), "game-start = Start\nwz-menu-resume = Back to battle").unwrap();
        std::fs::write(dir.path().join("de.ftl"), "game-start = Los").unwrap();
        std::fs::write(dir.path().join("README.txt"), "not a catalog").unwrap();
        std::fs::write(dir.path().join("notes.draft.ftl"), "x = y").unwrap();
        let mut c = Catalogs::for_languages(&["de"]);
        assert_eq!(c.add_dir(dir.path()).unwrap(), 2);
        assert_eq!(c.text("game-start"), "Los");
        assert_eq!(c.text("wz-menu-resume"), "Weiterspielen", "the kit's text stays where the game has none");
        let mut c = Catalogs::for_languages(&["en"]);
        c.add_dir(dir.path()).unwrap();
        assert_eq!(c.text("wz-menu-resume"), "Back to battle", "a game may reword it");
        // Mistakes are reported, and the rest of the file works.
        assert!(c.add("en", "good = Yes\nbroken line\nalso = Fine").is_err());
        assert_eq!(c.text("also"), "Fine");
        assert!(c.add("not a tag!", "x = y").is_err());
        assert!(Catalogs::for_languages(&["en"]).add_dir(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn placeholders_stay_plain_for_game_fonts() {
        let c = Catalogs::for_languages(&["en"]);
        assert_eq!(c.format("wz-tile-seat", &[("seat", Arg::from(3))]), "Seat 3");
        assert_eq!(c.format("wz-pause-menu", &[("player", Arg::from("Ada"))]), "Paused by Ada");
    }

    #[test]
    fn the_common_settings_file_decides() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        // The launcher's file, as its own tests write it.
        std::fs::write(&p, r#"{"display":"windowed","language":"ru","volume":{"master":1.0}}"#).unwrap();
        let s = crate::settings::load(&p);
        assert_eq!(language_order(&s.language, Some("de_DE")), vec!["ru", "de-DE", "en"]);
        assert_eq!(Catalogs::for_languages(&language_order(&s.language, Some("de_DE"))).language(), "ru");
        std::fs::write(&p, r#"{"language":"auto"}"#).unwrap();
        assert_eq!(language_order(&crate::settings::load(&p).language, Some("de_DE")), vec!["de-DE", "en"]);
    }
}
