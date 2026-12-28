# `wz` — command line

`wz` uses the same identity and data directory as the launcher and the games.
`--server URL` (or `WARPZONE_SERVER`) selects an instance; `WARPZONE_HOME`
selects another data directory (a second identity, for testing).
`wz help` lists everything; `-h` or `--help` after any command shows the
same help and runs nothing.

## Account

```sh
wz whoami                 # key, account, roles, data directory
wz register Alice         # claim a username for this device
wz link-code              # on device 1: prints an 8-character code (10 minutes)
wz link K7QM3XAB          # on device 2: joins that account
wz recovery-code          # keep it secret — it IS your identity
wz restore XXXX-XXXX-…    # replace this device's key with a recovered one
wz delete-account
```

## Accounts and sync

Several accounts can live on one machine, one per player
([players](players.md#several-players-on-one-machine)). `--account <id or
name>` runs any command as one of them (default: the machine's main one).

```sh
wz accounts                      # id, name, state (registered / pending / name taken), last used
wz accounts create Robin         # works offline; the name is claimed when the server answers
wz accounts register             # claim every pending name now
wz accounts rename 3f9a0c12 Rob  # another name, while it is not claimed yet
wz accounts link K7QM3XAB        # add your account from another device here
wz accounts link-code Robin      # a code for another device
wz accounts remove Robin         # from this machine only; warns if that would lose the account
wz --account Robin whoami

wz sync status my-game          # local changes, queued writes, newer remote values, saves
wz sync pull my-game            # fetch; remote replaces local (--keep-local, --newest)
wz sync set my-game progress '{"level": 4}'
wz sync push my-game            # upload local changes (offline: they stay queued)
wz sync saves my-game           # local and cloud saves
wz sync put my-game slot1 save.bin "Slot 1"
wz sync download my-game slot1
wz sync flush                    # send every queued write of every account and game
```

## Friends, achievements, replays

```sh
wz friends                       # friends and who is online, requests, blocked players
wz friends add Bob               # by username, or by friend code
wz friends code                  # your friend code; --rotate replaces it
wz friends accept 12             # or decline; decline also withdraws your own request
wz friends remove Bob
wz friends block Bob             # also ends a friendship, silently; `unblock`
wz friends offline               # appear offline (invisible) to friends; `online`, `away`

wz achievements Bob              # what a player unlocked (public); a game id narrows it
wz achievements local my-game    # what this account earned here, and what is unsent

wz replays my-game               # your replays and public ranked ones
wz replays upload my-game a.wzreplay
wz replays info <id>             # a share token after the id, if it is not yours
wz replays download <id> a.wzreplay
wz replays share <id>            # --revoke takes the link back
wz replays delete <id>
```

## Games

```sh
wz games
wz rooms gtetrinet-ng          # rooms of other servers show as <server>/<id>
wz servers                     # the signed known-servers list and the server's federation peers
wz install gtetrinet-ng        # verified against GitHub (hosted games: the server), streamed, one step
wz installed
wz launch gtetrinet-ng
wz updates gtetrinet-ng 0.1.6  # is there something newer, what changed
wz changelog gtetrinet-ng
wz find-data my-game           # look for the original game files it needs
wz fetch-data example-game     # download freeware data the descriptor allows (pinned checksum)
wz send-data my-game           # offer the files found here to your other devices (same account, same network)
wz get-data my-game            # on the other device: fetch them into <home>/received/
wz rollback gtetrinet-ng
wz uninstall gtetrinet-ng
```

## Publishing

For servers that host releases ([descriptors](descriptors.md#hosted-releases)).
This takes a token, not an account: `WARPZONE_PUBLISH_TOKEN` holds it, and
`WARPZONE_SERVER` (or `--server`) names the server.

```sh
wz publish my-game 0.2.0 --prerelease --notes notes.md \
    --descriptor packaging/warpzone/my-game.toml \
    my-game-0.2.0-linux-x86_64.tar.gz my-game-0.2.0-android.apk
wz publish @launcher 0.3.1 --prerelease launcher.tar.gz launcher.apk
```

`--descriptor` sends the game's descriptor first, so a first release can bring
it, together with each achievement's relative `icon` that is a file next to
the descriptor (`icon = "achievements/first.png"` →
`packaging/warpzone/achievements/first.png`; PNG or JPEG, up to 512 KiB);
`--art` a JPEG for the website, `--name` a display name.
`--notes` (0.3.88) takes the player-facing notes as a Markdown file (English),
or in several languages as a JSON file `{"en": "…", "de": "…"}` — or one with
an entry per version, `{"1.2.0": {"en": "…", "de": "…"}, …}`, from which the
published version's is taken — or a folder of `<language>.md` files. `en` is
required; the website, the launchers and `/updates?lang=` show the reader's
language, else English. `wz notes <game> <version> <FILE>` takes the same. Each asset goes up as
a stream, up to 1 GiB, with its hash; then the release goes live and is read back.
Any difference is an error and a non-zero exit. A published version never
changes: publishing it again fails. The command says when the version is not what
players are offered, such as a prerelease whose descriptor does not allow them.

A platform built later (0.3.89: a macOS build made on another machine) joins
the published version with `--add`:

```sh
wz publish my-game 0.2.0 --add my-game-0.2.0-macos.zip [my-game-0.2.0-macos.zip.minisig]
```

Only a file for a platform of the descriptor that has none in that version
yet (and its `.minisig`) is taken; the files that are there, the notes, name
and rules stay as they are, so replays keep their exact build. `--add` takes
no other option. Until then, a launcher on that platform is offered the
newest version that has a build for it.

Games made from the template use `scripts/publish-preview.sh`, which builds
Linux and Android first.

**Release notes are the changelog players read** in the launcher, on the website
and in games that show what is new. Write them for players: what changed, in a
few sentences or bullets, in plain words. A bare link (such as GitHub's "Full
Changelog: …compare/…") or a line with nothing in it is refused before anything
is uploaded. The files of a published version never change, but its notes may
(the server keeps the files of the newest version, of pinned ones and of the
newest of each rules number, and every version's notes:
[hosted releases](descriptors.md#hosted-releases)):

```sh
wz notes my-game 0.2.0 notes.md     # replace the notes of a published version
```

`--rules N` on `wz publish` gives the release its [rules
number](integration.md#rules-numbers); repeat it for a release of several games
with rules of their own (`--rules s2.9 --rules w.2`). A room plays with a
release whose list has the room's number, and the newest release of each number
keeps its files. To keep a release that a
season, a tournament or a replay still needs:

```sh
wz releases my-game                  # every release: rules, pinned, kept size
wz release pin my-game 0.2.0         # keep its files whatever comes after it
wz release unpin my-game 0.2.0       # let them go again
```

**Files that lie in a GitHub release** (0.3.94): a game whose builds are in a
public GitHub release publishes them as a hosted release whose files stay
there. The server takes name, size and hash of each, checks the size at that
address and stores nothing; players download from GitHub and the hash is
checked as always. Rules numbers, notes in several languages, the descriptor,
`--add` and pinning work as for any hosted release, and since such files take
no space on the server, every such release stays installable.

```sh
wz publish my-game 0.3.0 --files-at https://github.com/me/my-game/releases/download/v0.3.0 \
    --notes notes.md my-game-0.3.0-linux-x86_64.tar.gz my-game-0.3.0.apk
wz publish my-game 0.3.0 --add --files-at https://github.com/me/my-game/releases/download/v0.3.0 my-game-0.3.0-macos.zip
# A published release's files are in that GitHub release now: the server
# fetches each, checks it against the published hash and deletes its copy.
wz release files-at my-game 0.2.0 https://github.com/me/my-game/releases/download/v0.2.0
```

The files must be there before `wz publish` (upload them to the GitHub
release first) and keep their names. Only `https://github.com/<owner>/<repo>/releases/download/<tag>/`
is taken on the server's default `release_files_at`. A file that disappears
from there is no longer offered (checked daily). `wz release files-at` on a
big file takes the server a while; if `wz` gives up waiting, the server goes
on, and running it again says what is done.

## Ladder

```sh
wz standings gtetrinet-ng 1v1 [2026-Q3]
wz board my-game any [ruleset] [season]
wz board-keys my-game moves [ruleset] [season]   # a per_key family's boards
```

## Mods

```sh
wz mods my-game [search]
wz mod my-game cave-tiles
wz mod-new mymod/                                   # manifest template
wz mod-upload my-game mymod/warpzone-mod.json mymod.zip
wz resolve my-game 0.4.0 campaign "cave-tiles >= 2"
wz mod-sync my-game <lockfile-hash>
wz mod-installed my-game
```

## Moderation (staff keys)

```sh
wz queue
wz approve <game> <name> <version>
wz reject  <game> <name> <version> copyright
wz hide | unhide <game> <name> <version>
wz note <game> <name> <version> looks fine, 3 levels, original art
wz close-report 12
wz feedback [game]          # newest crash, problem and idea reports
wz feedback files 13 [DIR]  # report 13's files (picture, log, replay); the game's WARPZONE_PUBLISH_TOKEN
wz rename-user BadName Player123
wz names OldName            # an account's name now and the names it had
```

## Feedback

```sh
wz report my-game crash "ended with signal 11 (SIGSEGV)" --version 0.2.0 --detail crash.txt
some-tool 2>&1 | tail -50 | wz report warpzone bug "relay test fails" --detail -
wz report warpzone idea "show ping in the room list"
```

No account needed. Games without libwarpzone can report their own crashes
this way (or with a plain HTTP POST, see [api](api.md)).

## Network diagnostics

```sh
wz netcheck                       # the addresses the server sees for this machine
wz host gtetrinet-ng              # host an unlisted test room, print its code, echo peers
wz join gtetrinet-ng K7QM3X      # join it from elsewhere; prints RTT and direct/relayed
wz join gtetrinet-ng K7QM3X --relay   # force the relay path
WARPZONE_FORCE_RELAY=1 ./my-game     # the same for a game that links warpzone-core / libwarpzone
```

`host` and `join` need a username on each side. Run the host at home and the
joiner on a phone hotspot to see hole punching (or the relay fallback) on a
real connection.
