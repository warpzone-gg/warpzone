# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## Warp menu

wz-menu-resume = Resume
wz-menu-change-mode = Change mode
wz-menu-switch-game = Switch game
wz-menu-players = Players
wz-menu-quit = Quit to menu
wz-menu-hold = Hold to quit

## Switching games

wz-switch-title = Switch game
wz-switch-install = Will be installed first
wz-switch-none = There is no other game everybody here can play.

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } is starting in the background …
wz-seamless-waiting-save = { $game } is waiting for its last save to be written …
wz-seamless-loading = { $game } is loading the save …
wz-seamless-connecting = { $game } is connecting the players …
wz-seamless-waiting-players = { $game } is waiting for the other players …
wz-seamless-waiting-machines = { $game } is ready, waiting for { $count ->
    [one] one more player
   *[other] { $count } more players
} …
wz-seamless-ready = { $game } is ready
wz-seamless-saving = { $game } is saving …
wz-seamless-saved = { $game } is saved
wz-seamless-failed = Could not switch to { $game }: { $reason }
wz-seamless-seconds = { $seconds } s

## Seat tiles

wz-tile-keyboard = Keyboard
wz-tile-touch = Touch
wz-tile-controller = Controller
wz-tile-remote = Online
wz-tile-seat = Seat { $seat }
wz-tile-seat-shared = Seat { $seat } (shared)
wz-tile-spectating = Watching
wz-tile-disconnected = Disconnected
wz-tile-ai = Computer, level { $level }
wz-tile-idle = Idle

## Pause screen

wz-pause-title = Paused
wz-pause-menu = Paused by { $player }
wz-pause-controller = Controller disconnected: { $player }
wz-pause-peer = Connection lost: { $players }
wz-pause-joining = A player is joining…

## Account picker

wz-account-guest = Guest
wz-account-link = Enter link code
wz-account-new = New account

## Sync prompts

wz-sync-newer-title = Newer progress
wz-sync-newer = Use the newer progress?
wz-sync-newer-from = Use the newer progress ({ $source })?
wz-sync-conflict = Progress changed here and on another device. Use the other device's progress instead of this one's?
wz-sync-conflict-from = Progress changed here and on another device. Use the other device's progress ({ $source }) instead of this device's?
wz-sync-use = Use it
wz-sync-keep = Keep this device's
wz-sync-always-newest = Always use the newest
wz-sync-upload-title = Upload progress
wz-sync-upload = Upload your progress to your Warpzone account?
wz-sync-upload-yes = Upload
wz-sync-not-now = Not now
wz-sync-always = Always
wz-sync-save-title = Upload savegame
wz-sync-save-one = Upload "{ $title }" to your Warpzone account, to continue it on other devices?
wz-sync-save-many = Upload { $count } savegames to your Warpzone account, to continue them on other devices?

## Times

wz-ago-now = just now
wz-ago-minutes = { $count ->
    [one] a minute ago
   *[other] { $count } minutes ago
}
wz-ago-hours = { $count ->
    [one] an hour ago
   *[other] { $count } hours ago
}
wz-ago-yesterday = yesterday
wz-ago-days = { $count } days ago

## Bots

wz-bot-beginner = Beginner
wz-bot-easy = Easy
wz-bot-normal = Normal
wz-bot-tricky = Tricky
wz-bot-hard = Hard
wz-bot-expert = Expert
wz-bot-master = Master

## Warp menu (docs/warp-menu.md)

wz-pause-devices = Controllers changed: { $players }
wz-ui-tab-players = Players
wz-ui-tab-mode = Game mode
wz-ui-tab-saves = Saves
wz-ui-tab-switch = Switch game
wz-ui-sum-players = { $n ->
    [one] 1 player
   *[other] { $n } players
}
wz-ui-sum-players-ai = { $n ->
    [one] 1 player
   *[other] { $n } players
} · { $ai } AI
wz-ui-sum-saves = { $n ->
    [one] 1 save
   *[other] { $n } saves
}
wz-ui-sum-switch = { $n ->
    [one] 1 game fits
   *[other] { $n } games fit
}
wz-ui-resume = Resume
wz-ui-restart = Restart
wz-ui-main-menu = Main menu
wz-ui-quit = Quit game
wz-ui-cancel = Cancel
wz-ui-hint-move = Move
wz-ui-hint-select = Select
wz-ui-hint-back = Back
wz-ui-hint-tab = Tab
wz-ui-hint-row-buttons = Buttons in the row
wz-ui-hint-row-value = Row / value
wz-ui-hint-list = List · open
wz-ui-hint-back-done = Back · done
wz-ui-hint-figure = Figure
wz-ui-confirm-restart = Start a new match with the same players and settings?
wz-ui-confirm-main-menu = Go to the main menu?
wz-ui-confirm-quit = Quit the game?
wz-ui-confirm-load = Load this save?
wz-ui-confirm-delete = Delete this save?
wz-ui-confirm-remove = Remove this figure? The player then only watches, and the list of games that fit changes with it.
wz-ui-confirm-autosave = The current state is saved automatically first.
wz-ui-load = Load
wz-ui-delete = Delete
wz-ui-remove = Remove
wz-ui-add-player = + Player
wz-ui-add-ai = + AI
wz-ui-edit-figures = Set up figures
wz-ui-invite = Invite online
wz-ui-free-slots = { $n ->
    [one] + 1 free seat
   *[other] + { $n } free seats
}
wz-ui-main-input = main input
wz-ui-remembered = remembered
wz-ui-remapped = own buttons
wz-ui-unplugged = unplugged · waiting
wz-ui-no-controller = no controller
wz-ui-main-badge = Main account · progress
wz-ui-figures-n = { $n } figures
wz-ui-guest = guest
wz-ui-ai = AI
wz-ui-ai-like-all = AI · like all
wz-ui-nobody = Nobody
wz-ui-nobody-steers = nobody controls it
wz-ui-stands-still = stands still
wz-ui-ai-takes-over = AI takes over
wz-ui-who-plays = Who plays?
wz-ui-give-figure = + Give a figure
wz-ui-own-rules = { $n ->
    [one] 1 own rule
   *[other] { $n } own rules
}
wz-ui-seat = Seat { $n }
wz-ui-account = Warpzone account
wz-ui-guest-note = Guest · options last until the session ends
wz-ui-who-title = { $input }: who plays?
wz-ui-who-text = Colour, figure and player options come from the account at once. The assignment is remembered on this device until somebody changes it, across warps and restarts.
wz-ui-who-text-taken = Now { $player }. Whoever takes the controller plays with their own options from their account; { $player } then watches. The assignment is remembered on this device until somebody changes it.
wz-ui-who-holds = holds it now
wz-ui-who-new = + Create a new account
wz-ui-who-link = Connect your own account with a link code
wz-ui-who-guest = Play as a guest
wz-ui-who-nobody = Nobody · leave the controller free
wz-ui-who-remap = Remap this controller's buttons
wz-ui-steer-title = Who controls { $figure }?
wz-ui-steer-text = Applies at once, mid-game. Whoever takes over plays this figure on with its state; their account does not change.
wz-ui-steers-n = { $n ->
    [one] controls 1 figure
   *[other] controls { $n } figures
}
wz-ui-no-figure = has no figure
wz-ui-details = Details
wz-ui-take-over = Take over { $figure }
wz-ui-let-go = Give up { $figure }
wz-ui-make-main = Make main account
wz-ui-ai-opponent = AI opponent
wz-ui-add-player-title = Who gets the new seat?
wz-ui-main-title = Main account: { $from } → { $to }
wz-ui-main-copy = Copy { $from }'s progress to { $to }
wz-ui-main-copy-detail = You play on where you are. The other account's own progress is backed up first.
wz-ui-main-load = Load { $to }'s progress
wz-ui-main-load-detail = The game jumps there at once. The current state is saved automatically first.
wz-ui-main-load-fresh = No progress yet: it starts from the beginning. The current state is saved automatically first.
wz-ui-applies-now = { $option }: { $value } – applies now
wz-ui-applies-next = { $option }: { $value } – applies from the next round
wz-ui-map-pending = { $option }: { $value } …
wz-ui-help-next-round = Applies from the next round.
wz-ui-help-at-start = Takes effect at the start of a round: from the next round or restart.
wz-ui-per-player = optionally also per player
wz-ui-deviating = { $n } differ
wz-ui-sub-default = Default
wz-ui-sub-changed = { $n } changed
wz-ui-sub-mods = { $on } of { $of } on
wz-ui-on = On
wz-ui-off = Off
wz-ui-ai-opponents = AI opponents
wz-ui-ai-count = Number of AI opponents
wz-ui-ai-all = Strength of all AI
wz-ui-save = Save
wz-ui-save-name-hint = Name (optional)
wz-ui-rename = Rename
wz-ui-save-players = { $players ->
    [one] 1 player
   *[other] { $players } players
}
wz-ui-save-players-ai = { $players ->
    [one] 1 player
   *[other] { $players } players
} + { $ai } AI
wz-ui-save-round = round { $round }
wz-ui-auto-warp = automatic · on the warp to { $game }
wz-ui-auto-map = automatic · before a map change
wz-ui-auto-restart = automatic · before a restart
wz-ui-auto-main-menu = automatic · before the main menu
wz-ui-auto-quit = automatic · on quitting
wz-ui-auto-load = automatic · before loading a save
wz-ui-auto-main-account = automatic · before changing the main account
wz-ui-switch-recent = Played last with exactly you
wz-ui-switch-others = All others
wz-ui-switch-hidden = { $n } hidden (do not fit this round)
wz-ui-unfit-players = only up to { $max } players
wz-ui-unfit-local = only { $max } players per device
wz-ui-unfit-missing = { $players } lack the game
wz-ui-unfit-online = cannot be played online
wz-ui-unfit-here = cannot be played on this device
wz-ui-control = Control
wz-ui-card-rules = Game rules
wz-ui-card-look = Appearance
wz-ui-card-seat = Seat
wz-ui-when-idle = When nobody controls it
wz-ui-add-seat-for = + Another seat for { $player }
wz-ui-remove-seat = Remove seat
wz-ui-like-game = like the game: { $value }
wz-ui-like-game-short = like the game
wz-ui-own-n = { $n } own
wz-ui-overview = ‹ Overview
wz-ui-remap-saved = New button layout saved
wz-ui-remap-kept = Not confirmed · the old layout stays
wz-ui-remap-duplicate = Already { $function } · press another button
wz-ui-remap-skipped = { $function } skipped, stays as it was
