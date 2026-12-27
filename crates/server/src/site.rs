//! Website pages about Warpzone games rather than about one game: what makes
//! a Warpzone game (the recommended features, with the same icons the launcher draws),
//! the brief for AI agents, `/llms.txt`, the built-in `/legal` page, and the
//! feature icons used on game cards and pages. The texts come from `docs/` at
//! build time, so the website and the repository never disagree.

use crate::locale::{Arg, Ui};
use crate::state::AppState;
use crate::web::{esc, page};
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use std::fmt::Write;
use std::sync::LazyLock;
use warpzone_protocol::descriptor::GameDescriptor;
use warpzone_protocol::features::{BASELINE, Line, Status, localized};

static WARPZONE_GAME_MD: LazyLock<String> = LazyLock::new(|| public_view(include_str!("../../../docs/warpzone-game.md")));
static FOR_AI_AGENTS_MD: LazyLock<String> = LazyLock::new(|| public_view(include_str!("../../../docs/for-ai-agents.md")));

/// A doc as the public repository has it (`scripts/export-public.sh`): the
/// passages between `<!-- public:omit -->` and `<!-- /public:omit -->` go, an
/// HTML comment opened by a line `<!-- public:only` opens up. The website is
/// public, so it never shows the markers or what they hide.
fn public_view(md: &str) -> String {
    let (mut out, mut omit, mut only) = (Vec::new(), false, false);
    for l in md.split('\n') {
        match l.trim() {
            "<!-- public:omit -->" if !only => omit = true,
            "<!-- /public:omit -->" => omit = false,
            "<!-- public:only" if !omit => only = true,
            "-->" if only => only = false,
            _ if !omit => out.push(l),
            _ => {}
        }
    }
    out.join("\n")
}

/// The website's own pages for docs it renders; other docs link to GitHub.
const PAGES: &[(&str, &str)] = &[("warpzone-game.md", "/warpzone-game"), ("for-ai-agents.md", "/for-ai-agents")];

// ---------------------------------------------------------------- icons

/// SVG body (20×20, stroked) for a baseline feature.
fn icon_body(key: &str) -> &'static str {
    match key {
        "singleplayer" => r#"<circle cx="10" cy="6.5" r="3"/><path d="M4 17c0-3.5 2.7-5.5 6-5.5s6 2 6 5.5"/>"#,
        "bots" => {
            r#"<rect x="4" y="6.5" width="12" height="9.5" rx="2.5"/><circle class="dot" cx="8" cy="11" r="1.2"/><circle class="dot" cx="12" cy="11" r="1.2"/><path d="M10 6.5V3.5M8.5 3.5h3"/>"#
        }
        "local_players" => {
            r#"<path d="M6 6.5h8a4 4 0 0 1 3.9 4.8l-.6 3a2 2 0 0 1-3.4 1L12.5 14h-5l-1.4 1.3a2 2 0 0 1-3.4-1l-.6-3A4 4 0 0 1 6 6.5z"/><path d="M6.5 9.3v2.6M5.2 10.6h2.6"/><circle class="dot" cx="13.6" cy="10.6" r="1"/>"#
        }
        "local_modes" => r#"<rect x="2.5" y="3.5" width="15" height="11" rx="1.5"/><path d="M10 3.5v11M2.5 9h15M7 17.5h6"/>"#,
        "online_players" => r#"<circle cx="10" cy="10" r="7"/><ellipse cx="10" cy="10" rx="3" ry="7"/><path d="M3 10h14"/>"#,
        "online_native" => {
            r#"<circle cx="10" cy="4.5" r="2"/><circle cx="4.5" cy="15" r="2"/><circle cx="15.5" cy="15" r="2"/><path d="M9 6.3l-3.5 6.9M11 6.3l3.5 6.9M6.5 15h7"/>"#
        }
        "online_direct" => r#"<rect x="2" y="2.5" width="8" height="6" rx="1"/><rect x="10" y="11.5" width="8" height="6" rx="1"/><path d="M6 8.5v6h4"/>"#,
        "archon" => {
            r#"<path d="M10 2.5L16 5v5c0 3.6-2.6 6.3-6 7.5-3.4-1.2-6-3.9-6-7.5V5z"/><circle cx="8" cy="8.8" r="1.4"/><circle cx="12" cy="8.8" r="1.4"/><path d="M6.6 13.2c.5-1.3 1.8-2 3.4-2s2.9.7 3.4 2"/>"#
        }
        "view_toggle" => {
            r#"<rect x="2.5" y="3" width="9" height="7" rx="1.2"/><rect x="8.5" y="10" width="9" height="7" rx="1.2"/><path d="M14 3.5h1.5a2 2 0 0 1 2 2V7M6 16.5H4.5a2 2 0 0 1-2-2V13"/>"#
        }
        "resilient" => r#"<circle cx="10" cy="10" r="7"/><path d="M8 7v6M12 7v6"/>"#,
        "ladder" => {
            r#"<path d="M6 3h8v4.5a4 4 0 0 1-8 0z"/><path d="M6 4.5H3.5a2.5 2.5 0 0 0 3 3.6M14 4.5h2.5a2.5 2.5 0 0 1-3 3.6M10 11.5v3M7 17h6M8.5 14.5h3"/>"#
        }
        "leaderboards" => r#"<path d="M3 17v-6h4.5v6M7.5 17V5.5h5V17M12.5 17v-4H17v4M2.5 17h15"/>"#,
        "input" => r#"<rect x="2.5" y="5.5" width="15" height="9" rx="1.5"/><path d="M5.5 8.5h1M9.5 8.5h1M13.5 8.5h1M6.5 11.5h7"/>"#,
        "glyphs" => r#"<circle cx="10" cy="10" r="7"/><path d="M7.3 13.5L10 6.5l2.7 7M8.3 11h3.4"/>"#,
        "accounts_per_seat" => {
            r#"<rect x="2.5" y="4.5" width="15" height="11" rx="1.5"/><circle cx="7" cy="9" r="1.8"/><path d="M4.5 13.3c.4-1.3 1.3-2 2.5-2s2.1.7 2.5 2M11.5 8.5h3.5M11.5 11.5h3.5"/>"#
        }
        "sync" => r#"<path d="M6 15.5h8.5a3.5 3.5 0 0 0 .4-7 5 5 0 0 0-9.7 1.3A2.9 2.9 0 0 0 6 15.5z"/><path d="M10 13.5v-4M8.3 11.2L10 9.5l1.7 1.7"/>"#,
        "offline" => {
            r#"<path d="M10 2.5c.8 0 1.3.8 1.3 1.8v3.6l5.7 3.3v1.6l-5.7-1.8v3.3l1.8 1.4v1.3L10 16.2 6.9 17v-1.3l1.8-1.4V11l-5.7 1.8v-1.6l5.7-3.3V4.3c0-1 .5-1.8 1.3-1.8z"/>"#
        }
        "coop_campaign" => r#"<path d="M4.5 17.5V3M4.5 3.5h10.5l-2.2 3 2.2 3H4.5"/>"#,
        "bot_training" => r#"<path d="M3 16.5h14M4 13l4-4 3 3 5-6M13 6h3v3"/>"#,
        "mods" => r#"<path d="M4 7h3a2 2 0 1 1 4 0h3v3a2 2 0 1 1 0 4v3H4z"/>"#,
        "warp" => r#"<path d="M11.5 2.5L4.5 11h5l-1 6.5L15.5 9h-5z"/>"#,
        "common_settings" => {
            r#"<path d="M4 5h12M4 10h12M4 15h12"/><circle class="dot" cx="7" cy="5" r="1.7"/><circle class="dot" cx="13" cy="10" r="1.7"/><circle class="dot" cx="9" cy="15" r="1.7"/>"#
        }
        "platforms_equal" => {
            r#"<rect x="2.5" y="4" width="11" height="8" rx="1"/><path d="M6 15.5h4M8 12v3.5"/><rect x="14.5" y="7" width="3.5" height="8.5" rx="1"/>"#
        }
        "achievements" => r#"<path d="M10 2.5l2.2 4.6 5 .7-3.6 3.5.9 5L10 13.9l-4.5 2.4.9-5L2.8 7.8l5-.7z"/>"#,
        "friends" => {
            r#"<circle cx="7.5" cy="7" r="2.6"/><circle cx="13.8" cy="8" r="2.1"/><path d="M2.5 16c0-2.9 2.2-4.6 5-4.6s5 1.7 5 4.6M14 11.7c2.2 0 3.7 1.4 3.7 3.5"/>"#
        }
        "spectators" => r#"<path d="M2 10s3-5.5 8-5.5 8 5.5 8 5.5-3 5.5-8 5.5S2 10 2 10z"/><circle cx="10" cy="10" r="2.4"/>"#,
        "replays" => r#"<rect x="2.5" y="4" width="15" height="12" rx="1.5"/><path d="M8.2 7.3v5.4l4.6-2.7z"/>"#,
        "replay_resume" => {
            r#"<circle cx="5" cy="4.5" r="1.8"/><circle cx="5" cy="15.5" r="1.8"/><circle cx="15" cy="8" r="1.8"/><path d="M5 6.3v7.4M5 11c0-2.5 2-3 4-3h4.2"/>"#
        }
        "translations" => r#"<path d="M3 5h8M7 3v2M9.5 5c-.6 3-2.8 5.5-5.5 6.8M5 7.5c.8 1.8 2.6 3.4 4.5 4.3M10.5 17l3-7 3 7M11.5 15h4"/>"#,
        _ => r#"<circle cx="10" cy="10" r="7"/>"#,
    }
}

/// One feature icon; `struck` adds the slash that marks it unsupported.
pub fn icon(key: &str, struck: bool) -> String {
    format!(
        r#"<svg class="fi" viewBox="0 0 20 20" aria-hidden="true">{}{}</svg>"#,
        icon_body(key),
        if struck { r#"<path class="slash" d="M3 17L17 3"/>"# } else { "" }
    )
}

fn tip(ui: Ui, l: &Line) -> String {
    let mut t = format!("{}: ", localized(l.feature.key, ui.lang).0);
    t += &ui.t(match l.status {
        Status::Yes => "web-tip-yes",
        Status::Partial => "web-tip-partly",
        Status::No => "web-tip-no",
        Status::NotApplicable => "web-tip-na",
    });
    if !l.detail.is_empty() {
        let _ = write!(t, " ({})", l.detail_in(ui.lang));
    }
    if let Some(r) = &l.reason {
        let _ = write!(t, " — {r}");
    }
    t
}

/// The icons for everything the game marks unsupported, for the card's art.
pub fn card_badges(ui: Ui, g: &GameDescriptor) -> String {
    let lines: Vec<Line> = g.checklist().into_iter().filter(|l| l.status == Status::No).collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut s = format!(r#"<a class="nofeat" href="/warpzone-game#features" aria-label="{}">"#, esc(&ui.t("web-badges-label")));
    for l in &lines {
        let _ = write!(s, r#"<span title="{}">{}</span>"#, esc(&tip(ui, l)), icon(l.feature.key, true));
    }
    s + "</a>"
}

/// What a visitor asks about a game, in this order, named in players' words
/// (`web-chip-<key>`) on its page; the rest is only in the whole list.
pub(crate) const ASKED: &[&str] = &[
    "singleplayer",
    "bots",
    "local_players",
    "local_modes",
    "online_players",
    "coop_campaign",
    "archon",
    "resilient",
    "input",
    "ladder",
    "leaderboards",
    "achievements",
    "mods",
    "replays",
    "spectators",
    "sync",
    "offline",
    "translations",
];

/// One feature in players' words: "Up to 12 on one screen", "Controls:
/// keyboard, controller". `None` where it needs a number the line lacks.
fn chip_text(ui: Ui, l: &Line) -> Option<String> {
    let key = format!("web-chip-{}", l.feature.key);
    match l.feature.key {
        "local_players" | "online_players" => {
            let n: f64 = l.detail.strip_prefix("up to ")?.parse().ok()?;
            Some(ui.f(&key, &[("n", Arg::Number(n))]))
        }
        "input" | "local_modes" | "sync" if !l.detail.is_empty() => Some(format!("{}: {}", ui.t(&key), l.detail_in(ui.lang))),
        "translations" if !l.detail.is_empty() => Some(format!("{}: {}", ui.t(&key), l.detail.to_uppercase())),
        _ => Some(ui.t(&key)),
    }
}

/// The few things a visitor asks, at a glance: what the game has as short
/// words with their icon, what it has in part and what not yet in one line
/// each; what does not apply or is not stated is left out. The sentence
/// behind each shows on hover and on a tap (2026-12-24: the whole grid was
/// too much).
fn summary(ui: Ui, lines: &[Line]) -> String {
    let asked = |st: Status| ASKED.iter().filter_map(move |k| lines.iter().find(|l| l.feature.key == *k && l.status == st));
    let mut s = String::from(r#"<div class="chips">"#);
    for l in asked(Status::Yes) {
        let Some(t) = chip_text(ui, l) else { continue };
        let _ = write!(
            s,
            r#"<span class="chip" tabindex="0" aria-description="{about}" data-about="{about}">{icon}{t}</span>"#,
            about = esc(localized(l.feature.key, ui.lang).1),
            icon = icon(l.feature.key, false),
            t = esc(&t)
        );
    }
    s.push_str("</div>");
    let named = |st: Status| {
        asked(st)
            .map(|l| {
                let t = chip_text(ui, l).filter(|_| st == Status::Partial).unwrap_or_else(|| localized(l.feature.key, ui.lang).0.to_string());
                format!(r#"<span title="{}">{}</span>"#, esc(&tip(ui, l)), esc(&t))
            })
            .collect::<Vec<_>>()
    };
    for (st, key) in [(Status::Partial, "web-chips-partly"), (Status::No, "web-chips-not-yet")] {
        let n = named(st);
        if !n.is_empty() {
            let _ = write!(s, r#"<p class="chipline"><b>{}</b> {}</p>"#, ui.t(key), n.join(" · "));
        }
    }
    s
}

/// Every baseline feature with the game's verdict, for its page: the
/// summary first, the whole list with reasons behind "All functions".
pub fn game_section(ui: Ui, g: &GameDescriptor) -> String {
    let Some(_) = &g.features else {
        return format!(r#"<section id="features"><h2>{}</h2><p class="sub">{}</p></section>"#, ui.t("web-features"), ui.t("web-features-unstated"));
    };
    let lines = g.checklist();
    let mut s = format!(
        r#"<section id="features"><h2>{}</h2>{}<details class="allfeat"><summary>{}</summary><p class="sub">{}</p><div class="feats">"#,
        ui.t("web-features"),
        summary(ui, &lines),
        ui.t("web-chips-all"),
        ui.t("web-features-sub")
    );
    for f in BASELINE {
        let line = lines.iter().find(|l| l.feature.key == f.key);
        let (class, word) = match line.map(|l| l.status) {
            Some(Status::Yes) => ("yes", ui.t("web-status-yes")),
            Some(Status::Partial) => ("partial", ui.t("web-status-partly")),
            Some(Status::No) => ("no", ui.t("web-status-no")),
            Some(Status::NotApplicable) => ("na", ui.t("web-status-na")),
            None => ("unknown", ui.t("web-status-unstated")),
        };
        let mut note = String::new();
        if let Some(l) = line {
            if !l.detail.is_empty() && l.status != Status::NotApplicable {
                note = l.detail_in(ui.lang);
            }
            if let Some(r) = &l.reason {
                if !note.is_empty() {
                    note.push_str(" — ");
                }
                note.push_str(r);
            }
        }
        let _ = write!(
            s,
            r#"<div class="feat {class}" title="{about}">{icon}<div><b>{label}</b><span class="st">{word}</span>{note}</div></div>"#,
            about = esc(localized(f.key, ui.lang).1),
            icon = icon(f.key, class == "no"),
            label = esc(localized(f.key, ui.lang).0),
            note = if note.is_empty() { String::new() } else { format!(r#"<span class="note">{}</span>"#, esc(&note)) },
        );
    }
    s + "</div></details></section>"
}

/// The baseline as a grid of icons with one sentence each.
fn glance(ui: Ui) -> String {
    let mut s = String::from(r#"<div class="glance">"#);
    for f in BASELINE {
        let (label, about) = localized(f.key, ui.lang);
        let _ = write!(
            s,
            r#"<div class="feat yes" id="f-{key}">{icon}<div><b>{label}</b><span class="note">{about}</span></div></div>"#,
            key = f.key,
            icon = icon(f.key, false),
            label = esc(label),
            about = esc(about)
        );
    }
    s + "</div>"
}

/// Section of the start page.
pub fn index_section(ui: Ui) -> String {
    format!(
        r#"<section id="warpzone-games"><h2>{title}</h2><p class="sub">{sub}</p>
{grid}
<p class="btns" style="margin-top:16px"><a class="btn" href="/warpzone-game">{title}</a><a class="btn" href="/for-ai-agents">{agents}</a></p></section>"#,
        title = ui.t("web-baseline-title"),
        sub = ui.t("web-baseline-sub"),
        agents = ui.t("web-baseline-agents"),
        grid = glance_compact(ui)
    )
}

fn glance_compact(ui: Ui) -> String {
    let mut s = String::from(r#"<div class="glance compact">"#);
    for f in BASELINE {
        let (label, about) = localized(f.key, ui.lang);
        let _ = write!(
            s,
            r#"<a class="feat yes" href="/warpzone-game#f-{key}" title="{about}">{icon}<b>{label}</b></a>"#,
            key = f.key,
            icon = icon(f.key, false),
            label = esc(label),
            about = esc(about)
        );
    }
    s + "</div>"
}

/// Which game has what: one row per game, one column per feature. `link`:
/// each name links to the game's page.
fn matrix(ui: Ui, games: &[GameDescriptor], link: bool) -> String {
    let mut s = format!(r#"<div class="panel matrix"><table><tr><th>{}</th>"#, ui.t("web-th-game"));
    for f in BASELINE {
        let _ = write!(s, r#"<th title="{}">{}</th>"#, esc(localized(f.key, ui.lang).0), icon(f.key, false));
    }
    s.push_str("</tr>");
    for g in games {
        let lines = g.checklist();
        let plays =
            g.plays.as_ref().map(|p| format!(r#"<br><small class="muted">{}</small>"#, ui.f("web-plays", &[("what", esc(p).into())]))).unwrap_or_default();
        if link {
            let _ = write!(s, r#"<tr><td><a href="/games/{}#features">{}</a>{plays}</td>"#, esc(&g.id), esc(&g.name));
        } else {
            let _ = write!(s, "<tr><td>{}{plays}</td>", esc(&g.name));
        }
        for f in BASELINE {
            let l = lines.iter().find(|l| l.feature.key == f.key);
            let (class, mark) = match l.map(|l| l.status) {
                Some(s) => (status_class(s), mark(s)),
                None => ("unknown", "?"),
            };
            let t = l.map(|l| tip(ui, l)).unwrap_or_else(|| ui.f("web-tip-unstated", &[("feature", localized(f.key, ui.lang).0.into())]));
            let _ = write!(s, r#"<td class="m {class}" title="{}">{mark}</td>"#, esc(&t));
        }
        s.push_str("</tr>");
    }
    let _ = write!(
        s,
        r#"</table></div><p class="muted legend">{}</p>"#,
        ui.f(
            "web-matrix-legend",
            &[
                ("yes", Arg::from(format!(r#"<span class="yes">{}</span>"#, mark(Status::Yes)))),
                ("partly", Arg::from(format!(r#"<span class="partial">{}</span>"#, mark(Status::Partial)))),
                ("no", Arg::from(format!(r#"<span class="no">{}</span>"#, mark(Status::No)))),
                ("na", Arg::from(format!(r#"<span class="na">{}</span>"#, mark(Status::NotApplicable)))),
            ]
        )
    );
    s
}

fn status_class(s: Status) -> &'static str {
    match s {
        Status::Yes => "yes",
        Status::Partial => "partial",
        Status::No => "no",
        Status::NotApplicable => "na",
    }
}

/// The matrix's marks, drawn (text glyphs like ◐ come out in odd sizes).
fn mark(s: Status) -> &'static str {
    match s {
        Status::Yes => r#"<svg class="mk" viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.5"/></svg>"#,
        Status::Partial => {
            r#"<svg class="mk" viewBox="0 0 12 12"><circle cx="6" cy="6" r="4" fill="none" stroke-width="1.5"/><path d="M6 1.5a4.5 4.5 0 0 1 0 9z"/></svg>"#
        }
        Status::No => {
            r#"<svg class="mk" viewBox="0 0 12 12"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" fill="none" stroke-width="1.8" stroke-linecap="round"/></svg>"#
        }
        Status::NotApplicable => r#"<svg class="mk" viewBox="0 0 12 12"><path d="M3 6h6" fill="none" stroke-width="1.6" stroke-linecap="round"/></svg>"#,
    }
}

// ---------------------------------------------------------------- pages

/// What the public start page offers, in order: (title key, text key).
const OFFERS: &[(&str, &str)] = &[
    ("web-pub-o-rooms", "web-pub-o-rooms-text"),
    ("web-pub-o-net", "web-pub-o-net-text"),
    ("web-pub-o-ranked", "web-pub-o-ranked-text"),
    ("web-pub-o-accounts", "web-pub-o-accounts-text"),
    ("web-pub-o-sync", "web-pub-o-sync-text"),
    ("web-pub-o-replays", "web-pub-o-replays-text"),
    ("web-pub-o-mods", "web-pub-o-mods-text"),
    ("web-pub-o-launcher", "web-pub-o-launcher-text"),
];

/// `/` for visitors who have not signed in (2026-12-21): Warpzone as a
/// library, what it offers, the recommended features and which listed game
/// implements which. Only names and features: no downloads, rooms or game
/// pages, which stay behind the sign-in.
pub fn public_index(state: &AppState, ui: Ui) -> Response {
    state.reload_games();
    let mut games: Vec<GameDescriptor> =
        state.games.read().unwrap().by_id.values().filter(|g| !g.hidden && crate::access::is_public(state, &g.id)).cloned().collect();
    games.sort_by_key(|g| g.name.to_lowercase());
    let mut offers = String::from(r#"<div class="offers">"#);
    for (title, text) in OFFERS {
        let _ = write!(offers, r#"<div class="panel"><h3>{}</h3><p>{}</p></div>"#, ui.t(title), ui.t(text));
    }
    offers.push_str("</div>");
    let table = if games.is_empty() { format!(r#"<p class="muted">{}</p>"#, ui.t("web-pub-games-none")) } else { matrix(ui, &games, false) };
    let body = format!(
        r##"<div class="hero">
  <div>
    <h1>{hero_1}<br><span class="grad">{hero_2}</span></h1>
    <p class="lead">{lead}</p>
    <div class="btns"><a class="btn primary" href="#offers">{nav_offers}</a><a class="btn" href="#games">{nav_games}</a></div>
  </div>
  <div class="art"><img src="/static/logo.svg" alt=""></div>
</div>
<section id="offers"><h2>{nav_offers}</h2><p class="sub">{offers_sub}</p>{offers}</section>
<section id="features"><h2>{nav_features}</h2><p class="sub">{features_sub}</p>{glance}</section>
<section id="games"><h2>{nav_games}</h2><p class="sub">{games_sub}</p>{table}</section>"##,
        hero_1 = ui.t("web-pub-hero-1"),
        hero_2 = ui.t("web-pub-hero-2"),
        lead = ui.t("web-pub-lead"),
        nav_offers = ui.t("web-pub-nav-offers"),
        nav_features = ui.t("web-pub-nav-features"),
        nav_games = ui.t("web-nav-games"),
        offers_sub = ui.t("web-pub-offers-sub"),
        features_sub = ui.t("web-pub-features-sub"),
        games_sub = ui.t("web-pub-games-sub"),
        glance = glance(ui),
    );
    page(state, ui, &state.cfg.name, &ui.t("web-pub-description"), &body)
}

/// `/warpzone-game`: the recommended features.
pub async fn warpzone_game(State(state): State<AppState>, ui: Ui) -> Response {
    state.reload_games();
    let games = state.listed_games();
    // The developer checklist at the end is replaced by the icon grid and the matrix.
    let doc = WARPZONE_GAME_MD.split("\n## The checklist").next().unwrap_or(&WARPZONE_GAME_MD);
    let (intro, rest) = doc.split_once("\n---\n").unwrap_or((doc, ""));
    let link = doc_links(&state.cfg.source_url);
    let body = format!(
        r#"{note}<article class="doc" lang="en">{intro}</article>
<section id="features"><h2>{glance_title}</h2><p class="sub">{glance_sub}</p>{glance}</section>
<section id="games"><h2>{which}</h2>{matrix}</section>
<article class="doc" lang="en">{rest}</article>
<p class="muted">{developers}</p>"#,
        note = english_note(ui),
        intro = markdown(intro, &link),
        rest = markdown(rest, &link),
        glance = glance(ui),
        matrix = matrix(ui, &games, true),
        glance_title = ui.t("web-glance"),
        glance_sub = ui.f("web-glance-sub", &[("name", esc(&state.cfg.name).into())]),
        which = ui.t("web-which"),
        developers = ui.f("web-developers", &[("src", esc(&state.cfg.source_url).into())]),
    );
    page(&state, ui, &format!("{} · {}", ui.t("web-baseline-title"), state.cfg.name), &ui.t("web-baseline-description"), &body)
}

/// The long documents stay English, and say so in the reader's language.
fn english_note(ui: Ui) -> String {
    if ui.lang == "en" { String::new() } else { format!(r#"<p class="notice">{}</p>"#, ui.t("web-english-only")) }
}

/// `/for-ai-agents`: what to do when asked to "turn <game> into a warpzone.gg game".
pub async fn for_ai_agents(State(state): State<AppState>, ui: Ui) -> Response {
    let link = doc_links(&state.cfg.source_url);
    let body = format!(
        r#"{}<article class="doc" lang="en">{}</article><p class="muted">{}</p>"#,
        english_note(ui),
        markdown(&FOR_AI_AGENTS_MD, &link),
        ui.t("web-agents-formats")
    );
    page(&state, ui, &format!("{} · {}", ui.t("web-for-agents"), state.cfg.name), &ui.t("web-agents-description"), &body)
}

pub async fn for_ai_agents_md() -> Response {
    ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=3600")], FOR_AI_AGENTS_MD.as_str()).into_response()
}

// `/legal`: what the service stores, who sees it and how to delete it. It must stay
// true of what the server does, so a change to what is stored belongs in
// `crates/server/i18n/legal-*.md` too; `docs/players.md` and `docs/security.md` say
// the same at more length.

/// `/legal`, for instances without a page of their own (`legal_url`).
pub async fn legal(State(state): State<AppState>, ui: Ui) -> Response {
    let contact = match &state.cfg.legal_email {
        Some(m) => format!(r#"<p>{}</p>"#, ui.f("web-legal-contact", &[("link", format!(r#"<a href="mailto:{0}">{0}</a>"#, esc(m)).into())])),
        None => format!(r#"<p class="muted">{}</p>"#, ui.t("web-legal-no-contact")),
    };
    let link = doc_links(&state.cfg.source_url);
    let title = ui.t("web-legal");
    let body = format!(r#"<article class="doc"><h1>{title}</h1>{contact}{}</article>"#, markdown(ui.legal(), &link));
    page(&state, ui, &format!("{title} · {}", state.cfg.name), &ui.t("web-legal-description"), &body)
}

/// `/beta` (2026-12-21): the beta key for this browser. The page checks the key
/// with `GET /api/v1/info` (`beta` in the answer) before it keeps it in the
/// cookie `wz_beta` (`crate::access`), so a wrong one says so at once.
pub async fn beta_page(State(state): State<AppState>, ui: Ui) -> Response {
    let on = state.cfg.public_games.is_some() && crate::access::beta();
    let body = format!(
        r#"<section class="beta"><h1>{title}</h1><p class="sub">{text}</p>
<div class="panel">{form}</div></section>
<script>
const next = (() => {{ const n = new URLSearchParams(location.search).get("next") || "/"; return n.startsWith("/") && !n.startsWith("//") ? n : "/"; }})();
const f = document.getElementById("beta-form");
if (f) f.addEventListener("submit", async (e) => {{
  e.preventDefault();
  const key = document.getElementById("beta-key").value.trim();
  const m = document.getElementById("beta-msg");
  try {{
    const r = await fetch("/api/v1/info", {{ headers: {{ "X-Warpzone-Beta-Key": key }}, cache: "no-store" }});
    const info = await r.json();
    if (info.beta === true) {{
      document.cookie = "{cookie}=" + encodeURIComponent(key) + "; Path=/; Max-Age=31536000; Secure; SameSite=Lax";
      location.replace(next);
      return;
    }}
  }} catch (_) {{}}
  m.textContent = {wrong:?};
}});
const l = document.getElementById("beta-leave");
if (l) l.addEventListener("click", () => {{
  document.cookie = "{cookie}=; Path=/; Max-Age=0; Secure; SameSite=Lax";
  location.replace("/");
}});
</script>"#,
        title = ui.t("web-beta-title"),
        text = ui.t("web-beta-text"),
        cookie = crate::access::COOKIE,
        wrong = ui.t("web-beta-wrong"),
        form = if on {
            format!(r#"<p>{}</p><p><button class="btn" id="beta-leave" type="button">{}</button></p>"#, ui.t("web-beta-on"), ui.t("web-beta-leave"))
        } else {
            format!(
                r#"<form id="beta-form" class="beta-form"><input id="beta-key" type="password" autocomplete="current-password" placeholder="{}" required autofocus> <button class="btn primary">{}</button><p class="bad" id="beta-msg" role="alert"></p></form>"#,
                ui.t("web-beta-placeholder"),
                ui.t("web-beta-submit")
            )
        },
    );
    let mut r = page(&state, ui, &format!("{} · {}", ui.t("web-beta-title"), state.cfg.name), &ui.t("web-beta-text"), &body);
    r.headers_mut().insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store"));
    r
}

/// `/llms.txt` (llmstxt.org): where agents start.
pub async fn llms_txt(State(state): State<AppState>) -> Response {
    let base = &state.cfg.public_url;
    let src = &state.cfg.source_url;
    let mut t = format!(
        "# {name}\n\n> {name} is a library that puts games online: rooms, NAT traversal with a relay, \
ranked ladders, leaderboards, a mod archive and a launcher with auto-updates. Games that need an original \
game's files play from the player's own copy.\n\n\
If someone asked you to **turn a game into a warpzone.gg game**, read {base}/for-ai-agents first \
(Markdown: {base}/for-ai-agents.md). It has the steps and the checklist.\n\n\
## Docs\n\n\
- [For AI agents]({base}/for-ai-agents.md): turning a game into a warpzone.gg game\n\
- [Recommended features]({src}/blob/main/docs/warpzone-game.md): what we recommend a game supports, and what the library does for each\n\
- [Integration guide]({src}/blob/main/docs/integration.md): the library, rooms, ladder, mods, sync, warp mode\n\
- [Game descriptors]({src}/blob/main/docs/descriptors.md): how a game is listed, installed and started, and its `[features]`\n\
- [HTTP API]({src}/blob/main/docs/api.md)\n\
- [Self-hosting]({src}/blob/main/docs/self-hosting.md)\n\n\
## Games\n\n",
        name = state.cfg.name
    );
    state.reload_games();
    for g in state.listed_games() {
        let _ = writeln!(t, "- [{}]({base}/games/{}): {}", g.name, g.id, g.tagline);
    }
    let _ = write!(t, "\n## Optional\n\n- [Source]({src})\n- [Game list as JSON]({base}/api/v1/games)\n");
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=600")], t).into_response()
}

// ---------------------------------------------------------------- markdown

/// Link targets in docs: the pages this website renders itself, other docs on
/// GitHub, absolute http(s) and anchors as they are; anything else is dropped.
fn doc_links(source_url: &str) -> impl Fn(&str) -> Option<String> + '_ {
    move |url: &str| {
        if url.starts_with("https://") || url.starts_with("http://") || url.starts_with('#') {
            return Some(url.to_string());
        }
        if url.contains(':') {
            return None;
        }
        let (path, anchor) = url.split_once('#').map(|(p, a)| (p, format!("#{a}"))).unwrap_or((url, String::new()));
        let file = path.trim_start_matches("./");
        if let Some((_, page)) = PAGES.iter().find(|(f, _)| *f == file) {
            return Some(format!("{page}{anchor}"));
        }
        // Relative to docs/: `design/x.md`, `../games`, `descriptors.md`.
        let target = match file.strip_prefix("../") {
            Some(up) => up.to_string(),
            None => format!("docs/{file}"),
        };
        let kind = if target.ends_with('/') || !target.rsplit('/').next().unwrap_or("").contains('.') { "tree" } else { "blob" };
        Some(format!("{source_url}/{kind}/main/{target}{anchor}"))
    }
}

/// GitHub-style heading anchor.
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else if c == ' ' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

/// Stands in for a finished link while the text around it is formatted. Private
/// use: it cannot come from the docs, and escaping leaves it alone.
const LINK_MARK: char = '\u{E000}';

/// Inline Markdown: [links](url) (whose text may hold code), `code`,
/// **bold** and *italic*. Everything else is escaped. Links are cut out first,
/// so that emphasis may run across one (`**[this](x) one**`).
fn inline(text: &str, link: &dyn Fn(&str) -> Option<String>) -> String {
    let mut plain = String::new();
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('[') {
        let Some(j) = rest[i..].find("](") else { break };
        let Some(k) = rest[i + j..].find(')') else { break };
        let label = &rest[i + 1..i + j];
        let url = &rest[i + j + 2..i + j + k];
        plain.push_str(&rest[..i]);
        match link(url) {
            Some(u) => {
                links.push(format!(r#"<a href="{}">{}</a>"#, esc(&u), spans(label)));
                plain.push(LINK_MARK);
            }
            None => plain.push_str(label),
        }
        rest = &rest[i + j + k + 1..];
    }
    plain.push_str(rest);
    let mut out = String::new();
    let mut links = links.iter();
    for (n, part) in spans(&plain).split(LINK_MARK).enumerate() {
        if n > 0 {
            out.push_str(links.next().map_or("", String::as_str));
        }
        out.push_str(part);
    }
    out
}

/// `code`, then bold and italic outside of it.
fn spans(text: &str) -> String {
    let mut out = String::new();
    let ticks = text.matches('`').count();
    for (i, part) in text.split('`').enumerate() {
        // An unmatched trailing backtick is literal.
        if i % 2 == 1 && i < ticks {
            let _ = write!(out, "<code>{}</code>", esc(part));
        } else {
            if i % 2 == 1 {
                out.push('`');
            }
            out.push_str(&emphasis(&esc(part)));
        }
    }
    out
}

fn emphasis(s: &str) -> String {
    let mut out = String::new();
    let parts: Vec<&str> = s.split("**").collect();
    for (i, p) in parts.iter().enumerate() {
        if i % 2 == 1 && i + 1 < parts.len() {
            let _ = write!(out, "<b>{}</b>", italic(p));
        } else {
            if i % 2 == 1 {
                out.push_str("**");
            }
            out.push_str(&italic(p));
        }
    }
    out
}

fn italic(s: &str) -> String {
    let parts: Vec<&str> = s.split('*').collect();
    if parts.len() < 3 {
        return s.to_string();
    }
    let mut out = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i % 2 == 1 && i + 1 < parts.len() && !p.is_empty() && !p.starts_with(' ') {
            let _ = write!(out, "<i>{p}</i>");
        } else {
            if i % 2 == 1 {
                out.push('*');
            }
            out.push_str(p);
        }
    }
    out
}

fn list_marker(t: &str) -> Option<(&'static str, &str)> {
    if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
        return Some(("ul", r));
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && t[digits..].starts_with(". ") {
        return Some(("ol", &t[digits + 2..]));
    }
    None
}

/// The Markdown our docs use: headings (with anchors), paragraphs, nested
/// lists, task lists, fenced code, tables, rules and the inline forms above.
/// Everything is escaped; links go through `link`.
pub fn markdown(src: &str, link: &dyn Fn(&str) -> Option<String>) -> String {
    struct Out<'a> {
        html: String,
        /// Raw text of the paragraph or list item being collected; inline
        /// markup may span its lines.
        text: Vec<&'a str>,
        /// Open lists: (tag, indent of their items).
        lists: Vec<(&'static str, usize)>,
    }
    impl Out<'_> {
        fn flush(&mut self, link: &dyn Fn(&str) -> Option<String>) {
            if self.text.is_empty() {
                return;
            }
            let t = inline(&self.text.join(" "), link);
            self.text.clear();
            if self.lists.is_empty() {
                let _ = write!(self.html, "<p>{t}</p>");
            } else {
                self.html.push_str(&t);
            }
        }
        fn close(&mut self, to: usize, link: &dyn Fn(&str) -> Option<String>) {
            self.flush(link);
            while self.lists.len() > to {
                let (tag, _) = self.lists.pop().unwrap();
                let _ = write!(self.html, "</li></{tag}>");
            }
        }
    }
    let mut o = Out { html: String::new(), text: Vec::new(), lists: Vec::new() };
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let t = line.trim_start();
        let indent = line.len() - t.len();
        if t.starts_with("```") {
            if indent == 0 {
                o.close(0, link);
            } else {
                o.flush(link);
            }
            let mut code = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i].get(indent..).unwrap_or(lines[i].trim_start()));
                i += 1;
            }
            i += 1;
            let _ = write!(o.html, "<pre><code>{}</code></pre>", esc(&code.join("\n")));
            continue;
        }
        if t.is_empty() {
            // Ends a paragraph; a list goes on if an item or its continuation follows.
            if o.lists.is_empty() {
                o.flush(link);
            }
            continue;
        }
        if indent == 0 && t.starts_with('#') {
            o.close(0, link);
            let level = t.bytes().take_while(|b| *b == b'#').count().min(6);
            let text = t[level..].trim();
            let _ = write!(o.html, r#"<h{level} id="{}">{}</h{level}>"#, slug(&text.replace('`', "")), inline(text, link));
            continue;
        }
        if indent == 0 && (t == "---" || t == "***") {
            o.close(0, link);
            o.html.push_str("<hr>");
            continue;
        }
        if indent == 0 && t.starts_with('|') {
            o.close(0, link);
            let mut rows = vec![t];
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(lines[i].trim());
                i += 1;
            }
            o.html.push_str(r#"<div class="panel tablewrap"><table>"#);
            for (n, r) in rows.iter().enumerate() {
                if n == 1 && r.chars().all(|c| "|-: ".contains(c)) {
                    continue;
                }
                let tag = if n == 0 { "th" } else { "td" };
                o.html.push_str("<tr>");
                for c in r.trim().trim_matches('|').split('|') {
                    let _ = write!(o.html, "<{tag}>{}</{tag}>", inline(c.trim(), link));
                }
                o.html.push_str("</tr>");
            }
            o.html.push_str("</table></div>");
            continue;
        }
        if let Some((tag, text)) = list_marker(t) {
            o.flush(link);
            while o.lists.last().is_some_and(|(_, ind)| *ind > indent) {
                let to = o.lists.len() - 1;
                o.close(to, link);
            }
            match o.lists.last() {
                Some((open, ind)) if *ind == indent && *open == tag => o.html.push_str("</li>"),
                Some((_, ind)) if *ind == indent => {
                    let to = o.lists.len() - 1;
                    o.close(to, link);
                    let _ = write!(o.html, "<{tag}>");
                    o.lists.push((tag, indent));
                }
                _ => {
                    let _ = write!(o.html, "<{tag}>");
                    o.lists.push((tag, indent));
                }
            }
            let (class, text) = match text.strip_prefix("[ ] ").map(|r| (false, r)).or_else(|| text.strip_prefix("[x] ").map(|r| (true, r))) {
                Some((done, r)) => (format!(r#" class="task"><input type="checkbox" disabled{}"#, if done { " checked" } else { "" }), r),
                None => (String::new(), text),
            };
            let _ = write!(o.html, "<li{class}>");
            o.text.push(text);
            continue;
        }
        if !o.lists.is_empty() && indent > 0 {
            o.text.push(t);
            continue;
        }
        if !o.lists.is_empty() {
            o.close(0, link);
        }
        o.text.push(t);
    }
    o.close(0, link);
    o.html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(s: &str) -> String {
        markdown(s, &doc_links("https://github.com/o/r"))
    }

    #[test]
    fn markdown_blocks() {
        let h = md(
            "# Title `x`\n\nOne\ntwo.\n\n## Sub head\n\n- a\n- b\n  more\n  * nested\n- c\n\n1. **one**\n2. two\n\n- [ ] todo\n- [x] done\n\n```sh\na <b>\n```\n\n---\n| A | B |\n|---|---|\n| `x` | y |\n",
        );
        assert!(h.starts_with(r#"<h1 id="title-x">Title <code>x</code></h1><p>One two.</p><h2 id="sub-head">Sub head</h2>"#), "{h}");
        assert!(h.contains("<ul><li>a</li><li>b more<ul><li>nested</li></ul></li><li>c</li></ul>"), "{h}");
        assert!(h.contains("<ol><li><b>one</b></li><li>two</li></ol>"), "{h}");
        assert!(
            h.contains(r#"<li class="task"><input type="checkbox" disabled>todo</li><li class="task"><input type="checkbox" disabled checked>done</li>"#),
            "{h}"
        );
        assert!(h.contains("<pre><code>a &lt;b&gt;</code></pre><hr>"), "{h}");
        assert!(h.contains("<tr><th>A</th><th>B</th></tr><tr><td><code>x</code></td><td>y</td></tr>"), "{h}");
    }

    #[test]
    fn markdown_inline_and_links() {
        assert_eq!(md("*it* and **b** and `**not**`"), "<p><i>it</i> and <b>b</b> and <code>**not**</code></p>");
        assert_eq!(
            md("[a](for-ai-agents.md) [b](descriptors.md#features) [c](../games)"),
            r##"<p><a href="/for-ai-agents">a</a> <a href="https://github.com/o/r/blob/main/docs/descriptors.md#features">b</a> <a href="https://github.com/o/r/tree/main/games">c</a></p>"##
        );
        assert_eq!(md("[x](javascript:alert(1)) <script>"), "<p>x) &lt;script&gt;</p>");
        assert_eq!(md("[w](https://warpzone.gg)"), r#"<p><a href="https://warpzone.gg">w</a></p>"#);
        assert_eq!(
            md("**[a](#x) is bold.** And *[b](#y) too*, [`c`](#z)."),
            r##"<p><b><a href="#x">a</a> is bold.</b> And <i><a href="#y">b</a> too</i>, <a href="#z"><code>c</code></a>.</p>"##
        );
    }

    #[test]
    fn the_legal_page_renders_and_names_nobody() {
        let h = md(crate::locale::ENGLISH.legal());
        assert!(h.contains(r#"id="how-to-delete-it""#) && h.contains("<table>"), "{h}");
        assert!(!h.contains("**") && !h.contains("]("), "unrendered Markdown left: {h}");
        assert!(h.contains("personal project") && h.contains("180 days"));
    }

    #[test]
    fn the_shipped_docs_render() {
        let a = md(&FOR_AI_AGENTS_MD);
        assert!(a.contains("<h1") && a.contains("<ol>") && a.contains(r#"class="task""#), "{a}");
        assert!(!a.contains("](") && !a.contains("**"), "unrendered Markdown left: {a}");
        let w = md(&WARPZONE_GAME_MD);
        assert!(w.contains(r#"href="/for-ai-agents""#) && w.contains(r#"id="local-multiplayer--12-controllers""#), "{w}");
        assert!(!w.contains("**"), "{w}");
        for h in [a, w] {
            assert!(!h.contains("public:") && !h.contains("&lt;!--"), "an export marker on the website: {h}");
        }
    }

    #[test]
    fn docs_show_their_public_view() {
        let src = "a\n<!-- public:omit -->\nprivate\n<!-- /public:omit -->\nb\n<!-- public:only\npublic\n-->\nc";
        assert_eq!(public_view(src), "a\nb\npublic\nc");
    }

    #[test]
    fn every_feature_has_its_own_icon() {
        let mut seen = std::collections::HashSet::new();
        for f in BASELINE {
            assert!(seen.insert(icon_body(f.key)), "{} shares an icon", f.key);
        }
    }

    #[test]
    fn card_badges_only_for_unsupported() {
        let g: GameDescriptor = toml::from_str(
            "id = \"g\"\nname = \"G\"\ntagline = \"t\"\n[features]\nwarp = false\nmods = true\nladder = \"n/a\"\nunsupported_reason = { warp = \"soon <3\" }\n[provenance]\nmethod = \"observation\"\nurl = \"https://example.org/demo/PROVENANCE.md\"\nlicence = \"MIT\"\n",
        )
        .unwrap();
        let en = crate::locale::ENGLISH;
        let b = card_badges(en, &g);
        assert_eq!(b.matches("<svg").count(), 1);
        assert!(b.contains("Warp mode: not supported yet — soon &lt;3"), "{b}");
        let page = game_section(en, &g);
        assert!(
            page.contains(r#"class="feat no""#) && page.contains(r#"class="feat yes""#) && page.contains(r#"class="feat na""#) && page.contains("Not stated")
        );
        let none: GameDescriptor = toml::from_str("id = \"g\"\nname = \"G\"\ntagline = \"t\"\n[provenance]\nmethod = \"observation\"\nurl = \"https://example.org/demo/PROVENANCE.md\"\nlicence = \"MIT\"\n").unwrap();
        assert_eq!(card_badges(en, &none), "");
        assert!(game_section(en, &none).contains("has not stated"));
    }

    #[test]
    fn the_summary_names_what_players_ask() {
        let g: GameDescriptor = toml::from_str(
            "id = \"g\"\nname = \"G\"\ntagline = \"t\"\n[features]\nsingleplayer = true\nlocal_players = 12\nonline_players = 8\nladder = false\nreplays = \"n/a\"\ninput = [\"keyboard\", \"controller\"]\narchon = true\n",
        )
        .unwrap();
        let en = crate::locale::ENGLISH;
        let page = game_section(en, &g);
        let (top, all) = page.split_once("<details").unwrap();
        assert!(top.contains(">Play alone</span>") && top.contains("Up to 12 on one screen") && top.contains(">Share one side</span>"), "{top}");
        assert!(top.contains("data-about=\"Several players control the same faction or character.\""), "{top}");
        assert!(top.contains("<b>Partly:</b> <span") && top.contains("Up to 8 online") && top.contains("Controls: keyboard, controller"), "{top}");
        assert!(top.contains("<b>Not yet:</b>") && top.contains(">Ranked ladder<"), "{top}");
        assert!(!top.contains("Replays") && !top.contains(">Yes<"), "n/a and the word Yes stay out of the summary: {top}");
        assert!(all.contains("All functions") && all.contains(r#"class="feat na""#));
    }
}
