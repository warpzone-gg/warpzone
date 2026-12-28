//! `warpzone` — the Warpzone launcher.
//!
//! ```text
//! warpzone                          open the launcher
//! warpzone warpzone://join/<room>#… open an invite link
//! warpzone warpzone://replay/<server>/<id>#… open a shared replay
//! warpzone --play <game>            update if needed, then start the game (Steam shortcuts use this)
//! warpzone --warp <game> [--handoff <file>] [--players <ids>]
//!                                   install if needed, then start the game in warp mode (game switching)
//! warpzone --background             start hidden (background mode autostart)
//! warpzone --screenshot-dir <dir>   render every screen to PNGs and exit (tests, docs)
//! warpzone --render-art <dir>       write every game's generated artwork as PNGs and exit
//! warpzone --render-icon <file>     write the launcher icon (256×256 PNG) and exit
//! warpzone --add-to-steam           menu entry, warpzone:// links, a Steam shortcut and the
//!                                   Steam compatibility tool, then exit
//! warpzone --install-steam-compat    the Steam compatibility tool "Warpzone" (compat.rs), then exit
//! warpzone --write-steam-compat <dir> [--vanilla]  the tool's files without the launcher (for a hand install)
//! warpzone --steam-compat <verb> …   what the tool runs when Steam starts a game with it
//! ```
//!
//! A second start hands its arguments to the running launcher and exits.

mod achievements;
mod app;
mod art;
mod common_settings;
mod compat;
mod features;
mod jobs;
mod journals;
mod kv;
mod lobby;
#[cfg(target_os = "macos")]
mod macos;
mod nav;
mod online;
mod pad;
mod padcode;
mod pages;
mod party;
mod pixel;
mod players;
mod replays;
mod settings;
mod social;
mod steam;
mod system;
mod tileart;
mod tr;
mod transfers;
mod warp;

use std::time::Instant;

/// Install the Steam compatibility tools ("Warpzone" and "Warpzone
/// (vanilla)") for this launcher.
fn install_compat() -> std::io::Result<()> {
    let exe = warpzone_core::install::launcher_path()?;
    compat::install(&exe).map(|_| ())
}

fn render_art(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    let api = warpzone_core::api::Api::new(&settings::Settings::load().server(), std::sync::Arc::new(warpzone_core::identity::Identity::generate()));
    let games = api.games().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    for d in games {
        for (k, n) in
            [(art::Kind::Tile, "tile"), (art::Kind::Capsule, "capsule"), (art::Kind::Hero, "hero"), (art::Kind::Logo, "logo"), (art::Kind::Icon, "icon")]
        {
            let name = d.steam.as_ref().and_then(|s| s.name.clone()).unwrap_or(d.name.clone());
            let (w, h, px) = art::render(&art::Spec { id: &d.id, name: &name, accent: &d.accent, motif: d.motif.as_deref().unwrap_or("waves") }, k);
            art::save_png(&dir.join(format!("{}-{n}.png", d.id)), w, h, &px).unwrap();
        }
        println!("{}", d.id);
    }
}

/// The launcher's own crashes go to the server as feedback for Warpzone
/// (unless the player turned crash reports off).
fn report_own_crashes() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        // The display went away under the window (X server or session ended,
        // Xwayland restarted): no launcher fault, nothing left to show; end quietly.
        if info.location().is_some_and(|l| display_gone(l.file(), &msg)) {
            eprintln!("warpzone: the display connection was lost ({msg}); exiting");
            std::process::exit(1);
        }
        previous(info);
        let settings = settings::Settings::load();
        if !settings.crash_reports {
            return;
        }
        let at = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let trace = std::backtrace::Backtrace::force_capture();
        report_own(&settings, &format!("launcher panic{at}"), &format!("{msg}\n\n{trace}"));
    }));
}

/// A panic of the windowing library because the connection to the display
/// broke (winit unwraps X11 requests such as XGetGeometry).
fn display_gone(file: &str, msg: &str) -> bool {
    let windowing = file.contains("/winit-") && (file.contains("/x11/") || file.contains("/wayland/"));
    windowing && (msg.contains("Connection(") || msg.contains("BrokenPipe") || msg.contains("ConnectionReset") || msg.contains("connection to the display"))
}

fn report_own(settings: &settings::Settings, title: &str, detail: &str) {
    let api = warpzone_core::api::Api::new(&settings.server(), std::sync::Arc::new(warpzone_core::identity::Identity::generate()));
    let client = warpzone_core::feedback::client_name("warpzone-launcher", env!("CARGO_PKG_VERSION"));
    let req = warpzone_core::feedback::request("warpzone", "crash", title, detail, Some(env!("CARGO_PKG_VERSION")), &client);
    let _ = warpzone_core::feedback::send(&api, &req);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Portable (a folder `portable` beside the launcher): the games it starts
    // keep their data in there too. First thing, while there is one thread.
    if let Some(p) = warpzone_core::paths::portable().filter(|p| *p == warpzone_core::paths::home()) {
        // SAFETY: no other thread exists yet to read the environment.
        unsafe { std::env::set_var("WARPZONE_HOME", p) };
    }
    report_own_crashes();
    if let Some(i) = args.iter().position(|a| a == "--render-art") {
        render_art(std::path::Path::new(args.get(i + 1).map(String::as_str).unwrap_or("art")));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--render-icon") {
        // Packaging: the launcher's own icon (AppImage, .desktop files).
        let (w, h, px) = art::render(&art::Spec { id: "warpzone", name: "Warpzone", accent: "#7c5cff", motif: "waves" }, art::Kind::Icon);
        let out = args.get(i + 1).map(String::as_str).unwrap_or("warpzone.png");
        if let Err(e) = art::save_png(std::path::Path::new(out), w, h, &px) {
            eprintln!("{out}: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--add-to-steam") {
        // The Steam Deck installer: menu entry, warpzone:// links and a Steam
        // shortcut with artwork (closing Steam first when it runs).
        let settings = settings::Settings::load();
        let identity = warpzone_core::identity::Identity::shared().unwrap_or_else(|_| warpzone_core::identity::Identity::generate());
        let api = std::sync::Arc::new(warpzone_core::api::Api::new(&settings.server(), std::sync::Arc::new(identity)));
        if let Err(e) = system::register_uri_handler() {
            eprintln!("desktop entry: {e}");
        }
        // The compatibility tool too: then Steam games with a Warpzone version can start it.
        if let Err(e) = install_compat() {
            eprintln!("{}", tr::tr!("lc-compat-failed", error = e.to_string()));
        }
        match app::SteamJob::warpzone(api).run() {
            Ok(n) => println!("{}", tr::tr!("lc-steam-added-launcher", count = n)),
            Err(e) => {
                eprintln!("{}", tr::tr!("lc-steam-failed", error = e));
                std::process::exit(1);
            }
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--write-steam-compat") {
        // `--vanilla`: the files of "Warpzone (vanilla)" (into its own folder).
        let tool = if args.iter().any(|a| a == "--vanilla") { compat::Tool::Vanilla } else { compat::Tool::Warpzone };
        let dir = std::path::PathBuf::from(args.get(1).filter(|a| *a != "--vanilla").map(String::as_str).unwrap_or(tool.folder()));
        if let Err(e) = compat::write_files(&dir, tool) {
            eprintln!("{}: {e}", dir.display());
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--install-steam-compat") {
        match install_compat() {
            Ok(_) => println!("{}", tr::t("lc-compat-installed")),
            Err(e) => {
                eprintln!("{}", tr::tr!("lc-compat-failed", error = e.to_string()));
                std::process::exit(1);
            }
        }
        return;
    }
    // Started by Steam through the compatibility tool: the rest of the
    // arguments are Steam's verb and the original's command line.
    let compat_run = match args.first().map(String::as_str) {
        Some("--steam-compat") => match compat::verb(&args[1..]) {
            compat::Verb::Run(cmd) => {
                // Steam's own helpers (install scripts, redistributables, also
                // at Steam's start) are not a game: end quietly, no window.
                let app_id = std::env::var("STEAM_COMPAT_APP_ID").or_else(|_| std::env::var("SteamAppId")).ok();
                if compat::is_steam_helper(&cmd, app_id.as_deref()) {
                    eprintln!("warpzone: Steam helper, nothing to start: {cmd:?}");
                    return;
                }
                Some(cmd)
            }
            compat::Verb::Echo(p) => {
                println!("{p}");
                return;
            }
            compat::Verb::Nothing => return,
        },
        _ => None,
    };
    if args.iter().any(|a| a == "--version") {
        println!("warpzone {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let shots = args.iter().position(|a| a == "--screenshot-dir").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    // A Steam start waits here for its game, so it never hands over to a running launcher.
    // Nor does any other start by Steam (a shortcut, Game Mode): Steam shows only
    // its own process's window, so that one takes over (2026-11-23).
    let warping = warp::Request::from_args(&args).is_some();
    if shots.is_none() && compat_run.is_none() {
        if system::started_by_steam() && !warping {
            system::hand_over();
        } else {
            match system::forward_to_running(&args) {
                system::Forward::Taken => return,
                system::Forward::Nobody => {}
                // A launcher that cannot take a start any more is a fault: say so.
                system::Forward::Unanswered => {
                    let settings = settings::Settings::load();
                    if settings.crash_reports {
                        // Not the arguments themselves: an invite link holds its secret.
                        let detail = format!(
                            "A start ({} arguments, Steam: {}) found a launcher port that answered but did not take the start; this start opened its own window.",
                            args.len(),
                            std::env::var("SteamGameId").is_ok()
                        );
                        std::thread::spawn(move || report_own(&settings, "launcher start not taken by the running launcher", &detail));
                    }
                }
            }
        }
    }
    if shots.is_none() {
        system::record_launcher_path();
        // An installed "Warpzone" tool gets its vanilla sibling (2026-11-19).
        #[cfg(unix)]
        if let Ok(exe) = warpzone_core::install::launcher_path() {
            compat::refresh(&exe);
        }
    }
    let background = args.iter().any(|a| a == "--background");
    let play = args.iter().position(|a| a == "--play").and_then(|i| args.get(i + 1)).cloned();
    // A game switching to another one: the window stays hidden unless the
    // player is needed (installing, game files missing).
    let warp = warp::Request::from_args(&args);
    // A Steam start shows only the game (2026-11-20): no window unless needed.
    let steam_start = compat_run.is_some();
    let (tx, rx) = std::sync::mpsc::channel();
    let icon = {
        let (w, h, px) = art::render(&art::Spec { id: "warpzone", name: "Warpzone", accent: "#7c5cff", motif: "waves" }, art::Kind::Icon);
        eframe::egui::IconData { rgba: px, width: w, height: h }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Warpzone")
            .with_app_id("warpzone")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 520.0])
            .with_fullscreen(pad::gamescope())
            .with_icon(std::sync::Arc::new(icon))
            .with_visible(!background && warp.is_none() && !steam_start),
        ..Default::default()
    };
    let initial = args.clone();
    #[cfg(target_os = "macos")]
    if shots.is_none() {
        macos::install();
    }
    let result = eframe::run_native(
        "Warpzone",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let mut handled = None;
            if shots.is_none() {
                #[cfg(target_os = "macos")]
                {
                    macos::install();
                    let ctx = ctx.clone();
                    macos::set_sink(tx.clone(), move || ctx.request_repaint());
                }
                handled = Some(system::listen(tx, move || ctx.request_repaint()));
            }
            let mut a = app::App::new(cc, Some(rx));
            if let Some(h) = handled {
                a.args_handled = h;
            }
            a.hidden = background;
            if let Some(g) = play {
                a.page = Some(g.clone());
                a.play_after = Some(g);
                a.exit_after_launch = true;
            }
            if let Some(cmd) = compat_run {
                a.hidden = true;
                a.start_steam_compat(cmd);
            }
            if let Some(w) = warp {
                a.start_warp(w);
            }
            for x in &initial {
                if let Some((room, secret)) = warpzone_core::launch::parse_invite(x) {
                    a.open_invite(&room, secret, warpzone_core::launch::invite_spectates(x));
                } else if replays::parse_link(x).is_some() {
                    a.open_replay_link(x);
                } else if warpzone_protocol::replay::is_replay_file(std::path::Path::new(x)) {
                    a.open_replay_file(x.into());
                }
            }
            if let Some(dir) = shots {
                std::fs::create_dir_all(&dir).ok();
                // WARPZONE_SHOTS_MOUSE: keyboard and mouse only, no controller steps.
                let pad_only = ["library-pad", "library-down", "library-up", "library-badges", "rooms-pad", "settings-pad", "feedback", "party", "party-done"];
                let first = a.games.first().map(|g| g.desc.id.clone());
                a.shots = Some(app::ShotPlan {
                    dir,
                    steps: vec![
                        ("first-run".into(), app::Tab::Library, None, true),
                        ("library".into(), app::Tab::Library, None, false),
                        // Every game, with the feature badges of each.
                        ("library-all".into(), app::Tab::Library, None, false),
                        // The same, moved through with a controller's D-pad.
                        ("library-pad".into(), app::Tab::Library, None, false),
                        // Down to the row below the screen: it scrolls into view.
                        ("library-down".into(), app::Tab::Library, None, false),
                        // Up from the first row: the focus stays in the grid (not on the filter).
                        ("library-up".into(), app::Tab::Library, None, false),
                        // A tile with feature badges, focused with the controller: its caption.
                        ("library-badges".into(), app::Tab::Library, None, false),
                        ("game-page".into(), app::Tab::Library, first.or(Some("gtetrinet-ng".into())), false),
                        // A game with warp mode and [features]: the Warp button, then the feature list.
                        ("game-warp".into(), app::Tab::Library, Some(app::SHOT_WARP_GAME.into()), false),
                        ("game-features".into(), app::Tab::Library, Some(app::SHOT_WARP_GAME.into()), false),
                        ("rooms".into(), app::Tab::Rooms, None, false),
                        // Rooms moved through with the D-pad (it stays on the page).
                        ("rooms-pad".into(), app::Tab::Rooms, None, false),
                        ("ladder".into(), app::Tab::Ladder, None, false),
                        ("mods".into(), app::Tab::Mods, None, false),
                        ("settings".into(), app::Tab::Settings, None, false),
                        // For all games with the D-pad: down to the volume, right to its +.
                        ("settings-pad".into(), app::Tab::Settings, None, false),
                        // Controller mode only (else the feedback bar at the bottom).
                        ("feedback".into(), app::Tab::Feedback, None, false),
                        ("players".into(), app::Tab::Players, None, false),
                        ("friends".into(), app::Tab::Friends, None, false),
                        ("achievements".into(), app::Tab::Achievements, None, false),
                        ("replays".into(), app::Tab::Replays, None, false),
                        // The newest replay: charts and timeline, no game running.
                        ("replay-stats".into(), app::Tab::Replays, None, false),
                        // Opens "Change artwork" for the first game with SteamGridDB art.
                        ("art-picker".into(), app::Tab::Library, None, false),
                        // View on the controller: who plays (two seated, one typing a new name).
                        ("party".into(), app::Tab::Library, None, false),
                        // Then closed: the library's first game has the controller's focus.
                        ("party-done".into(), app::Tab::Library, None, false),
                        // RT on the controller.
                        ("quit".into(), app::Tab::Library, None, false),
                    ],
                    idx: 0,
                    at: Instant::now(),
                    mouse: std::env::var_os("WARPZONE_SHOTS_MOUSE").is_some(),
                    waiting: false,
                    scripted: None,
                });
                if let Some(p) = a.shots.as_mut().filter(|p| p.mouse) {
                    p.steps.retain(|s| !pad_only.contains(&s.0.as_str()));
                }
            }
            Ok(Box::new(a))
        }),
    );
    if let Err(e) = result {
        eprintln!("warpzone: {e}");
        let settings = settings::Settings::load();
        if settings.crash_reports {
            report_own(&settings, "launcher could not open its window", &e.to_string());
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lost_display_is_no_launcher_fault() {
        let x11 = "/u/x/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/winit-0.30.13/src/platform_impl/linux/x11/window.rs";
        assert!(super::display_gone(x11, "called `Result::unwrap()` on an `Err` value: Connection(IoError(Custom { kind: Other, error: UnknownError }))"));
        assert!(!super::display_gone(x11, "index out of bounds"));
        assert!(!super::display_gone("crates/launcher/src/app.rs", "Connection(IoError)"));
    }
}
