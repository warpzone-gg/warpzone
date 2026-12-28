# warpzone-kit: the recommended features for Rust games

`warpzone-kit` (crate `crates/kit`) makes the [recommended features](warpzone-game.md)
cheap: the models behind resilient multiplayer, the per-seat account picker,
Xbox-style button glyphs, the sync prompts, warp mode and the warp menu,
the common settings, bot ratings with a headless match runner, achievements,
replays, spectators and languages. It is engine-agnostic — no window, no
audio, no SDL or wgpu — and the game feeds it input and draws what it says, in
the game's own style. It never calls back into game code, except for
[`ReplayGame`](#replays), from inside the replay and spectator calls the game
itself makes. C and C++ games get the same through `libwarpzone`
([C API](#c-api)).


* [Adding it](#adding-it)
* [Seats: resilient multiplayer](#seats-resilient-multiplayer)
* [Accounts: one controller, one player, one account](#accounts-one-controller-one-player-one-account)
* [Input mode and glyphs](#input-mode-and-glyphs)
* [Sync prompts](#sync-prompts)
* [Warp mode, the warp menu, switching games](#warp-mode-the-warp-menu-switching-games) ([seamless](#seamless-switching))
* [The warp menu](#the-warp-menu)
* [Common settings](#common-settings)
* [Bots: ratings, ladders, headless training](#bots-ratings-ladders-headless-training)
* [Achievements](#achievements)
* [Replays](#replays)
* [Spectators](#spectators)
* [Languages](#languages)
* [C API](#c-api)
* [Files](#files)

## Adding it

```toml
[dependencies]
warpzone-core = { git = "https://github.com/warpzone-gg/warpzone", rev = "<commit>" }
warpzone-kit  = { git = "https://github.com/warpzone-gg/warpzone", rev = "<commit>", features = ["core-sync"] }
```

Use the same commit for both. Features: `ring` (default) or
`pure-rust-crypto`, passed on to warpzone-core like everywhere else;
`core-sync` adds [`core_store`](../crates/kit/src/core_store.rs), the real
account and sync stores on `warpzone_core::accounts` and `warpzone_core::sync`.
Without it the kit's models work on any store you implement (and on the
in-memory ones for tests).

Try the glyphs: `cargo run -p warpzone-kit --example glyphs` writes PNG
sheets of every glyph into `scratch/`.

## Seats: resilient multiplayer

A **seat** is a participant slot of the game (a character, a team, a force).
A **player** is a person at a machine: one controller (or the keyboard), one
account. A seat is controlled by players (several = **archon mode**), the AI
at some level, or nobody (idle). Every change is a `SeatCommand`, applied
with `Seats::apply`; the game reads `SeatEvent`s to react (hand a character
to its AI, play a sound, show a toast).

```rust
use warpzone_kit::seats::*;

let mut seats = Seats::new(SeatsConfig { lost_policy: LostPolicy::Ai { level: 1 }, ..Default::default() });
let mut local = LocalDevices::new(0); // machine 0: the host, or a local-only game
for _ in 0..4 {
    seats.apply(SeatCommand::AddSeat { control: Control::Ai { level: 1 } })?;
}

// A controller appears (plugged in, or its first button press).
match local.connected(&DeviceId::pad(&sdl_guid, instance), &seats) {
    DeviceAction::Join { slot } => {
        // Show the account picker on its tile, then:
        seats.apply(SeatCommand::Join { machine: 0, slot, account: Some(account_id), name, seat: JoinSeat::Auto })?;
    }
    DeviceAction::Back(cmd) => seats.apply(cmd)?, // the same player again
    DeviceAction::Known => {}
}
// A controller disappears: the game pauses with a reason.
if let Some(cmd) = local.disconnected(&device, &seats) {
    seats.apply(cmd)?;
}
for e in seats.drain_events() {
    match e {
        SeatEvent::ControlChanged { seat, after: Control::Ai { level }, .. } => game.ai_takes(seat, level),
        SeatEvent::Paused(reason) => game.show_pause_screen(reason),
        SeatEvent::Resumed => game.hide_pause_screen(),
        _ => {}
    }
}
if seats.paused() { /* do not advance the simulation */ }
```

* **Pause reasons** stack (`seats.pause_reasons()`): `Disconnected(Device(player))`,
  `Disconnected(Peer(machine))`, `Menu(player)` (START/ESC), `Joining(machine)`
  (a late joiner receives the state). The game runs when there are none;
  `SeatCommand::Resume` clears them all.
* **What happens to a lost player's seat** when the others resume without
  them is `SeatsConfig::lost_policy`: `Wait` (the seat stands still),
  `Idle`, or `Ai { level }` — with `Idle`/`Ai` the seat is reserved and the
  player gets it back automatically when they return.
* **Take over, share, release** at any time: `Take` (alone), `Share` (archon),
  `Release` (watch), `Swap` (exchange two seats' controls), `SetAi`,
  `SetIdle`, `AddSeat`, `RemoveSeat`, `Leave`.
  `warp::cycle_seat` and `warp::cycle_seat_control` are the pause screen's
  left/right cycling, the same in every game.
* **Late join**: a new machine's players `Join` like local ones;
  `JoinSeat::Auto` takes the first idle seat, then an AI seat
  (`join_takes_ai`), then a new seat (`join_adds_seats`), else they spectate.
  The host sends the full game state with `seats.snapshot()` to the new
  machine — never a replay from the start.
* **Archon mode**: `seats.merge_input(seat, |player| input_of(player))`
  merges the inputs of a seat's players by its `MergePolicy`: `AnyPress`
  (OR of buttons), `LastWriter` (whoever acted last drives), `Split`
  (duties: implement `ArchonInput::duty`). Button masks (`u32`, `u64`) work
  out of the box. Call it once per seat per simulated frame.

**Networked games.** `SeatState` (what `snapshot()` returns) holds only
deterministic, machine-independent data: ordered collections, no clock, and
players named by `(machine, slot)`, never by device. Send every
`SeatCommand` through your lockstep/rollback input channel (or from the
host) and apply it at the same frame on every machine; include the
`SeatState` in rollback snapshots and in the late-join state transfer.
`SeatState::checksum()` detects a desync. Machines are numbered by the
host (0 = host) in join order — not the core client's `PeerId`, which
differs per machine. Device ↔ player mapping stays in each machine's
`LocalDevices`.

## Accounts: one controller, one player, one account

The **first option of every seat** in the setup screen is the account. The
picker cycles through every account of this machine that no other seat
uses, then *Enter link code* and *New account*; each step returns a
`Selection` with that account's stored player settings for the game, which
the game applies **immediately**.

```rust
use warpzone_kit::accounts::*;
use warpzone_kit::core_store::HomeAccounts;

let mut store = HomeAccounts::open();
let taken: Vec<String> = other_seats.iter().filter_map(|s| s.account.clone()).collect();
let mut picker = AccountPicker::new(&store, "my-game", PickerOptions { guest: true, initial: None }, &taken);

// Left/right on the account row:
if let Some(sel) = picker.next(&store, &taken) {
    seat.account = sel.account.map(|a| a.id);
    if let Some(s) = sel.settings { seat.settings = serde_json::from_value(s)?; } // colour, character, ...
}
// A on "Enter link code" / "New account" (or on an account whose name was taken):
if picker.activate() {
    // Draw picker.entry_mut().unwrap().keyboard(): rows of keys, the cursor key highlighted.
}
// While an entry is open, feed it input; Done creates/links and selects the account:
if let Some(sel) = picker.entry_input(&mut store, EntryInput::Move(Dir::Left)) { /* as above */ }
// The player changed their colour:
picker.save_settings(&mut store, &serde_json::to_value(&seat.settings)?)?;
picker.commit(&mut store); // they start playing: most recently used first next time
```

On-screen keyboard bindings (the same in every game and in the warp menu):
d-pad/stick = `Move`, **A** = `Press` (the highlighted key),
**X** = `Backspace`, **B** = `Cancel`, **Y** = `Shift`, **Menu/START** =
`Done`; a real keyboard types with `Char`, Backspace, Enter = `Done`, Esc =
`Cancel`. Names follow the server's rule (3–16 of `A-Z a-z 0-9 _ -`); link codes use the code alphabet (no
`0 O 1 I L`). New accounts work offline and are registered when a server is
reachable; a name that turned out to be taken shows as `name_conflict`, and
**A** on it asks for another one.

**Save data per account** (`core_store::SaveScope`): progress, savegames and
the game's own options live in the primary account's directory —
`HomeAccounts::primary_account(&seats, my_machine)` is seat 1's local
account, else the machine's current player. Call `saves.follow(&home,
&account)` at start and on every seat event; `Some(dir)` means: save to the
old directory, load from `dir`. A switch also makes that account the
machine's current player. See [integration](integration.md#accounts-per-seat).

## Input mode and glyphs

```rust
use warpzone_kit::input::*;

let mut mode = InputModeTracker::new(cfg!(target_os = "android"));
// Feed it every event:
mode.pad_connected(PadFamily::from_sdl_guid(&guid)); // also for pads present at start
mode.pad_input(family);        // a button, a stick beyond its dead zone
mode.key_input();
mode.mouse_moved(dx, dy);      // small jitter is ignored
mode.touch();
// When drawing a hint:
match mode.hints() {
    Hints::Pad(family) => draw_glyph(Glyph::Button(PadButton::South), family),
    Hints::Keys => draw_glyph(Glyph::Key(Key::Enter), ..),
    Hints::None => {} // mouse and touch need no hints
}
```

The rule (warpzone-game.md §4): a connected controller shows controller
glyphs until the player touches keyboard or mouse; afterwards the last used
kind wins.

**Glyphs** are drawn from code — no image files — at
any pixel size into straight-alpha RGBA8:

```rust
let style = GlyphStyle { family: PadFamily::Xbox, pixel_art: false, face: FaceStyle::Colored, pressed: false };
let img = rasterize(&Glyph::Button(PadButton::South), 32, &style); // 32 px tall, img.width wide
upload_texture(img.width, img.height, &img.rgba);

// Or every glyph you need in one texture:
let atlas = AtlasBuilder::new(32, style).add_pad().add_glyph(Glyph::Key(Key::Esc)).build();
let rect = atlas.get(&Glyph::DPad(DPadDir::Up)).unwrap(); // x, y, w, h in atlas.image
```

* Xbox: A green, B red, X blue, Y yellow discs with letters (`FaceStyle::Dark`:
  dark discs with coloured letters); LB/RB bumpers, LT/RT triggers, LS/RS
  sticks (with direction arrows, or "press"), the d-pad with the direction
  highlighted, View, Menu, a house for the home button (no vendor logos).
* PlayStation: Cross, Circle, Square, Triangle symbols; L1/R1, L2/R2, L3/R3,
  Create, Options, touchpad. Nintendo: A/B/X/Y by position (east A, south B),
  L/R, ZL/ZR, −/+.
* Buttons are named **by position** (`South` is A on Xbox, Cross on
  PlayStation, B on Nintendo), so the game binds once and every family
  draws correctly.
* Keycaps with any label (they grow with it), arrow/Enter/Tab/Shift/Backspace
  icons, F-keys; mouse buttons, wheel and movement.
* `pixel_art: true` draws without anti-aliasing (every pixel fully on or
  off, labels from 5×7 / 3×5 bitmap fonts at whole-number scales) for retro
  games. Anti-aliased glyphs switch to the bitmap fonts below ~11 px label
  height, so small hints stay crisp.
* Text names for every glyph (`Glyph::from_name`, `Glyph::name`), used by
  the C API and handy in config files: `south east west north` (or `a b x
  y`), `lb rb lt rt view menu guide touchpad`, `dpad[-up|-down|-left|-right|-updown|-leftright|-all]`,
  `ls`/`rs[-up|…|-all|-press]`, `key:esc|enter|space|tab|backspace|shift|ctrl|alt|up|down|left|right`,
  `key:f1`…`key:f24`, `key:A`, `key:PgUp`, `mouse:left|right|middle|wheel|move`.
* `PadFamily::from_sdl_guid` / `from_name` / `from_vid_pid` tell the family
  of a controller.

## Sync prompts

`SyncFlow` is the flow of warpzone-game.md §5 for one account: fetch while
loading (ask before replacing local progress with newer remote progress),
ask before uploading on quit, offer big savegames after a session. Network
work runs on a background thread; prompts come back as data the game draws.

```rust
use warpzone_kit::sync::*;

let backend = store.sync(&account_id, "my-game")?;       // core_store::CoreSync
let mut flow = SyncFlow::new(Box::new(backend), &account_name);
flow.start_loading();
// every frame of the loading screen:
for e in flow.poll() {
    match e {
        FlowEvent::Prompt(p) => show_prompt(&p),         // p.title, p.text, p.options[i].label/button/key
        FlowEvent::Ready { offline, replaced } => load_progress(),
        FlowEvent::Error(msg) => toast(&msg),
        _ => {}
    }
}
// the player picked an option:
flow.answer(Answer::Yes); // Answer::No, Answer::Always ("always" is stored in the account: every machine)
// on quit: flow.quit(); keep polling until flow.done(), then exit.
// after a session: flow.offer_saves(changed_saves);
// in the load screen: flow.cloud_saves() next to local saves; flow.download_save(name) → FlowEvent::SaveDownloaded
```

Prompt options are bound the same everywhere: **A**/Enter = yes, **B**/Esc
= no, **Y**/`A` key = always. Offline is not an error: the flow continues
with local progress and uploads wait in the journal for the next run (or
the launcher). In local multiplayer, run one flow per seated account whose
progress the game keeps.

## Warp mode, the warp menu, switching games

```rust
use warpzone_kit::warp::*;

// --warpzone-warp, --warpzone-players, --warpzone-handoff (+ --warpzone-join ...),
// and the player's "Start games in warp mode" for a start without arguments.
let launch = WarpLaunch::from_env();
if launch.warp {
    // Players in seat order: launch.players (local account ids); their
    // controllers: launch.device_for_seat(i).
    let stores: Vec<&dyn KvStore> = player_stores.iter().map(|s| s as &dyn KvStore).collect();
    match load_state(&stores, &launch.players) {
        Some(WarpState { save: Some(save), .. }) => resume(save),
        Some(state) => start_new(&state.mode, &state.settings), // same settings as last time
        None => start_new_default(),
    }
}
// Whenever the mode, settings or save change:
save_state(&mut player_stores_mut, &players, &WarpState { mode, settings, save, updated_at: warpzone_kit::unix_now() })?;
```

`from_env` (and `wz_warp_launch_json` in C) also warps when the player
turned on *Start games in warp mode* (`"warp_by_default"` in the common
settings) and the game was started without any `--warpzone-*` argument —
from a desktop icon or its own Steam entry. `WARPZONE_WARP=0` (set by the
launcher for a *Start with menus*) keeps the menus; `from_args` alone never
reads the setting.

The state is stored per **player set** (sorted account ids, hashed) under
the synced key `_wz.warp` of every player's account, so whoever is present
can resume, on any machine.

**The warp menu** (START in warp mode, and by itself on the Players tab
when a controller is plugged in or pulled out) is the same in every game:
four tabs, the chain input → player → figure, every option changed at once.
The behaviour is [warp-menu.md](warp-menu.md); the kit's model of it is
[below](#the-warp-menu). (The older tile menu, `WarpMenu` with (Y) mode, (X)
switch and (B) held, stays for games built against it:
[the older tile menu API](warp-menu.md#the-older-tile-menu-api).)

**Switching games** lists every Warpzone game all current players can play:

```rust
let catalog = catalog::load();                          // <home>/catalog-full.json, else catalog.json (catalog::refresh(&api) updates both)
let here = local_availability(&catalog);                // installed, or data present + a build for this platform (scan kept 60 s, then renewed in the background)
// Online: every guest sends WarpMessage::Playable { games } on WARP_CHANNEL (255), reliable.
let list = switchable_games(&here, &remote_lists, "my-game");
// Picked one:
let players = vec![HandoffPlayer { account: "primary".into(), device: "pad:<guid>#0".into(), seat: 0 }];
switch_to("my-game", &list[0].id, players, room)?;      // hand-off file + start it; then exit
```

The data scan behind `local_availability` takes about a second; it is kept
for a minute and then renewed in the background, and `WarpLaunch::from_env`
(C: `wz_warp_launch_json`) starts it in warp mode (`warp::warm_up()`), so
opening the list does not stall the frame loop (a host that stalls can drop
its guests). Still, call it off the frame loop. Online (any remote list), games whose
descriptor says `warp_online = false` are left out, and guests report only
`playable_online()` games.

`switch_to` writes `<home>/warp/handoff-<ts>.json` and starts the target
(`switch_to_with_inputs` also hands on the answered inputs, see below;
`switch_to_handoff` takes a whole `Handoff`)
through the launcher when there is one (`warpzone-launcher --warp <game>
--handoff <file>`, which installs it first if needed), else directly from
`<home>/games/<id>/current`. Offline that is all.

**On Android** (kit 0.3.62 or later) a game has no catalog cache, cannot see another game's data and
cannot start another app's process, so both halves go through the
launcher:

* *The list.* The launcher passes its games (every one with an Android
  build) as `--warpzone-games=<json>` in `warpzone.args` of every start that
  has arguments (warp, join, hand-off) and as the extra `warpzone.games`
  (the template's activity sets `WARPZONE_GAMES` from it) on every start
  that is not vanilla: `[{"id","name","installed","version"?,"data",
  "features":{"warp","warp_online","local_players","online_players"},
  "local_players"}]`. When it is there, `local_availability` (and with it
  `switchable_games`, `wz_warp_switchable_json`, `wz_warpui_switch_list_json`)
  uses it instead of the catalog and the scan. `data` is true for an
  installed game (it checks its data itself) and for one that needs none.
* *The switch.* `switch_to_handoff` sends the launcher an intent — action
  `gg.warpzone.launcher.WARP`, package `gg.warpzone.launcher`,
  string extra `warpzone.handoff` with the hand-off JSON (`warp::android`);
  when no app has that package, the same intent without one, for a
  launcher built under another application id —
  and returns; the game exits as on the desktop. The launcher installs
  the target if needed and starts it with `--warpzone-warp
  --warpzone-handoff-json=<json>`, which `WarpLaunch::from_args` reads like
  a hand-off file (no file: `handoff_path` stays `None`; `Switched` has no
  `child` on Android). The intent goes out through JNI: call
  `warp::android::set_context(vm, activity)` once at start
  (android-activity / winit: `app.vm_as_ptr()`, `app.activity_as_ptr()`;
  C: `wz_android_set_context`, from SDL `SDL_AndroidGetJNIEnv()` →
  `GetJavaVM` and `SDL_AndroidGetActivity()`). Without it the kit finds the
  VM itself (`JNI_GetCreatedJavaVMs`) and uses the application context. A
  game may also send that intent from its own Java code.
* Seamless switching stays desktop-only; on Android every switch is classic.

**Online, a classic switch cannot carry the room by itself**: a game
started with `HandoffRoom { host: true }` has no way to tell the guests its
room. A may not host B's
room (one process per identity, below), and once the host's A has exited
nothing connects its B to the guests — no Warpzone message, no server
lookup. So every online switch goes through the group (*Seamless
switching*, **Online**, below): the host's own target must start in
standby (`seamless::supports(to)` on the host), its B hosts the room and
reports it with `set_live_room`, and A hands it on as `WarpMessage::Room`.
The switch list must scroll (or page): the catalog holds 20+ games, and a
list cut at its first entries leaves the rest unreachable. Read the catalog
when the list opens, not once at start.
The host's switch list should refuse (or grey out) an online target that
is not seamless on the host. Guests need not be seamless: a guest whose
target is not answers `Ready { seamless: false }` and on `Go` switches the
classic way with `HandoffRoom::join(&live)` — `{ id, host: false, code,
invite }` from the `Room` message (kit 0.3.31 or later; a bare room id gets
nobody into an unlisted room, "no such room"). The
hand-off file carries `room.code` and `room.invite` (both optional, left
out when empty); `WarpLaunch` turns them into `intent.join` (the invite's
room), `intent.secret` and `intent.code`, and a game started directly gets
`--warpzone-join <invite or id> [--warpzone-code <code>]`. An `id` that is
itself an invite link (as older games send it) still works; a game reading the
file itself should prefer `invite`, else join `id` with `code`. A game that is nevertheless started with `host:
true` (an older game's `WarpMessage::Warp`) hosts as for `--warpzone-host`,
**public**, so the guests can at least find it in the room list.
`WarpMessage::Warp { to, room }` (switch now, join `room`) stays understood
for older games, but a room their A created closes with A.

### The hand-over of answered inputs

Whoever asked "Who plays?" hands every answered input on, so the next game
asks only inputs that are new ([warp menu §4](warp-menu.md#game-start-and-hand-over)):

```rust
let launch = WarpLaunch::from_env();            // reads WARPZONE_INPUTS, or the hand-off's `inputs`
for i in &launch.inputs {
    // i.device: "pad:<guid>#0" as the sender saw it; i.key: its key in
    // <home>/controllers.json ("pad:<guid>", "pad:<guid>/<serial>", "keyboard")
    match &i.plays {
        InputPlays::Account { account } => { /* seat it as that account */ }
        InputPlays::Guest => { /* a guest */ }
        InputPlays::Nobody => { /* answered "not playing": do not ask */ }
    }
}
// Warping on: pass them along.
switch_to_with_inputs("my-game", &to, players, room, launch.inputs.clone())?;
// seamless: Outgoing::begin_with_inputs(.., id, inputs); a Handoff filled by
// hand: switch_to_handoff(&handoff). Plain switch_to / Outgoing::begin hand
// on none.
```

From C: `wz_warp_launch_json` has `"inputs"` (and `"party"`);
`wz_warp_switch_with_inputs` / `wz_warp_out_begin_with_inputs` take that
list as their last argument (`NULL` = none) — no need to set
`WARPZONE_INPUTS` in the game's own environment.

JSON (`WARPZONE_INPUTS`, a hand-off's `"inputs"`):
`[{"device": "pad:0300…#0", "key": "pad:0300…", "label": "Wireless Controller", "plays": "account", "account": "a1b2"}, {"device": "pad:0300…#1", "key": "pad:0300…/#1", "plays": "nobody"}, {"device": "keyboard", "key": "keyboard", "plays": "guest"}]`.
Recognise a controller by `key` (the stable identity), not by `device`'s
connection number. The rules: no or one controller → no question; two or
more and all in the list → no question; an input not in the list → only it
is asked; the list is handed on unchanged except for what was answered in
this game. The launcher sends it ([launcher](launcher.md#local-party)).

### Seamless switching

Seamless switching does not stop the game for even a second.
`warp::seamless` runs both games for a moment: the game being left (**A**)
starts the target (**B**) in **standby** and plays on; B starts hidden, loads
the players' last save of B and joins B's room; when B is ready, A tells it to
take over, B shows itself and unpauses, and A hides, saves in the background
and exits. Every client saves and loads its own game locally; nothing extra
goes to the server. Anything going wrong before the take-over (B crashes, is
too slow, a machine cannot load it) aborts the switch and everybody plays on
in A. If A dies while B loads, B takes over once ready.

```rust
use warpzone_kit::warp::seamless::{self, Order, Outgoing, Phase, Progress, Standby};

// Every start of a game that implements standby:
seamless::declare("my-game", env!("CARGO_PKG_VERSION"))?;

// ---- B: started for a seamless switch?
let launch = WarpLaunch::from_env();
if let Some(mut sb) = Standby::from_launch(&launch, "my-game") {
    // Create the window HIDDEN (SDL_WINDOW_HIDDEN), audio muted, no input.
    while sb.previous_save_pending() { sb.report(Phase::WaitingForSave, "", None); sleep(50ms); }
    sb.report(Phase::Loading, "", None);       // load the warp state's save (or a new game)
    sb.report(Phase::Connecting, "", None);    // join launch.intent.join / host the hand-off's room
    sb.ready();                                // paused at the first frame
    loop { match sb.poll() {                   // each frame
        Order::Wait => {}
        Order::TakeOver => break,              // show + raise the window, sound, input, unpause
        Order::Abort(_) => std::process::exit(0), // quietly, without saving
    } }
    sb.active();
    // Keep calling sb.poll(); draw sb.status_line() ("Blob Brawl speichert … · 3 s") while Some.
}

// ---- A: the player picked a game in the switch list
if seamless::supports(&to) {
    let mut out = Outgoing::begin("my-game", &to, players, room, None)?;
    // each frame, playing on:
    match out.poll() {
        Progress::Preparing(_) => draw_corner(out.status_line()), // "Arrow Arena lädt den Spielstand … · 7 s"
        Progress::Ready => out.take_over(),                       // online: group.local_ready() instead
        Progress::Active => { hide_window(); mute(); out.saving(); save_warp_state(); out.done(); exit(0) }
        Progress::Failed(reason) => log::warn!("{reason}"),        // play on
    }
} else {
    switch_to("my-game", &to, players, room)?; // the classic way
}
```

**Online**, B's room has to be hosted by the host's own B: a room closes
with the client that hosted it, and a client belongs to one game, so A cannot
host it for B. The host does `let (group, prepare) = Group::new(to, "",
peers)`, sends `prepare` (`WarpMessage::Prepare`) on channel 255, reliable,
and begins its own `Outgoing` with `HandoffRoom { id: "", host: true }` and
`Some(&group.switch)`. Its B sees `sb.hosts_room()`, hosts a new room and
calls `sb.set_live_room(&LiveRoom { room, code, invite })` with what
`RoomHosted` said; the host's A finds it in `out.room()` (poll it each frame)
and sends `group.send_room(&live)` (`WarpMessage::Room`, with the code and
the invite) to all. Each guest begins its `Outgoing` on `Prepare` with the
host's switch id and `HandoffRoom { id: "", host: false }`, passes `Room` on
with `out.set_live_room(&msg.live_room().unwrap())`, and its B, in
`Phase::Connecting`, joins once `sb.room()` is `Some`: `join(&r.room,
Some(&r.code), r.secret())` (or the invite link through `wz_handle_launch`)
— without the code or the invite nobody gets into an unlisted room ("no
such room"). So every machine loads in parallel and only the joining waits
for the room. (`set_room(id, code)` / `group.set_room(&id)` are the same
without the invite.)

Only ever **one process of a device identity in a room**: A must not host
B's room for B, nor stay in it once B joined. B's host would join as the
same account, and while A's client keeps polling the guests flip between
the two host processes every 15–30 s (lost messages, a session that never
starts). Rooms are a **star**: guests reach only the host, never each
other, so lockstep games relay guest-to-guest traffic through the host.
And a game that closes its room right before exiting (A after `done`) can
simply drop its client (`wz_destroy`): that waits (up to 3 s) until the
server has the room closed, so a host that switches often does not hit "you
host too many rooms already" (three). Each guest
answers `WarpMessage::Ready { switch, seamless:
true }` when its B is ready — or at once with `seamless: false` when
`supports(to)` is false (it switches the classic way on Go). The host feeds
every message to `group.on_message(peer, &msg)`, calls `group.local_ready()`
and `group.peer_left(peer)`; on `GroupEvent::AllReady` it sends `group.go()`
and takes over, every guest takes over on `WarpMessage::Go`. `Abort` from
anyone ends it for all. While waiting, `group.status_line()` says for whom.

**What a game has to do for standby**: start with its window hidden and its
audio silent, read no input, keep its simulation paused after loading (and in
lockstep games not send turns) until `TakeOver`; then show and raise the
window (in the same display mode as A — the common settings), take the
controllers in the hand-off's seat order, unpause. A, once B is active:
hide the window, silence audio, release input, write its save and the warp
state in peace, exit. Both poll at least every 0.5 s (a file not rewritten for
15 s counts as a dead process; 120 s while saving).

B's status file is rewritten by `sb.report(..)` (C:
`wz_warp_standby_report`), `sb.ready()` and `sb.poll()` (a heartbeat, in
every phase) — only when the game calls them. A game whose loading blocks
its loop for more than 15 s (a big map, a slow disk) is taken for dead and
the switch aborted: call `report` (or `poll`) from a second thread every
0.5 s while it loads.

C: `wz_warp_seamless_declare`, `wz_warp_out_*` (A), `wz_warp_standby_*` (B),
`wz_warp_group_*` (host) in `warpzone.h`; a complete program that is both
games: `examples/c/seamless.c`. The exchange is JSON files in
`<home>/warp/live/<switch>/` (`from.json`, `to.json`, `room.json` `{"room":id,"code":code,"invite":link}`, `go`, `abort`), so
anything that can write a file can take part. Desktop only — Android does
not keep a second game process alive in the background.

## Vanilla mode

Vanilla mode runs a game on its Warpzone-enabled engine but makes it look
like the original: no warp UI, no Warpzone integration, no other
enhancements. The launcher's *Vanilla* button and the Steam tool "Warpzone
(vanilla)" start a game with `--warpzone-vanilla` and `WARPZONE_VANILLA=1`. On Android the
argument comes in the `warpzone.args` extra and as the boolean extra
`warpzone.vanilla`: the game's activity puts the arguments in `WARPZONE_ARGS`
(one per line) and `warpzone.vanilla` in `WARPZONE_VANILLA`, as the template's
does, and `vanilla::active()`, `WarpLaunch::from_env` and `wz_vanilla` read
them ([integration](integration.md#android)). The mode is read once per
process: a running game that the launcher starts in the other mode (a new
intent) restarts its process.

```rust
if warpzone_kit::vanilla::active() {
    // The original's menus, screens and rules; nothing Warpzone adds.
}
```

What a game hides in vanilla mode — everything a player of the original
would not recognise:

* the warp UI: no warp start, no warp menu (its button does what it did in
  the original), no *Who plays?*, no game switching;
* Warpzone integration: no account pickers, rooms, ladder, leaderboards,
  achievement toasts, sync prompts, friends, Warpzone logos or texts;
* other enhancements: more players than the original, bots and modes it did
  not have, changed defaults, new options in its menus.

It keeps what cannot be seen as an addition: the engine and rendering, controller support the original had, fixes that do not change the
game. Saves and settings stay the game's own.

`vanilla::requested(args, env)` reads a given argument list;
`WarpLaunch::from_env` has `vanilla` and **never warps in vanilla mode**
(not by default, not with `--warpzone-warp`, not from a hand-off). C:
`wz_vanilla(argc, argv)` and `"vanilla"` in `wz_warp_launch_json`. Declare
`vanilla = true` under `[features]` so the launcher shows the button
([descriptors](descriptors.md)); the Steam tool starts every game that way,
so a game without it simply starts as usual.

## The warp menu

`warpzone_kit::warp_ui` is the whole warp menu as a model
([warp-menu.md](warp-menu.md) is the behaviour, with the prototype). The kit
decides what the menu shows and does on every press; the game draws
`ui.view()` in its own style, feeds input and carries out the events. The
split, row by row, is in [warp-menu.md](warp-menu.md#who-does-what-kit-and-game).

```rust
use warpzone_kit::warp_ui::{Intent, Repeat, WarpUi, UiEvent};
use warpzone_kit::warp_ui::menu::{Setup, Source, Tab};
use warpzone_kit::warp_ui::options::{Applies, Choice, OptionDef, OptionTree, Submenu};
use warpzone_kit::warp_ui::cards::{FigureOption, Place};

// Once: every option of the original's lobby/game menu, in submenus.
let tree = OptionTree::new(vec![
    OptionDef::new("mode", "Mode", vec![Choice::new("versus", "Versus"), Choice::new("coop", "Co-op")], "versus").into(),
    OptionDef::new("wins", "Wins", (3..=10).map(|n| Choice::new(n.to_string(), n.to_string())).collect(), "5")
        .when("mode", &["versus"]).per_player().into(),              // hidden in co-op, own value per figure possible
    OptionDef::new("tower", "Tower", towers, "sacred").map().into(), // waits 1.2 s, autosave, carry over
    Submenu::new("mods", "Mods", mod_submenus).into(),
]).with_summary(&["mode", "wins"]);
let mut ui = WarpUi::new(Setup {
    game: "my-game".into(), tree,
    figure_options: vec![
        FigureOption { id: "archer".into(), label: "Archer".into(), values: archers, place: Place::Main, unique: false },
        FigureOption { id: "colour".into(), label: "Colour".into(), values: colours, place: Place::Look, unique: true },
    ],
    ai_levels: vec!["Easy".into(), "Normal".into(), "Hard".into()],
    main_account_holds: vec!["Quest progress".into(), "Best times".into()],
    machine: my_machine,
});

// Whenever they change: the seats, every input of every device of the
// round (online: each device sends its own), names and header values of the
// figures, the saves, the switch list.
ui.set_seats(&seats);
ui.set_inputs(inputs);           // roster::Input per keyboard, touch, pad (stable key, device, player, …)
ui.set_figures(figures);         // seat → FigureInfo { name: "Green", stats: ["3 wins"] }
ui.set_saves(saves.list().to_vec());
ui.set_switch(switch_list(&here, &machines, "my-game", &recent), 4);

// START in the game (or a controller plugged in/out: Some(Tab::Players)):
ui.open(Some(player), None);
// Every press, with the controller that made it; held directions repeat:
let i = repeat.press(Intent::from_pad(button).unwrap());
ui.input(&controller_key, i, Source::Pad);
for i in repeat.tick(frame_ms) { ui.input(&controller_key, i, Source::Pad); }
ui.tick(frame_ms);
// Clicks and taps: ui.click(row, cell), ui.click_step(row, forward),
// ui.click_tab(tab), ui.click_footer(f), ui.click_choice(Some(i)); typed text: ui.type_text(s).

for e in ui.drain_events() {
    match e {
        UiEvent::Seat(cmd) => net.send_seat_command(cmd),        // applied at the same frame everywhere
        UiEvent::Option(change) => { net.send_option(&change); } // apply at once, then ui.options.apply(&change)
        UiEvent::Figure { seat, id, value } => net.send_figure(seat, id, value), // own figure: also into the account
        UiEvent::Autosave(reason) => save_now(reason),          // always before what follows
        UiEvent::MapChange { value, .. } => carry_over_to(value), // buildings, units, money, upgrades / wins
        UiEvent::Warp { game } => switch_to_game(&game),
        UiEvent::Load { save } => load(save),
        UiEvent::Resume => hide_menu(),
        UiEvent::Restart | UiEvent::MainMenu | UiEvent::Quit => { /* … */ }
        UiEvent::Action(a) => roster_action(a),                  // assign input, new account, give figure, invite, main account
        _ => {}
    }
}
draw(&ui.view()); // tabs, rows (cells with label/detail/focus/dashed), footer, dialog, list, keyboard, cards, remap, toast
```

* **Pause** uses the seat model: opening sends `SeatCommand::Pause`,
  Resume sends `CloseMenu { player }` — the game runs on only when every
  open menu is closed. A controller plugged in or pulled out anywhere sends
  `DevicesChanged { machine }`; that machine opens its menu on the Players
  tab. `warp::pause_text` writes "Paused by …" for the other devices.
* **Seats** have what the menu needs: `TakeAlso` (one player on several
  figures), `LetGo` (give up one), each seat's `when_idle` (stand still / AI
  takes over; seats added as AI go back to the AI), `ai` strength `Shared`
  ("AI · like all", `SetAiShared`, `SetAiAll`) or `Own`, `AddSharedAi`,
  `ai_count_commands(n)` and `seats_of(player)`. Older snapshots load
  unchanged.
* **Options** ([`warp_ui::options`](../crates/kit/src/warp_ui/options.rs)):
  `Values` keeps hidden values; `Overrides` are explicit per-figure values
  ("like the game" until set; saved with the match, not the account);
  `Effective::Game` means the game's special rules (an AI bonus) still apply.
  `OptionState` is what a save holds.
* **Figure cards** ([`warp_ui::cards`](../crates/kit/src/warp_ui/cards.rs)):
  one cursor per controller of this machine; `fit_grid(n, w, h, 0.5)` gives
  the columns and rows (6 at 1280×720: 6×1, 12: 6×2). Redraw only the card a
  press changed.
* **Controllers** ([`warpzone_core::controllers`](../crates/core/src/controllers.rs)):
  `<home>/controllers.json` keeps input → account by a stable key
  (`ControllerKey::pad(guid, serial)`: SDL GUID plus serial or Bluetooth
  address; Android `InputDevice.getDescriptor()`), and each controller's
  remapping, for every game and the launcher of the device. Look an input up
  when it appears; `UiEvent::Action(Action::AssignInput { machine, .. })`
  is stored by that machine; `UiEvent::Remapped` by this one.
* **Who plays? as one big controller**
  ([`warp_ui::who_plays`](../crates/kit/src/warp_ui/who_plays.rs);
  [warp-menu.md](warp-menu.md#who-plays-as-one-big-controller)):
  `WhoPlays::open(inputs, ask, accounts)` with this device's inputs (the
  holder or remembered assignment as `current`, pre-selected) and accounts in
  the order they came; `press(input, WpButton)` for every press of every
  local input (`stick_button` turns stick positions into the four direction
  buttons), `tick(ms)` for the 3 s auto-close (`set_auto_close_ms` sets another
  wait; 0 closes at the next `tick`, as the launcher does). `account_on(button)` /
  `ACCOUNT_BUTTONS` (A B X Y, D-pad, left and right stick in four directions,
  LB RB LT RT, L3 R3), `chosen_by`, `state`, `view` (pad or list), `list`,
  `cursor`, `typing` and `countdown` are what the game draws; `position`,
  `spread_labels` and `fit_list` give the drawing's button places, the
  names' heights and the never-scrolling list (`set_columns`). The game acts
  on `WpEvent`: `NewAccount` (create it, then `add_account` + `choose`),
  `LinkCode` (check it, the same), `Remap`, `Notice` (toast) and `Started`
  (seat the picks; `None` = does not play; store them in
  `controllers.json`). The launcher uses the same model.
  **From C**: `wz_whoplays_new(inputs, ask, accounts)`, `_press(input, "a")`
  (buttons by snake_case name, `"d_up"`, `"l_left"`, `"start"`, `"view"`),
  `_tick`, `_start`, `_choose`, `_add_account`, `_set_columns`,
  `_type_text` / `_backspace` / `_type_done`, `_view_json` (everything to
  draw, including each button's place, glyph and account, the keyboard and
  the list), `_next_event` (`WpEvent` as JSON) and the helpers
  `_fit_list`, `_stick_button`, `_spread_labels`; see `include/warpzone.h`.
* **Saves** ([`warp_ui::saves`](../crates/kit/src/warp_ui/saves.rs)):
  `SaveIndex::open(dir)` in the main account's save directory; `add` with an
  `AutoReason` for automatic saves keeps the 5 newest of them;
  `latest_of_set(player_set)` is what a warp back loads; `summary(mode,
  humans, ai, round)` is the automatic name.
* **Switch list** ([`warp_ui::switch`](../crates/kit/src/warp_ui/switch.rs)):
  `switch_list(here, machines, current, recent)` from `local_availability`
  and every remote device's `Playable` list, with `Unfit` reasons; it uses
  `local_players` / `online_players` from each game's `[features]`.
  `record_played` / `recent_games` keep "played last with exactly you" in the
  synced `_wz.warp-recent`.
* **Main account** ([`warp_ui::main_account`](../crates/kit/src/warp_ui/main_account.rs)):
  `after_warp`, `copy_progress` (backs the target up first) and `restore`.
  On `Action::AskMain` the game answers `ui.show_main_switch(player, rows,
  has_progress)` with both accounts' state.
* **Online** ([`warp_ui::net`](../crates/kit/src/warp_ui/net.rs)): on
  `WARP_CHANNEL`, every device sends `UiMessage::UiInputs` (all its inputs:
  every device's Players tab shows every input of the round), `UiAssign`
  (reassigning another device's input — that device stores it) and
  `UiEditing` (the figure cards' "🌐 Kim sets up on Kim's phone",
  `ui.set_remote_editing`). Seat commands and option changes go through the
  game's own input channel.
* **Text**: every label comes from the kit's catalogs (`wz-ui-*`, six
  languages); option, value and figure names are the game's.

C: the "warp menu" section of `warpzone.h` — `wz_warpui_new(setup_json)`,
`wz_warpui_set_json`, `wz_warpui_input`, `wz_warpui_click`, `wz_warpui_tick`,
`wz_warpui_view_json`, `wz_warpui_next_event`; `wz_warp_saves_*`,
`wz_warpui_switch_list_json`, `wz_controller_*`. The JSON is the Rust types
above, serialised.

## Common settings

```rust
let s = warpzone_kit::settings::common(); // <home>/settings.json or $WARPZONE_SETTINGS; defaults when missing
match s.display { DisplayMode::Borderless => .., DisplayMode::Fullscreen => .., DisplayMode::Windowed => .. }
let size = match s.resolution { Resolution::Desktop => desktop_size(), Resolution::Size(w, h) => (w, h) };
music.set_volume(s.volume.music_gain());     // master × music through the perceptual curve
effects.set_volume(s.volume.effects_gain());
```

Volumes are perceptual (0..1): amplitude = `settings::gain(v)` = v², so a
slider position sounds the same in every game. Default: borderless window
at desktop resolution, volumes 1.0 / 0.8 / 1.0. A game may offer its own
overrides; "use the Warpzone settings" stays the default when the launcher
started or installed the game. Started on its own, a game uses its own settings
(2026-12-27). On Android there
is no file to read: the launcher passes the JSON as the intent extra
`warpzone.settings` (0.3.40+, [integration](integration.md#android)); parse it with
`CommonSettings::from_json`.

## Bots: ratings, ladders, headless training

```rust
use warpzone_kit::bots::*;

struct Match { assets: Assets }               // one per worker thread, reused
impl HeadlessMatch for Match {
    fn run(&mut self, spec: &MatchSpec) -> MatchOutcome {
        // No window, no audio, no frame pacing: as fast as the CPU goes.
        let mut sim = Sim::new(&self.assets, &spec.scenario, spec.seed);
        for (seat, bot) in spec.bots.iter().enumerate() { sim.set_bot(seat, bot); }
        while !sim.over() { sim.step(); }
        MatchOutcome { ranks: sim.placings(), frames: sim.frame(), ..Default::default() }
    }
}

let registry = BotRegistry::load("bots/registry.json".as_ref())?;
let mut book = RatingBook::load("bots/ratings.json".as_ref())?;
let plan = SelfPlay { base_seed: 42, seats: 4, scenarios: all_modes_maps_items(), teams: None };
let report = plan.train(&mut book, &registry.ids(), 0..50, 256, 0 /* all cores */, |_| Match { assets: Assets::load() });
println!("{} matches, {:.0} frames/s", report.matches, report.frames_per_second());
book.save("bots/ratings.json".as_ref())?;
let ladder = Ladder::build(&registry, &book, &LEVEL_NAMES[..5]); // Beginner .. Hard: Control::Ai { level }
```

* Ratings are OpenSkill (Weng–Lin, Plackett–Luce): any number of teams and
  players per team, ties; `Rating::ordinal()` (μ − 3σ) sorts,
  `Rating::display()` shows an Elo-like number.
* Every match has its own seed (`seed_for(base, index)`), results come back
  in schedule order and ratings are updated in that order: **a training run
  is reproducible from its base seed, whatever the thread count**.
* `SelfPlay::schedule` gives seat 0 to the least-played bots (new bots get
  rated quickly), fills the other seats with close ratings, and cycles the
  scenarios so every mode/map/item set is covered.
* `bots/registry.json`: `{ "bots": [ { "id": "aggro-3", "name": "Aggressive", "params": {...}, "parent": "aggro-2" } ] }`;
  `hidden` bots are rated but not offered to players.

## Achievements

Every local player earns on their own account, offline too. Ids come from the
game's [`[[achievements]]`](descriptors.md#achievements); names, descriptions
and icons are the game's own. Nothing here downloads anything or looks at the
original game's files.

```rust
use warpzone_kit::achievements::Achievements;

let achievements = Achievements::open("my-game");  // keep one for the session
// Everybody on seat 2 who plays on this machine (several in archon mode):
achievements.unlock_seat(&seats, 2, local.machine, "first-win")?;
// Or one seat's account, as `Player::account` has it. `true` the first time here:
if achievements.unlock(&account, "first-win")? { show_toast("first-win"); }
// scope = "group": the players of seats 1 and 3, who took part together:
achievements.unlock_seats(&seats, &[1, 3], local.machine, "double-team")?;
// scope = "game": everybody on a seat (spectators not):
achievements.unlock_game(&seats, local.machine, "all-flags")?;
```

The three match the descriptor's [`scope`](descriptors.md#achievements). In an
online game every machine runs the same simulation and sees the same moment,
so every machine makes the same call and each one unlocks for its own players:
nobody unlocks for anybody else's account.

An unlock goes into the account's journal at once
(`<home>/accounts/<id>/achievements/<game>/journal.json`) and out in the
background whenever a server answers, keeping the time it was earned. What does
not get out waits for the next run or for the launcher
(`warpzone_core::sync::flush_all` sends these journals too). Guests earn nothing,
and other machines' players earn on their own machine.

The server refuses ids its descriptor does not list; the entry stays and is
tried again a day later. Reports are not proof of anything, and nothing ranked
may depend on them.

Unlock from game logic, not from inside the simulation: it reads the clock and
writes a file. A replay viewer or a spectator's copy runs the same simulation,
and watching must earn nothing: call `achievements.set_muted(true)` for those.

An achievement with a [`goal`](descriptors.md#achievements) (0.3.92) takes
progress instead: `achievements.progress(&account, "wins-100", wins, 100)?`
(or `progress_seat`) keeps the highest value in the journal, sends it to
servers with `achievement_progress`, and unlocks at once when the value
reaches the goal you pass (pass 0 to only record it; the server unlocks at
the goal as well). `progress_of` reads what this machine knows. Report the
same count to every level of a `series`.

## Replays

A replay is a `.wzreplay` file: the game's inputs, keyframes of its state,
checksums, and the stats and timeline the game declares. A game may give the
files an ending of its own ([below](#the-games-own-ending)). The format is in
[`crates/kit/src/replay.rs`](../crates/kit/src/replay.rs). A game implements
`ReplayGame` on its deterministic simulation (the same inputs give the same
state on every machine and platform):

```rust
use warpzone_kit::replay::*;

impl ReplayGame for Sim {
    fn snapshot(&self) -> Vec<u8> { encode(self) }
    fn restore(&mut self, state: &[u8]) -> warpzone_kit::Result<()> { *self = decode(state)?; Ok(()) }
    fn step(&mut self, tick: u64, inputs: &[SeatInput<'_>]) { self.advance(tick, inputs) }
    fn checksum(&self) -> u64 { self.hash() }
}
```

Tick `t` is the state after `t` steps. Inputs of tick `t` take it to `t + 1`.

**Assets by ID.** A keyframe is the game's own state, and replays are
shared. State refers to the game's assets (sprites, sounds, level data, text)
by **ID** and never embeds them, which keeps replays small; loading a
keyframe finds the assets by ID in the viewer's own game data.

**Keep names out of it.** The server cannot look inside chunks, and account
deletion relies on names being in the header and nowhere else. So inputs and
state refer to players by seat and never hold a name, an account or text a
player wrote; leave names out of `checksum` as well, because replays do not have
them. The kit does its part: `seat_command` and keyframes drop names and accounts
(`SeatCommand::anonymised`, `SeatState::anonymised`), and `record_event` refuses
anything but numbers, booleans and short ids. If your own bytes hold a participant's
name, `writer.leaked_name()` says so: assert on it in your tests.

### Recording

```rust
let (seat_list, participants) = seats_for_header(seats.state(), |p| server_id_of(p));
let header = ReplayHeader {
    game: "my-game".into(),
    game_version: env!("CARGO_PKG_VERSION").into(),
    rules: Some(RULES.into()),         // the rules number being played, as in wz_set_rules
    build: BUILD_ID.into(),            // the same on every platform of a release
    data_hash: Some(data_hash),        // of the player's original data, if the game has any
    seed,
    tick_rate: 60,
    started: warpzone_kit::unix_now(),
    seats: seat_list,
    participants,                      // names live here, and only here
    stats: stats_schema(&["income", "army", "apm"]),
    ..Default::default()
};
let path = new_local_file(&header);    // <home>/replays/<game>/<started>.<extension()>
let mut writer = ReplayWriter::create(&path, header, ReplayOptions::default(), &sim, Some(seats.state()))?;

// Every tick:
writer.input(seat, &input_bytes)?;     // for each seat that has one
writer.seat_command(&command)?;        // every SeatCommand you apply at this tick
writer.record_stat("income", 512.0)?;  // a declared key
writer.record_event("kill", &serde_json::json!({ "seat": 2, "unit": "unit.archer" }))?;
sim.step(tick, &inputs);
writer.end_tick(&sim, Some(seats.state()))?;

let finished = writer.finish()?;       // finished.duration_ticks goes with an upload
```

A keyframe comes every 30 s of game time, a checksum and a flush every second
(`ReplayOptions`). Each chunk is written whole and flushed, so a crash loses at
most the last chunk, and a file cut off anywhere reads up to its last whole chunk
(`ReplayReader::truncated`). Stats and events are for the viewer's charts and
timeline: `ReplayReader::stats`, `ReplayReader::events`. Their names and units
come from the game's catalogs, by key.

For a ranked game, set `ranked` and `match_id`. A server takes that only for a
finished ladder match its uploader played in, so upload after reporting the result.

### Watching

```rust
let mut player = ReplayPlayer::new(ReplayReader::open(&path)?)?;
player.start(&mut sim)?;               // the first keyframe
while player.step(&mut sim)? { draw(&sim); }
player.seek(&mut sim, tick)?;          // the nearest earlier keyframe, then forward
if let Some(d) = player.first_desync() { warn_viewer(d.tick); }
```

Every step is compared with the recorded checksums. A difference does not stop
the replay: `desyncs` says from which tick the picture cannot be trusted, usually
a different build. `header().rules` (or, without it, `header().build`) and
`header().data_hash` say what the replay needs, and the launcher [starts a build
with those rules, or that exact build](integration.md#replays).

The launcher starts a game with `--warpzone-replay <file>`, or `--warpzone-resume
<file> --warpzone-tick <n>`:

```rust
match ReplayLaunch::from_env() {
    Some(ReplayLaunch::Watch { file }) => open_viewer(&file),
    Some(ReplayLaunch::Resume { file, tick }) => open_seat_screen(&file, tick),
    None => {}
}
```

### Playing on from a replay

`resume` goes to a tick, gives the seats to anybody and starts a new replay that
links to this one. It returns the state, the seats and the writer:

```rust
let assignments = vec![
    SeatAssignment { seat: 0, to: Assignee::Players(vec![ResumePlayer {
        machine: 0, slot: 0, account: Some("primary".into()), server_account: Some(17), name: "Ada".into(),
    }]) },
    SeatAssignment { seat: 1, to: Assignee::Bot { level: 3 } },
];
let file = std::fs::File::create(new_local_file(player.header()))?;
let resumed = player.resume(&mut sim, tick, &assignments, file, ResumeOptions::default())?;
let mut seats = Seats::from_state(resumed.seats);   // `sim` is at `tick`
let mut writer = resumed.writer;                    // goes on like any game
```

A seat without an assignment goes idle if players had it and keeps its bot if it
had one; several players on a seat is archon mode. The players of the recording
are gone: replays have no names to bring them back with. The new file stands on
its own, and is not ranked, whatever the old one was. `parent` holds the replay's
id on the server (`ResumeOptions::parent`), or else the old file's SHA-256.


### The game's own ending

Files are known by their first bytes (`WZREPLAY`), never by their name, so a
game may name its recordings after itself (0.3.100;
[file endings](warpzone-game.md#file-endings)):

```rust
warpzone_kit::replay::set_extension("wuselreplay")?;   // once, at start
let path = new_local_file(&header);   // <home>/replays/<game>/<started>.wuselreplay
let files = local_files(&game_id);    // .wuselreplay and .wzreplay, newest first
```

Without it the ending is `wzreplay` (`replay::EXTENSION`). Reading lists both
endings, so files from before stay in the list. Name the same ending in the
descriptor (`[replays] extension = "wuselreplay"`, [descriptors](descriptors.md#replays)):
the launcher lists the files by it, and the server names downloads with it.
`warpzone_protocol::replay::is_replay_file(path)` tells a recording from any
other file. C games choose the path themselves (`wz_replay_writer_create`).

## Spectators

Spectators get the replay as it is written, some time behind, and simulate it.
So spectating needs the same determinism as replays; a game that does not have
it marks `spectators = false`.

```rust
use warpzone_kit::spectate::*;

// Host: `ReplayOptions { stream: true, .. }`, and a feed next to the writer.
let mut feed = SpectatorFeed::new(writer.header(), room.spectator_delay_s);
// Every frame:
while let Some(e) = client.next_event() {
    feed.on_event(&e);                          // SpectatorJoined, SpectatorLeft
    if let Event::RoomUpdated(r) = &e { feed.set_delay_s(r.spectator_delay_s); }
    // ...
}
feed.push(writer.take_stream());
feed.pump(writer.tick(), &mut client);

// Spectator: `client.join_spectator(room, None, None)`, then every frame:
if let Event::PeerData { channel: SPECTATOR_CHANNEL, data, .. } = &e { rx.receive(data)?; }
rx.advance(&mut sim, ticks_this_frame)?;        // loads the keyframe, then simulates
```

* The stream is the bytes of a `.wzreplay` file: one keyframe, then inputs and
  checksums, reliable, on peer channel 254, direct or relayed like all peer
  traffic. Nobody's name is in it.
* **The delay is in game time.** A chunk goes out when the game is
  `spectator_delay_s` past the last tick in it, and a late joiner starts from a
  keyframe that old, not the newest one. A paused game holds the stream back too.
  A ranked header keeps at least 120 s whatever the room says. The server only
  publishes the delay: the stream is the host's, so a modified host is not held to
  it.
* **Players are not affected.** The feed reads what the writer gives it and never
  touches the simulation. It stays within 128 KiB per second of game time for all
  spectators together (`set_bytes_per_second`), and sends a spectator nothing more
  while 128 messages wait for it, so a slow one only falls behind. One 8 MiB behind
  skips to a newer keyframe.
* Spectators are apart from players in `Client`: `peers()` and `broadcast` leave
  them out, or they would see the game live, and whatever they send is dropped.
  They come with `Event::SpectatorJoined`, not `PeerJoined`.
* A game whose watchers need a two-way connection (in Horizon, which plays
  Minecraft: Java Edition files, a spectator logs in and sends its camera
  through a tunnel) opts in on the host with
  `Client::accept_spectator_data(&[channels])` (C: `wz_accept_spectator_data`):
  spectators' data on those channels arrives as `Event::PeerData`, and
  `Client::is_spectator(peer)` tells it apart from a player's. Every other
  channel stays dropped, and they stay out of `peers()` and `broadcast`. The
  game itself then keeps such a watcher a watcher (e.g. spectator gamemode for
  every peer in `spectators()`). Since 0.3.66.
* A room opens up with `HostOptions::spectators` or later with
  `Client::set_spectators`, which is the only way for a ladder room.

Mute achievements on a spectator's machine, as for a replay.

## Languages

`warpzone_kit::i18n` is on [Project Fluent](https://projectfluent.org/). The
language comes from the launcher's common setting (`language` in
[`settings.json`](#common-settings)), then the system, then English: the first
with a catalog. A key that language lacks comes from English, one key at a time,
so a half-translated catalog works.

The kit embeds catalogs for all it draws or labels (warp menu, seat tiles, pause
screen, account picker, sync prompts, default bot levels) in `en`, `de`, `fr`,
`es`, `zh-Hans` and `ru`, under keys starting with `wz-`. `Binding::text`,
`TileInput::text`, `TileControl::text`, `SeatTile::text`, `PlayerTile::status`,
`pause_text` and `bots::level_text` give them in the player's language; prompts and
the picker do so by themselves.

```rust
use warpzone_kit::i18n::{self, Arg};

i18n::add_catalog_dir("i18n".as_ref())?;        // the game's own: i18n/en.ftl, i18n/de.ftl, ...
let start = i18n::text("start-game");
let score = i18n::format("score-line", &[("player", Arg::from(name)), ("points", Arg::from(12))]);
```

A game's catalog may bring new languages and may reword `wz-` keys. Bidi isolation
marks are off, because game fonts draw them as boxes. Catalogs are ordinary
[`crates/kit/i18n/*.ftl`](../crates/kit/i18n) files and anybody may correct them; a
test keeps the six at the same keys and placeholders.

The catalogs cover the texts the kit and the game add; text from the game's
data files comes in whatever languages those files have. Check that your layout survives German's long words and that your font has Cyrillic and
Chinese.

## C API

`libwarpzone` has the parts C games need, in the "warpzone-kit" section of
[`warpzone.h`](../crates/capi/include/warpzone.h): glyphs by name
(`wz_glyph_render`, `wz_glyph_atlas_*`), the input-mode tracker
(`wz_input_*`), common settings (`wz_settings_json`, `wz_volume_gain`), warp
launch arguments, switching and the menu bindings (`wz_warp_*`), vanilla
mode (`wz_vanilla`), and the
seat model as an opaque handle (`wz_seats_*`, commands and events as JSON).
[`examples/c/kit.c`](../examples/c/kit.c) uses each of them. Achievements,
friends, replays, spectators and languages are there too
([integration guide](integration.md#friends-and-presence)): `wz_achievement*`,
`wz_friends_*`, `wz_replay_*`, `wz_spectator_*` and `wz_i18n_*`. A game is a
`wz_replay_game` of callbacks, called on the game's thread from inside those
functions only.

## Files

| Path | Written by | What |
|---|---|---|
| `<home>/settings.json` | launcher | common settings ([above](#common-settings)) |
| `<home>/catalog-full.json` | launcher, `warp::catalog::store`/`refresh` | the server's `/api/v1/games` as it came, for switching games offline; keys this kit does not know are ignored |
| `<home>/catalog.json` | the same | that catalog with only the keys every kit before 0.3.5 knows: their descriptor types refuse unknown keys |
| `<home>/launcher.path` | launcher | its executable, so games can switch through it (`WARPZONE_LAUNCHER` in a game's environment wins) |
| `<home>/warp/handoff-<ts>.json` | `warp::switch_to` | players, devices, seats and room for the next game; older than a day: deleted |
| `<home>/accounts/…` | warpzone-core | accounts, player settings, sync caches |
| `<home>/accounts/<id>/achievements/<game>/journal.json` | `achievements` | what the account earned here, and what is not on the server yet |
| `<home>/replays/<game>/*.wzreplay` (or the game's own ending) | `replay` | replays on this machine (`replay::local_files`); their headers hold the names of who played |
