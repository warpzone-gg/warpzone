//! The launcher's own words, in Project Fluent catalogs (`crates/launcher/i18n`),
//! on top of `warpzone_kit::i18n`: the same language order as the games (the
//! common setting, the system, English), and a key a language lacks comes from
//! English. Its keys start with `lc-`, the kit's with `wz-`.
//!
//! [`t`] is a plain text, the [`tr!`](crate::tr) macro one with placeholders.
//! Numbers stay numbers, so that a catalog can choose its plural forms:
//!
//! ```ignore
//! tr!("lc-more-to-install", count = 3)
//! ```
//!
//! [`follow`] changes the language at once, because every frame asks again.

use std::sync::{Once, RwLock};
use warpzone_kit::i18n::{self, Arg};

/// The catalogs, in `warpzone_kit::i18n::LANGUAGES` order.
pub const CATALOGS: [(&str, &str); 6] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("de", include_str!("../i18n/de.ftl")),
    ("fr", include_str!("../i18n/fr.ftl")),
    ("es", include_str!("../i18n/es.ftl")),
    ("zh-Hans", include_str!("../i18n/zh-Hans.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];

/// Languages in the order to look for text a game or server brings along.
static ORDER: RwLock<Vec<String>> = RwLock::new(Vec::new());

fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for (lang, ftl) in CATALOGS {
            if let Err(e) = i18n::add_catalog(lang, ftl) {
                log::error!("catalog {lang}: {e}");
            }
        }
        // Tests read English, whatever the machine they run on speaks.
        if cfg!(test) {
            i18n::set_language("en");
        }
    });
}

/// The text of `id`.
pub fn t(id: &str) -> String {
    ready();
    i18n::text(id)
}

/// The text of `id` with its placeholders: see [`tr!`](crate::tr).
pub fn tf(id: &str, args: &[(&str, Arg<'_>)]) -> String {
    ready();
    i18n::format(id, args)
}

/// The language text comes from.
pub fn language() -> String {
    ready();
    i18n::language()
}

/// Show `setting` (the common setting: `"auto"` or a language tag) from now on.
/// `"auto"` means what the settings file says, so it must be saved first.
pub fn follow(setting: &str) {
    ready();
    i18n::set_language(setting);
    *ORDER.write().unwrap_or_else(|e| e.into_inner()) = i18n::language_order(setting, Some(&i18n::language()));
}

/// The language shown now, then whatever the player asked for without there
/// being a catalog of ours (`zh-Hant`), for text in a game's own languages.
pub fn order() -> Vec<String> {
    let o = ORDER.read().unwrap_or_else(|e| e.into_inner());
    let mut v = vec![language()];
    v.extend(o.iter().filter(|l| !v.contains(l)).cloned().collect::<Vec<_>>());
    if !v.iter().any(|l| l == "en") {
        v.push("en".into());
    }
    v
}

/// A descriptor text in the language shown now (else English).
pub fn text(t: &warpzone_protocol::text::Text) -> &str {
    t.pick(&order()).1
}

/// A value for [`tr!`](crate::tr).
pub trait Val {
    fn val(&self) -> Arg<'_>;
}

impl Val for &str {
    fn val(&self) -> Arg<'_> {
        Arg::Text(self)
    }
}

impl Val for String {
    fn val(&self) -> Arg<'_> {
        Arg::Text(self)
    }
}

impl Val for &String {
    fn val(&self) -> Arg<'_> {
        Arg::Text(self)
    }
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Val for $t {
            fn val(&self) -> Arg<'_> {
                Arg::Number(*self as f64)
            }
        }
        impl Val for &$t {
            fn val(&self) -> Arg<'_> {
                Arg::Number(**self as f64)
            }
        }
    )*};
}
numbers!(u32, u64, usize, i32, i64);

/// A catalog text with its placeholders: `tr!("key", name = value, ...)`.
macro_rules! tr {
    ($id:expr, $($k:ident = $v:expr),+ $(,)?) => {
        $crate::tr::tf($id, &[$((stringify!($k), $crate::tr::Val::val(&$v))),+])
    };
}
pub(crate) use tr;

/// A published time (RFC 3339, UTC) as the date and time of day in the
/// player's time zone, the same in every language: 2026-12-24 17:44. What
/// is no such time stays its date.
pub fn date_time(iso: &str) -> String {
    match warpzone_core::localtime::parse_utc(iso) {
        Some(t) => {
            let (y, m, d, h, mi) = warpzone_core::localtime::local(t);
            format!("{y}-{m:02}-{d:02} {h:02}:{mi:02}")
        }
        None => iso.get(..10).unwrap_or(iso).to_string(),
    }
}

/// A Unix time as its month, the same in every language: 2026-12.
pub fn month(t: i64) -> String {
    date(t)[..7].to_string()
}

/// A Unix time as a date, the same in every language: 2026-11-01.
pub fn date(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use warpzone_kit::i18n::{Catalogs, LANGUAGES};

    const SOURCES: [(&str, &str); 17] = [
        ("achievements.rs", include_str!("achievements.rs")),
        ("app.rs", include_str!("app.rs")),
        ("online.rs", include_str!("online.rs")),
        ("common_settings.rs", include_str!("common_settings.rs")),
        ("features.rs", include_str!("features.rs")),
        ("lobby.rs", include_str!("lobby.rs")),
        ("main.rs", include_str!("main.rs")),
        ("pad.rs", include_str!("pad.rs")),
        ("pages.rs", include_str!("pages.rs")),
        ("padcode.rs", include_str!("padcode.rs")),
        ("party.rs", include_str!("party.rs")),
        ("players.rs", include_str!("players.rs")),
        ("replays.rs", include_str!("replays.rs")),
        ("social.rs", include_str!("social.rs")),
        ("steam.rs", include_str!("steam.rs")),
        ("system.rs", include_str!("system.rs")),
        ("transfers.rs", include_str!("transfers.rs")),
    ];

    /// The keys of a catalog and the placeholders of each, from its source.
    fn parse(ftl: &str) -> BTreeMap<String, BTreeSet<String>> {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut key = String::new();
        for line in ftl.lines() {
            if line.starts_with('#') {
                continue;
            }
            if line.starts_with(|c: char| c.is_ascii_alphabetic())
                && let Some((k, _)) = line.split_once(" =")
            {
                key = k.trim().to_string();
                assert!(out.insert(key.clone(), BTreeSet::new()).is_none(), "{key} twice");
            }
            let mut rest = line;
            while let Some(i) = rest.find('$') {
                rest = &rest[i + 1..];
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                out.get_mut(&key).expect("a key before any text").insert(name);
            }
        }
        out
    }

    fn all() -> Catalogs {
        let mut c = Catalogs::for_languages(&["en"]);
        for (lang, ftl) in CATALOGS {
            c.add(lang, ftl).unwrap();
        }
        c
    }

    #[test]
    fn all_six_catalogs_have_the_same_keys_and_placeholders() {
        let en = parse(CATALOGS[0].1);
        assert!(en.len() > 300, "{}", en.len());
        for (lang, ftl) in CATALOGS {
            let this = parse(ftl);
            let (a, b): (BTreeSet<_>, BTreeSet<_>) = (en.keys().collect(), this.keys().collect());
            assert_eq!(a.difference(&b).collect::<Vec<_>>(), Vec::<&&String>::new(), "{lang} lacks these");
            assert_eq!(b.difference(&a).collect::<Vec<_>>(), Vec::<&&String>::new(), "{lang} has extra keys");
            for (k, vars) in &en {
                assert_eq!(&this[k], vars, "{lang}: {k}");
            }
            assert!(this.keys().all(|k| k.starts_with("lc-")), "{lang}: keys of the launcher start with lc-");
        }
        assert_eq!(CATALOGS.map(|c| c.0), LANGUAGES);
    }

    #[test]
    fn every_key_renders_in_every_language() {
        let en = parse(CATALOGS[0].1);
        let mut c = all();
        for lang in LANGUAGES {
            c.set_languages(&[lang]);
            assert_eq!(c.language(), lang);
            for (k, vars) in &en {
                let args: Vec<(&str, Arg<'_>)> =
                    vars.iter().map(|v| (v.as_str(), if v == "count" || v == "seconds" { Arg::from(3) } else { Arg::from("X") })).collect();
                let text = c.format(k, &args);
                assert!(!text.trim().is_empty() && !text.contains("{$") && !text.contains("{ $") && *k != text, "{lang}: {k}: {text}");
            }
        }
    }

    #[test]
    fn it_is_really_translated() {
        // What stays the same in another language is on this list; anything else
        // that does is a text somebody forgot.
        const SAME: &[&str] = &["lc-warp", "lc-season", "lc-room-line", "lc-install-size", "lc-lobby-seat", "lc-replay-tick"];
        let en = parse(CATALOGS[0].1);
        let mut c = all();
        c.set_languages(&["en"]);
        let english: BTreeMap<String, String> = en.keys().map(|k| (k.clone(), c.text(k))).collect();
        for lang in ["de", "fr", "es", "zh-Hans", "ru"] {
            c.set_languages(&[lang]);
            let same = en.iter().filter(|(k, v)| v.is_empty() && english[*k].len() > 14 && c.text(k) == english[*k] && !SAME.contains(&k.as_str())).count();
            assert!(same < 12, "{lang}: {same} texts are still English");
        }
    }

    #[test]
    fn plurals_follow_each_language() {
        let mut c = all();
        let n = |c: &mut Catalogs, lang: &str, count: u32| {
            c.set_languages(&[lang]);
            c.format("lc-played-hours", &[("count", Arg::from(count))])
        };
        assert_eq!(n(&mut c, "en", 1), "played 1 hour ago");
        assert_eq!(n(&mut c, "en", 2), "played 2 hours ago");
        let (one, few, many) = (n(&mut c, "ru", 1), n(&mut c, "ru", 3), n(&mut c, "ru", 5));
        assert!(one != few && few != many, "{one} / {few} / {many}");
    }

    /// `"lc-…"` in the source, and what `tr!` gives each.
    fn used() -> BTreeMap<String, Vec<(String, BTreeSet<String>)>> {
        let mut out: BTreeMap<String, Vec<(String, BTreeSet<String>)>> = BTreeMap::new();
        for (file, src) in SOURCES {
            // Tests may name keys too, but not make any count as used.
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
            let mut rest = src;
            while let Some(i) = rest.find("\"lc-") {
                let tail = &rest[i + 1..];
                let Some(end) = tail.find('"') else { break };
                let key = tail[..end].to_string();
                rest = &tail[end..];
                // `format!("lc-reason-{r}")`: checked below, by the lists they come from.
                if key.contains('{') {
                    continue;
                }
                let before = src[..src.len() - tail.len()].trim_end_matches('"');
                let mut args = BTreeSet::new();
                if before.trim_end().ends_with("tr!(") {
                    let mut depth = 1;
                    let mut word = String::new();
                    let mut chars = rest[1..].chars().peekable();
                    let mut quoted = false;
                    while let Some(c) = chars.next() {
                        match c {
                            '"' => quoted = !quoted,
                            _ if quoted => {}
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            break;
                        }
                        if depth == 1 && !quoted {
                            if c.is_alphanumeric() || c == '_' {
                                word.push(c);
                            } else {
                                if c == '=' && chars.peek() != Some(&'=') {
                                    args.insert(word.clone());
                                }
                                if c != ' ' {
                                    word.clear();
                                }
                            }
                        }
                    }
                }
                out.entry(key).or_default().push((file.to_string(), args));
            }
        }
        out
    }

    #[test]
    fn the_code_and_the_catalog_agree() {
        let en = parse(CATALOGS[0].1);
        let used = used();
        for (key, uses) in &used {
            let vars = en.get(key).unwrap_or_else(|| panic!("{key} ({}) is not in en.ftl", uses[0].0));
            for (file, args) in uses {
                if !args.is_empty() {
                    assert_eq!(args, vars, "{file}: {key}");
                }
            }
        }
        // Keys made at run time.
        let built = |k: &str| k.starts_with("lc-reason-") || k.starts_with("lc-badge-") && !used.contains_key(k);
        let unused: Vec<&String> = en.keys().filter(|k| !used.contains_key(*k) && !built(k)).collect();
        assert!(unused.is_empty(), "not used anywhere: {unused:?}");
        for r in warpzone_protocol::api::REJECT_REASONS.iter().chain(warpzone_protocol::api::REPORT_REASONS) {
            assert!(en.contains_key(&format!("lc-reason-{r}")), "{r}");
        }
    }

    #[test]
    fn dates_read_the_same_everywhere() {
        assert_eq!(date(1_792_152_000), "2026-10-16");
        assert_eq!(date(0), "1970-01-01");
    }
}
