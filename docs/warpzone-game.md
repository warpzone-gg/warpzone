# Recommended features

Warpzone is a library and a server that any game can use: a Rust crate or a
small C library on the game's side, the server and the launcher on the other.
A game uses what it needs and leaves the rest. This page is the set of
features we recommend for a game on Warpzone, and what the library does for
each of them.

None of it is required. A game states in its descriptor's
[`[features]`](descriptors.md#features) what it supports, and whatever it
does not support is **marked** (an icon on its art in the launcher and on the
website), so players never have to guess.

The parts of the library:

* `warpzone-core` (Rust) and `libwarpzone` (its C API): accounts,
  rooms and private games, direct connections with NAT hole-punching and an
  encrypted relay, ranked matchmaking, leaderboards, mods, sync, friends,
  achievements, replays, updates and crash reports
  ([integration guide](integration.md)).
* `warpzone-kit` (Rust, parts in the C API): the features below that live
  in the game itself — seats and an account per controller, input glyphs,
  sync prompts, warp mode and the warp menu, vanilla mode, bots and their
  ratings, achievements, replays, spectators, translations ([kit](kit.md)).
* **The launcher** installs and updates games on Linux, Windows, macOS, the
  Steam Deck and Android, finds the game files a game needs on the player's
  machine ([`[[data]]`](descriptors.md#data--original-game-files)), joins
  rooms and holds the settings that are the same for every game
  ([launcher](launcher.md)).

If you are an AI agent asked to "turn *some game* into a warpzone.gg game",
read [for-ai-agents.md](for-ai-agents.md) next: it is the step-by-step
version of this page.

---

## 1. Every platform, none second-class

* **Linux, Windows and macOS**; **Android** and **PortMaster** handhelds
  where it makes sense.
* No platform suffers in performance, usability or features because of
  another: build parts separately per platform where needed (touch UI on
  Android, Metal/Vulkan/D3D as appropriate, controller-first on handhelds and
  the Steam Deck).
* **Speed**: starts fast, runs at a locked frame rate on modest hardware
  (60 fps on mid-range phones and tablets), loads without stalls.
* **One program for everybody**: one build per system, the same file on your
  website, on GitHub and in the launcher; no separate Warpzone build. Public
  GitHub releases stay where they are (`wz publish --files-at`,
  [hosted releases](descriptors.md#hosted-releases)).
* **Auto-updates**: releases published with `wz publish` reach players
  through the launcher within minutes. A game may update itself. Exactly one
  side does it: whoever installed the copy. On the desktop,
  `.warpzone-managed` in the program's folder means the launcher did. On
  Android, ask the system which app installed the package; being *started*
  by the launcher does not count. Check each download against a published
  hash, never update during a match, and let the player switch it off
  ([updates](integration.md#7-updates-and-changelogs)).

**Warpzone provides:** libwarpzone for Linux (x86_64, aarch64), Windows,
macOS and Android, hosted releases per platform, and the launcher on every
platform.

### Android: a native touch app

On Android we recommend a native app rather than the desktop game with a
virtual controller over its menus: a player on a phone should not be able to
tell that the game also runs on a PC.

* **Menus are touch, not controller emulation.** Every row, list entry, option
  and on-screen-keyboard key is a tap target, registered while it is drawn (so
  hit areas can never drift from what is on screen). Options change by tapping
  their left or right third, or open a picker. No d-pad or A/B buttons in menus.
* **Only the screen's real actions are buttons**, labelled, beside the picture,
  never over a list or the playfield: Back top-left like an app bar, the main
  action (Start, Save, Connect) highlighted bottom-right under the thumb.
  Tablets and landscape get side columns for them.
* **Gestures in the game** where the game allows: on the player's own field or
  character, direct manipulation beats a virtual stick (for a falling-block
  game: drag moves a cell at a time, tap rotates, drag down soft-drops, flick
  down hard-drops, flick up holds). On-screen controls stay as an option, sized
  for thumbs, semi-transparent, never covering what the player must see, and
  only for actions that have no gesture. A real controller or keyboard keeps
  working beside touch.
* **Haptics**: short clicks on taps and game events through
  `View.performHapticFeedback` (no permission; follows the system setting).
* **No controller or keyboard hints while touch is active**: no hint bars, no
  "press A"/"press Enter"; touch wording ("Tap to start"). Glyphs come back the
  moment a controller is used ([input](#4-input)).
* **Behave like an Android app**: no Quit entry (the system Back gesture goes
  back a screen, and from the title screen leaves the app); immersive
  fullscreen that respects display cutouts and rounded corners (insets, not a
  fixed margin); pause and save on `onPause`, resume cleanly, survive rotation
  and multi-window; a Material theme and an Android 12 splash screen in the
  game's own colours; `android:isGame="true"` and `android:appCategory="game"`;
  an adaptive launcher icon.
* **Readable on a phone**: text and tap targets sized in dp for a 6" screen
  (at least ~48 dp per target), not scaled down from 1080p; layouts checked in
  portrait and landscape at phone and tablet sizes.
* **Tested like an app**: automated tests drive simulated taps and swipes
  through every menu at phone and tablet resolutions, and a look on a real
  device before a release.

**Warpzone provides:** the Android launcher installs a game's APK from the
`android` asset of its release and starts it with the room to join and the
player's settings ([Android](integration.md#android)).

### App icon

We recommend that every game has its own launcher icon, recognisable at a
glance:

* **one simple white shape** that says the game (its hero, vehicle or
  signature object as a silhouette), no text, no fine detail;
* **one flat background colour**, the game's `accent` or a darker shade of it
  — deep enough that white reads on it (contrast ≥ 3:1);
* an **adaptive icon**: background a single colour, foreground the white
  shape inside the 66 dp safe zone of 108 dp, and the same shape as the
  `monochrome` layer for themed icons;
* the same icon wherever the game shows one (window icon, Windows `.exe`,
  PortMaster).

A project with a logo of its own uses that instead (2026-12-27). It must be
recognisable at 48 pixels, keep to the safe zone and have a `monochrome`
layer.

## 2. The game, plus options

* Enhancements are **options**: on by default where they do not change the
  game's rules, off where they change how the game plays.
* **Presets** (2026-12-27). With more than a handful of options, offer
  presets: the exact original, the original with obvious repairs, and a
  modern one as the default that does not change how the game plays much.
  Every option has a deliberate value in each. Mark each option as
  **shared** (it changes the match; the host's value counts for all) or
  **personal** (it changes only what one player sees). When in doubt, it is
  shared.
* **Vanilla mode**: started with `--warpzone-vanilla` (the launcher's
  *Vanilla* button, also on Android) the game runs without the warp UI, the
  Warpzone integration and the enhancements.

**Warpzone provides:** `vanilla::active()` in the kit and
`[features] vanilla = true` in the descriptor ([kit](kit.md#vanilla-mode)).

## 3. Players

### Single player
Supported unless the game is co-op only. Games without computer opponents
get **bots**.

### Local multiplayer — 12 controllers
* Up to 12 (or more) controllers on one machine. Dense interfaces still work
  in a small split-screen slice, and 1–4 players do not suffer for 12-player
  support: provide several layouts where needed.
* For single-player games, the modes that apply:
  * several characters on **one shared screen**,
  * **split screen** in the same world or save,
  * **side by side**: separate games next to each other (e.g. speedrun races).

### Online multiplayer — 16 players
* Through Warpzone, and through the game's own online play where it has one.
* Everything local multiplayer offers works online, mixed with local players.
* Switch any time between **split screen of the remote views** and **only
  your own view** (one button) where the game has views.
* Strategy games allow **several players to control the same faction**
  ("archon mode").
* **Ladders and leaderboards**.

**Warpzone provides:** rooms (public, unlisted, friends-only, private codes
and invite links), peer-to-peer channels with hole-punching and a relay,
local players in a room, ranked queues with OpenSkill ratings and seasons,
and leaderboards ([integration](integration.md#5-tier-2-hosting-browsing-playing),
[ladder](ladder.md)).

### Resilient multiplayer — local and remote
When a controller disconnects (or a new one is plugged in) or a remote client
drops, the game **pauses** on every device of the round and opens the warp
menu on its Players tab ([warp-menu.md](warp-menu.md#4-tab-players)). It runs
on when everybody who has the menu open chose Resume. From there every
client and controller can at any time:
* choose which character or faction it controls,
* hand any of them to the **AI**, **idle** them, or **add / remove** them,
* and new controllers and clients can **join the running game**.

**A second way that is just as good** (2026-12-27). Two ways are fine. Small
rounds pause for everybody. Large or long matches wait a short time, then a
computer player takes over; the seat stays reserved, the others are told, and
whoever returns goes on in their own place. If the host leaves, another player
should take over.

**Warpzone provides:** seats in the kit, which track who controls what across
controllers and clients ([kit](kit.md#seats-resilient-multiplayer)).

### Bots and bot training
Every game that can have opponents has bots. Bots support **headless,
extremely fast training matches** for rapid iteration; through self-play the
game ships **bots of different strength, measured by a rating**. Any faction
can be switched at any time between any player and any bot.

**Warpzone provides:** bot ratings, bot ladders and a parallel headless match
runner in the kit ([kit](kit.md#bots-ratings-ladders-headless-training)).

### Co-op campaigns
Campaigns are playable in co-op, locally and online: the stock campaign with
several players controlling the one faction, and versions that adapt each
mission to several factions.

## 4. Input

* **Keyboard + mouse, touch (Android) and controller**, each polished. Touch
  means a touch interface, not a virtual controller: see
  [Android](#android-a-native-touch-app).
* If a controller is connected and the player has not used keyboard or mouse
  yet, show **controller glyphs** as hints; otherwise assume mouse or touch,
  which need no button hints. Keyboard keys are never written on buttons in
  the warp menu.
* Everything is reachable with a controller alone, every ✕ and text field
  too; held directions repeat (first after ~320 ms, then every 140 ms).
* Never "A Confirm" as text: proper **Xbox-style glyphs** — coloured circles
  with letters, bumper and trigger shapes, d-pad and stick icons.

**Warpzone provides:** the input mode and the glyph set in the kit
([kit](kit.md#input-mode-and-glyphs)).

## 5. Accounts, progress and settings

* **Complete without the launcher.** Everything a player needs works inside
  the game and in its own look: sign in, new account, link code, friends,
  rooms, achievements. The launcher is a convenience, never a condition.
* **Nothing goes to Warpzone before the player says yes.** Started on its
  own, the game contacts Warpzone only after the player has chosen online
  play, says in one sentence before that where online play runs and what is
  sent, and has a setting that turns it off again. Started or installed by
  the launcher, it does not ask. Never suggest the computer's user name as a
  player name ([integration](integration.md#3-the-client-lifecycle)).
* **One controller, one player, one Warpzone account.** In the game's setup
  screen where each controller picks its options, the **first option is the
  account**: every account on this machine, plus *enter a link code* and
  *new account* (name entry). The other options (colour, race, …) are stored
  with the account and applied immediately when cycling through accounts.
  Which account plays with which controller is **remembered on the device**
  the controller is attached to, by the controller's own identity, for every
  game ([warp menu](warp-menu.md#4-tab-players)).
* Every game has **one main account** that keeps what does not belong to the
  whole round (campaign progress, unlocks, best times, last settings);
  switching it either copies the current progress over or loads the other
  account's.
* **Progress and non-machine settings sync** to the player's account. While
  the game loads it already fetches the account's sync data. Remote newer →
  ask whether to replace local progress, with **"always"** (applies on every
  machine). On quit → ask whether to upload (also with "always"). **Big
  savegames** are offered for upload after playing and are then listed next
  to local saves to continue, downloaded when picked.
* **Sync without questions** (2026-12-27), just as good as the prompts above:
  instead of asking at start and on quit, a game may have one switch on its
  account page, off until the player turns it on, if it can merge both sides
  without losing anything. With the switch off nothing is sent or fetched.
  Offer "delete everything in the account" beside it.
* **Offline works.** Creating players, saving and loading are cached locally
  and sent to the server when it is reachable. **No daemons**: the launcher
  and the games do it while they run; the launcher is optional, so a game
  handles all of it on its own.
* **Common settings** — display mode, resolution, music and effects volume
  (normalised across games) — are set once in the launcher for all games.
  Default: borderless fullscreen window at the desktop resolution. They are
  the game's default when the launcher started or installed it; started on
  its own, a game uses its own settings (2026-12-27).

**Warpzone provides:** accounts without passwords or e-mail, local players
per seat, sync of settings, progress and savegames with an offline queue,
the sync prompts and the common settings
([integration](integration.md#accounts-per-seat), [sync](integration.md#sync),
[kit](kit.md#accounts-one-controller-one-player-one-account)).

## 6. Mods

Meaningful modding **without modifying the game's code** — data, rules,
levels, art — so experimenting is easy. Rooms carry the mod set; joining
installs exactly that set.

**Warpzone provides:** a moderated mod archive per game, with versions,
dependencies and installation on join ([mods](mods.md)).

## 7. Warp mode and the warp menu

* The game's UI keeps its own look, changed where Warpzone features,
  platforms (touch, controller) and modernisation need it.
* **Warp mode** drops everyone straight into the game: its own button in the
  launcher and in the game's main menu (started on its own, without the
  launcher, a game may leave the warp button out, 2026-12-27). For the current set of players it
  **resumes** where they left off (if a game was running) or **starts a game
  with the same settings as last time**.
* In warp mode, START opens the **warp menu** ([warp-menu.md](warp-menu.md),
  with a clickable prototype) — drawn in the game's own style, with the same
  layout, order and buttons in every game:
  * four tabs, **Players · Game mode · Saves · Switch game** (LB/RB), and the
    footer **Resume · Restart (X) · Main menu (Y) · Quit game (View)**;
  * **Players**: the chain input → player → figure over every device of the
    round; who plays with which controller is remembered on the device; any
    AI figure or idle figure can be taken over at any time; everybody sets
    up their figure at once, each controller with its own cursor;
  * **Game mode**: every option of the game, in submenus, dependent options
    hidden; options that make sense per player can be overridden per figure;
  * **every option changes at once, mid-game, never with a restart** — even
    the map: after an automatic save the match is **carried over to the new
    map** (strategy games rebuild every building in its old layout and keep
    units, money and upgrades; arena games keep wins and abilities);
  * **Saves**: named saves and automatic ones before everything that replaces
    the running state;
  * **Switch game**: every Warpzone game all current players (local and
    remote) can play — even not installed yet, as long as its game files are
    there; the ones last played with exactly these players first. Switching
    **warps** into the new game directly: continuing the last save of these
    players or starting a new game with the same settings. On the desktop
    the switch is **seamless**: the new game loads hidden while everybody
    plays on, takes over in one frame, and the old one saves in the
    background and exits. A short line shows what the other game is doing
    (loading, connecting, saving).

**Warpzone provides:** warp mode, the warp menu's model and the seamless
hand-over between games in the kit
([kit](kit.md#warp-mode-the-warp-menu-switching-games),
[seamless switching](kit.md#seamless-switching)).

## 8. Friends and achievements

* **Friends** are added by username or friend code, per account, with no
  message text. Either side can remove or **block** at any time. Presence shows
  who is online and what they play.
* **Three states, the same words everywhere** (2026-12-28): a player chooses
  what friends see of them as **Online**, **Away** or **Invisible**, and a
  friend shows as *online*, *away* or *offline*. Away means "there, but do not
  expect a quick answer or a quick yes to an invitation"; it lasts until the
  player changes it or their last client goes offline, and a game may set it
  by itself after a while without input. Invisible holds on every device until
  changed, and friends then see *offline*, never *invisible*. Where a dot
  shows the state: green online, amber away, grey offline.
* **Friends-only games**: a room can be visible to the host's friends only,
  alongside public and unlisted rooms. Friends can join each other's games
  directly from the launcher or the warp menu.
* **Achievements** are earned per seat: every local player earns them on their
  own account. They work offline and sync later. Each game defines its own,
  with its own names and icons, and the launcher shows them all in one place.
  There are three kinds: one player's own ("shoot down five others within
  three minutes"), a group's (the two of four players who took part get it)
  and the game's (everybody who played gets it).

**Warpzone provides:** friends, presence, parties and friends-only rooms
([friends](integration.md#friends-and-presence)), and achievements declared
in the descriptor, earned offline and synced
([achievements](integration.md#achievements), [kit](kit.md#achievements)).

## 9. Spectators and replays

### Spectators
A room decides who may watch: **everyone, friends or nobody**. Spectators hold
no seat and do not slow the players down. They can follow any player's view
and, where the room allows, take a free seat. Ranked games delay the spectator
stream, so watching cannot be used to cheat.

### Replays
* Every multiplayer game is **recorded automatically**, offline too, and kept
  locally. Single-player recording is a per-game option.
* **Watch** with play, pause, speed and seek, from any player's view or an
  overview.
* **Game-specific data**: each game declares its own stats and timeline
  (income, army size, actions per minute, build order, kills), and the replay
  viewer charts them.
* **Replays keep working after updates**: a replay records the exact build,
  and the launcher plays it with that build while it is still installed
  ([hosted releases](descriptors.md#hosted-releases)).
* **Resume from any point.** Pick a moment, choose who takes each seat (any
  players, any bots), and play on from there. The new game is its own replay,
  linked to the one it branched from.
* **Inputs, not assets**: a replay holds inputs, state and references to the
  game's files, so it stays small.
* **Who can see them**: the players in the match, and anyone they share a link
  with. Ranked replays are public.

**Warpzone provides:** recording, upload, sharing and playing on from a
keyframe ([replays](integration.md#replays), [kit](kit.md#replays)), and
live spectating with a delay for ranked games
([spectators](integration.md#spectators)).

## 10. Languages

* **What players read of the game's own interface** (menus, warp menu,
  settings and hints) in at least the six languages **English, German,
  French, Spanish, Simplified Chinese and Russian**; more are welcome.
* The game follows the launcher's language, then the system's, then English.
* Bundle fonts that cover Cyrillic and Chinese, and make layouts survive
  German's long words.

**Warpzone provides:** the launcher, the warp menu and the website in these
six languages, and the language choice that games follow
([languages](integration.md#languages), [kit](kit.md#languages)).

## 11. Good practice from the reference game

[Wusel Engine](https://github.com/wusel-engine/wusel-engine) is the reference
implementation of a Warpzone game (2026-12-27); where it departs from this page
on purpose, this page follows it. Besides what is above:

* Savegames of every released version load in every later one. Keep the old
  formats and test them.
* A test proves that nothing is sent before the player agrees
  ([integration](integration.md#3-the-client-lifecycle)).
* Remember people by account number, never by name: names change.
* If a match needs another release, say which one, and fetch it if you can
  ([rules numbers](integration.md#rules-numbers)).
* A report page lets the player choose each part (words, picture, log, match)
  and names where it goes ([reporting](integration.md#reporting-crashes-and-problems)).
* Write release notes in the player's languages (`wz publish --notes notes.json`,
  [cli](cli.md#publishing)).
* Chat only where people know each other ([below](#chat)).

Examples in its code: [`crates/wusel-engine/src/platform.rs`](https://github.com/wusel-engine/wusel-engine/blob/main/crates/wusel-engine/src/platform.rs)
(one seam between game and service), [`warpzone/src/cloud.rs`](https://github.com/wusel-engine/wusel-engine/blob/main/warpzone/src/cloud.rs)
(sync), [`warpzone/src/contact.rs`](https://github.com/wusel-engine/wusel-engine/blob/main/warpzone/src/contact.rs) (nothing before the
player says yes), [`warpzone/src/release.rs`](https://github.com/wusel-engine/wusel-engine/blob/main/warpzone/src/release.rs) (rules
numbers from the sources), [`packaging/warpzone/wusel-engine.toml`](https://github.com/wusel-engine/wusel-engine/blob/main/packaging/warpzone/wusel-engine.toml)
(descriptor), [`.github/scripts/publish-warpzone.sh`](https://github.com/wusel-engine/wusel-engine/blob/main/.github/scripts/publish-warpzone.sh)
(publishing with the files at GitHub).

### File endings

A player should see which game a file belongs to, and a double click should open
it there (2026-12-28):

* Savegames, maps and recordings have endings that **name the game**: one word,
  not an ending somebody else uses (`.wuselsave`, `.wuselmap`, `.wuselreplay`).
  Warpzone's own recordings may carry the game's ending
  ([`[replays] extension`](descriptors.md#replays), [kit](kit.md#the-games-own-ending));
  the launcher lists those and `.wzreplay`.
* Know a file by its **first bytes**, not by its name, so a renamed or
  downloaded file still opens.
* A game that changes an ending **renames its older files once**, never
  overwrites a file in doing so (a name already taken gets a number), and goes
  on opening the old endings.
* On Windows and Linux the game's installer **registers the endings for the
  player only** — `HKCU\Software\Classes` on Windows, `~/.local/share/mime`
  and a `.desktop` file on Linux, never system-wide — and removes them again
  when the game is uninstalled.
* A double click while the game is running hands the file to the running game
  instead of starting a second one.

Wusel Engine does all of this: `crates/wusel-engine/src/savegame.rs` and
`replay.rs` (known by content, renaming), `crates/wusel-setup/src/windows.rs`
and `desktop.rs` (registration), `crates/wusel-engine/src/home/opened.rs` (a
second start hands the file over).

### Chat

Warpzone itself has no chat. A game may offer free text between people who
know each other: in unlisted rooms, on the local network and over a direct
address. Public and rated rooms have none, and the game enforces that when it
receives a message, too, not only in its menu.

## The checklist (descriptor `[features]`)

| Key | Recommended |
|---|---|
| `singleplayer` | yes (unless co-op-only) |
| `bots` | yes where the game can have opponents |
| `local_players` | ≥ 12 |
| `local_modes` | `shared`, `split`, `side-by-side` where they apply |
| `online_players` | ≥ 16 |
| `online_native` | plays with the original program's own online play |
| `online_direct` | LAN or a typed address, no service needed (0.3.98) |
| `archon` | several players on one faction (strategy) |
| `view_toggle` | split remote views ⇄ own view |
| `resilient` | pause, reassign, AI takeover, join running games |
| `ladder`, `leaderboards` | through Warpzone |
| `input` | keyboard, mouse, controller, touch (Android) |
| `glyphs` | Xbox-style controller glyphs |
| `accounts_per_seat` | one account per controller |
| `sync` | settings, progress, saves |
| `offline` | everything works offline, syncs later |
| `coop_campaign` | stock / enhanced |
| `bot_training` | headless fast self-play, rated bots |
| `mods` | through the mod archive |
| `warp` | warp mode, warp menu, game switching |
| `common_settings` | launcher-wide display and volume |
| `platforms_equal` | Linux, Windows, macOS (+ Android, PortMaster) |
| `achievements` | per seat, offline, the game's own names and icons |
| `friends` | friend list, friends-only rooms, join friends |
| `spectators` | watch live games |
| `replays` | automatic recording, viewer, game-specific stats |
| `replay_resume` | play on from any point with any players or bots |
| `translations` | `en`, `de`, `fr`, `es`, `zh-Hans`, `ru` |

Implementation: [integration guide](integration.md),
[`warpzone-kit`](kit.md) for Rust games and the C API for everything else.
