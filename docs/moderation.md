# Moderation

Warpzone has deliberately little to moderate: no chat of its own (a game may
have one only between people who know each other: unlisted rooms, the local
network, a direct address; never in public or rated rooms), no free-text room
names, structured room audiences, no text in friend requests, no titles on
replays. What remains is **mods** (every version is reviewed before it is
public), **usernames**, **replays** and **reports**.

## Roles

Staff are device keys in the server's `staff.toml` (re-read within a minute):

```toml
moderators = ["<hex public key>"]   # decide: approve, reject, hide, rename, close reports
reviewers  = ["<hex public key>"]   # read the queue and add notes (e.g. an automated pre-review)
blocked_words = ["…"]               # substrings no username may contain
```

`wz whoami` prints a device's key. Staff do not need a username. Keep the
staff file outside anything an automated agent can write: a moderator key
is the only thing that makes a mod public.

## Getting notified

* `notify_url` in `server.toml` receives a plain-text POST for every
  submission and report (a push-notification topic works well).
* Staff receive `mod_submitted` events; the launcher's **Moderation** tab and
  `wz queue` list everything waiting.

## Automated pre-review

`wz pre-review` (a reviewer key is enough) goes through the queue, downloads
every pending version that has no pre-review yet and adds a note starting with
*Automated pre-review*: a summary line, findings, and the file listing (first
60 files). It only reads the zip directory and the first bytes of each entry;
nothing is unpacked or run, and it never approves or rejects.

* **WARN** — files of the original game (names from the descriptor's
  `[[data]] files`, or identical to a `[[data.known]]` fingerprint), ROMs and
  disc images, executables or scripts (by magic bytes and extension) for games
  whose mods are data only, paths that leave the mod's folder (`..`, absolute,
  drive letters), symbolic links, duplicate names, archive bombs, an empty or
  executable upload.
* **CHECK** — code for games with `contains_code`, archives inside the
  archive, music and video (rights), uploads that are not zips.

```sh
wz pre-review               # one pass; exit status 1 if a version failed
wz pre-review --watch 300   # keep going, a pass every five minutes
```

`wz queue` shows the findings under each version, the launcher's Moderation tab
the whole note. To run it next to the server, give it its own device
(`WARPZONE_HOME=/var/lib/wz-prereview wz whoami` prints the key to put under
`reviewers` in `staff.toml`) and start `wz pre-review --watch 300` with the same
`WARPZONE_HOME` as a service. A reviewer key cannot decide anything, so it may
live on a machine an automated agent can reach.

## Reviewing a mod version

The queue shows the manifest, size, SHA-256, whether the game's mods may
contain code, and notes from reviewers. Download the archive to inspect it
(the launcher saves it to Downloads; `wz queue` prints the URL — pending
versions are only downloadable by the author and staff).

Check:

1. **Rights** — original or licensed content; nothing extracted from the
   original games (ROM bytes, sprites, music, maps); a sensible `license`.
2. **Safety** — no executables or scripts for games whose mods are data
   only; for games with `contains_code`, nothing obviously malicious.
3. **Fit** — the category is right, the title and description are honest,
   dependencies make sense.

Then decide:

```sh
wz approve <game> <name> <version>
wz reject  <game> <name> <version> copyright      # reason is shown to the author
wz hide    <game> <name> <version>                # take an approved version down
wz unhide  <game> <name> <version>
```

Rejection reasons: `copyright`, `malware`, `broken`, `inappropriate`, `spam`,
`wrong-category`, `missing-license`, `other`. A rejected archive is deleted
from storage unless another version uses the same bytes.

## Reports and usernames

Players report mods, usernames or replays (`POST /api/v1/reports`, reasons:
`copyright`, `malware`, `broken`, `inappropriate`, `spam`, `impersonation`,
`other`). They appear in the queue; act, then `wz close-report <id>`.
Offensive or impersonating usernames: `wz rename-user <old> <new>`; replays show the
new name at once, because names come from the account. The player may then
choose another name at once, but never the one taken away (it stays reserved
90 days). Players change their own name at most once every 30 days
(2026-12-24); `wz names <name>` shows an account's name now and every name it
had, with when it changed and whether a moderator did it — found by the
current name or a former one, so a report about an old name still leads to the
account.

## Replays

A report on an uploaded replay has the target `replay:<id>`. Moderators and reviewers
can read any replay; only moderators can delete one, besides its uploader:

```sh
wz replays info <id>                # game, version, owner, who played
wz replays download <id> game.wzreplay
wz replays delete <id>              # moderators, or whoever uploaded it
```

A replay holds inputs and game state, which only the game itself can show. Things to
look for are copyright (games must refer to the player's own files by ID, so a replay
with the original's assets in it is a fault of the game: tell whoever maintains it) and
abuse of a shared link. Deleting a replay does not touch copies people downloaded.
Somebody wrongly named as a player in an unranked replay is a case for the same
command: a claim cannot be edited.

Friends, blocks and presence need no moderation: nobody can write anything there.
Achievements are not proof of anything, so nobody needs to judge them, and their
names and descriptions come from descriptors, which are reviewed with the game.

## Takedown requests

Anyone can ask for removal through the instance's contact on `/legal`, with no
account. Hide the version at once while you look into it, and answer from the
same address.
