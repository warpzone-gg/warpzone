//! # warpzone-core
//!
//! The client side of Warpzone, shared by the C library (`warpzone-capi`), the
//! CLI (`wz`) and the launcher. Games written in Rust can use it directly.
//!
//! | Module | What |
//! |---|---|
//! | [`paths`] | the shared data directory (identity, mods, installed games) |
//! | [`identity`] | the device's Ed25519 key, recovery codes |
//! | [`accounts`] | several local accounts per machine (one per seat), link codes, per-game player settings |
//! | [`sync`] | settings, progress and savegames synced to the account; offline journal |
//! | [`achievements`] | achievements per account and game; offline journal |
//! | [`api`] | blocking HTTP client for every API route, with automatic login |
//! | [`net`] | UDP: STUN, hole punching, relay fallback, encrypted peer channels |
//! | [`client`] | the game-facing session: rooms, peers, ladder, events |
//! | [`modstore`] | installing lockfiles, validating enabled mods |
//! | [`gamedata`] | finding the player's original game data (Steam, GOG, Downloads, ...) |
//! | [`griddb`] | SteamGridDB artwork, looked up at run time and cached |
//! | [`install`] | installing and updating games from their releases |
//! | [`publish`] | putting a release on a server that hosts them |
//! | [`template`] | tier-0 launch-file templates |
//! | [`tunnel`] | tier-0 tunnel: a game's own UDP traffic over Warpzone |
//! | [`launch`] | how a game learns that the launcher started it |
//! | [`feedback`] | crash, problem and idea reports |
//! | [`federation`] | other servers: known servers, rooms/codes/invites elsewhere, guest logins |
//!
//! Threads: [`client::Client`] runs two service threads (HTTP requests and the
//! event long-poll). Peer traffic is processed on the caller's thread in
//! [`client::Client::poll`]; nothing ever calls back into game code.

pub mod accounts;
pub mod achievements;
pub mod api;
pub mod beta;
pub mod client;
pub mod controllers;
pub mod federation;
pub mod feedback;
pub mod gamedata;
pub mod griddb;
pub mod identity;
pub mod install;
pub mod lan;
pub mod launch;
pub mod localtime;
mod lockfile;
pub mod modstore;
pub mod natsim;
pub mod net;
pub mod paths;
pub mod prereview;
pub mod publish;
pub mod sync;
pub mod template;
pub mod transfer;
pub mod tunnel;

pub use warpzone_protocol as protocol;

/// The instance games and tools use unless configured otherwise
/// (`WARPZONE_SERVER` at run time). Ecosystems that run their own instance set
/// it when building: `WARPZONE_DEFAULT_SERVER=https://play.example.org cargo build`.
pub const DEFAULT_SERVER: &str = match option_env!("WARPZONE_DEFAULT_SERVER") {
    Some(s) => s,
    None => "https://warpzone.gg",
};

/// This build was made for an instance of its own (`WARPZONE_DEFAULT_SERVER`).
/// Such a build may take the launcher itself from that server's hosted release
/// and believe the hash it states. The project's own builds never do: their
/// launcher updates are checked against GitHub.
pub const OWN_DEFAULT_SERVER: bool = option_env!("WARPZONE_DEFAULT_SERVER").is_some();

/// Whether this build talks to other servers: `WARPZONE_FEDERATION=off` when
/// building leaves out the known-servers refresh and the server lists, for an
/// instance that stays on a private network.
pub const FEDERATION: bool = match option_env!("WARPZONE_FEDERATION") {
    Some(v) => !matches!(v.as_bytes(), b"off"),
    None => true,
};

/// Agent configuration for every HTTP client of this crate: TLS uses the crypto
/// provider the build chose (feature `ring`, the default, or
/// `pure-rust-crypto`, which wins when both are on).
pub fn http_config() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    let config = ureq::Agent::config_builder().middleware(offline_guard);
    #[cfg(feature = "pure-rust-crypto")]
    let config =
        config.tls_config(ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls_rustcrypto::provider())).build());
    config
}

static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The offline/dev switch: `WARPZONE_OFFLINE=1` at run time (anything but
/// empty or `0`), or [`set_offline`]. While it is on, every HTTP request of
/// this crate to a host that is not on this machine or the local network
/// fails as unreachable before it leaves the machine — so a game's tests and
/// dev runs never register accounts or host rooms on a public instance. LAN
/// play and a test server on 127.0.0.1 keep working; the client falls back to
/// its offline (LAN) mode as when the network is down.
pub fn offline() -> bool {
    OFFLINE.load(std::sync::atomic::Ordering::Relaxed) || std::env::var("WARPZONE_OFFLINE").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Turn the offline/dev switch on or off for this process (see [`offline`]);
/// the environment variable still counts while this is off.
pub fn set_offline(on: bool) {
    OFFLINE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A host on this machine or the local network: `localhost`, loopback,
/// private, link-local and unique-local addresses, `*.local`.
pub fn is_local_host(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") {
        return true;
    }
    match h.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified(),
        Ok(std::net::IpAddr::V6(a)) => {
            a.is_loopback() || a.is_unspecified() || (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

fn offline_guard(mut req: ureq::http::Request<ureq::SendBody>, next: ureq::middleware::MiddlewareNext) -> std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    beta::add(&mut req);
    if offline() && !req.uri().host().is_some_and(is_local_host) {
        log::debug!("offline (WARPZONE_OFFLINE): not sending to {}", req.uri().host().unwrap_or("?"));
        return Err(ureq::Error::ConnectionFailed);
    }
    next.handle(req)
}

#[cfg(not(any(feature = "ring", feature = "pure-rust-crypto")))]
compile_error!("warpzone-core needs a TLS crypto provider: feature `ring` (default) or `pure-rust-crypto`");

/// Other names of the default instance, tried in order when it cannot be
/// reached at all (name not resolving, connection or TLS failing): none at
/// present; a server that moves keeps its old name here for a while.
pub const FALLBACK_SERVERS: &[&str] = &[];

/// Server URL from `WARPZONE_SERVER`, else [`DEFAULT_SERVER`].
pub fn server_url() -> String {
    let url = std::env::var("WARPZONE_SERVER").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_SERVER.to_string());
    // A server that moved to another domain: the signed known_servers.json says where.
    federation::current_url(&url)
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The server answered with an error body.
    #[error("{message}")]
    Api {
        status: u16,
        code: String,
        message: String,
        /// A join refused for its rules: what the room plays.
        room: Option<warpzone_protocol::api::RoomRules>,
    },
    #[error("network: {0}")]
    Network(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn code(&self) -> &str {
        match self {
            Error::Api { code, .. } => code,
            Error::Network(_) => "network",
            Error::Io(_) => "io",
            Error::Other(_) => "other",
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod offline_tests {
    #[test]
    fn local_hosts() {
        for h in ["localhost", "127.0.0.1", "[::1]", "192.168.1.20", "10.0.0.2", "172.20.1.1", "fe80::1", "fd00::5", "deck.local"] {
            assert!(super::is_local_host(h), "{h}");
        }
        for h in ["warpzone.gg", "8.8.8.8", "172.32.0.1", "[2001:db8::1]", "local.example.org"] {
            assert!(!super::is_local_host(h), "{h}");
        }
    }

    #[test]
    fn offline_refuses_public_hosts_before_sending() {
        super::set_offline(true);
        let agent: ureq::Agent = super::http_config().build().into();
        let e = agent.get("https://warpzone.gg/api/v1/info").call().unwrap_err();
        assert!(matches!(e, ureq::Error::ConnectionFailed), "{e:?}");
        // A local server is still asked: nothing listens on port 9, so the
        // connection is refused by the OS, an I/O error, not the guard's.
        let e = agent.get("http://127.0.0.1:9/").call().unwrap_err();
        assert!(!matches!(e, ureq::Error::ConnectionFailed), "{e:?}");
        super::set_offline(false);
    }
}
