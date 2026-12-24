//! The website's languages: the interface in Project Fluent catalogs
//! (`crates/server/i18n/<lang>.ftl`, keys `web-…`) and the `/legal` page as one
//! Markdown file per language. Long documents (`/warpzone-game`, `/for-ai-agents`)
//! stay English: they are the rules, and a second copy would drift from them.
//!
//! A page's language comes from `?lang=`, then `Accept-Language`, then English.
//! Pages reached with `?lang=` keep it in their links, because there is no cookie.
//! The feature names come from `warpzone_protocol::features`, like the launcher's.

use axum::extract::FromRequestParts;
use axum::http::header::ACCEPT_LANGUAGE;
use axum::http::request::Parts;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle};
use std::convert::Infallible;
use std::sync::OnceLock;
use unic_langid::LanguageIdentifier;

/// Tag and name in that language, in the switcher's order.
pub const LANGUAGES: [(&str, &str); 6] =
    [("en", "English"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"), ("zh-Hans", "简体中文"), ("ru", "Русский")];

const CATALOGS: [(&str, &str); 6] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("de", include_str!("../i18n/de.ftl")),
    ("fr", include_str!("../i18n/fr.ftl")),
    ("es", include_str!("../i18n/es.ftl")),
    ("zh-Hans", include_str!("../i18n/zh-Hans.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];

const LEGAL: [(&str, &str); 6] = [
    ("en", include_str!("../i18n/legal-en.md")),
    ("de", include_str!("../i18n/legal-de.md")),
    ("fr", include_str!("../i18n/legal-fr.md")),
    ("es", include_str!("../i18n/legal-es.md")),
    ("zh-Hans", include_str!("../i18n/legal-zh-Hans.md")),
    ("ru", include_str!("../i18n/legal-ru.md")),
];

type Bundle = FluentBundle<FluentResource>;

fn bundles() -> &'static [(&'static str, Bundle)] {
    static B: OnceLock<Vec<(&'static str, Bundle)>> = OnceLock::new();
    B.get_or_init(|| {
        CATALOGS
            .iter()
            .map(|(tag, ftl)| {
                let id: LanguageIdentifier = tag.parse().expect("a language tag");
                let mut b = FluentBundle::new_concurrent(vec![id]);
                // Isolation marks are for mixed directions; none of these languages needs them.
                b.set_use_isolating(false);
                b.add_resource(FluentResource::try_new(ftl.to_string()).unwrap_or_else(|(r, e)| {
                    log::error!("{tag}.ftl: {e:?}");
                    r
                }))
                .expect("no key twice");
                (*tag, b)
            })
            .collect()
    })
}

/// A value for a placeholder. Numbers stay numbers, for plural forms.
pub enum Arg {
    Text(String),
    Number(f64),
}

impl From<&str> for Arg {
    fn from(v: &str) -> Arg {
        Arg::Text(v.to_string())
    }
}

impl From<String> for Arg {
    fn from(v: String) -> Arg {
        Arg::Text(v)
    }
}

impl From<usize> for Arg {
    fn from(v: usize) -> Arg {
        Arg::Number(v as f64)
    }
}

impl From<u32> for Arg {
    fn from(v: u32) -> Arg {
        Arg::Number(v as f64)
    }
}

impl From<i64> for Arg {
    fn from(v: i64) -> Arg {
        Arg::Number(v as f64)
    }
}

/// The language of a request, and which face of the website it gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ui {
    /// One of [`LANGUAGES`].
    pub lang: &'static str,
    /// Asked for with `?lang=`, so links must carry it on.
    pub explicit: bool,
    /// The reverse proxy says the visitor has not signed in
    /// (`X-Warpzone-View: public`, docs/self-hosting.md#a-private-instance):
    /// the start page is the public one. Without the header, everything is shown.
    pub public: bool,
}

/// The header a private instance's proxy sets on every request it passes on.
pub const VIEW_HEADER: &str = "x-warpzone-view";

/// English, unasked.
#[cfg(test)]
pub const ENGLISH: Ui = Ui { lang: "en", explicit: false, public: false };

impl Ui {
    fn render(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        for lang in [self.lang, "en"] {
            let Some((_, b)) = bundles().iter().find(|(t, _)| *t == lang) else { continue };
            if let Some(p) = b.get_message(id).and_then(|m| m.value()) {
                let mut errors = Vec::new();
                let text = b.format_pattern(p, args, &mut errors).into_owned();
                if errors.is_empty() {
                    return text;
                }
                log::warn!("{lang}: {id}: {errors:?}");
            }
        }
        id.to_string()
    }

    /// The text of `id`. It may hold HTML: catalogs are ours.
    pub fn t(&self, id: &str) -> String {
        self.render(id, None)
    }

    /// The text of `id` with its placeholders. Escape what comes from elsewhere first.
    pub fn f(&self, id: &str, args: &[(&str, Arg)]) -> String {
        let mut a = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::Text(t) => a.set(*k, FluentValue::from(t.clone())),
                Arg::Number(n) => a.set(*k, FluentValue::from(*n)),
            }
        }
        self.render(id, Some(&a))
    }

    /// The `/legal` page.
    pub fn legal(&self) -> &'static str {
        LEGAL.iter().find(|(t, _)| *t == self.lang).map(|(_, m)| *m).unwrap_or(LEGAL[0].1)
    }
}

/// One of [`LANGUAGES`] for a tag: itself, or its language (`de-AT`). Every
/// Simplified Chinese counts, and no Traditional one.
pub fn supported(tag: &str) -> Option<&'static str> {
    let tag = tag.trim();
    let lower = tag.to_ascii_lowercase();
    if lower == "zh" || lower.starts_with("zh-") {
        let traditional = lower.contains("hant") || lower.ends_with("-tw") || lower.ends_with("-hk") || lower.ends_with("-mo");
        return (!traditional).then_some("zh-Hans");
    }
    let language = lower.split(['-', '_']).next().unwrap_or("");
    LANGUAGES.iter().map(|(t, _)| *t).find(|t| *t == language)
}

/// The best of an `Accept-Language` value, in the order of its weights.
fn from_accept(header: &str) -> Option<&'static str> {
    let mut ranges: Vec<(f32, &str)> = header
        .split(',')
        .map(|part| {
            let mut p = part.split(';');
            let tag = p.next().unwrap_or("").trim();
            let q = p.find_map(|x| x.trim().strip_prefix("q=").and_then(|v| v.parse::<f32>().ok())).unwrap_or(1.0);
            (q, tag)
        })
        .filter(|(q, _)| *q > 0.0)
        .collect();
    ranges.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranges.iter().find_map(|(_, t)| supported(t))
}

/// `lang=` of a query string.
fn from_query(query: &str) -> Option<&'static str> {
    query.split('&').find_map(|kv| kv.strip_prefix("lang=")).and_then(supported)
}

/// `?lang=`, then `Accept-Language`, then English.
pub fn choose(query: Option<&str>, accept: Option<&str>) -> Ui {
    if let Some(lang) = query.and_then(from_query) {
        return Ui { lang, explicit: true, public: false };
    }
    Ui { lang: accept.and_then(from_accept).unwrap_or("en"), explicit: false, public: false }
}

impl<S: Send + Sync> FromRequestParts<S> for Ui {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let mut ui = choose(parts.uri.query(), parts.headers.get(ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()));
        ui.public = parts.headers.get(VIEW_HEADER).is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"public"));
        Ok(ui)
    }
}

/// `html` with `lang=` on every link to another page of this site, so that a
/// language chosen with the switcher lasts. Files and the API stay as they are.
pub fn carry_lang(html: &str, lang: &str) -> String {
    const MARK: &str = "href=\"/";
    let mut out = String::with_capacity(html.len() + 512);
    let mut rest = html;
    while let Some(i) = rest.find(MARK) {
        let start = i + MARK.len() - 1;
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('"').unwrap_or(rest.len());
        let link = &rest[..end];
        let file = ["/static/", "/art/", "/api/"].iter().any(|p| link.starts_with(p)) || link.ends_with(".md") || link.ends_with(".txt");
        if file || link.contains('?') {
            out.push_str(link);
        } else {
            let (path, anchor) = link.split_once('#').map(|(p, a)| (p, format!("#{a}"))).unwrap_or((link, String::new()));
            out.push_str(path);
            out.push_str("?lang=");
            out.push_str(lang);
            out.push_str(&anchor);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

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
                out.entry(key.clone()).or_default();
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

    #[test]
    fn all_six_catalogs_have_the_same_keys_and_placeholders() {
        let en = parse(CATALOGS[0].1);
        assert!(en.len() > 80, "{}", en.len());
        for (lang, ftl) in CATALOGS {
            let this = parse(ftl);
            assert_eq!(en.keys().collect::<Vec<_>>(), this.keys().collect::<Vec<_>>(), "{lang}");
            for (k, vars) in &en {
                assert_eq!(&this[k], vars, "{lang}: {k}");
            }
            FluentResource::try_new(ftl.to_string()).unwrap_or_else(|(_, e)| panic!("{lang}: {e:?}"));
        }
    }

    #[test]
    fn the_keys_in_the_code_are_in_the_catalog() {
        let en = parse(CATALOGS[0].1);
        let mut used = BTreeSet::new();
        for src in [include_str!("web.rs"), include_str!("site.rs")] {
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
            let mut rest = src;
            while let Some(i) = rest.find("\"web-") {
                let tail = &rest[i + 1..];
                let end = tail.find('"').unwrap();
                if !tail[..end].contains('{') {
                    used.insert(tail[..end].to_string());
                }
                rest = &tail[end..];
            }
        }
        for k in &used {
            assert!(en.contains_key(k), "{k} is not in en.ftl");
        }
        // The summary's words are named by feature key.
        for k in crate::site::ASKED {
            assert!(en.contains_key(&format!("web-chip-{k}")), "web-chip-{k} is not in en.ftl");
        }
        let chip = |k: &str| k.strip_prefix("web-chip-").is_some_and(|f| crate::site::ASKED.contains(&f));
        let unused: Vec<&String> = en.keys().filter(|k| !used.contains(*k) && !k.starts_with("web-word-") && !chip(k)).collect();
        assert!(unused.is_empty(), "{unused:?}");
    }

    #[test]
    fn chooses_query_then_accept_language_then_english() {
        let lang = |q, a| choose(q, a).lang;
        assert_eq!(lang(Some("lang=de"), Some("fr")), "de");
        assert_eq!(lang(Some("x=1&lang=ru"), None), "ru");
        assert_eq!(lang(Some("lang=klingon"), Some("fr")), "fr", "a value we do not have is no choice");
        assert_eq!(lang(None, Some("de-DE,de;q=0.9,en;q=0.8")), "de");
        assert_eq!(lang(None, Some("en;q=0.5, fr;q=0.9")), "fr", "by weight, not by place");
        assert_eq!(lang(None, Some("pt-BR, es;q=0.4")), "es");
        assert_eq!(lang(None, Some("fr;q=0, de;q=0.1")), "de", "q=0 means not this one");
        assert_eq!(lang(None, Some("zh-CN")), "zh-Hans");
        assert_eq!(lang(None, Some("zh-TW, en;q=0.5")), "en");
        assert_eq!(lang(None, Some("zh-Hant-HK")), "en");
        assert_eq!(lang(None, Some("*")), "en");
        assert_eq!(lang(None, Some("q=;;,,")), "en");
        assert_eq!(lang(None, None), "en");
        assert!(choose(Some("lang=de"), None).explicit && !choose(None, Some("de")).explicit);
    }

    #[test]
    fn links_keep_a_chosen_language() {
        let h = r##"<a href="/">a</a><a href="/#games">b</a><a href="/legal">c</a><img src="/x"><link href="/static/style.css"><a href="/for-ai-agents.md">d</a><a href="/a?lang=fr">e</a><a href="https://x.org/">f</a><a href="#y">g</a><a href="/api/v1/x">h</a>"##;
        assert_eq!(
            carry_lang(h, "de"),
            r##"<a href="/?lang=de">a</a><a href="/?lang=de#games">b</a><a href="/legal?lang=de">c</a><img src="/x"><link href="/static/style.css"><a href="/for-ai-agents.md">d</a><a href="/a?lang=fr">e</a><a href="https://x.org/">f</a><a href="#y">g</a><a href="/api/v1/x">h</a>"##
        );
    }

    #[test]
    fn plurals_and_fallback() {
        let ui = |lang| Ui { lang, explicit: false, public: false };
        assert_eq!(ui("en").f("web-open-rooms", &[("count", 1usize.into())]), "1 open room");
        assert_eq!(ui("en").f("web-open-rooms", &[("count", 2usize.into())]), "2 open rooms");
        let (one, few, many) = (
            ui("ru").f("web-open-rooms", &[("count", 1usize.into())]),
            ui("ru").f("web-open-rooms", &[("count", 3usize.into())]),
            ui("ru").f("web-open-rooms", &[("count", 5usize.into())]),
        );
        assert!(one != few && few != many, "{one} {few} {many}");
        assert_eq!(ui("de").t("no-such-key"), "no-such-key");
    }

    #[test]
    fn the_legal_page_exists_in_every_language_with_the_same_shape() {
        let shape = |m: &str| {
            (
                m.lines().filter(|l| l.starts_with("## ")).count(),
                m.lines().filter(|l| l.starts_with('|')).count(),
                m.lines().filter(|l| l.starts_with("* ")).count(),
            )
        };
        for (lang, md) in LEGAL {
            assert_eq!(shape(md), shape(LEGAL[0].1), "{lang}");
            assert!(md.contains("180"), "{lang}");
        }
    }
}
