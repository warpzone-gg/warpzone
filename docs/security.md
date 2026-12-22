# Security & privacy

## What is stored

| Data | Where | Why |
|---|---|---|
| username, creation time | server | display, uniqueness |
| device public keys | server | login |
| ratings, match results, leaderboard entries | server | ranked play |
| mods (archives, manifests), reports, moderator notes | server | the archive |
| rooms, candidate addresses, relay bindings | server memory only | while you play |
| friends, friend requests, blocks, friend code, "appear offline" | server | friends. Seen by nobody else, except that a sender sees a request they made |
| online and what you play | server memory only, gone about 70 s after the last sign of life | shown to friends only |
| achievements with the time earned | server, public like a profile | achievements. Reported by clients, so not proof of anything |
| uploaded replays, with who played in the database and not in the file | server | replays. Seen by their players and whoever has a link; ranked ones are public; staff can read any |
| identity key (private) | your device, mode 0600 | your login |
| achievements not sent yet, replay files | your device | offline play. Replay files name who played, in their header |

Not stored by the server: e-mail, passwords, IP addresses (used in memory for
connections and rate limits), chat (there is none), play time, hardware. Two
limits to that: the web server in front of an instance normally keeps access
logs with IP addresses, and players connected directly can see each other's IP
addresses. Crash and feedback reports, if a player sends them, include the
operating system, architecture and recent log lines; the server prunes them after
180 days. Account deletion removes the account, its devices, ratings, scores,
feedback, synced data, friendships, requests, blocks, achievements and the replays
it uploaded; mods it published stay available without an owner because other mods
and saved games may depend on them. A seat it had in somebody else's uploaded replay
stays and shows as "deleted player". Nothing of it is in those files: a server strips
`participants` from the header it stores, and the chunks hold no names (the kit keeps
them out, and a game's own bytes must too). Deletion cannot reach replay files on
players' machines, which name who played in their header.

Presence is memory only and goes to friends only. Replays hold no titles or other
text anybody wrote, friend requests no message, so neither adds anything to moderate.
A claim that an account played in an unranked replay cannot be checked: it is stored
as claimed, unless that account blocked the uploader, and lists the replay for it.

## Threat model

| Threat | Mitigation |
|---|---|
| Someone joins a private game by knowing the host's address | Peers accept only server-signed tickets for the right room, account and device key, plus a signature by that key over the handshake. |
| Eavesdropping or tampering on peer traffic, including by the relay | X25519 per connection, HKDF-derived keys per direction bound to the room, ChaCha20-Poly1305 with a replay window. The relay sees ciphertext. |
| The UDP port used for reflection or amplification attacks | The server never answers with more bytes than it received; relay data is forwarded only between the two addresses that bound a channel with its secret tokens; per-IP limits on STUN and binds; bandwidth caps per channel and in total. |
| Brute-forcing join or link codes | 31^6 / 31^8 code spaces, per-IP guess limits, codes die with their room or after 10 minutes. |
| Spam accounts | per-IP registration limit, reserved names, a private blocked-word list, moderator renames. |
| Malicious or infringing mods | Every version is reviewed before it is public; archives are never opened by the server; clients unpack with checks against path traversal, symlinks, duplicate names (case-insensitive), more than 20 000 entries and more than 1 GiB; games whose mods may contain code are marked. |
| A compromised Warpzone server serving malicious game binaries | The launcher verifies downloads against GitHub's own digests (or checksum file), optionally minisign signatures, not against data from the Warpzone server alone. |
| Watching a ranked game to cheat | The host streams to spectators only what is older than the delay, in game time: at least 120 s on ladder matches, and a late joiner starts from a keyframe that old. Game traffic never goes to spectators: `broadcast` skips them. A ranked replay is public only after its match has finished. The server only publishes the delay, so a modified host is not held to it. |
| A spectator interfering with a game | A spectator's ticket says so. Hosts drop whatever spectators send, and the stream is one way. |
| Guessing friend codes | 31^12 codes, requests limited per account and hour, codes can be replaced. |
| Learning about a player who blocked you | A blocked account's request answers like any other and stays out of the blocker's sight; presence, friends-only rooms and watching all behave as if the blocker were not there. |
| Publishing a replay by claiming it is ranked | `ranked` needs a finished ladder match of that game that the uploader played in. |
| A hostile replay file, stream or share link | Files are opaque to the server, which only parses the header. The kit bounds every length, unpacks at most 64 MiB per chunk, treats anything that does not fit as the end of the file or as damage, and runs no code from a replay. A keyframe goes to the game's own `restore`, which must treat it as untrusted input. |
| Names or original game data in a shared replay | Names exist in the header only; the server strips them. Seat commands and keyframes lose theirs on the way in, and events take short ids only. Games must refer to assets by ID and players by seat. |
| A share link that leaked | Share tokens are 128 random bits, shown to the replay's players only, and any of them can revoke one. |
| Forged achievements | Clients report them, so they are not proof, and nothing ranked depends on them. Unknown ids are refused, unlocks limited per hour. |
| Replay of a login signature against another instance | The signed login message includes the server's key. |
| Unauthorised moderation | Staff keys live in a file read by the server, not in the database; there is no API to change them. |
| A server claiming another server's URL or key (federation) | A server's key is whatever its URL serves: every server verifies peers by fetching their descriptor itself (dial-back over HTTPS), never by trusting gossip. |
| A server flooding the federation with invented or throw-away servers | Unverified servers are never listed or passed on; per-list, per-round, per-address and total caps; established servers are never pushed out by newcomers ([details](federation.md#abuse-limits)). |
| A server impersonating players of other servers | Guests are `name@home`, where `home` is the URL the room's server verified itself; local names cannot contain `@`; a home server vouches only for its own players' device keys, for one audience, for five minutes, and the device must also sign the login. |
| Spam, fake names or junk in rooms listed from other servers | Only games this server knows; every field re-validated; room names rebuilt from this server's presets; hosts shown as `name@their-server`; size and count limits per server. |
| Federation used to probe internal networks | Peers must be `https://` on public addresses; responses are size-limited and redirects are not followed. |
| A tampered or rolled-back list of known servers | `known_servers.json` is minisign-signed with a key compiled into every client; editions only replace older ones (`serial`); while the key is the development key, downloaded editions are ignored. |

## Reporting a vulnerability

Please open a [security advisory](https://github.com/warpzone-gg/warpzone/security/advisories/new)
on GitHub (private) rather than a public issue. Include steps to reproduce.
We answer quickly; fixes ship as a new release with a changelog entry.
