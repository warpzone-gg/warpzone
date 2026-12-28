# Integrating a game

This guide takes a game from "not online" to "everything": rooms, private
games, NAT traversal, ranked play, leaderboards, mods, update notifications.
Each step stands alone; stop at the tier that fits your game.

* [Tiers](#tiers)
* [1. Describe the game](#1-describe-the-game)
* [2. Link the library](#2-link-the-library)
* [3. The client lifecycle](#3-the-client-lifecycle)
* [4. Tier 1: joining from the launcher](#4-tier-1-joining-from-the-launcher)
* [5. Tier 2: hosting, browsing, playing](#5-tier-2-hosting-browsing-playing)
* [6. Tier 3: ranked, leaderboards, mods](#6-tier-3-ranked-leaderboards-mods)
* [Accounts per seat](#accounts-per-seat)
* [Sync](#sync)
* [Friends and presence](#friends-and-presence)
* [Achievements](#achievements)
* [Replays](#replays)
* [Spectators](#spectators)
* [Languages](#languages)
* [7. Updates and changelogs](#7-updates-and-changelogs)
* [8. Testing locally](#8-testing-locally)
* [9. Rust games](#9-rust-games)
* [Checklists](#checklists)

## Tiers

| Tier | You implement | Players get |
|---|---|---|
| **0** | nothing (a descriptor with a `[tier0]` section) | The launcher runs the lobby; your game's own UDP traffic is tunnelled over Warpzone, including NAT traversal and relay. Your game must already support LAN/IP play and be startable from a launch file or arguments. |
| **1** | `--warpzone-join <room>` | "Join" buttons in the launcher and on the website start your game straight into the room. |
| **2** | host screen and room list through the library | Online play without the launcher: public and private rooms, codes, invite links, host approval, direct or relayed encrypted connections. |
| **3** | queue, results, scores, mod sync | Ranked queues with seasons, leaderboards, an in-game mod browser and automatic mod sync on join. |

## 1. Describe the game

Every game has a [descriptor](descriptors.md) in the server's `games/`
directory. The id you choose there (`my-game`) is what you pass to the
library. A minimal one for a tier-2 game:

```toml
id = "my-game"
name = "My Game"
tagline = "One line for the library tile."
tier = 2

[install]
github = "me/my-game"
assets = { linux = "my-game-*-linux-x86_64.tar.gz", windows = "my-game-*-windows-x86_64.zip" }

[launch]
exec = { linux = "my-game/my-game", windows = "my-game/my-game.exe" }
join = ["--warpzone-join", "{room}"]
host = ["--warpzone-host"]

[rooms]
max_players = 4
presets = [{ id = "ffa", label = "free-for-all" }]
display = [{ key = "map", label = "Map" }]
```

Send it as a pull request to [`games/`](../games) (or put it on your own
instance). `wz` and the server validate descriptors: `warpzone-server
check-games games`.

## 2. Link the library

The [release workflow](../.github/workflows/release.yml) builds the packages
for every tagged version and attaches them to the
[GitHub release](https://github.com/warpzone-gg/warpzone/releases):
x86_64 and aarch64 Linux (glibc), x86_64 and i686 Windows (MinGW), macOS
(universal) and Android (aarch64, armv7, x86_64; static, API 21+ from
0.3.30 on; link `-llog -ldl -lm`).
Copy what you need into your project, or download it in your CI
([Putting a game on Warpzone](putting-a-game-on-warpzone.md)).
The table below is the layout of every package
(`libwarpzone-<version>-<target>`):

| Target | File | Link |
|---|---|---|
| Linux x86_64 (glibc) | `libwarpzone-…-x86_64-linux-gnu.tar.gz` | `lib/libwarpzone.a -lpthread -ldl -lm` |
| Linux aarch64, glibc ≥ 2.27 (PortMaster, Pi) | `libwarpzone-…-aarch64-linux-gnu.tar.gz` | same |
| Windows, MSVC | `libwarpzone-…-x86_64-windows-msvc.zip` | `lib/warpzone.lib` + the system libraries in `NATIVE_LIBS.txt` |
| Windows, MinGW / Zig | `libwarpzone-…-x86_64-windows-gnu.zip` | `lib/libwarpzone.a` + `-lws2_32 -luserenv -lntdll -lbcrypt -ladvapi32` (see `NATIVE_LIBS.txt`) |
| Windows 32-bit (i686), MinGW / Zig | `libwarpzone-…-i686-windows-gnu.zip` | same, 0.3.17+ |
| Windows (x86_64 or i686) from MSVC / clang-cl / lld-link, as a DLL | the `-windows-gnu` package | `lib/warpzone.lib` (import library), ship `lib/warpzone.dll` next to the game; 0.3.17+ (earlier `warpzone.dll`s export no `wz_*` functions) |
| macOS 11+, arm64 + x86_64 (universal) | `libwarpzone-…-universal-apple-darwin.tar.gz` | `lib/libwarpzone.a -liconv -lSystem -lc -lm` (no frameworks; see `NATIVE_LIBS.txt`), 0.1.11+ |

Each package has `include/warpzone.h` and a shared library as an alternative.
Record the version you built with (the folder name `libwarpzone-<version>-<target>`
next to `current-<target>`).

CMake:

```cmake
add_library(warpzone STATIC IMPORTED)
set_target_properties(warpzone PROPERTIES
  IMPORTED_LOCATION ${WARPZONE_DIR}/lib/libwarpzone.a
  INTERFACE_INCLUDE_DIRECTORIES ${WARPZONE_DIR}/include)
target_link_libraries(my-game PRIVATE warpzone pthread dl m)
```

### macOS

The macOS package holds one universal (arm64 + x86_64) `libwarpzone.a`,
built with `MACOSX_DEPLOYMENT_TARGET=11.0`, so a universal game links it once
(`-arch arm64 -arch x86_64`) and a game built for only one architecture takes
its slice. The package (`universal-apple-darwin`) has no dylib; some older
releases also had `libwarpzone.dylib`.
Link the static library with the first line of `NATIVE_LIBS.txt` (after
`native-static-libs:`; currently
`-framework CoreFoundation -liconv -lSystem -lc -lm` — CoreFoundation is for
the system language), e.g.

```sh
cc -arch arm64 -arch x86_64 -mmacosx-version-min=11.0 game.o \
   libwarpzone/lib/libwarpzone.a $(head -1 libwarpzone/NATIVE_LIBS.txt | cut -d' ' -f2-)
```

Cross-building with `zig cc -target aarch64-macos.11.0` (and `x86_64-macos`)
works too; it needs a macOS SDK (`-F <sdk>/System/Library/Frameworks`) for
CoreFoundation, the same as for SDL's frameworks, and `-liconv` can be left
out (nothing uses it).

In CMake add the same list to `target_link_libraries` (`-framework X` as
`"-framework X"`). Static linking is the simple way: nothing to bundle,
sign or find at run time. The dylib's install name is
`@rpath/libwarpzone.dylib`: if you ship it, copy it into
`MyGame.app/Contents/Frameworks/`, link with
`-Wl,-rpath,@executable_path/../Frameworks`, and sign it along with the app
(`codesign --force --sign <identity> --options runtime` on the dylib first,
then on the app; ad-hoc `--sign -` for unsigned builds). For notarisation
the dylib must carry your Developer ID signature with the hardened runtime,
like every other binary in the bundle. Warpzone itself is not notarised.

For the launcher to install a macOS build, name it in the descriptor as
`macos` (`install.assets.macos` and `launch.exec.macos`, the path of the
executable inside the unpacked archive, e.g.
`MyGame.app/Contents/MacOS/my-game`). The launcher downloads with its own
HTTP client, so Gatekeeper's quarantine flag is not set on installed games.

Building from source instead: `cargo build --release -p warpzone-capi`
produces `target/release/libwarpzone.a`. The static library adds about
3 MB to a release binary.

## 3. The client lifecycle

```c
#include "warpzone.h"

wz_config cfg = {
    .abi = WZ_ABI_VERSION,
    .server = NULL,              /* WARPZONE_SERVER or the public instance */
    .game = "my-game",
    .game_version = "1.2.0",
    .home = NULL,                /* the shared data directory */
    .auto_join_matches = 1,
};
wz_client *wz = wz_create(&cfg);
if (!wz) fprintf(stderr, "warpzone: %s\n", wz_last_error());

/* every frame */
wz_poll(wz);
wz_event e;
while (wz_next_event(wz, &e)) {
    switch (e.type) {
    case WZ_EVENT_LOGGED_IN:     /* e.json: {"account": null | {...}, "roles": [...]} */ break;
    case WZ_EVENT_PEER_DATA:     handle(e.peer, e.channel, e.data, e.len); break;
    case WZ_EVENT_ERROR:         show_error(e.json); break;  /* {"op","code","message"} */
    default: break;
    }
}

/* on exit */
wz_destroy(wz);                  /* leaves or closes the current room */
```

**Nothing goes to Warpzone before the player says yes** (2026-12-27). Started on
its own, a game contacts Warpzone only after the player has chosen online play.
Until then it creates no key and no account and sends no request. Say in one
sentence, before the yes, where online play runs and what is sent, and offer a
setting that turns it off again. Create the client (`wz_create`) after the yes.
Achievements earned earlier may be kept on the machine and handed in then.
Started or installed by the launcher, the game does not ask: the player has
chosen Warpzone already (`wz_handle_launch`'s arguments, `WARPZONE_*` in the
environment, `.warpzone-managed` beside the program, or on Android the launcher
as installer, [below](#7-updates-and-changelogs)).

Rules that keep it simple:

* Call every `wz_*` function from your game thread. The library runs
  internal threads for HTTP and for keeping the room alive, and **never calls
  into your code**.
* Requests return immediately; their outcome is an event. Nothing blocks a
  frame — `wz_poll` only moves results and processes UDP packets.
* A long pause without `wz_poll` (a big match loading on the game thread) is
  fine: once the game has not polled for 0.1 s, a library thread answers
  peers, receives into the queue and sends the host's heartbeats, so the game
  stays in its room — as player, spectator or host — and gets everything that
  arrived on its next `wz_poll`. No polling thread of your own is needed. Only
  a game that has not polled for its hang limit (`wz_set_hang_limit`, Rust
  `Client::set_hang_limit`; default 300 s, 0 turns it off) counts as hung:
  then the room sees it go as if it had closed (peers within 15 s).
* `e.data` and `e.json` stay valid until the next `wz_next_event`, `wz_poll`
  or `wz_destroy`. Copy what you keep.
* JSON in events has exactly the shapes documented in the [API reference](api.md).
* Offline is normal: if the server cannot be reached you get
  `WZ_EVENT_ERROR {"op":"login"}` and the library retries in the background.
  Local play must not depend on Warpzone.

### Usernames

On the first `wz_create` a device has a key but no username:
`WZ_EVENT_LOGGED_IN` carries `"account": null`. Ask the player for a name
(3–16 letters, digits, `_` or `-`) and call `wz_register(wz, name)`; the
result is `WZ_EVENT_REGISTERED` or `WZ_EVENT_ERROR` with a message you can
show as-is ("that username is taken"). The identity is shared with the
launcher and every other Warpzone game of this user, so most players only do
this once. `wz_username()` returns the current name. Never suggest the
computer's user name as a player name; it is often a real name.

That identity is the machine's **primary** account. For local multiplayer,
every player at the machine can have their own account: see
[Accounts per seat](#accounts-per-seat).

## 4. Tier 1: joining from the launcher

The launcher and the website start your game with
`--warpzone-join <room>` (and `--warpzone-host` for "Host"). It has already
joined the room as the same player, so your join succeeds without a code.

```c
int intent = wz_handle_launch(wz, argc, (const char *const *)argv);
if (intent == 1) show_connecting_screen();     /* joining the room */
if (intent == 2) open_host_screen();           /* then wz_host(...) */
```

A room on another Warpzone server comes as `<server>/<room>`
(`b.example.org/k3x9q2m7ab`); hand it to `wz_join` unchanged — the library
goes to that server and comes back home afterwards
([federation](federation.md)).

Two environment variables say more. With `WARPZONE_SPECTATE=1` next to a join the
player wants to watch: `wz_handle_launch` joins as a spectator (Rust:
`Intent::spectate`, then `join_spectator`). An invite link with `?as=spectator`
before its `#` (0.3.94, the website's `/join/{room}?as=spectator`) sets it too,
so a game handed such a link directly (Android) watches. The launcher only offers that for games
with `spectators = true` in `[features]`, and only in rooms the game hosts itself:
a tier-0 lobby room (`staged`) has no game in it to stream, so the launcher hosts
it with `spectators = nobody` and never shows Watch on one. When it starts a game to host,
`WARPZONE_HOST_OPTIONS` holds what the player chose there, in the JSON `wz_host` takes
(`{"visibility": "friends", "entry": "open", "spectators": "everyone"}`): start your
host screen from it.

A tier-0 game can still host a Warpzone room of its own once the launcher's lobby
match runs (drop-in, rejoin, Watch; VERA20k does). Give it `[launch] join` and the
launcher treats that room (not `staged`) like a tier-1 room: Join, an invite, a code
and the Friends tab's *Join their game* start the game with the join arguments; only
the lobby room itself (`staged`) opens the launcher's lobby. The host's launcher starts
the game at lobby Start with `WARPZONE_HOST_OPTIONS` set to the lobby's own visibility,
entry and spectators, so a friends-only lobby gets a friends-only match room.
The other players' games do not get it.

`wz_handle_launch` also understands invite links passed as an argument
(`warpzone://join/<room>#<secret>`, `warpzone://join/<server>/<room>#<secret>`), `--warpzone-code <CODE>` (join a private
game by its code; with `--warpzone-join` it is that room's code) and the
environment variables `WARPZONE_JOIN` / `WARPZONE_HOST=1`.

### Android

The [Android launcher](launcher.md#android) cannot pass a command line. It
starts the game's launch activity with the same arguments as the
string-array extra **`warpzone.args`** (e.g. `["--warpzone-join", "<room or
invite link>"]`, `["--warpzone-host"]`, `["--warpzone-code", "K7QM3X"]`),
plus `warpzone.launched` (boolean) and `warpzone.server` (string). Read them
in `onCreate` and `onNewIntent` (the launcher adds `FLAG_ACTIVITY_CLEAR_TOP`
when it passes arguments, so a running game is restarted into the room) and
hand them to `wz_handle_launch` or `warpzone_core::launch::from_args`. The
Android launcher does not join the room first, so a private room needs its
code or invite link, which it passes on.

**Vanilla mode** (launcher 0.3.60+): the *Vanilla* button puts
`--warpzone-vanilla` in `warpzone.args` and passes the boolean extra
**`warpzone.vanilla`** (`true`; `false` on every other start). In `onCreate`
set `WARPZONE_VANILLA` to `1`/`0` from it and **always** set `WARPZONE_ARGS`
(empty when the extra is missing: a process keeps its environment, and a plain
Play must not inherit the last Vanilla start's arguments). When a running game
is started in the other mode the launcher adds `FLAG_ACTIVITY_CLEAR_TOP`, so
`onNewIntent` gets it: the kit reads vanilla mode once per process
(`vanilla::active()`), so restart the process there (start the intent anew
with `FLAG_ACTIVITY_NEW_TASK | FLAG_ACTIVITY_CLEAR_TASK`, `finish()`,
`Runtime.getRuntime().exit(0)`), as the template's `MainActivity` does. A game
that hands `WARPZONE_ARGS` to the kit (`WarpLaunch::from_env` reads it,
`vanilla::active()` and `wz_vanilla` too) needs nothing else; a game that reads
its arguments its own way must look for `--warpzone-vanilla` there.

**Switching games** (launcher 0.3.62+): every start that is not
vanilla carries the string extra **`warpzone.games`** — the launcher's games
for the warp menu's switch list — and a start with arguments also has it in
`warpzone.args` as `--warpzone-games=<json>`. Set `WARPZONE_GAMES` from the
extra in `onCreate` (the template does). A switch (`wz_warp_switch`,
`warp::switch_to`) is an intent to the launcher, action
**`gg.warpzone.launcher.WARP`** with the hand-off JSON in the extra
**`warpzone.handoff`**; the launcher starts the target with `--warpzone-warp
--warpzone-handoff-json=<json>`. Call `wz_android_set_context` (Rust:
`warp::android::set_context`) once at start so the library can send it;
[kit](kit.md#warp-mode-the-warp-menu-switching-games) has the details.

**Settings for all games** (launcher 0.3.40+): the string extra
**`warpzone.settings`** holds the same JSON as the desktop's
`settings.json` ([launcher](launcher.md#settings-for-all-games)), e.g.
`{"display":"borderless","resolution":"desktop","vsync":true,"volume":{"master":1.0,"music":0.8,"effects":1.0},"language":"auto"}`.
Apply volumes (perceptual, through `settings::gain`), vsync and language at
start; ignore display and resolution. Rust: `warpzone_kit::settings::CommonSettings::from_json(&extra)`.
The extra is left out when the player never set them: then use the
defaults (or the game's own settings). Read it in `onNewIntent` too if your
game applies settings while running.

Once the player has chosen a name (or linked the device) in the Android
launcher, it also passes its device key as the string extra
**`warpzone.identity`** (hex seed): hand it to
`warpzone_core::launch::adopt_identity` (C: `wz_adopt_identity`) **before**
creating the client, so the game plays as that player — on the desktop, all
games share one identity file anyway. A different key the game had is kept
as `identity.key.old`.

The game must play as **the player picked in the launcher**, also when it remembers its own seat choice or is still
running:

* The adopted key is the game's **`primary`** account
  (`warpzone_core::accounts`). Since launcher 0.3.22 it is passed whenever
  the key has a name (also offline / before the launcher's login came
  back), and when the launcher's player differs from the one this game last
  got from it, the launcher adds `--warpzone-players primary` to
  `warpzone.args` (with `FLAG_ACTIVITY_CLEAR_TOP`). Honour it as on the
  desktop: seat 1 is that account, not the one the game remembered
  (`WarpLaunch::players`; it does not turn off "start games in warp mode").
* **Show the launcher's players.** Launcher 0.3.26+ also passes `warpzone.players`: a
  JSON array `[{"seed", "name", "account_id", "server"}, …]` of all its
  named players, the current one first. When it is there, give it to
  `launch::adopt_players` (C: `wz_adopt_players`) *instead of*
  `adopt_identity`: the first becomes the `primary` account, the others
  further accounts with their names (`from_launcher`; they go again when the
  launcher no longer has them), so the game's account picker lists exactly
  the launcher's players. Same return value as `adopt_identity`. Accounts
  the game created itself stay. Fall back to `warpzone.identity` for older
  launchers.
* In **`onNewIntent`** read `warpzone.players` (else `warpzone.identity`) again: when
  `adopt_identity` returns `true` (C: `wz_adopt_identity` = 1) the client
  was created with the old key — drop it (`wz_destroy`) and create a new
  one (or restart the activity), and reload the account list.

On Android the core cannot find a data directory by itself (`HOME` and
`XDG_DATA_HOME` are unset, the working directory is `/`), so set
`WARPZONE_HOME` to a directory in the app's own files (e.g.
`<getFilesDir()>/warpzone`) before the first Warpzone call —
`adopt_identity`, the client, anything that reads or writes the identity.
Name the package in the descriptor (`launch.exec.android`) and publish the
APK with the release (`install.assets.android`), listed in the release's
`SHA256SUMS` or as an asset of a [hosted](descriptors.md#hosted-releases) release:
the launcher installs nothing it cannot check. Players get the APK through
the Android launcher, which installs and updates it like any other asset.

## 5. Tier 2: hosting, browsing, playing

### Hosting

```c
wz_host(wz,
  "{\"max_players\": 4,"
  " \"visibility\": \"public\","            /* or \"unlisted\", \"friends\" */
  " \"entry\": \"open\","                   /* or \"code\", \"approve\" */
  " \"audience\": {\"languages\": [\"en\"], \"skill\": \"mixed\", \"style\": \"casual\"},"
  " \"preset\": \"ffa\","
  " \"metadata\": {\"map\": \"Arena 3\"}}");
```

* `WZ_EVENT_ROOM_HOSTED` → `{"room": {...}, "code": "K7QM3X" | null, "invite": "warpzone://join/…#…"}`.
  Show the code (unlisted and code rooms always have one) and offer to copy the invite link
  (on servers with federation it names the server, `warpzone://join/<server>/<room>#…`,
  so players of every server can use it).
* The room name is generated from the player's name and the preset label
  ("Alex's free-for-all"). Free text is deliberately not possible.
* `wz_set_metadata(wz, "{\"map\": \"Arena 5\"}")` updates what browsers show.
* `wz_set_closed(wz, 1)` when the match starts stops new joiners; `0` reopens.
* The library sends the heartbeats; a room disappears 45 s after the host's
  game is gone or past its hang limit.

Entry rules and what you must handle:

| `entry` | The joiner… | You handle |
|---|---|---|
| `open` | joins at once | — |
| `code` | must type the code (or use the invite link) | — |
| `approve` | knocks | `WZ_EVENT_KNOCK` `{"knock","account","username","since"}` → `wz_answer_knock(wz, knock, 1/0)` |

Guests appear as `WZ_EVENT_PEER_JOINED` (`{"account","username","since"}`), then
`WZ_EVENT_PEER_CONNECTED` (`{"relayed": bool}`) once a path works.
`wz_kick(wz, account, ban)` removes one. `since` is when that player's
account was created (Unix time; 0 when not known: a LAN room, a server
before 0.3.88): show it beside the name ("since December 2026") where your
room shows its players, so one sees with whom one plays. Room lists carry
it too, as `since` (name → time) in each room.

### Browsing and joining

```c
wz_list_rooms(wz, 1);        /* → WZ_EVENT_ROOM_LIST: [RoomInfo, ...] with free slots */
wz_join(wz, room_id, NULL, NULL);
wz_join_code(wz, "K7QM3X");
```

`RoomInfo` carries `name`, `players`/`max_players`, `audience`, `metadata`,
`game_version`, `rules`, `lockfile` and `entry`. Show the audience; filter out
rooms you cannot play: with [rules numbers](#rules-numbers) on both sides
those whose `rules` is not one of yours, otherwise those with another
`game_version`.

### Rules numbers

Give every release rules numbers (2026-12-27). Rooms, queues and replays go by
them; the version counts only where there are none. A **rules number** is a
short opaque string (1–40 of `A-Z a-z 0-9 . _ - +`) that changes only when the
simulation or the network messages do. Builds with the same rules number play
together whatever their `game_version`, so a game that releases often need not
split its players by version. Best compute the number from the sources that
the simulation runs through (a hash of those files at build time), so that
nobody can forget to raise it.

```c
wz_set_rules(wz, "4");           /* once, after wz_create; the same as wz publish --rules 4 */
```

From then on `wz_host`, `wz_join*` and `wz_queue` send it; the room list has it
as `RoomInfo.rules`; a room with another rules number refuses the join
(`WZ_EVENT_OTHER_RULES`, then `WZ_EVENT_ERROR` code `conflict`); the ladder
matches players by it (and the match room carries it); replay headers have a
`rules` field ([replays](#replays)). Without a rules number on either side the
exact `game_version` decides, as before. Rust: `Client::set_rules`,
`warpzone_protocol::api::plays_together`, `RoomInfo::plays_with`.

**One release, several games.** A release that holds several games or modes,
each with rules of its own, lists one number per game, so that a change in one
of them does not separate the players of the others. A room, a queue entry and
a replay still carry ONE number: the one of the game being played. A build
plays in a room when the room's number is in its list.

```c
wz_set_rules(wz, "s1.4,s2.9,w.2");  /* the build's list, comma-separated */
wz_select_rules(wz, "w.2");         /* the game picked now: hosting, queueing, the host's room */
```

The first number is the one played until `wz_select_rules` picks another. When
the host picks another game in the lobby, `wz_select_rules` changes the room's
number too (a heartbeat with `rules`, `WZ_EVENT_ROOM_UPDATED` follows); guests
whose builds do not list it can no longer join. A guest who types a code does
not know the game yet: its join sends the whole list (or none at all, then
nothing is checked), and when the room's number is not in it the join is
refused with `WZ_EVENT_OTHER_RULES` `{"rules", "game_version"}` naming what the
room plays, so the game can fetch a release with it (below) and join again.
Rust: `Client::set_rules(["s1.4", "s2.9", "w.2"])`, `Client::select_rules`,
`Event::OtherRules`. Clients that send one string go on working: everywhere a
list is taken, a string counts as a list of one.

Publish each release with its numbers (`wz publish … --rules 4`, or
`--rules s1.4 --rules s2.9 --rules w.2`): the server keeps the newest release of
every rules number that occurs in any release's list ([hosted
releases](descriptors.md#hosted-releases)), and the launcher, joining or
watching a room with other rules, starts an installed build whose list has the
room's number or fetches the newest kept one beside the current build. A game
asks itself with `wz_release_for_rules(game, rules, server)` (`ReleaseEntry`
JSON or `null`; Rust `Api::release_for_rules`). Seasons are calendar seasons
and do not depend on a version: a new release with the same rules changes
nothing there.

The list includes public rooms of **other Warpzone servers**
([federation](federation.md)): those have `"server": "<url>"` — show it
(`on b.example.org`) — and their host is named `name@b.example.org`. Join them
like any other (`wz_join(wz, room_id, …)`; the library remembers where each
listed room is, and `<server>/<room>` works too). Codes of rooms on other
servers work with `wz_join_code` as they are; a player there joins as the
guest `name@<your-server>`, which is also the name your game sees in
`WZ_EVENT_PEER_JOINED`. Nothing else changes: tickets, connections and the
relay all belong to the room's server. Joining gives `WZ_EVENT_ROOM_JOINED`
(`"host": false`), or `WZ_EVENT_KNOCKING` and later `ROOM_JOINED` or
`WZ_EVENT_KNOCK_DENIED`.

### Sending data

```c
wz_send(wz, peer, channel, data, len, reliable);
wz_broadcast(wz, channel, data, len, reliable);   /* to every peer */
```

* **Unreliable** (`reliable = 0`): a datagram, may be lost or reordered,
  dropped if the peer is not connected yet. For inputs, snapshots, rollback.
* **Reliable** (`reliable = 1`): delivered once, in order per peer, queued
  until connected. For chat-free game events, lobby state, results.
* At most `WZ_MAX_DATAGRAM` (1100) bytes per call. Split larger data yourself.
* Channels 0–249 are yours (a byte you can use to route messages); 250–255
  are reserved.
* Rooms are a **star**: a guest is connected to the host only. Games where
  everyone talks to everyone relay through the host (forward what a guest
  sends to the others). That is also what the tier-0 tunnel does.
* `wz_peer_rtt_ms`, `wz_peer_relayed`, `wz_peer_name`, `wz_peer_account`
  describe a peer. Show "relayed" in your network screen: relayed connections
  work but add latency.

Peers leave with `WZ_EVENT_PEER_LEFT` (gracefully, kicked, or 15 s of
silence: the game is gone or past its hang limit). The host closing or
timing out gives guests `WZ_EVENT_ROOM_CLOSED`.

### Determinism and rollback

Warpzone transports bytes; it imposes no tick model. Deterministic games
usually send inputs unreliably every tick with a little redundancy (the last
few ticks per packet) and run rollback or lockstep themselves. Nothing in the
library uses the host clock for game logic.

What keeps a simulation deterministic across machines, for multiplayer and
for [replays](#replays): a fixed tick, `libm` (or the like) for
transcendental maths, no hash-map iteration order in logic, no wall clock, no
threads inside the simulation, every random number from a seeded generator
in the state, and checksums compared across platforms in tests. State that
replays snapshot refers to the game's assets by id rather than embedding
them.

## 6. Tier 3: ranked, leaderboards, mods

### Ranked queues

Queues are declared in the descriptor (`[[ladder]]`: teams and team size).

```c
wz_queue(wz, "1v1", NULL);            /* NULL ruleset = "stock" */
/* WZ_EVENT_QUEUED       {"queued": true, "waiting": 3, ...}
   WZ_EVENT_MATCH_FOUND  {"match_id","queue","room","host","teams":[["Ann"],["Bob"]]}
   (the library joins the match room automatically; play as usual) */
wz_report_match(wz, match_id,
  "{\"placements\": [[17], [42]], \"state_hash\": \"9f2c…\"}");
/* WZ_EVENT_MATCH_FINISHED {"match_id","state": "rated" | "disputed" | "abandoned"} */
```

* `placements[0]` is the winning team, as account ids (from
  `WZ_EVENT_PEER_JOINED` and your own account). Ties share an entry.
* Every player reports. Identical reports (and identical `state_hash` if you
  send one — recommended for deterministic games) are rated; disagreement is
  `disputed` and unrated. If the others never report, the first report counts
  after 10 minutes.
* Ratings, seasons and matchmaking: [ladder.md](ladder.md).

### Leaderboards

```c
wz_submit_score(wz, "any", 4123456 /* ms */, NULL /* stock */, replay_sha256_or_NULL);
/* WZ_EVENT_SCORE {"board","result":{"best","rank","improved"}} */
wz_request_board(wz, "any", "stock", "all");      /* WZ_EVENT_BOARD */
```

`time` boards rank lower values first, `score` boards higher. Use the
ruleset `stock` for unmodified play and the lockfile hash for modded play —
records never mix.

### Mods

Mods are published by players and approved by a moderator ([mods.md](mods.md)).
Your game decides what a mod *is*; Warpzone delivers files.

* A room's `lockfile` (hash) says which mod set everyone runs. Before
  connecting, call `wz_sync_mods(wz, hash)`: you get `WZ_EVENT_MODS_PROGRESS`
  and then `WZ_EVENT_MODS_SYNCED` with `paths` — the archives (or unpacked
  directories, if your descriptor says `install = "extract"`) **in load
  order**. Load exactly those.
* To host with mods, resolve the player's chosen set through the API
  (`POST /api/v1/games/{game}/mods/resolve`) and pass its hash as `lockfile` in
  `wz_host`. The launcher's Mods tab does this for players too: the active
  set is in `<data>/mods/<game>/active.lock.json`.
* Show the "mods for this game may contain code" warning if your descriptor
  sets `contains_code`.

## Accounts per seat

*One controller, one player, one Warpzone account* ([recommended features](warpzone-game.md#5-accounts-progress-and-settings)).
A machine holds any number of accounts: the primary one (the device
identity every program used so far) and one more per person who plays
there. Each is a full Warpzone account with its own key — its own name,
rating, progress and settings — and works offline.

**The setup screen.** Where each controller picks its options (colour, team,
character), the **first option is the account**. Cycling it shows:

1. every account on this machine (`wz_accounts_list()`, most recently used
   first is a good order — sort by `last_used`),
2. **Enter link code** — the player made a code on another device (their
   phone's launcher, `wz link-code`, the launcher's Players page);
   `wz_accounts_link(code, NULL)` adds that account here,
3. **New account** — name entry (an on-screen keyboard for controllers);
   `wz_accounts_create(name)` works offline.

Switching to an account **applies its stored player settings at once**
(`wz_accounts_settings(id, game)`); changes are saved with
`wz_accounts_set_settings(id, game, json)` — they sync to the account
(`_wz.player`), so the colour picked on the Deck is there on the PC.
Call `wz_accounts_touch(id)` when a seat confirms an account.

```c
/* the account picker of one seat */
char *list = wz_accounts_list();          /* [{"id","username","pending_name","name_conflict",...}] */
/* ... show list, "Enter link code", "New account" ... */
wz_string_free(list);

char *acc = wz_accounts_create("Robin");  /* offline is fine: claimed later */
char *settings = wz_accounts_settings(id, "my-game");   /* "null" the first time */
wz_accounts_set_settings(id, "my-game", "{\"colour\":\"green\",\"team\":2}");
```

**Names.** A new account's name is claimed on the server as soon as one
answers: call `wz_accounts_reconcile(NULL)` once online (it blocks; use your
loading screen or a thread) — the launcher does it too. If the name was
taken meanwhile, the account shows `"name_conflict": true`: the next time the
picker shows it, ask for another name (`wz_accounts_rename`, then
`wz_accounts_register`). A registered name is changed by its player in the
launcher, at most once every 30 days (2026-12-24); ratings, achievements,
friends and saves stay with the account, whose id never changes — key what
you keep by the account id, never by the name.

**Removing** an account from this machine (`wz_accounts_remove`) deletes only
its local key, settings and cache; the account lives on with its other
devices. Show `wz_accounts_remove_check(id, NULL)`'s `"warning"` first: an
account whose only device this is and whose recovery code was never shown is
lost otherwise. The primary account cannot be removed.

**Save data per account.** Every account has its own
progress, savegames and the game's own options: keep them in
`wz_accounts_save_dir(id, game)` (Rust `Accounts::save_dir`) —
`<home>/saves/<save id>/<game>/`, created on first use — and nowhere shared.
Which account decides is the **primary** one: seat 1's account, else the
machine's **current player** (`wz_accounts_active()`; the launcher's player
switch sets it, and it arrives as `--warpzone-players <id>` from the
desktop launcher, as the adopted key on Android). When seat 1 picks another
account in the game, save what you have to the old directory, then load
everything from the new one, and call `wz_accounts_set_active(id)` so the
launcher and the next game follow. Kit games: `SaveScope::follow(&home,
&home.primary_account(&seats, my_machine))` on start and every seat event
returns the new directory when it changed and does the rest. Saves of an
older version, kept in one folder for everybody: `wz_accounts_adopt_legacy_saves(id,
game, old_dir)` once at start gives the first account a copy. The save id
follows the account's key on this machine, so on Android the directory
changes with the launcher's player by itself; the core also moves the
primary account's sync cache and settings aside when the key is replaced.
Display, resolution and volume (`<home>/settings.json`) are the current
player's too: the launcher writes the player's own copy
(`<home>/saves/<save id>/settings.json`) there on a player switch, so a game
keeps reading `<home>/settings.json` / `WARPZONE_SETTINGS`.

```c
char *dir = wz_accounts_save_dir(seat1_account /* NULL: current player */, "my-game");
wz_accounts_adopt_legacy_saves(seat1_account, "my-game", old_save_folder);   /* once */
load_progress(dir);
wz_string_free(dir);
/* seat 1 picked another account: */
save_progress(old_dir); wz_accounts_set_active(new_id); load_progress(new_dir);
```

**Online with several local players.** One session per machine talks to the
server (`wz_create`, or `wz_create_as(&cfg, id)` to make another account the
machine's voice); name the others with `wz_set_local_players(wz,
"[\"<id>\", ...]")` before hosting or joining — and again whenever a seat
picks, changes or drops its account: in a room already (a late join), the
client names the new list to it (`local_players_update` servers; a refusal is
`WZ_EVENT_ERROR {op:"local_players"}`). The server checks each account's
signature and keeps them with the room member, so the room (`RoomInfo.
local_players`) — and the ladder — knows every human at the machine
([api](api.md#rooms), "Local players"). Kit games:
`HomeAccounts::name_local_players(&mut client, &seats, my_machine)` on every
seat event does all of it (registered accounts of this server, once each). Rooms take up to the
descriptor's `rooms.max_players` devices (at most 256), bounded by the server's
`limits.max_room_players` (64 by default, 256 on warpzone.gg); local players do not count against it.

Rust: [`warpzone_core::accounts::Accounts`](../crates/core/src/accounts.rs)
(`list`, `create`, `link`, `rename`, `register`/`reconcile`, `remove`,
`settings`/`set_settings`, `client_config(id, game, version)` for a `Client`
as that account, `local_seat(id)` for `Client::set_local_players`); the
[kit](kit.md) has the picker model on top.

### The launcher's party

The launcher's *Who plays?* ([launcher](launcher.md#local-party))
seats accounts at controllers before a game starts. A game gets:

* `--warpzone-players <id>,<id>,…` — the party's accounts, **the main
  player first** (the launcher's current player), the others by name
  (launcher 0.3.56+; guests left out); without a party, the current
  player alone.
* `WARPZONE_PARTY` — every seat, numbered in that order (seat 0 is the
  main player's, guests last): `[{"account": "a1b2c3d4", "device":
  "pad:<SDL GUID>#<n>", "seat": 0}, …]`, `""` for a guest, `keyboard` for
  keyboard and mouse. `n` counts the connected controllers of that model;
  match by the GUID (`DeviceId::model`) when the numbers differ. The GUID is
  canonical (0.3.67+): SDL's name CRC (bytes 2-3) and driver
  bytes (14-15) zeroed. Make your own ids with `DeviceId::pad(sdl_guid, n)`
  (or compare through `warpzone_core::controllers::canonical_guid`), never
  by formatting SDL's GUID yourself, or they never equal the launcher's;
  count `n` in SDL's device order. Under Steam the launcher sees the same
  controllers SDL does (it honours `SDL_GAMECONTROLLER_IGNORE_DEVICES`).
* ⚡ Warp: the same seats as a hand-off (`--warpzone-handoff`, `from =
  "warpzone"`, no room), which starts the game straight into play.

**The main player decides the saves**: seat the players in the order given, and load the
last savegame, progress and options from the first account
(`WarpLaunch::main_player`, which `HomeAccounts::primary_account` then
returns as seat 1's). No choice of your own — not the last seat-1 player
the game remembers, not the alphabetically first, not the controller that
pressed first: the same players with the same main player must always load
the same savegame.

Kit games: `WarpLaunch::from_env` reads all three (`players`,
`device_for_seat`, `party`). Seat each account at its controller and **load
what it played last in this game** — its character, faction, colour,
team — from its own player settings (`wz_accounts_settings(id, game)`, kit
`HomeAccounts`), which the game saves whenever a seat changes them. Then
"each player presses their button, Start, ⚡ Warp" starts the game with
everyone as they left it. A game that cannot seat by device seats the
accounts in order as controllers join.

## Sync

Progress and settings that are not machine-specific follow the player: they
sync to their account, per game ([recommended features](warpzone-game.md#5-accounts-progress-and-settings)).
Each (account, game) has a local store that always works and a **journal** of
writes waiting for the server: offline play saves locally and the journal is
sent whenever the game — or the launcher — runs and the server answers.
**No daemon**: your game flushes its own journals while it runs; the launcher
flushes everyone's while it is open. Servers older than this feature (no
`sync` in `/api/v1/info` `features`) answer the sync routes with `404`; the
journal then simply keeps everything until a server that has it answers.

What goes where:

| Data | Call | Uploaded |
|---|---|---|
| **Settings** (options, key bindings that are not device-specific) | `wz_sync_set(acc, game, key, json, 1)` | queued at once |
| **Player settings** (colour, race) | `wz_accounts_set_settings` | queued at once (`_wz.player`) |
| **Progress** (unlocks, campaign state, small saves ≤ 64 KiB per key, 1 MiB in all) | `wz_sync_set(acc, game, key, json, 0)` | after the player agrees (or "always") |
| **Savegames** (files up to `[sync] blob_max_mb`: 32 MB by default, 512 MB on warpzone.gg) | `wz_sync_put_blob(acc, game, name, path, meta)` | after the player agrees (or "always") |

Keys are yours (1–128 of `A-Z a-z 0-9 . _ - / :`) except `_wz.*`:
`_wz.prefs` (the player's "always" answers), `_wz.warp`, `_wz.player`.

**The flow** (the [kit](kit.md) implements it as a state machine for Rust
games):

1. **While loading**: `wz_sync_fetch(acc, game, NULL)` (blocks: run it on the
   loading screen or a thread). It sends the journal, then downloads what
   changed. Remote values that would replace *different* local ones are not
   applied; the report says `"needs_prompt": true` and `"newest_pending":
   {"remote_device", "remote_updated_at", "conflict"}`. Ask:
   *"Use the newer progress from steamdeck (20 minutes ago)?"*
   **[Use remote] [Keep local] [Always use the newest]** →
   `wz_sync_resolve(acc, game, "use_remote" | "keep_local" | "newest", NULL)`;
   "always" also sets `_wz.prefs` (`wz_sync_set_prefs(acc, game,
   "{\"download\":\"always\"}")`), and from then on — on every machine of
   that player — the newer value wins without asking. Offline,
   `wz_sync_fetch` returns NULL: play on with the local copy.
2. **On quit**: if `wz_sync_has_local_changes(acc, game)`, ask *"Upload your
   progress?"* **[Upload] [Not now] [Always]** → `wz_sync_upload(acc, game,
   NULL)` (offline it stays queued and goes later); "always" sets
   `"upload": "always"`, after which progress is queued as it is saved.
3. **Savegames**: offer the upload after a session (`wz_sync_upload_blob`).
   In the load screen, list `wz_sync_saves(acc, game)` — local and **cloud
   saves** in one list (`"state"`: `local`, `cloud`, `synced`,
   `local_newer`, `cloud_newer`, `conflict`, with `meta.title`, `playtime`,
   `progress`) — and `wz_sync_download_blob` a cloud save when it is picked.
   When both sides changed a save, ask and call `wz_sync_resolve_save`; the
   losing local copy is kept as `<name>.conflict-<time>`, listed as a local
   save.

```c
/* loading screen */
char *r = wz_sync_fetch(acc, "my-game", NULL);
if (r && strstr(r, "\"needs_prompt\":true"))
    ask_use_remote();                           /* → wz_sync_resolve(...) */
wz_string_free(r);
char *progress = wz_sync_get(acc, "my-game", "campaign");   /* "null" if new */

/* while playing */
wz_sync_set(acc, "my-game", "campaign", "{\"world\":3,\"stars\":41}", 0);

/* quit */
if (wz_sync_has_local_changes(acc, "my-game") == 1 && ask_upload())
    wz_string_free(wz_sync_upload(acc, "my-game", NULL));
```

In Rust: `Accounts::open().sync(id, game)?` → [`sync::Store`](../crates/core/src/sync.rs)
(`fetch`, `resolve`, `set`, `set_queued`, `has_local_changes`, `upload`,
`put_blob`, `saves`, `download_blob`, `resolve_save`, `flush`), and
`sync::flush_all(&accounts, server)` for launchers. A complete C example is
[`examples/c/players.c`](../examples/c/players.c); `wz sync status|pull|push
<game>` ([cli](cli.md#accounts-and-sync)) shows and drives the same stores
while you develop.

## Friends and presence

Friends are per account and live on the player's own server. Requests have no
text, and nothing here needs a room. A running client hears about them:

```c
/* WZ_EVENT_FRIEND_REQUEST  {"id","username","server"}
   WZ_EVENT_FRIEND_ACCEPTED {"username","server"}
   WZ_EVENT_FRIEND_PRESENCE {"username","server","online","game","away"} */
wz_request_friends(wz);                 /* → WZ_EVENT_FRIENDS, a FriendList */
/* Each friend and request has "account_created": when that account was made
   (Unix time, as in the profile; absent before 0.3.91), so "since December
   2026" beside a friend's name needs no profile call. */
wz_set_presence(wz, "my-game");         /* what friends see you play; NULL: nothing */
wz_set_appear_offline(wz, 1);           /* friends see this account as offline */
wz_set_away(wz, 1);                     /* online, but no quick answer (server 0.3.101);
                                           ends with 0 or when the account goes offline */
```

Offer the three states with the same words as every Warpzone game
([guidelines](warpzone-game.md#8-friends-and-achievements)): *Online*
(`appear_offline` 0, `away` 0), *Away* (`away` 1) and *Invisible*
(`appear_offline` 1). In Rust: `Client::set_away` beside `set_appear_offline`;
the `FriendList` says which one the account is in (`appear_offline`, `away`).

The rest blocks, like `wz_sync_*`, and takes an account (NULL: the primary one)
and a server (NULL: the account's own): `wz_friends_list`, `wz_friends_request` by
username or friend code, `wz_friends_answer`, `wz_friends_remove`,
`wz_friends_block`, `wz_friends_unblock`, `wz_friends_code`. In Rust they are
methods of [`Api`](../crates/core/src/api.rs).

* **Friends-only rooms**: host with `"visibility": "friends"` and `"entry":
  "open"` or `"approve"`. They have no code, are not federated, and only the host's
  friends find them: `wz_list_rooms` includes them once the player has a username.
  Anybody else gets "no such room", invite link or not.
* **Blocking is silent**: a blocked account sees "request sent", and nothing about
  the blocker. Do not build anything that tells them.
* Being online follows from the session's long poll or a room heartbeat. Presence
  is only ever shown to friends.
* Clients up to 0.2.0 cannot parse any of this, so the server does not send it to
  them. Clients from 0.3.0 on skip events they do not know.

## Achievements

Declare them in the descriptor ([`[[achievements]]`](descriptors.md#achievements))
and mark `achievements` in `[features]`. Then unlock per seat:

```c
wz_achievement_unlock("my-game", seat_account, "first-win");  /* 1: new here, show it */
wz_achievement_unlock_seat("my-game", seats, 0, 0, "first-win");
/* scope = "group": seats 1 and 3 took part; scope = "game": everybody on a seat */
uint32_t pair[] = {1, 3};
wz_achievement_unlock_seats("my-game", seats, pair, 2, machine, "double-team");
wz_achievement_unlock_game("my-game", seats, machine, "all-flags");
```

Every machine of an online game makes the same call; each one unlocks for the
players it has, on their own accounts (see
[`scope`](descriptors.md#achievements)).

Neither call blocks: the unlock goes into the account's journal and out in the
background, now or whenever a server answers, with the time it was earned. The
launcher sends journals too. `wz_achievements_list` shows what this machine knows,
and `wz_achievements_of` asks the server about anybody (it is public, like a
profile). While a replay plays or a spectator watches, call
`wz_achievements_mute("my-game", 1)`: the same code runs, and watching earns nothing.
At quit, `wz_achievements_shutdown("my-game", 2000)` (Rust: `Achievements::shutdown`)
lets a send under way finish, so an unlock on the very last tick reaches the server
now rather than with the next run or the launcher. A game killed mid-send leaves no
lock behind that holds up the next send: a lock whose process is gone is taken over
at once.

For an achievement with a `goal` (0.3.92), report progress instead:
`wz_achievement_progress("my-game", seat_account, "wins-100", wins, 100)` (or
`wz_achievement_progress_seat`); the highest value counts, and reaching the
goal earns it (1 when that is new here). `wz_achievement_progress_get` reads
it back, and `wz_achievements_stats("my-game", NULL)` (BLOCKS) says how many
players earned each one, for a rarity next to the name.

Reports are not proof, so nothing ranked may depend on them.

## Replays

Record every multiplayer game ([recommended features](warpzone-game.md#9-spectators-and-replays));
for single player it is an option. Your simulation must be deterministic, and it gets to the library as callbacks,
which run on your thread from inside the replay calls and nowhere else:

```c
wz_replay_game game = { .user = &sim, .snapshot = snapshot, .restore = restore,
                        .step = step, .checksum = checksum };
wz_replay_writer *w = wz_replay_writer_create(path, header_json, NULL, &game, seats);
/* every tick */
wz_replay_writer_input(w, seat, input, input_len);       /* each seat with an input */
wz_replay_writer_stat(w, "income", 512.0);               /* a key the header declares */
wz_replay_writer_event(w, "kill", "{\"seat\":2,\"unit\":\"unit.archer\"}");
simulate_tick();
wz_replay_writer_end_tick(w, &game, seats);
/* game over */
char *done = wz_replay_writer_finish(w);                 /* {"end_tick","duration_ticks"} */
```

Name the file as you like: recordings are known by their first bytes. A game
that gives them an ending of its own (`.wuselreplay`) names it in the
descriptor's `[replays] extension`, writes new files into
`<home>/replays/<game>/` with it, and keeps reading `.wzreplay` there
([file endings](warpzone-game.md#file-endings)).

For the lists of replays on the website and on a game's own site (0.3.94), put
`"map"`, `"mode"` (the game's names, one line of up to 64 bytes) and the room's
`"metadata"` in `header_json`, and upload with the winning seats:
`wz_replay_upload_won(NULL, "mygame", path, winners, n, NULL)` (Rust:
`Api::upload_replay_won`). A rated ladder match's replay takes its winner from
the match's result instead.

**What you write must not hold the original game or a player's name.** A keyframe
is your own state: refer to the player's assets by ID, so nothing of the original
ends up in a file people share. Refer to players by seat: names go in the header's
`participants` and nowhere else, because the server strips them from there and
cannot see into the rest. The library takes names out of seat commands and refuses
events with anything but numbers, booleans and short ids. See
[kit.md](kit.md#replays) for all of it.

Watching: `wz_replay_open`, `wz_replay_start`, `wz_replay_step` per tick,
`wz_replay_seek` for any tick, `wz_replay_stats` and `wz_replay_events` for the
charts, `wz_replay_desyncs` for where the game differs from the recording. A file
cut off by a crash reads up to its last whole chunk. `wz_replay_resume` plays on
from a tick with any players or bots and starts a new replay that links to this one.

The launcher starts your game for this:

| Arguments | Means |
|---|---|
| `--warpzone-replay <file>` | open the viewer on this file |
| `--warpzone-resume <file> --warpzone-tick <n>` | open the seat screen for this tick |

Read them with `wz_replay_launch_json` (Rust: `ReplayLaunch::from_env`), on Android
from `warpzone.args` like the others.

A replay records the exact build. Starting that build is the launcher's job:

```rust
let inst = warpzone_core::install::install_build(&api, &desc, &header.game_version, &mut |_| {})?; // fetched from its GitHub release if it is not here
let args = warpzone_kit::replay::ReplayLaunch::Watch { file }.args();
warpzone_core::install::launch(&desc, &inst, &args)?;
```

With a `rules` field in the header (0.3.98), the launcher starts any build with
that rules number instead: the current one if it has it, else an installed one,
else the newest the server keeps for it; only without one is it the exact
`game_version`. So never delete a GitHub release of a game with replays, and let
your game compare `rules` (or, without it, `build`) and `data_hash` in the header
with its own before it plays one.

Upload with `wz_replay_upload(account, game, path, server)`; the size limit is
`limits.max_match_replay_kb` in `/api/v1/info`. The uploader must be among the
`participants`, by server account id. What a server does with it is in
[api.md](api.md).

## Spectators

Mark `spectators` in `[features]` if your game can do replays: spectators load a
keyframe and simulate forward. Rooms say who may watch:

```c
wz_host(wz, "{\"max_players\": 4, \"spectators\": \"friends\", \"spectator_delay_s\": 10}");
wz_set_spectators(wz, "everyone", 120, -1);    /* later; the only way for a ladder room */

/* Host: open the writer with {"stream": true}, then */
wz_spectator_feed *feed = wz_spectator_feed_new(w, delay_s);
/* WZ_EVENT_SPECTATOR_JOINED → wz_spectator_feed_add(feed, e.peer)
   WZ_EVENT_SPECTATOR_LEFT   → wz_spectator_feed_remove(feed, e.peer) */
wz_spectator_feed_pump(feed, w, wz);           /* every frame */

/* Spectator */
wz_join_spectator(wz, room, NULL, NULL);
/* WZ_EVENT_PEER_DATA on WZ_SPECTATOR_CHANNEL → wz_spectator_receive(rx, e.data, e.len) */
wz_spectator_advance(rx, &game, ticks_this_frame);
```

Spectators hold no seat, do not count against `max_players`, and get
`WZ_EVENT_ROOM_JOINED` like anybody. On the host they are not peers:
`WZ_EVENT_PEER_JOINED` is not sent for them, `wz_broadcast` skips them, and what
they send is dropped. The delay is in game time, also for the keyframe a late joiner
starts from, and ranked games keep at least 120 s. Details in
[kit.md](kit.md#spectators).

## Languages

Everything we write exists in `en`, `de`, `fr`, `es`, `zh-Hans` and `ru`
([recommended features](warpzone-game.md#10-languages)). The text the library labels is built
in; add yours as [Fluent](https://projectfluent.org/) catalogs:

```c
wz_i18n_add_dir("i18n");                       /* every i18n/<lang>.ftl */
char line[128];
wz_i18n_text("wz-tile-seat", "{\"seat\":2}", line, sizeof line);
```

The language is the launcher's setting, then the system's, then English, and a key
it lacks comes from English. `wz_i18n_language` says which it is, and
`wz_i18n_set_language` is for a language option of your own. Never translate the
original's text: it shows in whatever languages the player's copy has.

## Game files the launcher found

For every `[[data]]` requirement the launcher found a source for, it starts the
game with `WARPZONE_DATA_<ID>=<path>` in the environment (`id = "rom"` →
`WARPZONE_DATA_ROM`; upper case, `-` and `.` become `_`), on every start, and
with the descriptor's `import_args` until the `present` path exists. Read the
variable at start: import from it if you have not yet, or simply use the
files there. That way the player never has to point your game at files the
launcher already found.

On Android the launcher cannot hand files to your game, so your game asks for
them (a file or folder picker). The player's other devices can send them to the
phone ([launcher](launcher.md#game-files-to-another-device)): they land in
`Download/Warpzone/<game id>/` — a file under its own name, a folder as
`<folder>/…`. Open your picker there (`DocumentsContract.EXTRA_INITIAL_URI`
with `content://com.android.externalstorage.documents/document/primary%3ADownload%2FWarpzone%2F<game id>`)
and say so in its prompt.

A game with no picker (a NativeActivity cannot get a picker's result) can
import a zip instead: set `android_zip = true` on the `[[data]]` entry and a
sent folder arrives as one `Download/Warpzone/<game id>/<folder>.zip`
(`application/zip`; every entry under `<folder>/`, stored, not compressed),
which the player taps in the Files app (VIEW) or shares (SEND) to your game.
Needs launcher and server 0.3.6; older launchers unpack it as usual.

## 7. Updates and changelogs

```c
wz_check_update(wz);
/* WZ_EVENT_UPDATE {"current":"1.2.0","update_available":true,
                    "latest": {...}, "changes":[{"version","name","notes",...}]} */
```

* Show `changes[].notes` (Markdown from your GitHub release) on the first
  start of a new version, and an "update available" hint when
  `update_available` is true.
* **A game may update itself** (2026-12-27). Exactly one side does it: whoever
  installed the copy. On the desktop, `.warpzone-managed` in the program's
  folder means the launcher did, and **your updater stays silent** then. On
  Android, ask the system which app installed the package
  (`PackageManager.getInstallSourceInfo(...).installingPackageName`, before
  API 30 `getInstallerPackageName`): a Warpzone launcher is any package that
  takes the action `gg.warpzone.launcher.WARP`, whatever its application id,
  as the launcher's own check does ([launcher](launcher.md)); being *started*
  by the launcher does not count. Check each download against a published
  hash, never update during a match, and let the player switch it off.

## Reporting crashes and problems

Send your game's real faults to the server instead of a log nobody reads;
they reach whoever looks after the game on that server:

```c
/* a caught fault: a corrupt save, a failed load, a failed assertion */
wz_report(wz, "bug", "save file failed to load", details);

/* a crash: in your crash handler write what you know to a file; send it on
   the next start (wz_report_problem needs no client and may block) */
wz_report_problem(NULL, "my-game", "1.2.0", "crash",
                  "SIGSEGV in render_frame", backtrace_text);
```

* `title` is one line that stays the same for the same fault (keep
  addresses, times and counts in `detail`): identical titles are counted,
  not repeated.
* Only real faults — never ordinary player mistakes — and never passwords,
  tokens or personal data. The home directory and login name are removed.
* Started from the launcher, a crashing game (killed by a signal, a non-zero
  exit) is already reported with its last log lines; your own reports add
  what only the game knows (a stack, the state it was in).
* **Consent** (2026-12-27). Send no crash report before the player has seen
  that the game does so and could switch it off. Say beside the switch what is
  sent and where it goes, above all if others can read it there. Remove names,
  paths and addresses. Without consent to online play, a report to Warpzone
  must not carry the account. Started by the launcher, the game finds the
  player's choice there in `WARPZONE_CRASH_REPORTS` (`1` or `0`, 0.3.98) and
  should follow it.
* **Files** (0.3.98): a report may carry up to 6 files (a picture, a log, the
  match's replay; 16 MiB each, 24 MiB in all, `limits.feedback_files` in
  `/api/v1/info`, feature `feedback_files`). `POST /api/v1/feedback` answers
  with an `upload_key`; then `PUT /api/v1/feedback/{id}/files/{name}` each file
  with the header `x-upload-key`, within an hour ([api](api.md)). The game's
  maintainers fetch them with `wz feedback files <game> <id>` and the game's
  publish token. Read the key as `upload_key`; since 0.3.99 the answer also
  carries it as `upload` for game builds written against an earlier draft
  (that name goes again in a later version). Send the files with the report
  itself; a separate report titled "Files of report …" that arrives without
  files is kept but not passed on to the game's maintainers.
* No libwarpzone? `wz report <game> crash "<title>" --detail file`, or POST
  to `/api/v1/feedback` ([api](api.md)) — `WARPZONE_SERVER` holds the server
  when the launcher started the game.

## 8. Testing locally

```sh
cargo run -p warpzone-server -- --config dev/server.toml     # http://127.0.0.1:2998
export WARPZONE_SERVER=http://127.0.0.1:2998
WARPZONE_HOME=/tmp/a ./my-game &      # first player (own identity)
WARPZONE_HOME=/tmp/b ./my-game        # second player
```

**Tests and dev runs never touch a public server.** `WARPZONE_OFFLINE=1`
(or `warpzone_core::set_offline(true)` in a test) makes every HTTP request of
warpzone-core to a host that is not this machine or the local network fail as
unreachable before anything is sent: no accounts registered, no rooms hosted
on warpzone.gg; the client falls back to LAN mode, and a test server on
127.0.0.1 still works. Set it in your test harness and CI.

* Each `WARPZONE_HOME` is a separate identity; register a different name in each.
* `wz host my-game` / `wz join my-game <code>` start a test peer that echoes
  data — handy as the "other side" while you develop. The host echoes each
  message on its channel and as reliably as it arrived.
* `wz join my-game <code> --relay` forces the relay, so you can test that
  path on one machine. In a game (Rust or the C library), set
  `WARPZONE_FORCE_RELAY=1` in its environment for the same; `Client::force_relay`
  does it from code.
* `wz netcheck` shows the addresses the server sees for this machine.

## 9. Rust games

Use `warpzone-core` directly; [`client::Client`](../crates/core/src/client.rs)
is the same API as the C library with Rust types:

**Getting the source.** A Rust game takes warpzone-core / -kit
as a path dependency from a copy of the source: copy the tree of a release
into the game's `ext/warpzone` (it is the whole workspace — the crates
inherit version and dependencies from its root `Cargo.toml`) and depend on
`warpzone-core = { path = "ext/warpzone/crates/core" }` (likewise `crates/kit`).
A git dependency on the repository, pinned to a commit, works too.

```rust
use warpzone_core::client::{Client, Config, Event, HostOptions};
let mut wz = Client::new(Config::new("my-game", "1.2.0"))?;
wz.host(HostOptions { max_players: 4, ..Default::default() });
loop {
    wz.poll();
    while let Some(e) = wz.next_event() {
        if let Event::PeerData { peer, data, .. } = e { /* … */ }
    }
}
```

The recommended features on top of it — seats and resilient multiplayer, the per-seat
account picker, Xbox-style glyphs and the input mode, the sync prompts,
warp mode and the [warp menu](warp-menu.md), common settings, bot ratings
and headless training — is [`warpzone-kit`](kit.md). C games get the same parts through
the "warpzone-kit" section of `warpzone.h` ([kit.md#c-api](kit.md#c-api)).

## Checklists

**Tier 0** — descriptor with `[tier0]` (transport, game port, settings,
launch-file templates, arguments); verify a staged game end to end between
two machines on different networks.

**Tier 1** — `wz_create` once the player wants online play, or at start when
the launcher started the game; `wz_handle_launch`, a "connecting…"
screen, errors shown.

**Tier 2** — username prompt; host screen with visibility, entry and
audience; room browser with audience and version filters; code entry; knock
handling; connection status (direct/relayed, RTT); peer leave and room
close handled; `wz_set_closed` when the game starts.

**Accounts and sync** — the account as the first option of each seat (with
link code and new account), player settings applied on switching;
`wz_accounts_reconcile` when online; fetch while loading with the "use the
newer progress?" prompt; upload prompt on quit (or instead one switch, off by
default, when the game merges both sides without losing anything, with
"delete everything in the account" beside it); cloud saves in the load
screen; local players named when hosting or joining.

**Tier 3** — ranked queue UI and result reporting with a state hash; score
submission; mod sync before connecting and loading in lockfile order;
update/changelog screen; your updater only where nobody else installed the
copy (`.warpzone-managed`, Android's installer), never during a match, with a
switch.

**Friends, achievements, replays, languages** — friends-only rooms in the host
screen; achievements unlocked per seat, muted while watching; every multiplayer
game recorded, with state that refers to assets by ID and players by seat, and no
names outside the header; `--warpzone-replay` and `--warpzone-resume` handled;
spectators on the stream only; all your own text in six languages.
