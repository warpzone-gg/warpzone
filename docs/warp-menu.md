# The warp menu

Every Warpzone game shows the same **warp menu** (2026-11-17): the same
tabs, rows, footer and buttons in every game, drawn in the game's own style.
This page is the reference. It is the English form of the behaviour notes
that come with the prototype:

* [`warp-menu/prototype.html`](warp-menu/prototype.html) — the clickable
  prototype (open it in a browser; the demo bar on top switches game,
  devices and input). Its texts are German, its names are examples.
* [`warp-menu/VERHALTEN.md`](warp-menu/VERHALTEN.md) — the binding behaviour
  notes in German, as of 2026-11-16 ([rendered](warp-menu/verhalten.html)).

Where prototype and notes disagree, the notes win and one of the two is
corrected. Where this page and older docs disagree, this page wins (it
replaced the tile layout of warp menu 0.2, see [the change](#what-changed)).
The kit implements the model: [`warpzone_kit::warp_ui`](../crates/kit/src/warp_ui/mod.rs),
C: the "warp menu" section of `warpzone.h` ([kit](kit.md#the-warp-menu)).

**For game ports:** rebuild this behaviour exactly, in the game's engine. Do
not copy the prototype's HTML. Graphics, font, colours and sounds come from
the game's own main menu; layout, order, buttons and everything below that
says **must** are fixed. What a game does not have (teams, crests) it leaves
out — it never puts something new in that place.

* [1. Ground rules](#1-ground-rules)
* [2. Layout](#2-layout)
* [3. Controls](#3-controls)
* [4. Tab Players](#4-tab-players)
* [5. Tab Game mode](#5-tab-game-mode)
* [6. Changing the map](#6-changing-the-map)
* [7. Tab Saves](#7-tab-saves)
* [8. Tab Switch game (warp)](#8-tab-switch-game-warp)
* [9. Footer](#9-footer)
* [10. Acceptance before every release](#10-acceptance-before-every-release)
* [Who does what: kit and game](#who-does-what-kit-and-game)
* [Decided, and open questions](#decided-and-open-questions)

## 1. Ground rules

1. **Everything is reachable with a controller alone.** Every button, every
   ✕, every text field that mouse or finger reach. Tried with a controller
   before every release (§10).
2. **No keyboard keys on buttons.** Who plays with a keyboard has a mouse and
   clicks. Controller glyphs (A, B, X, Y, LB, RB, ☰, ⧉, ✚) show only while
   the last input came from a controller; a real click or tap hides them.
3. **Settings apply at once.** No change needs a restart of the game or the
   round — not even the map (§6). Every player and game option changed in the
   warp menu takes effect immediately, mid-game.
4. **Nothing is lost.** Before anything replaces the running state (warp, map
   change, restart, main menu, quit, loading a save) the game saves
   automatically. Because everything can be brought back, the warp itself
   does not ask.
5. **The same everywhere, in the look of the game** (2026-11-09). Content,
   layout and controls are identical in every game: the same tabs in the
   same place, the same footer, the same buttons — who knows it from one game
   uses it in any other without thinking. The look belongs to the game:
   background, frames, font, colours and sounds as in that game's main menu,
   so it feels like a menu of this game, never like a foreign body. The look
   never changes the layout.
6. **Pause.** The game stops at once (2026-11-09), online for every device of
   the round too:
   * when anybody opens the warp menu, locally or online;
   * when a controller is plugged in or pulled out at any device of the
     round. Every device must notice that. The warp menu then opens by itself
     on the Players tab, and people sort out who has which controller.
   * It goes on only when everybody who has the menu open chose Resume.
     Online, the other devices show "Pause · Kim is in the warp menu".
7. **16:9 view.** The menu lies as an overlay over the running game and fits
   a 16:9 picture, also a small one (phone, Deck). With little height, tabs
   and footer become one line each and the tabs' mini summaries are dropped,
   so the tab content keeps its room.

## 2. Layout

* Four tabs on top: **Players · Game mode · Saves · Switch game**, with LB
  on the left and RB on the right as glyphs while a controller is used.
* Each tab shows a mini summary under its name:
  * Players: a coloured dot per seat (AI seats square), and "4 players · 2 AI".
  * Game mode: what matters most in this game, e.g. "Free for all · 5 wins"
    or "Skirmish · Glacier Bay". Each game picks its one or two options.
  * Saves: how many, and the time of the newest.
  * Switch game: how many games fit this round.
* Below: the open tab's content, scrollable.
* A hint line (controller mode only): ✚ Move · A Select · B Back · LB/RB Tab,
  plus "◀▶ Buttons in the row" when the focused row has buttons of its own.
* At the bottom the footer: **▶ Resume** (highlighted) · **↻ Restart** ·
  **⌂ Main menu** · **⏻ Quit game** (red).

## 3. Controls

Controller:

* **Start (☰)** opens the menu in the game. In the menu Start means Resume;
  in a dialog it cancels; on the on-screen keyboard it is "Done".
* **View (⧉)**: quit the game, asks first.
* **D-pad and left stick** move only inside the open tab. They never reach
  the tabs or the footer.
  * Held, they repeat: first repeat after about 320 ms, then every 140 ms.
    The stick counts from about 60 % deflection.
  * On an option row, ◀▶ change the value.
  * On a list row with buttons of its own (✕, Rename), ◀▶ move from the row
    to its buttons and back; ▲▼ go on to the next row. Without this rule
    "delete bot" or "rename save" cannot be reached with a controller — the
    first prototype's mistake.
* **A**: select. On a text field A opens the on-screen keyboard. On an option
  row A opens the **value list** (below).
* **B**: back, in this order: close the dialog → in the figure cards: close
  the value list or the card's submenu, then "this controller is done" (§4)
  → close the menu. When a dialog closes (any way), the focus is back on
  what opened it.
* **LB / RB**: previous / next tab, in a circle. In the figure cards: the
  previous / next figure instead.
* **X**: restart (asks). On the on-screen keyboard X deletes a character.
* **Y**: main menu (asks).
* X, Y, Start and View are the footer's buttons. In a dialog they do nothing,
  except as described.

**Value list.** Wherever ◀▶ choose between values (every option of the Game
mode tab, the map, and in the figure cards control, colour, variant, team,
own rules) there is also a list:

* A on the row opens a popup titled with the option's name, every value
  below each other, the current one highlighted (✓) and focused.
* ▲▼ choose, A takes the value and closes the list. The focus is back on the
  same option row, never at the top of the tab.
* Cancel is fixed on **B**. The d-pad never reaches the cancel button (▲▼
  stay in the values); it is there for mouse and touch only. After
  cancelling, the focus is on the same option row too.
* Values that cannot be chosen (other seats' colours) are pale with "taken"
  and skipped.
* Taking a value acts exactly like ◀▶: it applies at once with the same
  message; a map change autosaves first (§6).
* Mouse and touch: a click on the value in the middle opens the same list;
  ‹ › step directly.

Mouse and touch: everything is clickable, the tabs and the footer too; ‹ ›
on options, colour swatches, ✕.

Keyboard: arrows, Enter, Esc, Q/E for the tabs. The keyboard is only a spare
controller. No key is ever written on a button (rule 2).

**Text fields** (save name, rename, new account): what counts is the last input.

* Mouse and keyboard: a click on the field (or the arrows onto it) puts the
  cursor in at once; one types directly.
* Controller (also the touch controller): moving onto the field only
  focuses it. Only **A** opens the menu's own on-screen keyboard. A keyboard
  must never open just because the focus landed on a field.
* Touch: tapping the field is the A; only then the system keyboard comes.
  No field gets the focus by itself (opening a tab or dialog), or the
  keyboard pops up unasked on phone and tablet.

**On-screen keyboard** (controller):

* Layout: digits, QWERTZ with umlauts and ß, the marks `- . !`, below ⇧,
  space, ⌫ and Done.
* The first character is upper case, then it goes on in lower case.
* A types a character, X deletes one, Start is Done, B cancels.
* At most 40 characters. Left empty, the automatic name applies.
* On the Deck, Steam's keyboard may be used instead, but only if it opens and
  closes reliably by itself.

## 4. Tab Players

### Four things and three links (2026-11-09)

The tab shows a chain: **input → player → figure**.

* **Device**: laptop, PC, phone, tablet, Steam Deck. Any number of devices
  take part in a round, in the same room or online.
* **Input**: every device has exactly one **main input** (laptop/PC: keyboard
  + mouse; phone/tablet: touch; Steam Deck: its built-in controller) plus any
  number of plugged-in controllers. Android, Linux, Windows and the Deck all
  take controllers. **Every input of every device of the round is in the
  Players tab.**
* **Player**: a Warpzone account or a guest.
* **Figure**: what is controlled in the game (a blob, an archer, a base).

The links:

1. **Input → player** is **stored on the device the input is attached to**
   and stays until somebody actively changes it — across warps into other
   games, the end of a game and restarts of the device. Plugging in the same
   controller tomorrow, it is the same player again; after a warp the same
   controllers drive the same accounts. The controller is recognised by its
   stable identity (Bluetooth address, or vendor, model and serial number),
   not by plug order. (Kit: `<home>/controllers.json`,
   [`warpzone_core::controllers`](../crates/core/src/controllers.rs).)
   The launcher's *Who plays?* edits the same assignment (2026-11-17,
   [launcher](launcher.md#local-party)). It reads no serials and keeps a
   controller under its model's key; `Controllers::holder` lets the newer
   of the two assignments (with and without serial) count for both.
2. **Player → figure**: which figure a player gets in a game (colour,
   variant, game-specific options) is stored in their **Warpzone account**
   (their player settings for the game).
3. **Figure ← AI**: AI figures have no input and no device. They belong to
   the game, have every setting a figure has, and can be **taken over by a
   player at any time**.

Any link may be missing, and that is shown, not hidden:

* a controller that belongs to no player;
* a player with a controller but no figure right now;
* a player without a controller (gave theirs away, watches);
* a figure nobody controls.

### Layout of the tab

* On top: **＋ Player**, **＋ AI**, **✎ Set up figures**, **🌐 Invite online**
  and "x of y figures · n devices". With every seat taken, ＋ Player and ＋ AI
  are disabled. Invite online is here only, not again further down.
* Then the chain in three columns **Input · device → Player → Figure in the
  game**, as **one single list without headings** (2026-11-15: the many
  sections were too much). Each group is one player (or one AI figure) with
  their inputs on the left and their figures on the right; someone with two
  controllers or two figures gets them below each other in their group. A
  missing link shows in the cell itself, dashed, instead of a section of its
  own. Order:
  1. players with a figure;
  2. AI figures (left "AI · no controller", middle "🤖 AI · strength");
  3. figures nobody controls (middle "nobody · stands still" or "AI takes
     over", the group bordered reddish);
  4. players without a figure (right "＋ Give a figure" with what the account
     would bring: "from the account: Orange (taken, a replacement here)";
     group dashed);
  5. controllers without a player (middle "Who plays?"; group dashed);
  6. last, a slim row "＋ 3 free seats" while seats are free.
* There is no device row any more: every input names its device ("💻 Laptop
  (here)", "Kim's phone").
* Every cell is a target of its own for d-pad and stick: ◀▶ change the
  column, ▲▼ the row. A on a cell:
  * **Input** or "Who plays?": "Who plays?" (below), asking that input. A
    controller becomes free there with "Not playing" in the list, or with no
    choice and Start (2026-11-18).
  * **Player**: what this player has and can do: inputs, account options for
    this game, "＋ Figure from the account", "Take over <colour>" for every AI
    figure and every figure nobody controls, "Give up <colour>" for their own
    figures, "★ Make main account".
  * **AI** or **nobody** in the middle: "Who controls <colour>?": every
    player of the round, 🤖 AI or "Nobody · the figure stands still", and
    "Details".
  * **Figure**: the figure cards (all figures at once, below); this
    controller's cursor is on this figure.
  * **＋ Give a figure**: creates a figure from the account; with every seat
    taken it opens the player's view to take one over instead.
* An input shows its device, "main input", "📌 remembered" when it is
  assigned to someone, "🎛 own buttons" with a remapped layout and "🔌
  unplugged · waiting" when pulled out. A figure shows colour, variant, team,
  seat and "✎ n own rules" (§5).
* In the small 16:9 picture the three columns stay; extra info such as "main
  input" and the crest is dropped there.
* Inputs of other devices can be reassigned from any device of the round;
  the change is stored on the device the input is attached to. Remapping
  buttons works only at the device itself (one has to press them).

**Who plays?** (one input; superseded in its form by the next section, 2026-11-17/18 — the remap rules hold): the accounts of the input's device, "＋ Create a
new account", "🔗 Connect your own account with a link code", "Play as a
guest", "Nobody · leave the controller free" and, small at the bottom,
"Remap this controller's buttons". Whoever takes a controller plays with
**their own** options from their account, not the previous holder's figure;
the previous holder then watches (decided 2026-11-09). Remapping asks for
every function in turn (a step nobody answers is skipped after 8 s and stays
as it was; a button already used is refused), and the new layout must be
confirmed with its own new A within 15 s, else the old one stays — nobody
locks themselves out. It is stored on this device for this controller and
holds in every Warpzone game.

### Who plays? as one big controller (2026-11-18)

For now **in the prototype only**, so the owner can try it (the request:
"Erstmal nur im Prototypen anpassen, damit ich testen kann"). Until the
owner approves it, the launcher keeps the 2026-11-17 form described in
[launcher](launcher.md#local-party) (a panel per controller, fixed actions
on the sticks, Start "not playing").

The games build this form (2026-11-18: first one arena game, then VERA20k;
the request: "also implement the New warp ui in red alert 2 and make sure
both it and [the first game] are faithful to the prototype"). Faithful means: every tab and dialog
side by side with [the prototype](warp-menu/prototype.html) at the same
resolution, every difference fixed, deviations only where the game cannot
and named. The kit has it as a model,
[`warp_ui::who_plays`](../crates/kit/src/warp_ui/who_plays.rs)
([kit](kit.md#the-warp-menu)): the game draws it and seats the result.

"Who plays?" is **one big drawn controller for everybody** (the request:
"Die Aufteilung in verschiedene Controller pro Spieler gefällt mir nicht.
Einen großen Controller anzeigen."), and every controller answers **on
itself** with one press. It appears at the start, when a new controller is
plugged in, and with A on an input in the Players tab.

* **The drawing**: a controller outline in PlayStation layout: D-pad top
  left, A/B/X/Y top right, both sticks bottom left and right, View "List"
  and Start "Go" in the middle, LB/RB and LT/RT on top. Names stand outside
  **next to the button** (left half left, right half right), with a line to
  it and the button symbol in front (A green, B red, X blue, Y yellow).
  **Only bound buttons** have a name and are bright.
* **Everything but Start and View is an account** ("alles mit Spielern
  belegen, außer Start"). Every account has a fixed button, on this device
  in the order the accounts came: **A, B, X, Y, D-pad ▲ ▶ ▼ ◀, left stick
  ▲ ▶ ▼ ◀, right stick ▲ ▶ ▼ ◀, LB, RB, LT, RT, L3, R3** — 22 buttons; the
  sticks count in **four directions** again. Account 23 and later are in the
  list only.
* **Choosing**: every controller presses its name's button. The name gets
  that controller's mark ("🎮2" in its colour), the button a ring in that
  colour; the strip on top shows each controller's state ("✓ Kim", "Kim ·
  before", "choosing …", "not playing"). All choose **at the same time**.
  An account another controller has moves here; that one has nobody again
  and chooses again (2026-11-22: it counted as that one's answer, so with
  auto-close the dialog closed before the second controller had pressed).
  Changing one's mind = pressing another button.
* **Pre-selected**: whoever holds the controller now, at the start the
  remembered assignment (dashed mark, "bisher"). The launcher pre-selects
  only who already sits, never last time's assignment (2026-11-22: "Jeder
  muss seinen Knopf drücken").
* **Start goes at once**, on any controller, with the assignment as it is
  ("Startet sofort mit allen Controllern, wie sie aktuell [belegt] sind. Wer
  noch nichts ausgewählt hat, spielt nicht mit."). A controller without a
  choice is free afterwards; a player who had it keeps the figure, which
  waits.
* **Closes by itself** 3 s after every asked controller (all at the start,
  only the new one for a newly plugged controller) has chosen itself and
  nobody types; any further press restarts the 3 s, Start goes at once. This
  keeps the 2026-11-17 rule ("automatisch beenden") while a mis-press can
  still be corrected.
* **View switches everybody to the list** and back ("Back schaltet um zu
  einer Listenansicht für alle im Vollbild, wo alle Accounts gelistet
  sind"): full screen, **never scrolling** — columns and size are chosen so
  that every account and action fits, so that all controllers can use it at
  once. **One cursor per controller** (frame and mark in its colour), moved
  with the D-pad or left stick, A chooses.
* **Only in the list**: "＋ New account", "Play as a guest", "🔗 Enter link
  code", plus "Not playing" (take back one's choice) and "🎛 Remap buttons"
  (controllers of this device only).
* **Typing for everybody at once** (a new name, a link code): below the list
  the typing controllers' fields (in their colours) and **one shared
  on-screen keyboard** with **one cursor per controller**; A types, X
  deletes, Y space, Start done, B cancels. Names get a capital first letter,
  an existing name is refused; a link code (8 characters — 6 until 2026-11-19, which cut real codes off —, from the phone's
  Warpzone app "Account › Connect device") is checked as soon as it is
  complete. A new account gets the next free button and the message says
  which.
* Mouse and touch tap a name, a button or a list entry. While it is open the
  game is paused (ground rule 6).

### Game start and hand-over (2026-11-17)

* **No or one controller**: no question. The game takes the assignment it
  was handed (by the launcher or the previous game), else the device's
  account. Changing it is always possible in the warp menu › Players.
* **Two or more controllers**: at the start "Who plays?" appears at once,
  so every controller says once who holds it. The stored assignment of last
  time is pre-selected; Start takes it at once, it closes by itself only
  once every controller has pressed (2026-11-18).
* **Hand-over**: what was answered in the launcher (or the first game) goes
  to the next game and from there to the one after, also on a warp. As long
  as **the same controllers stay connected**, no further game asks. A
  controller is recognised by its stable identity (links above). Format:
  kit `HandoffInput` — `WARPZONE_INPUTS` from the launcher and `inputs` in
  a hand-off ([kit](kit.md#the-hand-over-of-answered-inputs-2026-11-17)).
* **A new controller** (also at the start, in addition to the handed-over
  ones): only it is asked; the others play with their assignment.
* **A controller goes off or is pulled out**: pause, the warp menu opens
  the Players tab; the figure waits ("🔌 disconnected · waiting"). The same
  controller coming back belongs to the same player again, without a
  question. A controller without a player that comes back is asked.
* Everything stays changeable in the warp menu › Players at any time.
* **Built in the games from 2026-11-18**, one arena game first, then
  VERA20k, both faithful to the prototype (2026-11-18): the game asks with the kit's
  `who_plays` and reads the hand-over (`WARPZONE_INPUTS`, hand-off
  `inputs`). Until then (2026-11-17) only the launcher had it.

### Main account (2026-11-09)

A game always has exactly **one main account**. Any number of accounts play
along, but the game keeps what does not belong to the whole round in the
main account. Each game decides and names what that is; typically:

* campaign progress (Settlers II: Roman campaign, chapter 1);
* unlocked missions, towers, arenas, characters, abilities;
* best times and statistics;
* campaign saves;
* the last used game settings (what "new match" and a warp without a saved
  state start with).

Shown and used:

* **No main-account row** above the chain (2026-11-16: it took too much
  room). The main account's player carries the badge **"★ Main account ·
  progress"** at their name, so it is clear what the star means.
* "★ Make main account" in a player's view (A on their name) shows every
  account of the round with its progress in this game. Guests cannot be
  chosen ("Guest, no account").
* Default at start: the account of the device the game was started on. A
  warp takes the main account along while it plays along; when it leaves, the
  own device's account becomes main.
* **Switching**: picking another account asks once, "Main account: Robin →
  Kim", listing what hangs on the main account with both accounts' state
  side by side, and offers two ways:
  1. **"Copy Robin's progress to Kim"**: play on where you are (chapter 1).
     Kim's previous state is backed up in that account first and can be
     restored.
  2. **"Load Kim's progress"**: the game jumps there at once (chapter 10). The
     current state is saved automatically first ("automatic · before changing
     the main account"). If Kim has no state yet, the button says so
     ("progress starts from the beginning").

  Plus Cancel. Nothing is lost (rule 4).

### AI and figures nobody controls

* **Take over**: a player can take any AI figure and any figure nobody
  controls at any time, mid-game and without a restart. They play **this
  figure with its state** on (lives, units, money, wins). Its colour and
  variant stay; their account does not change.
* **Give up**: when a player gives up a figure (or it is taken from them), it
  does what its **"When nobody controls it"** says: **stands still** or
  **the AI takes over**. Default: figures created as AI go back to the AI;
  players' figures stand still.
* A figure nobody controls stays in the game. It does not count as a player
  for "Switch game".
* AI figures have every setting of a figure (colour, variant, team, own
  rules). Their strength sits in the same row as who controls them (Control,
  below).
* **AI opponents together (2026-11-16)**: Game mode › **AI opponents** has
  "Number of AI opponents" (creates AI figures or removes the last ones, at
  most as many as seats are free) and "Strength of all AI". A single AI's card
  says **"AI · like all"** and follows that strength, or has its own ("AI ·
  Hard"). The submenu row shows "2 · Normal", and below it the AIs with their
  own strength. The same pattern as "override per player" (§5). ＋ AI in the
  Players tab creates an AI "like all".

### Figures and seats

* **One player on several figures, several players on one figure** — both
  allowed. The middle then says "2 figures". When several players control one
  figure, everybody's input counts.
* Start on a free controller in the running game puts its player on a free
  seat at once.
* **＋ Player** asks who gets the seat. Who already plays gets another
  figure. "AI opponent" can be chosen too. The figure is built from the
  account options.
* Removing (figure card › Seat › Remove seat) asks only when it is a player's
  last figure ("then only watches, the list of games that fit changes with
  it"). AI figures and extra figures go without asking.
* Everything in the figure cards applies at once in the running game. A
  player changing colour or variant of their own figure is an active change
  and is stored in their account ("Applies now · saved in Robin's account").

### Set up figures: everybody at once (2026-11-15, revised 2026-11-16)

Nobody sets up a figure alone: everybody sets up their figure (character,
faction, people) **at the same time**, each with their own controller. Nobody
waits until another is done, nobody passes a controller around.

* **Opening**: A on any figure, A on a player › Details, or **✎ Set up
  figures** on top of the tab. The same view always opens: **one card per
  figure**. AI figures and figures nobody controls have a card too.
* **The cards have the whole menu** (2026-11-16): while they are open, **the
  tab bar and the footer are hidden**, the menu takes the full width and the
  cards grow with the room: font, rows and figure together, as far as every
  card's basic rows (without open submenus and value lists) still fit. The
  size is decided again only when the screen or the number of cards changes,
  so nothing jumps while someone pages through values; what does not fit
  scrolls inside the card.
* **The view always fits the screen and never scrolls as a whole**
  (2026-11-16). Columns and rows are chosen so each card gets as much room as
  possible (6 figures at 1280×720: 6 side by side; 12 figures: 6×2). **Only
  the rows inside a card scroll**, each card on its own, so that every
  controller's cursor in its card is always visible. Small cards are
  condensed: label above the value, no ‹ ›, no second line and no crest in
  the header.
* **One cursor per controller.** Every input at this device whose player has
  a figure gets its own cursor, outlined in the player's colour with a tag
  "🎮2 Kim". It starts on that player's first own figure (or, for the
  controller that pressed A, on the figure A was pressed on), on the faction
  / people / archer row (where there is none, on Team), **never on Control**.
* **Taking part counts from the first press** (2026-11-16). A cursor whose
  controller has not pressed anything in the cards is dashed and holds nobody
  up. Whoever opens the cards takes part at once.
* **Each controller drives only its own cursor**, all at the same time:
  * ▲▼: row in the card (in a circle), across the card's header;
  * **LB / RB**: own cursor to the previous / next figure, in a circle, AI
    figures and other players' figures too (to help a child, say)
    (2026-11-16). The cursor stays on the same row (Team stays Team) where
    the figure has it; where that row is folded, on its submenu row, else on
    the start row. An open value list closes, a "done" is taken back;
  * ◀▶: change the value; on a submenu row ▶ opens, ◀ folds; on the card
    header ("◀ Figure ▶") also the figure;
  * ◀▶ on **Control** changes only an AI's strength. On a figure a player
    controls it opens the value list instead: a press by mistake never gives
    a figure away;
  * A: the value list, **in the card right under the row** instead of a
    dialog over everything, so the others keep seeing and setting. ▲▼
    choose, A takes, B cancels. Taken values (other figures' colours) are
    skipped. A on a submenu row opens or folds it;
  * A on "＋ Another seat" creates it and puts the cursor there; A on "Remove
    seat" as before (its question is a normal dialog);
  * **B**: one level back (value list closed; in a submenu: fold it, cursor
    onto its row); at the top level "done". The cursor stays as "✓", the card
    gets paler. Any other button carries on. **When every taking-part
    controller is done, the view returns to the overview by itself**, the
    focus on the figure edited last;
  * **Leaving without everybody confirming** (2026-11-16): **Start** resumes
    the game, from any controller, and ends the cards for everybody; nothing
    is lost because every change already applied. Mouse/touch: "‹ Overview".
    **X, Y and View do nothing here**: their buttons are in the hidden
    footer, so they trigger nothing invisible (least of all Main menu or
    Quit). LB/RB change the figure here, not the tab.
* On top: "‹ Overview" and a tag per controller with its state ("🎮1 Robin
  …" editing, "✓" done, "–" not taking part yet), in one line. The hint line
  says: ✚ Row / value · A List · open · B Back · done · LB/RB Figure · ☰
  Resume.
* **Simultaneous changes**: every change applies at once and is visible to
  everybody at once. When two want the same colour, whoever presses first
  gets it; for the other it is then "taken". When two cursors are on the same
  figure, the last change counts. Whether a card's submenu is open holds for
  every cursor on that card; when one folds it, cursors inside jump to the
  submenu row.
* **Online**: every device shows the same cards and the cursors of its own
  controllers. Players at other devices set up there; their card says "🌐
  Kim sets up on Kim's phone", and their changes appear live.
* **Mouse and touch** need no cursor: ‹ › step directly, a click on the value
  opens the value list as a dialog, a click on a submenu row opens it.
* **Content of a card** (2026-11-16): **directly** in the card only what the
  original lets a player set functionally. Everything else is in folded
  submenus that cover nothing but push the rows below down when opened
  (inside the card, which then scrolls).
  * Header: figure, name (player, "AI · strength" or "nobody controls it"),
    seat, wins and game-specific values (money, lives, abilities, …), crest,
    cursors.
  * **Control**: every player of the round, "AI · like all", "AI · Easy" …
    "AI · Merciless", "nobody". One row for who controls it and how strong
    the AI is.
  * **The player's decisive choice**: people (Settlers), faction (Yuri's
    Revenge, also decides buildings and crest), archer (Arrow Arena), character
    (Critter Clash). Purely cosmetic things (the hat in Blob Brawl) are under
    Appearance.
  * **Team**.
  * **› Game rules** (only when the game has options "👤 optionally also per
    player"): this figure's own values (§5). Summary "like the game" or "2
    own".
  * **› Appearance**: colour (other figures' colours pale and skipped),
    cosmetic variants. Summary "Green · Crown".
  * **› Seat**: when nobody controls it (stands still / AI takes over), "＋
    Another seat for <name>", "Remove seat".
* **Speed** (2026-11-16, the request: "sehr langsam geworden"): a press
  redraws only what changed (that one card, not every card, figure and the
  background). Nothing behind the menu is blurred. Every input must show in
  the same frame, also with 12 cards on a Steam Deck.

## 5. Tab Game mode

* **All** options of the game are here, as a list. ▲▼ choose an option, ◀▶
  (or ‹ ›) change it, A opens the value list (§3). The focused option shows a
  line of help.
* **Every change applies at once, mid-game, without a restart.** A short
  message confirms it ("Wins to win: 7 – applies now"; in a submenu with its
  name: "Slow motion on hit · Duration: 2 s – applies now").
* What can only act at the next round change (e.g. the rule how the next
  level is picked) says so in its help ("Applies from the next round"). A
  restart is never asked for.
* The options are the original's, the same as in the game's lobby or game
  menu.

### Submenus (2026-11-09)

Games can have very many options (Arrow Arena in the prototype: Versus, Co-op, Co-op Shadow Realm
with difficulty up to Extreme, Trials; different modifiers per mode; mods
with their own settings). So:

* Options can be in **submenus**, nested as deep as needed ("Modifiers",
  "Mods › More arrow types"). A submenu is a row with a summary ("Default",
  "3 changed", for a mod "On"/"Off", for "Mods" "2 of 3 on"), but **must be
  recognisable as a submenu at once and never look like an option with a
  missing ‹** (2026-11-16): its own colour bar on the left, a menu symbol (☰)
  before the name, and on the right a button **"Submenu ›"** instead of a
  single arrow. The same in the figure cards: submenu rows have colour bar,
  ☰ and › or ▾.
* **A**, **▶** (or a click) open the submenu in the same tab; **◀** on a row
  that is not an option (submenu row, back button) goes one level up. On top
  then a back button with the name of the level above ("‹ Mods") and the path
  ("Game mode › Mods › Slow motion on hit").
* **B** goes one level up, not out of the menu; the focus is then on the
  submenu row one came from. Only at the top level B closes the menu. LB/RB
  change the tab and forget the level.
* The most important options (mode, rule, wins, map) are on top, the
  submenus below them.
* **Options depend on each other.** What does not fit the chosen mode is
  **hidden, not greyed out**: Versus has wins and treasure chests, Co-op extra
  lives and enemy speed, Shadow Realm the Shadow Realm tower and Extreme. A mod's
  setting appears only while the mod is on. Hidden values stay stored and
  apply again when the option comes back.
* When a change empties the open submenu, the view goes one level up.

### Override per player (2026-11-09)

Some options hold for the whole game but may differ for single players.
**Every game offers that for all options where it makes sense** (2026-11-16)
and only for those: what belongs to the map or the whole match stays the same
for everybody.

* **Yuri's Revenge**: per player start money (everybody $10,000, one
  $20,000), start units, superweapons on/off, units from crates on/off,
  building at allied construction yards on/off, tech level. The same for
  everybody: map, **crates on/off** (they belong to the map), game speed.
* **Arrow Arena** (an archer arena game): start arrows, max arrows, special arrows, invisible, no
  catching, extra lives, a mod's arrows. The same for everybody: tower,
  treasure chests, super fast.
* **Blob Brawl** (an ability arena game): wins to win (as a default), how abilities are gained and
  whether they may be swapped. The same for everybody: level, round time,
  speed.
* **Critter Clash**: lives, weapons. **Settlers II**: start goods.
* New games: check every option whether the original knows it per player or
  whether it can differ per player technically without changing map and
  simulation for everybody.

* The Game mode tab sets the **value for the whole game**. Such options carry
  "👤 optionally also per player" — the marking must make clear that an own
  value per player is possible but not needed (2026-11-16) — and, when
  somebody differs, "2 differ".
* The **value for one player** is set in the **Players tab**, in their
  figure's card (Set up figures), in the folded submenu **› Game rules**. So
  it covers nothing of what everybody sets directly. Every row starts as
  **"like the game: <game value>"** and follows every change in the Game mode
  tab. ◀▶ or the value list choose an own value; "like the game" is the list's
  first entry and takes the own value away again.
* An own value is **explicit**: it holds even when it happens to equal the
  game value, and stays when the game value changes. The row says "own
  value", the figure in the chain "✎ n own rules".
* **The game's special rules stay** while no own value is set. Yuri's
  Revenge: start money $10,000, merciless AIs get 50 % more; the AI figure
  then shows "like the game: 15,000 (10,000 + 50 % AI bonus)". Setting an
  explicit start money for that AI gives exactly that, without bonus.
* Own values apply at once too. Values that act only at the start (start
  money) apply from the next round or restart; the option's help says so.
* Own rules belong to the figure in this match and are saved with the match,
  not in the account.

## 6. Changing the map

When the map (arena, level, tower) changes:

1. The change happens only once the value has not changed for about 1.2 s.
   Who pages through five maps does not load five times. Meanwhile the menu
   shows "Map: X …".
2. Before it, the game **saves automatically** ("automatic · before a map
   change").
3. The game goes on on the new map. It is **not a new match. Everything the
   players own comes along:**
   * **Strategy games** (Yuri's Revenge, Generals, Tiberian Sun, Settlers
     II/IV, …): every **building** is rebuilt as closely as possible in its
     old layout (2026-11-09: only money back costs too much time). The same
     arrangement relative to the player's start position; each building
     moved only as far as needed to stand on a valid site on the new map. A
     building that fits nowhere even then gives its price back (money, or
     building materials in the store). Plus every unit with experience /
     veterancy and hit points, money and resources, upgrades and tech level,
     research, superweapon charge, people/faction, team, colour. In Settlers
     that is settlers, soldiers with rank, goods and tools. The units stand
     gathered at their player's start position on the new map.
   * **Arena and round games** (Arrow Arena, Blob Brawl, Critter Clash, Duel Cards, …): wins,
     lives, abilities, cards, arrows, weapons. The running round starts again
     on the new map; the match score stays.
   * **Other games**: by analogy. What the players earned stays, only the
     place changes.
4. The message says what came along ("New map: Lake Blitzen · base, units,
   money and upgrades taken along · old state saved").

## 7. Tab Saves

* On top "Save the current game": a name field and **Save**.
  * The name is optional. Suggested in grey is a summary: mode · players + AI
    · round, e.g. "Free for all · 5 wins · 4 players + 2 AI · round 7".
  * Without a name the save is called that.
* Below, every save, the newest on top. Each row shows:
  * a preview picture with the players' figures;
  * name or summary;
  * the time;
  * for automatic saves the reason ("automatic · on the warp to Settlers II");
  * with ◀▶ one reaches **Rename** and **✕ Delete** (§3).
* **A on a row** loads the save. It asks first, and the current state is
  saved automatically.
* **Rename**: in controller mode the on-screen keyboard opens at once. Empty
  means the automatic name again.
* **Delete** asks.
* **Automatic saves** are made on: warp to another game, map change,
  restart, main menu, quit, loading a save. Of the automatic ones the **5
  newest** stay per game. Named and hand-made saves are removed only by the
  player.
* Saves belong to the game and remember the seats: who on which seat,
  colour, variant, team, AI.

## 8. Tab Switch game (warp)

* The covers of every other game with a warp menu **that everybody playing
  now can play together**:
  * no more players than the game takes;
  * no more players at one device than the game plays locally (4 controllers
    on the sofa → only games with 4 local players);
  * every online player has the game files (5 people online → only games all
    5 have);
  * who only watches does not count.
* On top: "Only games all N (names) can play together. Everybody switches
  along."
* First row: **"Played last with exactly you"** — the games this exact set of
  players played last, the newest first. Below "All others".
* Folded at the end: "N hidden (do not fit this round)". Each cover there
  names its reason ("only up to 4 players", "Maren lacks the game") and cannot
  be chosen.
* **A on a cover warps at once, without asking:**
  1. The running game is saved automatically ("automatic · on the warp to X").
  2. Every player switches along, with the same seats as far as the target
     has them. Colours carry over where free.
  3. The target **loads the last state of exactly these players** at once:
     play on where you stopped. Without one, a new match starts directly
     with everybody, with the last used settings.
  4. The menu is closed afterwards and the game is played. A message says
     what happened ("Yuri's Revenge saved · Settlers II: on where you
     stopped").
* A wrong pick is harmless: warping back loads the state just saved.

## 9. Footer

**Resume** closes the menu. The other three ask once and save automatically
first:

* **Restart**: a new match with the same players and settings.
* **Main menu**: the game's own main menu.
* **Quit game**: closes the game and returns to the Warpzone launcher.

## 10. Acceptance before every release

With one controller only, no mouse and keyboard, in a 16:9 window at
1280×720 and at 854×480:

* reach every tab with LB/RB;
* reach every row and every button in every row: player ✕, figure cards,
  rename and ✕ of a save, unfolding the hidden games;
* add a bot and delete it again;
* save with a name, rename, load and delete a save;
* change one option with ◀▶ and one with the value list, change the map
  without the game restarting; after the map change the buildings stand in
  their old layout and units, money and upgrades are still there;
* warp into another game and back and play on where you were;
* change a player option, quit, sign in with the same account on another
  device: the option is there;
* trigger Resume, Restart, Main menu and Quit;
* drive the figure cards with four controllers at once: all change faction,
  team and (under Appearance) colour at the same time, one opens the value
  list while the others keep pressing ◀▶; two want the same colour; all press
  B, the view goes back; the whole view never scrolls, only rows in a card;
* open the figure cards with 12 figures at 854×480: every card is entirely
  visible, every cursor stays visible;
* open the figure cards, change a value and leave with B (other controllers
  pressed nothing) and with Start, without the others confirming; X, Y and
  View do nothing there;
* in the figure cards tab bar and footer are gone and the cards are bigger
  than with them; with LB/RB one controller jumps through all figures (the
  others' and the AI's too) and changes a value there, the cursor staying on
  the same row;
* change number and strength of all AI in Game mode › AI opponents; give one
  AI its own strength, change the strength of all (its own stays);
* plug in a second controller, answer "who plays?" with Start (existing
  account, new account, link code, guest), pull a controller and plug it in
  again, hand a controller to another person (they play with their own
  options from their account); the game pauses every time, online on the
  other device too;
* see every input of every device of the round in the Players tab; assign a
  controller to an account, quit and restart the game or warp into another:
  the same controller belongs to the same account again;
* take over an AI figure and give it up again (it goes back to the AI), set
  a figure to "nobody", give a player without a figure a figure;
* in a submenu two levels deep change an option and go back to the top level
  with B; change the mode, the dependent options change with it;
* set an own value for a player, change the game value (the own value stays)
  and set the own value back to "like the game";
* remap a controller's buttons, once without confirming (the old layout
  stays) and once confirming; in a second Warpzone game the new layout holds;
* switch the main account, once with "copy" (play goes on as before) and once
  with "load" (the game jumps to the other account's state);
* make an online invite code, share it and get into the running game with a
  second device through the link;
* on no path does a keyboard open without A pressed or the field tapped.

What cannot be tested automatically goes into the release note as a video or
screenshots.

## Who does what: kit and game

The split (2026-11-17): the kit owns **what the menu is and how it behaves**,
so it cannot drift between games; the game owns **what it looks like and what
it means for the match**, which only the game can know.

| | Kit (`warp_ui`, C `wz_warpui_*`) | Game |
|---|---|---|
| Layout | tabs, rows and their order, chain groups, footer, hint line, mini summaries, path line, toasts — as a [`View`](../crates/kit/src/warp_ui/menu.rs) | draws the `View` in its own style, sizes text for 16:9, drops summaries with little height |
| Input | focus rules, repeat timing (`Repeat`), value lists, dialogs, B order, LB/RB, footer buttons, the on-screen keyboard, one cursor per controller in the cards | decodes buttons/keys to `Intent`s, tells which controller pressed, feeds clicks and typed text |
| Options | the option tree, dependencies, hidden values kept, submenu summaries, per-figure values, "like the game", the map's 1.2 s quiet period | declares the tree once; **applies every change at once, mid-game**; adds its special rules (AI bonus) while no own value is set |
| Map change | waits 1.2 s, emits `Autosave(MapChange)`, the option change and `MapChange` | carries the match over (buildings in their old layout, units, money, upgrades; wins in arena games) and toasts what came along |
| Players | the chain and its order, every dialog (who plays — as one big controller: `who_plays`, who controls, player view, add player, main account) and the seat commands they produce; `SeatCommand`s for several figures per player, "when nobody controls it", shared AI strength, per-menu pause | reports every input of every device (online: from each device), routes seat commands through its network channel, hands figures to its AI, builds a figure from the account's settings |
| Controllers | `<home>/controllers.json`: input → account by stable key, remapping per controller (shared by every game and the launcher); the remap steps | the stable key (SDL GUID + serial/Bluetooth address, Android descriptor), applying a remap to raw input, noticing plug/unplug on every device |
| Saves | the save index (names, automatic reasons, the 5 newest automatic ones, the preview seats, the player set), the automatic name | the save bytes, loading them, the preview picture |
| Switch game | which games fit (players, local players, who lacks it, online), recent games per player set, the hidden list with reasons | the playable list of each remote device (`WarpMessage::Playable`), the switch itself (`warp::switch_to` / seamless) |
| Icons | plain texts in six languages (`wz-ui-*`), no symbols in them — a cell's `kind` says which icon belongs to it | draws the icons (☰ on submenu rows, ✎ ＋ 🌐 ★ ✕ 📌 🔌 🎮 …) in its own art, or leaves them out where its font has none |
| Main account | default and warp rule, the dialog, `copy_progress` with backup, the autosave before "load" | names what hangs on it and both accounts' state, loads the other account's progress |

## Decided, and open questions

Decided (2026-11-09 unless noted):

* Buildings on a map change: rebuilt in their old layout, moved only as far
  as needed (§6). Not as money back.
* Controller handed over: no takeover of the old figure; the player options
  come from the new person's account (§4).
* Pause: online too, and on every controller plugged in or out at any device
  of the round (rule 6).
* Players tab as the chain input → player → figure over every device of the
  round; controller assignment stored locally on the device; AI figures can
  be taken over at any time (§4).
* Submenus in Game mode, options overridable per player in the Players tab,
  special rules like the AI bonus apply until an explicit own value (§5).
* Remapping: in the list of "who plays?" (View), local per controller for
  every Warpzone game (§4).
* Main account: always exactly one per game, chosen in the Players tab; copy
  or load on a switch (§4).
* Figures set up by everybody at once, each controller with its own cursor;
  overview in the Players tab as one list without sections (2026-11-15, §4).
* Figure cards always fit the screen, only rows in a card scroll; directly
  only the functional choice, own rules / appearance / seat in folded
  submenus; per-player options in every game where they make sense; AI
  opponents together in Game mode; leaving without everybody confirming
  (2026-11-16, §4 and §5).

Decided 2026-11-17 (the open questions; the request: "alle Vorschläge
sind gut"):

* **Progress when a controller changes hands**: the seat with its state in
  the match stays in the game and plays on for the new person (figure and
  options from their account); the previous person does not take their state
  along.
* **A taken-over AI figure**: whoever takes over an AI figure plays it on
  with its state, colour and variant; their account options are neither
  applied nor changed.
* **Assigning other devices' inputs**: changeable from every device, stored
  at the controller's device.
* **The launcher** edits the same controller assignment as the games (the
  request: "Launcher bearbeitet die selbe Zuordnung"), done in 0.3.42.
* **Bringing the menu into the games** is asked of each game's port by the
  owner, not of Warpzone.

There are no open questions.

## What changed

Warp menu 0.2 (2026-11-05, `warp::WarpMenu`) was a tile per player with
(Y) change mode, (X) switch game, (RB) players and (B) held to quit. It is
replaced by this menu (kit 0.3.41): X is Restart, Y is Main menu, View quits,
LB/RB change tabs, B goes back. `warp::WarpMenu`, `warp::bindings` and
`wz_warp_menu_bindings_json` stay for games built against them until they move
to `warp_ui`; new work uses `warp_ui` only.
