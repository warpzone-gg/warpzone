//! How a game learns what the launcher (or an invite link) wants it to do.
//!
//! The launcher starts a game with
//!
//! * `--warpzone-join <room>` (or `--warpzone-join=<room>`): join that room.
//!   The launcher has already joined it with the same shared identity, so the
//!   game's join succeeds without a code. A room on another server than the
//!   player's own is `<server>/<room>` (`b.example.org/k3x9q2m7ab`);
//!   [`crate::client::Client::join`] takes either form.
//! * `--warpzone-host`: open the game's own host screen.
//! * `--warpzone-code <CODE>`: join a private game by its 6-letter code (the
//!   Android launcher has no account of its own, so it cannot look the code
//!   up first and hands it to the game). Together with `--warpzone-join` it
//!   is the code for that room (a listed room that wants its code).
//!
//! and sets `WARPZONE_LAUNCHED=1` and `WARPZONE_SERVER`. The environment
//! variables `WARPZONE_JOIN=<room>` and `WARPZONE_HOST=1` work too.
//! `WARPZONE_SPECTATE=1` next to a join means watching the room, not playing in
//! it; the launcher only sets it for games with `spectators = true`. Started to
//! host, a game finds what the player chose in the launcher in
//! `WARPZONE_HOST_OPTIONS`, the same JSON `wz_host` takes. On
//! Android the same arguments arrive as the string-array extra
//! `warpzone.args` of the launch intent. Once the player has a name there,
//! the Android launcher also passes its key as the string extra
//! `warpzone.identity`: give it to [`adopt_identity`] before creating the
//! client, so every Android game plays as that player (on the desktop all
//! games read the one shared identity file anyway).

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Intent {
    pub join: Option<String>,
    pub secret: Option<String>,
    pub host: bool,
    pub launched: bool,
    /// A private game's code (`--warpzone-code`), normalised.
    pub code: Option<String>,
    /// Watch the room in `join` instead of playing in it (`WARPZONE_SPECTATE=1`).
    /// Use [`crate::client::Client::join_spectator`] for it.
    pub spectate: bool,
}

/// Read the intent from command-line arguments and the environment.
pub fn from_args<S: AsRef<str>>(args: &[S]) -> Intent {
    let mut i = Intent { launched: std::env::var("WARPZONE_LAUNCHED").is_ok_and(|v| v == "1"), ..Default::default() };
    let mut it = args.iter().map(|s| s.as_ref());
    let mut link_spectates = false;
    while let Some(a) = it.next() {
        if a == "--warpzone-join" {
            i.join = it.next().map(String::from);
        } else if let Some(v) = a.strip_prefix("--warpzone-join=") {
            i.join = Some(v.into());
        } else if a == "--warpzone-host" {
            i.host = true;
        } else if a == "--warpzone-code" {
            i.code = it.next().map(warpzone_protocol::names::normalize_code).filter(|c| !c.is_empty());
        } else if let Some(v) = a.strip_prefix("--warpzone-code=") {
            i.code = Some(warpzone_protocol::names::normalize_code(v)).filter(|c| !c.is_empty());
        } else if !a.starts_with("--")
            && let Some((room, secret)) = parse_invite(a)
        {
            i.join = Some(room);
            i.secret = secret;
            link_spectates |= invite_spectates(a);
        }
    }
    if i.join.is_none()
        && let Ok(r) = std::env::var("WARPZONE_JOIN")
        && !r.is_empty()
    {
        i.join = Some(r);
    }
    if std::env::var("WARPZONE_HOST").is_ok_and(|v| v == "1") {
        i.host = true;
    }
    i.spectate = std::env::var("WARPZONE_SPECTATE").is_ok_and(|v| v == "1");
    // A join value may itself be an invite link.
    if let Some(j) = i.join.clone()
        && let Some((room, secret)) = parse_invite(&j)
    {
        link_spectates |= invite_spectates(&j);
        i.join = Some(room);
        i.secret = secret.or(i.secret);
    }
    i.spectate |= link_spectates;
    i
}

/// Make `seed_hex` (the `warpzone.identity` extra of the Android launcher)
/// this game's identity: written to the identity file unless it is already
/// the one there. A different key that was there is kept as
/// `identity.key.old`. Returns whether the key changed; call it before the
/// client is created, which reads the identity once.
pub fn adopt_identity(seed_hex: &str) -> std::io::Result<bool> {
    adopt_identity_at(&crate::paths::identity_file(), seed_hex)
}

/// The Android launcher's players (its `warpzone.players` extra, launcher
/// 0.3.26+: a JSON array of `{"seed", "name", "account_id", "server"}`, the
/// current player first), so the game shows the same accounts as the
/// launcher: the first becomes the primary account as with
/// [`adopt_identity`], the others further accounts with their names
/// ([`crate::accounts::Accounts::adopt_roster`]). Use it instead of
/// `adopt_identity` when the extra is there. Returns whether the primary
/// key changed (recreate the client then).
pub fn adopt_players(json: &str) -> crate::Result<bool> {
    let players: Vec<crate::accounts::RosterPlayer> =
        serde_json::from_str(json).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("warpzone.players: {e}")))?;
    crate::accounts::Accounts::open().adopt_roster(&players)
}

pub(crate) fn adopt_identity_at(path: &std::path::Path, seed_hex: &str) -> std::io::Result<bool> {
    let seed: [u8; 32] = hex::decode(seed_hex.trim())
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a Warpzone identity"))?;
    let new = crate::identity::Identity::from_seed(seed);
    if let Ok(old) = std::fs::read_to_string(path) {
        if old.trim().eq_ignore_ascii_case(seed_hex.trim()) {
            return Ok(false);
        }
        let mut keep = path.as_os_str().to_owned();
        keep.push(".old");
        std::fs::rename(path, keep)?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    new.save(path)?;
    // The old player's sync cache and settings go to the shelf now, before
    // the game opens a store (`Accounts` notices the new key).
    if let Some(home) = path.parent() {
        let _ = crate::accounts::Accounts::at(home).list();
    }
    Ok(true)
}

/// An invite link → (room, secret). The room names its server when the link
/// does (`<server>/<room>`, see [`crate::federation::parse_room_ref`]):
///
/// * `warpzone://join/<server>/<room>#<secret>` (servers with federation),
/// * `warpzone://join/<room>#<secret>` (the room is on the player's own server),
/// * `https://<server>/join/<room>#<secret>` (the website's join page).
///
/// Any of them may carry `?as=spectator` before the `#` (0.3.94): a link to
/// watch, see [`invite_spectates`].
pub fn parse_invite(s: &str) -> Option<(String, Option<String>)> {
    let s = s.trim();
    let (head, hash) = s.split_once('#').map(|(h, x)| (h, Some(x))).unwrap_or((s, None));
    let without_query = head.split_once('?').map(|(h, _)| h).unwrap_or(head);
    let s = &match hash {
        Some(x) => format!("{without_query}#{x}"),
        None => without_query.to_string(),
    };
    let (server, rest) = match s.strip_prefix("warpzone://join/") {
        Some(rest) => (None, rest),
        None => {
            let (scheme, r) = s.split_once("://")?;
            let (site, rest) = r.split_once("/join/")?;
            (Some(warpzone_protocol::federation::authority(&format!("{scheme}://{site}"))?), rest)
        }
    };
    let (room, secret) = match rest.split_once('#') {
        Some((r, s)) => (r, Some(s.to_string()).filter(|s| !s.is_empty())),
        None => (rest, None),
    };
    let room = match server {
        Some(server) => format!("{server}/{}", room.trim_end_matches('/')),
        None => room.to_string(),
    };
    let (server, id) = crate::federation::parse_room_ref(&room)?;
    Some((server.map(|s| format!("{s}/{id}")).unwrap_or(id), secret))
}

/// Whether an invite link asks to watch rather than play
/// (`…/join/<room>?as=spectator#<secret>`, 0.3.94).
pub fn invite_spectates(s: &str) -> bool {
    let head = s.trim().split('#').next().unwrap_or("");
    head.split_once('?').is_some_and(|(_, q)| q.split('&').any(|p| p == "as=spectator"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites() {
        assert_eq!(parse_invite("warpzone://join/ab12cd#s3"), Some(("ab12cd".into(), Some("s3".into()))));
        assert_eq!(parse_invite("https://warpzone.example.org/join/ab12cd"), Some(("warpzone.example.org/ab12cd".into(), None)));
        assert_eq!(parse_invite("warpzone://join/../x"), None);
        assert_eq!(parse_invite("warpzone://join/B.example:3182/ab12cd#s3"), Some(("b.example:3182/ab12cd".into(), Some("s3".into()))));
        assert_eq!(parse_invite("warpzone://join/b.example/ab12cd/"), Some(("b.example/ab12cd".into(), None)));
        assert_eq!(parse_invite("warpzone://join/a/b/c"), None);
        assert_eq!(parse_invite("ftp://x/join/ab"), None);
        assert_eq!(parse_invite("warpzone://join/ab12cd?as=spectator#s3"), Some(("ab12cd".into(), Some("s3".into()))));
        assert_eq!(parse_invite("https://warpzone.example.org/join/ab12cd?as=spectator"), Some(("warpzone.example.org/ab12cd".into(), None)));
        assert!(invite_spectates("https://warpzone.example.org/join/ab12cd?as=spectator#s"));
        assert!(!invite_spectates("warpzone://join/ab12cd#as=spectator"));
        assert!(!invite_spectates("warpzone://join/ab12cd"));
    }

    #[test]
    fn adopts_the_launchers_identity() {
        let dir = std::env::temp_dir().join(format!("wz-adopt-{}", std::process::id()));
        let p = dir.join("identity.key");
        let own = crate::identity::Identity::load_or_create(&p).unwrap();
        let seed = "11".repeat(32);
        assert!(adopt_identity_at(&p, &seed).unwrap());
        assert!(!adopt_identity_at(&p, &seed).unwrap());
        assert_eq!(crate::identity::Identity::load_or_create(&p).unwrap().public_hex(), crate::identity::Identity::from_seed([0x11; 32]).public_hex());
        let old = crate::identity::Identity::load_or_create(&dir.join("identity.key.old")).unwrap();
        assert_eq!(old.public_hex(), own.public_hex());
        assert!(adopt_identity_at(&p, "nope").is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn args() {
        let i = from_args(&["game", "--warpzone-join", "room1", "--warpzone-host"]);
        assert_eq!(i.join.as_deref(), Some("room1"));
        assert!(i.host);
        let i = from_args(&["game", "--warpzone-join=warpzone://join/r2#sec"]);
        assert_eq!((i.join.as_deref(), i.secret.as_deref()), (Some("r2"), Some("sec")));
        let i = from_args(&["game", "warpzone://join/b.example/r3#s"]);
        assert_eq!((i.join.as_deref(), i.secret.as_deref()), (Some("b.example/r3"), Some("s")));
        let i = from_args(&["game", "--warpzone-code", "k7qm3x"]);
        assert_eq!((i.join, i.code.as_deref()), (None, Some("K7QM3X")));
        let i = from_args(&["game", "--warpzone-join=https://warpzone.example.org/join/r4?as=spectator#s"]);
        assert_eq!((i.join.as_deref(), i.secret.as_deref(), i.spectate), (Some("warpzone.example.org/r4"), Some("s"), true));
    }
}
