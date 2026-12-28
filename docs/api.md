# HTTP API reference

Base URL: the instance's `public_url` + `/api/v1` (for the public instance
`https://warpzone.gg/api/v1`). All bodies are JSON unless
noted. The Rust types in [`crates/protocol/src/api.rs`](../crates/protocol/src/api.rs)
are the contract; this page summarises them.

* **Auth**: routes marked 🔑 need `Authorization: Bearer <token>` from
  [login](#authentication). 👤 additionally needs a registered username.
  🛡 needs a staff key (moderator or reviewer); ⚖ needs a moderator key.
* **Errors**: non-2xx responses are `{"error": "<code>", "message": "<text>"}`.
  Codes: `bad_request`, `unauthorized`, `bad_challenge`, `bad_signature`,
  `forbidden`, `needs_account`, `not_found`, `conflict`, `too_large`,
  `rate_limited` (429), `unresolvable` (422), `store_full` (507), `internal`.
  The message is safe to show to players.
* **Times** are Unix seconds; keys and hashes are lower-case hex.

## Server

| Method | Path | Description |
|---|---|---|
| GET | `/info` | `ServerInfo`: name, version, `server_key` (verifies tickets), `public_url`, `udp` endpoints, `features` (`rooms`, `relay`, `ladder`, `leaderboards`, `mods`, `feedback`, `sync`, `local_players`, `local_players_update`, `friends`, `presence`, `party`, `spectators`, `achievements`, `achievement_progress` (0.3.92: `progress` in unlocks), `achievement_leaders` (0.3.94: `GET /games/{game}/achievements/leaders`), `replays`, `replay_details` (0.3.94: winner, map, mode, queue, season, `duration_s` and metadata in `ReplayInfo`), `ladder_trend` (0.3.94: `change_7d` in standings), `spectator_links` (0.3.94: `/join/{room}?as=spectator`), `replay_links` (0.3.94: the page `/replay/{id}`), `release_files_elsewhere` (0.3.94: hosted release files that lie in a GitHub release), `feedback_files` (0.3.98: files with a feedback report, `limits.feedback_files` `{files, each, all}`), `rules_lists`: rules numbers as lists, `rules` in heartbeats, the room's rules in a refused join; `texts_i18n`: descriptor texts with `_i18n` maps and `?lang=`), limits; `beta` (0.3.77) on a server with [public games and a private beta](self-hosting.md#public-games-and-a-private-beta): whether this request holds the beta key |
| GET | `/renames` | games that got a new id, old → new (`game_renames`), for launchers to move local saves and replays; only those this request may see |
| GET | `/stats` | rooms, players in rooms, relay channels and bytes, STUN requests, uptime |
| GET | `/endpoints.json` *(no `/api/v1` prefix)* | `{"api", "udp": [...]}` |
| GET | `/known_servers.json`, `/known_servers.json.minisig` *(no prefix)* | the signed list of known servers this server was built with ([federation](federation.md#known_serversjson)) |
| GET | `/healthz` *(no prefix)* | `ok` |

On a server with `public_games`, every route below answers only for the
public games unless the request carries the beta key (`X-Warpzone-Beta-Key`
header or `wz_beta` cookie): any other game is a 404
([self-hosting](self-hosting.md#public-games-and-a-private-beta)).

## Authentication

Keypair login; no passwords.

1. `POST /auth/challenge` `{"key": "<ed25519 public key hex>"}` → `{"nonce", "expires_in"}`
2. Sign the bytes `"warpzone-login-v1\n" + server_key + "\n" + nonce` with the
   device key.
3. `POST /auth/login` `{"key", "nonce", "signature": "<hex>"}` →
   `{"token", "expires_in", "account": Account | null, "roles": [...]}`

Tokens last 24 h and are lost on server restart; on `401` log in again (the
client library does this transparently). Limit: `logins_per_ip_per_minute`.

## Accounts

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/accounts` | 🔑 | `{"username"}` → `Account`. 3–16 ASCII letters, digits, `_`, `-`; case-insensitively unique; reserved and blocked words refused, and so are names another account gave up less than 90 days ago. `registrations_per_ip_per_day` |
| GET | `/accounts/me` | 🔑 | `{"key", "account", "roles", "next_rename"}` — `next_rename`: from when the account may change its name (Unix time; now when it may) |
| POST | `/accounts/me/rename` | 👤 | `{"username"}` → `Account` — another name, once every 30 days (2026-12-24; `409` `rename_wait` with the date before that). Another spelling of the same name is free. The old name stays reserved for the account for 90 days (it may take it back) and in its history for moderators; ratings, scores, friends, achievements, replays and synced data stay with the account. After a moderator's rename the player may choose a name at once, but not the one taken away |
| DELETE | `/accounts/me` | 👤 | delete account, devices, ratings, scores, [sync](#sync) data (settings, progress, savegames), friends, requests, blocks, achievements and the [replays](#replays) it uploaded; published mods stay, ownerless, and its seats in other people's replays become `deleted player` |
| POST | `/accounts/me/link-code` | 👤 | `{"code", "expires_in": 600}` — 8 characters |
| POST | `/accounts/link` | 🔑 | `{"code"}` → `Account`: adds this device's key to the code's account (max 10 devices) |
| GET | `/accounts/me/keys` | 👤 | `[{"key", "added"}]` |
| DELETE | `/accounts/me/keys/{key}` | 👤 | remove another device |
| GET | `/accounts/{username}` | — | `Profile`: username, `created` (the account's age: "since December 2026"), ratings per game/queue/season |
| GET | `/accounts/{username}/achievements?game=` | — | see [achievements](#achievements) |
| GET | `/accounts/me/friend-code` | 👤 | see [friends](#friends) |
| POST | `/accounts/me/friend-code` | 👤 | see [friends](#friends) |

## Games and releases

| Method | Path | Description |
|---|---|---|
| GET | `/games` | every non-hidden [descriptor](descriptors.md) as JSON; `?lang=` see below |
| GET | `/games/{game}` | one descriptor; `?lang=` see below |
| GET | `/catalog` | where the games come from: `{"catalog": null \| {source, commit, checked, updated, error, games, rejected: {file: reason}, files: [{source, game, error}]}, "origin": {game: "local" \| "file" \| "catalog"}}` ([`[catalog]`](self-hosting.md#configuration)) |
| GET | `/games/{game}/release` | `ReleaseInfo`: newest release, assets per platform (`linux`, `windows`, `deck`, `portmaster`), notes, checksum file URL. `{game}` = `launcher` for the launcher. `?platform=` (0.3.89; launchers send theirs): for a hosted game whose newest release has no build for that platform, the newest that has one (`deck` takes `linux`'s) |
| GET | `/games/{game}/achievements/{id}/icon` | an achievement's icon as `wz publish` uploaded it (PNG or JPEG), `404` without one. Launchers from 0.3.53 fetch it when a relative `icon` is not in the install folder |
| GET | `/games/{game}/tile` | the server's launcher-only tile (PNG or JPEG), `404` without one. `/games` and `/games/{game}` name it as `tile` (a short hash of the image) for clients from 0.3.7; the website never links it |
| GET | `/games/{game}/changelog?lang=` | `[ChangelogEntry]`: recent releases, newest first, with Markdown notes |
| GET | `/games/{game}/updates?current=<version>&lang=` | `UpdateInfo`: `update_available`, `latest`, `changes` newer than `current` |

**Release notes in several languages** (0.3.88): `ReleaseInfo` and
`ChangelogEntry` carry `notes_i18n` (language tag → Markdown, `en` among
them) beside `notes`, which stays the English text for older readers. With
`?lang=<tag>` on `changelog` and `updates`, `notes` is that language's (or its
base language's, `de` for `de-AT`), English where a release has no such text;
readers of the map pick the same way (`warpzone_protocol::api::notes_in`).
| GET | `/games/{game}/releases` | `[ReleaseEntry]` of a hosted game, newest first: `{"version", "published", "prerelease", "rules"?, "pinned", "kept", "bytes"}` (`rules`: a string when it has one number, a list otherwise) — `kept`: its files can still be downloaded, `bytes` what they take |
| GET | `/games/{game}/releases/{version}` | `ReleaseInfo` of one exact version of a hosted game, whatever is newest; `rules` when it was published with rules numbers (a string for one, a list for several) |
| GET | `/releases/{game}/{version}/{asset}` | a hosted file: `Range` (one range), `ETag`, `x-warpzone-sha256`; only assets of a finalised release |

The release cache refreshes every 15 minutes from GitHub. Hosted games
([descriptors](descriptors.md#hosted-releases)) come from the server's own disk and
are current as soon as they are published: `hosted` is true, `page` and `checksums`
are empty, and every asset states its `sha256`. Descriptors carry
[`[features]`](descriptors.md#features) for clients from 0.1.12 on, and
[`provenance`](descriptors.md#provenance) and
[`achievements`](descriptors.md#achievements) from 0.2.1 on (their `scope` from
0.3.35 on) (the `User-Agent`
`warpzone-core/<version>` decides; older clients, which reject unknown keys, get
descriptors without them). Clients before 0.3.1 get a hosted game without its
`install`.

A descriptor's [texts in several languages](descriptors.md#languages)
(0.3.87) keep their plain field as the English text, for clients that know
no maps, and carry every language beside it as `<field>_i18n`:
`"tagline": "Settle, trade, conquer", "tagline_i18n": {"en": "…", "de": "…"}`
(also `description`, `requires`, and `label`, `description`, `title` in
`data`, `rooms.display`, `ladder`, `leaderboards`, `mods.categories`). Only
texts that have more than English get a map. `?lang=de` puts that language
(else English) into the plain fields; the maps stay. Clients before 0.3.87
(`User-Agent: warpzone-core/<version>`) get no `_i18n` keys, which they
would refuse. `warpzone_protocol::text::from_wire` turns the answer back
into descriptors.

### Publishing hosted releases

With `publish_token_file` set ([configuration](self-hosting.md#configuration));
without it these answer `404`. They take `Authorization: Bearer <token>`, no
account, compared in constant time, with 10 wrong tokens per address and minute.
`{game}` is a game id, or `@launcher` (`launcher`) for the launcher's own release
(`@launcher-beta`, `launcher-beta`: its [beta channel](self-hosting.md#public-games-and-a-private-beta)).
A token from `game_publish_tokens` (0.3.77) is taken only for its own game:
for any other `{game}`, and for the launcher, it is a wrong token (`401`).
`wz publish` does all of this.

| Method | Path | Description |
|---|---|---|
| PUT | `/publish/{game}/descriptor` | the TOML body, up to 256 KiB, validated like the catalog (`id` = `{game}`, `hosted = true`; `[provenance]` optional, checked when present), written to `games_dir` and live at once |
| PUT | `/publish/{game}/art` | a JPEG up to 4 MiB: `games_dir/art/<game>.jpg` |
| PUT | `/publish/{game}/achievements/{id}/icon` | an achievement's icon, a PNG or JPEG up to 512 KiB, for an `{id}` the game's descriptor lists (`404` otherwise): `games_dir/achievement-icons/<game>/<id>.img`. `wz publish --descriptor` sends every relative `icon` found next to the descriptor |
| PUT, DELETE | `/publish/{game}/tile` | the launcher-only library tile: a PNG or JPEG up to 4 MiB (portrait 2:3), `games_dir/tiles/<game>.img`; any catalog game, hosted or not. Answers `{game, size, tile}`. `wz tile <game> <file>` / `--remove` |
| PUT | `/publish/{game}/{version}/{asset}` | one file, streamed to disk, up to 1 GiB (`413`). `x-warpzone-sha256` is optional: the upload fails if the hash differs. Answers `{name, size, sha256}`. Replaces an earlier upload of that name until finalised. `?add=1` (0.3.89, `wz publish --add`): adds to a finalised release a file for a platform that has none in it (or the `.minisig` of a file it holds); anything else `409` (`400` for a name no platform matches, `404` for a version not published) |
| POST | `/publish/{game}/{version}/finalise` | `{prerelease, name, notes, notes_i18n?, rules?}` (`notes_i18n`: the notes per language, `en` required, at most 32): the release goes live. Answers `{release, latest}`, `latest` being the version players are now offered. `rules`: its [rules numbers](integration.md#rules-numbers), a string or a list of up to 32 (one per game the release holds). The files of older versions no longer needed are deleted then (their notes stay in the changelog; [hosted releases](descriptors.md#hosted-releases)) |
| PUT | `/publish/{game}/{version}/notes` | body: new notes for a published release, Markdown, or a JSON object `{"en": "…", "de": "…"}` for several languages (0.3.88); its files never change |
| POST | `/publish/{game}/{version}/pin` | `{"pinned": bool}`: keep this release's files whatever is published after it, or let them go. Answers its `ReleaseEntry`; `409` when its files are gone already |
| POST | `/publish/{game}/{version}/external` | `{"name", "url", "size", "sha256", "add"?}` (0.3.94, feature `release_files_elsewhere`, `wz publish --files-at`): a file that lies at `url` instead of here, in place of an upload (`add` as `?add=1`). `url` must be under `release_files_at` and end in `/<name>`; under `https://github.com/` only a release's download address. The server checks that it answers with `size` (`400` otherwise) and stores no file. Answers `{name, size, sha256}` |
| POST | `/publish/{game}/{version}/files-at` | `{"base", "names"?: [..]}` (0.3.94, `wz release files-at`): the files of a published release (all, or `names`) lie at `<base>/<name>` from now on. The server fetches each, and only when every one has its published size and hash (`409` otherwise) records the address and deletes its own copy. Answers `{"moved": [names], "freed": <bytes>}`; the work finishes when the caller hangs up, and asking again answers with what is done |

`{version}` is semver, `{asset}` 1–128 of `A-Z a-z 0-9 . _ + -`, without a leading
dot or `..`. `finalise` needs an asset that matches a platform of the descriptor
or of `[launcher]`, and a version with a semver prerelease part always counts as a
prerelease. A finalised release is immutable: anything more for it answers `409`,
except a file for a platform it has no build for yet (`?add=1`).
Everything is kept under `data_dir/releases/<game>/<version>/`.
A file that lies elsewhere has that address as its `url` in `ReleaseInfo`;
`GET /releases/{game}/{version}/{asset}` redirects there (`302`) for launchers
before 0.3.94. Such files take no space here, so their releases are always
kept; one gone from there (`404`/`410`, checked daily) is dropped, and a
release left without files keeps only its notes. `ReleaseEntry.elsewhere`
counts them.

## Rooms

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/rooms` | 👤 | `CreateRoom` → `CreatedRoom` `{"room", "code", "invite", "link"?, "session"}`; `link` = the invite naming this server (`warpzone://join/<server>/<room>#<secret>`, servers with federation) |
| GET | `/rooms?game=&language=&skill=&style=&has_space=true&friends=true&federated=true&version=&rules=` | optional | public rooms, newest first; `version` (with the build's `rules`, comma-separated, if it has rules numbers) keeps the rooms that build can play in, `rules` alone the rooms with one of those numbers; with `friends=true` (👤) also the friends-only rooms of your friends and your own, mixed in by age; with `federated=true` followed by the public rooms of other servers, each with `"server": "<url>"` ([federation](federation.md#rooms-across-servers)) |
| GET | `/rooms/{id}?s=<secret>` | optional | a room: public, member, or with the invite secret; a friends-only room for its host's friends |
| POST | `/rooms/{id}/join` | 👤 | `{"code"?, "invite"?, "candidates": [...], "local_players"?: [LocalPlayer], "role"?: "player" \| "spectator", "rules"?}` → `JoinResponse`; `rules`: the build's rules numbers, a string or a list. `409` when the room has a rules number and the build sends rules without it; that body also has the room's `"rules"` and `"game_version"` |
| POST | `/join` | 👤 | `{"code", "candidates", "local_players"?, "role"?, "rules"?}` — join by code alone; `rules` as for `/rooms/{id}/join`, and left out by a guest who does not know the game yet (then nothing is checked) |
| POST | `/rooms/{id}/local_players` | 👤 member | `{"local_players": [LocalPlayer]}` → `RoomInfo` — names this device's further players again once the room is up (replaces the list; checked like a join's); feature `local_players_update` |
| POST | `/rooms/{id}/knocks/{knock}` | 👤 host | `{"accept": bool}` |
| POST | `/rooms/{id}/heartbeat` | 👤 host | `Heartbeat` `{"metadata"?, "candidates"?, "closed_to_joins"?, "connected"?, "spectators"?, "spectator_delay_s"?, "max_spectators"?, "rules"?}` → `RoomInfo`; `rules`: the room's rules number from now on (the host picked another game; not in a ladder match), left out = unchanged; send every ~15 s, the room closes 45 s after the last |
| POST | `/rooms/{id}/candidates` | 👤 member or spectator | `{"candidates"}` — tells the host (or, from the host, the guests and spectators) |
| POST | `/rooms/{id}/leave` | 👤 member or spectator | leave (the host leaving closes the room) |
| DELETE | `/rooms/{id}` | 👤 host | close |
| POST | `/rooms/{id}/kick` | 👤 host | `{"account", "ban": bool}` |

`CreateRoom`:

```json
{
  "game": "gtetrinet-ng", "game_version": "0.3.0", "rules": "12",
  "max_players": 4,
  "visibility": "public | unlisted | friends",
  "entry": "open | code | approve",
  "audience": {"languages": ["en", "de"], "skill": "beginners | mixed | experienced", "style": "casual | serious | learning"},
  "preset": "2v2",
  "metadata": {"arena": "3"},
  "lockfile": "<sha256 of the mod set>",
  "candidates": ["[2001:db8::5]:40123", "198.51.100.7:40123"],
  "staged": false,
  "local_players": [],
  "spectators": "nobody | friends | everyone",
  "spectator_delay_s": 0,
  "max_spectators": 16
}
```

**Local players** (feature `local_players`): a device where several
accounts play at once (one per controller, [players](players.md#several-players-on-one-machine))
names the further ones when it creates or joins a room, so the room — and
later the ladder — knows every human at the machine. Each entry proves the
account agreed: `LocalPlayer` = `{"account_id", "key": "<that account's
device key>", "issued": <unix seconds>, "signature"}`, the signature by that
key over `"warpzone-local-player-v1\n" + server_key + "\n" + <joining device
key> + "\n" + issued`. Valid for 24 hours, only for that device and server;
at most 16. A bad signature or a key that is not on the account is `403`;
the joining account itself and repeats are ignored. Local players do not
count against `max_players` (which counts devices; up to the descriptor's
`rooms.max_players`, at most 256, and the server's `limits.max_room_players`,
64 by default). Servers without the feature ignore
the field.

**Spectators** (feature `spectators`): `spectators` decides who may watch
(default `nobody`), and the host can change it, the delay and the limit with any
heartbeat. A join with `"role": "spectator"` needs no seat, no code and no
approval, works in a running game, and does not count against `max_players`, up
to `max_spectators` (default 16, at most 64). `RoomInfo` reports `spectators`,
`spectator_delay_s` (0 to 3600), `max_spectators` and `spectator_count`;
spectators are not in `players` or `members`. A spectator connects to the host
like a guest, with `role` `spectator` in its session, its signed ticket and its
`PeerInfo`, and gets the stream from the host, delayed by `spectator_delay_s`:
the server
publishes the delay, the host applies it. Ladder rooms start at `nobody`; opening
one keeps the delay at 120 s or more. An unlisted room stays hidden from
spectators without the code or invite, except friends when it says `friends`. A
spectator joining with `"role": "player"` takes a free seat, under the room's
usual rules. Spectators bring no `local_players`; a player cannot also watch.

`JoinResponse` is either `{"status": "joined", "room", "session": {"ticket",
"role"}, "peers": [PeerInfo]}` or `{"status": "knocking", "room", "knock"}`.
`PeerInfo` = `{"account", "username", "since", "key", "role", "candidates", "relay":
{"channel", "side", "token"}}` — everything needed to connect
([protocol](protocol.md)); `since` is when that account was created (Unix
time; absent from servers before 0.3.88).

**Account age** (0.3.88): so that players see with whom they play,
`RoomInfo.since` maps every name in `members` and `local_players` to when its
account was created (Unix time), `PeerInfo.since` and the `knock` event's
`since` say it for one player. Older servers leave them out. The friend
list carries it as `account_created` in each friend and request (0.3.91;
`since` and `created` there are when the friendship or request began).

Access rules: unlisted rooms answer `404` unless the code, the invite secret
or an earlier approval is given; `code` rooms need the code (or invite);
`approve` rooms create a knock. Code guesses are limited per IP
(`code_guesses_per_ip_per_minute`). Banned accounts get `403`.

Friends-only rooms (`"visibility": "friends"`) are for the host's friends, who
join without a code. Anyone else gets `404`, with or without the invite, and so
does a friend bringing a local player the host blocked. They have no code and no
federated `link`, so `entry` must be `open` or `approve`, and they are never
federated: players of other servers do not see them and cannot join them. Clients
only get them from `?friends=true`, because clients up to 0.2.0 cannot parse that
visibility.

## Federation

Servers working together ([design](federation.md)). All routes answer `404`
while `[federation] enabled` is off.

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/federation/self` | — | `{"descriptor"}`: this server's signed descriptor |
| GET | `/federation/servers` | — | `{"self", "servers": [{"descriptor", "last_ok"}]}`: live servers this one knows |
| POST | `/federation/exchange` | — | servers: `{"descriptor", "servers"}` → like `/federation/servers`; `exchanges_per_ip_per_minute` |
| POST | `/federation/code` | server signature | `{"from", "to", "code", "ts", "sig"}` → `{"room"}`: a peer asks for a join code; `code_lookups_per_peer_per_minute` |
| GET | `/federation/resolve?code=` | — | `{"matches": [{"server", "room"}]}`: which server has a join code (this one or a peer); counts as a code guess |
| POST | `/federation/assert` | 👤 | `{"audience": "<server key>"}` → `{"assertion"}`: the home server vouches for this device towards one other server (5 minutes) |
| POST | `/federation/guest` | 🔑 | `{"assertion"}` → `Account`: become (or renew) the guest account `name@home` on this server |

## Events (long poll)

`GET /events?after=<seq>&timeout=<0..30>` 🔑 → `{"events": [{"seq", "type", …}], "next"}`.
Pass `next` as `after` in the next call. Events for an account (or, for
staff keys without an account, the key):

| `type` | Fields | Who |
|---|---|---|
| `knock` | `room, knock, account, username, since` | host |
| `knock_result` | `room, accepted, joined?` | joiner |
| `peer_joined` | `room, peer: PeerInfo` | host |
| `peer_left` | `room, account` | members |
| `peer_candidates` | `room, account, candidates` | the other side |
| `kicked` | `room, banned` | the removed player |
| `room_closed` | `room` | members |
| `match_found` | `match_id, game, queue, room, host, teams` | matched players |
| `match_finished` | `match_id, state` | players |
| `mod_submitted` | `game, name, version, author` | staff |
| `mod_decision` | `game, name, version, decision, reason?` | the author |
| `friend_request` | `id, username, server?` | the recipient |
| `friend_accepted` | `username, server?` | the one who asked |
| `friend_presence` | `username, server?, online, game?` | friends |
| `party_invite` | `party, from` | the friend asked into a party |
| `party_changed` | `party` (`PartyInfo`) | every member |
| `party_ended` | `party` | every member (also whoever left or was taken out) |
| `party_room` | `party, game, room, code, invite, warp` | the members but the leader: join this room |

Queues keep the last 256 events. The queue is shared by every client of the account and
holds events from before a client started: a new client should first call
`?after=0&timeout=0` and start from its `next` (libwarpzone does).

Clients must skip types they do not know. Those up to 0.2.0 cannot: a poll with
one event they cannot read fails as a whole, every time, so the server leaves such
events out for `User-Agent: warpzone-core/<version>` below 0.2.1 (the `friend_*`
events, `peer_joined` for a spectator, `knock_result` of a friends-only room),
and `next` moves past them.

A poll of this route also tells friends you are online ([presence](#friends)).

## Ladder

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/ladder/queue` | 👤 | `{"game", "queue", "game_version", "rules"?, "ruleset": "stock" \| <lockfile hash>, "candidates"}` → `QueueStatus`. Players are matched with the same `rules` number, or without one with the same `game_version`; the match room carries the `rules` |
| GET | `/ladder/queue` | 👤 | `QueueStatus` |
| DELETE | `/ladder/queue` | 👤 | leave the queue |
| GET | `/matches/{id}` | — | `MatchInfo`: teams with ratings before/after, state |
| POST | `/matches/{id}/report` | 👤 player | `{"placements": [[accounts], ...], "state_hash"?}` → `MatchInfo` |
| GET | `/games/{game}/ladder/{queue}?season=` | — | `StandingsResponse`: season list, standings (rank, username, rating, μ, σ, games, wins, `change_7d`), players still placing. `change_7d` (0.3.94, feature `ladder_trend`): display rating gained or lost in the last 7 days of the season (now minus the rating before the first rated match in them; 0 without one) |

## Leaderboards

`{board}` is a board's id, or `<family>.<key>` for a board of a `per_key`
family (key: 1–48 of `a-z 0-9 _ - .`; made by its first score, an unplayed
one is empty). An unknown board, or a family's bare id, is 404 — games can
read that as "boards not available yet". Scores: 120 an hour per account,
600 on family boards.

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/games/{game}/boards/{board}/scores` | 👤 | `{"value", "ruleset", "replay_hash"?, "replay"? (base64, ≤ max_replay_kb)}` → `{"best", "rank", "improved"}` |
| GET | `/games/{game}/boards/{board}?ruleset=stock&season=all` | — / 👤 | top 100; `key` on a family's board; with a token of an account with a username also `me`: its own best and rank (absent without a score) |
| GET | `/games/{game}/boards/{family}/keys?ruleset=stock&season=all&limit=100` | — | a `per_key` family's boards that have scores, most players first: `{"keys": [{"key", "players", "last"}]}` (limit ≤ 1000) |
| GET | `/replays/{sha256}` | — | a stored replay file (64 hex characters; match replays have shorter ids, see [replays](#replays)) |

## Mods

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/games/{game}/mods?category=&q=&sort=downloads\|updated\|name` | — | published mods (`ModSummary`) |
| POST | `/games/{game}/mods` | 👤 | upload, `multipart/form-data`: `manifest` (JSON, [manifest](mods.md#the-manifest)) and `archive` (file) → `{"name", "version", "sha256", "state": "pending"}` |
| GET | `/games/{game}/mods/{name}` | optional | `ModDetail`; authors and staff also see pending/rejected versions |
| GET | `/games/{game}/mods/{name}/{version}/download` | optional | the archive (`x-warpzone-sha256` header); pending versions only for the author and staff |
| POST | `/games/{game}/mods/{name}/{version}/yank` | 👤 author or ⚖ | `{"yanked": bool}` |
| GET | `/accounts/me/mods?game=` | 👤 | the caller's own mods in `game` as `[ModDetail]`, every version (pending, approved, rejected, hidden), most recently updated first |
| POST | `/games/{game}/mods/resolve` | optional | `{"game_version", "mods": ["name", "name >= 1.2"]}` → `Lockfile` or `422 unresolvable` with the dependency chain; a logged-in author also gets their own pending versions |
| GET | `/games/{game}/lockfiles/{hash}` | — | a stored lockfile |
| POST | `/games/{game}/lockfiles` | 🔑 | store a client-composed lockfile (every entry must be an approved version with that hash) |
| POST | `/feedback` | — | a crash, problem or idea: `{"game": "<id>" \| "warpzone", "kind": "crash" \| "bug" \| "idea", "title", "detail"?, "version"?, "client"?}` → `{"id", "duplicate"}`. No account needed (a token is used if sent). Title one line ≤ 160 bytes, detail ≤ 16 KiB. The same game, kind and title within 7 days is counted, not stored again. Limited per address (`[feedback] per_ip_per_hour`). A new report's answer has `upload_key` (0.3.98), and the same string as `upload` (0.3.99, for older game builds; to be removed) |
| PUT | `/feedback/{id}/files/{name}` | key | a file of that report (0.3.98): header `x-upload-key` from its answer, within an hour; name 1–64 of `A-Z a-z 0-9 . _ -`; at most `limits.feedback_files` (6 files, 16 MiB each, 24 MiB in all: `413`), `503` when the server has no room → `{"name", "size"}`. Kept 30 days |
| GET | `/feedback/{id}/files`, `/feedback/{id}/files/{name}` | publish token of the report's game | its files `[{"name", "size"}]`, one file's bytes (`wz feedback files`) |
| POST | `/reports` | 👤 | `{"target": "mod" \| "user" \| "replay:<id>", "game"?, "name", "version"?, "reason", "detail"?}`; `name` is not needed for a replay; reasons: `copyright, malware, broken, inappropriate, spam, impersonation, other` |

## Moderation

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/moderation/queue` | 🛡 | pending versions (manifest, size, hash, notes, download path) and open reports |
| POST | `/moderation/mods/{game}/{name}/{version}` | ⚖ | `{"decision": "approve" \| "reject" \| "hide" \| "unhide", "reason"?}`; rejections need a reason from `copyright, malware, broken, inappropriate, spam, wrong-category, missing-license, other` |
| POST | `/moderation/notes` | 🛡 | `{"game", "name", "version", "text"}` |
| POST | `/moderation/reports/{id}/close` | ⚖ | close a report |
| GET | `/moderation/feedback?game=` | 🛡 | the newest 200 feedback reports (`FeedbackEntry`: count, first/last seen, when it was passed on) |
| POST | `/moderation/accounts/{username}/rename` | ⚖ | `{"username"}` — force a rename; the old name goes to the account's history, reserved 90 days, and the account cannot take it back |
| GET | `/moderation/accounts/{name}/names` | ⚖ | `NameHistory` `{"username", "created", "former": [{"username", "changed", "reserved_until", "by_moderator"}]}`, newest first; `{name}` is the account's name or one it had |

## Friends

Feature `friends`; presence is `presence`. All routes are 👤, and guests of other
servers get `403`: usernames are local in this version, and every response has a
`server` field so `name@server` can come later without a format change. Nothing
here carries text a player wrote.

| Method | Path | Description |
|---|---|---|
| GET | `/friends` | `FriendList` `{"friends": [{"username", "server"?, "since", "account_created", "online", "game"?}], "incoming": [{"id", "username", "server"?, "created", "account_created"}], "outgoing": [same], "blocks": [{"username", "server"?, "created"}], "appear_offline", "away"?}`; a friend has `"away": true` only while online and away |
| POST | `/friends/requests` | `{"username"}` or `{"code"}` → `{"status": "sent", "id"}`, or `{"status": "friends"}` if they had asked you too or you are friends already; `409` if you blocked them, or your list is full. `friend_requests_per_hour` |
| POST | `/friends/requests/{id}` | `{"accept": bool}` → `{"accepted"}`: the recipient answers, the sender can withdraw with `false`. `409` if a list is full |
| DELETE | `/friends/{username}` | end a friendship; the other side is not told |
| PUT | `/blocks/{username}` | body `{}`; also ends the friendship and every pending request between you |
| DELETE | `/blocks/{username}` | unblock; requests they sent meanwhile are dropped |
| GET | `/accounts/me/friend-code` | `{"code"}`: 12 characters, made on first use |
| POST | `/accounts/me/friend-code` | body `{}`; rotate: a new code, the old one stops working |
| PUT | `/presence` | `{"appear_offline"?: bool, "away"?: bool, "game"?: id}`: `game` absent means playing nothing, `appear_offline` and `away` absent keep what is set. `{"ok": true}` |

**Blocking is silent.** A blocked account gets the same answers as anyone: its
request says `sent` and shows in its `outgoing`, but the other side never sees it
and is not told. It cannot see the blocker's presence or friends-only rooms, and
is refused as a spectator.

**Presence** is in memory only, and visible to friends only. A long poll of
`/events` or a room heartbeat (for everyone in the room) keeps an account online
for 70 s; `game` comes from `PUT /presence`, else from the room. `appear_offline`
is stored, and hides both. `away` (0.3.101) keeps the account online for its
friends but says not to expect a quick answer; it is never stored and ends with
`"away": false` or when the account goes offline. Friends get `friend_presence`
(`{"username", "server"?, "online", "game"?, "away"?}`) when any of it changes.
Older servers and clients leave `away` out and ignore it, so they work together;
friends of other servers, once they exist, get it the same way as `online`.

Limits: `[limits] max_friends`, `friend_requests_per_hour`; at most 200
unanswered requests and 1000 blocks per account.

## Online parties

Feature `party`. Friends on other devices play together: the
launcher's *Who plays?* adds them to its party, the leader starts a game, and
the room the leader hosts reaches the others, whose launchers join it with
their own local players ([launcher](launcher.md#online-party)). In memory
only, like rooms; all routes are 👤 and for accounts of this server.

| Method | Path | Description |
|---|---|---|
| GET | `/party` | the caller's `PartyInfo` `{"id", "leader", "members": [{"username", "players": [names], "games": [ids], "device"}], "invited": [names]}`, or `null` |
| POST | `/party/invite` | `{"username"}`: a friend (not one who blocked you); makes the party with the caller as leader when it has none; only the leader asks. `party_invite` to them. At most 12 members and open invitations |
| POST | `/party/{id}/join` | accept: only with an invitation; leaves any other party |
| POST | `/party/{id}/decline` | body `{}` |
| PUT | `/party/me` | `PartyUpdate` `{"players", "games", "device"}`: what this device brings (names of its players, the games it can play) |
| POST | `/party/start` | `{"game", "warp"}`, leader only: the next room the leader hosts for that game within 5 minutes goes to the others as `party_room`, once. Rooms a game hosts by itself later (an online warp inside the games) are not sent |
| POST | `/party/leave` | `{}` leaves (the leader leaving ends the party); `{"username"}`: the leader takes a member out or withdraws an invitation |

A member that stops polling `/events` for 90 s is dropped; a party ends when
its leader goes or nobody but the leader is left and nobody is asked.
Invitations last 10 minutes.

## Game files between devices

A device offers the player's own copy of a game's files (a `[[data]]` source
it found) to the other devices of the same account; they fetch the files
straight from it ([launcher](launcher.md#game-files-to-another-device)). The
server never sees the files: offers are in memory only and shown to the same
account's other devices, nobody else. All routes are 👤.

| Method | Path | Description |
|---|---|---|
| PUT | `/transfers/{id}` | make or renew an offer; `id` 16–64 of `[A-Za-z0-9_-]`, chosen by the sender. Body `TransferOffer` `{"game", "data", "label"?, "name", "kind": "file"\|"zip", "size", "sha256", "addrs": ["ip:port"], "key": hex AES-256, "device"?}` → the offer with `expires_in` (300 s). `400` unless the game has that `[[data]]`, `403` if another device made the offer. At most 8 per account, 120 PUTs an hour |
| GET | `/transfers?game=` | the offers of the account's other devices (not the caller's own), `game` optional |
| DELETE | `/transfers/{id}` | the device that made it withdraws it |
| PUT | `/transfers/wants/{game}/{data}` | this device misses files of a requirement it received before (its `copy` list grew). Body `TransferWant` `{"missing": ["copy line"], "device"?}` → the want with `game`, `data`, `expires_in` (24 h). `400` unless the game has that `[[data]]`; at most 16 per account, 120 PUTs an hour. The account's other devices that have the files offer them again by themselves |
| GET | `/transfers/wants` | the wants of the account's other devices |
| DELETE | `/transfers/wants/{game}/{data}` | this device withdraws its want (it has the files now) |

## Achievements

Feature `achievements`. Client-reported, offline ones later, so they are not
proof of anything, and nothing ranked depends on them.

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/games/{game}/achievements` | 👤 | `{"id", "at"?: <unix seconds>, "progress"?: <n>}` → `{"game", "id", "unlocked", "progress"?}`. Idempotent: the earliest time wins, whenever it arrives. `at` absent or 0 means now, later than now counts as now. `404` for an id the game's [`[[achievements]]`](descriptors.md#achievements) does not list. 1000 per account and hour. `progress` (0.3.92, feature `achievement_progress`; older servers would take it as an unlock) is for an achievement with a `goal` (`400` without one): the highest value is kept, and reaching the goal earns it at `at`; below it `unlocked` stays 0. An unlock without `progress` earns it outright |
| GET | `/accounts/{username}/achievements?game=` | — | `{"username", "achievements": [{"game", "id", "unlocked", "progress"?}], "progress": [...], "points", "showcase": [{"game", "id"}]}`, public like a profile. `achievements` is what is earned (newest first); `progress` (0.3.92) the achievements with progress not earned yet; `points` the sum of the descriptors' `points` of what is earned; `showcase` the player's choice, in order |
| PUT | `/accounts/me/achievements/showcase` | 👤 | `{"achievements": [{"game", "id"}]}` (0.3.92): replaces the showcase on the profile; at most 5, each earned, none twice (`400` otherwise); `[]` clears it |
| GET | `/games/{game}/achievements/stats` | — | `{"game", "players", "earned": {id: count}}` (0.3.92): `players` counts the accounts with any achievement or progress in the game, `earned` how many earned each id (ids nobody has are left out). Rarity is `earned[id] / players` |
| GET | `/games/{game}/achievements/leaders?limit=` | — | `[{"rank", "username", "points", "earned"}]` (0.3.94, feature `achievement_leaders`): the best collectors, for public pages. Ordered by the points of what each earned (the descriptors' `points`; a game without points ranks by the number earned), the same points share a rank (1, 1, 3); players without an earned achievement are not listed. `limit` 1 to 500 (100) |

## Replays

Feature `replays`; the file format and the types are in
[`crates/protocol/src/replay.rs`](../crates/protocol/src/replay.rs). Ids are 32 hex
characters: `/replays/{id}` with 64 is a [leaderboard file](#leaderboards).

| Method | Path | Auth | Description |
|---|---|---|---|
| POST | `/games/{game}/replays?duration_ticks=&winner=` | 👤 | upload; body = the `.wzreplay` file → `ReplayInfo`. The same file again answers with the same replay. Guests of other servers get `403`. `winner` (0.3.94): the winning seats, comma-separated (`0,2`), seats of the header (`400` otherwise) |
| GET | `/games/{game}/replays?before=&limit=` | optional | yours (uploaded, or you played), plus public ranked ones: `[ReplayInfo]`, newest first; `limit` 1 to 200 (100), `before` = `created` of the last one seen |
| GET | `/replays/{id}?token=` | optional | `ReplayInfo`: for its players, with the share token, or if ranked; `404` for anybody else |
| GET | `/replays/{id}/file?token=` | optional | the file, with participants stripped (`x-warpzone-sha256`), under the same rule; its download name ends in the game's `[replays] extension` (0.3.100), else `.wzreplay` |
| POST | `/replays/{id}/share` | 👤 player | `{"revoke"?: bool}` → `{"token"}`, `null` after revoking. Any player of the match; one token per replay, so a second call returns the same one |
| DELETE | `/replays/{id}` | 👤 uploader or ⚖ | delete it |

`ReplayInfo` = `{"id", "game", "version", "owner", "ranked", "visibility":
"participants" | "public", "share_token"?, "sha256", "size", "created",
"duration_ticks", "parent"?, "parent_tick"?, "match_id"?, "players": [{"seat",
"account"?, "name"}], "winner"?, "map"?, "mode"?, "queue"?, "season"?,
"duration_s"?, "metadata"?}`. `share_token` is only shown to the players.
The fields after `players` (0.3.94, feature `replay_details`) are there when
known: `winner` the winning seats — of a rated ladder match from its result,
otherwise as the upload's `?winner=` said; `map`, `mode` and `metadata` (the
room's, `RoomInfo::metadata`) from the header; `queue` and `season` of a
ranked replay's match; `duration_s` is `duration_ticks` over the header's
`tick_rate` (whole seconds; replays stored before 0.3.94 have none). Staff can read
every replay, to act on reports (`POST /reports`, target `replay:<id>`).

**What the server takes from an upload.** Everything comes from the header except
`duration_ticks` and `winner`. The header must be valid and of this `{game}`.

* Participants are stripped from the stored file and kept in the database, so
  account deletion only touches the database, and names in an upload are never
  read: an account's name is its username, a seat without one shows as `bot` or
  `guest`, and a deleted account's as `deleted player`.
* The uploader must be a participant.
* `ranked` needs the `match_id` of a finished match of this game that the
  uploader played in (`409` while it is open, because a replay of a game still being played
  would be public), and only that match's players as participants. This is what
  makes a replay public: outside ranked matches, a claimed participant cannot be
  checked, so it is stored as claimed, unless that account blocked the uploader.

**Limits**: `[limits] max_match_replay_kb` (20480, `413`), `replay_quota_mb` per
account (512, `413`), `replays_per_account_per_day` (50, `429`, refused uploads do
not count), `replay_store_gb` in total (10, `507 store_full`).

## Sync

Settings, progress and savegames of an account, per game (feature `sync`;
how games use it: [integration guide](integration.md#sync); the client side
is `warpzone_core::sync`, types in
[`crates/protocol/src/sync.rs`](../crates/protocol/src/sync.rs)). All routes
are 👤 and only see the caller's own data; `{game}` must be a game the server
knows.

| Method | Path | Description |
|---|---|---|
| GET | `/sync/{game}?since={rev}` | `SyncState` `{"game", "rev", "entries": [SyncEntry], "blobs": [SyncBlob], "usage"}`: entries written after `since` (deleted ones as `"value": null`; `since=0` lists only live entries), every blob, storage used and allowed |
| POST | `/sync/{game}/kv` | `{"entries": [KvWrite], "device"?}` → `{"rev", "results": [KvResult]}` |
| PUT | `/sync/{game}/blobs/{name}` | upload a savegame; body = the bytes, headers below → `BlobWriteResponse` |
| GET | `/sync/{game}/blobs/{name}` | download (`application/octet-stream`, `x-warpzone-sha256`) |
| DELETE | `/sync/{game}/blobs/{name}` | `X-Base-Rev` optional: only if that is still the blob's revision → `BlobWriteResponse` |

**Revisions.** Every write bumps a revision counter of the (account, game);
each key and blob carries the revision that wrote it (`rev`). A client sends
the revision its value is based on (`base_rev`, 0 = it never saw the key). If
the server's revision of that key differs, the write is a **conflict**:
nothing changes and the answer carries the server's value, for the player to
decide. Writing exactly what the server has is always `ok` (retries are
safe). `"force": true` (`X-Force: 1` for blobs) overwrites — after the player
chose to keep their own. `updated_at` is the writer's clock, only shown to
players; `device` names the writer ("Steam Deck").

```json
POST /api/v1/sync/my-game/kv
{"device": "steamdeck",
 "entries": [{"key": "progress", "value": {"level": 4}, "base_rev": 12, "updated_at": 1792810000},
             {"key": "options", "value": null, "base_rev": 3, "updated_at": 1792810000}]}
→ {"rev": 13,
   "results": [{"key": "progress", "status": "ok", "rev": 13},
               {"key": "options", "status": "conflict", "rev": 9,
                "server": {"key": "options", "value": {"music": 0.2}, "rev": 9, "updated_at": 1792800000, "device": "desktop"}}]}
```

Each entry is `ok`, `conflict` or `rejected` (with `message`: invalid key,
value too large, over the game's quota) on its own; all stored entries of a
batch share one new revision. At most 256 entries per batch.

**Keys** are 1–128 characters of `A-Z a-z 0-9 . _ - / :`. Keys starting with
`_wz.` are Warpzone's: `_wz.prefs` (`{"download": "ask"|"always", "upload":
"ask"|"always"}` — the player's answers to the sync prompts, for all their
machines; checked by the server), `_wz.warp` (warp mode state) and
`_wz.player` (the account's player settings for the game).

**Blob upload headers**: `X-Sha256` (hex SHA-256 of the body, required),
`X-Meta` (JSON `{"title", "playtime", "progress", "updated_at", ...}`, ≤ 4 KiB,
non-ASCII escaped as `\uXXXX`), `X-Base-Rev`, `X-Force`, `X-Device`. Blob
names are 1–64 characters of `A-Z a-z 0-9 . _ -`, not starting with a dot.
`BlobWriteResponse` = `{"status": "ok"|"conflict", "rev", "blob"?: SyncBlob}`
(after a conflict, `blob` is the server's). `SyncBlob` = `{"name", "sha256",
"size", "meta", "rev", "updated_at", "device"?}`.

**Limits**: a value ≤ 64 KiB, all keys and values of one (account, game) ≤
1 MiB; savegames ≤ `[sync] blob_max_mb` (32) each and ≤ `blob_quota_mb` (64)
for all games of an account (`413 too_large` beyond either). Writes are
limited per account (`[sync] writes_per_minute`, `blob_uploads_per_hour`;
`429`). Blobs are stored content-addressed in `<data_dir>/sync-blobs/`.

## Website routes

`/`, `/games/{id}`, `/games/{id}/mods/{name}`, `/join/{room}` (invite
landing page; the `#secret` stays in the browser; `?as=spectator`, 0.3.94,
makes it a link to watch: the button opens
`warpzone://join/{room}?as=spectator#…`, which the launcher and games from
0.3.94 open as a spectator), `/replay/{id}` (0.3.94: what the replay is, a
button that opens `warpzone://replay/…` in the launcher, which downloads it
and starts the build that plays it back, and the file to download; a share
token goes in the fragment, `/replay/{id}#<token>`), `/warpzone-game` (the
recommended features, from `docs/warpzone-game.md`, with every game's
`[features]`), `/for-ai-agents` and `/for-ai-agents.md` (`docs/for-ai-agents.md`),
`/legal` (what is stored, who sees it, how to delete it, with `legal_email`),
`/download` (the launcher for every platform), `/download/{platform}` (a redirect
to its newest build), `/llms.txt` (where AI agents start), `/static/style.css`,
`/static/logo.svg`.
