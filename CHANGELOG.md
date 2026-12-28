# Changelog

Each version starts with what changed for players, in plain words; details for
developers follow under `### Under the hood`.

## 0.3.101

- Friends: besides online and invisible you can now be **away**. Friends still
  see you are there, with an amber dot and "away", but know not to expect a
  quick answer. The launcher's *Friends* tab chooses between *Online*, *Away*
  and *Invisible*; away ends when you change it or go offline.

### Under the hood

- `PUT /presence` takes `"away"` (absent: unchanged); `FriendInfo`,
  `FriendList` and the `friend_presence` event carry `away` (left out when
  false, so older clients and servers work together). It is kept in memory
  only and ends with the account's presence.
- warpzone-core `Client::set_away`, `Event::FriendPresence { away }`;
  libwarpzone `wz_set_away`, `"away"` in `WZ_EVENT_FRIEND_PRESENCE`;
  `wz friends away`, and `wz friends` shows it.
- Guidelines: three states with the same words everywhere
  ([friends](docs/warpzone-game.md#8-friends-and-achievements)).

## 0.3.100

- Replays: a game may give its recordings a file ending of its own (such as
  `.wuselreplay`). The launcher lists those beside `.wzreplay` files, and opens
  any recording it is started with, whatever its name.

### Under the hood

- Descriptor `[replays] extension` (one word, lowercase letters and digits):
  the launcher lists `replays/<game>/` by it and by `.wzreplay`, and the server
  names downloads (`GET /replays/{id}/file`) with it. Launchers before 0.3.100
  get the descriptor without it.
- warpzone-kit: `replay::set_extension`, `extension`, `local_files_ending`;
  `new_local_file` writes the game's ending, `local_files` lists it and
  `.wzreplay`. warpzone-protocol: `replay::EXTENSION`, `is_replay`,
  `is_replay_file` (by the first bytes).
- `GET /games` for old launchers: `provenance.sources` (0.3.98) and
  `achievements.goal`/`series` (0.3.92) are now taken out of each game of the
  list too, not only of a single game.
- Guidelines: [file endings](docs/warpzone-game.md#file-endings) for
  savegames, maps and recordings.

## 0.3.99

- Games built before 0.3.98 that send files with a report find their way to
  upload them again, instead of sending the same empty report over and over.

### Under the hood

- `POST /api/v1/feedback` answers a new report with its key twice:
  `upload_key` and, for game builds written against an earlier draft, `upload`
  (same string; it goes again in a later version). Without it those builds
  found no key and posted a new "Files of report N" report again and again.
- Feedback forwarding: a report titled "Files of report …" that has no files
  when it is passed on is kept in the database but not forwarded.

## 0.3.98

- Android: a Warpzone launcher built for its own server (under another app id)
  could not update to 0.3.97: Android called the download "not a valid APK".
  This version installs again.
- Replays: the launcher plays a replay with any installed build of the game
  that has the same rules, instead of fetching the exact old version.
- Reports you send from a game can now carry the picture, log or replay you
  chose to add, so the people who make the game see what you saw.
- Games now know whether you allowed crash reports in the launcher.
- Game pages can show "Direct play": games that play over the local network
  or a typed address without any service.

### Under the hood

- `android/build.sh`: with `WZ_ANDROID_APP_ID`, the extra `<id>.WARP` action
  went into the `<queries>` intent added in 0.3.97 as well; an `<intent>` there
  takes one action at most, so Android refused the APK. Now only the
  activity's filters get it, and the build stops if `<queries>` has it.
- Launcher: a replay header with `rules` starts the current build when it has
  that rules number, else an installed one, else the newest the server keeps
  for it (`release_for_rules`); only without `rules` the exact `game_version`.
- Docs, the guidelines for games brought in line with the reference game:
  one program for everybody with GitHub-hosted files (`--files-at`, also in the
  CI example of putting-a-game-on-warpzone.md, which no longer uploads every
  file twice); nothing goes to Warpzone before the player says yes
  (`wz_create` after it); a game's own updater only where nobody else installed
  the copy (Android: the installing package); complete without the launcher;
  rules numbers for rooms, queues and replays — ladder.md said queues go by
  version, the server has matched by rules number since rules numbers came.
  Then: sync with one switch instead of prompts, crash-report consent, chat
  only between people who know each other, two ways to handle a dropped
  player, who may watch by default, presets and shared/personal options,
  common settings and warp only when the launcher started the game, a
  project's own logo as icon, "at least" six languages, and a section of good
  practice from the reference game (warpzone-game.md §11).
- Feedback files: `POST /feedback` answers a new report with `upload_key`;
  `PUT /feedback/{id}/files/{name}` (header `x-upload-key`, within an hour, 6
  files, 16 MiB each, 24 MiB in all, 1 GiB for all reports, kept 30 days);
  `GET /feedback/{id}/files[/{name}]` with the game's publish token,
  `wz feedback files <id> [DIR]`. Feature `feedback_files`,
  `limits.feedback_files`. A new report is passed on after
  `[feedback] forward_after_s` (90) and names its files.
- The desktop launcher passes `WARPZONE_CRASH_REPORTS` (`1`/`0`) to games.
- `[features] online_direct`; `online_native` means the original program's
  own online play only. `[provenance] method = "port"` with `sources`
  (`{ url, licence }`), stripped for clients before 0.3.98.

## 0.3.97

- Android: *Update games automatically* now only updates games Warpzone
  installed. A game you installed yourself, from GitHub or elsewhere, keeps
  updating the way it did; its page still offers *Update*, and once you use
  it, Warpzone looks after that game from then on.
- Android: when a game moved to a new app, its page tells you if the older
  app is still on your device (with its own saves) and opens Android's page
  for it. An older release that is still the old app is no longer installed
  in its place.

### Under the hood

- Android launcher: `autoUpdate` passes over a game unless `Game.ours()`
  (installing package is this launcher, or any app taking
  `gg.warpzone.launcher.WARP`, now also in `<queries>`); before Android 11
  through `getInstallerPackageName`. `Installer.install` takes the expected
  package (`launch.exec.android`) and refuses an APK built as another.
- Descriptors: `launch.android_earlier`, the game's earlier Android package
  names (checked as package names, not the current one).

## 0.3.96

- A game that is busy for a while — a big match opening on a slow computer —
  no longer drops out of its room: the others keep seeing it there, as a
  player, a spectator or the host, and nothing they sent meanwhile is lost.

### Under the hood

- `warpzone-core`: once the game has not called `poll` for 0.1 s, a keeper
  thread drives the peer transport and the host's heartbeats; `poll` hands
  over what came in. `Client::set_hang_limit` / `wz_set_hang_limit` (default
  300 s, 0: off): past it the game counts as hung and the room sees it go.

## 0.3.95

- The launcher no longer shows dark text on its dark panels when the
  computer is set to light mode: it keeps its own dark look either way.

### Under the hood

- The launcher pins egui's theme to dark and gives both themes its visuals
  (`set_visuals` alone styled only the theme active before the first frame).

## 0.3.94

- A link can now open a running game to watch: on the website,
  `/join/<room>?as=spectator` opens the launcher and the game as a
  spectator.
- Replays have a page of their own, `/replay/<id>`: it says what the replay
  is and opens it in the launcher, which fetches it and starts the right
  version of the game, or offers the file to download.
- Lists of replays can say more: who won, the map, the mode or ladder queue,
  the season and how long the game took, as far as the game tells.
- Games' own websites can show the best achievement collectors and who is
  climbing the ladder.
- Games whose builds are in a public GitHub release are now downloaded from
  there, checked against the same fingerprint as before. Warpzone no longer
  keeps a second copy, and every such version stays installable.

### Under the hood

- `GET /games/{game}/achievements/leaders?limit=` (feature
  `achievement_leaders`): rank, username, points, earned; the same points
  share a rank, games without points rank by the number earned.
- `ReplayInfo` gains `winner`, `map`, `mode`, `queue`, `season`,
  `duration_s` and `metadata` (feature `replay_details`). The header takes
  `map`, `mode` and `metadata`; the upload `?winner=0,2`
  (`Api::upload_replay_won`, `wz_replay_upload_won`); a rated match's replay
  shows the winner of its result. New `replays` columns (`tick_rate`, `map`,
  `mode`, `metadata`, `winner`), added on start.
- Standings carry `change_7d` (feature `ladder_trend`), from `match_ratings`.
- `?as=spectator` in invite links (feature `spectator_links`):
  `launch::invite_spectates`, `Intent::spectate` from a link, the launcher's
  `open_invite(.., watch)`. `/replay/{id}` (feature `replay_links`); the
  launcher opens `https://<server>/replay/<id>#<token>` links too.
- Hosted release files elsewhere (feature `release_files_elsewhere`):
  `POST /publish/{game}/{version}/external` (`wz publish --files-at <GitHub
  release download address>`, also with `--add`) states a file by name, size
  and hash, the server checks the size there and stores none;
  `POST /publish/{game}/{version}/files-at` (`wz release files-at`) moves a
  published release's files there after checking each hash. `AssetInfo.url`
  names the file there; the old route redirects. Such releases are never
  pruned; a daily check drops files gone from there. `release_files_at` in
  the config (default `https://github.com/`), `ReleaseEntry.elsewhere`.
- Rust code that builds a `ReplayHeader` without `..Default::default()`
  needs the three new fields; a `publish::Release` literal needs `files_at`,
  and `publish::add` takes `files_at`.

## 0.3.93

- Warpzone itself is open source, and the website now says so: "Warpzone is
  open source (MIT)" at the bottom of every page and beside the launcher's
  downloads. Every part of Warpzone (server, launcher, `wz`, core, protocol,
  kit, libwarpzone) is now under the MIT license alone. The games decide
  their own licenses; the site does not call them open source.

### Under the hood

- Licence: `MIT` in the workspace Cargo.toml (was `MIT OR Apache-2.0`), one
  `LICENSE` file (MIT) instead of LICENSE-MIT and LICENSE-APACHE, in the
  repository and in every launcher, `wz`, server and libwarpzone package.
  The new-game template keeps its own licence files (a game's choice).
- `web-open-source` (six languages) in the footer of both faces, linking
  `source_url`; `web-launcher-source` reworded. The legal page no longer says
  the service connects players of "open-source games".

## 0.3.92

- The launcher's downloads on the website link to its source code and all
  its releases on GitHub.
- Achievements can count towards a goal ("win 100 matches"), come in levels,
  and the launcher shows how far you are ("locked · 3 / 10"). Your profile
  adds up the points you earned and can show off up to five achievements, and
  games can show how rare each one is.

### Under the hood

- Descriptor `[[achievements]]` `goal` and `series`; `progress` in
  `POST /games/{game}/achievements` (feature `achievement_progress`);
  `progress`, `points` and `showcase` in `GET /accounts/{name}/achievements`;
  `PUT /accounts/me/achievements/showcase`; `GET /games/{game}/achievements/stats`.
  Kit `Achievements::progress` / `progress_seat` / `progress_of`, C
  `wz_achievement_progress`, `wz_achievement_progress_seat`,
  `wz_achievement_progress_get`, `wz_achievements_stats`. Clients before
  0.3.92 get descriptors without `goal` and `series`.
- `web-launcher-source` (all six languages) under the launcher's downloads on
  the start page and `/download`, linking `source_url`.

## 0.3.91

- Games can show since when a friend's account exists, or that of someone who
  sent you a friend request, without asking the server once per person.

### Under the hood

- `FriendInfo` and `FriendRequestInfo` (`GET /api/v1/friends`,
  `WZ_EVENT_FRIENDS`, `wz_friends_list`) carry `account_created`: when that
  account was created (Unix time, the profile's `created`); absent from older
  servers, 0 in Rust then.

## 0.3.90

- For a game whose files from another game are optional, the launcher still
  offers "Files elsewhere?" to point it at your copy while it has not found
  one, and the game's page still says it finds your own files if you have them.

### Under the hood

- `GameState::data_missing()` (any data block with nothing found, optional
  or not) decides the "Files elsewhere?" row instead of `!data_ready()`;
  `web-how-to-play-data-optional` for games whose data blocks are all optional.

## 0.3.89

- A game can now be offered on a system it has no build for in its newest
  version: the launcher then offers the newest version that has one, instead
  of saying there is no build for your system. A build that comes a few
  minutes after the others (such as macOS) is added to the same version.

### Under the hood

- `wz publish <game> <version> --add <assets…>`: adds to a published hosted
  version a file for a platform of the descriptor that has none in it yet
  (and the `.minisig` of a file it holds) — `PUT
  /publish/{game}/{version}/{asset}?add=1`. Files that are there, notes, name
  and rules never change; anything else answers `409` (`400` when no platform
  matches the name, `404` for a version not published).
- `GET /games/{game}/release?platform=<p>`: for a hosted game whose newest
  release has no build for `p` (`deck` takes `linux`'s), the newest that has
  one. The desktop launcher, `wz` and the Android launcher send their
  platform; older servers ignore it.
- Pruning keeps, per platform, the newest release that has a build for it.

## 0.3.88

- You can change your name once every 30 days (launcher settings). Your
  ratings, achievements, friends, replays and saves stay with you, and your
  old name stays reserved for you for 90 days so nobody else takes it over.
- Room lists show since when each player's account exists ("Kim (since
  2026-12)"), so you see with whom you play.
- Each game's card on the start page links to the game's own project page
  when it has one.
- Release notes in your language: games can publish their "What's new" in
  several languages, and the website and the launcher (desktop and Android)
  show the one in your language, else English.

### Under the hood

- Names: `POST /accounts/me/rename` once every 30 days (`409` `rename_wait`
  with the date; another spelling of the same name is free; was 5 a day);
  former names in `former_names`, reserved 90 days for their account (it may
  take them back, not after a moderator's rename; a moderator's rename lets the
  player choose a name at once). `GET /accounts/me` has `next_rename`.
  Moderators: `GET /moderation/accounts/{name}/names` (by the current or a
  former name), `wz names <name>`.
- Account age: `RoomInfo.since` (name → account creation time for members and
  local players), `PeerInfo.since`, `since` in the `knock` event; core
  `Event::Knock`/`PeerJoined` and the C API's `WZ_EVENT_KNOCK` /
  `WZ_EVENT_PEER_JOINED` carry it (0 when not known: LAN, older servers).
- Release notes per language: `notes_i18n` (tag → Markdown, `en` required,
  at most 32) beside `notes` in `FinaliseRequest`, `ReleaseInfo`,
  `ChangelogEntry` and the stored `release.json`; `?lang=` on `changelog` and
  `updates` resolves `notes`; `PUT …/notes` takes a JSON map too.
  `wz publish --notes` / `wz notes` read Markdown, a JSON file (per version or
  not) or a folder of `<lang>.md` (`publish::read_notes`);
  `warpzone_protocol::api::notes_in` picks for readers.

## 0.3.87

- Game pages can be fully in your language: games can now give their
  description, tagline and labels in several languages, on the website, in
  the launcher and on Android.
- A game's page on the website starts with what you want to know, in plain
  words (play alone, computer players, up to 12 on one screen, …); the full
  list stays one click away under *All functions*.
- Release news shows the time of day as well as the date, in your own time
  zone, on the website and in the launcher.
- Portable launcher: make a folder named `portable` beside the launcher and
  everything (settings, accounts, installed games) stays in there, also on a
  USB stick or under another drive letter.
- A game's page says in one line how to start playing.
- The start page says plainly that games for classics are new engines that
  read your own copy of the original and never change it, and shows no
  counters that are zero.

### Under the hood

- Descriptor texts as language maps: `tagline`, `description`, `requires`,
  `[[data]]` `label`/`description`, `[rooms] display` `label`, `[[ladder]]`
  and `[[leaderboards]]` `title`, `[mods] categories` `label`/`description`
  take a string (English) or `{ en = "…", de = "…" }` (`en` required).
  `warpzone_protocol::text::Text` (derefs to its English text, `pick`/`get`
  by language). API: the plain field stays English, the map goes beside it
  as `<field>_i18n`; `GET /games?lang=de` (and `/games/{id}`) puts that
  language into the plain fields. Clients before 0.3.87 get no `_i18n` keys.
  Website texts fall back to English with `lang="en"` on their element; the
  link preview's description follows the visitor's language.
- Website: `<time class="local">` written out by the page in the visitor's
  zone and language (`2026-12-24 16:44 UTC` without scripts).
- `warpzone_core::localtime` (system zone rules, Unix and Windows);
  `warpzone_core::paths::portable()`: a `portable` folder beside the program
  is `<data>` unless the program lies inside the normal `<data>` (a game the
  launcher installed); the launcher passes it on as `WARPZONE_HOME`.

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
