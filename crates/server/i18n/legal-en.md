## What this service is

This service is a personal project. It connects players of open-source games:
rooms, matchmaking, leaderboards, a mod archive, and sync of settings and saves.
You need no e-mail address and no password to use it.

## What is stored, and why

| What | Why |
|---|---|
| Username, when it was created, your devices' public keys | so you can log in, and to keep names unique |
| Ratings, match results, leaderboard entries | ranked play and leaderboards |
| Mods you publish, reports, moderators' notes | the mod archive and moderation |
| Progress, settings and savegames games sync, with the name of the device that wrote them | so they follow you to your other devices |
| Friends, friend requests, players you blocked, your friend code, your "appear offline" choice | the friend list |
| Achievements | your profile |
| Replays you upload, and which accounts played in them | watching and sharing replays |
| Feedback and crash reports you choose to send: the game, your text, the version, and what the program attached, such as your operating system, architecture and recent log lines | to fix problems. Deleted after 180 days |

Who is online, the rooms you are in and your network addresses for connecting are
held in memory while you play and are not stored.

Not stored by this server: e-mail addresses, passwords, IP addresses (used in
memory for connections and rate limits), chat (there is none), and a log of when
or how long you play, though a savegame or a replay can say how long it ran.
Two limits to that: the web server in front of this service normally keeps access
logs with IP addresses, and players connected to you directly can see your IP
address, as in any peer-to-peer game.

## Who can see what

* **Everybody**: usernames, ratings, match results, leaderboard entries, published
  mods, achievements, public rooms, and ranked replays with the names of their
  players.
* **Your friends**: whether you are online and what you play, unless you appear
  offline, and your friends-only rooms. Nobody else sees those, and an account
  you blocked sees neither.
* **The players of a match, and anyone they share a link with**: an unranked
  replay.
* **Moderators**: reports, and what is reported.
* **The maintainers of Warpzone, whose AI tools may read it, and whoever looks after
  a game**: the feedback and crash reports sent about it.
* **Other servers**, if this one works together with them: public rooms and the
  names of their hosts. When you join a room on another server, it sees your
  username and your device's public key.
* **Only you**: your friend list, requests and blocks, and your synced data.

Whoever runs this service can read everything it stores.

## How to delete it

In the launcher, *Players* → *Delete account*, or `wz delete-account`, or
`DELETE /api/v1/accounts/me`. That removes the account, its devices, ratings,
scores, synced data, friends, requests, blocks, achievements, the replays it
uploaded, and the feedback you sent while logged in. In other players' replays
your name becomes "deleted player". Mods you published stay, without an owner,
because other mods may depend on them. Past matches and reports you filed keep a
number in place of your account, which no longer leads to a name.

## How to report content

You do not need an account. Write to the contact address at the top of this page,
if this instance has published one, and say what it is and where you saw it. With
an account, moderators also take reports through `POST /api/v1/reports`.
