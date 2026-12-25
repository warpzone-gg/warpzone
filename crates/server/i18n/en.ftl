### The website's interface. Long documents stay English; /legal is legal-<lang>.md.
### Every language has every key (a test checks). Values may hold HTML; placeholders stay as they are.

web-legal = Legal &amp; contact
web-nav-games = Games
web-nav-baseline = Recommended features
web-nav-rooms = Open rooms
web-nav-launcher = Launcher
web-for-agents = For AI agents
web-word-online = online
web-word-ranked = ranked
web-word-leaderboards = leaderboards
web-word-mods = mods
web-badge-lobby = launcher lobby
web-badge-coming = Warpzone support coming
web-badge-third-party = third-party
web-open-rooms =
    { $count ->
        [one] { $count } open room
       *[other] { $count } open rooms
    }
web-cap-single = Single player on one screen
web-cap-local = Up to { $count } players on one screen, each with a controller
web-cap-online = Online with up to { $count } players
web-cap-online-soon = Online play (up to { $count }) is coming
web-cap-mods = Mods from the archive
web-cap-mods-soon = Mod support is coming
web-cap-ladder = Ranked ladder with seasons
web-cap-ladder-soon = Ranked play is coming
web-no-release-page = No release yet · project page
web-no-release = No release yet
web-preview = preview
web-release-notes = release notes
web-any-language = any language
web-skill-beginners = beginners welcome
web-skill-mixed = mixed skill
web-skill-experienced = experienced
web-style-casual = casual
web-style-serious = serious
web-style-learning = learning
web-rooms-none = No open rooms right now. Host one from a game or the launcher.
web-th-game = Game
web-th-room = Room
web-th-players = Players
web-th-for = For
web-th-details = Details
web-room-approves = host approves
web-room-code = code
web-join = Join
web-needs = Needs: { $what }
web-plays = Engine for { $what } game files
web-deck = <b>Steam Deck:</b> in Desktop Mode, download { $file } and open it — it installs the launcher and adds it to Steam with artwork, ready for Game Mode.
web-launcher-github = Launcher builds on GitHub
web-launcher-source = Warpzone is open source (MIT): source code and all releases on GitHub
web-open-source = Warpzone is open source (MIT)
web-launcher-soon = The first launcher release is on its way; until then, games work on their own.
web-hero-1 = Play together.
web-hero-2 = Across games.
web-lead = Warpzone connects players of independent games directly — through NAT hole-punching, with a relay when that fails — and adds rooms, private games, ranked ladders with seasons, leaderboards and a moderated mod archive. Games integrate a small library; the launcher shows everything in one place. You never need it to play.
web-browse = Browse games
web-get-launcher = Get the launcher
web-stat-games = games
web-stat-rooms = open rooms
web-stat-players = players in rooms
web-stat-mods = mods
web-games-sub = Some games here are new engines for classics. They read the files of your own copy of the original and never change it. The launcher only installs and updates the engines.
web-rooms-sub = Public rooms right now. Private games use a join code or an invite link and are never listed.
web-how = How it works
web-how-sub = No accounts with passwords, no e-mail, no chat — just play.
web-step-1 = Get a game
web-step-1-text = Download it here or install it with the launcher, which keeps it updated and shows what changed.
web-step-2 = Find or host a room
web-step-2-text = Browse open rooms by language, skill and style, or host a private one and share its 6-letter code or invite link.
web-step-3 = Connect directly
web-step-3-text = Players connect peer to peer (IPv6 first, then IPv4 hole-punching). If that fails, the relay carries the traffic — encrypted end to end.
web-step-4 = Compete and create
web-step-4-text = Optional ranked queues with quarterly seasons and leaderboards. Mods sync automatically when you join a modded room.
web-launcher-title = Warpzone launcher
web-launcher-sub = One small app for every Warpzone game: install and update games, browse rooms of all games without launching them, join with one click, manage mods. Linux, Windows and Steam Deck, and for Android with the games that run there.
web-description = Play independent games together: rooms, hole-punching with relay fallback, ladders, leaderboards and mods.
web-project-page = Project page
web-you-need = You need: { $what }
web-ladder = Ladder
web-ladder-sub = Ranked play is optional. Seasons follow the calendar; ratings carry over with a soft reset.
web-season = Season { $season }
web-placing = {" · "}{ $count } placing
web-th-player = Player
web-th-rating = Rating
web-th-games = Games
web-season-empty = Season { $season } has no ranked players yet.
web-season-placing = {" "}{ $count } placing.
web-unavailable = Unavailable.
web-leaderboards = Leaderboards
web-th-record = Record
web-th-board = Board
web-board-players = { $count ->
    [one] 1 player
   *[other] { $count } players
}
web-no-records = No records yet.
web-mods = Mods
web-mods-sub = Categories: { $categories }. Every mod version is reviewed by a moderator before it appears.
web-mods-code-short = {" "}Mods for this game can contain code.
web-mods-none = No mods published yet.
web-th-mod = Mod
web-th-category = Category
web-th-author = Author
web-th-version = Version
web-th-downloads = Downloads
web-whats-new = What's new
web-whats-new-sub = From the project's release notes. Games and the launcher show these after every update.
web-on-github = on GitHub
web-mod-by = by { $author } · { $license } · { $count } downloads
web-homepage = Homepage
web-mods-code = Mods for this game can contain code. Only install mods from authors you trust.
web-th-dependencies = Dependencies
web-th-size = Size
web-th-published = Published
web-yanked = yanked
web-download = Download
web-mods-auto = The launcher and games that use Warpzone install mods with their dependencies automatically.
web-join-title = Join a game
web-join-looking = Looking up the room…
web-join-open = Open in the Warpzone launcher
web-join-own-menu = Games with Warpzone built in can also join from their own online menu with the room's code.
web-join-how = How joining works
web-join-private = This room is private or no longer open. If you have an invite link, open it in the launcher.
web-join-line = { $game } · { $players }/{ $max } players · version { $version }
web-join-description = Join a Warpzone room
web-not-found = Not found
web-not-found-text = That page does not exist. <a href="/">Back to the start page</a>.
web-tip-yes = yes
web-tip-partly = partly
web-tip-no = not supported yet
web-tip-na = does not apply
web-badges-label = Warpzone features this game does not support yet
web-features = Warpzone features
web-features-unstated = This game has not stated yet which of the <a href="/warpzone-game">recommended features</a> it supports.
web-features-sub = Which of the <a href="/warpzone-game">recommended features</a> this game supports today. Features it does not support yet are marked on its art, here and in the launcher.
web-status-yes = Yes
web-status-partly = Partly
web-status-no = Not yet
web-status-na = Does not apply
web-status-unstated = Not stated
web-baseline-title = Recommended features
web-baseline-sub = What we recommend a game on Warpzone supports, and what the library does for each feature. Games mark what they do not support yet with these icons, struck through, on their art.
web-baseline-agents = For AI agents: add Warpzone to a game
web-tip-unstated = { $feature }: not stated
web-chip-singleplayer = Play alone
web-chip-bots = Computer players
web-chip-local_players = Up to { $n } on one screen
web-chip-local_modes = Couch play
web-chip-online_players = Up to { $n } online
web-chip-coop_campaign = Campaign together
web-chip-archon = Share one side
web-chip-resilient = Join and leave any time
web-chip-input = Controls
web-chip-ladder = Ranked matches
web-chip-leaderboards = Leaderboards
web-chip-achievements = Achievements
web-chip-mods = Mods
web-chip-replays = Replays
web-chip-spectators = Watch games
web-chip-sync = Cloud sync
web-chip-offline = Plays offline
web-chip-translations = Languages
web-chips-partly = Partly:
web-chips-not-yet = Not yet:
web-chips-all = All functions
web-how-to-play = How to play: <a href="/download">get Warpzone</a>, press Install on this game, and it starts.
web-how-to-play-data = How to play: <a href="/download">get Warpzone</a>, press Install on this game, and the launcher finds your own game files by itself.
web-how-to-play-data-optional = How to play: <a href="/download">get Warpzone</a>, press Install on this game, and the launcher finds your own game files by itself if you have them.
web-matrix-legend = { $yes } yes · { $partly } partly · { $no } not yet · { $na } does not apply · ? not stated. Hover a mark for details.
web-glance = At a glance
web-glance-sub = The features we recommend for a game on { $name }. A game marks what it does not support yet — the same icon, struck through, on its art in the launcher and here.
web-which = Which game has what
web-developers = For developers: the descriptor's <a href="{ $src }/blob/main/docs/descriptors.md#features"><code>[features]</code></a>, the <a href="{ $src }/blob/main/docs/integration.md">integration guide</a> and <a href="/for-ai-agents">the brief for AI agents</a>.
web-baseline-description = The features we recommend for a game on Warpzone, what the library does for each, and which game supports what.
web-english-only = This document is in English only.
web-agents-formats = The same as Markdown: <a href="/for-ai-agents.md">/for-ai-agents.md</a> · for crawlers and agents: <a href="/llms.txt">/llms.txt</a>
web-agents-description = If you were asked to turn a game into a warpzone.gg game: the steps and the checklist.
web-legal-contact = Contact: { $link }
web-legal-no-contact = This instance has not published a contact address.
web-legal-description = What this service stores, who can see it, and how to delete it.
web-download-none = No launcher is published here yet.
web-download-sub = The launcher for this server: it installs and updates every game here, and itself.
web-download-android = On Android: open this page on the phone, tap Android, and allow your browser to install apps when it asks.

# The public start page (X-Warpzone-View: public).
web-pub-nav-offers = What it offers
web-pub-nav-features = Recommended features
web-pub-sign-in = Sign in
web-pub-hero-1 = One library.
web-pub-hero-2 = Every game online.
web-pub-lead = Warpzone is a library that games link to — as a Rust crate or a small C library — and a server that does the rest: rooms and private games, direct connections with a relay when they fail, ranked ladders, leaderboards, cloud sync, replays and mods. A launcher installs and updates every game built on it.
web-pub-description = Warpzone is a library that puts games online: rooms, direct connections with a relay, ladders, leaderboards, cloud sync, replays, mods and a launcher.
web-pub-offers-sub = One small server and one library. A game uses what it needs and leaves the rest.
web-pub-o-rooms = Rooms and private games
web-pub-o-rooms-text = Public rooms by language, skill and style; private games with a six-letter code or an invite link.
web-pub-o-net = Direct connections
web-pub-o-net-text = Peer to peer, IPv6 first, then IPv4 hole-punching. When nothing gets through, a relay carries the traffic, encrypted end to end.
web-pub-o-ranked = Ladders and leaderboards
web-pub-o-ranked-text = Ranked matchmaking with OpenSkill ratings and seasons; scores and times compared per board and level.
web-pub-o-accounts = Accounts and friends
web-pub-o-accounts-text = Accounts without passwords or e-mail, one per controller, with friends, parties, presence and achievements.
web-pub-o-sync = Cloud sync
web-pub-o-sync-text = Settings, progress and savegames follow each player to every device, and everything works offline.
web-pub-o-replays = Replays and spectators
web-pub-o-replays-text = Matches are recorded, can be watched live or later, and played on from any point.
web-pub-o-mods = Mod archive
web-pub-o-mods-text = Moderated mods per game, installed with their dependencies when a player joins a modded room.
web-pub-o-launcher = Launcher and updates
web-pub-o-launcher-text = One app for Linux, Windows, Steam Deck and Android installs and updates the games, shows what changed and joins rooms with one click.
web-pub-features-sub = What we recommend every game built on Warpzone supports. Each game states what it has; whatever it lacks is marked.
web-pub-games-sub = Games built on Warpzone, and which of the recommended features each one implements.
web-pub-games-none = No games are listed yet.

# The private beta (2026-12-21): /beta, where the beta key is entered.
web-beta-link = Beta key
web-beta-title = Private beta
web-beta-text = Some games are still in a private beta. The beta key unlocks them on this website; enter it in the launcher (Settings) to install and play them.
web-beta-placeholder = Beta key
web-beta-submit = Unlock
web-beta-wrong = That key is not right.
web-beta-on = This browser is in the private beta: every game is shown.
web-beta-leave = Leave the beta
