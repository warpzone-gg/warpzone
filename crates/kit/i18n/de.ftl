# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## Warp-Menü

wz-menu-resume = Weiterspielen
wz-menu-change-mode = Modus ändern
wz-menu-switch-game = Spiel wechseln
wz-menu-players = Spieler
wz-menu-quit = Zum Hauptmenü
wz-menu-hold = Zum Beenden gedrückt halten

## Spiel wechseln

wz-switch-title = Spiel wechseln
wz-switch-install = Wird zuerst installiert
wz-switch-none = Es gibt kein anderes Spiel, das alle hier spielen können.

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } startet im Hintergrund …
wz-seamless-waiting-save = { $game } wartet, bis der letzte Spielstand gespeichert ist …
wz-seamless-loading = { $game } lädt den Spielstand …
wz-seamless-connecting = { $game } verbindet die Spieler …
wz-seamless-waiting-players = { $game } wartet auf die anderen Spieler …
wz-seamless-waiting-machines = { $game } ist bereit, wartet auf { $count ->
    [one] einen weiteren Spieler
   *[other] { $count } weitere Spieler
} …
wz-seamless-ready = { $game } ist bereit
wz-seamless-saving = { $game } speichert …
wz-seamless-saved = { $game } ist gespeichert
wz-seamless-failed = Wechsel zu { $game } fehlgeschlagen: { $reason }
wz-seamless-seconds = { $seconds } s

## Spielerkacheln

wz-tile-keyboard = Tastatur
wz-tile-touch = Touchscreen
wz-tile-controller = Controller
wz-tile-remote = Online
wz-tile-seat = Platz { $seat }
wz-tile-seat-shared = Platz { $seat } (geteilt)
wz-tile-spectating = Schaut zu
wz-tile-disconnected = Verbindung getrennt
wz-tile-ai = Computer, Stufe { $level }
wz-tile-idle = Unbesetzt

## Pausenbildschirm

wz-pause-title = Pause
wz-pause-menu = Pausiert von { $player }
wz-pause-controller = Controller getrennt: { $player }
wz-pause-peer = Verbindung verloren: { $players }
wz-pause-joining = Ein Spieler kommt dazu …

## Kontoauswahl

wz-account-guest = Gast
wz-account-link = Verknüpfungscode eingeben
wz-account-new = Neues Konto

## Sync-Abfragen

wz-sync-newer-title = Neuerer Spielstand
wz-sync-newer = Den neueren Spielstand verwenden?
wz-sync-newer-from = Den neueren Spielstand verwenden ({ $source })?
wz-sync-conflict = Der Spielstand wurde hier und auf einem anderen Gerät geändert. Den des anderen Geräts statt des hiesigen verwenden?
wz-sync-conflict-from = Der Spielstand wurde hier und auf einem anderen Gerät geändert. Den des anderen Geräts ({ $source }) statt des hiesigen verwenden?
wz-sync-use = Verwenden
wz-sync-keep = Diesen behalten
wz-sync-always-newest = Immer den neuesten verwenden
wz-sync-upload-title = Spielstand hochladen
wz-sync-upload = Deinen Spielstand in dein Warpzone-Konto hochladen?
wz-sync-upload-yes = Hochladen
wz-sync-not-now = Nicht jetzt
wz-sync-always = Immer
wz-sync-save-title = Speicherstand hochladen
wz-sync-save-one = „{ $title }“ in dein Warpzone-Konto hochladen, um auf anderen Geräten weiterzuspielen?
wz-sync-save-many = { $count } Speicherstände in dein Warpzone-Konto hochladen, um auf anderen Geräten weiterzuspielen?

## Zeitangaben

wz-ago-now = gerade eben
wz-ago-minutes = { $count ->
    [one] vor einer Minute
   *[other] vor { $count } Minuten
}
wz-ago-hours = { $count ->
    [one] vor einer Stunde
   *[other] vor { $count } Stunden
}
wz-ago-yesterday = gestern
wz-ago-days = vor { $count } Tagen

## Bots

wz-bot-beginner = Anfänger
wz-bot-easy = Leicht
wz-bot-normal = Normal
wz-bot-tricky = Knifflig
wz-bot-hard = Schwer
wz-bot-expert = Experte
wz-bot-master = Meister

## Warp-Menü (docs/warp-menu.md)

wz-pause-devices = Controller geändert: { $players }
wz-ui-tab-players = Spieler
wz-ui-tab-mode = Spielmodus
wz-ui-tab-saves = Spielstand
wz-ui-tab-switch = Spiel wechseln
wz-ui-sum-players = { $n } Spieler
wz-ui-sum-players-ai = { $n } Spieler · { $ai } KI
wz-ui-sum-saves = { $n ->
    [one] 1 Stand
   *[other] { $n } Stände
}
wz-ui-sum-switch = { $n ->
    [one] 1 Spiel passt
   *[other] { $n } Spiele passen
}
wz-ui-resume = Weiterspielen
wz-ui-restart = Neu starten
wz-ui-main-menu = Hauptmenü
wz-ui-quit = Spiel beenden
wz-ui-cancel = Abbrechen
wz-ui-hint-move = Bewegen
wz-ui-hint-select = Auswählen
wz-ui-hint-back = Zurück
wz-ui-hint-tab = Tab
wz-ui-hint-row-buttons = Knöpfe in der Zeile
wz-ui-hint-row-value = Zeile / Wert
wz-ui-hint-list = Liste · aufklappen
wz-ui-hint-back-done = Zurück · fertig
wz-ui-hint-figure = Figur
wz-ui-confirm-restart = Neue Partie mit denselben Spielern und Einstellungen starten?
wz-ui-confirm-main-menu = Ins Hauptmenü?
wz-ui-confirm-quit = Spiel beenden?
wz-ui-confirm-load = Diesen Spielstand laden?
wz-ui-confirm-delete = Diesen Spielstand löschen?
wz-ui-confirm-remove = Diese Figur entfernen? Der Spieler schaut dann nur zu, die Liste der passenden Spiele ändert sich mit.
wz-ui-confirm-autosave = Der aktuelle Stand wird vorher automatisch gespeichert.
wz-ui-load = Laden
wz-ui-delete = Löschen
wz-ui-remove = Entfernen
wz-ui-add-player = + Spieler
wz-ui-add-ai = + KI
wz-ui-edit-figures = Figuren einstellen
wz-ui-invite = Online einladen
wz-ui-free-slots = { $n ->
    [one] + 1 freier Platz
   *[other] + { $n } freie Plätze
}
wz-ui-main-input = Haupteingabe
wz-ui-remembered = gemerkt
wz-ui-remapped = eigene Tasten
wz-ui-unplugged = getrennt · wartet
wz-ui-no-controller = kein Controller
wz-ui-main-badge = Hauptkonto · Spielstand
wz-ui-figures-n = { $n } Figuren
wz-ui-guest = Gast
wz-ui-ai = KI
wz-ui-ai-like-all = KI · wie alle
wz-ui-nobody = Niemand
wz-ui-nobody-steers = niemand steuert
wz-ui-stands-still = steht still
wz-ui-ai-takes-over = KI übernimmt
wz-ui-who-plays = Wer spielt?
wz-ui-give-figure = + Figur geben
wz-ui-own-rules = { $n ->
    [one] 1 eigene Regel
   *[other] { $n } eigene Regeln
}
wz-ui-seat = Platz { $n }
wz-ui-account = Warpzone-Konto
wz-ui-guest-note = Gast · Optionen gelten nur bis zum Ende der Sitzung
wz-ui-who-title = { $input }: wer spielt?
wz-ui-who-text = Farbe, Figur und Spieler-Optionen kommen sofort aus dem Konto. Die Zuordnung wird auf diesem Gerät gemerkt, bis sie jemand ändert, auch über Warps und Neustarts hinweg.
wz-ui-who-text-taken = Gerade { $player }. Wer den Controller übernimmt, spielt mit seinen eigenen Optionen aus dem Warpzone-Konto; { $player } schaut dann zu. Die Zuordnung wird auf diesem Gerät gemerkt, bis sie jemand ändert.
wz-ui-who-holds = hält ihn gerade
wz-ui-who-new = + Neues Konto anlegen
wz-ui-who-link = Eigenes Konto per Link-Code verbinden
wz-ui-who-guest = Als Gast spielen
wz-ui-who-nobody = Niemand · Controller frei lassen
wz-ui-who-remap = Tasten dieses Controllers neu zuordnen
wz-ui-steer-title = Wer steuert { $figure }?
wz-ui-steer-text = Gilt sofort, mitten im Spiel. Wer übernimmt, spielt diese Figur mit ihrem Stand weiter; sein Konto ändert sich dadurch nicht.
wz-ui-steers-n = { $n ->
    [one] steuert schon 1 Figur
   *[other] steuert schon { $n } Figuren
}
wz-ui-no-figure = hat keine Figur
wz-ui-details = Details
wz-ui-take-over = { $figure } übernehmen
wz-ui-let-go = { $figure } abgeben
wz-ui-make-main = Zum Hauptkonto machen
wz-ui-ai-opponent = KI-Gegner
wz-ui-add-player-title = Wer bekommt den neuen Platz?
wz-ui-main-title = Hauptkonto: { $from } → { $to }
wz-ui-main-copy = Stand von { $from } zu { $to } kopieren
wz-ui-main-copy-detail = Ihr spielt weiter, wo ihr seid. Der bisherige Stand des anderen Kontos wird vorher gesichert.
wz-ui-main-load = Stand von { $to } laden
wz-ui-main-load-detail = Das Spiel springt sofort dorthin. Der jetzige Stand wird vorher automatisch gespeichert.
wz-ui-main-load-fresh = Noch kein Stand: Fortschritt beginnt von vorn. Der jetzige Stand wird vorher automatisch gespeichert.
wz-ui-applies-now = { $option }: { $value } – gilt sofort
wz-ui-applies-next = { $option }: { $value } – gilt ab der nächsten Runde
wz-ui-map-pending = { $option }: { $value } …
wz-ui-help-next-round = Gilt ab der nächsten Runde.
wz-ui-help-at-start = Wirkt zu Beginn einer Runde: ab der nächsten Runde bzw. beim nächsten Neustart.
wz-ui-per-player = optional auch pro Spieler
wz-ui-deviating = { $n } abweichend
wz-ui-sub-default = Standard
wz-ui-sub-changed = { $n } geändert
wz-ui-sub-mods = { $on } von { $of } an
wz-ui-on = An
wz-ui-off = Aus
wz-ui-ai-opponents = KI-Gegner
wz-ui-ai-count = Anzahl KI-Gegner
wz-ui-ai-all = Stärke aller KI
wz-ui-save = Speichern
wz-ui-save-name-hint = Name (freiwillig)
wz-ui-rename = Umbenennen
wz-ui-save-players = { $players } Spieler
wz-ui-save-players-ai = { $players } Spieler + { $ai } KI
wz-ui-save-round = Runde { $round }
wz-ui-auto-warp = automatisch · beim Warp zu { $game }
wz-ui-auto-map = automatisch · vor Kartenwechsel
wz-ui-auto-restart = automatisch · vor Neustart
wz-ui-auto-main-menu = automatisch · vor Hauptmenü
wz-ui-auto-quit = automatisch · beim Beenden
wz-ui-auto-load = automatisch · vor Laden eines Spielstands
wz-ui-auto-main-account = automatisch · vor Wechsel des Hauptkontos
wz-ui-switch-recent = Zuletzt mit genau euch gespielt
wz-ui-switch-others = Alle anderen
wz-ui-switch-hidden = { $n } ausgeblendet (passen nicht für diese Runde)
wz-ui-unfit-players = nur bis { $max } Spieler
wz-ui-unfit-local = nur { $max } Spieler pro Gerät
wz-ui-unfit-missing = { $players } fehlt das Spiel
wz-ui-unfit-online = nicht online spielbar
wz-ui-unfit-here = auf diesem Gerät nicht spielbar
wz-ui-control = Steuerung
wz-ui-card-rules = Spielregeln
wz-ui-card-look = Aussehen
wz-ui-card-seat = Platz
wz-ui-when-idle = Wenn niemand steuert
wz-ui-add-seat-for = + Weiterer Platz für { $player }
wz-ui-remove-seat = Platz entfernen
wz-ui-like-game = wie im Spiel: { $value }
wz-ui-like-game-short = wie im Spiel
wz-ui-own-n = { $n } eigene
wz-ui-overview = ‹ Übersicht
wz-ui-remap-saved = Neue Tastenbelegung gespeichert
wz-ui-remap-kept = Nicht bestätigt · alte Belegung bleibt
wz-ui-remap-duplicate = Schon { $function } · bitte eine andere Taste
wz-ui-remap-skipped = { $function } übersprungen, bleibt wie bisher
