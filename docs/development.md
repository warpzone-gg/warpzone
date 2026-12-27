# Development

## Layout

```text
crates/protocol   wire types, descriptors, tickets, UDP formats, mod resolver (pure logic)
crates/server     warpzone-server (axum + SQLite + UDP), website; tests/e2e.rs
crates/core       client: identity, API, NAT traversal, peer channels, mods, installer, game data, tunnel
crates/capi       libwarpzone (C ABI) and include/warpzone.h
crates/cli        wz
crates/launcher   warpzone (eframe/egui), generated artwork, Steam integration
games/            game descriptors
site/             website CSS and logo (compiled into the server)
assets/fonts/     Russo One for titles and artwork, a subset of Noto Sans SC for Chinese (both OFL)
deploy/           compose, Dockerfiles, nginx, config examples
examples/c/       a complete C client
docs/             this documentation
tools/            toolchain scripts
scripts/          LAN builds and deployment, new-game.sh
templates/        new-game: what a game starts from
```

## Toolchain

Everything needed to build lives in the repository directory; nothing is
installed system-wide:

```sh
bash tools/fetch-toolchain.sh            # Rust (pinned in rust-toolchain.toml) into .toolchain/
bash tools/fetch-toolchain.sh --cross    # + zig and cargo-zigbuild (musl, aarch64 glibc 2.27, mingw)
bash tools/fetch-xvfb.sh                 # a private Xvfb for headless launcher screenshots
. tools/env.sh                           # use them in this shell (also sets TMPDIR inside the tree)
```

`.toolchain/`, `target/` and `build/` are recreatable and ignored. On Linux
the launcher's controller support links `libudev`; when its `-dev` package is
missing, `fetch-toolchain.sh` adds a project-local pkg-config shim for the
system library.

## Build and test

```sh
cargo build --workspace
cargo test --workspace                       # unit tests + crates/server/tests/e2e.rs
cargo run -p warpzone-server -- check-games games
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
make -C examples/c                           # C example against libwarpzone.a
```

The end-to-end tests start the real server binary with a temporary config and
drive it with real clients over loopback: accounts and devices, hosting,
codes, knocking, direct and forced-relay encrypted traffic, ordered reliable
delivery, a rated ranked match, leaderboards, and mod upload → moderation →
resolve → sync.

### NAT test matrix

`scripts/nat-matrix.sh` (also part of `cargo test --workspace`:
`crates/server/tests/nat_matrix.rs`) puts each of two real clients behind an
emulated NAT and connects them through the real server, then checks the path
they settle on and reliable data both ways. The emulator
(`warpzone_core::natsim`, hooked in with `Client::emulate_nat`) replaces the
peer socket with a userspace NAT box: its own public IPv4 in 127.0.0.0/8, real
UDP sockets as mappings, RFC 4787 mapping and filtering — so it needs no root,
namespaces or nftables. Cases:

| | full-cone | restricted | port-restricted | symmetric |
|---|---|---|---|---|
| **full-cone** | direct | direct | direct | direct |
| **restricted** | | direct | direct | direct |
| **port-restricted** | | | direct | relay |
| **symmetric** | | | | relay |

plus IPv6 behind stateful firewalls (direct), dual-stack behind symmetric IPv4
NATs (direct over IPv6), dual-stack meets IPv6-only (direct), IPv4-only meets
IPv6-only (relay), and hosting/joining before STUN has answered (candidate
updates). A failing case names the side and the two NATs. Hairpinning and
mapping timeouts are not emulated.

## Pure-Rust crypto

Peer channels, identities and signatures (X25519, ChaCha20-Poly1305, HKDF,
Ed25519, SHA-2) are pure Rust in every build. HTTPS (rustls) needs a crypto
provider, chosen by a cargo feature on every crate:

```sh
cargo build --workspace                                                  # ring (C + assembly), the default
cargo build --workspace --no-default-features --features pure-rust-crypto  # RustCrypto, no ring at all
cargo tree -p warpzone-cli --no-default-features --features pure-rust-crypto -i ring   # prints nothing
```

`pure-rust-crypto` uses `rustls-rustcrypto` (RustCrypto's provider, still an
alpha and not audited), so `ring` stays the default and the release builds
use it. If both features are on, `pure-rust-crypto` is used. Every outgoing
HTTP request goes through `warpzone_core::http_config()` (server:
`http::http_config()`), which installs the chosen provider on the agent;
build agents from it, never with `ureq::get`/`ureq::Agent::config_builder()`
directly. Other C in the tree is unaffected (the server's bundled SQLite, the
launcher's system libraries).

A dependency's version requirement in a crate's `Cargo.toml` names the
oldest version whose API the code actually uses, not just the major version:
games copy warpzone-core into their `ext/warpzone` and resolve it against
their own `Cargo.lock`, so a requirement that is too loose lets a game build
against a version that lacks a method the code calls. When code starts using a
newer method, raise the requirement in the same commit.

## Running locally

```sh
cargo run -p warpzone-server -- --config dev/server.toml       # http://127.0.0.1:2998
export WARPZONE_SERVER=http://127.0.0.1:2998 WARPZONE_HOME=$PWD/build/home-a
cargo run -p warpzone-cli -- register DevA
cargo run -p warpzone-launcher
```

Launcher screenshots without a desktop: start your own `Xvfb` on a free
display and run `warpzone --screenshot-dir build/shots`.

## Static binaries

```sh
cargo zigbuild --release --target x86_64-unknown-linux-musl -p warpzone-server
cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.27 -p warpzone-capi
cargo zigbuild --release --target armv7-unknown-linux-musleabihf -p warpzone-server   # 32-bit, for a Raspberry Pi
```

## Releasing

1. Update `CHANGELOG.md` (`## <version>` — the release notes come from it)
   and the workspace version in `Cargo.toml`.
2. Tag `v<version>` and push. `.github/workflows/release.yml` builds, for
   `https://warpzone.gg`: `libwarpzone` (Linux x86_64 and aarch64, Windows
   x86_64 and i686, macOS universal, Android arm64/armv7/x86_64), `wz` (static
   Linux x86_64 and aarch64, Windows, macOS universal), the server (static
   Linux x86_64 and aarch64) and the launcher (Linux, Windows, macOS,
   Android), and publishes them with `SHA256SUMS` as the GitHub release.
3. Deploy: set `WARPZONE_VERSION` and `WARPZONE_SHA256` in the instance's
   `.env` or `docker-compose.override.yml`, `docker compose up -d --build`.

## Conventions

* The protocol crate is the contract; change API types there first, then the
  server, then `docs/api.md`.
* No chat, no free-text fields players can fill in: anything new that shows
  player-written text to other players needs moderation designed first. (A
  game may have its own chat between people who know each other, never in
  public or rated rooms: [recommended features](warpzone-game.md#chat).)
* Keep the game library small and poll-driven; nothing may call into game code.
