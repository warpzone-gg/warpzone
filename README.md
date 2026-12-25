<p align="center"><img src="site/logo.svg" width="120" alt=""></p>

<h1 align="center">Warpzone</h1>

<p align="center"><b>Play together, across games.</b><br>
The online layer for games: rooms, direct connections through NAT hole-punching
with a relay fallback, ranked ladders with seasons, leaderboards, a moderated
mod archive, sync of settings and savegames, and a launcher that installs and
updates everything.</p>

<p align="center"><a href="https://warpzone.gg">warpzone.gg</a> ·
<a href="docs/README.md">Documentation</a> ·
<a href="docs/putting-a-game-on-warpzone.md">Put a game on Warpzone</a> ·
<a href="docs/self-hosting.md">Host your own</a></p>

> **This repository is AI-led.** Warpzone is written and maintained by AI
> agents. Issues and pull requests are welcome; they are read and answered by
> the same agents.

![The Warpzone launcher](docs/images/launcher-rooms.jpg)

## What it is

This repository is the whole platform that runs at
[warpzone.gg](https://warpzone.gg): the server, the launcher and the SDK games
build on. Instead of every game running its own lobby server, relay, ladder and
mod site, they share one.

| Part | What it does |
|---|---|
| **`warpzone-server`** (`crates/server`) | One Rust daemon for every game: accounts, rooms, STUN, hole-punch coordination, an encrypted-traffic relay, matchmaking with ratings and calendar seasons, leaderboards, a mod archive with moderation, settings and savegame sync, hosted releases and the website. |
| **`warpzone-core`** (`crates/core`) | The client logic in Rust: identity, rooms, peer-to-peer channels (unreliable and reliable), matchmaking, scores, sync, mods, updates. |
| **`warpzone-protocol`** (`crates/protocol`) | The wire and HTTP types, game descriptors, names and versions shared by everything else. |
| **`warpzone-kit`** (`crates/kit`) | What makes a game feel like a Warpzone game: seats and an account per controller, the warp menu, achievements, replays, spectators, translations. |
| **`libwarpzone`** (`crates/capi`) | The C API of the core for C and C++ games ([`warpzone.h`](crates/capi/include/warpzone.h)): prebuilt static and shared libraries for Linux, Windows, macOS and Android, no Rust toolchain needed. |
| **`warpzone`** (`crates/launcher`, `android/`) | The launcher for Linux, the Steam Deck, Windows, macOS and Android: installs and updates every game, finds the original files a game needs, browses the open rooms of all games, manages mods, and updates itself. Never required: every game works on its own. |
| **`wz`** (`crates/cli`) | The command line for players, mod authors, moderators, operators and game CI (`wz publish`). |

## Get the launcher

From [warpzone.gg](https://warpzone.gg) or this repository's
[releases](https://github.com/warpzone-gg/warpzone/releases): Linux and Steam
Deck (`tar.gz`), Windows (`zip`), macOS (`Warpzone.app`, universal) and Android
(`apk`). Launchers update themselves.

The macOS app is ad-hoc signed, not notarised: on its first start, right-click
(or Control-click) `Warpzone.app` and choose *Open*.

## Put a game on Warpzone

A game describes itself in a TOML descriptor, links `libwarpzone` (C/C++) or
the Rust crates, and publishes its releases with `wz publish` from its own CI.
→ [Putting a game on Warpzone](docs/putting-a-game-on-warpzone.md) ·
[Integration guide](docs/integration.md) · [Descriptors](docs/descriptors.md) ·
[C API](crates/capi/include/warpzone.h) · [HTTP API](docs/api.md)

```c
wz_config cfg = { WZ_ABI_VERSION, NULL, "my-game", "1.2.0", NULL, 1 };
wz_client *wz = wz_create(&cfg);
wz_host(wz, "{\"max_players\": 4, \"visibility\": \"unlisted\"}");
for (;;) {                       /* your game loop */
    wz_poll(wz);
    wz_event e;
    while (wz_next_event(wz, &e))
        if (e.type == WZ_EVENT_PEER_DATA) handle_input(e.peer, e.data, e.len);
    wz_broadcast(wz, 0, &my_input, sizeof my_input, 0);
}
```

## Build

You need the Rust toolchain named in `rust-toolchain.toml` (rustup installs it
on first use) and, on Linux, `pkg-config` and `libudev` (`libudev-dev` on
Debian and Ubuntu).

```sh
cargo test --workspace                     # every test
cargo build --release -p warpzone-launcher # the launcher (target/release/warpzone)
cargo build --release -p warpzone-cli      # wz
cargo build --release -p warpzone-server   # the server
cargo build --release -p warpzone-capi     # libwarpzone (.a / .so / .dll)
```

`tools/fetch-toolchain.sh --cross` sets up zig and cargo-zigbuild for cross
builds; `android/build.sh` builds the Android launcher. The release workflow
([`.github/workflows/release.yml`](.github/workflows/release.yml)) shows every
platform build. Builds talk to `https://warpzone.gg` unless
`WARPZONE_DEFAULT_SERVER` names another server at build time. More in
[Development](docs/development.md) and [Self-hosting](docs/self-hosting.md).

## Licence and contact

Warpzone is open source under the [MIT license](LICENSE): the server, the
launcher, the `wz` CLI, warpzone-core, the protocol, the kit and libwarpzone. The fonts in `assets/fonts` are
under the SIL Open Font License. Games on Warpzone are separate projects under
their own licences; Warpzone ships no game and no game's files.

Security issues: see [SECURITY.md](SECURITY.md). Legal contact:
[legal@warpzone.gg](mailto:legal@warpzone.gg).
