# What makes a Warpzone game

A Warpzone game is an **engine of its own, written from scratch**, for a game
people already own. It contains nothing from the original: it loads the art,
sound and levels from the player's own copy, plays the game as faithfully as
we can observe it, and adds what the original never had: every platform, a
dozen players on one screen, online play for sixteen, progress that follows
you, replays you can jump into, and a "warp" button that drops a whole group
of friends straight into the game.

There are two kinds of requirement:

* **[Section 1](#1-legally-clean-mandatory) is mandatory.** A game that does
  not meet it is not a Warpzone game, and the catalog refuses it.
* **Everything else is the baseline.** Not every game supports everything, but
  whatever a game does not support is **marked** (an icon on its art in the
  launcher and on the website, from the descriptor's
  [`[features]`](descriptors.md#features)), so nobody has to guess.

If you are an AI agent asked to "turn *some game* into a warpzone.gg game",
read [for-ai-agents.md](for-ai-agents.md) next. It is the step-by-step version
of this page.

---

## 1. Legally clean (mandatory)

* **Our own engine.** Hooking into or patching the original binary is not
  enough: the program that runs is ours. A fork keeps the licence of the
  project it forks.
* **Nothing from the original.** No code, art, sound, music, levels, data
  tables or text from the game, in the repository, its history, a release, CI
  logs, issues, mods, replays or anything else we publish. All of it is read
  from the player's own copy at run time.
* **Written from observation, never from the code.** Nobody on the project
  decompiles or disassembles the original, or reads a decompilation, a
  disassembly or leaked source, at any stage. We run a lawfully owned copy and
  describe what it does.
* **Separate people on each side.** Whoever observes the original never writes
  the engine, and whoever writes the engine never sees the original. Between
  them sits a written, behaviour-only specification that is good enough to
  publish.
* **Forks need a clean origin.** A project may be forked only if it passes these
  same rules. A project rebuilt from a decompilation does not, however good it
  is and whatever licence it claims.
* **Lawful copies only.** The game must be obtainable legally. The launcher looks
  in store installations and in folders the player picks. It never downloads
  the original, and never tells anyone where to get it except where it is sold.
* **Our own name and art.** The original's title appears only to say what the
  engine is for, with "not affiliated with" the publisher. No logos, cover art
  or screenshots of original art on our pages. Achievements have our own
  names and icons, not the original's.
* **Honest about how it was made.** Every repository has a
  [`PROVENANCE.md`](provenance.md#provenancemd) saying who observed, who wrote
  and what they had access to, including that the code was written by AI agents
  where it was.

The full process is in [provenance.md](provenance.md). It lowers legal risk but
cannot remove it, and it is not legal advice.

## 2. Every platform, none second-class

* **Linux, Windows and macOS**; **Android** and **PortMaster** handhelds
  where it makes sense (most games).
* No platform suffers in performance, usability or features because of
  another — build parts separately per platform where needed (touch UI on
  Android, Metal/Vulkan/D3D as appropriate, controller-first on handhelds and
  the Steam Deck).
* **Speed**: starts fast, runs at a locked frame rate on modest hardware,
  loads without stalls. On Android that means a locked 60 fps on both test
  devices, a Snapdragon 710 tablet and a Snapdragon 835 phone (2026-11-28).
* **Auto-updates by default** — through the launcher, or by the game itself
  when started on its own (silent when the launcher manages it).

### Android: a native app, not the desktop game with buttons on top

2026-11-03: Android builds that put a virtual controller over the desktop
menus do not count as an Android version. A player on a phone should not be
able to tell that the game also runs on a PC. The worked example is
gtetrinet-ng 0.1.22 (`src/app/input.c`, `ui.c`, `tools/android` in the tetrinet
checkout).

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
  moment a controller is used ([input](#5-input)).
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
  through every menu at phone and tablet resolutions. They do not replace a
  look on a real device before a release.

### Distribution: only through Warpzone, never the APK feed

**A Warpzone game's APK never goes to a separate APK device feed** (such as
an Obtainium feed) (2026-11-05: "Warpzone-Spiele nie im APK-Feed. Immer über
Warpzone."). It ships only as the `android` asset of a hosted release
(`wz publish <game> <version> … <game>-<version>-android.apk`); the Android
launcher installs and updates it from there. A test build goes onto a test
device directly (`adb install`), not through a feed.

### A release at the end of every turn

(2026-11-24, the request: "jedes Mal, wenn ein Turn von ihnen endet, […] soll
immer ein Release erfolgen, wenn denn etwas geändert wurde".) Warpzone itself
and every game end each turn with a release when anything changed: once all
the requests queued in that turn are done, raise the version, add
the CHANGELOG section and publish it with `wz publish` (Linux, Windows, Android
and the handheld targets the game has), so players have the change within
minutes. One release for the whole turn, not one per request; a turn that
changed nothing (a question, a roadmap item, a report) publishes nothing. A turn
that cannot finish a release says so in its answer. Docs count as a change for
the platform (the server is deployed with them); for a game, changes that reach
no build (notes, roadmap) need no release.

### App name

**For now the Android app's label is the original game's name** (2026-11-03), e.g. `TetriNET`, `Diablo`, `Settlers II`: `android:label`, the
name under the icon on the phone. **Only on Android** (the request: "I only meant for
android apps"): desktop window titles, `.desktop` entries, Windows executable
descriptions and the descriptor's `name` stay as they are. This holds while
Warpzone is a private instance; it is an exception to "our own name"
in [section 1](#1-legally-clean-mandatory), which applies again before anything
is published openly. The repository, crate and package names stay as they are.

### App icon

**Every game has its own launcher icon** (2026-11-14). Several Android games
started from one game's Android template and kept its
lightning-bolt icon, so five apps on one phone looked the same. An icon
copied with a template is replaced before the next release, on Android and
wherever else the template's icon went (window icon, Windows `.exe`,
PortMaster).

The style (the request: "möglichst erkennbar, simpel … eine simple Form, weiß
auf einem einfarbigen Hintergrund"):

* **one simple white shape** that says the game at a glance (its hero,
  vehicle or signature object as a silhouette), no text, no fine detail;
* **one flat background colour**, the game's `accent` or a darker shade of it
  — deep enough that white reads on it (contrast ≥ 3:1; darken a yellow);
* an **adaptive icon**: background a single colour, foreground the white
  shape inside the 66 dp safe zone of 108 dp, and the same shape as the
  `monochrome` layer for themed icons;
* drawn by the project itself, never taken from the original game or
  another app.

Forks keep their upstream's icon.

## 3. The original game, faithfully — plus options

* The original gameplay as faithfully as observation allows: compare the running
  original with the running engine meticulously, and never invent behaviour.
* Enhancements are **options** — on by default where that makes sense (it
  does not change the original game's rules), off where it changes how the
  game plays.
* **Vanilla mode** (2026-11-19): started with `--warpzone-vanilla` (the
  launcher's *Vanilla* button, the Steam tool "Warpzone (vanilla)") the game
  looks like the original — no warp UI, no Warpzone integration, none of the
  enhancements — on the port's engine. Kit `vanilla::active()`, descriptor
  `[features] vanilla = true` ([kit](kit.md#vanilla-mode)). On Android too
  (2026-11-24): the Android launcher's *Vanilla* button passes it in
  `warpzone.args` and as `warpzone.vanilla` ([integration](integration.md#android)).

## 4. Players

### Single player
Supported unless the game is explicitly co-op only (like *It Takes Two*).
Games without computer opponents get **bots** (e.g. TetriNET).

### Local multiplayer — at least 12 controllers
* Up to 12 (or more) controllers on one machine. Hard cases (Command &
  Conquer's dense UI in a tiny split-screen slice) still work; 1–4 player
  UI/UX must not suffer for 12-player support — provide several layouts
  where needed.
* For single-player games, offer the modes that apply:
  * several characters on **one shared screen**,
  * **split screen** in the same world / save,
  * **side by side**: separate games next to each other (e.g. speedrun races).

### Online multiplayer — at least 16 players
* Through Warpzone, and — where the original had online play and the code
  base allows it — through the original's own way too.
* Everything local multiplayer offers works online, mixed with local players.
* Switch any time between **split screen of the remote views** and **only
  your own view** (one button) where the game has views (Settlers, C&C).
* Strategy games allow **several players to control the same faction**
  ("archon mode").
* **Ladders and leaderboards** through Warpzone.

### Resilient multiplayer — local and remote
When a controller disconnects (or a new one is plugged in) or a remote client
drops, the game **pauses** — on every device of the round — and opens the
warp menu on its Players tab ([warp-menu.md](warp-menu.md#4-tab-players)).
It runs on when everybody who has the menu open chose Resume. From there
every client and controller can at any time:
* choose which character / force it controls,
* hand any of them to the **AI**, **idle** them, or **add / remove** them,
* and new controllers and clients can **join the running game**.

### Bots and bot training
Every game that can have bots has them (a pure single-player platformer or
puzzle game needs none). Bots support **headless, extremely fast training matches** across a
large cross-section of the game for rapid iteration; through self-play the
game ships **many bots of different strength, measured by a rating** (Elo /
OpenSkill). Any faction can be switched at any time between any player and
any bot.

### Co-op campaigns
Campaigns (Settlers, C&C, …) are playable in co-op, locally and online:
the stock campaign with several players controlling the one faction, and
enhanced versions that adapt each mission to several factions.

## 5. Input

* **Keyboard + mouse, touch (Android) and controller**, each polished. Touch
  means a touch interface, not a virtual controller: see
  [Android](#android-a-native-app-not-the-desktop-game-with-buttons-on-top).
* If a controller is connected and the player has not used keyboard/mouse
  yet, show **controller glyphs** as hints; otherwise assume mouse or touch,
  which need no button hints. Keyboard keys are never written on buttons in
  the warp menu (who plays with a keyboard has a mouse and clicks).
* Everything is reachable with a controller alone, every ✕ and text field
  too; held directions repeat (first after ~320 ms, then every 140 ms).
* Never "A Confirm" as text: proper **Xbox-style glyphs** — coloured circles
  with letters, bumper and trigger shapes, d-pad and stick icons.

## 6. Accounts, progress and settings

* **One controller, one player, one Warpzone account.** In the game's setup
  screen where each controller picks its options, the **first option is the
  account**: every account on this machine, plus *enter a link code* and
  *new account* (name entry). The other options (colour, race, …) are stored
  with the account and applied immediately when cycling through accounts.
  Which account plays with which controller is **remembered on the device**
  the controller is attached to, by the controller's own identity, for every
  game, until somebody changes it (2026-11-09,
  [warp menu](warp-menu.md#4-tab-players)).
* Every game has exactly **one main account** that keeps what does not belong
  to the whole round (campaign progress, unlocks, best times, last settings);
  switching it either copies the current progress over or loads the other
  account's.
* **Progress and non-machine settings sync** to the player's account. While
  the game loads it already fetches the account's sync data. Remote newer →
  ask whether to replace local progress, with **"always"** (applies on every
  machine). On quit → ask whether to upload (also with "always"). **Big
  savegames** are offered for upload after playing and are then listed next
  to local saves to continue, downloaded when picked.
* **Offline works.** Creating players, saving, loading are cached locally and
  executed against the server when it is reachable. **No daemons**: the
  launcher and the games do it while they run; the launcher is optional, so
  every game handles all of it on its own.
* **Common settings** — display mode, resolution, music and effects volume
  (normalised across games) — are set once in the launcher for all games.
  Default: borderless fullscreen window at the desktop resolution.

## 7. Mods

Through the Warpzone mod archive, games offer meaningful modding **without
modifying the game's code** — data, rules, levels, art — so experimenting is
easy. Rooms carry the mod set; joining installs exactly that set.

## 8. WarpUI and warp mode

* The UI mirrors the original game, changed where Warpzone features,
  platforms (touch, controller) and modernisation need it.
* **Warp mode** drops everyone straight into the game: its own button in the
  launcher and in the game's main menu. For the current set of players it
  **resumes** where they left off (if a game was running) or **starts a game
  with the same settings as last time**.
* In warp mode, START opens the **warp menu** (2026-11-17,
  [warp-menu.md](warp-menu.md) with the clickable prototype, the binding
  reference) — drawn in the game's own style (the look of its main menu),
  with exactly the same layout, order and buttons in every game:
  * four tabs, **Players · Game mode · Saves · Switch game** (LB/RB), and the
    footer **Resume · Restart (X) · Main menu (Y) · Quit game (View)**;
  * **Players**: the chain input → player → figure over every device of the
    round; who plays with which controller is remembered on the device; any
    AI figure or idle figure can be taken over at any time; everybody sets
    up their figure at once, each controller with its own cursor;
  * **Game mode**: every option of the original, in submenus, dependent
    options hidden; options that make sense per player can be overridden per
    figure;
  * **every option changes at once, mid-game, never with a restart** — even
    the map: after an automatic save the match is **carried over to the new
    map** (strategy games rebuild every building in its old layout and keep
    units, money, upgrades; arena games keep wins and abilities);
  * **Saves**: named saves and automatic ones before everything that replaces
    the running state;
  * **switch game**: every Warpzone game all current players (local and
    remote) can play — even not installed yet, as long as the game files are
    there; the ones last played with exactly these players first. Switching
    **warps** into the new game directly, without asking: continuing the
    last save of these players or starting a new game with the same settings.
    On the desktop the switch is **seamless** (2026-11-05): the new game
    loads hidden while everybody plays on, takes over in one frame, and the
    old one saves in the background and exits — switching back and forth
    every minute, each game continuing where it was. A short line shows
    what the other game is doing (loading, connecting, saving)
    ([kit](kit.md#seamless-switching)).

## 9. Friends and achievements

* **Friends** are added by username or friend code, per account, with no
  message text. Either side can remove or **block** at any time. Presence shows
  who is online and what they play; "appear offline" hides it.
* **Friends-only games**: a room can be visible to the host's friends only,
  alongside public and unlisted rooms. Friends can join each other's games
  directly from the launcher or the warp menu.
* **Achievements** are earned per seat: every local player earns them on their
  own account. They work offline and sync later. Each game defines its own,
  with its own names and icons, and the launcher shows them all in one place.
  There are three kinds (2026-11-09): one player's own ("shoot down five
  others within three minutes"), a group's (the two of four players who took
  part get it) and the game's (everybody who played gets it). Whoever earns
  one has it on their own Warpzone account.

## 10. Spectators and replays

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
* **Game-specific data**, like StarCraft II: each game declares its own stats
  and timeline (income, army size, actions per minute, build order, kills), and
  the replay viewer charts them.
* **Replays keep working after updates**: a replay records the exact build, and
  the launcher plays it with that build while it is still installed (the
  server keeps only the newest release's files, 2026-11-24:
  [hosted releases](descriptors.md#hosted-releases)).
* **Resume from any point.** Pick a moment, choose who takes each seat (any
  players, any bots), and play on from there. The new game is its own replay,
  linked to the one it branched from.
* **No game data inside**: a replay holds inputs, state and references to the
  player's own files, never the original's assets.
* **Who can see them**: the players in the match, and anyone they share a link
  with. Ranked replays are public.

## 11. Languages

* **What players read of ours** (a game's menus, warp menu, settings and hints,
  the launcher, and the website's interface, game pages and `/legal` page) is
  available in **English, German, French, Spanish, Simplified Chinese and
  Russian**. Traditional Chinese and others are welcome. Long documents, this one
  and the brief for AI agents among them, stay in English, as do error messages
  that come from the server and what a descriptor says about a game, unless it
  brings translations of its own.
* **The original's own text** appears in whichever languages the player's copy
  contains. We never ship translations of it: a translation of the game's text
  is still the game's text.
* The game follows the launcher's language, then the system's, then English.
* Original bitmap fonts rarely cover Cyrillic or Chinese, so our text brings its
  own fonts, and layouts must survive German's long words.

## The checklist (descriptor `[features]`)

| Key | Baseline |
|---|---|
| `singleplayer` | yes (unless co-op-only) |
| `bots` | yes where the game can have opponents |
| `local_players` | ≥ 12 |
| `local_modes` | `shared`, `split`, `side-by-side` where they apply |
| `online_players` | ≥ 16 |
| `online_native` | the original's own online play too, where possible |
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
| `achievements` | per seat, offline, our own names and icons |
| `friends` | friend list, friends-only rooms, join friends |
| `spectators` | watch live games |
| `replays` | automatic recording, viewer, game-specific stats |
| `replay_resume` | play on from any point with any players or bots |
| `translations` | `en`, `de`, `fr`, `es`, `zh-Hans`, `ru` |

`[provenance]` is not on this list because it is not optional: see
[descriptors](descriptors.md#provenance).

Implementation: [integration guide](integration.md),
[`warpzone-kit`](kit.md) for Rust games and the C API for everything else.
