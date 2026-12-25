//! The website: start page with the game list and downloads, a page per game
//! (rooms, ladder, leaderboards, mods) and per mod, and the landing page of
//! invite links. Server-rendered HTML; the only script is on the invite page.

use crate::error::ApiError;
use crate::locale::{LANGUAGES, Ui, carry_lang};
use crate::rooms::{RoomQuery, list_public};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use std::fmt::Write;
use warpzone_protocol::api::{ReleaseInfo, RoomInfo, Skill, Style};
use warpzone_protocol::descriptor::{GameDescriptor, Text};

const CSS: &str = include_str!("../../../site/style.css");
const LOGO: &str = include_str!("../../../site/logo.svg");

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

const PLATFORMS: &[(&str, &str)] = &[
    ("appimage", "Linux AppImage"),
    ("linux", "Linux"),
    ("windows", "Windows"),
    ("macos", "macOS"),
    ("deck", "Steam Deck"),
    ("portmaster", "PortMaster"),
    ("android", "Android"),
];

/// A descriptor text in the page's language, escaped, and the ` lang="…"`
/// for its element when it is another one (English where the game has no
/// translation): see [`text_in`].
pub(crate) fn text(ui: Ui, t: &Text) -> (String, String) {
    let (lang, s) = t.pick(&[ui.lang]);
    let attr = if lang.eq_ignore_ascii_case(ui.lang) { String::new() } else { format!(r#" lang="{}""#, esc(lang)) };
    (esc(s), attr)
}

/// A descriptor text inline: in a `<span lang>` when it is not in the page's language.
pub(crate) fn text_in(ui: Ui, t: &Text) -> String {
    let (s, attr) = text(ui, t);
    if attr.is_empty() { s } else { format!("<span{attr}>{s}</span>") }
}

fn platform_label(p: &str) -> &str {
    PLATFORMS.iter().find(|(k, _)| *k == p).map(|(_, v)| *v).unwrap_or(p)
}

fn mb(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / 1_048_576.0) } else { format!("{} KB", bytes.div_ceil(1024)) }
}

fn date(iso_or_unix: &str) -> String {
    iso_or_unix.get(..10).unwrap_or(iso_or_unix).to_string()
}

/// A release's date and time of day (2026-12-24: several versions a day), in
/// the visitor's time zone: the page's script ([`LOCAL_TIMES`]) writes it out
/// in their language; without scripts it reads `2026-12-24 16:44 UTC`.
fn when(iso: &str) -> String {
    let (Some(day), Some(time)) = (iso.get(..10), iso.get(11..16).filter(|_| iso.as_bytes().get(10) == Some(&b'T'))) else { return esc(&date(iso)) };
    format!(r#"<time class="local" datetime="{}">{day} {time} UTC</time>"#, esc(iso))
}

/// Turns every `<time class="local">` into the visitor's date and time.
const LOCAL_TIMES: &str = r#"<script>document.querySelectorAll("time.local").forEach(function(t){var d=new Date(t.getAttribute("datetime"));if(!isNaN(d))try{t.textContent=d.toLocaleString(document.documentElement.lang,{dateStyle:"long",timeStyle:"short"})}catch(e){}});</script>"#;

pub(crate) fn unix_date(t: i64) -> String {
    let days = t.div_euclid(86_400);
    // Same civil conversion as the ladder seasons.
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

/// A whole page. Answers differ by `Accept-Language`, and a cache has to know.
/// The public face (`ui.public`) has its own menu and a quiet way to sign in.
pub(crate) fn page(state: &AppState, ui: Ui, title: &str, description: &str, body: &str) -> Response {
    let cfg = &state.cfg;
    // Your own page if you have one, else the built-in one once it has a contact.
    let legal = cfg
        .legal_url
        .as_deref()
        .or(cfg.legal_email.as_ref().map(|_| "/legal"))
        .map(|u| format!(r#"<a href="{}">{}</a>"#, esc(u), ui.t("web-legal")))
        .unwrap_or_default();
    let mut switcher = String::from(r#"<nav class="langs" aria-label="Language">"#);
    for (tag, name) in LANGUAGES {
        let here = if tag == ui.lang { r#" aria-current="true""# } else { "" };
        let _ = write!(switcher, r#"<a href="?lang={tag}" hreflang="{tag}" lang="{tag}"{here}>{name}</a>"#);
    }
    switcher.push_str("</nav>");
    // Warpzone itself is open source and may say so (2026-12-25); the games
    // decide that for themselves, so nothing here says it of them.
    let open = format!(r#"<a href="{}">{}</a> "#, esc(&cfg.source_url), ui.t("web-open-source"));
    let (nav, links) = if ui.public {
        (
            format!(
                r##"<a href="/#offers">{}</a><a href="/#features">{}</a><a href="/#games">{}</a>"##,
                ui.t("web-pub-nav-offers"),
                ui.t("web-pub-nav-features"),
                ui.t("web-nav-games")
            ),
            // The sign-in is the password page of the proxy in front.
            format!(r#"{open}<a class="signin" href="/unlock?next=/">{}</a>"#, ui.t("web-pub-sign-in")),
        )
    } else {
        (
            format!(
                r##"<a href="/#games">{}</a><a href="/warpzone-game">{}</a><a href="/#rooms">{}</a><a href="/#launcher">{}</a>"##,
                ui.t("web-nav-games"),
                ui.t("web-nav-baseline"),
                ui.t("web-nav-rooms"),
                ui.t("web-nav-launcher")
            ),
            format!(
                r#"{open}<a href="/for-ai-agents">{}</a>{}"#,
                ui.t("web-for-agents"),
                // Public games and a private beta (2026-12-21): where the key goes in.
                if cfg.public_games.is_some() { format!(r#" <a class="signin" href="/beta">{}</a>"#, ui.t("web-beta-link")) } else { String::new() }
            ),
        )
    };
    let html = format!(
        r#"<!doctype html>
<html lang="{lang}"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<meta property="og:title" content="{title}"><meta property="og:description" content="{description}">
<link rel="icon" href="/static/logo.svg" type="image/svg+xml">
<link rel="stylesheet" href="/static/style.css?v={css}">
</head><body>
<div class="wrap">
<header class="top">
  <a class="brand" href="/"><img src="/static/logo.svg" alt="">{name}</a>
  <nav>{nav}</nav>
</header>
{body}{local_times}
</div>
<footer><div class="wrap">
  {links}
  <span class="right">{legal}</span>
  {switcher}
</div></footer>
</body></html>"#,
        lang = ui.lang,
        title = esc(title),
        description = esc(description),
        name = esc(&cfg.name),
        css = css_version(),
        local_times = if body.contains(r#"<time class="local""#) { LOCAL_TIMES } else { "" },
    );
    let html = if ui.explicit { carry_lang(&html, ui.lang) } else { html };
    let mut r = axum::response::Html(html).into_response();
    r.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept-Language"));
    if let Ok(v) = HeaderValue::from_str(ui.lang) {
        r.headers_mut().insert(header::CONTENT_LANGUAGE, v);
    }
    r
}

/// Part of the stylesheet's URL, so browsers fetch a new one after an update
/// instead of using their cached copy for another hour.
fn css_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        use sha2::Digest;
        hex::encode(&sha2::Sha256::digest(CSS.as_bytes())[..6])
    })
}

/// Generated tile artwork next to the descriptors (`games/art/<id>.jpg`,
/// written by `warpzone --render-art`), if there is no `art` URL.
fn art_url(state: &AppState, g: &GameDescriptor) -> Option<String> {
    g.art.clone().or_else(|| art_path(state, &format!("{}.jpg", g.id)).map(|_| format!("/art/{}.jpg", g.id)))
}

/// `games_dir/art/<file>`, else the catalog's copy.
fn art_path(state: &AppState, file: &str) -> Option<std::path::PathBuf> {
    let cache = state.cfg.catalog.as_ref().map(|_| crate::catalog::Cache::new(&state.cfg.data_dir));
    crate::catalog::art_path(&state.cfg.games_dir, cache.as_ref(), file)
}

fn banner(state: &AppState, ui: Ui, g: &GameDescriptor) -> String {
    let initials: String = g.name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
    let art = art_url(state, g);
    let img = art.as_ref().map(|a| format!(r#"<img src="{}" alt="">"#, esc(a))).unwrap_or_default();
    format!(
        r#"<div class="banner" style="background:linear-gradient(135deg,{acc}cc,{acc}22 70%),#151526">{img}<span class="initials">{ini}</span>{missing}</div>"#,
        acc = esc(&g.accent),
        img = img,
        missing = crate::site::card_badges(ui, g),
        ini = if art.is_some() { String::new() } else { esc(&initials) }
    )
}

fn badges(ui: Ui, g: &GameDescriptor, rooms: usize) -> String {
    let mut b = String::new();
    if let Some(s) = &g.status {
        let _ = write!(b, r#"<span class="badge warn">{}</span>"#, esc(s));
    }
    // Only what a game can do today: tier 2+ games use rooms, ladder, boards
    // and mods themselves; tier 0 games only through the launcher.
    if g.tier >= 2 {
        for f in g.features() {
            let _ = write!(b, r#"<span class="badge on">{}</span>"#, ui.t(&format!("web-word-{f}")));
        }
    } else if g.tier0.is_some() {
        let _ = write!(b, r#"<span class="badge on">{}</span>"#, ui.t("web-badge-lobby"));
    } else {
        let _ = write!(b, r#"<span class="badge">{}</span>"#, ui.t("web-badge-coming"));
    }
    if g.third_party {
        let _ = write!(b, r#"<span class="badge">{}</span>"#, ui.t("web-badge-third-party"));
    }
    if rooms > 0 {
        let _ = write!(b, r#"<span class="badge live">{}</span>"#, ui.f("web-open-rooms", &[("count", rooms.into())]));
    }
    format!(r#"<div class="badges">{b}</div>"#)
}

/// The same capability icons as the launcher: controllers, online, mods,
/// ladder — bright when available today, dim when still coming.
fn capability_icons(ui: Ui, g: &GameDescriptor) -> String {
    let c = g.capabilities();
    let icon = |svg: &str, label: String, on: bool, tip: String| {
        format!(
            r#"<span class="cap{}" title="{}"><svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">{svg}</svg>{}</span>"#,
            if on { " on" } else { "" },
            esc(&tip),
            esc(&label)
        )
    };
    let pad = r#"<rect x="2" y="6" width="16" height="8" rx="4"/><circle cx="5" cy="13" r="3"/><circle cx="15" cy="13" r="3"/><rect class="cut" x="4" y="9.3" width="4" height="1.4"/><rect class="cut" x="5.3" y="8" width="1.4" height="4"/><circle class="cut" cx="13.3" cy="8.8" r="1"/><circle class="cut" cx="15.2" cy="10.7" r="1"/>"#;
    let globe = r#"<g fill="none" stroke-width="1.5"><circle cx="10" cy="10" r="7.5"/><ellipse cx="10" cy="10" rx="3.3" ry="7.5"/><path d="M2.5 10h15M4 6h12M4 14h12"/></g>"#;
    let puzzle = r#"<rect x="3" y="6" width="11" height="11" rx="2"/><circle cx="8.5" cy="5" r="2.8"/><circle cx="15.5" cy="11.5" r="2.8"/>"#;
    let trophy = r#"<path d="M5.5 3h9v5a4.5 4.5 0 0 1-9 0z"/><g fill="none" stroke-width="1.5"><circle cx="4.5" cy="6" r="2.2"/><circle cx="15.5" cy="6" r="2.2"/></g><rect x="9" y="12" width="2" height="3"/><rect x="6" y="15" width="8" height="2.5" rx="1"/>"#;
    let mut out = String::from(r#"<div class="caps">"#);
    if let Some(n) = c.local_players {
        out += &icon(pad, n.to_string(), true, if n == 1 { ui.t("web-cap-single") } else { ui.f("web-cap-local", &[("count", n.into())]) });
    }
    if let Some(n) = c.online_players {
        out += &icon(
            globe,
            n.to_string(),
            c.online_now,
            if c.online_now { ui.f("web-cap-online", &[("count", n.into())]) } else { ui.f("web-cap-online-soon", &[("count", n.into())]) },
        );
    }
    if c.mods {
        out += &icon(puzzle, String::new(), c.mods_now, if c.mods_now { ui.t("web-cap-mods") } else { ui.t("web-cap-mods-soon") });
    }
    if c.ladder {
        out += &icon(trophy, String::new(), c.ladder_now, if c.ladder_now { ui.t("web-cap-ladder") } else { ui.t("web-cap-ladder-soon") });
    }
    out + "</div>"
}

fn downloads(ui: Ui, rel: Option<&ReleaseInfo>, homepage: Option<&str>) -> String {
    let Some(r) = rel.filter(|r| !r.assets.is_empty()) else {
        return match homepage {
            Some(h) => format!(r#"<div class="dl"><a class="btn small" href="{}">{}</a></div>"#, esc(h), ui.t("web-no-release-page")),
            None => format!(r#"<div class="dl"><span class="btn small disabled">{}</span></div>"#, ui.t("web-no-release")),
        };
    };
    let mut s = String::from(r#"<div class="dl">"#);
    for (p, _) in PLATFORMS {
        if let Some(a) = r.assets.get(*p) {
            let _ = write!(
                s,
                r#"<a class="btn small" href="{}" title="{}">{} <span class="sub">{}</span></a>"#,
                esc(&a.url),
                esc(&a.name),
                platform_label(p),
                mb(a.size)
            );
        }
    }
    // A hosted release has no page of its own: its notes are on the game's page.
    let notes = if r.page.is_empty() { String::new() } else { format!(r#" · <a href="{}">{}</a>"#, esc(&r.page), ui.t("web-release-notes")) };
    let _ = write!(
        s,
        r#"</div><div class="ver">{} {}{}{}</div>"#,
        esc(&r.version),
        if r.prerelease { format!("{} · ", ui.t("web-preview")) } else { "· ".to_string() },
        when(&r.published),
        notes,
    );
    s
}

fn audience(ui: Ui, r: &RoomInfo) -> String {
    let langs = if r.audience.languages.is_empty() { ui.t("web-any-language") } else { r.audience.languages.join(", ").to_uppercase() };
    let skill = ui.t(match r.audience.skill {
        Skill::Beginners => "web-skill-beginners",
        Skill::Mixed => "web-skill-mixed",
        Skill::Experienced => "web-skill-experienced",
    });
    let style = ui.t(match r.audience.style {
        Style::Casual => "web-style-casual",
        Style::Serious => "web-style-serious",
        Style::Learning => "web-style-learning",
    });
    format!("{langs} · {skill} · {style}")
}

fn rooms_table(state: &AppState, ui: Ui, rooms: &[RoomInfo], show_game: bool) -> String {
    if rooms.is_empty() {
        return format!(r#"<p class="muted">{}</p>"#, ui.t("web-rooms-none"));
    }
    let games = state.games.read().unwrap();
    let mut s = String::from("<div class=\"panel\" style=\"padding:4px 8px\"><table><tr>");
    if show_game {
        let _ = write!(s, "<th>{}</th>", ui.t("web-th-game"));
    }
    let _ = write!(
        s,
        "<th>{}</th><th>{}</th><th>{}</th><th>{}</th><th></th></tr>",
        ui.t("web-th-room"),
        ui.t("web-th-players"),
        ui.t("web-th-for"),
        ui.t("web-th-details")
    );
    for r in rooms {
        let g = games.by_id.get(&r.game);
        let details: Vec<String> = g
            .and_then(|g| g.rooms.as_ref())
            .map(|rc| rc.display.iter().filter_map(|f| r.metadata.get(&f.key).map(|v| format!("{}: {}", text_in(ui, &f.label), esc(v)))).collect())
            .unwrap_or_default();
        s.push_str("<tr>");
        if show_game {
            let _ = write!(s, r#"<td><a href="/games/{0}">{1}</a></td>"#, esc(&r.game), esc(g.map(|g| g.name.as_str()).unwrap_or(&r.game)));
        }
        let _ = write!(
            s,
            r#"<td>{}{}</td><td>{}/{}</td><td class="muted">{}</td><td class="muted">{}</td><td><a class="btn small" href="/join/{}">{}</a></td></tr>"#,
            esc(&r.name),
            if r.entry == warpzone_protocol::api::Entry::Approve {
                format!(r#" <span class="badge">{}</span>"#, ui.t("web-room-approves"))
            } else if r.entry == warpzone_protocol::api::Entry::Code {
                format!(r#" <span class="badge">{}</span>"#, ui.t("web-room-code"))
            } else {
                String::new()
            },
            r.players,
            r.max_players,
            audience(ui, r),
            details.join(" · "),
            esc(&r.id),
            ui.t("web-join"),
        );
    }
    s.push_str("</table></div>");
    s
}

/// The numbers under the start page's buttons, leaving out those that are
/// zero (2026-12-24: "0 open rooms, 0 players" made the site look empty).
fn stats(items: &[(i64, String)]) -> String {
    items.iter().filter(|(n, _)| *n > 0).map(|(n, label)| format!("<div><b>{n}</b>{label}</div>")).collect()
}

pub async fn index(State(state): State<AppState>, ui: Ui) -> Response {
    if ui.public {
        return crate::site::public_index(&state, ui);
    }
    state.reload_games();
    let games = state.listed_games();
    let rooms = list_public(&state, &RoomQuery::default());
    let releases = state.releases.read().unwrap().clone();
    let players: u32 = state.rooms.lock().unwrap().by_id.values().map(|r| r.members.len() as u32).sum();
    let mods: i64 =
        state.db().query_row("SELECT COUNT(DISTINCT game || '/' || name) FROM mod_versions WHERE state='approved' AND yanked=0", [], |r| r.get(0)).unwrap_or(0);
    let src = esc(&state.cfg.source_url);

    let mut cards = String::new();
    for g in &games {
        let n = rooms.iter().filter(|r| r.game == g.id).count();
        let req = g.requires.as_ref().map(|r| format!(r#"<p class="ver">{}</p>"#, ui.f("web-needs", &[("what", text_in(ui, r).into())]))).unwrap_or_default();
        let (tag, tag_lang) = text(ui, &g.tagline);
        let _ = write!(
            cards,
            r#"<article class="card">{banner}<div class="body"><h3><a href="/games/{id}">{name}</a></h3>{plays}<p class="tagline"{tag_lang}>{tag}</p>{caps}{badges}{req}{dl}{home}</div></article>"#,
            caps = capability_icons(ui, g),
            banner = banner(&state, ui, g),
            id = esc(&g.id),
            name = esc(&g.name),
            plays = plays_line(ui, g),
            badges = badges(ui, g, n),
            req = req,
            dl = downloads(ui, releases.get(&g.id), g.homepage.as_deref()),
            // The project's own site or source, when there is a release too
            // (without one, `downloads` links it already) (2026-12-24).
            home = match (&g.homepage, releases.get(&g.id).is_some_and(|r| !r.assets.is_empty())) {
                (Some(h), true) => format!(r#"<p class="ver"><a href="{}">{}</a></p>"#, esc(h), ui.t("web-project-page")),
                _ => String::new(),
            },
        );
    }

    let launcher = match releases.get(crate::releases::launcher_key(&state)) {
        Some(r) if !r.assets.is_empty() => {
            let mut html = downloads(ui, Some(r), None);
            // The Steam Deck installer ships with every GitHub release from 0.1.3 on.
            if !r.hosted && semver::Version::parse(r.version.trim_start_matches('v')).is_ok_and(|v| v >= semver::Version::new(0, 1, 3)) {
                let file = format!(
                    r#"<a href="{src}/releases/download/v{v}/Install-Warpzone.desktop">Install-Warpzone.desktop</a>"#,
                    v = esc(r.version.trim_start_matches('v'))
                );
                html.push_str(&format!(r#"<p class="ver">{}</p>"#, ui.f("web-deck", &[("file", file.into())])));
            }
            html.push_str(&source_link(&state, ui));
            html
        }
        _ => format!(
            r#"<div class="dl"><a class="btn" href="{src}/releases">{}</a></div><p class="ver">{}</p>"#,
            ui.t("web-launcher-github"),
            ui.t("web-launcher-soon")
        ),
    };

    let body = format!(
        r##"<div class="hero">
  <div>
    <h1>{hero_1}<br><span class="grad">{hero_2}</span></h1>
    <p class="lead">{lead}</p>
    <div class="btns"><a class="btn primary" href="#games">{browse}</a><a class="btn" href="#launcher">{get_launcher}</a></div>
    <div class="stats">{stats}</div>
  </div>
  <div class="art"><img src="/static/logo.svg" alt=""></div>
</div>

<section id="games"><h2>{nav_games}</h2><p class="sub">{games_sub}</p>
<div class="grid">{cards}</div></section>

{baseline}

<section id="rooms"><h2>{nav_rooms}</h2><p class="sub">{rooms_sub}</p>
{rooms}</section>

<section id="how"><h2>{how}</h2><p class="sub">{how_sub}</p>
<div class="steps">
<div class="panel"><h3>{s1}</h3><p>{s1t}</p></div>
<div class="panel"><h3>{s2}</h3><p>{s2t}</p></div>
<div class="panel"><h3>{s3}</h3><p>{s3t}</p></div>
<div class="panel"><h3>{s4}</h3><p>{s4t}</p></div>
</div></section>

<section id="launcher"><h2>{launcher_title}</h2><p class="sub">{launcher_sub}</p>
<div class="panel">{launcher}</div></section>"##,
        stats = stats(&[
            (games.len() as i64, ui.t("web-stat-games")),
            (rooms.len() as i64, ui.t("web-stat-rooms")),
            (players as i64, ui.t("web-stat-players")),
            (mods, ui.t("web-stat-mods")),
        ]),
        cards = cards,
        rooms = rooms_table(&state, ui, &rooms, true),
        launcher = launcher,
        baseline = crate::site::index_section(ui),
        hero_1 = ui.t("web-hero-1"),
        hero_2 = ui.t("web-hero-2"),
        lead = ui.t("web-lead"),
        browse = ui.t("web-browse"),
        get_launcher = ui.t("web-get-launcher"),
        nav_games = ui.t("web-nav-games"),
        nav_rooms = ui.t("web-nav-rooms"),
        games_sub = ui.t("web-games-sub"),
        rooms_sub = ui.t("web-rooms-sub"),
        how = ui.t("web-how"),
        how_sub = ui.t("web-how-sub"),
        s1 = ui.t("web-step-1"),
        s1t = ui.t("web-step-1-text"),
        s2 = ui.t("web-step-2"),
        s2t = ui.t("web-step-2-text"),
        s3 = ui.t("web-step-3"),
        s3t = ui.t("web-step-3-text"),
        s4 = ui.t("web-step-4"),
        s4t = ui.t("web-step-4-text"),
        launcher_title = ui.t("web-launcher-title"),
        launcher_sub = ui.t("web-launcher-sub"),
    );
    page(&state, ui, &state.cfg.name, &ui.t("web-description"), &body)
}

/// The launcher's source and its releases on GitHub, beside its downloads
/// (2026-12-25).
fn source_link(state: &AppState, ui: Ui) -> String {
    format!(r#"<p class="ver"><a href="{}">{}</a></p>"#, esc(&state.cfg.source_url), ui.t("web-launcher-source"))
}

/// `/download`: the launcher for every platform, a stable address to open on a
/// phone or tell a friend.
pub async fn download_page(State(state): State<AppState>, ui: Ui) -> Response {
    let key = crate::releases::launcher_key(&state);
    let rel = state.releases.read().unwrap().get(key).cloned();
    let list = match rel.as_ref().filter(|r| !r.assets.is_empty()) {
        Some(r) => downloads(ui, Some(r), None) + &source_link(&state, ui),
        None => format!(r#"<p class="muted">{}</p>"#, ui.t("web-download-none")),
    };
    let body = format!(
        r#"<section><h1>{title}</h1><p class="sub">{sub}</p><div class="panel">{list}</div><p class="muted">{android}</p></section>"#,
        title = ui.t("web-launcher-title"),
        sub = ui.t("web-download-sub"),
        android = ui.t("web-download-android"),
    );
    page(&state, ui, &ui.t("web-launcher-title"), &ui.t("web-download-sub"), &body)
}

/// `/download/<platform>`: always the newest launcher for that platform.
pub async fn download_latest(State(state): State<AppState>, Path(platform): Path<String>) -> Result<Response, ApiError> {
    let key = crate::releases::launcher_key(&state);
    let url = state.releases.read().unwrap().get(key).and_then(|r| r.assets.get(&platform)).map(|a| a.url.clone());
    url.map(|u| Redirect::temporary(&u).into_response()).ok_or_else(|| ApiError::not_found(format!("no launcher for {platform} here")))
}

/// "Engine for <game> game files" under a game's name: the engine is the
/// listing, the original game only what its files are (descriptor `plays`).
fn plays_line(ui: Ui, g: &GameDescriptor) -> String {
    g.plays.as_ref().map(|p| format!(r#"<p class="plays muted">{}</p>"#, ui.f("web-plays", &[("what", esc(p).into())]))).unwrap_or_default()
}

pub async fn game_page(State(state): State<AppState>, ui: Ui, Path(id): Path<String>) -> Response {
    let Ok(g) = state.game(&id) else { return not_found(&state, ui) };
    let rooms = list_public(&state, &RoomQuery { game: Some(id.clone()), ..Default::default() });
    let rel = state.releases.read().unwrap().get(&id).cloned();
    let hero = art_url(&state, &g)
        .map(|a| format!(r#"<img src="{}" alt="" style="width:100%;max-height:300px;object-fit:cover;border-radius:14px;margin-top:20px">"#, esc(&a)))
        .unwrap_or_default();
    let (tag, tag_lang) = text(ui, &g.tagline);
    let mut body = format!(
        r#"{hero}<div class="game-head"><div><h1>{name}</h1>{plays}<p class="lead muted" style="margin:0"{tag_lang}>{tag}</p>{badges}</div>
<div>{home}</div></div>"#,
        name = esc(&g.name),
        plays = plays_line(ui, &g),
        badges = badges(ui, &g, rooms.len()),
        home = g.homepage.as_ref().map(|h| format!(r#"<a class="btn" href="{}">{}</a>"#, esc(h), ui.t("web-project-page"))).unwrap_or_default(),
        hero = hero,
    );
    let _ = write!(body, r#"<section><div class="panel">{}</div>"#, downloads(ui, rel.as_ref(), g.homepage.as_deref()));
    // What happens, in one line (2026-12-24): a player new to Warpzone asked.
    if g.install.as_ref().is_some_and(|i| i.hosted || !i.github.is_empty()) {
        // Optional data (2026-12-25): the launcher still finds it, "if you have it".
        let how = if g.data.iter().any(|d| !d.optional) {
            ui.t("web-how-to-play-data")
        } else if !g.data.is_empty() {
            ui.t("web-how-to-play-data-optional")
        } else {
            ui.t("web-how-to-play")
        };
        let _ = write!(body, r#"<p class="muted how">{how}</p>"#);
    }
    if !g.description.is_empty() {
        let (d, lang) = text(ui, &g.description);
        let _ = write!(body, r#"<div{lang}><p>{}</p></div>"#, d.replace("\n\n", "</p><p>"));
    }
    if let Some(r) = &g.requires {
        let _ = write!(body, r#"<p class="notice">{}</p>"#, ui.f("web-you-need", &[("what", text_in(ui, r).into())]));
    }
    body.push_str("</section>");
    body.push_str(&crate::site::game_section(ui, &g));
    body.push_str(&changelog_section(&state, ui, &id));
    if g.rooms.is_some() {
        let _ = write!(body, r#"<section><h2>{}</h2>{}</section>"#, ui.t("web-nav-rooms"), rooms_table(&state, ui, &rooms, false));
    }
    if !g.ladder.is_empty() {
        let _ = write!(body, r#"<section><h2>{}</h2><p class="sub">{}</p><div class="two">"#, ui.t("web-ladder"), ui.t("web-ladder-sub"));
        for q in &g.ladder {
            let s = crate::ladder::standings_inner(&state, &g, &q.id, None, 10);
            let mut t = format!(r#"<div class="panel"><h3 style="margin-top:0">{}</h3>"#, text_in(ui, &q.title));
            match s {
                Ok(s) if !s.standings.is_empty() => {
                    let _ = write!(
                        t,
                        r#"<p class="muted">{}{}</p><table><tr><th>#</th><th>{}</th><th>{}</th><th>{}</th></tr>"#,
                        ui.f("web-season", &[("season", esc(&s.season).into())]),
                        if s.placing > 0 { ui.f("web-placing", &[("count", s.placing.into())]) } else { String::new() },
                        ui.t("web-th-player"),
                        ui.t("web-th-rating"),
                        ui.t("web-th-games"),
                    );
                    for r in s.standings {
                        let _ = write!(t, "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", r.rank, esc(&r.username), r.rating, r.games);
                    }
                    t.push_str("</table>");
                }
                Ok(s) => {
                    let _ = write!(
                        t,
                        r#"<p class="muted">{}{}</p>"#,
                        ui.f("web-season-empty", &[("season", esc(&s.season).into())]),
                        if s.placing > 0 { ui.f("web-season-placing", &[("count", s.placing.into())]) } else { String::new() }
                    );
                }
                Err(_) => {
                    let _ = write!(t, r#"<p class="muted">{}</p>"#, ui.t("web-unavailable"));
                }
            }
            t.push_str("</div>");
            body.push_str(&t);
        }
        body.push_str("</div></section>");
    }
    if !g.leaderboards.is_empty() {
        let _ = write!(body, r#"<section><h2>{}</h2><div class="two">"#, ui.t("web-leaderboards"));
        for b in &g.leaderboards {
            let mut t = format!(r#"<div class="panel"><h3 style="margin-top:0">{}</h3>"#, text_in(ui, &b.title));
            if b.per_key {
                // A family (one board per level): its most played boards
                // and their leaders, not hundreds of panels.
                match crate::boards::keys(&state, &g, &b.id, "stock", "all", 10) {
                    Ok(k) if !k.keys.is_empty() => {
                        let _ =
                            write!(t, "<table><tr><th>{}</th><th>{}</th><th>{}</th></tr>", ui.t("web-th-board"), ui.t("web-th-player"), ui.t("web-th-record"));
                        for k in k.keys {
                            let lead = crate::boards::top(&state, &g, &format!("{}.{}", b.id, k.key), "stock", "all", 1)
                                .ok()
                                .and_then(|r| r.entries.into_iter().next());
                            let (who, v) =
                                lead.map(|e| (esc(&e.username), if b.kind == "time" { format_ms(e.value) } else { e.value.to_string() })).unwrap_or_default();
                            let _ = write!(
                                t,
                                r#"<tr><td>{} <span class="muted">({})</span></td><td>{}</td><td>{}</td></tr>"#,
                                esc(&k.key),
                                ui.f("web-board-players", &[("count", k.players.into())]),
                                who,
                                v
                            );
                        }
                        t.push_str("</table>");
                    }
                    _ => {
                        let _ = write!(t, r#"<p class="muted">{}</p>"#, ui.t("web-no-records"));
                    }
                }
                t.push_str("</div>");
                body.push_str(&t);
                continue;
            }
            match crate::boards::top(&state, &g, &b.id, "stock", "all", 10) {
                Ok(r) if !r.entries.is_empty() => {
                    let _ = write!(t, "<table><tr><th>#</th><th>{}</th><th>{}</th></tr>", ui.t("web-th-player"), ui.t("web-th-record"));
                    for e in r.entries {
                        let v = if b.kind == "time" { format_ms(e.value) } else { e.value.to_string() };
                        let _ = write!(t, "<tr><td>{}</td><td>{}</td><td>{}</td></tr>", e.rank, esc(&e.username), v);
                    }
                    t.push_str("</table>");
                }
                _ => {
                    let _ = write!(t, r#"<p class="muted">{}</p>"#, ui.t("web-no-records"));
                }
            }
            t.push_str("</div>");
            body.push_str(&t);
        }
        body.push_str("</div></section>");
    }
    if let Some(m) = &g.mods {
        let list = crate::modstore::list_inner(&state, &id, &Default::default()).unwrap_or_default();
        let cats: Vec<String> = m.categories.iter().map(|c| text_in(ui, &c.label)).collect();
        let _ = write!(
            body,
            r#"<section><h2>{}</h2><p class="sub">{}{}</p>"#,
            ui.t("web-mods"),
            ui.f("web-mods-sub", &[("categories", cats.join(", ").into())]),
            if m.contains_code { ui.t("web-mods-code-short") } else { String::new() }
        );
        if list.is_empty() {
            let _ = write!(body, r#"<p class="muted">{}</p>"#, ui.t("web-mods-none"));
        } else {
            let _ = write!(
                body,
                r#"<div class="panel" style="padding:4px 8px"><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>"#,
                ui.t("web-th-mod"),
                ui.t("web-th-category"),
                ui.t("web-th-author"),
                ui.t("web-th-version"),
                ui.t("web-th-downloads"),
            );
            for x in list.iter().take(50) {
                let label = m.categories.iter().find(|c| c.id == x.category).map(|c| text_in(ui, &c.label)).unwrap_or_else(|| esc(&x.category));
                let _ = write!(
                    body,
                    r#"<tr><td><a href="/games/{g}/mods/{n}">{t}</a><div class="muted" style="font-size:13px">{d}</div></td><td>{c}</td><td>{a}</td><td>{v}</td><td>{dl}</td></tr>"#,
                    g = esc(&id),
                    n = esc(&x.name),
                    t = esc(&x.title),
                    d = esc(&x.description.chars().take(140).collect::<String>()),
                    c = label,
                    a = esc(&x.author),
                    v = esc(&x.latest),
                    dl = x.downloads
                );
            }
            body.push_str("</table></div>");
        }
        body.push_str("</section>");
    }
    page(&state, ui, &format!("{} · {}", g.name, state.cfg.name), g.tagline.get(ui.lang), &body)
}

/// Minimal, safe Markdown for release notes: headings, bullet lists,
/// paragraphs, `code`, **bold** and https links. Everything is escaped first.
pub fn md(src: &str) -> String {
    fn inline(t: &str) -> String {
        let e = esc(t);
        let mut out = String::new();
        let mut rest = e.as_str();
        // `code`
        while let Some(i) = rest.find('`') {
            let Some(j) = rest[i + 1..].find('`') else { break };
            out.push_str(&bold(&rest[..i]));
            out.push_str("<code>");
            out.push_str(&rest[i + 1..i + 1 + j]);
            out.push_str("</code>");
            rest = &rest[i + 2 + j..];
        }
        out.push_str(&bold(rest));
        out
    }
    fn bold(t: &str) -> String {
        let mut out = String::new();
        let parts: Vec<&str> = t.split("**").collect();
        for (i, p) in parts.iter().enumerate() {
            if i % 2 == 1 && i + 1 < parts.len() {
                out.push_str("<b>");
                out.push_str(&links(p));
                out.push_str("</b>");
            } else {
                if i > 0 && i % 2 == 1 {
                    out.push_str("**");
                }
                out.push_str(&links(p));
            }
        }
        out
    }
    fn links(t: &str) -> String {
        let mut out = String::new();
        let mut rest = t;
        while let Some(i) = rest.find('[') {
            let Some(j) = rest[i..].find("](https://") else { break };
            let Some(k) = rest[i + j..].find(')') else { break };
            let text = &rest[i + 1..i + j];
            let url = &rest[i + j + 2..i + j + k];
            out.push_str(&rest[..i]);
            out.push_str(&format!(r#"<a href="{url}">{text}</a>"#));
            rest = &rest[i + j + k + 1..];
        }
        out.push_str(rest);
        out
    }
    let mut html = String::new();
    let mut in_list = false;
    let mut para: Vec<String> = Vec::new();
    let flush = |html: &mut String, para: &mut Vec<String>| {
        if !para.is_empty() {
            html.push_str(&format!("<p>{}</p>", para.join(" ")));
            para.clear();
        }
    };
    for line in src.lines() {
        let l = line.trim_end();
        let t = l.trim_start();
        if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut html, &mut para);
            if !in_list {
                html.push_str("<ul>");
                in_list = true;
            }
            html.push_str(&format!("<li>{}</li>", inline(item)));
            continue;
        }
        if in_list && !t.is_empty() && l.starts_with("  ") {
            if let Some(last) = html.rfind("</li>") {
                html.insert_str(last, &format!(" {}", inline(t)));
            }
            continue;
        }
        if in_list {
            html.push_str("</ul>");
            in_list = false;
        }
        if t.is_empty() {
            flush(&mut html, &mut para);
        } else if let Some(h) = t.strip_prefix('#') {
            flush(&mut html, &mut para);
            html.push_str(&format!("<h4>{}</h4>", inline(h.trim_start_matches('#').trim())));
        } else {
            para.push(inline(t));
        }
    }
    if in_list {
        html.push_str("</ul>");
    }
    flush(&mut html, &mut para);
    html
}

fn changelog_section(state: &AppState, ui: Ui, key: &str) -> String {
    let logs = state.changelogs.read().unwrap();
    let Some(h) = logs.get(key).filter(|h| !h.is_empty()) else { return String::new() };
    let mut s = format!(r#"<section><h2>{}</h2><p class="sub">{}</p>"#, ui.t("web-whats-new"), ui.t("web-whats-new-sub"));
    for e in h.iter().take(3) {
        // The notes in the page's language when the release has it (0.3.88), marked when not.
        let (lang, notes) = if e.notes_i18n.is_empty() { ("en", e.notes.as_str()) } else { warpzone_protocol::text::pick(&e.notes_i18n, &[ui.lang]) };
        let notes = if lang.eq_ignore_ascii_case(ui.lang) { md(notes) } else { format!(r#"<div lang="{}">{}</div>"#, esc(lang), md(notes)) };
        let _ = write!(
            s,
            r#"<div class="panel" style="margin-bottom:12px"><h3 style="margin:0">{}{}</h3><p class="muted" style="margin:2px 0 8px">{}{}</p>{}</div>"#,
            esc(if e.name.is_empty() { &e.version } else { &e.name }),
            if e.prerelease { format!(r#" <span class="badge warn">{}</span>"#, ui.t("web-preview")) } else { String::new() },
            when(&e.published),
            if e.page.is_empty() { String::new() } else { format!(r#" · <a href="{}">{}</a>"#, esc(&e.page), ui.t("web-on-github")) },
            notes
        );
    }
    s.push_str("</section>");
    s
}

fn format_ms(ms: i64) -> String {
    let total = ms / 1000;
    format!("{}:{:02}.{:03}", total / 60, total % 60, ms % 1000)
}

pub async fn mod_page(State(state): State<AppState>, ui: Ui, Path((game, name)): Path<(String, String)>) -> Response {
    let (Ok(g), Ok(d)) = (state.game(&game), crate::modstore::detail_inner(&state, &game, &name, None)) else { return not_found(&state, ui) };
    let cat = g
        .mods
        .as_ref()
        .and_then(|m| m.categories.iter().find(|c| c.id == d.summary.category))
        .map(|c| text_in(ui, &c.label))
        .unwrap_or_else(|| esc(&d.summary.category));
    let mut body = format!(
        r#"<div class="game-head"><div><p class="muted" style="margin:0"><a href="/games/{gid}">{gname}</a> · {cat}</p><h1>{title}</h1><p class="muted" style="margin:0">{by}</p></div><div>{home}</div></div><section>"#,
        gid = esc(&game),
        gname = esc(&g.name),
        cat = cat,
        title = esc(&d.summary.title),
        by = ui
            .f("web-mod-by", &[("author", esc(&d.summary.author).into()), ("license", esc(&d.license).into()), ("count", (d.summary.downloads as i64).into())]),
        home = d
            .homepage
            .as_ref()
            .filter(|h| h.starts_with("https://"))
            .map(|h| format!(r#"<a class="btn" href="{}">{}</a>"#, esc(h), ui.t("web-homepage")))
            .unwrap_or_default(),
    );
    if d.contains_code {
        let _ = write!(body, r#"<p class="notice">{}</p>"#, ui.t("web-mods-code"));
    }
    let _ = write!(body, "<p>{}</p>", esc(&d.summary.description).replace('\n', "<br>"));
    let _ = write!(
        body,
        r#"<div class="panel" style="padding:4px 8px"><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th></th></tr>"#,
        ui.t("web-th-version"),
        ui.t("web-th-game"),
        ui.t("web-th-dependencies"),
        ui.t("web-th-size"),
        ui.t("web-th-published"),
    );
    for v in &d.versions {
        let _ = write!(
            body,
            r#"<tr><td>{ver}{y}</td><td>{gv}</td><td class="muted">{deps}</td><td>{size}</td><td>{date}</td><td><a class="btn small" href="/api/v1/games/{g}/mods/{n}/{ver}/download">{download}</a></td></tr>"#,
            ver = esc(&v.version),
            y = if v.yanked { format!(r#" <span class="badge warn">{}</span>"#, ui.t("web-yanked")) } else { String::new() },
            download = ui.t("web-download"),
            gv = esc(&v.game_version),
            deps = esc(&v.dependencies.join(", ")),
            size = mb(v.size),
            date = unix_date(v.published),
            g = esc(&game),
            n = esc(&name)
        );
    }
    let _ = write!(body, r#"</table></div><p class="muted">{}</p></section>"#, ui.t("web-mods-auto"));
    page(&state, ui, &format!("{} · {}", d.summary.title, g.name), &d.summary.description.chars().take(150).collect::<String>(), &body)
}

#[derive(serde::Deserialize, Default)]
pub struct JoinQuery {
    /// `spectator`: a link to watch (0.3.94).
    #[serde(rename = "as")]
    pub as_: Option<String>,
}

pub async fn join_page(State(state): State<AppState>, ui: Ui, Path(id): Path<String>, q: axum::extract::Query<JoinQuery>) -> Response {
    let id_ok = id.len() <= 16 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if !id_ok {
        return not_found(&state, ui);
    }
    let watch = q.0.as_.is_some_and(|a| a == "spectator");
    // The launcher and the games read `?as=spectator` before the `#secret`.
    let query = if watch { "?as=spectator" } else { "" };
    let src = esc(&state.cfg.source_url);
    // With federation the link names this server, so it works for players of any server.
    let prefix = match state.federation.enabled().then(|| state.federation.authority()).flatten() {
        Some(a) => format!("warpzone://join/{a}/"),
        None => "warpzone://join/".to_string(),
    };
    let body = format!(
        r##"<section style="max-width:720px"><h1>{title}</h1>
<div class="panel" id="room"><p class="muted">{looking}</p></div>
<p style="margin-top:18px" class="btns"><a class="btn primary" id="open" href="{prefix}{id}{query}">{open}</a><a class="btn" href="/#launcher">{get_launcher}</a></p>
<p class="muted">{own_menu} <a href="{src}/blob/main/docs/players.md">{how}</a></p>
</section>
<script>
(function () {{
  var id = {id_js};
  var secret = location.hash ? location.hash.slice(1) : "";
  var link = {prefix_js} + id + {query_js} + (secret ? "#" + secret : "");
  document.getElementById("open").href = link;
  fetch("/api/v1/rooms/" + id + (secret ? "?s=" + encodeURIComponent(secret) : "")).then(function (r) {{ return r.ok ? r.json() : null; }}).then(function (r) {{
    var el = document.getElementById("room");
    if (!r) {{ el.textContent = {private_js}; return; }}
    var t = document.createElement("div");
    var h = document.createElement("h2"); h.textContent = r.name; h.style.marginTop = "0"; t.appendChild(h);
    var p = document.createElement("p"); p.className = "muted"; p.textContent = {line_js}.replace("%game", r.game).replace("%players", r.players).replace("%max", r.max_players).replace("%version", r.game_version); t.appendChild(p);
    el.innerHTML = ""; el.appendChild(t);
  }});
}})();
</script>"##,
        id = esc(&id),
        id_js = serde_json::to_string(&id).unwrap(),
        prefix = esc(&prefix),
        prefix_js = serde_json::to_string(&prefix).unwrap(),
        query_js = serde_json::to_string(query).unwrap(),
        title = ui.t(if watch { "web-watch-title" } else { "web-join-title" }),
        looking = ui.t("web-join-looking"),
        open = ui.t(if watch { "web-watch-open" } else { "web-join-open" }),
        get_launcher = ui.t("web-get-launcher"),
        own_menu = ui.t("web-join-own-menu"),
        how = ui.t("web-join-how"),
        private_js = serde_json::to_string(&ui.t("web-join-private")).unwrap(),
        line_js = serde_json::to_string(
            &ui.f("web-join-line", &[("game", "%game".into()), ("players", "%players".into()), ("max", "%max".into()), ("version", "%version".into())])
        )
        .unwrap(),
    );
    let (title, description) = if watch { ("web-watch-title", "web-watch-description") } else { ("web-join-title", "web-join-description") };
    page(&state, ui, &format!("{} · {}", ui.t(title), state.cfg.name), &ui.t(description), &body)
}

/// `/replay/<id>#<token>` (0.3.94): what the replay is, a button that opens it
/// in the launcher (`warpzone://replay/…`) and the file to download. The token
/// stays in the fragment, so it never reaches the server's log.
pub async fn replay_page(State(state): State<AppState>, ui: Ui, Path(id): Path<String>) -> Response {
    let id_ok = id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !id_ok {
        return not_found(&state, ui);
    }
    let prefix = match state.federation.enabled().then(|| state.federation.authority()).flatten() {
        Some(a) => format!("warpzone://replay/{a}/"),
        None => "warpzone://replay/".to_string(),
    };
    let body = format!(
        r##"<section style="max-width:720px"><h1>{title}</h1>
<div class="panel" id="replay"><p class="muted">{looking}</p></div>
<p style="margin-top:18px" class="btns"><a class="btn primary" id="open" href="{prefix}{id}">{open}</a><a class="btn" id="file" href="/api/v1/replays/{id}/file">{download}</a><a class="btn" href="/#launcher">{get_launcher}</a></p>
<p class="muted">{own}</p>
</section>
<script>
(function () {{
  var id = {id_js};
  var token = location.hash ? location.hash.slice(1) : "";
  var q = token ? "?token=" + encodeURIComponent(token) : "";
  document.getElementById("open").href = {prefix_js} + id + (token ? "#" + token : "");
  document.getElementById("file").href = "/api/v1/replays/" + id + "/file" + q;
  fetch("/api/v1/replays/" + id + q).then(function (r) {{ return r.ok ? r.json() : null; }}).then(function (r) {{
    var el = document.getElementById("replay");
    if (!r) {{ el.textContent = {private_js}; return; }}
    var t = document.createElement("div");
    var h = document.createElement("h2"); h.style.marginTop = "0";
    h.textContent = r.players.map(function (p) {{ return p.name; }}).join(" · ") || r.game; t.appendChild(h);
    var line = {line_js}.replace("%game", r.game + (r.map ? " · " + r.map : "") + (r.mode || r.queue ? " · " + (r.mode || r.queue) : "")).replace("%version", r.version)
      .replace("%minutes", r.duration_s != null ? Math.max(1, Math.round(r.duration_s / 60)) : "?");
    var p = document.createElement("p"); p.className = "muted"; p.textContent = line; t.appendChild(p);
    var won = (r.winner || []).map(function (s) {{ return r.players.filter(function (p) {{ return p.seat === s; }}).map(function (p) {{ return p.name; }}).join(", "); }}).filter(Boolean);
    if (won.length) {{ var w = document.createElement("p"); w.textContent = {won_js}.replace("%who", won.join(", ")); t.appendChild(w); }}
    el.innerHTML = ""; el.appendChild(t);
  }});
}})();
</script>"##,
        id = esc(&id),
        id_js = serde_json::to_string(&id).unwrap(),
        prefix = esc(&prefix),
        prefix_js = serde_json::to_string(&prefix).unwrap(),
        title = ui.t("web-replay-title"),
        looking = ui.t("web-replay-looking"),
        open = ui.t("web-join-open"),
        download = ui.t("web-replay-download"),
        get_launcher = ui.t("web-get-launcher"),
        own = ui.t("web-replay-own"),
        private_js = serde_json::to_string(&ui.t("web-replay-private")).unwrap(),
        line_js = serde_json::to_string(&ui.f("web-replay-line", &[("game", "%game".into()), ("version", "%version".into()), ("minutes", "%minutes".into())]))
            .unwrap(),
        won_js = serde_json::to_string(&ui.f("web-replay-won", &[("who", "%who".into())])).unwrap(),
    );
    page(&state, ui, &format!("{} · {}", ui.t("web-replay-title"), state.cfg.name), &ui.t("web-replay-description"), &body)
}

pub fn not_found(state: &AppState, ui: Ui) -> Response {
    let body = format!(r#"<section><h1>{}</h1><p class="muted">{}</p></section>"#, ui.t("web-not-found"), ui.t("web-not-found-text"));
    (StatusCode::NOT_FOUND, page(state, ui, &ui.t("web-not-found"), "", &body)).into_response()
}

pub async fn fallback(State(state): State<AppState>, ui: Ui) -> Response {
    not_found(&state, ui)
}

/// `/art/<id>.jpg` from `games_dir/art/` or the catalog.
pub async fn art_file(State(state): State<AppState>, Path(file): Path<String>) -> Result<Response, ApiError> {
    let ok = file.ends_with(".jpg") && file.len() < 64 && file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') && !file.contains("..");
    if !ok {
        return Err(ApiError::not_found("no such file"));
    }
    // Art of a beta game is not there without the key.
    if !crate::access::visible(&state, file.trim_end_matches(".jpg")) {
        return Err(ApiError::not_found("no such file"));
    }
    let path = art_path(&state, &file).ok_or_else(|| ApiError::not_found("no such file"))?;
    let bytes = tokio::fs::read(path).await.map_err(|_| ApiError::not_found("no such file"))?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=86400")], bytes).into_response())
}

pub async fn static_file(Path(file): Path<String>) -> Result<Response, ApiError> {
    let (ct, body) = match file.as_str() {
        "style.css" => ("text/css; charset=utf-8", CSS),
        "logo.svg" => ("image/svg+xml", LOGO),
        _ => return Err(ApiError::not_found("no such file")),
    };
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "public, max-age=3600")], body).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping() {
        assert_eq!(esc(r#"<a href="x">'&'</a>"#), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
    }

    #[test]
    fn markdown() {
        let h = md("## Changes\n- **New:** `x` <b>\n- see [docs](https://e.org)\n\nDone.");
        assert_eq!(h, "<h4>Changes</h4><ul><li><b>New:</b> <code>x</code> &lt;b&gt;</li><li>see <a href=\"https://e.org\">docs</a></li></ul><p>Done.</p>");
        assert!(!md("[x](javascript:alert(1))").contains("<a"));
    }

    #[test]
    fn dates() {
        assert_eq!(unix_date(1_792_152_000), "2026-10-16");
        assert_eq!(when("2026-12-24T16:44:09Z"), r#"<time class="local" datetime="2026-12-24T16:44:09Z">2026-12-24 16:44 UTC</time>"#);
        assert_eq!(when("2026-12-24"), "2026-12-24");
        assert_eq!(stats(&[(12, "games".into()), (0, "open rooms".into()), (3, "mods".into())]), "<div><b>12</b>games</div><div><b>3</b>mods</div>");
        assert_eq!(format_ms(83_456), "1:23.456");
    }
}
