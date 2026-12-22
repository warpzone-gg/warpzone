//! Warp mode (design §4): "⚡ Warp" starts a game straight into play — it
//! resumes the current players' last game or starts one with their last
//! settings, skipping every menu.
//!
//! ```text
//! warpzone --warp <game> [--handoff <file>] [--players <id>,<id>,…]
//! ```
//!
//! is how a game switches to another one (`warpzone_kit::warp::switch_to`):
//! the launcher installs the target if needed (its game files must be on
//! this computer), starts it with
//!
//! ```text
//! <game> --warpzone-warp [--warpzone-handoff <file>] [--warpzone-players <id>,…]
//! ```
//!
//! and exits — or stays in the background when background mode is on. The
//! handoff file (written by the game that warps away) names the players,
//! their devices and the online room; the launcher passes it on untouched.

/// A warp the launcher was asked to do.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Request {
    pub game: String,
    pub handoff: Option<String>,
    /// Local account ids in seat order.
    pub players: Option<String>,
}

impl Request {
    /// The `--warp` request in a launcher command line, if there is one.
    pub fn from_args(args: &[String]) -> Option<Request> {
        let mut r: Option<Request> = None;
        let (mut handoff, mut players) = (None, None);
        let mut it = args.iter().peekable();
        while let Some(a) = it.next() {
            let (key, inline) = match a.split_once('=') {
                Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
                _ => (a.as_str(), None),
            };
            // A flag is never taken for a value (and stays to be read itself).
            let mut value = || inline.clone().or_else(|| it.next_if(|v| !v.starts_with("--")).cloned()).filter(|v| !v.is_empty());
            match key {
                "--warp" => r = value().map(|game| Request { game, ..Default::default() }),
                "--handoff" => handoff = value(),
                "--players" => players = value(),
                _ => {}
            }
        }
        r.map(|r| Request { handoff, players, ..r })
    }

    /// What the game gets on its command line.
    pub fn game_args(&self) -> Vec<String> {
        let mut v = vec!["--warpzone-warp".to_string()];
        if let Some(h) = &self.handoff {
            v.extend(["--warpzone-handoff".into(), h.clone()]);
        }
        if let Some(p) = &self.players {
            v.extend(["--warpzone-players".into(), p.clone()]);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_the_switch_command_line() {
        assert_eq!(Request::from_args(&args("--background")), None);
        assert_eq!(Request::from_args(&args("--warp")), None);
        let r = Request::from_args(&args("--warp brawler-port --handoff /h/warp/handoff-1.json --players primary,a1b2")).unwrap();
        assert_eq!(r, Request { game: "brawler-port".into(), handoff: Some("/h/warp/handoff-1.json".into()), players: Some("primary,a1b2".into()) });
        assert_eq!(r.game_args(), args("--warpzone-warp --warpzone-handoff /h/warp/handoff-1.json --warpzone-players primary,a1b2"));
        // Order does not matter, `=` works, a flag is never taken for a value.
        let r = Request::from_args(&args("--handoff=/f.json --warp=archers-port")).unwrap();
        assert_eq!((r.game.as_str(), r.handoff.as_deref()), ("archers-port", Some("/f.json")));
        assert_eq!(Request::from_args(&args("--warp --handoff x")), None);
        let r = Request::from_args(&args("--handoff --warp g")).unwrap();
        assert_eq!((r.game.as_str(), r.handoff), ("g", None));
        assert_eq!(Request::from_args(&args("--warp puzzle-port")).unwrap().game_args(), vec!["--warpzone-warp".to_string()]);
    }
}
