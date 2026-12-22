//! Seamless switching between two real processes: this test binary runs
//! itself as game A and, through a stand-in launcher script, as game B.
//! Checks that A plays frames until B has taken over (no gap), that B
//! waited hidden until told, and that A saved and exited afterwards.

#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use warpzone_kit::warp::seamless::{self, Order, Outgoing, Phase, Progress, Standby};
use warpzone_kit::warp::{HandoffPlayer, WarpLaunch};

const ROLE: &str = "SEAMLESS_TEST_ROLE";

fn ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
}

fn log(home: &Path, line: &str) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(home.join("events.log")).unwrap();
    writeln!(f, "{} {line}", ms()).unwrap();
}

/// Game A: plays a frame every 16 ms while B loads, hands over, saves, exits.
fn game_a(home: &Path) {
    let players = vec![HandoffPlayer { account: "primary".into(), device: "keyboard".into(), seat: 0 }];
    assert!(seamless::supports("game-b"), "game-b declared itself");
    let mut out = Outgoing::begin("game-a", "game-b", players, None, None).expect("begin");
    let mut frames = 0u64;
    loop {
        match out.poll() {
            Progress::Preparing(_) => {}
            Progress::Ready => out.take_over(),
            Progress::Active => break,
            Progress::Failed(r) => panic!("switch failed: {r}"),
        }
        frames += 1; // gameplay goes on
        if let Some(l) = out.status_line() {
            if frames % 10 == 0 {
                log(home, &format!("A status {l}"));
            }
        }
        log(home, "A frame");
        std::thread::sleep(Duration::from_millis(16));
    }
    log(home, &format!("A hidden after {frames} frames"));
    out.saving();
    std::thread::sleep(Duration::from_millis(600)); // "in Ruhe" speichern
    out.done();
    log(home, "A done");
}

/// Game B: started hidden, loads, waits for go, takes over, shows A's saving.
fn game_b(home: &Path) {
    seamless::declare("game-b", "1.0").unwrap();
    if std::env::args().any(|a| a == "--declare-only") {
        return;
    }
    let launch = WarpLaunch::from_env();
    let mut sb = Standby::from_launch(&launch, "game-b").expect("a standby start");
    log(home, "B hidden start");
    sb.report(Phase::Loading, "", None);
    std::thread::sleep(Duration::from_millis(300));
    sb.report(Phase::Connecting, "", Some(0.5));
    std::thread::sleep(Duration::from_millis(200));
    sb.ready();
    let t = Instant::now();
    loop {
        match sb.poll() {
            Order::Wait => {}
            Order::TakeOver => break,
            Order::Abort(r) => panic!("aborted: {r}"),
        }
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    // Show the window, unpause: the first frame of B.
    log(home, "B frame");
    sb.active();
    let mut saw_saving = false;
    loop {
        sb.poll();
        match sb.status_line() {
            Some(l) => {
                if !saw_saving {
                    log(home, &format!("B status {l}"));
                }
                saw_saving = true;
            }
            None if saw_saving || sb.previous().is_some_and(|p| p.phase == Phase::Done) => break,
            None => {}
        }
        log(home, "B frame");
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(16));
    }
    log(home, "B playing alone");
}

#[test]
fn seamless_switch_between_two_processes() {
    if let Ok(role) = std::env::var(ROLE) {
        let home = std::path::PathBuf::from(std::env::var("WARPZONE_HOME").unwrap());
        match role.as_str() {
            "a" => game_a(&home),
            _ => game_b(&home),
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let me = std::env::current_exe().unwrap();
    let run = |role: &str, extra: &[&str]| {
        Command::new(&me)
            .args(["--exact", "seamless_switch_between_two_processes", "--nocapture", "--test-threads=1"])
            .args(extra)
            .env(ROLE, role)
            .env("WARPZONE_HOME", home)
            .env("WARPZONE_LAUNCHER", home.join("launcher.sh"))
            .status()
            .unwrap()
    };
    // A stand-in launcher: `launcher --warp game-b --handoff <file>` starts B.
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = --warp ] && [ \"$2\" = game-b ] || exit 9\nSEAMLESS_TEST_ROLE=b exec '{}' --exact seamless_switch_between_two_processes --nocapture -- --warpzone-warp --warpzone-handoff \"$4\" > '{}/b.out' 2>&1 &\n",
        me.display(),
        home.display()
    );
    std::fs::write(home.join("launcher.sh"), script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(home.join("launcher.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(run("b", &["--", "--declare-only"]).success());
    assert!(run("a", &[]).success(), "game A");
    // B outlives A by a moment.
    let t = Instant::now();
    while !std::fs::read_to_string(home.join("events.log")).unwrap_or_default().contains("B playing alone") {
        assert!(t.elapsed() < Duration::from_secs(20), "B: {}", std::fs::read_to_string(home.join("b.out")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(50));
    }

    let events = std::fs::read_to_string(home.join("events.log")).unwrap();
    let at = |pred: &dyn Fn(&str) -> bool, last: bool| -> u128 {
        let mut it = events.lines().filter(|l| pred(l.split_once(' ').unwrap().1)).map(|l| l.split_once(' ').unwrap().0.parse::<u128>().unwrap());
        if last { it.last().unwrap() } else { it.next().unwrap() }
    };
    let a_last_frame = at(&|e| e == "A frame", true);
    let b_first_frame = at(&|e| e == "B frame", false);
    let b_start = at(&|e| e == "B hidden start", false);
    // Frames of A while B loaded: nobody waited.
    let a_frames_while_loading =
        events.lines().filter(|l| l.ends_with(" A frame")).filter(|l| l.split_once(' ').unwrap().0.parse::<u128>().unwrap() > b_start).count();
    let mut gaps = vec![];
    let frames: Vec<u128> =
        events.lines().filter(|l| l.ends_with(" A frame") || l.ends_with(" B frame")).map(|l| l.split_once(' ').unwrap().0.parse().unwrap()).collect();
    for w in frames.windows(2) {
        gaps.push(w[1].saturating_sub(w[0]));
    }
    let worst = gaps.iter().max().copied().unwrap_or(0);
    println!("{events}");
    println!(
        "A frames while B loaded: {a_frames_while_loading}; B's first frame {} ms after A's last; longest gap between frames: {worst} ms",
        b_first_frame as i128 - a_last_frame as i128
    );
    assert!(a_frames_while_loading >= 20, "A played on while B loaded");
    assert!(b_first_frame <= a_last_frame + 100, "B took over at once");
    assert!(worst < 250, "no pause in play: {worst} ms");
    assert!(events.contains("B status"), "B showed A's saving");
    assert!(events.contains("A done"));
    assert!(events.contains("A status"));
}
