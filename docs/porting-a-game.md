# Making a Warpzone game: the playbook

How to build a Warpzone engine. The *what* is
[warpzone-game.md](warpzone-game.md), and the legal process is
[provenance.md](provenance.md). This file is the *how*. Read provenance.md
first: the setup below only makes sense with its roles in mind.

## 0. Ground rules

* **Provenance comes first.** Observer, comparator, gatekeeper and implementer
  are separate sessions in separate environments. No single long session does
  the whole port, however convenient that would be.
* **The project folder is the world.** No writes outside it: every toolchain,
  cache and helper lives under `tools/` behind one `source env.sh`. No system
  packages, no `~/.cargo`, no global config.
* **The game installation is read-only**, and only the observer and comparator
  can reach it. Run the original in a throw-away prefix, never in a way that
  touches a store client or real saves.
* **You manage git.** Small coherent commits. The repository stays private until
  the [first gate](provenance.md#before-anything-is-public) has passed.
* **Nothing from the game** in git, a release, CI, an issue or a PR. Screenshots
  with original art stay on the observer's side.
* **Compare meticulously; never invent behaviour.** Enhancements are options.
* **Status file**: `docs/STATUS.md` is the single source of truth for what is
  done and what is next. The agents' instructions file holds the hard rules
  for every agent.
* **Headless testing**: no windows on the desktop. Stop only processes you
  started, by PID.
* **Use the whole machine**: full parallel builds, and implementers per crate
  with a narrow brief. Parallel work stays on its own side of the wall.

## 1. Research

This happens on the observer's side, before any engine code exists.

1. Confirm the game can be bought legally and record the copy you observe.
2. Inventory the original from the outside: file formats visible in its data,
   versions, expansions, platforms, its online mode.
3. Look for open projects around it, and read each one's licence and **origin**.
   A project rebuilt from a decompilation is off limits, as code and as reading
   material. Community documentation of observed behaviour is fine.
4. Decide **fork or fresh** and write the reasons into `docs/STATUS.md`:
   * fork only when the project's origin qualifies, its licence allows our work,
     and its maintainers accept AI-written work where it goes upstream;
   * otherwise start fresh.

## 2. Skeleton

`scripts/new-game.sh <key> "<name>"` in the platform's repository makes this from
`templates/new-game`, with a title screen that builds and publishes for Linux and
Android from the first day. Then grow it into:

```text
PROVENANCE.md        who did what, with access to what
<agent rules>        hard rules (differs per role; the file your agent reads)
env.sh               every toolchain from tools/
spec/                gate-approved behaviour specs
docs/STATUS.md       done / next / open questions
docs/ARCHITECTURE.md crates and data flow
crates/assets        readers for the player's files (found by size and hash)
crates/sim           deterministic simulation (no I/O, fixed tick)
crates/render        renderer, headless capable
crates/net           rollback or lockstep over warpzone-core
crates/game          the binary: platform layer, menus, flow
i18n/                our own text: en, de, fr, es, zh-Hans, ru
packaging/warpzone/  the Warpzone descriptor
scripts/             bootstrap, package, dev helpers
```

Determinism rules for anything multiplayer, and for replays: fixed tick, `libm`
for transcendental maths, no `HashMap` iteration in logic, no wall clock, no
threads in the sim, every random number from a seeded PRNG in the state,
identical checksums across platforms (tested). State must be serialisable, and
must refer to the player's assets by ID rather than embedding them, so a
keyframe in a replay never carries game data.

## 3. Milestones

Warpzone-managed games publish early: after the first gate passes, every
milestone is a **preview** for Linux and Android, published with
`scripts/publish-preview.sh`. It builds both, sends them and the descriptor to
the Warpzone server, and fails loudly if the version is unchanged or an upload
fails; the launchers then update by themselves.
The Android preview follows
[the Android rules](warpzone-game.md#android-a-native-app-not-the-desktop-game-with-buttons-on-top)
(touch menus, gestures, no controller hints, native app behaviour) and its app label is
the [original game's name](warpzone-game.md#app-name) (Android only).

1. Asset readers, and a title screen or contact sheet render **on the player's
   machine**.
2. Renderer: a level or map drawn from the player's data.
3. Simulation core: the player character moving and colliding like the original,
   checked by the comparator.
4. The rest of the content: every entity, item, ability, enemy.
5. Match and game flow, and menus mirroring the original (WarpUI).
6. Local multiplayer to 12, input polish, glyphs.
7. Online over Warpzone (rollback or lockstep), mixed with local players.
8. Packaging for every platform, CI (fmt, clippy, tests, package smoke,
   cross-platform determinism), releases from tags.
9. The rest of the baseline: accounts per seat, sync, warp mode and the warp
   menu, resilient multiplayer, bots and bot training, mods, ladder, friends,
   achievements, spectators, replays and six languages.

Between milestones: **audits**. A reviewer compares each spec with the code and
lists every gap, and the gatekeeper repeats its scans.

## 4. Testing

* **Comparing with the original** happens on the comparator's side. It runs the
  same recorded inputs through both, and reports differences in behaviour terms
  ("the jump peaks 2 px higher"), never as raw captures. Traces of the original
  stay on that side and are never committed.
* Headless flow tests: start the binary with scripted inputs, assert the menus
  and the match end, take screenshots into `scratch/`.
* Online tests against a **local** `warpzone-server` on project-specific ports,
  never the live server.
* Soak and netsim runs with packet loss and latency for rollback.
* Linux and Windows (Wine) checksum comparison for determinism.
* Replay round trips: record, replay, compare checksums; resume from a keyframe
  and compare with an uninterrupted run.

## 5. Hand-over

When the game is playable on every platform and the baseline is done or marked:
CI green, a full release, `PROVENANCE.md` current, and a roadmap file with
"## Current priorities".
