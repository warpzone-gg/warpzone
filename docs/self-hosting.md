# Self-hosting: run your own ecosystem

Everything in Warpzone is open source (MIT). You can run an
instance for your own games, your community or your LAN party — with your own
descriptors, moderators and website — and ship the launcher and library
pointed at it.

* [What you need](#what-you-need)
* [Quick start with Docker](#quick-start-with-docker)
* [Reverse proxy and TLS](#reverse-proxy-and-tls)
* [Configuration](#configuration)
* [Games, staff, the website](#games-staff-the-website)
* [Pointing clients at your instance](#pointing-clients-at-your-instance)
* [Operations](#operations)
* [Without Docker](#without-docker)
* [A private LAN instance](#a-private-lan-instance)

## What you need

* A machine reachable from the internet with a public IPv4 address — ideally
  IPv6 too (many home connections behind DS-Lite/CGNAT only connect directly
  over IPv6). The server is light: about 20 MB of RAM and almost no CPU;
  relayed traffic is the only real cost (capped by configuration).
* A domain name for HTTPS (`warpzone.example.org`).
* **One UDP port open** (default 3478) for STUN and the relay, on IPv4 and
  IPv6, plus HTTPS (443) through your reverse proxy.
* Docker with Compose, or any Linux machine for the static binary.

## Quick start with Docker

```sh
git clone https://github.com/warpzone-gg/warpzone
cd warpzone/deploy
cp env.example .env                                 # version + its SHA-256
cp config/server.example.toml config/server.toml    # public_url, udp_public
cp config/staff.example.toml  config/staff.toml     # your moderator key
mkdir -p config/games && cp ../games/*.toml config/games/   # or your own
mkdir -p data && sudo chown 10001:10001 data
docker compose up -d --build
curl -s http://127.0.0.1:2998/healthz               # ok
```

`.env` holds `WARPZONE_VERSION` and `WARPZONE_SHA256` (from the release's
`SHA256SUMS`, line `warpzone-server-<version>-x86_64-linux-musl`);
`Dockerfile.release` downloads that binary and checks it. Alternatives:
`Dockerfile.local` (a binary you built) and `Dockerfile` (build from source:
`docker build -f deploy/Dockerfile -t warpzone-server .` from the repository
root).

The compose file uses **host networking on purpose**: STUN must see each
client's real address, and Docker's port publishing (its userland proxy, for
IPv6 in particular) would replace it with the proxy's — NAT traversal would
then silently fail for everyone. The container runs as an unprivileged user
with a read-only root filesystem, no capabilities and a memory cap; it only
writes `data/`.

## Reverse proxy and TLS

The daemon speaks plain HTTP on `http_listen` (default `127.0.0.1:2998`).
Put a TLS reverse proxy in front: [`deploy/nginx/warpzone.conf`](../deploy/nginx/warpzone.conf)
is a complete nginx example (certbot `--nginx` can manage the certificate).
Things that matter:

* `client_max_body_size` above your largest mod limit and `max_match_replay_kb`
  (uploads).
* `proxy_read_timeout` above 30 s — `/api/v1/events` is a long poll.
* `X-Forwarded-For` set, and `trust_forwarded_for = true` in the config, so
  rate limits apply per client and not to the proxy.

Caddy equivalent:

```text
warpzone.example.org {
  request_body { max_size 80MB }
  reverse_proxy 127.0.0.1:2998 { flush_interval -1 }
}
```

## Configuration

`config/server.toml` ([example](../deploy/config/server.example.toml)):

| Key | Default | Meaning |
|---|---|---|
| `name` | `Warpzone` | shown on the website and in `/info` |
| `public_url` | — | your HTTPS URL, no trailing slash |
| `http_listen` | `127.0.0.1:2998` | HTTP listener behind the proxy |
| `udp_listen` | `[::]:3478` | UDP socket; `[::]` is dual-stack |
| `udp_public` | from `public_url` | UDP endpoints clients use; list literal `ip:port` per family when DNS has no AAAA but the host has IPv6 |
| `data_dir` | — | database, server key, mod archives, replays, match replays, synced savegames |
| `games_dir` | — | descriptors, re-read on change |
| `staff_file` | — | moderators/reviewers/blocked words, re-read on change |
| `notify_url` | none | plain-text POST per mod submission and report (any push-notification URL that takes one works) |
| `trust_forwarded_for` | `false` | use `X-Forwarded-For` (only behind your proxy) |
| `launcher` | none | release source for the launcher's download buttons and updates (same shape as a descriptor's `[install]`, so `hosted = true` works) |
| `publish_token_file` | none | file with the Bearer token of `wz publish`, at least 16 characters, re-read on every request. Without it, publishing is off. `games_dir` must be writable to take descriptors |
| `source_url` | the project | where the website links for source and docs, also beside the launcher's downloads |
| `legal_email` | none | contact shown on the built-in `/legal` page, which every footer then links |
| `public_games` | all | the public games: without the beta key a request sees only these, everywhere (see [Public games and a private beta](#public-games-and-a-private-beta)) |
| `beta_key_file` | none | file with the beta key that shows every other game (header `X-Warpzone-Beta-Key`, cookie `wz_beta`), at least 16 characters, re-read every minute |
| `beta_path` | none | e.g. `"/k/"`: the proxy also serves the beta under `<public_url><beta_path><key>/` and marks it `X-Warpzone-View: private`; answers to such requests keep the path in their links |
| `release_files_at` | `["https://github.com/"]` | where a hosted release's files may lie instead of on this server (`wz publish --files-at`, 0.3.94): URL prefixes; under `https://github.com/` only a release's download addresses |
| `game_publish_tokens` | `{}` | game id → `"sha256:<hex>"` of a token that publishes only that game (a game's own CI) |
| `game_renames` | `{}` | old game id → new id: once the new descriptor is there, players' data moves over and launchers move their local saves (`GET /api/v1/renames`) |
| `launcher_beta` | none | a second launcher channel (`wz publish @launcher-beta`), served instead of `launcher` to requests through `beta_path` |
| `launcher_public_since` | none | first `launcher` version anybody may download; older ones only with the beta key |
| `legal_url` | none | your own legal page: footers link it instead of the built-in one |
| `feedback` | kept only | player feedback from `POST /api/v1/feedback`, see below |
| `catalog` | none | game descriptors fetched from GitHub, see below |
| `federation` | off | working together with other Warpzone servers, see below |
| `fault_reports` | none | `{ url = "…", project = "warpzone" }`: the server's own faults (500s, errors in background jobs, a failed start, panics) as a JSON POST each, with the project, `"kind": "bug"`, `title`, `detail` and `source`; identical faults once per 6 h, at most 20 per hour |

The built-in `GET /legal` always exists: what the server stores and why, who can
see it, how to delete it and how to report content without an account. It shows
`legal_email` and no other contact details, and describes the service as a
personal project. Read it before you rely on it: if that does not describe your
instance, or your jurisdiction asks for more (an imprint, for one), use `legal_url`.

`[feedback]` — crashes, problems and ideas players and games send. Every
report is kept in the database (`wz feedback`, `GET /moderation/feedback`) for
180 days from when it first came in, pruned at start-up and daily;
with `url`, each new one is also passed on as a JSON POST with `kind`
(`"bug"` or `"feature"`), `title`, `detail`, `source` and the project (in the
field named by `PROJECT_FIELD` in
[`crates/server/src/config.rs`](../crates/server/src/config.rs)) — the same
shape as `fault_reports`, so one receiver (an issue tracker bridge, a chat
webhook, your own queue) can take both:

| Key | Default | Meaning |
|---|---|---|
| `url` | none | where new reports go; keep it in this file if it is secret |
| `project` | `"warpzone"` | the project of feedback about Warpzone itself |
| `projects` | `{}` | game id → project, e.g. `{ my-game = "my-project" }`, for receivers that sort by project; a game without an entry is sent with its id as the project |
| `per_ip_per_hour` | 10 | reports one address may send |
| `forward_per_hour` | 30 | reports passed on per hour in total; the rest are only kept |
| `forward_after_s` | 90 | seconds a new report waits before it is passed on, so the files the game sends right after it (0.3.98) are named in it |

A report may carry files (a picture, a log, a replay: 6 files, 16 MiB each,
24 MiB in all), stored under `data_dir/feedback/<id>/` for 30 days and 1 GiB for
all reports together; the publish token of the report's game reads them
(`wz feedback files <id>`).

`[catalog]` — descriptors (and their art) fetched from a GitHub repository
and merged with `games_dir`, so a descriptor committed there is live within
minutes, without a deploy. There is no sync at all without this section. Every file is validated exactly like `games_dir`
(`warpzone-server check-games`); one that fails is left out and named in
`GET /api/v1/catalog`. **Local files win**: a descriptor in `games_dir`
replaces the catalog's copy with the same id (that is how you pin or
override a game), and single `files` replace the directory's.

```toml
[catalog]
github = "warpzone-gg/warpzone"   # owner/repo
branch = "main"
path = "games"                    # <id>.toml and art/<id>.jpg
refresh_minutes = 5
# Games that keep their descriptor in their own repository (default branch):
files = ["example-org/my-game/packaging/warpzone/my-game.toml"]
# token_file = "/config/github-token"   # optional: private repositories
```

| Key | Default | Meaning |
|---|---|---|
| `github` | `warpzone-gg/warpzone` | repository holding the descriptor directory |
| `branch` | `main` | |
| `path` | `games` | directory in the repository: `<id>.toml`, `art/<id>.jpg` (JPEG, ≤ 4 MiB) |
| `refresh_minutes` | 5 | how often to look |
| `files` | `[]` | `owner/repo/path/<id>.toml` each, read from the repository's default branch |
| `token_file` | none | file with a GitHub token, sent with every catalog request |

How it fetches: the directory comes as the branch's tarball from
`codeload.github.com` and single files from `raw.githubusercontent.com`,
both with `If-None-Match`, so an unchanged repository costs a few tiny
requests and none of GitHub's 60 anonymous API calls per hour (the release
checks need those). What was accepted is kept in `data_dir/catalog/`: a
restart without GitHub, an unreachable GitHub or a broken push keep the last
good copy; a directory that suddenly holds no descriptors at all is treated
as a mistake and ignored. A game removed from the repository disappears at
the next refresh. `GET /api/v1/catalog` shows the source, the commit in use,
the last check and error, the accepted games, rejected files with the
reason, and where every served game came from (`local`, `file`, `catalog`);
`/api/v1/info` lists the feature `catalog`.

`[limits]`:

| Key | Default | Meaning |
|---|---|---|
| `max_room_players` | 64 | upper bound for any game (a descriptor may ask for up to 256). A room is a star around the host, which sends every guest's traffic itself; a relayed guest also uses `relay_kbps`. Raise it when your players' games are light enough |
| `max_metadata_bytes` | 1024 | room metadata size |
| `rooms_per_account` | 3 | rooms one player may host at once |
| `mod_store_gb` | 10 | total size of all stored mod archives |
| `relay_kbps` | 2000 | relay bandwidth per channel and direction |
| `kept_releases_mb_per_game` | 2048 | files of older hosted releases kept for their rules number ([hosted releases](descriptors.md#hosted-releases)) |
| `relay_total_mbps` | 100 | relay bandwidth for the whole server |
| `registrations_per_ip_per_day` | 5 | new usernames per address |
| `logins_per_ip_per_minute` | 30 | |
| `code_guesses_per_ip_per_minute` | 10 | join and link codes |
| `uploads_per_account_per_day` | 10 | mod versions |
| `reports_per_account_per_day` | 20 | |
| `max_replay_kb` | 512 | leaderboard replay files |
| `max_match_replay_kb` | 20480 | one match replay (`.wzreplay`) |
| `replay_quota_mb` | 512 | match replays one account keeps on the server |
| `replays_per_account_per_day` | 50 | match replay uploads |
| `replay_store_gb` | 10 | all match replays together |
| `max_friends` | 200 | friends of one account |
| `friend_requests_per_hour` | 20 | friend requests one account sends (and friend codes it tries) |

`[sync]` — settings, progress and savegames players sync to their account
([api](api.md#sync)). Key/value data is limited to 64 KiB per value and
1 MiB per account and game; savegames are files in `data_dir/sync-blobs/`
(include it in backups with the database):

| Key | Default | Meaning |
|---|---|---|
| `blob_quota_mb` | 64 | savegames of all games of one account |
| `blob_max_mb` | 32 | one savegame |
| `writes_per_minute` | 60 | sync writes (batches, uploads, deletions) per account |
| `blob_uploads_per_hour` | 60 | savegame uploads per account |

Uploads stream to disk, so big limits cost the server disk, not memory;
clients allow a savegame transfer 60 s plus 1 s per 128 KiB
(`warpzone_core::api::transfer_time`). warpzone.gg sets
`blob_max_mb = 512`, `blob_quota_mb = 1024`, `blob_uploads_per_hour = 3000`,
`writes_per_minute = 300`, enough for a game world of a hundred MB or more
synced as one savegame per region file.

`[federation]` — rooms, the room browser, join codes and invites across
servers; players of other servers join your rooms as guests `name@their-server`
([design and every limit](federation.md)):

```toml
[federation]
enabled = true
# seeds = ["https://warpzone.gg"]   # empty: the servers in known_servers.json
```

That is the whole setup: your server introduces itself to its seeds, they
check it by fetching `public_url` (so it must be reachable over HTTPS from
the internet, and be an origin like `https://play.example.org`, without a path), and gossip spreads it to everybody else. The other keys
(`gossip_interval_secs`, `fanout`, `stale_after_secs`, `drop_after_secs`, `max_servers`,
`max_servers_per_ip`, `max_new_per_exchange`, `verify_per_round`,
`probe_per_round`, `rooms_refresh_secs`, `max_rooms_per_server`,
`exchanges_per_ip_per_minute`, `code_lookups_per_peer_per_minute`,
`guests_per_server_per_day`, `guests_per_day`, `guests_per_ip_per_day`, `guest_ttl_days`) have
defaults that suit a public server; `allow_insecure_http` and
`allow_private_addresses` are for tests and LANs only. Known servers are kept
in `data_dir/federation.json`.

## Games, staff, the website

* **Games**: put [descriptors](descriptors.md) into `games_dir`. Use the
  project's (`games/`), write your own, or mix. Changes apply within a minute.
  Or let `[catalog]` fetch them from a repository (above) and keep only
  your overrides in `games_dir`.
* **Staff**: generate a key on your machine (`wz whoami` creates one and
  prints it) and put it into `staff.toml` under `moderators`. See
  [moderation](moderation.md).
* **Website**: the start page lists your games with download buttons from
  their GitHub releases, open rooms, ladders, leaderboards and mods. Style and
  logo are compiled in (`site/`); fork and rebuild to change them.
* **Server key**: created in `data_dir/server.key` on first start. It signs
  join tickets; keep it with your backups (a new key only means that tickets
  issued before the change stop working).

## Pointing clients at your instance

* **At run time**: `WARPZONE_SERVER=https://warpzone.example.org` for the
  launcher, `wz` and every game; the launcher also has a server field in
  Settings; games can pass `server` in `wz_config`.
* **At build time** (your own launcher and library builds):
  `WARPZONE_DEFAULT_SERVER=https://warpzone.example.org cargo build --release`.
  The project's own builds default to `https://warpzone.gg`.
* Players' identities are per instance: the same device key can register on
  several instances; usernames, ratings and mods are separate. With
  [federation](federation.md) on, players of other servers still join your
  rooms (as guests `name@their-server`), and yours join theirs.
* **Moving to another domain**: keep the server key, and get the new URL
  into the signed [`known_servers.json`](federation.md#known_serversjson)
  (with the old one as an alias) — clients that still have the old URL then
  use the new one.

## Operations

* **Health**: `GET /healthz` (`ok`), `GET /api/v1/stats` (rooms, players,
  relay channels and bytes, STUN requests, uptime). The compose file has a
  health check.
* **Logs**: stderr, one line per event; `WARPZONE_LOG=debug|info|warn`.
  The server itself does not log client IP addresses; a reverse proxy in front
  of it usually does, so state that in your privacy page or turn it off.
* **Backups**: everything persistent is in `data_dir`: `warpzone.db` (SQLite
  in WAL mode — back up with `sqlite3 warpzone.db ".backup copy.db"` or stop
  the container briefly), `blobs/` (mod archives), `sync-blobs/` (synced
  savegames), `replays/` (leaderboards), `match-replays/`, `server.key`.
* **Upgrades**: set the new `WARPZONE_VERSION`/`WARPZONE_SHA256` in `.env`,
  `docker compose up -d --build`. The schema migrates itself. Rooms in
  progress are dropped; clients host again.
* **Capacity**: rooms and relay channels are in memory (bytes each); SQLite
  handles thousands of matches per hour. Relay bandwidth is the limit to
  watch — `relay_total_mbps` caps it.

## Without Docker

```sh
curl -LO https://github.com/warpzone-gg/warpzone/releases/download/v0.1.0/warpzone-server-0.1.0-x86_64-linux-musl
sha256sum warpzone-server-0.1.0-x86_64-linux-musl   # compare with SHA256SUMS
install -m 755 warpzone-server-0.1.0-x86_64-linux-musl /usr/local/bin/warpzone-server
warpzone-server --config /etc/warpzone/server.toml
```

A systemd unit:

```ini
[Unit]
Description=Warpzone server
After=network-online.target

[Service]
ExecStart=/usr/local/bin/warpzone-server --config /etc/warpzone/server.toml
DynamicUser=yes
StateDirectory=warpzone
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
NoNewPrivileges=yes
MemoryMax=256M
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

(with `data_dir = "/var/lib/warpzone"`). The binary is static (musl) and
also available for aarch64.

## A private LAN instance

The whole platform can run on one small machine at home, reachable from the local
network and nowhere else, with no GitHub involved: games and the launcher are
[hosted releases](descriptors.md#hosted-releases), and launchers on computers and
on Android phones update from it. A static armv7 binary, its config and one
systemd unit are enough on a Raspberry Pi 4.

* **What keeps it private is the address it binds.** `http_listen` and
  `udp_listen` name the LAN address itself, so nothing listens on loopback, on other
  interfaces or on IPv6. No router or firewall setting is involved. As long as
  nothing forwards the ports to it, it is not reachable from outside.
* **Plain HTTP.** Nothing is encrypted, including the publish token. Anyone on
  the network can read it and can tamper with downloads, which matches
  [what hosted releases trust](descriptors.md#hosted-releases): use this on a network
  you trust.
* **LAN builds** get their server at build time:
  `WARPZONE_DEFAULT_SERVER=http://192.168.178.10:2998 WARPZONE_FEDERATION=off`
  (best in a target directory of their own). `WARPZONE_FEDERATION=off`
  drops the known-servers refresh and the server lists from the build. Such a build
  checks for updates every 5 minutes. On Android see
  [LAN preview build](launcher.md#android).
* **GitHub**: leave out `[catalog]` and `[federation]`, which are off unless
  named, and use hosted releases for everything: the server then makes no
  outgoing request at all. If a game does name a GitHub repository that answers
  404 or cannot be reached, its release check logs a warning and tries again.
* **The launcher on a phone**: open `http://<server>/download` in the phone's
  browser and tap Android. `/download/android` and `/download/linux` always lead
  to the newest build. The browser needs permission to install apps.
* **Publishing**: the file in `publish_token_file` holds the token (mode 600,
  never in git); games made with `scripts/new-game.sh` publish with
  `scripts/publish-preview.sh`. To remove a game, delete its descriptor from
  `games_dir` and its folder under `data_dir/releases/`, then restart.
* **The SD card**: `WARPZONE_LOG=warn` keeps the log nearly silent, and SQLite's
  defaults are fine. Files are synced to disk only when a release is uploaded.
* **Backups**: `data_dir/releases/` belongs in them too. It only grows, because
  replays need exact old builds.

## Public games and a private beta

A server (0.3.77 or later) can show some games to everybody and the rest only
to people with a key. This is how warpzone.gg runs.

```toml
public_games = ["my-game", "other-game"]
beta_key_file = "/config/beta-key"
```

* **Without the key** a request sees only `public_games`: the game list and
  every game's API (descriptor, releases, changelog, downloads, rooms, joins,
  ladders, leaderboards, achievements, mods, sync, replays, transfers, tiles,
  art), the website (start page, game pages, `/warpzone-game`, `/llms.txt`)
  and players' profiles. Every other game answers 404, as if it did not
  exist. Accounts are open to everybody: public online play needs them.
* **With the key** — the header `X-Warpzone-Beta-Key: <key>` (launchers and
  games: Settings → Beta key, kept in `<home>/beta-key` for every Warpzone
  program of the user, see `warpzone_core::beta`), or the cookie `wz_beta`
  (the website's `/beta` page, which checks the key with `/api/v1/info`
  first) — everything is there. `GET /api/v1/info` answers `"beta": true` or
  `false` on such a server.
* **An access path** (optional, `beta_path = "/k/"`): a proxy that serves the
  server under `https://<host>/k/<key>/` too, strips the prefix and sends
  `X-Warpzone-View: private` (trusted only with `trust_forwarded_for`) lets
  programs built with that URL as their default server in without a header.
  Answers to such requests keep the path in every link (`public_url` in
  `/info`, release asset URLs), and their launcher updates come from
  `[launcher_beta]` when it has a release.
* **Publishing**: the main token (`publish_token_file`) publishes every game
  and the launcher; a token in `game_publish_tokens` publishes only its own
  game, for that game's CI. `wz publish-token`-style hashes:
  `printf %s "$TOKEN" | sha256sum`, written as `"sha256:<hex>"`.
* **The launcher's two channels**: `[launcher]` is the public build,
  `[launcher_beta]` the build with the access path in its default server, so
  launchers that were installed with it keep it across updates.
  `launcher_public_since` keeps older `[launcher]` builds (from before the
  split, with the key inside) to the beta.

The proxy marks requests under the access path `X-Warpzone-View: private` and
every other request `X-Warpzone-View: open`, so that no client can claim the
path with a header.
