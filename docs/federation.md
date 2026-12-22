# Federation

Any number of Warpzone servers work together. A player keeps one home server
(where their username lives) and can still see, join and play in rooms on
every other server; a new server joins the network by being pointed at one
server it knows. There is no central registry.

This page is the design and the reference: what servers exchange, how a
player of one server gets into a room on another, what a hostile server can
and cannot do, and the signed `known_servers.json` every client starts from
(roadmap items 4 and 6).

```text
            gossip (signed descriptors, verified by dial-back)
   ┌──────────────┐  ◀──────────────────────────────▶  ┌──────────────┐
   │  server A    │                                    │  server B    │
   │  (home of    │ ── rooms of B (cached) ──────────▶ │  room R      │
   │   Alice)     │ ── "who has code K7QM3X?" ───────▶ │  hosted by   │
   └──────▲───────┘                                    └──▲───────────┘
          │ 1. list / resolve code                        │ 3. log in with the device key,
          │ 2. "vouch for me towards B" (assertion)       │    become guest alice@a.example,
          │                                               │    join R, get B's ticket
        Alice's client ───────────────────────────────────┘
```

## Principles

* **A server is its key.** The Ed25519 key in `data_dir/server.key` (the one
  that already signs join tickets) identifies a server. Its URL is a claim
  that is checked by fetching it (*dial-back*), so the domain's TLS
  certificate is the proof that a key really serves that URL.
* **Players keep their device key.** Accounts stay per server. On a foreign
  server a player is a **guest account** `name@home` (for example
  `alice@warpzone.gg`), created the first time they log in there, on the word
  of their home server. A player who registered on that server too simply
  logs in as that account.
* **Rooms stay where they are.** A room lives on the server where it was
  hosted; that server issues every ticket for it and relays for it. Other
  servers only *show* it. Joining means talking to the room's server
  directly.
* **Nothing new to run.** Federation is a few routes and one background task
  in `warpzone-server`, switched on with `[federation] enabled = true`.
* **Additive.** Old clients and old servers keep working: new routes, new
  optional fields, the old invite format.

## Server identity: signed descriptors

`GET /api/v1/federation/self` returns the server's **descriptor** as a signed
token, the same format as join tickets:

```text
base64url(json) "." base64url(ed25519 signature over "warpzone-server-v1\n" || json)
json: {"v":1, "key":"<hex>", "url":"https://b.example", "name":"...", "version":"0.1.12",
       "udp":["b.example:3478"], "features":["rooms","codes","guests"],
       "issued":<unix>, "expires":<unix, issued + 7 days>}
```

The token is self-signed by `key`. That proves only that the holder of `key`
made it; the `url` is verified separately:

**Dial-back.** A server accepts a descriptor for URL *U* only after it fetched
`U/api/v1/federation/self` itself (no redirects) and got a validly signed,
unexpired descriptor whose `url` is exactly *U*. Whatever key *U* serves is
the key of *U*. A server that claims somebody else's URL therefore gets
nowhere: the dial-back reaches the real owner and returns the real key.

URL rules for peers: an **origin** — `https://host[:port]`, no path, user
info or query (`allow_insecure_http` for tests and LANs). Guest names,
invites and room references carry only `host[:port]`, so a path would let a
second "server" on the same host pass as the first. The host must not
resolve to a loopback, private, link-local, CGNAT, multicast or unspecified
address (`allow_private_addresses` for tests and LANs), checked on **every**
connection by the HTTP client's resolver, so neither gossip nor a peer that
later points its name elsewhere (DNS rebinding) can make a server probe its
own internal network.

## Gossip

Every server keeps a list of **peers**: verified descriptors plus when it
last reached each one itself (`last_ok`).

| Route | Who calls it | What |
|---|---|---|
| `GET /api/v1/federation/self` | servers (dial-back, probes) | my signed descriptor |
| `GET /api/v1/federation/servers` | anyone (clients, websites, servers) | `{"self": token, "servers": [{"descriptor": token, "last_ok": unix}]}` — live peers only |
| `POST /api/v1/federation/exchange` | servers | body = my `self` + my live list; answer = the receiver's `self` + its live list |

Every `gossip_interval_secs` (default 300, jittered) a server:

1. **exchanges** with every seed it has not verified yet and with `fanout`
   (3) random live peers. The answer proves the peer alive (its `self` must
   be signed and name the URL just called), and every server in it that is
   new or changed becomes a **candidate**;
2. **probes** peers it has not reached for half of `stale_after_secs`
   (`GET .../self`, at most `probe_per_round`), so liveness never depends on
   other servers' word;
3. **verifies** up to `verify_per_round` candidates by dial-back;
4. **forgets** peers it could not reach for `drop_after_secs`
   (default 3 days); seeds are retried forever but listed only while alive;
5. saves the list to `data_dir/federation.json` (restarts keep it).

A receiver of `exchange` treats the sender's own descriptor as a candidate
too, so a new server becomes known everywhere by exchanging with one server:
**new servers spread** (each hop verifies them independently) and **dead ones
drop out** (nobody can reach them, so every server stops listing them after
`stale_after_secs`, default 2 h, and forgets them after `drop_after_secs`;
gossip that still mentions them only causes a failed dial-back, which is not
repeated for an hour).

**Seeds**: `[federation] seeds = ["https://warpzone.gg"]`. Empty (the default)
means the servers in the signed [`known_servers.json`](#known_serversjson)
compiled into the server. Pointing a new server at one server it knows is
therefore the whole setup; with the default seeds not even that.

### Abuse limits

What a hostile server can try, and what stops it:

| Attempt | Limit |
|---|---|
| Claim another server's URL or key | dial-back: a URL's key is what that URL serves |
| Flood the lists with invented servers | invented URLs fail dial-back and are never listed or passed on; at most `max_new_per_exchange` (32) candidates are taken from one answer; the candidate queue holds 256, at most 32 from any one sender (an address, an IPv6 /64, or a peer), so one flooder cannot keep real news out; failed URLs are not retried for an hour |
| Flood with real but throw-away servers (wildcard DNS, many names on one machine) | at most `max_servers_per_ip` (4) peers per IPv4 address or IPv6 /64, `max_servers` (500) peers in total; when full, new servers wait — established peers are never pushed out by newcomers |
| Make a server probe internal addresses | only `https://` origins on public addresses, checked on every connection |
| Hammer the federation routes | `exchanges_per_ip_per_minute`, bodies ≤ 1 MiB, at most 1000 entries read per list and at most four times `max_new_per_exchange` signatures checked (outside any lock) |
| Make every lookup of a code fan out endlessly | the player's guess limit, a server-wide budget (600 lookups a minute) and at most 32 peer requests at once |
| Claim every join code, to catch other servers' players | several answers for one code are refused, never picked from (the player adds the server: `CODE@server`); a peer whose answers collide with those of two different servers is not asked for codes for a day |
| Guess other servers' codes through federation | peers answer only known servers, `code_lookups_per_peer_per_minute` (120) and a per-address limit before any signature is checked; only 6-character codes |
| Mint endless guest accounts | `guests_per_server_per_day`, `guests_per_ip_per_day`, `guests_per_day` (5000) in total, on-demand dial-backs 10 per address and hour |
| Huge or junk room lists | ≤ 1 MiB and ≤ `max_rooms_per_server` (200) rooms per peer, every field re-validated (below) |

## Rooms across servers

### The room browser

`GET /api/v1/rooms?federated=true` (new clients ask for it; without the flag
the answer is unchanged, so old clients never see rooms they cannot join)
returns this server's public rooms followed by the public rooms of every live
peer. Foreign rooms carry `"server": "<peer url>"` (the URL the server
verified and fetched them from, never a value the peer wrote).

Servers fetch a peer's rooms with the ordinary `GET /api/v1/rooms`, cached for
`rooms_refresh_secs` (30 s), and only while somebody asked for federated
listings in the last ten minutes. A foreign room is **sanitised** before it
is shown, because nothing a peer writes may reach players unchecked:

* games this server does not know are dropped; ids, versions, lockfile
  hashes, languages and metadata are validated like a local room's;
* a plain host name becomes `<name>@<room server>` (for example
  `jan@b.example`), a guest's `name@home` stays as it is — and the listing
  always says which server vouches for it;
* the room name is rebuilt from that host name and the preset label of
  *this* server's descriptor (no free text from elsewhere), the member list
  is left empty (only the count is shown);
* player counts are clamped to this server's limits;
* a foreign room with the id of one of this server's rooms is dropped, so a
  peer cannot copy our public room ids and draw joins away; clients route a
  listed id to its server only when the id is unique in the list.

### Codes

Join codes stay six characters. A code is looked up where the player is:

1. the home server's own rooms (`POST /join`, unchanged);
2. if not found, `GET /api/v1/federation/resolve?code=K7QM3X` on the home
   server, which asks every live peer in parallel with a **signed lookup**
   (`POST /api/v1/federation/code`, `{"from", "to", "code", "ts", "sig"}`,
   signature by the asking server's key over
   `"warpzone-fed-code-v1\n" + to + "\n" + code + "\n" + ts`). Peers answer
   only servers they know, within ±5 minutes, and limit each peer to
   `code_lookups_per_peer_per_minute`. The player's own guesses are limited
   by their home server (`code_guesses_per_ip_per_minute`) and again by the
   room's server when they join. A peer server itself can guess at its
   lookup budget (120 a minute against 887 million codes); keep it low.

The answer `{"matches": [{"server", "room"}]}` sends the client to the room's
server, where it joins with the code as usual. More than one match is an
error (`ambiguous`), never a silent choice. A code can also carry its
server: `K7QM3X@b.example` skips the lookup.

### Invites

```text
warpzone://join/<server>/<room>#<secret>     new: <server> = host[:port] of the room's server
warpzone://join/<room>#<secret>              old: the room is on the player's own server
https://<server>/join/<room>#<secret>        web link: the server is the link's host
```

Servers with federation on hand out the new form (`CreatedRoom.link`, and the
website's join page); `CreatedRoom.invite` keeps the old form for old games.
Clients turn `<server>` into a URL with the federation list of their home
server and `known_servers.json` (a server listed there under an alias counts
as the same server), else `https://<server>`.

Inside the client library a room on another server is written
`<server>/<room>` (for `--warpzone-join`, `wz_join`, `Client::join`); rooms
from a federated listing are remembered, so a game that joins a listed room
by its id needs no change at all.

## Players on other servers: guest accounts

The client authenticates **directly to the room's server** with its device
key. If the key has an account there, that is who it is. Otherwise:

1. Home server, `POST /api/v1/federation/assert` 👤 `{"audience": "<room server key>"}`
   → `{"assertion": token}`, signed by the home server:

   ```text
   base64url(json) "." base64url(sig over "warpzone-assert-v1\n" || json)
   json: {"v":1, "key":"<device key>", "account":<home account id>, "username":"alice",
          "home":"https://a.example", "home_key":"<hex>", "audience":"<room server key>",
          "issued":<unix>, "expires":<unix, issued + 5 min>}
   ```

2. Room server, logged in with the same device key (normal challenge
   login), `POST /api/v1/federation/guest` 🔑 `{"assertion"}` → `Account`.
   It checks that the assertion is signed by `home_key`, that `home_key` is
   the verified key of `home` (a known peer, or verified by dial-back right
   now), that `audience` is its own key, `key` is the logged-in key and the
   assertion has not expired.
3. The room server creates (or finds) the guest account `alice@a.example`
   for (home key, home account id) and adds this device key to it (≤ 10
   keys, like any account). From then on the key logs in as that account
   directly; the assertion is renewed at each guest login so a rename at
   home follows the player.

Why this cannot impersonate anybody:

* local usernames never contain `@`, so a guest can never take a local name;
* the part after `@` is the authority of the home URL **as verified by the
  room server**, never a string from the assertion alone — a server can only
  mint guests named `…@itself`;
* the assertion names one device key, is bound to one audience and expires in
  five minutes, and the room server additionally requires a login signature
  by that key: a home server can vouch only for keys of its own players, and
  nobody can replay an assertion elsewhere;
* if a domain changes hands, the new key is a different home: its users get
  new guest accounts (a taken name gets `-<id>` appended), never the old
  ones.

Limits: `guests_per_server_per_day` (per home server) and
`guests_per_ip_per_day`, `guests_per_day` in total; guest accounts not seen for `guest_ttl_days` (180)
are deleted like any account. Guests may do everything accounts do on that
server (host, join, ranked play under that server's rules).

**Tickets** are unchanged: the room's server issues them to its members, and
peers verify them with the room server's key (the client learns it from that
server's `/info`). A room is therefore exactly as trustworthy as its server,
which the browser always shows.

## Logging in to another server

A client signs a login only for a server that has **proven its key**: before
the challenge, it fetches that server's descriptor from the URL it is
talking to, and the descriptor must name exactly that URL and be signed by
the key `/info` names. The login message binds the server key, so without
this check a hostile server could show the home server's key, pass on the
home server's challenge and turn the player's signature into a session *at
home*. Only the holder of a key can sign a descriptor for its own URL, so
the check stops that. Keys pinned in `known_servers.json` are checked for
every server, the home server included.

## The client library

`warpzone_core` keeps one home server (`WARPZONE_SERVER`, the launcher's
setting, else the default). A `Client` that joins a room on another server
switches its session to that server for the visit — HTTP API, event stream,
UDP socket, STUN and relay all go to the room's server — logs in there with
the same device key (as guest if needed) and switches back home when it
leaves. Games see the usual events; `RoomInfo.server` tells them where a
room is. Hosting, ladders, leaderboards and the room browser always use the
home server; events of the home server (a match found) wait until the visit
ends. Only the latest join (or host, or leave) moves the session.

`warpzone_core::federation` has the pieces for programs that use the HTTP API
directly (the launcher): `known_servers()`, `resolve_server(host)`,
`api_for(home, room_ref)`, `locate_code(home, code)`, `parse_room_ref`.

## known_servers.json

The repository root holds the list every client and server starts from:

```json
{
  "v": 1,
  "serial": 3,
  "updated": "2026-12-22",
  "servers": [
    { "url": "https://warpzone.gg", "name": "Warpzone",
      "aliases": [], "key": null }
  ]
}
```

* `serial` grows with every signed edition; clients never go back to a lower
  one (a server serving an old, validly signed copy changes nothing);
* `aliases`: old URLs of the same server. A client configured with an alias
  uses `url` instead — this is how a server **moves to another domain**
  without breaking old clients (roadmap item 6): sign a new edition with the
  new `url` and the old one as alias;
* `key` (optional): the server key; when set, clients refuse a server at
  that URL with another key (a hijacked domain).

It is signed with [minisign](https://jedisct1.github.io/minisign/):
`known_servers.json.minisig` next to it, public key in `known_servers.pub`.
Both files and the key are compiled into `warpzone-core` and
`warpzone-server`; the build checks nothing, the test suite checks that the
committed file verifies with the committed key.

Where clients get newer editions: every server serves its copy at
`/known_servers.json` and `/known_servers.json.minisig`, and the launcher
fetches the repository's copy from GitHub at most once a day
(`federation::refresh_known_servers`). A copy is used only if it verifies
with the compiled-in key and has a higher `serial`; it is cached as
`<home>/known_servers.json` (+ `.minisig`).

### The signing key

`known_servers.pub` is the real key (created 2026-10-24, key id 6AAD813053D23595).
The development key in `dev/` only signs test fixtures; the tests' copy of the
list is signed with it, clients never trust it.

Creating a key (done once; repeat only to rotate it):

```sh
# either with minisign:
minisign -G -p known_servers.pub -s ~/.minisign/warpzone-known-servers.key
# or with the server binary (no password; keep the file offline):
warpzone-server known-servers keygen ~/.minisign/warpzone-known-servers.key > known_servers.pub
```

Signing an edition (after editing `known_servers.json` and raising `serial`):

```sh
minisign -S -s ~/.minisign/warpzone-known-servers.key -m known_servers.json -x known_servers.json.minisig
# or
warpzone-server known-servers sign ~/.minisign/warpzone-known-servers.key known_servers.json > known_servers.json.minisig
warpzone-server known-servers verify known_servers.pub known_servers.json known_servers.json.minisig
```

Commit all three files; the next release carries them. Keep the secret key
out of the repository and backed up offline: whoever holds it decides where
clients go.

## Configuration

```toml
[federation]
enabled = true
seeds = []                       # empty: the servers in known_servers.json
gossip_interval_secs = 300
fanout = 3
stale_after_secs = 7200          # not listed after this long unreachable
drop_after_secs = 259200         # forgotten after this long unreachable
max_servers = 500
max_servers_per_ip = 4
max_new_per_exchange = 32
verify_per_round = 16
probe_per_round = 32
rooms_refresh_secs = 30
max_rooms_per_server = 200
exchanges_per_ip_per_minute = 30
code_lookups_per_peer_per_minute = 120
guests_per_server_per_day = 1000
guests_per_day = 5000
guests_per_ip_per_day = 20
guest_ttl_days = 180
allow_insecure_http = false      # tests and LANs only
allow_private_addresses = false  # tests and LANs only
```

`/api/v1/info` lists `federation` in `features` when it is on.

## Limits of the design

* Launchers and libraries older than this design cannot open invite links
  that name a server (`warpzone://join/<server>/<room>`); launchers update
  themselves, and games keep getting the old form in `CreatedRoom.invite`.

* Peers are verified by DNS + TLS. Whoever controls a server's domain
  controls that server's place in the network (pin `key` in
  `known_servers.json` for servers that matter).
* A room's server vouches for everyone in its rooms; a hostile server can
  invent players in its *own* rooms, shown as `…@hostile.example`.
* Ratings, leaderboards and mods stay per server.
* Gossip is sized for hundreds of servers (each probes each peer about
  every hour); beyond that the probe budget needs raising.
