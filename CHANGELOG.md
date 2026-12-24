# Changelog

Each version starts with what changed for players, in plain words; details for
developers follow under `### Under the hood`.

## 0.3.86

- One release can hold several games, each with rules of its own: a change in
  one of them no longer separates the players of the others, and typing a
  room's code finds the right build by itself.

### Under the hood

- Rules numbers as lists: `rules` takes a string or a list (up to 32) in
  `FinaliseRequest`, `ReleaseInfo`, `ReleaseEntry`, `JoinRequest`,
  `JoinByCode`, the launcher's `Installed` and `Config`; one number is still
  written as a plain string, so older clients read it. Rooms, queue entries
  and replays keep one number; a build plays in a room when the room's number
  is in its list. Kept releases: the newest release of every number in any
  list. `wz publish --rules A --rules B`.
- `Heartbeat.rules`: the host changes the room's number (another game picked
  in the lobby; not in a ladder match). `GET /rooms?rules=a,b`.
- A join refused for its rules (`409 conflict`) names the room's `rules` and
  `game_version` in the body (`ErrorBody.room`); a code join without rules is
  not checked. Server feature `rules_lists`.
- Core: `Client::set_rules(list)` (`Some("7")` still works),
  `Client::select_rules`, `Client::playing_rules`, `Event::OtherRules`,
  `Error::Api.room`. C: `wz_set_rules` takes a comma-separated list,
  `wz_select_rules`, `WZ_EVENT_OTHER_RULES` (35).

## 0.3.85

- Games that release often can let neighbouring versions play together: when
  a room needs another build of the game, the launcher starts or fetches the
  right one by itself.
- Rooms can hold up to 256 players in games made for that.

### Under the hood

- Rules numbers: `rules` (1–40 of `A-Z a-z 0-9 . _ - +`) beside `game_version`
  in `CreateRoom`, `RoomInfo`, `JoinRequest`/`JoinByCode`, `QueueJoin`,
  `ReplayHeader`, `FinaliseRequest` and `ReleaseInfo`. A join with another
  rules number than the room's is `409`; the ladder buckets by rules number
  (else by version) and the match room carries it; `GET /rooms?version=&rules=`
  keeps the rooms a build can play in. Without a rules number on either side
  nothing changes. Core `Client::set_rules`, `Api::releases`,
  `Api::release_for_rules`, `warpzone_protocol::api::plays_together`; C
  `wz_set_rules`, `wz_release_for_rules`; `wz publish --rules`.
- Hosted releases: the newest release of every rules number keeps its files
  within `limits.kept_releases_mb_per_game` (2048 MB), pinned releases always
  (`POST /publish/{game}/{version}/pin`, `wz release pin|unpin`);
  `GET /games/{game}/releases` and `wz releases <game>` list them with what
  is kept. Installed builds remember their rules number; the launcher's join
  and watch start a build with the room's rules number.
- Descriptors may ask for `rooms.max_players` up to 256 (was 64); servers
  still allow at most `limits.max_room_players` (64 by default).

## 0.3.84

- No change for players: the public release builds for macOS run again.

### Under the hood

- Release workflow: the macOS job runs on `macos-15-intel` (on `macos-latest`
  GitHub cancelled it after it never got a runner), and the GitHub release no
  longer waits for it: without a macOS build it is published with the other
  assets, and re-running the failed jobs adds the macOS ones.

## 0.3.83

- Games show under their name which game's files they play ("Engine for …
  game files"), in the launcher and on the website, so a listing never reads
  as the original game.
- The website's "What makes a Warpzone game" page is now "Recommended
  features": what we recommend a game supports and what the library does for
  each, without rules on how a game must be made.

### Under the hood

- Descriptor key `plays` (up to 120 characters): the game whose files the
  engine plays. Servers leave it out for clients before 0.3.83.
- The website renders `docs/warpzone-game.md` and `docs/for-ai-agents.md` as
  the public repository has them: `public:omit` passages and their markers no
  longer show.
- Docs: the "legally clean" section, the provenance process and the porting
  playbook are no longer part of the public docs; dated change notes are
  gone everywhere; `[provenance]` is documented as optional (as the server
  has treated it); games are named by their engine with the game files they
  play. The determinism rules for replays and rollback are in
  docs/integration.md.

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
