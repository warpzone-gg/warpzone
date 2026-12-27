# Player guide

## The launcher

Get it from the [website](https://warpzone.gg#launcher) for
Linux (and the Steam Deck) or Windows. On Linux the easiest is the
**AppImage**: download `warpzone-launcher-…-x86_64.AppImage`, make it
executable (`chmod +x`, or *Properties → Allow executing* in a file manager)
and start it — one file, nothing to unpack, and it updates itself. The
`.tar.gz` and the Windows `.zip` work the same way unpacked. The launcher is
optional: every game works on its own, with sign-in, a new account, link
codes, friends, rooms and achievements inside the game. A game you got from
its website or GitHub is the same program the launcher installs; one with
an updater of its own updates itself unless the launcher installed it.

![The launcher's Rooms tab](images/launcher-rooms.jpg)

* **Library** — a portrait tile per game with its artwork from
  [SteamGridDB](https://www.steamgriddb.com) or the server (or generated,
  when there is none) and icons for what it offers: players on one screen, online, mods,
  ladder. Red icons mark which of the
  [recommended features](warpzone-game.md) a game does not support (point at them, or focus the
  tile with a controller, to read which). Click a tile for its page;
  right-click for *Play*/*Install*, ⚡ *Warp*, *Change artwork…* (another
  SteamGridDB picture, one of your own, or the generated one) and *Hide*.
  With games installed, only those show; *All games* shows the rest to
  install.
* **Game page** — description, what's new, the game files it needs, which
  Warpzone features the game has, open rooms, *Host a game*, *Add to
  Steam*, rollback to the previous version, uninstall. Games with warp mode
  have ⚡ **Warp** next to *Play*: straight into the game — continuing where
  you left off with the same players, or a new game with the settings of
  last time.
* **Rooms** — open rooms of all games at once, with their audience; join by
  code or invite link.
* **Ladder** — standings per game and queue; *Find a match* for games that
  support ranked play.
* **Mods** — browse, add and remove; dependencies come along automatically.
* **Players** — the accounts on this computer: a new one for another
  player (works offline), one from another device with its link code, and
  for each its link code, recovery code, *Remove from this computer* and
  *Delete account*.
* **Settings** — **for all games**: display mode (borderless window at the
  desktop resolution unless you choose otherwise), resolution, vertical
  sync, volume, music, effects and language, used by every Warpzone game;
  then background mode, hidden games, Steam and invite-link integration.

On first start the launcher asks whether it may **run in the background**.
In the background it keeps your games updated and tells you when a match is
found, and it starts with your desktop. Turn it off any time in Settings →
*Running in the background*; when it is off, closing the window quits.

It works with a controller: D-pad or stick to move, A to select, B to go
back, shoulder buttons to switch tabs, X for ⚡ Warp on a game page.

## Your identity

There is no password and no e-mail. The first time you choose online play
(in the launcher, or in a game that asks you first), Warpzone creates a key
for this device and you choose a username (3–16 letters, digits, `_` or `-`)
once. A game started on its own sends nothing to Warpzone before you have
said yes, and has a setting to turn online play off again. Every Warpzone
game and the launcher on this device use
the same identity.

* **Another device**: *Players* → *Show link code* on the first device,
  enter the code on the new one under *Players* → *An account from another
  device* (valid 10 minutes).
* **New installation**: *Show recovery code* and write it down. Whoever has
  it can play as you — keep it private. `wz restore <code>` brings it back.
* **Another name**: in the launcher's settings (or `wz accounts rename`),
  once every 30 days. Your ratings, achievements, friends, replays and saves
  stay with you. Your old name stays reserved for you for 90 days, so nobody
  else takes it over meanwhile; moderators can see the names an account had.
* **Account age**: room lists show since when each player's account exists
  ("Kim (since 2026-12)"), so you see with whom you play.

## Several players on one machine

One controller, one player, one account: everyone who plays on this machine
can have their own Warpzone account — their own name, ratings, progress and
settings — next to the machine's main one. In a game's setup screen, the
**first option of each controller is the account**: flip through the
accounts on this machine, or pick

* **Enter link code** — your account already exists on another device (your
  own computer, your phone): make a link code there and type it here. Your
  account is now on this machine too, with your progress and settings.
* **New account** — type a name. This works offline; the name is claimed as
  soon as the server can be reached. If someone took it meanwhile, the game
  asks you for another one the next time you pick the account.

The other options of your seat (colour, team, character …) are remembered
with your account and come back as soon as you pick it — on any machine.

**Who plays with which controller** (launcher). Press View
(Back) in the launcher: every account has a button of its own on the
controller drawn there — A, B, X, Y first, then the D-pad, then the
sticks — and keeps it. Each player presses their button on their own
controller, then Start. LT joins as a guest, RT makes a new account on that
controller (several at once), View takes a link code. Play or ⚡ Warp then
starts the game with exactly those players, each on their controller, and
the game loads what each of them played there last.

**Your own saves.** Each account has its own progress, savegames and game
options on this machine; the account of the first controller decides
which ones a game uses, and picking another account there switches to that
account's. In the launcher, the name at the top switches the player in one
click: games started from then on are theirs, and so are the launcher's own
settings.

To take an account off a machine (the launcher's player list, or `wz
accounts remove`), nothing on the server is deleted; the account stays on
your other devices. If this machine is its only device, write down its
recovery code first, or the account is gone. The machine's main account
cannot be removed.

## Your progress follows you

Progress and settings that are not about this particular machine (unlocks,
campaign state, options, your colour) are kept with your account, per game:

* **While a game loads** it already fetches your data. If another device has
  newer progress, it asks *"Use the newer progress (steamdeck, 20 minutes ago)?"* —
  *Use remote*, *Keep local*, or *Always use the newest* (that answer
  applies on all your machines).
* **When you quit** and something changed, it asks *"Upload your progress?"*
  — *Upload*, *Not now* or *Always*.
* **Big savegames** are offered for upload after you play and then show up
  as **cloud saves** next to the local ones in the game's load screen, on
  every machine; picking one downloads it. If a save changed on two
  machines, you choose; the other version is kept as a copy.
* **Offline**: everything works as usual and is kept on the machine; it is
  uploaded the next time the game or the launcher runs with a connection.
  Nothing runs in the background when they are closed.

Each account has 64 MB for savegames (all games together), one savegame up
to 32 MB, unless the server allows more: warpzone.gg allows 1 GB per account
and 512 MB per savegame. Big savegames take their time: a
download or upload may take a minute plus one second per 128 KB.

## Rooms and private games

Rooms say who they are for: languages, skill (*beginners welcome*, *mixed*,
*experienced*) and style (*casual*, *serious*, *learning*). Warpzone itself has no
chat; a game may offer one between people who know each other (unlisted rooms, the
local network, a direct address), never in public or rated rooms.

When you host you choose:

| | |
|---|---|
| **Public** | listed for everyone |
| **Private** | not listed — share the 6-letter code or the invite link |
| **Friends** | listed for your friends only, who join without a code; nobody else finds it, invite link or not |
| **Anyone joins** | no questions |
| **Code required** | the code is needed even for a listed room |
| **I approve joiners** | you see who knocks and accept or decline |

Invite links look like `warpzone://join/…#…` (they open in the launcher) or
`https://warpzone.gg/join/…`.

### Rooms on other servers

Warpzone servers work together. The room list also shows open rooms of other
servers (*on play.example.org*), and codes and invite links of rooms there
work everywhere. You keep your name and your device: on another server you
play as `yourname@your-server` (for example `alice@warpzone.gg`), without
signing up there. Your ratings, scores and mods stay on your own server.

## Friends

Add a friend by their username or their **friend code** (ask them for it; you can
replace yours any time, and the old one stops working). A request has no message:
there is nothing to write. Once they accept, you see when each other is online and
what you are playing, and you can join each other's games, including friends-only
rooms.

* **Friends only**: what you play and that you are online is shown to your friends
  and nobody else. Guests from other servers cannot have friends here yet.
* **Appear offline** hides it, on all your devices, until you turn it off.
* **Removing** a friend or **blocking** a player is always possible, and they are
  not told. A blocked player sees their requests as sent, and cannot see you online,
  see your friends-only rooms, or watch your games.

## Achievements

Every player earns achievements on their own account, also when several play on one
machine. Offline they are kept on the machine and sent the next time the game or the
launcher runs with a connection. Your achievements are public, like your profile.
They are for fun and prove nothing: no ladder looks at them. Guests earn none.

## Watching and replays

**Watching.** A room decides who may watch: nobody, friends, or everyone. The
game chooses the default and shows it to the host; usual is everyone in public
rooms and friends in all others, with a delay. Spectators hold no seat and do not slow anybody
down. They see the game some time behind; ranked games stay at least two minutes
behind, so that watching cannot be used to cheat. The host can see who is watching.

**Replays.** Games record every multiplayer game by themselves, offline too, and keep
the files on your machine; for single-player games it is a game's option. Watch with
play, pause, speed and seek, and pick any moment to **play on from there** with any
players or bots: that makes a new replay, linked to the old one. To keep a replay
working after updates, the launcher starts a version of the game with the same rules,
fetching the one that recorded it when no other has them. A replay holds inputs and game state, and refers to your own game files without
containing them.

**Sharing.** Nothing leaves your machine until you upload a replay. On the server:

* a replay can be seen by the players in it, and by anyone you give its link to.
  Any of its players can make the link, and take it back;
* **ranked replays are public**, once the match has finished;
* moderators can read and delete any replay, for example after a report;
* only the player who uploaded it can delete it, and each account has a quota.

The server keeps who played in its database and not in the file, and shows names
from the accounts. Replays have no titles and no text. Somebody who uploads an
unranked game can say you played in it: unless you blocked them, the server cannot
tell otherwise, and it then shows up among your replays.

The files games record on your machine and on other players' machines do name who
played, because that is how the viewer shows them; see [Privacy](#privacy).

## Languages

Warpzone and its games speak English, German, French, Spanish, Simplified Chinese
and Russian. *Settings* → *Language* sets it for all games; on *Automatic* they
follow your system, and fall back to English for anything not translated. The
original game's own text appears in whatever languages your copy contains.

## Connections

Players connect directly where possible (IPv6 first, then through your
router with UDP hole punching). If that fails — some mobile and shared
connections block it — the traffic goes through the Warpzone relay. Either
way it is encrypted end to end. Games show *relayed* in their connection info;
relayed play works but adds a little latency.

## Game files you already own

Several games are engines for classics and need your own copy of the
original (a GOG installer, a CD, a ROM dump). The launcher looks for them in
Steam libraries, GOG/Heroic/Lutris/Wine installs and mounted discs, checks that
a file is a version the game can use, and shows buy links if nothing is found. You can add a folder
to search. Warpzone never uploads or shares these files.

**On another of your devices**: the files are on your PC and you want to play
on the Steam Deck, another computer or your phone? On the PC, open the game
in Warpzone and choose *Send to my other devices*; on the other device (signed
in as the same player, on the same home network) open the same game and
choose *Get from <your PC>*. The files go straight from one device to the
other, encrypted — not through any server. On Android they are saved in
Download/Warpzone/<game>; choose them there when the game asks for its files.
It works the other way round too: on the phone, open the game in Warpzone,
choose *Send to my other devices*: Warpzone finds the files by itself (in
Download/Warpzone or anywhere on the phone, after you allowed it access to
the files once) and sends them; only when it finds nothing do you choose the
folder or file. Keep Warpzone
open on the phone until the other device has them. Of a game folder only the
files the game needs are sent, not installers, redistributables or logs.

## Steam and the Steam Deck

**On the Deck**: in Desktop Mode, download `Install-Warpzone.desktop` from the
[releases](https://github.com/warpzone-gg/warpzone/releases) and open it. It
installs the launcher and adds it to Steam with artwork; then start Warpzone
from Game Mode. Everything works with the Deck's controls: D-pad to move,
A to open, B to go back, Y to play or install, X for *All games*, Menu to
change a game's artwork, L1/R1 to switch tabs — the bar at the bottom shows
the buttons.

*Add to Steam* (game page, or Settings for the launcher itself) creates a
non-Steam shortcut with the game's name and full artwork (library capsule,
hero, logo, icon), so it starts from Game Mode. The shortcut starts the game
through the launcher, which updates it first. Steam must be closed while the
shortcut is written; the launcher closes it for you.

**The compatibility tool "Warpzone"** (Linux and the Deck): Settings → *Install
Steam compatibility tool* (also part of `warpzone --add-to-steam`, the Deck
installer) puts it next to Proton. Restart Steam, then for a game you own on
Steam whose files a Warpzone game can play — your copy of Quake III Arena, for
example, installed normally from Steam — open *Properties → Compatibility*,
tick *Force the use of a specific Steam Play compatibility tool* and choose
**Warpzone**. Play in Steam now starts that Warpzone game with your game's
files (installing or updating it first);
Steam shows the game running until you quit it. Steam downloads the
original's Windows files for it; they are the game files. When the Steam
folder name does not say which Warpzone game plays it, add
`--warpzone-game=<id>` to the game's launch options.

A second tool, **Warpzone (vanilla)**, sits beside it: it starts the same
Warpzone game, but the game looks like the original — no warp menu, no
Warpzone extras. Pick it instead of *Warpzone* to play that way (the
launcher's *Vanilla* button does the same). On Windows add
`--warpzone-vanilla` before `%command%` in the launch options. A game
without a vanilla mode simply starts as usual.

**On Windows** Steam has no compatibility tools, so Warpzone uses the games'
launch options instead: Settings → *Set up Steam launch options* closes
Steam, sets every installed Steam game whose files a Warpzone game plays to start
through Warpzone, and starts Steam again. Then just press Play in Steam. For
one game by hand: *Copy Steam launch option* and paste it into the game's
*Properties → General → Launch Options*. To undo it, empty that field.

## Privacy

Stored about you: your username, your devices' public keys, ratings, match
results, leaderboard entries, mods you published, and the progress, settings
and savegames games sync to your account (with the name of the device that
wrote them, e.g. "steamdeck"), your friends, friend requests, the players you
blocked, your friend code and your "appear offline" choice, your achievements
with the time you earned them, and the replays you uploaded with who played in them.
Not stored: your e-mail or contacts, or your play time. Whether you are online and
what you play is kept in memory only, for your friends, and gone about a minute after
you leave. Reports you choose to send include your operating system, architecture and
recent log lines.

Your IP address is not stored by the Warpzone server, but two things can see
it: the web server in front of warpzone.gg keeps normal access logs, and other
players in a direct connection see it, as in any peer-to-peer game. That includes
a spectator and the host they watch. The launcher's crash reports are off unless
you turn them on, and it tells the games it starts what you chose. Games have a switch
of their own and send nothing before you could see it. Crash reports and feedback,
with the files you chose to add, go to the Warpzone maintainers and the game's, whose
AI tools may read them.

*Players* → *Delete account* (or `wz delete-account`) removes the account, ratings,
scores, feedback and everything synced to it, your friends, requests and blocks, your
achievements, and the replays you uploaded, for everybody. In replays somebody else
uploaded, your seat stays and shows as "deleted player": the stored files do not hold
your name. The server cannot reach what is on people's machines: the replay files
games recorded there keep the names of who played, on your machine and on those of
the people you played with. Files downloaded from a server have no names in them.

*Remove from this computer* only deletes the key, settings and sync data here, with
achievements that were not sent yet (it warns you). Replay files stay in your replays
folder.
