# Changelog

Each version starts with what changed for players, in plain words; details for
developers follow under `### Under the hood`.

## 0.3.80

- Android: the launcher's app id is now `gg.warpzone.launcher`. It installs
  beside a launcher from an earlier release instead of updating it: bring your
  player over with a link code (Settings), then remove the old one.

### Under the hood

- Android launcher sources moved to the Java package `gg.warpzone.launcher`;
  the switch intent's action is `gg.warpzone.launcher.WARP`.
  `WZ_ANDROID_APP_ID=<id> android/build.sh` builds the launcher under another
  application id that also takes `<id>.WARP`; the kit sends a switch without
  a package when no `gg.warpzone.launcher` is installed. The macOS bundle id
  is `gg.warpzone.launcher` too.
- `known_servers.json` serial 3: warpzone.gg has no alias names any more.

## 0.3.79

- Joining a room on the local network without a server works on computers
  with more than one network (Docker, a VPN): the join used to time out with
  "the host did not answer".

### Under the hood

- warpzone-core: a LAN guest accepts the host's `welcome` from the beacon's
  port at any address, not only from the beacon's source address.
- The macOS release job runs on `macos-latest`.

## 0.3.78

The first public release of the platform: the server, the launcher and the SDK
(`warpzone-protocol`, `warpzone-core`, `warpzone-kit`, and the C API
`libwarpzone`), as they run at [warpzone.gg](https://warpzone.gg).

- The launcher for Linux and the Steam Deck, Windows, macOS (new: a universal
  `Warpzone.app`) and Android, talking to `https://warpzone.gg`.
- warpzone.gg shows its public games to everyone. A beta key, entered in the
  launcher (Settings → About → Beta key; on Android Settings → Private beta)
  or on the website, shows the games of the private beta as well.

### Under the hood

- Releases are built by GitHub Actions on every `v*` tag: `libwarpzone` for
  Linux (x86_64, aarch64), Windows (x86_64, MinGW, with import libraries for
  MSVC and MinGW), macOS (universal) and Android (arm64-v8a, armeabi-v7a,
  x86_64); `wz` for Linux (static, x86_64 and aarch64), Windows and macOS; the
  launcher for every platform above.
- Server: `public_games`, `beta_key_file` and `beta_path` split every route
  into public and beta games; per-game publish tokens
  (`game_publish_tokens`) let a game's own CI publish only that game;
  `game_renames` moves players' data when a game gets a new id.
- `[feedback]` and `[fault_reports]` name the receiving project with
  `project` / `projects`.
- Documentation for putting a game on Warpzone:
  [docs/putting-a-game-on-warpzone.md](docs/putting-a-game-on-warpzone.md).
