//! # warpzone-kit
//!
//! What makes the [Warpzone baseline](https://warpzone.gg) cheap for every
//! game: engine-agnostic models and helpers that a game drives from its own
//! loop and draws in its own style. Nothing here opens a window, plays a sound
//! or calls back into game code, except for [`replay::ReplayGame`] from inside the
//! replay and spectator calls the game itself makes.
//!
//! | Module | What |
//! |---|---|
//! | [`seats`] | seats, controllers (local / remote / AI / idle), archon mode, pause reasons, late join, a deterministic snapshot |
//! | [`accounts`] | the per-seat account picker: cycle accounts, enter a link code, new account with an on-screen keyboard |
//! | [`input`] | input-mode tracker (controller / keyboard+mouse / touch) and the Xbox-style glyph rasteriser |
//! | [`sync`] | the loading / quit / after-session sync prompts as a state machine |
//! | [`warp`] | warp launch arguments, warp state per player set, game switching, the warp menu model |
//! | [`vanilla`] | vanilla mode: the original's look, nothing Warpzone adds (`--warpzone-vanilla`) |
//! | [`settings`] | the common settings every game reads (display, volumes) |
//! | [`bots`] | OpenSkill ratings for self-play, bot registry, a parallel headless match runner |
//! | [`achievements`] | per-seat achievements on the seat's account, offline journal |
//! | [`replay`] | `.wzreplay` recording, viewer, seek, resume with other players, stats and timeline |
//! | [`spectate`] | the delayed live stream for spectators and its receiver |
//! | [`i18n`] | Project Fluent catalogs for all the kit's text, and a game's own |
//! | `core_store` | (feature `core-sync`) the account and sync stores on `warpzone_core::accounts`/`sync` |
//!
//! Guide with code: `docs/kit.md` in the Warpzone repository.
//!
//! Determinism: everything a simulation may see ([`seats::SeatState`],
//! [`bots`] seeds) uses ordered collections only and never reads a clock.

pub mod accounts;
pub mod achievements;
pub mod bots;
#[cfg(feature = "core-sync")]
pub mod core_store;
pub mod i18n;
pub mod input;
pub mod replay;
pub mod seats;
pub mod settings;
pub mod spectate;
pub mod sync;
pub mod vanilla;
pub mod warp;
pub mod warp_ui;

pub use warpzone_core as core;

/// Errors of the kit's file and store operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    /// From warpzone-core (network, server answers).
    #[error("{0}")]
    Core(#[from] warpzone_core::Error),
    /// A `.wzreplay` file that cannot be read.
    #[error("{0}")]
    Replay(#[from] warpzone_protocol::replay::ReplayError),
    /// The player typed something that is not valid (a name, a code).
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Seconds since the Unix epoch, for the `updated_at`/`created` fields of
/// files and prompts. Never fed into a simulation.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
