# Launcher internals

What the launcher does on a player's machine, for the curious and for
packagers. Source: [`crates/launcher`](../crates/launcher).

## Command line

```text
warpzone                            open the launcher
warpzone warpzone://join/<room>#…   open an invite link
warpzone warpzone://replay/<server>/<id>#…
                                    open a shared replay
warpzone --play <game>              update if needed, start the game, exit (Steam shortcuts use this)
warpzone --warp <game> [--handoff <file>] [--players <ids>]
                                    install if needed, start the game in warp mode, exit (games switching games)
warpzone --background               start hidden (the autostart entry of background mode)
warpzone --screenshot-dir <dir>     render every screen to PNG and exit (docs, tests)
warpzone --render-art <dir>         write every game's generated artwork and exit
warpzone --add-to-steam             menu entry, warpzone:// links, a Steam shortcut for the launcher and
                                    the Steam compatibility tool, then exit
warpzone --install-steam-compat     the Steam compatibility tool "Warpzone", then exit (Linux)
warpzone --write-steam-compat <dir> [--vanilla]  the tool's files without the `warpzone` link (a hand install)
warpzone --steam-compat <verb> <cmd…>
                                    what the tool runs when Steam starts a game with it
```

A second start hands its arguments to the running launcher (a loopback TCP
port recorded in `<data>/launcher.port`) and exits, so invite links,
`--play` and `--warp` work while it runs. It exits only once the running
launcher answered `WARPZONE OK`, which it sends after its window took the
start (within 3 s); without that answer — a stale port now used by another
program, a launcher whose window does not come up — the new start opens its
own window, takes the port and reports the fault (2026-11-23: on the Steam
Deck in Game Mode every start ended at once without a window).

A start by Steam (`SteamGameId` set: a Steam shortcut, the Deck's Game Mode)
never hands over: Steam shows only the window of the process it started and
counts the "game" as ended when that exits. It sends `--hand-over` instead —
the running launcher ends if it is idle (no game running, no download, room
or queue) — and opens its own window. `--warp` from a game (which inherits
Steam's variables) still goes to the running launcher.

## Files

| Path | What |
|---|---|
| `<data>/identity.key` | device key, shared with games and `wz` (mode 0600) |
| `<data>/launcher.json` | settings: background mode, auto-update, hidden games, extra data folders, seen versions, server, replays uploaded from here |
| `<data>/settings.json` | settings for all games: display, resolution, vsync, volumes, language ([below](#settings-for-all-games)) |
| `<data>/accounts/` | the further accounts of this computer, their player settings and sync caches ([players](players.md#several-players-on-one-machine)), and what each earned (`achievements/<game>/journal.json`) |
| `<data>/replays/<game>/` | replays recorded on this computer, written by the games |
| `<data>/cache/replays/` | replays opened from the server or a link, the newest 32 |
| `<data>/catalog-full.json` | the game catalog as the server sent it last: the library and `--warp` work offline |
| `<data>/catalog.json` | the same with only the keys every kit before 0.3.5 knows (`warp::catalog::for_older_kits`): games list what they can switch to |
| `<data>/launcher.path` | where the launcher is, for games that switch to another game through it |
| `<data>/games/<game>/<version>/` | installed games; `current` and `previous` name the active and rollback versions |
| `<data>/games/<game>/<version>/.warpzone-managed` | marks a launcher install: the game's own updater stays silent |
| `<data>/mods/<game>/` | installed mods and `active.lock.json` |
| `<data>/cache/griddb/` | SteamGridDB grid lists (kept a week) and downloaded tile pictures |
| `<data>/cache/tiles/` | the server's launcher-only tiles, `<game>-<hash>.img` |

`<data>` is `~/.local/share/warpzone` on Linux (or `$XDG_DATA_HOME/warpzone`),
`%APPDATA%\warpzone` on Windows, `~/Library/Application Support/warpzone`
on macOS; `WARPZONE_HOME` overrides it.

## macOS

`warpzone-launcher-<version>-macos-universal.tar.gz` (0.1.11+) holds
`Warpzone.app`, one universal binary for Apple Silicon and Intel, macOS 11
or newer. It is ad-hoc signed, not notarised: move it to Applications and
open it the first time with right-click → *Open* (macOS 15: *System
Settings → Privacy & Security → Open Anyway*). It updates its own binary
like the Linux tarball. The library shows games whose descriptor has a
`macos` build. Background mode starts at login through a LaunchAgent
(`~/Library/LaunchAgents/gg.warpzone.launcher.plist`), notifications go
through `osascript` to the Notification Centre, `warpzone://` links are
claimed in the bundle's Info.plist and arrive as an Apple Event
(*Open warpzone:// links* re-registers the bundle with `lsregister` after
it moved), and *Add to Steam* writes to Steam for Mac
(`~/Library/Application Support/Steam`). Since 0.3.13 it is cross-built
on Linux (by the release build script, stub frameworks from
`tools/macos-stubs.py`); not notarised until there is an Apple Developer ID.

## The launcher updating itself

At start and every 30 minutes after (whatever *Update games automatically*
says) the launcher asks the server whether a newer launcher exists. **As an AppImage** it downloads the new
AppImage next to the running one, verifies it against GitHub's SHA-256 digest
and renames it over the old file; the running copy stays mounted until it
exits, so the new version starts next time. The AppImage also carries
update information (`gh-releases-zsync`), so AppImageUpdate or AppImageLauncher
can update it too. **Unpacked** (`.tar.gz`, `.zip`) it replaces its own
executable the same way. Shortcuts, autostart entries and the `warpzone://`
handler always point at the AppImage file (`$APPIMAGE`), never at its
temporary mount. A launcher running in the background (window closed)
restarts itself into the new version as soon as no game, room or ranked
queue is active; with its window open it says the update is installed and
starts it next time. `WARPZONE_NO_SELF_UPDATE=1` turns self-updates off.

A build with a server of its own (`WARPZONE_DEFAULT_SERVER`, see
[self-hosting](self-hosting.md#a-private-lan-instance)) can update from that
server's hosted `@launcher` release, without GitHub, and looks every 5 minutes
instead of 30. It then trusts the hash that server states. The project's own
builds refuse a hosted launcher release, wherever they are pointed.

## The private beta key

On a server with [public games and a private beta](self-hosting.md#public-games-and-a-private-beta)
(warpzone.gg since 2026-12-21) the library shows the public games; Settings →
About → **Beta key** (desktop) or Settings → **Private beta** (Android) takes
the key that shows the rest. It is checked with the server first (`"beta":
true` in `/api/v1/info`) and kept only if it counts: on the desktop in
`<home>/beta-key` (mode 0600), so the CLI and every game on warpzone-core send
it too (`warpzone_core::beta`, header `X-Warpzone-Beta-Key`, only to the
default server, `WARPZONE_SERVER` and the launcher's own server setting;
`WARPZONE_BETA_KEY` overrides it); on Android in the launcher's preferences,
sent only to its own server. **Forget** takes it away again. Launchers built
with the access path in their default server (every one installed before
0.3.77) need no key and update from the `@launcher-beta` channel, so they keep
that path.

A game that got a new id on the server (`GET /api/v1/renames`, e.g. the Wusel
Engine, 2026-12-21) takes its local saves along: the desktop launcher moves
`saves/<player>/<old>` and `replays/<old>` to the new id at its next catalog
refresh, unless the new one exists already. The server moves the account's
synced data, achievements, scores and replays itself.

## Installing and updating

One click: the launcher downloads the release asset for this platform and
verifies it against **GitHub's own SHA-256 digest** of the asset (or the
release's checksum file) — fetched from GitHub, not from the Warpzone server.
A [hosted](descriptors.md#hosted-releases) game comes from the server and is
verified against the SHA-256 the server states, so it trusts that server, and
GitHub is not asked at all.
Descriptors with a `minisign_key` also need a valid signature. The release
is downloaded into `<game>/.download/`, hashed, then unpacked into a staging
directory; nothing replaces the installed version unless the hash matches.

**A download that breaks off continues** (0.3.74, 2026-12-17: the request
was to resume interrupted downloads instead of starting over, desktop and
Android): the bytes go to `<file>.part`; a connection that breaks or stays
silent for 30 s is picked up again where it stopped with an HTTP range
request (hosted releases are served with ranges; a server that answers with
the whole file starts it over), up to five attempts in a row without
progress, waiting 1 s after one that made progress, else 2, 4, 8, 16 s. When it still fails, or the launcher is closed, the part
stays and the next try continues it — if it is the same URL with the same
expected hash (`<file>.part.src`); a download without a known hash continues
only within one try. The hash is checked over the whole file at the end. The
same holds for the launcher's own updates (`.warpzone-update/`,
`Warpzone.AppImage.new`). Before 0.3.74 the HTTP client's 60-second limit
(ureq's `timeout_global`, which counts the response body too) also applied
to downloads, so one that took longer than a minute broke off; downloads now
have no total limit, only the 30 s of silence.
The previous version stays for rollback; older ones are removed, except builds
fetched for a [replay](#replays), which stay next to it.

With *Update games automatically* on, updates install in the background
(when the launcher runs) and before every start.

**In the order the library shows the games** (0.3.64, 2026-11-29: the
request: "dass die Spiele in der Reihenfolge geupdatet werden, wie sie
angezeigt werden. Also zuletzt gespielte Spiele sollten zuerst upgedatet
werden"): `App::library_order` is the library's own order — the games played
last with these players, then the others that fit the round, then those that
do not, then games the library hides — and the background updates are queued
in it. A game that was running when its update came is updated when it ends.

**At most three downloads at once** (0.3.48, 2026-11-19: the request: "make
the launcher download at most three updates concurrently"): installs,
updates and the builds fetched for a replay share three slots
(`jobs::MAX_DOWNLOADS`, a semaphore around the download). A download takes
its place in the queue (`jobs::Turn`) when it is asked for, on the UI
thread, so the order does not depend on which worker thread runs first; what
the player starts (an install, an update, a Play that updates first, a
replay's build) goes before every background update still waiting. A game
waiting for a slot says *Waiting for another download…* on its tile and
page; the others carry on.

**Play now** (0.3.64, 2026-11-29: the request: "eine Möglichkeit …, ein
Spiel sofort zu starten, egal ob es updated oder nicht"): an installed game
whose update is waiting, queued or downloading has *Play now* on its page
(the big button while it updates, beside *Update* otherwise) and in the
tile's right-click menu. It starts the installed version at once
(`App::play_now`; a Play that was waiting for the update starts with its
arguments). The update carries on beside it: a version is its own directory
and `current` changes atomically, so the running version is not touched
(it stays as `previous`), and the next start has the new one.

## Starting a game

Play starts the game with its output in `<data>/games/<game>/last-run.log`,
shows *Running*, and minimizes the launcher so the game (and its first-start
dialogs) is in front; the launcher comes back when the game ends. If it ends
with an error within 30 seconds, the game page shows why, with the last lines
of that log. Found game files go to the game as `WARPZONE_DATA_<ID>`
environment variables ([integration](integration.md#game-files-the-launcher-found)),
the settings for all games as `WARPZONE_SETTINGS=<data>/settings.json` and
the launcher itself as `WARPZONE_LAUNCHER` (for switching games).

## Settings for all games

*Settings → For all games* sets what every Warpzone game starts with:
display mode (*Borderless*, the default, *Fullscreen* or *Windowed*),
resolution (*Desktop*, the default, or a size up to the monitor's), vertical
sync, volume, music and effects volume, and the language (*Automatic* follows
the system). The launcher itself follows the language at once, and within a few
seconds when another program changes the file. The launcher writes them to
`<data>/settings.json`:

```json
{ "display": "borderless", "resolution": "desktop", "vsync": true,
  "volume": { "master": 1.0, "music": 0.8, "effects": 1.0 }, "language": "auto",
  "warp_by_default": true }
```

(`warp_by_default` only when *Start games in warp mode* is on, see [Warp](#warp).)
They are each player's own (2026-11-07): every player keeps theirs in
`<data>/saves/<save id>/settings.json`, and `<data>/settings.json` is always
the current player's copy — a player switch writes the new player's there
(a new player starts from the defaults; the first player ever adopted what
the file had), and a change another program makes to it goes into the
current player's copy.
Games read the file when they start (Rust games with
`warpzone_kit::settings`), so a change applies from the next start. Volumes
are perceptual — every game maps them through the same curve, so 50 % is
equally loud everywhere. Keys the launcher does not know (a newer launcher's,
a game's) are kept when it saves. A game may still offer its own overrides.
With a controller, the − and + beside each volume change it in steps of 5 %.

## Warp

⚡ **Warp** starts a game straight into play: it continues where the same
players left off, or starts a game with their settings of last time,
skipping every menu (`--warpzone-warp`).
Only games whose descriptor says `[features] warp = true` get it: on the
game page next to *Play* (X on a controller), on a library tile under the
mouse (top left) and in its right-click menu.

A game switches to another one with `warpzone --warp <game> --handoff
<file>` (`warpzone_kit::warp::switch_to` finds the launcher through
`WARPZONE_LAUNCHER` or `<data>/launcher.path`). The launcher starts it at
once from the cached catalog when it is installed, without a window; it
shows its window only when the player is needed — to install the game
(whose files must be on this computer), to update it first, or when its
files are missing. The game gets `--warpzone-warp --warpzone-handoff
<file>` (and `--warpzone-players <ids>` when given `--players`); the
hand-off file is passed on untouched. Then the launcher exits, or stays in
the background when background mode is on; a running launcher takes the
`--warp` over without showing up. A game without warp mode is simply
started. Before it starts an installed game it waits (up to 15 s, 0.3.27)
for its game-files search, so the game gets `WARPZONE_DATA_*` and its
import arguments like a start with *Play*.

**Start games in warp mode** (*Settings → For all games*, 0.3.11+) makes
warp the default: `"warp_by_default": true` in `settings.json`. The big
button of a game with warp mode is then ⚡ *Warp*, the second one *Start
with menus* (X on a controller, also in the tile's right-click menu); `--play`
(Steam shortcuts) warps too. Because the games read the setting themselves
(`WarpLaunch::from_env`, `wz_warp_launch_json`), a game started on its own —
a desktop icon, its own Steam entry — also warps, once it is built with kit
0.3.11 or newer. Only a start without any `--warpzone-*` argument or invite
link warps by default; the launcher sets `WARPZONE_WARP=0` for every start it
did not mean as a warp (`1` forces one). Android: the same switch in the
app's Settings, for starts from the launcher (an Android game cannot read
another app's settings).

**Vanilla** (0.3.48, 2026-11-19): a game whose descriptor says
`[features] vanilla = true` gets a *Vanilla* button beside Play (game page,
the tile's right-click menu; the Android launcher's game page too). It
starts the game with `--warpzone-vanilla` and `WARPZONE_VANILLA=1`: the
Warpzone engine, but the game looks like the original — no warp UI, no
Warpzone integration, none of the other enhancements (the game reads it with
the kit's [`vanilla`](kit.md#vanilla-mode)). Such a start never warps, and
leading an online party does not make the game host. The Steam tool
"Warpzone (vanilla)" starts games the same way.

**Choosing a game** (*Settings → Launcher*, `tile_action` in
`launcher.json`): what a click on a library tile (A on a controller) does —
*Show details* (the default), *Play* (an update first when one is waiting
and automatic updates are on) or *⚡ Warp* (Play for a game without warp
mode). *Play* on a tile always starts with the menus, also while *Start
games in warp mode* is on (2026-11-30: tile set to Play, and Generals still
warped); that switch changes the game page's buttons, *⚡ Warp* the tile.
A game that is not installed or needs its files opens its page. The
page is always one step away: Y, the right-click menu, or the "i" that
appears on the tile under the mouse; on Android a long press (Y).

## Players

**Switching players** (2026-11-06): with more than one account on the
computer, the name at the top right is a menu of them (a drawn person icon,
the name and a drawn arrow; on a controller
View opens [*Who plays?*](#local-party) instead, 2026-11-12; on Android, tap the name; Android
games get all the launcher's players with their names, `warpzone.players`,
so their player lists match the launcher's — see
[integration](integration.md#android)). The player
chosen is the computer's current player: games started from the launcher
play and save as them (`--warpzone-players <id>`, since 0.3.26 also for
the first player, so a game never keeps another seat-1 player it
remembered), each player has their
own save data in every game, and the launcher's own settings (hidden games,
tile art, what a tile does, interface size, crash reports, seen changelogs)
are theirs too, and so is every other setting (2026-11-07: none is
exempt) — server, data folders, background mode, automatic updates and the
settings for all games. One exception (2026-11-08): the library's
filter *Installed* / *All games* stays the computer's (flat
`show_all_games`, `settings::COMPUTER_KEYS`), so switching the player with
View does not flip it; only X or the filter itself does. A player switched to for the first time starts from
the defaults; settings a player had before 0.3.25 kept per computer (server,
data folders, background mode, automatic updates) start as the computer's
values. The *Friends*, *Achievements* and *Replays*
tabs show the current player; choosing another account there switches too.

The *Players* tab lists every account on this
computer — name, linked or waiting to register, when it last played — and
does for each what used to be the identity settings: *Show link code* (for
another device), *Show recovery code*, *Remove from this computer…* (it says
first what that would lose: the only device of the account, a recovery code
never shown here, changes not uploaded yet; the computer's first account
stays) and *Delete account…*. A confirmed delete, *Remove this device
only* or removal takes the card off the list at once; the list read right
after the change replaces it, and a load started before the change is
dropped (2026-11-08). Deleting the computer's first account leaves it on the
list without a name, ready for a new one. *New account* works offline: the name is
registered as soon as a server answers. *An account from another device*
takes a link code made there. It is the same list every game shows in its
setup screen ([players](players.md#several-players-on-one-machine)).

**Names** (2026-11-12): every account without a registered name — none
yet, one taken on the server, or one still waiting to register — has a name
field, and why a name does not do (too short, characters, reserved, already
an account on this computer) shows under it while typing, the same check
for *New account* and the party's new players (`party::name_problem`).
Before, only a taken name or none got the field, and its button simply
stayed grey: on the Deck an account named like one linked later (`Robin`
pending and taken, then the real `robin` linked) looked stuck
(2026-11-11). *Remove from this computer…* puts the controller on the
question's *Remove* button.

The computer's first account has *Remove from this computer…* too while its
name is not registered — taken on the server or still waiting (0.3.48,
2026-11-19: the request: "I still can't remove my account with "name
taken" name.. Says to chose a name first"). It cannot leave the computer
(its key is the device's), so removing drops the name: it stays as a player
without a name, ready for another one, as after a delete. Before, the first
account with a taken name had neither *Remove* (first account) nor
*Delete* (not registered), only the field asking for a name.

## Local party

*Who plays?* (2026-11-12; since 0.3.48, 2026-11-19, the same dialog as in
the games: the request: "implement "who's playing" changes from warp ui in
the launcher as well: one controller for all, switch to list etc"; before,
one panel per controller after the 2026-11-17 prototype) is **one big drawn
controller for everybody** ([warp menu §4](warp-menu.md), "Who plays? as
one big controller"). `party.rs` drives the kit's model
`warp_ui::who_plays::WhoPlays` (the rules, the list's layout `fit_list`, the
button places `position`, the keyboard `keyboard_rows`) and only draws it
in egui and acts on its events.

* **Every account has a fixed button**, the same on every controller, in the
  order the accounts came: A, B, X, Y, D-pad ▲ ▶ ▼ ◀, left stick ▲ ▶ ▼ ◀,
  right stick ▲ ▶ ▼ ◀, LB, RB, LT, RT, L3, R3 — 22 buttons (`ButtonMap`,
  `<home>/launcher-party.json`, kept from before). Each name sits next to
  its button on a leader line; account 23 and later are in the list only.
* **Choosing**: every controller presses its name's button, all at the same
  time. The strip on top shows each controller's state ("✓ Kim", "Kim ·
  before", "choosing …", "not playing", "typing a name …"); a name carries
  the marks of the controllers that chose it (solid) or held it before
  (dashed), the button a ring in their colour. Taking an account another
  controller has moves it there, and that controller chooses again.
* **Nobody is pre-selected** (0.3.57, 2026-11-22, the request: "Da sollen
  keine Spieler vorbelegt sein. Jeder muss seinen Knopf drücken."): the
  start's question shows every controller as *choosing …*, not the
  assignment of last time; only a controller that already sits (View
  reopening it, a new controller joining) shows its seat as *before*. Before,
  the first controller taking the account remembered on the second counted
  as the second one's answer and the dialog closed at once.
* **Start (Go) goes at once** with the choices as they are; a controller
  without a choice does not play. **It closes by itself as soon as every
  asked controller has chosen** and nobody types or waits for a new account
  (0.3.55, 2026-11-20, the request: "sobald alle Controller einen Spieler
  ausgewählt haben, direkt das Overlay schließen … Keine paar Sekunden
  warten"; it was 3 s, games keep those 3 s): after a mistake, View brings it
  back. When it closes, the controller's focus is on the library's first game
  shown (0.3.55, 2026-11-20: nothing was focused, so A did nothing until the
  D-pad moved).
* **View (List) switches everybody to the full-screen list** and back: every
  account, then *New account*, *Play as a guest*, *Enter link code*, *Not
  playing* and *Remap buttons* (the launcher has no remap: it says that is
  done in a game's warp menu › Players). It never scrolls (columns and size
  fit all entries); **one cursor per controller**, D-pad/left stick move, A
  chooses.
* **Typing for everybody at once** (a new name, an 8-character link code):
  a field per typing controller under the list and **one shared on-screen
  keyboard** with a cursor per controller; A types, X deletes, Y space,
  Start done, B cancels. Names follow Warpzone's rules (`name_problem`;
  letters such as ü or a space on the keyboard are refused with the usual
  message).
* Mouse, touch and keyboard act for the outlined controller (the last that
  pressed; a click on its chip in the strip or Tab picks another): click a
  button, a name, a list entry or a key; arrows, Enter, Esc and typing work.

While it is open, the controller hint bar at the bottom is not drawn
(2026-11-20, the request: "bottom button bar shouldn't be on top of \"who
plays\" - the labels are wrong there anyway"): the picker shows each
controller's own buttons.

**When it asks** (2026-11-17, "Spielstart und Weitergabe"): at the
launcher's start with **two or more controllers** connected, all of them —
once this computer's accounts are loaded too (2026-11-20: asked before them,
the picker listed no accounts and dropped the remembered seats; a picker that
is open when the accounts arrive takes them in) —
what the device remembers is only shown as "last", and must be confirmed;
with none or one, nothing is asked. A controller plugged in later is asked
**alone** (all of them when it makes two). View on any controller, or the
player count at the top, asks every connected controller (without
controllers: the keyboard). A controller pulled out keeps its seat; when it
comes back it is the same player, without a question.

Seat 1's account becomes the computer's current player — unless these
players (two or more accounts, in any seats) played together before: then
the one who was the current player last time with exactly them is it again
(0.3.55, 2026-11-20, the request: "merk dir für diese Kombination Spieler,
welcher letztes Mal der Hauptspieler war und nimm den wieder"). Choosing
another current player while they are seated (the name at the top) is
remembered too; kept per sorted set of account ids as `mains` in
`<home>/launcher-party.json`. Every game the
launcher starts gets the party in one fixed order (0.3.56, 2026-11-22, the
request: "am besten … wenn der Hauptaccount immer der erste ist, der
übergeben wird und die anderen immer in alphabetischer Reihenfolge"): **the
main player first** — the computer's current player, the name at the top,
so switching it there changes who comes first — then the other accounts by
name (case-insensitive, then id), guests last; who pressed first no longer
matters, the same players always arrive the same way. A current player who
is not seated (switched at the top to someone outside the party) changes
nothing but leaves the order by name. The game loads and saves as the first
(docs/integration.md "The launcher's party"). It gets the accounts as
`--warpzone-players a,b,c` (guests left out), every seat with its
controller as `WARPZONE_PARTY` (a JSON list of `{"account", "device",
"seat"}` numbered in that order, `""`: a guest), and **every answered input** — those that do not
play too — as `WARPZONE_INPUTS` (a JSON list of kit `HandoffInput`s,
[kit](kit.md#the-hand-over-of-answered-inputs-2026-11-17)). **⚡ Warp**
writes all of it as a [hand-off](kit.md) (`<home>/warp/handoff-*.json`,
`from = "warpzone"`, `inputs`). That is the hand-over: as long as the same
controllers stay connected no later game needs to ask (games do not act on
`inputs` yet, 2026-11-17).

The party is the device's controller memory (2026-11-17): closing *Who
plays?* writes it to `<home>/controllers.json`, the same assignment the
games' warp menus edit — each seat's input to its account or a guest; an
input that does not play, or left the party, asks again in a game
(`Party::remember`). gilrs reads no serial number, so the launcher keeps a
controller under its model's key `pad:<guid>`, which games with a
serial-bearing key `pad:<guid>/<serial>` share — the newer assignment of the
two counts for both ([warp menu §4](warp-menu.md)); a second identical
controller is `pad:<guid>/#<n>` and is not shared. The Android launcher has
no party: on Android every game keeps its own file.

The launcher's controller ids are the games' (0.3.67, 2026-12-05, the
request: "teilweise hat nicht der ausgewählte Controller dann in den Spielen
funktioniert"): GUIDs are canonical (`canonical_guid`, no SDL name CRC —
gilrs never had one, SDL 2.0.16+ has), controllers Steam hides from games
(`SDL_GAMECONTROLLER_IGNORE_DEVICES` / `_EXCEPT`: the physical pads behind
its virtual gamepads) are left out of the launcher too, and `#<n>` counts
in event-node order, as SDL numbers Steam's virtual gamepads (`pad.rs`).

**Game Mode** (gamescope, 2026-12-05): the window is fullscreen and the
interface scales the 1280×800 layout to whatever resolution Steam gives the
launcher. A plain 1280×800 window was scaled by gamescope keeping its
aspect, so at 1920×1080 it filled only a 16:10 area with black bars.
The screen size is read in the zoom the input was measured with (the
previous frame's), not the one just set: mixing them made the size jump
back and forth several times a second at 1920×1080 (fixed in 0.3.72).

### Online party

Friends on other devices can join the party before a game starts
(2026-11-17, `online.rs`, server [API](api.md#online-parties)): *Friends* →
**＋ Party** next to an online friend asks them; they get a toast (with the
window hidden, a notification), the top bar shows the invitation, and the
*Friends* tab's *Online party* card has **Join** / **No, thanks**. The card
lists every device of the party (account, its players, device name, who
leads), lets the leader take someone out and anyone leave. *Who plays?*
shows the other devices' players under the panels; the player count at the
top counts them ("5 players · Online").

Each device tells the party what it brings whenever it changes (`PUT
/party/me`): the names of its seated players and the games it can play
(installed or installable here). **The leader starts the games**: Play or
⚡ Warp on a game that is online now first tells the server
(`POST /party/start`), then the game hosts — Play opens the game's host
path (its own host screen with `WARPZONE_HOST_OPTIONS`, the launcher's
lobby for tier-0 games), ⚡ Warp writes a hand-off with `room = {host:
true}`. The room it hosts reaches every member as `party_room`, and their
launchers **join it at once** with their own local party: a warp game in
warp mode (a hand-off with the room's id, code and invite), any other game
like *Join* on an invite. A member whose game is still running gets a toast
instead. Rooms a game hosts by itself later (an online warp inside the
games) are not followed — the games carry their players over themselves.

### The party's game list

With more than one player — seats here plus the players of the online
party's other devices — the library behaves like the warp menu's switch list
(2026-11-17, [warp menu §8](warp-menu.md#8-tab-switch-game-warp)):

* first **"Played last with exactly you"**: the games this exact set of
  players last started from this launcher, newest first
  (`<home>/launcher-recent.json`, kit `record_played` / `recent_games` with
  the player-set key; online players count as `@name`);
* then **"Games all N of you can play together"**: not more players at one
  device than the game plays locally; online, also an online game now, not
  more players than its rooms take, and every other device has it;
* folded at the end, **"N hidden (do not fit this round)"** — opened, the
  tiles are there, dimmed, each with its reason ("only up to 4 players",
  "Kim lacks the game"), and still open their page and play.

With one player the list stays as it was, with that player's recent games
first. The filter *Installed* / *All games* still applies.

## Friends

The *Friends* tab works for one account of this computer at a time: with several,
a row at the top chooses it, and the *Achievements* and *Replays* tabs follow.
It shows friends with what they play, online ones first, requests to answer and
those sent, and blocked players. *Add a friend* takes a name or a friend code and
sends nothing else: there are no messages. *Your friend code* can be copied or
replaced, which ends the old one. *Appear offline* holds on all the account's
devices. A friend's room shows *Join their game*, also for friends-only rooms, which
joins as that account (`--warpzone-players <id>` for one that is not the computer's
first). Removing, blocking and a new code ask first.

While the launcher runs it long-polls the server for the account shown here, which
keeps its list current, tells friends it is online, and brings requests as a toast or,
with the window closed, as a desktop notification. The other accounts of the computer
stay offline. When a game starts or ends, friends learn that too.

## Rooms and hosting

On a game page, hosting has three choices: who sees the room (*Public*, *Private*,
*Friends only*, which needs a player name and has no code), who gets in, and who may
watch (*Nobody*, *Friends*, *Everyone*). For games the launcher runs a lobby for, they
go straight to the room. Games with a host screen of their own get them as
`WARPZONE_HOST_OPTIONS` and have the last word. A lobby game that hosts its own room
once the match runs gets the lobby's choices the same way at Start, and Join on that
room goes straight into the game ([integration](integration.md#4-tier-1-joining-from-the-launcher)).

Rooms show a mark when they are friends-only and how many are watching. *Watch* shows
when the game can do it (`spectators = true`), the room allows it, and for
friends-only spectating the host is a friend; it is disabled when the room has no
spectator place left. It starts the build the room plays, fetching it if needed.

## Achievements

The *Achievements* tab lists the games with achievements for the account in view:
how many are unlocked, the points, and what is not on the server yet; each game opens
to its list. A game's page shows the same for that game with its latest few. Each
achievement is *locked* or *unlocked* with its date, and unlocked ones say where they
stand: *synced*, *from another device* (the server has it, this computer did not earn
it), *waiting to sync* or *not taken* with the server's reason. A hidden one shows
neither name nor picture until it is earned. An id the catalog does not know yet
shows under its id. Offline the tab shows what the computer knows. Names and
descriptions come in the launcher's language when the descriptor has it, else English.

What was earned goes out with the [sync journals](#sync-while-the-launcher-runs);
*Send now* does it at once.

## Replays

The *Replays* tab lists, per game, the files on this computer and what the server has
for the account: its uploads and public ranked replays. A file that cannot be read
shows with the reason, and a file cut off by a crash says so and opens up to its last
whole chunk.

Opening one needs no game. The page shows who played, for how long and with which
build, a strip of the whole game, a chart per number the game declares in the replay's
header (named by the game's own catalogs if that build is here, else from the key;
hovering shows values, clicking chooses a moment), and the game's timeline by kind.
Replays from the server are downloaded for this into the cache.

*Watch* and *Resume* start the game with `--warpzone-replay <file>`, or with
`--warpzone-resume <file> --warpzone-tick <n>` for the moment chosen on the strip, on a
chart, in the timeline or with the buttons beside it (the only way with a controller,
which cannot drag). They use **the build the replay was recorded with**, not the one
installed: `install_build` fetches it from the game's release if it is not here, with
a progress bar on every page, verifies it like any install, and the installed version
stays current. Found game files go into that build's folder, and mods the replay used
go active. If the build cannot be had (no release of that version, none for this
platform, offline), the page says so and which version it needed. *Resume* needs
`replay_resume = true` and a keyframe before the chosen moment.

*Upload* sends a file for the account in view, which must have played in it. A
replay's players can *Create share link* and *Stop sharing*; the link is
`warpzone://replay/<server>/<id>#<token>` and opens in the launcher, from a browser or
pasted into the box at the top. Its uploader can delete it from the server, others
*Report* it for the moderators, with a reason from a list and no text. *Delete from
this computer* removes the file.

## Languages

Everything the launcher says comes from Fluent catalogs in
[`crates/launcher/i18n`](../crates/launcher/i18n), in English, German, French,
Spanish, Simplified Chinese and Russian, with keys of their own (`lc-…`, the kit's are
`wz-…`). A test keeps the six the same, checks every key used in the code against
them, and that they render; another looks every character of them up in the fonts. The
order is the common setting, the system, English; Traditional Chinese has no catalog
yet, so `zh-Hant` shows English, and its text from elsewhere falls back to the font
below. Error messages from the server stay English.

The Android launcher (2026-12-06) has the same six languages in
[`android/assets/i18n`](../android/assets/i18n): one JSON object per language,
from the English text in the Java code (`Tr.t("Library")`, `Tr.f("Install {0}
first", name)`, plurals with `Tr.n`; Russian gives the plural's other form as [few,
many]) to its translation. `android/i18n-check.py`, run by `android/build.sh`,
fails the build on a text a catalog lacks, a placeholder it lost or a text the code
no longer has. Its language follows the same order (the current player's common
setting, the system, English) and the feature names and words are those of
`warpzone_protocol::features`.

Fonts: Ubuntu Light for text and Russo One for titles, both with Latin and Cyrillic,
then a subset of Noto Sans SC for Chinese (about 2.6 MB: GB2312, the common Big5
characters, kana). All are embedded; [`assets/fonts`](../assets/fonts) has the
licences, and every launcher archive carries them. There are no emoji or
symbol fonts (egui 0.37 ships none): icons are drawn with the painter, never
typed as characters, and a test fails on any non-ASCII character outside a
comment in the launcher's code that no font has (2026-11-20: the player
switch's "👤 name ⏷" showed as boxes on a Steam Deck).

## Sync while the launcher runs

Games send the progress and settings their players changed themselves; what
they saved while offline waits in each account's sync journal. While the
launcher runs — at start, every five minutes and when a game ends — it sends
the journals of every account and game and registers names chosen offline.
Nothing runs when it is closed (there is no daemon; background mode is the
launcher running).

When a game crashes — it is killed by SIGSEGV, SIGABRT, SIGBUS, SIGFPE,
SIGILL or SIGTRAP, or exits with a non-zero code (on Windows: also an
exception code) — the launcher sends a `crash` report for that game with the
last 60 lines of `last-run.log` to the server (`POST /api/v1/feedback`), with
the home directory and login name replaced. Being stopped (SIGINT, SIGTERM,
SIGKILL, SIGHUP) is not a crash. The launcher's own panics go the same way as
feedback for Warpzone, with the error and a stack trace.

*Settings → Send crash reports* turns both on; it is **off by default**, and off
means nothing is sent. The setting says what is sent: the name and version of what
crashed, how it ended, the operating system and processor type, and those log lines.
Reports go to the Warpzone server for the Warpzone maintainers, whose AI tools may
read them, and are deleted after 180 days. A link beside it opens the server's
`/legal` page.

## Feedback

The bar at the bottom of every page sends a problem or an idea: pick the game
(preset to the game started last, or *Warpzone* for the launcher and the
online parts), *Problem* or *Idea*, type, Enter. A problem about a game
carries the last 40 lines of its last run's log. It goes to the Warpzone
maintainers, whose AI tools may read it, as the launcher says when it is sent, and the
server may pass it on to the game's developers ([self-hosting](self-hosting.md)).

## Game files

For games with `[[data]]` requirements the launcher searches Steam libraries
(native, Flatpak, Snap, every `libraryfolders.vdf` entry, Proton prefixes),
GOG Galaxy / `~/GOG Games`, Heroic (`~/Games/Heroic`, its `installed.json`),
Lutris (`~/Games`), Wine prefixes, the Downloads folder (XDG `user-dirs`
aware), the Desktop and mounted media (`/media`, `/run/media`, other Windows
drives), with bounded depth. It checks matches against the descriptor's
fingerprints before anything is downloaded, then copies the data or passes it
to the game's importer.

## Game files to another device

The player's own files often sit on one computer (the Steam or GOG install)
while they want to play on another device. On the game page, under a
requirement the launcher found, *Send to my other devices* (shown when this
device belongs to an account) offers the chosen source to the other devices
of the same account:

1. The launcher prepares it — a file as it is, a folder as an uncompressed zip
   in `<home>/cache/transfer/` (deleted afterwards) — and hashes it. Of a
   folder only the files the game needs go in: the requirement's `copy`
   list ([descriptors](descriptors.md#which-files-are-copied), 0.3.28),
   never the store clutter (`_CommonRedist`, `__Installer`, uninstallers,
   logs…), always what identifies the data. A folder with none of them is
   refused before anything is offered.
2. It listens on a random TCP port and posts an offer to the server
   (`PUT /transfers/{id}`, [api](api.md#game-files-between-devices)): game,
   requirement, name, size, SHA-256, its LAN address(es) and a fresh
   AES-256 key. The server keeps it in memory for 5 minutes, renewed every
   minute, and shows it only to the account's other devices. The offer ends
   when the player stops it, the launcher quits, or after 30 minutes.
3. The other device's game page (desktop: polled every 5 s while files are
   missing; Android: when the page opens and every 15 s) shows
   *Get from <device> (size)*. It connects straight to the sender, proves it
   knows the key, receives AES-256-GCM frames (nonce: frame number and a
   last-frame flag; the offer id as associated data) and checks the SHA-256.
4. Desktop: the files land in `<home>/received/<data id>/` (a folder
   unpacked), which the search looks at first ("From your other device");
   the launcher hands them over as usual. Android: Download/Warpzone/<game>/
   (MediaStore; before Android 10 the app's own external files), where the
   game's own picker finds them; the page says where they are. With
   `[[data]] android_zip = true` (0.3.6) a folder is not unpacked but saved as
   the one zip it came in, `<folder>.zip` (`application/zip`, entries under
   `<folder>/`), for games without a picker that import a zip the player
   taps in Files or shares to them.

**When a game copies more files later** (0.3.74, 2026-12-13: a game's
`[[data]] copy` list grew — a game's sound needs a file it did not copy
before — and phones that had received the files stayed silent): the Android
launcher notes what arrived (`files/received/<game>/<data>.txt`, the paths in
the zip or folder) and the requirement's `copy` list at that time
(`receivedcopy.<game>/<data>`). When the game page shows received files whose
`copy` list has changed since, it looks for `copy` lines nothing received
matches; for files received before 0.3.74 it reads the app's own files in
Download/Warpzone/<game>/ and the zip there. If some are missing, the card
says which, and the phone asks the account's other devices for them
(`PUT /transfers/wants/{game}/{data}`, [api](api.md#game-files-between-devices),
renewed every 10 minutes while the page shows it, kept 24 h). A desktop
launcher that runs and belongs to the account looks every minute
(`GET /transfers/wants`), searches for that game's files and, if it finds
them, offers them by itself as *Send to my other devices* would (with the
current `copy` list; again after 30 minutes if the want still stands). The
phone takes such an offer by itself, saves it as usual and withdraws its want.
The game then imports the new files as it asks for them.

The files never pass through the server, so both devices must reach each
other: the same home network (the sender advertises the address of its
default route, plus `WARPZONE_TRANSFER_ADDRS` if set). Windows may ask once
whether Warpzone may accept connections. `wz send-data` / `wz get-data` do
the same from a terminal.

**From Android** (0.3.17): the Android launcher has no search of its own, so
its game page offers *Send to my other devices* on every requirement (when
the phone belongs to an account). It does not ask what to send when it
knows (0.3.34, the request: "It should know what to copy"), in this order:
(1) the launcher's own files in Download/Warpzone/<game>/ (what an earlier
transfer saved; MediaStore lists only this app's files) — the folder there
that holds what `files`/`known` name (the shallowest one, `TransferSend.rootOf`),
an `android_zip` zip as it came; (2) with access to shared storage
(`MANAGE_EXTERNAL_STORAGE`, before Android 11 `READ_EXTERNAL_STORAGE`):
Download/Warpzone/<game>/ whoever wrote it, else the shallowest folder within
four levels of shared storage (not Android/, not hidden ones) that holds a
named file (`prepareShared`); (3) the folder picked for the last send of this
requirement (persisted read grant, pref `sendfrom.<game>/<data>`; dropped when
it no longer has the files). The card then says where it sends from. When
none has the files and the access is not given yet, it asks once: *Allow*
(Android's all-files page for Warpzone; back from it, the send goes on by
itself) or *Choose them myself*. Choosing opens the folder picker at once for
a requirement that wants a folder (a named file below a folder, or `copy`
lines), at Download/Warpzone/<game>; otherwise *A file* or *A folder*
(`ACTION_OPEN_DOCUMENT` / `ACTION_OPEN_DOCUMENT_TREE`).
A file is hashed and served from where it is, a folder is packed into one
zip in the app's cache (entries under `<folder>/`, no compression; deleted
when the offer ends) — with the same choice of files as the desktop (0.3.28:
`[[data]] copy`, `TransferSend.copies`). Same wire and offer as the desktop
(android/…/TransferSend.java); the advertised addresses are the phone's
Wi-Fi/Ethernet/hotspot IPv4 addresses (no Wi-Fi: it says so and offers
nothing). The screen stays on while it offers, since a sleeping phone drops
off the network; the offer ends with *Stop sending*, when the app is closed,
or after 30 minutes.

## Background mode

Off by default until the player chooses on first start. On: an autostart
entry (`~/.config/autostart/warpzone.desktop`, or the `Run` registry key on
Windows) starts `warpzone --background`; closing the window hides it; it
checks for updates every 30 minutes and posts desktop notifications
(`notify-send` on Linux). Turning the setting off removes the autostart entry.

Hidden really is hidden (0.3.55, 2026-11-20): eframe shows the window once
it painted its first frame whatever the start asked for, so a hidden
launcher (`--background`, `--warp`, a [Steam start](#the-compatibility-tools-warpzone-and-warpzone-vanilla))
hides it again in its first frames and whenever it reports itself shown.

## Steam

*Add to Steam* writes a non-Steam shortcut into
`userdata/<user>/config/shortcuts.vdf` of every Steam account on the machine
(a backup of the previous file is kept as `shortcuts.vdf.warpzone-backup`) and
the artwork into `config/grid/` — portrait capsule `<id>p.png`, wide
`<id>.png`, `<id>_hero.png`, `<id>_logo.png`, `<id>_icon.png` — using the
descriptor's images or generated ones. An existing shortcut with the same name
is updated, not duplicated. Steam overwrites the file when it exits, so the
launcher asks Steam to shut down first — except when the launcher itself was
started by Steam (`SteamGameId`: a Steam shortcut, the Deck's Game Mode;
2026-11-23): closing Steam would end the launcher too, so it writes the
shortcut with Steam running and the toast says to restart Steam (Steam button
→ Power → Restart Steam) to see it. Not yet checked on a Deck whether Steam
keeps a shortcut written while it runs across that restart; if it does not,
adding from Desktop Mode (Steam closed first) still works.

### The compatibility tools "Warpzone" and "Warpzone (vanilla)"

`compat.rs`. Settings → *Install Steam compatibility tool* (Linux) and
`--install-steam-compat` write two tools into every Steam installation
(0.3.48, 2026-11-19: the request: "the steam compat thing should install
two entries. The current one and a Warpzone (vanilla) entry that uses the
warpzone provided engine but makes the game look like vanilla"):
`compatibilitytools.d/Warpzone/` ("Warpzone") and
`compatibilitytools.d/Warpzone-Vanilla/` ("Warpzone (vanilla)"). The
vanilla tool's script puts `--warpzone-vanilla` after Steam's verb; the
launcher passes it on to the game like every `--warpzone-…` option and
starts it as the [*Vanilla* button](#starting-a-game) does. A launcher that
finds an installed "Warpzone" without its vanilla sibling (installed before
0.3.48) adds it at its next start (`compat::refresh`). That start also keeps
both tools in step with the launcher (0.3.55, 2026-11-20, the request: "wenn
der Launcher upgedatet wird, soll automatisch auch das Compatibility Tool
upgedatet werden, wenn es installiert wurde"): every start — the first after
a self-update, a background restart into it, or a Steam start — rewrites any
`.vdf` or script that differs from this version's, and links `warpzone` to
this launcher when it is a hand copy or a link to nothing. A working link is
kept: the launcher it points at updates itself in place. Each folder holds: `compatibilitytool.vdf` (windows → linux, so
Steam installs the original's Windows depot), `toolmanifest.vdf` (manifest
version 2, `/warpzone-compat %verb%`, no runtime: it runs on the host), the
script `warpzone-compat` and `warpzone`, a symlink to this launcher (so the
tool follows its self-updates). Steam lists new tools after a restart. For a
hand install, `--write-steam-compat <dir>` writes the files (`--vanilla`:
those of the vanilla tool) and a copy of the launcher binary goes in as
`warpzone`.

When Steam starts a game with it, the script runs `warpzone --steam-compat
<verb> <original command line>` in the game's folder. `run` and
`waitforexitandrun` start a game, `getcompatpath`/`getnativepath` echo the
path, other verbs do nothing. **Only the game is seen** (0.3.55,
2026-11-20, the request: "Wenn ein Spiel über das Compatibility-Tool in Steam
gestartet wird, wird zusätzlich noch ein Warpzone-Fenster gestartet. Das soll
nicht sichtbar sein"): a Steam start runs the launcher hidden, and its window
comes up only when the player is needed — a download (install or update) to
wait for, a start that failed, a Steam folder Warpzone has no game for, or
no game running 20 s after the start (game files missing, offline and not
installed yet, a slow catalog). The start's "Who plays?" is not asked then. Steam also runs the tool for its own
housekeeping — the install-script runner `legacycompat/iscriptevaluator.exe`,
the Steamworks Common Redistributables (app 228980, `Steamworks Shared`,
`_CommonRedist`), also right when Steam starts; `compat::is_steam_helper`
ends those at once with no window (0.3.33, 2026-11-08: the request:
"warpzone steam compat tool seems to start the warpzone launcher when
launching steam? i don't want that."). A start that matches no Warpzone
game and is not under `steamapps/common/` exits quietly too. The launcher does not hand over to a running
one: it opens its own window, waits for the catalog (fresh or failed, then
the cached one), and resolves the game — `--warpzone-game=<id>` in the
launch options or `WARPZONE_GAME`, else the descriptor whose `[[data]]
steam` folder names match the install folder (`STEAM_COMPAT_INSTALL_PATH`,
else the `steamapps/common/<folder>` of the executable, else the working
directory). That folder joins the game-file search for this run, then it is
`--play`: install or update, hand over the files, start. Only `--warpzone-…`
options of the command line go on to the game. When the game ends the
launcher exits with its exit code, so Steam sees the end; a start that
failed (non-zero within 30 s) stays on screen to say why, and an unknown
game shows *Warpzone has no version of the Steam game in …*. Offline, a game
that is not installed yet cannot start (the catalog's release is needed).

**Windows (0.3.32, 2026-11-08).** Steam on Windows has no compatibility
tools, so the same start goes through a game's *Launch Options*:
`"<launcher>" --steam-compat run %command%` (`compat::launch_option`; Steam
puts the original's executable for `%command%`). Settings → *Set up Steam
launch options* (`compat::set_launch_options`, in a job) closes Steam if it
runs, finds the installed games — every library in
`steamapps/libraryfolders.vdf`, `appmanifest_<appid>.acf` → `installdir` —
whose folder is a `[[data]] steam` folder of a descriptor, and writes the
line into `UserLocalConfigStore/Software/Valve/Steam/apps/<appid>/LaunchOptions`
of every account's `userdata/<id>/config/localconfig.vdf` (text KeyValues,
`kv.rs`; backup `localconfig.vdf.warpzone-backup`), then starts Steam again.
The player's own options are kept after `%command%`, an older Warpzone line
(another launcher path) is replaced, and options that already run another
`%command%` wrapper are left alone (named in the toast). *Copy Steam launch
option* puts the line on the clipboard for a game by hand (add
`--warpzone-game=<id>` before `%command%` when its folder does not say it).
The Steam folder is found case-insensitively in a `\`-separated path
(`SteamApps\common\<folder>`); the Steam root also comes from
`HKCU\Software\Valve\Steam\SteamPath`. The launcher's path stays the same
across self-updates (the old exe is renamed), so the line keeps working. Not
tried on a real Windows Steam yet. Windows
has one launch-options line per game, so no second entry: vanilla there is
`--warpzone-vanilla` added before `%command%` by hand.

## Invite links

Settings → *Open warpzone:// links with Warpzone* registers the scheme:
`~/.local/share/applications/warpzone.desktop` with
`MimeType=x-scheme-handler/warpzone` and `xdg-mime default`, or
`HKCU\Software\Classes\warpzone` on Windows.

## Library tiles

Every game is a portrait tile (2:3, like Steam's library) with no name on
it — only icons for what it offers: players on one screen, online players,
mods, ranked ladder (dim while still coming), plus *Update*, *Playing*,
*Not installed* or *Files needed* in the corner and a progress bar while
installing. Red icons on dark chips at the right of the bottom edge mark
what the game does **not** support of the [Warpzone baseline](warpzone-game.md)
(its descriptor's `[features]` marked `false`; a row above the other icons
when they need the room, `+N` when even that is full). Only the game page
names them (0.3.57, 2026-11-22, the request: "Beim fokussierten Spiel nicht
den Overlay Text mit nicht unterstützten Features anzeigen. Wer Details wissen
möchte, muss in die Detailansicht"): the caption on the tile under the
controller's focus and the mouse tooltip give only the name. The page lists every baseline feature (supported, partly, not, does not
apply, not stated) with the reasons the descriptor gives. A game without
`[features]` has no such icons: unknown is not unsupported. The art is the
server's own tile for the game when it has one (`tile` in the API's catalog,
set with `wz tile`, cached in `<data>/cache/tiles/` and fetched again only when
its hash changes; launcher-only, the website never shows it), else the best-rated static portrait grid on
[SteamGridDB](https://www.steamgriddb.com) for the descriptor's
`steamgriddb` id, looked up at run time — the repository and the server
carry only the id — and cached in `<data>/cache/griddb/`, so it shows
offline too. Games without SteamGridDB art get the generated capsule, which
does show the name. Grids marked NSFW, humour or epilepsy and animated ones
are never offered.

*Change artwork…* (right-click a tile, Menu on a controller, or the game
page) shows the game's SteamGridDB grids, searches SteamGridDB for any other
game, takes a picture file from this computer, or goes back to the generated
art. The choice is kept in `launcher.json`; a chosen picture also becomes the
portrait capsule of *Add to Steam*. Without an account the launcher uses
SteamGridDB's public endpoints; with a personal API key (Settings → Library)
the documented v2 API.

Once games are installed, the library shows only those; *All games* (or X
on a controller, or the "+ N more to install" tile) shows the others.
Switching between *Installed* and *All games* scrolls the library back to
the top (0.3.48, 2026-11-19: scrolled to the bottom of all games, the much
shorter installed list stayed out of view). Moving up with the D-pad to the
first row of a section (*Played last*, *Others*, …) scrolls its heading
into view too, the first one up to the very top (0.3.48, 2026-11-19:
"scrolling up in games list doesn't show first section header";
`nav::reveal_with_heading`).

## Controllers

A controller drives everything, so the launcher feels native in Steam Deck
Game Mode. A thread reads the gamepads (gilrs) and wakes the window, so
buttons work while nothing else happens on screen; while another window (a
game) has the focus, the launcher ignores them.

| Button | Does |
|---|---|
| D-pad / left stick | move to the next control in that direction (held: repeats), only within the page or the open dialog — never into the tab bar; the focused control gets a ring and scrolls into view |
| A | activate (open a game, press a button) |
| B | back (game page → library, close a dialog) |
| X | library: *Installed* / *All games*; game page: ⚡ *Warp* |
| Y | library: *Play*, *Install* or *Update* the focused game |
| Menu (Start) | *Change artwork* of the focused game |
| LB / RB | previous / next tab (also Ctrl+PageUp/PageDown) |
| LT | refresh the page (library, rooms, friends, achievements, replays, ladder, mods, moderation) |
| View (Select) | [*Who plays?*](#local-party): which account plays on which controller |
| RT | quit Warpzone (asks first; quits even in background mode) |

With a controller connected (or on a Steam Deck) the tab bar shows LB/RB, a
hint bar at the bottom shows what each button does on the current page, and
the feedback box becomes a *Feedback* tab of its own.

When the tabs do not fit next to the name, in a small window or in a language with
long words, they get a row of their own, and the hint bar two rows.

The interface size follows the desktop's scale, but never so far that the
Steam Deck's 1280×800 layout no longer fits the screen (a Deck often reports
a scale of 1.5 or more); *Settings → Interface size* overrides it. Library
tiles are never so tall that two rows do not fit without scrolling.

## Steam Deck installer

`Install-Warpzone.desktop` (a release asset; source in
[`packaging/steamdeck`](../packaging/steamdeck)) is opened in Desktop Mode.
It downloads `install-warpzone.sh` from this repository, which asks once,
downloads the newest launcher AppImage into `~/Applications/Warpzone.AppImage`
(verified against GitHub's SHA-256 of the asset), runs
`Warpzone.AppImage --add-to-steam` — menu entry, `warpzone://` handler and a
Steam shortcut with artwork, closing Steam for that moment — and offers to go
back to Game Mode. Running it again updates both.

## Android

A light launcher of its own for Android phones and tablets
(`warpzone-launcher-<version>-android.apk` on the releases; source in
[`android/`](../android), plain Java without libraries, about 60 KB). It is
the Deck launcher made for touch: the same dark look, portrait SteamGridDB
tiles with player counts and state, a game page with Install / Update / Play
/ Host online, the game's open rooms, its game files and what's new, a Rooms
tab (public rooms of every Android game, join by code or invite link), a
Feedback tab and Settings. It shows **only games with an Android build**
(`install.assets.android` in the descriptor).

* Installing: it downloads the release's APK, checks it against the
  release's `SHA256SUMS` on GitHub, or for a
  [hosted](descriptors.md#hosted-releases) game against the hash the server states,
  and hands it to Android's package
  installer (Android asks once whether Warpzone may install apps, then
  confirms every install; on Android 12+ an update of a game Warpzone
  installed goes through without asking, `UPDATE_PACKAGES_WITHOUT_USER_ACTION`).
  Installed version and updates come from the
  package named by `launch.exec.android`. Android does not let an app in the
  background open its confirm dialog (2026-11-07: an install whose download
  finished while the launcher was not in front stayed at "Installing…"):
  the dialog opens when the launcher is back in front, a dialog left without
  an answer comes back by tapping the "Waiting for you to confirm" line, and
  a session that ends without Android saying so is settled on return. Each
  install has its own session callback and download directory. A download
  that breaks off continues as on the desktop (0.3.74,
  [above](#installing-and-updating)): `<apk>.part` in the app's cache, picked up
  again within the try, and by the next try when the release's hash is the same.
* Automatic updates go one at a time, the game started last first
  (`started.<id>`, 2026-11-29), then in the library's order. A game whose
  update is downloading still starts: a tap on its tile, or *Play now* on
  its page (the update installs once the launcher is in front again).
* Updates by themselves (0.3.25, *Settings → Updates*, off by default):
  whenever the game list or the launcher's update check finds a newer
  version, installed games are updated one after the other, then the
  launcher; *Only on Wi-Fi* (on by default) waits for an unmetered Wi-Fi or
  Ethernet connection. The download runs in the background; the APK is only
  handed to Android while the launcher is in front, so a game the player is
  in is not replaced. Only while the app runs (no background service). An
  update that fails or is cancelled is not retried until the next start.
* *Installed only* beside *Refresh* (or *Settings → Library*, 0.3.25) hides
  the games that are not installed; *Show all games* brings them back.
* Every setting is the current player's (2026-11-07): tile action, warp by
  default, installed only, automatic updates, the server and crash reports
  (`player-<first 16 hex of the key>` preferences; a setting the player never
  set reads as the device's value from before).
* Player: *Settings* chooses the player name or links the device to the
  player of another device with a link code (and shows one for the next
  device); the name shows top right. Its key is Ed25519 like the desktop's
  (`identity.key` in the app's files); once it has a name it goes to every
  game started from here (`warpzone.identity`), so they play as that player.
  The other players of the device wait in `players/<public key>.key`
  (*Settings → Player → Other players on this device*; the name top right is
  their menu); *New player or link code* shelves the current one. Offline
  (0.3.73, 2026-12-11) the launcher shows the name the last login left and
  switches between the shelved players all the same: a switch never drops a
  key unless the last login said it has no account.
* Joining: it starts the game with `warpzone.args` (see
  [integration](integration.md#android)). Codes and invite secrets go to the
  game, which joins the room itself.
* Like the desktop launcher it marks on each tile, with the same red icons,
  what the game does not support of the Warpzone baseline, lists every
  baseline feature on the game page, and has ⚡ *Warp* for games with warp
  mode (`--warpzone-warp` in `warpzone.args`).
* *Vanilla* (2026-11-24: Android starts games in vanilla mode too): for a
  game with `[features] vanilla = true` the game page has *Vanilla* beside
  Play; it passes `--warpzone-vanilla` in `warpzone.args` and
  `warpzone.vanilla = true` (every other start `false`). It remembers the
  mode each game was last started in (`vanilla.<package>`): a start in the
  other mode adds `FLAG_ACTIVITY_CLEAR_TOP` and an explicit, maybe empty,
  `warpzone.args`, so a game that is still running is told, and restarts
  ([integration](integration.md#android)).
* Switching games (0.3.62, 2026-11-29): it passes its games to every game it
  starts (`warpzone.games`, and `--warpzone-games=` in `warpzone.args` when
  there are arguments), so the warp menu's switch list is not empty, and it
  takes a game's switch as an intent (`gg.warpzone.launcher.WARP`,
  extra `warpzone.handoff`): it starts the target with `--warpzone-warp
  --warpzone-handoff-json=<json>`, installing it first when it is not here
  (see [kit](kit.md#warp-mode-the-warp-menu-switching-games)).
* *Scores* tab (0.3.60, 2026-11-24, the request: "bitte auch Achievements und
  Leaderboards und Ladders anzeigen"), for every game of the catalog — also
  those without an Android build: **Achievements** — the player's unlocked
  ones per game (count and points; a game opens to its list with dates,
  hidden ones stay hidden until earned; names in the launcher's language),
  **Leaderboards** — a game's boards, all-time top 100 (times as m:ss.mmm),
  per-level families by their most played keys, the player's own rank under
  the list when it is not in it, **Ladders** — a queue's standings of the
  current season or an earlier one (rating, games, wins, players still
  placing). Read from the server when shown; *Refresh* reads again. Matches
  are found in the games themselves.
* Settings for all games (0.3.40, *Settings → For all games*): volume,
  music and effects volume, vertical sync and the language, the current
  player's own. Display mode and resolution mean nothing on Android and are
  not shown. An Android game cannot read another app's `settings.json`, so
  every start passes the same JSON as the string extra `warpzone.settings`
  ([integration](integration.md#android)) — only once the player has changed
  one of them.
* Languages (0.3.68, 2026-12-06, the request: "Wenn man im Android Launcher
  die Sprache für die Spiele ändert, ändert sich die Sprache des Launchers
  nicht"): the launcher speaks the six languages of the desktop launcher and
  follows the same setting — the current player's *Language* (*Settings → For
  all games*), then the system's language, then English
  ([Languages](#languages)). A change shows at once, and a player switch
  brings that player's language along.
* Invite links (`warpzone://join/…`, `https://<server>/join/…`) open in it.
* It updates itself: at start and every 30 minutes it asks the server for
  the launcher's newest release (`/games/launcher/updates`) and offers the
  APK (`android` in the server's `[launcher] assets`). A hosted launcher
  release counts only in a LAN preview build.
* Its own crashes are reported to the server's feedback API on the next
  start (game `warpzone`, kind `crash`; *Settings* turns it off).

Build: `tools/fetch-android.sh` (JDK 17, Android build-tools 35 and
platform 35 into `.toolchain/android`), then `android/build.sh` →
`dist/warpzone-launcher-<version>-android[-debugkey].apk`. Releases are
signed in CI with the release key (secrets `WZ_ANDROID_KEYSTORE_B64`,
`WZ_ANDROID_KS_PASS`). Settings accepts `http://10.0.2.2:2998` for a
`dev/server.toml` server on the emulator's host.

**Application id.** The launcher is `gg.warpzone.launcher` (2026-12-22), and
games ask it to switch with the action `gg.warpzone.launcher.WARP`.
`WZ_ANDROID_APP_ID=<id> android/build.sh` builds it under another id, for an
instance whose launchers were installed under one: the app keeps that id (so
it updates in place and keeps its player) and takes `<id>.WARP` as well; a
game whose intent finds no `gg.warpzone.launcher` sends it without a package,
so it reaches such a build too.

**LAN preview build.** Android refuses plain HTTP by default.
`WZ_LAN_SERVER=http://<ip>[:port] android/build.sh` makes a build, in
`dist/lan/`, whose default server is that address and whose network security
config allows plain HTTP to exactly that address, and to nothing else. Every other
build stays as strict as it was: the file is generated for this build only, and
the script refuses to sign it with the release key. Because the keys differ, an
installed public build has to be uninstalled first.

## Headless screenshots

```sh
Xvfb :217 -screen 0 1280x800x24 &
DISPLAY=:217 warpzone --screenshot-dir shots/
```

renders the first-start dialog, library (also moved through with the D-pad,
and a tile with feature badges under the controller's focus), a game page, a
game with ⚡ Warp and its feature list, rooms, ladder, mods, settings (also
with the D-pad), feedback, players, friends, achievements, replays and a replay's
charts, the artwork picker and the quit dialog with live data from the configured
server, in the language of `<data>/settings.json`.
