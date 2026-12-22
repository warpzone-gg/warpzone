# Warpzone documentation

| If you want to… | Read |
|---|---|
| understand the pieces and how they fit | [Overview](overview.md) |
| know what makes a Warpzone game (the baseline) | [What makes a Warpzone game](warpzone-game.md) |
| turn a game into a Warpzone game (people and AI agents) | [Provenance](provenance.md), [For AI agents](for-ai-agents.md), [Porting a game](porting-a-game.md) |
| play: launcher, rooms, private games, Steam, game files | [Player guide](players.md) |
| add Warpzone to a game (any tier) | [Integration guide](integration.md) |
| build the warp menu every game shows (tabs, players, options, saves, switch game; with the prototype) | [The warp menu](warp-menu.md) |
| give a game the baseline: seats, account per controller, glyphs, sync prompts, warp menu, bots | [warpzone-kit](kit.md) |
| describe a game to Warpzone (ours or third-party) | [Game descriptors](descriptors.md) |
| publish mods, or make a game load them | [Mods](mods.md) |
| moderate mods and reports | [Moderation](moderation.md) |
| know how ratings, seasons and leaderboards work | [Ladder & leaderboards](ladder.md) |
| run your own instance for your own games | [Self-hosting](self-hosting.md) |
| connect servers: rooms, codes and invites across them, guests, the signed server list | [Federation](federation.md) |
| call the server directly | [HTTP API reference](api.md) |
| implement the network protocol elsewhere | [Wire protocol](protocol.md) |
| use the command line | [`wz` CLI](cli.md) |
| know what the launcher does on your machine | [Launcher internals](launcher.md) |
| review security and privacy | [Security & privacy](security.md) |
| work on Warpzone itself | [Development](development.md) |

To put a game on warpzone.gg from its own repository, with releases from its
CI: [Putting a game on Warpzone](putting-a-game-on-warpzone.md).

The C API reference is the header itself:
[`crates/capi/include/warpzone.h`](../crates/capi/include/warpzone.h).
