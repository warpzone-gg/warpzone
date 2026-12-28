# Game descriptors

A descriptor is one TOML file per game, `games/<id>.toml` on the server
(`games_dir` in its configuration). It tells the server, the website and the
launcher everything they need — what the game supports, how to install and
start it, what original files it needs, what its mod categories are called.
The server never needs to know how the game works.

The server re-reads the directory within a minute of a change; invalid files
are skipped with a log line. Servers with a [`[catalog]`](self-hosting.md#configuration)
also fetch the descriptors from this repository's `games/` (and single files
from game repositories) every few minutes, so a descriptor merged into
`main` is live without a deploy; `GET /api/v1/catalog` shows what was
accepted and why a file was not. Check them with:

```sh
warpzone-server check-games games      # or: cargo run -p warpzone-server -- check-games games
```

The Rust definition is [`crates/protocol/src/descriptor.rs`](../crates/protocol/src/descriptor.rs).
Real examples: [`games/`](../games).

## Adding a game

1. Copy a similar descriptor, pick an id (2–40 characters of `a-z 0-9 -`,
   also the file name).
2. Fill in `[install]` and `[launch]` from your release layout.
3. Add `[rooms]`, `[[ladder]]`, `[[leaderboards]]`, `[mods]` for what the game
   implements — or `[tier0]` if the launcher should run its lobby.
4. Add `[[data]]` if players must bring original files.
5. Fill in [`[features]`](#features): which of the recommended features the game supports.
6. Optionally, [`[provenance]`](#provenance): how the engine was made, checked when present.
7. Validate, then open a pull request (or drop it into your own instance).

On a private instance, `scripts/new-game.sh` writes the descriptor and
`wz publish --descriptor` delivers it.

Third-party games are welcome: set `third_party = true` (the website shows a
badge), point `[install]` at their releases, and use `[tier0]` if they can be
started into a network game from a file or arguments.

**Names.** `name` is the project's own name — the engine's or the fork's —
and `plays` names the game whose files it plays, so a listing never reads as
the original game: `name = "Open Castle"` with
`plays = "Castle Builder II Gold Edition"` shows as *Open Castle*, "Engine for
Castle Builder II Gold Edition game files".

## Languages

Every text players read on the game's page can come in several languages
(0.3.87): `tagline`, `description`, `requires`, `[[data]]` `label` and
`description`, `[rooms] display` `label`, `[[ladder]]` and `[[leaderboards]]`
`title`, `[mods] categories` `label` and `description`. Such a text is a
plain string (English) or a map of [language tags](https://www.rfc-editor.org/info/bcp47)
to strings, with `en` required, as achievements already have for `name` and
`description`:

```toml
tagline = { en = "Settle, trade, conquer", de = "Siedeln, handeln, erobern" }
description = { en = """
First paragraph.

Second paragraph.""", de = """
Erster Absatz.

Zweiter Absatz.""" }

[[data]]
id = "files"
label = { en = "Your game files", de = "Deine Spieldateien", zh-Hans = "你的游戏文件" }
```

The website, the launcher (desktop and Android) and link previews show the
visitor's language (the tag, or its language: `de` serves `de-AT`; Chinese
scripts never stand in for each other), else English, and mark English text
on a page in another language with `lang`. The languages the website and the
launcher have are `en`, `de`, `fr`, `es`, `zh-Hans` and `ru`; other tags are
kept and served. On the API, see [`GET /games`](api.md#games-and-releases).

## Top level

| Key | Type | Meaning |
|---|---|---|
| `id` | string | stable id, = file name |
| `name` | string | display name |
| `tagline` | [text](#languages) | one line for tiles and cards |
| `description` | [text](#languages) | paragraphs (blank line between) for the game page |
| `homepage` | URL | the project's own site or source repository: a *Project page* button on the game's page and a link on its card on the start page |
| `art` | URL | banner image for the website card (else a generated gradient) |
| `accent` | `#rrggbb` | accent colour of cards and generated artwork |
| `motif` | string | generated artwork style: `arena`, `blocks`, `castle`, `crypt`, `pipes`, `ruins`, `tanks`, `waves` (default) |
| `tile` | — | not written in a descriptor: the server sets it in the API's catalog when it hosts a launcher-only tile for the game (`wz tile`), and drops it from descriptor files. Launchers show that tile ahead of SteamGridDB's |
| `steamgriddb` | integer | the game's [SteamGridDB](https://www.steamgriddb.com) id (`steamgriddb.com/game/<id>`): the launcher's library tile shows its best portrait grid, looked up at run time and cached; players can pick another. Without it, the tile is generated |
| `tier` | 0–3 | integration [tier](integration.md#tiers) the game implements today; online/ranked/mod badges show only from tier 2 |
| `local_players` | number | players on one machine with controllers — the controller icon in the library and on the website (the [`[features]`](#features) checklist has its own `local_players`) |
| `third_party` | bool | not made by this project |
| `status` | string | badge such as `preview`, `in development` |
| `requires` | [text](#languages) | what players must bring, shown before installing |
| `plays` | string | the game whose files this engine plays, when it is not that game itself (`"The Settlers II Gold Edition"`): shown under the name in the launcher and on the website as "Engine for … game files". Up to 120 characters; servers leave it out for clients before 0.3.83 |
| `hidden` | bool | not listed (still served by id) |
| `season` | `monthly` \| `quarterly` \| `yearly` | ladder season length (default quarterly) |

## `[install]` — where releases come from

```toml
[install]
github = "owner/repo"
prerelease = true                 # offer prereleases when there is no full release
checksums = "SHA256SUMS"          # checksum file in the release (optional)
minisign_key = "RWQ..."           # optional: require <asset>.minisig signatures
unpack = "extract"                # extract (default: .tar.gz / .zip) or file
assets = { linux = "game-*-linux-x86_64.tar.gz", deck = "game-*-linux-x86_64.tar.gz", windows = "game-*-windows-x86_64.zip", portmaster = "game-*-portmaster.zip" }
```

Asset patterns use `*`. Platforms: `linux`, `windows`, `macos` (one build
for Apple Silicon and Intel, normally universal; servers before 0.1.11
reject the key), `deck` (falls back to `linux`), `portmaster` (download button only), `android` (an APK: the
[Android launcher](launcher.md#android) shows only games that have one, and
installs it through Android's package installer; servers before 0.1.6 reject
the key). The launcher verifies every
download against **GitHub's own SHA-256 digest** of the asset (or the
checksum file), never against the Warpzone server, and with `minisign_key`
also against a signature.

### Hosted releases

```toml
[install]
hosted = true                     # the server keeps the files; github is optional, and unused
prerelease = true                 # versions marked prerelease count as newest
assets = { linux = "game-*-linux-x86_64.tar.gz", android = "game-*-android.apk" }
```

The releases of a hosted game live on the Warpzone server itself, for private
instances and games whose repository is private: `wz publish` ([cli](cli.md#publishing))
puts them there, and no call goes to GitHub. Patterns and `unpack` work as above;
`checksums` is not used.

**One program for everybody, files at GitHub** (2026-12-27). Make one program
per system and give it to everybody: your website, GitHub and the launcher hand
out the same file. A separate Warpzone build is not needed. If your releases are
public on GitHub, leave the files there: `wz publish … --files-at
https://github.com/<owner>/<repo>/releases/download/<tag>` tells the server
names, sizes and hashes, and the launcher downloads from GitHub. Create the
GitHub release first. Upload files to Warpzone only if they are not public
elsewhere ([cli](cli.md#publishing); an example:
[putting a game on Warpzone](putting-a-game-on-warpzone.md#6-a-github-actions-example)).

The newest release is the highest
[semver](https://semver.org) version; prereleases count only with
`prerelease = true`. A published version never changes, except that a
platform it has no build for may get one later (`wz publish --add`, 0.3.89:
a macOS build made elsewhere); a launcher on a platform the newest release has
no build for is offered the newest that has one. **Only the releases
still needed keep their files**: when a version is published (and at every
release check, every 15 minutes and at start) the server deletes the assets of
every other one and keeps its `release.json` — notes, name, date — so the
changelog still lists the last 10 releases. Kept are:

* the newest release, and the newest stable one while prereleases do not count;
* every **pinned** release (`wz release pin <game> <version>`, until `unpin`);
* for each platform, the newest release that has a build for it (0.3.89);
* the newest release of each other **rules number** in any release's list
  (`wz publish --rules N`, repeatable; [rules
  numbers](integration.md#rules-numbers)), newest rules first, as long as
  they fit in the server's `limits.kept_releases_mb_per_game` (2048 MB by
  default; the newest and pinned ones do not count against it).

A release whose files are gone answers `/releases/{version}` without assets, its
downloads `404`, and it cannot be pinned again; a replay of such a build plays
only where that build is still installed. `wz releases <game>` lists every
release with its rules numbers, whether it is pinned and what its kept files
take.

**A hosted release trusts the server.** The launcher verifies each download against
the SHA-256 the server states. That catches damage in transit, but whoever controls
the server controls what players run, unlike GitHub-hosted releases, whose
digest comes from GitHub. With `minisign_key` the launcher still requires a
valid `<asset>.minisig` (upload it as one more asset), checked against a key in
the descriptor, which is only as trustworthy as the server sending it.
The Android launcher does not check signatures. Servers before 0.3.1 refuse
`hosted`; clients before 0.3.1 get the game without its `[install]`.

## `[launch]` — starting the game

```toml
[launch]
exec = { linux = "game/run.sh", deck = "game/run.sh", windows = "game/Game.exe" }
args = []                                   # always passed
join = ["--warpzone-join", "{room}"]        # tier ≥ 1
host = ["--warpzone-host"]                  # tier ≥ 2
import = []                                 # the game's own first-start importer
```

`exec` is relative to the install directory; a `*` matches one path segment
(versioned top-level folders). The launcher sets `WARPZONE_LAUNCHED=1` and
`WARPZONE_SERVER` in the game's environment.

On Android, `exec.android` is the game's **package name**
(`exec = { ..., android = "org.babaport" }`): the Android launcher uses it to
see whether the game is installed and which version, and to start it. `join`
and `host` arrive as the string-array extra `warpzone.args` of the launch
intent (plus `warpzone.launched = true` and `warpzone.server`), see
[integration](integration.md#android).

A game whose Android app got a new package lists the earlier ones in
`android_earlier = ["org.old.id"]` under `[launch]` (0.3.97): the Android
launcher then tells a player who still has one that it is there, with its own
data, and a button to Android's page for it; it never removes it. Releases
built as the earlier app are not installed for this game any more
([launcher](launcher.md#android)).

## `[rooms]`

```toml
[rooms]
max_players = 4
presets = [{ id = "ffa", label = "free-for-all" }, { id = "2v2", label = "2 vs 2" }]
display = [{ key = "map", label = "Map" }, { key = "mode", label = "Mode" }]
```

`max_players` counts devices, 2–256; a server allows at most its own
`limits.max_room_players` (64 by default, 256 on warpzone.gg): a room is a star
around the host, which sends every guest's traffic itself, so the host's
upload and the relay budget are what bound a big room.
Presets name rooms ("Alex's 2 vs 2"). `display` lists the metadata keys the
browser and website show, in order, with their labels. Keys are 1–32
characters of `a-z 0-9 _ - .`.

## `[[ladder]]` and `[[leaderboards]]`

```toml
[[ladder]]
id = "2v2"
title = "2 vs 2"
teams = 2
team_size = 2        # default 1; teams × team_size ≤ 16

[[leaderboards]]
id = "any"
title = "Full game, any%"
kind = "time"        # time (ms, lower wins) | score (higher wins) | count (lower wins)
seasonal = true      # also keep per-season boards (all-time is always kept)

[[leaderboards]]
id = "moves"
title = "Fewest moves"
kind = "count"
per_key = true       # a family: boards moves.<key> (key 1–48 of a-z 0-9 _ - .),
                     # made on their first score, e.g. moves.w1.l3 per level
```

No other board's id may start with a family's `<id>.`.

## `[mods]`

```toml
[mods]
categories = [{ id = "level", label = "Levels", description = "optional" }]
max_size_mb = 50          # per archive
contains_code = false     # mods can contain scripts/DLLs: warn players
install = "archive"       # archive (keep the file) | extract (unpack it)
mounts = { level = "levels" }   # tier 0: link active mods into these folders
loads_active = false      # the game loads <home>/mods/<game>/active.lock.json itself
```

See [mods.md](mods.md).

## `[replays]`

```toml
[replays]
extension = "wuselreplay"   # the game's own ending for its recordings, without the dot
```

Optional (0.3.100). The game writes its recordings with this ending
([kit](kit.md#the-games-own-ending)); the launcher lists files in
`replays/<game>/` that end in it **and** in `.wzreplay`, so older ones stay in
the list, and the server names a downloaded replay with it. One word of 2–24
lowercase letters and digits, starting with a letter; it should name the game
and be used by nothing else ([file endings](warpzone-game.md#file-endings)).
Recordings are known by their first bytes, so the ending is only for people
and for the system's file associations. Launchers before 0.3.100 get the
descriptor without it.

## `[[data]]` — original game files

For engines and ports that need the player's own copy of a game. The launcher
searches Steam libraries (including Proton prefixes), GOG/Heroic/Lutris/Wine
installs, the Downloads folder, the Desktop and mounted discs, checks what it
finds against known fingerprints **before downloading the engine**, offers
buy and free links, and hands the files over.

```toml
[[data]]
id = "rom"
label = "Example Game ROM (World, Rev A / v1.1)"
description = "Shown to the player."
files = ["*example game*.gb", "example.gb"]     # what identifies a source
steam = ["Folder Under steamapps/common"]
gog = ["GOG Folder Name"]
downloads = true          # search Downloads/Desktop (default true)
discs = true              # search mounted discs (default true)
buy = [{ label = "GOG.com", url = "https://..." }]
free = [{ label = "Shareware", url = "https://..." }]
import_args = ["--rom", "{path}"]     # hand-over A: start the game with these once
copy_to = "~/.local/share/game/data"  # hand-over B: copy it here ({install} = install dir)
copy = ["base/assets*.pk3", "*.cfg", "!base/jk2config.cfg"]   # which files of a found folder are copied
present = ["~/.local/share/game/data/DATA"]   # already in place → don't ask
optional = false          # true: nice to have (e.g. sound), never blocks installing
android_zip = false       # true: on Android a folder from another device arrives as one <folder>.zip
known = [
  { label = "World, Rev A (v1.1)", size = 65536, sha1 = "…", sha256 = "…" },
  { label = "v1.0 — not supported yet", size = 65536, sha1 = "…", supported = false },
]
```

In Downloads, on the Desktop and in folders the player chose, the launcher
also looks into `.zip` files and zips inside them (a freeware archive that
holds the game's original zip): only the part that matches is unpacked, once,
into `<warpzone home>/unpacked/`, and that folder or file is what the game gets.
So players can leave the download as it is. Installers (`.exe`) are not
opened; their files are found after running them, also in `C:\Games` and
Wine's `drive_c/games`.

An `optional` block never holds up installing or starting (a game that plays
several games' data looks for the others itself), but while it has nothing
found the launcher still shows the small "Files elsewhere?" row, and the
game's page on the website still says the launcher finds the player's own
files, "if you have them" (2026-12-25).

The launcher never downloads the original: `check-games` and the catalog
refuse a `[[data]]` with the `fetch` key older descriptors could have.

File patterns are case-insensitive globs:

| Pattern | Matches |
|---|---|
| `DIABDAT.MPQ`, `setup_game_*.exe` | a file |
| `DATA/IO/IO.DAT` | the directory that contains this path |
| `./d2exp.mpq` | the directory that directly contains this file |

### Which files are copied

When a found source is a folder (a Steam or GOG install, a disc), the
launcher copies files of it twice: *Send to my other devices* (desktop,
Android and `wz send-data`) and the `copy_to` hand-over. `copy` (0.3.28)
says which, so a 6 GB install does not travel for 1.5 GB of data:

- Lines are paths relative to the folder, `/`-separated, case-insensitive,
  matched at any depth (the player may pick the folder one level higher):
  `*` within one name, `**` any number of folders, a folder name copies
  everything in it, `/` first anchors to the folder.
- `!` first leaves out; the last matching line decides.
- No line without `!` = everything else is copied (the default).
- Never copied unless a line names it: `_CommonRedist`, `__Installer`,
  `_Redist`, `Redist`, `DirectX`, `vcredist*`, `unins*.exe|dat|msg`,
  `Thumbs.db`, `desktop.ini`, `.DS_Store`, `*.log` (store and installer
  clutter no game reads).
- Always copied: what `files` and `known` name, so the copy is found and
  verified on the other side.

```toml
copy = ["base/assets*.pk3"]                    # JK2: just the game's paks
copy = ["*.mix", "*.ini", "!Movies"]           # everything that matters, no videos
```

Name only what the game reads; leave the binaries out unless the engine
needs them (Unity ports that read `<Game>_Data/Managed/*.dll` do). `wz
publish` refuses a line that leaves the folder (`..`) or names nothing.
Launchers before 0.3.28 never see the key (the server strips it for them)
and copy the whole folder.

`known` fingerprints (size, and SHA-1 and/or SHA-256; for directory matches a
`file` inside) make a found source *verified*, *unsupported* (wrong version)
or *unknown*. Prefer `import_args`: the game's own importer then validates and
converts the data; the launcher only finds it.

## `[features]`

Which of the [recommended features](warpzone-game.md) the game supports
**today**. The launcher draws an icon on the game's tile for every feature
marked unsupported, the website shows the same icons on the game's card and
on its page a summary in players' words (0.3.87): what the game has of what
a visitor asks (alone, computer players, "up to 12 on one screen", "up to 64
online", controls, ranked matches, mods, replays, languages, …) as short
words with their icon, the sentence behind each on hover or a tap; what it
has in part and what not yet in one line each; what does not apply or is not
stated is left out. The whole list with reasons is behind *All functions*.
Fill it in honestly and keep it current as the game grows.

```toml
[features]
singleplayer = true
bots = true                  # true | false | "n/a" (the game needs none)
local_players = 12           # controllers on one machine
local_modes = ["shared", "split", "side-by-side"]   # single-player games played together
online_players = 16          # 0 = no online play
online_native = false        # plays with the original program's own online play
online_direct = true         # LAN or a typed address, no service needed (0.3.98)
archon = true                # several players control one faction
view_toggle = "n/a"          # remote views as split screen ⇄ only your own
resilient = true             # pause on drop, take over seats, AI takeover, join running games
ladder = true
leaderboards = false
input = ["keyboard", "mouse", "controller", "touch"]
glyphs = true                # Xbox-style controller glyphs
accounts_per_seat = true     # each controller picks its Warpzone account
sync = ["settings", "progress", "saves"]
offline = true
coop_campaign = "n/a"        # false | "n/a" | "stock" | "enhanced"
bot_training = true
mods = true
warp = true                  # the launcher shows its ⚡ Warp button only for true
warp_online = true           # can be switched to from an online warp match (default: as warp)
vanilla = true               # vanilla mode: the launcher shows its Vanilla button only for true
common_settings = true
platforms_equal = true
achievements = true          # per seat, offline, our own names and icons
friends = true               # friend list, friends-only rooms, join friends
spectators = true            # watch live games
replays = true               # automatic recording, viewer, game-specific stats
replay_resume = false        # play on from any point with any players or bots
translations = ["en", "de", "fr", "es", "zh-Hans", "ru", "pt-BR"]
unsupported_reason = { leaderboards = "The original has no scores." }
```

Every key is optional. **A missing key means unknown** (no icon), `"n/a"`
means the feature does not apply to this game (no icon), `false` means
unsupported (icon). Lists also take `false` (none) and `"n/a"`.

| Key | Supported when | Partial (no icon) | Unsupported (icon) |
|---|---|---|---|
| `singleplayer`, `bots`, `online_native`, `online_direct`, `archon`, `view_toggle`, `resilient`, `ladder`, `leaderboards`, `glyphs`, `accounts_per_seat`, `offline`, `bot_training`, `mods`, `warp`, `common_settings`, `platforms_equal`, `achievements`, `friends`, `spectators`, `replays`, `replay_resume` | `true` | — | `false` |
| `local_players` | ≥ 12 | 2–11 | 1 |
| `online_players` | ≥ 16 | 2–15 | 0 or 1 |
| `local_modes` | all three | some | none |
| `sync` | all three | some | none |
| `translations` | all of `en`, `de`, `fr`, `es`, `zh-Hans`, `ru` | some | none |
| `input` | keyboard and controller (and touch when the game has an Android build) | touch missing on Android | no keyboard or no controller |
| `coop_campaign` | `"enhanced"` (missions adapted to several factions) | `"stock"` (several players share the one faction) | `false` |

`translations` lists BCP 47 language tags in their usual spelling. Others are
welcome (`zh-Hant`, `pt-BR`); only the six required ones count towards the
verdict, and `zh-hans` is refused as a misspelling. `spectators` and `replays`
need the same determinism: a game without it marks them `false`.

`warp_online` (0.3.27) refines `warp` and draws no icon: `false` (or
`"n/a"`) says the game cannot take over an **online** warp match — it
does not host or join the hand-off's room by itself — so online switch
lists leave it out. Missing = it
can. Servers before 0.3.27 reject the key.

`vanilla` (0.3.48) draws no icon either: `true` says the game
has vanilla mode — started with `--warpzone-vanilla` / `WARPZONE_VANILLA=1`
it runs without warp UI, Warpzone integration or other
enhancements ([kit](kit.md#vanilla-mode)) — and the launcher shows its
*Vanilla* button. Servers before 0.3.48 reject the key.

`unsupported_reason` maps a key to a short sentence for players (up to 200
characters), shown with the icon and in the list. `check-games` rejects
unknown keys and values, and prints what each descriptor marks unsupported.
The verdicts come from one place, `warpzone_protocol::features`, so the
launcher and the website always agree. Servers before 0.1.12 reject
descriptors with `[features]`; servers from 0.1.12 on leave it out for
clients before 0.1.12, which would reject it.

## `[provenance]`

Optional: how the engine was made, for projects that want to state it.
`check-games` and the catalog loader check it when it is present.

```toml
[provenance]
method = "observation"       # observation | fork | port
url = "https://github.com/owner/repo/blob/main/PROVENANCE.md"
licence = "MIT OR Apache-2.0"
# upstream = "https://github.com/owner/original"   # fork: the project it was forked from
# sources = [                                      # port: the open projects it takes parts of
#     { url = "https://github.com/owner/engine", licence = "GPL-2.0-or-later" },
#     { url = "https://github.com/owner/netcode", licence = "MIT" },
# ]
```

| Key | Meaning |
|---|---|
| `method` | `observation` (written from observing the game), `fork` (of another project) or `port` (a new program that takes over parts of open projects, 0.3.98) |
| `url` | https link to a `PROVENANCE.md` that describes it |
| `licence` | SPDX id or expression of the engine |
| `upstream` | https link to the project forked from; required for `fork`, refused otherwise |
| `sources` | the open projects a `port` takes parts of, each `{ url, licence }` (https link, SPDX id or expression); required and non-empty for `port`, refused otherwise |

Servers leave `provenance` and `achievements` out for clients before 0.2.1,
which would reject them. Likewise `sources` for clients before 0.3.98.

## `[[achievements]]`

What players can earn. Every local player earns them on their own account,
offline too; the server refuses ids that are not listed here.

```toml
[[achievements]]
id = "first-win"             # 1-32 of a-z 0-9 _ - .
points = 10                  # optional
hidden = false               # optional: not shown before it is earned
scope = "player"             # optional: "player" (default), "group" or "game"
goal = 10                    # optional (0.3.92): a count to reach; the game reports progress
series = "wins"              # optional (0.3.92): entries of one series are its levels
icon = "art/first-win.png"   # optional, our own art: a relative path or an https URL
name = { en = "First win", de = "Erster Sieg", zh-Hans = "首胜" }
description = { en = "Win a game", de = "Gewinne ein Spiel" }
```

`icon` as a path is read from the game's install folder and may use `*`
within a segment like `[launch] exec`, so a package with a versioned top
folder can point into itself: `icon = "d2d-*/art/first-win.png"` (the first
match, launcher 0.3.52+; older launchers show no icon for it).

A game whose install folder the launcher cannot read — an Android-only game,
or one not installed on this device — gets its icons from the server
(0.3.53): `wz publish --descriptor` uploads every relative `icon`
without `*` that is a file next to the descriptor, so with the descriptor in
`packaging/warpzone/` the art lives in `packaging/warpzone/achievements/`.
Launchers try the install folder first, then the server's copy
(`GET /games/{game}/achievements/{id}/icon`, [api](api.md)). Icons are PNG or
JPEG, up to 512 KiB; they are shown at 64×64. An icon that is not next to the
descriptor is only mentioned by `wz publish` (it may ship in the packages).

`name` (up to 100 characters) and `description` (up to 400) map language tags to
text, and `en` is required in both. At most 1000 achievements per game.

`goal` (0.3.92) makes it a count ("win 100 matches"): the game reports
progress (`progress` / `wz_achievement_progress`), the highest value counts,
and reaching the goal earns it; launchers show "3 / 10" while it is locked.
Levels of one achievement are separate entries with the same `series`, each
with its own goal, points and icon (`wins-10`, `wins-100`, `wins-1000`); the
game reports the same count to each. Players see on their profile the sum of
the `points` they earned and up to five achievements they choose to show, and
the server tells how many players earned each one (rarity,
[api](api.md#achievements)). Icons may be up to 512 KiB, so 128×128 art is
fine. Servers before 0.3.92 refuse a descriptor with `goal` or `series`, and
clients before 0.3.92 get it without.

`scope` says who earns it, and the launcher shows it on the
achievement:

| `scope` | Who earns it | Example | Unlock with |
|---|---|---|---|
| `player` | one player, for their own deed | shoot down five others within three minutes | `unlock_seat` / `wz_achievement_unlock_seat` |
| `group` | the players who took part | two of four players corner the boss together | `unlock_seats` / `wz_achievement_unlock_seats` |
| `game` | everybody playing | the match ends with every flag captured | `unlock_game` / `wz_achievement_unlock_game` |

Either way each player earns it on their own account. The game decides whom
it unlocks for; `scope` is what the players are told. Servers before 0.3.35
refuse a descriptor with `scope`, and clients before 0.3.35 get it without.

## `[steam]` — Add to Steam

```toml
[steam]
name = "My Game"                   # name in the Steam library (default: name)
capsule = "https://…/capsule.png"  # 600×900
wide = "https://…/wide.png"        # 920×430
hero = "https://…/hero.png"        # 1920×620
logo = "https://…/logo.png"        # transparent
icon = "https://…/icon.png"        # square
```

Missing images are generated from the game's name, accent and motif, so the
artwork set is always complete; the portrait capsule is the library tile's
art (SteamGridDB or the player's own choice) when there is one. Only use art you are allowed to distribute.

## `[tier0]` — launcher-run lobbies

For games with their own LAN/IP multiplayer that can be started into a
network game from a file and/or arguments. The launcher runs the lobby, writes
the files on every machine, starts the game and tunnels its UDP traffic.

```toml
[tier0]
transport = "udp"
game_port = 1234                 # the port the game itself uses
args = ["-SPAWN"]                # start arguments for a staged game
settings = [
  { key = "speed", label = "Game speed", options = ["0", "1", "2"], default = "1" },
]

[tier0.files]
"SPAWN.INI" = """
[Settings]
Name={{self.name}}
Color={{self.seat}}
Port={{game_port}}
Host={{self.host_yesno}}
GameSpeed={{setting.speed}}
Seed={{seed}}
{{#each others}}
[Other{{n}}]
Name={{name}}
Color={{seat}}
Ip={{ip}}
Port={{port}}
{{/each}}
"""
```

File paths are relative to the game executable's directory.

Games that restart themselves — one process per mission, the next one started
by the game with the same launch files — set `relaunch_linger = 120` (seconds,
at most 3600). The tunnel and the room then outlive the launched process: the
session ends only once the game port has sent nothing for that long (or the
player leaves). Without it the session ends when the process exits.

### Templates

| Key | Value |
|---|---|
| `{{self.name}}`, `{{self.seat}}` | this player's name and seat (0-based) |
| `{{self.host}}`, `{{self.host_yesno}}` | `true`/`false`, `yes`/`no` |
| `{{game_port}}`, `{{seed}}`, `{{players}}` | from `[tier0]`, a shared random seed, the player count |
| `{{setting.<key>}}` | the host's choice for a setting |
| `{{#each others}} … {{/each}}` | once per other player, with `{{name}}`, `{{seat}}`, `{{ip}}` (`127.0.0.1`), `{{port}}` (the local tunnel port for that player) and `{{n}}` (1-based) |

Unknown keys are errors, so a typo cannot silently produce a broken file.
