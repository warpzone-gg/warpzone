//! Operating-system glue: single instance, the `warpzone://` URI handler,
//! autostart for background mode, desktop notifications.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;

fn port_file() -> PathBuf {
    warpzone_core::paths::home().join("launcher.port")
}

/// What a running launcher answers once its window took a forwarded start.
const HANDLED: &str = "WARPZONE OK";
/// How long a forwarded start waits for that answer before it opens a window
/// of its own.
const ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);
/// How long the listener waits for the window to take a start (less, so its
/// answer arrives in time).
const TAKE_WITHIN: std::time::Duration = std::time::Duration::from_millis(2500);
/// The argument of a start that takes over from a running launcher (see
/// [`started_by_steam`]): it ends if it is idle.
pub const HAND_OVER: &str = "--hand-over";

/// If another launcher runs, hand it our arguments and return `true` — only
/// when it answers that it took them (2026-11-23: on the Steam Deck in Game
/// Mode every start ended at once without a window: the port file named a
/// port that no launcher with a window answered on, a stale one now used by
/// another program or a launcher whose window could not come up). No answer
/// within a few seconds: this start opens its own window and takes the port.
pub fn forward_to_running(args: &[String]) -> Forward {
    let Some(port) = std::fs::read_to_string(port_file()).ok().and_then(|p| p.trim().parse::<u16>().ok()) else { return Forward::Nobody };
    match send_to(port, args) {
        Some(true) => Forward::Taken,
        Some(false) => {
            eprintln!("warpzone: the launcher at port {port} did not take the start; opening a new one");
            Forward::Unanswered
        }
        None => Forward::Nobody,
    }
}

/// How handing a start to a running launcher went.
#[derive(Debug, PartialEq, Eq)]
pub enum Forward {
    /// It took it: this start is done.
    Taken,
    /// No launcher runs (or one ended without removing its port file).
    Nobody,
    /// Something listens on the port but did not answer that it took the start.
    Unanswered,
}

/// Started by Steam (a Steam shortcut, also in the Deck's Game Mode): Steam
/// shows this process's window and counts the "game" as ended when it exits,
/// so it must not hand over to a launcher started elsewhere. It asks that one
/// to end ([`HAND_OVER`]; it does if idle) and opens its own window instead.
/// A game started by the launcher inherits Steam's variables, but its
/// switches (`--warp`) still go to the launcher that started it.
pub fn started_by_steam() -> bool {
    std::env::var("SteamGameId").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Ask a running launcher to end if it is idle (see [`started_by_steam`]).
pub fn hand_over() {
    if let Some(port) = std::fs::read_to_string(port_file()).ok().and_then(|p| p.trim().parse::<u16>().ok()) {
        let _ = send_to(port, &[HAND_OVER.to_string()]);
    }
}

/// `None`: nobody listens there; else whether the start was taken.
fn send_to(port: u16, args: &[String]) -> Option<bool> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), std::time::Duration::from_millis(300)).ok()?;
    let line = serde_json::to_string(args).unwrap_or_default();
    if s.write_all(format!("WARPZONE {line}\n").as_bytes()).is_err() {
        return Some(false);
    }
    let _ = s.set_read_timeout(Some(ANSWER_WITHIN));
    let mut answer = String::new();
    Some(BufReader::new(s).read_line(&mut answer).is_ok() && answer.trim() == HANDLED)
}

/// Note where the launcher is (`<home>/launcher.path`), so a game started
/// without it can still switch to another game through it
/// (`warpzone_kit::warp::launcher_binary`; games the launcher starts get
/// `WARPZONE_LAUNCHER`).
pub fn record_launcher_path() {
    if let Ok(exe) = warpzone_core::install::launcher_path() {
        let f = warpzone_core::paths::home().join("launcher.path");
        let now = exe.display().to_string();
        if std::fs::read_to_string(&f).ok().as_deref().map(str::trim) != Some(now.as_str()) {
            let _ = warpzone_core::paths::write_atomic(&f, now.as_bytes());
        }
    }
}

/// Start the (updated) launcher anew in the background and end this one.
/// The port file goes first, so the new one does not hand its arguments to
/// this one and exit.
pub fn restart_in_background(exe: &Option<PathBuf>) {
    let Some(exe) = exe else { return };
    let _ = std::fs::remove_file(port_file());
    if std::process::Command::new(exe).arg("--background").spawn().is_ok() {
        log::info!("restarting into the updated launcher");
        std::process::exit(0);
    }
}

/// Listen for later starts; each sends its arguments to `tx` and is answered
/// [`HANDLED`] once the window took them (the returned counter, which the
/// app raises for every start it handled, went up).
pub fn listen(tx: Sender<Vec<String>>, wake: impl Fn() + Send + 'static) -> Arc<AtomicU64> {
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return Default::default() };
    let Ok(addr) = l.local_addr() else { return Default::default() };
    let _ = warpzone_core::paths::write_atomic(&port_file(), addr.port().to_string().as_bytes());
    listen_on(l, tx, wake)
}

fn listen_on(l: TcpListener, tx: Sender<Vec<String>>, wake: impl Fn() + Send + 'static) -> Arc<AtomicU64> {
    let handled = Arc::new(AtomicU64::new(0));
    let seen = handled.clone();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut line = String::new();
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            if BufReader::new(&s).read_line(&mut line).is_ok()
                && let Some(j) = line.trim().strip_prefix("WARPZONE ")
                && let Ok(args) = serde_json::from_str::<Vec<String>>(j)
            {
                let before = seen.load(Ordering::SeqCst);
                let _ = tx.send(args);
                wake();
                let until = std::time::Instant::now() + TAKE_WITHIN;
                while seen.load(Ordering::SeqCst) == before && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                if seen.load(Ordering::SeqCst) != before {
                    let _ = s.write_all(format!("{HANDLED}\n").as_bytes());
                }
            }
        }
    });
    handled
}

fn exe() -> String {
    warpzone_core::install::launcher_path().map(|p| p.display().to_string()).unwrap_or_else(|_| "warpzone".into())
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Register `warpzone://` links with the desktop (and a menu entry).
pub fn register_uri_handler() -> std::io::Result<()> {
    if cfg!(windows) {
        let cmd = format!("\"{}\" \"%1\"", exe());
        for args in [
            vec!["add", r"HKCU\Software\Classes\warpzone", "/ve", "/d", "URL:Warpzone", "/f"],
            vec!["add", r"HKCU\Software\Classes\warpzone", "/v", "URL Protocol", "/d", "", "/f"],
            vec!["add", r"HKCU\Software\Classes\warpzone\shell\open\command", "/ve", "/d", cmd.as_str(), "/f"],
        ] {
            std::process::Command::new("reg").args(args).status()?;
        }
        return Ok(());
    }
    if cfg!(target_os = "macos") {
        // Warpzone.app's Info.plist claims the scheme; make Launch Services
        // (re)read it from where the bundle is now.
        let bundle = mac_bundle().ok_or_else(|| std::io::Error::other("start Warpzone.app (not the bare binary) to register warpzone:// links"))?;
        let st = std::process::Command::new(LSREGISTER).arg("-f").arg(&bundle).status()?;
        return if st.success() { Ok(()) } else { Err(std::io::Error::other(format!("lsregister failed ({st})"))) };
    }
    let Some(h) = home() else { return Err(std::io::Error::other("no home directory")) };
    let apps = h.join(".local/share/applications");
    std::fs::create_dir_all(&apps)?;
    std::fs::write(
        apps.join("warpzone.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=Warpzone\nComment=Play together, across games\nExec=\"{}\" %u\nIcon=warpzone\nTerminal=false\nCategories=Game;\nMimeType=x-scheme-handler/warpzone;\n",
            exe()
        ),
    )?;
    // The icon the entry names, in the user's icon theme.
    let icons = h.join(".local/share/icons/hicolor/256x256/apps");
    if std::fs::create_dir_all(&icons).is_ok() {
        let (w, hh, px) = crate::art::render(&crate::art::Spec { id: "warpzone", name: "Warpzone", accent: "#7c5cff", motif: "waves" }, crate::art::Kind::Icon);
        let _ = crate::art::save_png(&icons.join("warpzone.png"), w, hh, &px);
    }
    let _ = std::process::Command::new("xdg-mime").args(["default", "warpzone.desktop", "x-scheme-handler/warpzone"]).status();
    let _ = std::process::Command::new("update-desktop-database").arg(&apps).status();
    Ok(())
}

/// Background mode: start with the session (`true`) or not.
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    if cfg!(windows) {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let status = if on {
            std::process::Command::new("reg").args(["add", key, "/v", "Warpzone", "/d", &format!("\"{}\" --background", exe()), "/f"]).status()?
        } else {
            std::process::Command::new("reg").args(["delete", key, "/v", "Warpzone", "/f"]).status()?
        };
        let _ = status;
        return Ok(());
    }
    let Some(h) = home() else { return Ok(()) };
    if cfg!(target_os = "macos") {
        let f = h.join(MAC_AGENT);
        if on {
            std::fs::create_dir_all(f.parent().unwrap())?;
            std::fs::write(&f, mac_launch_agent(&exe()))?;
        } else if f.exists() {
            std::fs::remove_file(f)?;
        }
        return Ok(());
    }
    let f = h.join(".config/autostart/warpzone.desktop");
    if on {
        std::fs::create_dir_all(f.parent().unwrap())?;
        std::fs::write(
            &f,
            format!(
                "[Desktop Entry]\nType=Application\nName=Warpzone (background)\nExec=\"{}\" --background\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n",
                exe()
            ),
        )?;
    } else if f.exists() {
        std::fs::remove_file(f)?;
    }
    Ok(())
}

pub fn autostart_enabled() -> bool {
    let f = if cfg!(target_os = "macos") { MAC_AGENT } else { ".config/autostart/warpzone.desktop" };
    home().is_some_and(|h| h.join(f).exists())
}

/// The LaunchAgent that starts the launcher in background mode at login (macOS).
const MAC_AGENT: &str = "Library/LaunchAgents/gg.warpzone.launcher.plist";
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn mac_launch_agent(exe: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key><string>gg.warpzone.launcher</string>\n\
         \t<key>ProgramArguments</key><array><string>{}</string><string>--background</string></array>\n\
         \t<key>RunAtLoad</key><true/>\n\
         \t<key>ProcessType</key><string>Interactive</string>\n\
         </dict>\n</plist>\n",
        xml_escape(exe)
    )
}

/// The `.app` bundle the running launcher sits in (macOS).
fn mac_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(PathBuf::from)
}

/// A string literal for AppleScript.
fn applescript_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " "))
}

/// Desktop notification (Linux: notify-send; macOS: Notification Centre
/// through osascript; elsewhere: logged only).
pub fn notify(title: &str, body: &str) {
    if cfg!(target_os = "linux") {
        let _ = std::process::Command::new("notify-send").args(["-a", "Warpzone", title, body]).spawn();
    } else if cfg!(target_os = "macos") {
        let script = format!("display notification {} with title {}", applescript_str(body), applescript_str(title));
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
    } else {
        log::info!("{title}: {body}");
    }
}

/// Open a URL or folder with the desktop's default handler.
pub fn open(target: &str) {
    let r = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "start", "", target]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(target).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    if let Err(e) = r {
        log::warn!("open {target}: {e}");
    }
}

/// Ask the user for a folder with the desktop's own dialog. Blocks until the
/// dialog closes, so call it from a job. `Err` when no dialog program exists,
/// `Ok(None)` when the user cancelled.
pub fn pick_folder(title: &str) -> std::io::Result<Option<PathBuf>> {
    let start = home().unwrap_or_default();
    let mut tries: Vec<std::process::Command> = Vec::new();
    if cfg!(windows) {
        // Windows PowerShell 5.1 runs STA, which FolderBrowserDialog needs.
        let script = format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; \
             $d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='{}'; $d.ShowNewFolderButton=$false; \
             if($d.ShowDialog() -eq 'OK'){{ $d.SelectedPath }}",
            title.replace('\'', "''")
        );
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        tries.push(c);
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("osascript");
        c.args(["-e", &format!("POSIX path of (choose folder with prompt \"{}\")", title.replace('"', "'"))]);
        tries.push(c);
    } else {
        // zenity on GNOME/Cinnamon/most desktops, kdialog on KDE and the Steam Deck.
        let mut z = std::process::Command::new("zenity");
        z.args(["--file-selection", "--directory", "--title", title, "--filename"]).arg(format!("{}/", start.display()));
        tries.push(z);
        let mut k = std::process::Command::new("kdialog");
        k.args(["--title", title, "--getexistingdirectory"]).arg(&start);
        tries.push(k);
    }
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "no folder dialog found (zenity or kdialog)");
    for mut c in tries {
        match c.stderr(std::process::Stdio::null()).output() {
            Ok(out) => {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Ok((out.status.success() && !p.is_empty()).then(|| PathBuf::from(p)));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Ask the user for a file with the desktop's own dialog (`exts`: allowed
/// extensions, without dots). Blocks: call it from a job. `Err` when no
/// dialog program exists, `Ok(None)` when the user cancelled.
pub fn pick_file(title: &str, exts: &[&str]) -> std::io::Result<Option<PathBuf>> {
    let start = home().unwrap_or_default();
    let mut tries: Vec<std::process::Command> = Vec::new();
    if cfg!(windows) {
        let filter = exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        let script = format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Title='{}'; $d.Filter='Pictures|{filter}'; \
             if($d.ShowDialog() -eq 'OK'){{ $d.FileName }}",
            title.replace('\'', "''")
        );
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        tries.push(c);
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("osascript");
        c.args(["-e", &format!("POSIX path of (choose file with prompt \"{}\")", title.replace('"', "'"))]);
        tries.push(c);
    } else {
        let pattern = exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
        let mut z = std::process::Command::new("zenity");
        z.args(["--file-selection", "--title", title, "--file-filter", &format!("Pictures | {pattern}"), "--filename"]).arg(format!("{}/", start.display()));
        tries.push(z);
        let mut k = std::process::Command::new("kdialog");
        k.args(["--title", title, "--getopenfilename"]).arg(&start).arg(format!("Pictures ({pattern})"));
        tries.push(k);
    }
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "no file dialog found (zenity or kdialog)");
    for mut c in tries {
        match c.stderr(std::process::Stdio::null()).output() {
            Ok(out) => {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Ok((out.status.success() && !p.is_empty()).then(|| PathBuf::from(p)));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_handed_over_only_when_the_window_takes_it() {
        let args = vec!["--play".to_string(), "brawler-port".to_string()];
        // A launcher whose window handles what comes in.
        let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let handled = listen_on(l, tx, || {});
        let h = handled.clone();
        std::thread::spawn(move || {
            for a in rx {
                assert_eq!(a, vec!["--play".to_string(), "brawler-port".to_string()]);
                h.fetch_add(1, Ordering::SeqCst);
            }
        });
        assert_eq!(send_to(port, &args), Some(true));
        // One whose window never comes to it (2026-11-23: the Deck's Game Mode).
        let (tx, _stuck) = std::sync::mpsc::channel::<Vec<String>>();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        listen_on(l, tx, || {});
        assert_eq!(send_to(port, &args), Some(false));
        // Something else on a stale port: takes the line, answers nothing.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                drop(s);
            }
        });
        assert_eq!(send_to(port, &args), Some(false));
    }

    #[test]
    fn launch_agent_plist() {
        let p = mac_launch_agent("/Applications/A & B.app/Contents/MacOS/warpzone");
        assert!(p.contains("<string>/Applications/A &amp; B.app/Contents/MacOS/warpzone</string><string>--background</string>"));
        assert!(p.contains("<key>RunAtLoad</key><true/>"));
        assert!(p.starts_with("<?xml"));
    }

    #[test]
    fn applescript_quoting() {
        assert_eq!(applescript_str(r#"say "hi" \ bye"#), r#""say \"hi\" \\ bye""#);
        assert_eq!(applescript_str("a\nb"), "\"a b\"");
    }
}
