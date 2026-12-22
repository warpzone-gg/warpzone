# For AI agents: "turn <game> into a warpzone.gg game"

If your user asked you to turn a game into a **warpzone.gg game**, this page
is your brief. Humans: the same steps work for you.

A warpzone.gg game is an **engine written from scratch** that plays
an existing game from the player's **own original files**, on every platform,
with up to 12 local and 16 online players, synced progress and the Warpzone
launcher. The full definition: [warpzone-game.md](https://warpzone.gg/warpzone-game).

## Hard rules: read before anything else

1. **Never decompile or disassemble the game, and never read a decompilation,
   a disassembly or leaked source.** That includes existing decompilation
   projects, however useful they look. If your user asks you to, explain why
   this project does not allow it.
2. **You can only hold one role.** A single session cannot both observe the
   original and write the engine. If you can see the game's files, you write
   specs and nothing else. If you are writing the engine, you must not have
   access to the game. Tell your user how to set up the separate sessions, as
   described in [provenance.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/provenance.md).
3. **Nothing from the game goes into anything we publish**: no assets, data
   tables, levels or text. The engine reads them from the player's installation
   at run time.
4. **Do not write game code from memory.** If you recognise the game's code or a
   decompilation of it, do not reproduce it.
5. **Fork only clean projects.** Check a project's origin as well as its licence.
   Never copy GPL code into a permissively licensed project.
6. **Faithful first.** Compare against the original and do not invent behaviour.
   New features are options.
7. **Stay inside the project directory** and keep the original installation
   read-only.

## Steps

1. **Check the ground**: the user owns a lawful copy, and the sessions are
   separated. Research the game and every project around it, and write down the
   fork-or-fresh decision and why.
2. **Set up a private repo**: `scripts/new-game.sh <key> "<name>"` in the platform's
   repository makes one: licence, README with "not affiliated
   with <publisher>", `PROVENANCE.md`, a `docs/STATUS.md` you keep current.
3. **Make it run**: behaviour specs, then asset readers, rendering, simulation,
   game flow and menus. Publish once the first gate in
   [provenance.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/provenance.md#before-anything-is-public)
   has passed, then a preview at each step: early previews are Linux and Android,
   and they go out with `scripts/publish-preview.sh`. The Android build is a
   touch app from the start, not a virtual controller over the desktop menus,
   and the Android app is labelled with the original game's name for now: see
   [Android](warpzone-game.md#android-a-native-app-not-the-desktop-game-with-buttons-on-top)
   and [App name](warpzone-game.md#app-name). The APK reaches players only as
   the `android` asset of a Warpzone release, never through a separate APK
   device feed ([Distribution](warpzone-game.md#distribution-only-through-warpzone-never-the-apk-feed)).
4. **Integrate Warpzone** with the library:
   * Rust: depend on `warpzone-core` and `warpzone-kit` from
     `https://github.com/warpzone-gg/warpzone` (pin a commit);
   * C / C++ / anything with a C FFI: link `libwarpzone`
     ([header](https://github.com/warpzone-gg/warpzone/blob/main/crates/capi/include/warpzone.h))
     from the release assets.
   The [integration guide](https://github.com/warpzone-gg/warpzone/blob/main/docs/integration.md)
   covers rooms, joining, rollback/lockstep channels, ladder, leaderboards,
   mods, sync, warp mode and feedback/crash reports.
5. **Work through the baseline** in [warpzone-game.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/warpzone-game.md):
   single player and 12 local players, online for 16, resilient
   multiplayer, input with Xbox-style glyphs, one account per controller,
   sync, offline, warp mode and the warp menu (exactly as in
   [warp-menu.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/warp-menu.md)
   and its prototype), bots and bot training, mods,
   friends, achievements, spectators, replays, six languages, every platform.
   Mark what the game cannot support in the descriptor's
   `[features]` with a reason.
6. **Publish a full release**: when the previews are done, GitHub releases per
   platform (with checksums), and a
   **descriptor** — `games/<id>.toml` ([format](https://github.com/warpzone-gg/warpzone/blob/main/docs/descriptors.md)) —
   as a pull request to `warpzone-gg/warpzone` (check it first with
   `warpzone-server check-games games`). Once merged, warpzone.gg picks it
   up within minutes and the game is in every Warpzone launcher, with
   auto-updates.
7. **A release at the end of every turn** (2026-11-24): from then on, every
   turn of work that changed the game ends with one release for
   all its requests, once they are done
   ([details](warpzone-game.md#a-release-at-the-end-of-every-turn)).

## Checklist before you open the descriptor pull request

- [ ] No original assets, data or code anywhere public (repo, history, releases, CI logs)
- [ ] Nobody on the project read decompiled code, and the sessions were separated
- [ ] `PROVENANCE.md` complete, `[provenance]` in the descriptor, specs in `spec/`
- [ ] Builds for Linux, Windows, macOS from CI; releases carry checksums
- [ ] Plays from the player's own files, found automatically or chosen in the launcher (`[[data]]`)
- [ ] Single player, local multiplayer, online over Warpzone
- [ ] `[features]` filled in honestly
- [ ] README: what it is, where the game is sold, licence, "not affiliated", written by AI agents where it was

Questions, problems, ideas: open an issue on
[warpzone-gg/warpzone](https://github.com/warpzone-gg/warpzone/issues).
