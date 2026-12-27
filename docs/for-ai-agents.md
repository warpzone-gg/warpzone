# For AI agents: "turn <game> into a warpzone.gg game"

If your user asked you to turn a game into a **warpzone.gg game**, this page
is your brief. Humans: the same steps work for you.

A warpzone.gg game is a game that uses the Warpzone library for its online
play and is listed on warpzone.gg: the launcher installs and updates it on
every platform, and players get rooms, private games, direct connections,
ladders, synced progress and the rest of the
[recommended features](https://warpzone.gg/warpzone-game). How the game
itself is made, and what it is based on, is up to its project.

## Steps

1. **Pick the way in.** Find the game's source code or the engine that runs
   it, and decide with your user which project the Warpzone integration
   goes into. If the game needs files of an original game, note which files
   and where players have them (Steam, GOG, a disc): the launcher can find
   them for the player.
2. **Integrate Warpzone** with the library:
   * Rust: depend on `warpzone-core` and `warpzone-kit` from
     `https://github.com/warpzone-gg/warpzone` (pin a release tag);
   * C / C++ / anything with a C FFI: link `libwarpzone`
     ([header](https://github.com/warpzone-gg/warpzone/blob/main/crates/capi/include/warpzone.h))
     from the release assets.
   The [integration guide](https://github.com/warpzone-gg/warpzone/blob/main/docs/integration.md)
   covers rooms, joining, rollback/lockstep channels, ladder, leaderboards,
   mods, sync, warp mode and feedback/crash reports.
3. **Add the recommended features** that fit the game, from
   [warpzone-game.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/warpzone-game.md):
   single player and 12 local players, online for 16, resilient
   multiplayer, input with Xbox-style glyphs, one account per controller,
   sync, offline, warp mode and the warp menu (as in
   [warp-menu.md](https://github.com/warpzone-gg/warpzone/blob/main/docs/warp-menu.md)
   and its prototype), bots and bot training, mods, friends, achievements,
   spectators, replays, six languages, every platform. On Android, a touch
   app rather than a virtual controller over the desktop menus.
4. **Describe the game** in a descriptor, `packaging/warpzone/<id>.toml`
   ([format](https://github.com/warpzone-gg/warpzone/blob/main/docs/descriptors.md)):
   how to install and start it, `[[data]]` for the original files it needs,
   and `[features]` for what it supports, with a reason for what it does
   not. `name` is your project's own name; `plays` names the game whose
   files it plays, so the listing never reads as the original game. Check
   it with `warpzone-server check-games <dir>`.
5. **Publish releases** with `wz publish <id> <version> --descriptor …`
   from the game's CI, with a per-game publish token
   ([putting a game on Warpzone](https://github.com/warpzone-gg/warpzone/blob/main/docs/putting-a-game-on-warpzone.md)).
   The game is then in every Warpzone launcher within minutes, with
   auto-updates. Raise the version for every release: a published version
   never changes. Make one program per system for everybody (no separate
   Warpzone build); when the releases are public on GitHub, create the
   GitHub release first and publish with `--files-at
   https://github.com/<owner>/<repo>/releases/download/<tag>`, so the
   launcher downloads from GitHub and Warpzone keeps only names, sizes and
   hashes.

## Checklist before the first release

- [ ] Builds for Linux, Windows and macOS (and Android where it fits) from CI
- [ ] One program per system for everybody; public GitHub releases published with `--files-at`
- [ ] Contacts Warpzone only after the player chose online play (or the launcher started it)
- [ ] Plays from the player's own files where it needs any, found by the launcher (`[[data]]`)
- [ ] Single player, local multiplayer, online over Warpzone
- [ ] `[features]` filled in honestly
- [ ] `name` is the project's own name, `plays` names the game whose files it plays
- [ ] README: what it is, how to build it, its licence

Questions, problems, ideas: open an issue on
[warpzone-gg/warpzone](https://github.com/warpzone-gg/warpzone/issues).
