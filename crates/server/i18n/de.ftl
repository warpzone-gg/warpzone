### The website's interface. Long documents stay English; /legal is legal-<lang>.md.
### Every language has every key (a test checks). Values may hold HTML; placeholders stay as they are.

web-legal = Rechtliches &amp; Kontakt
web-nav-games = Spiele
web-nav-baseline = Empfohlene Funktionen
web-nav-rooms = Offene Räume
web-nav-launcher = Launcher
web-for-agents = Für KI-Agenten
web-word-online = online
web-word-ranked = gewertet
web-word-leaderboards = Bestenlisten
web-word-mods = Mods
web-badge-lobby = Launcher-Lobby
web-badge-coming = Warpzone-Support kommt noch
web-badge-third-party = Drittanbieter
web-open-rooms =
    { $count ->
        [one] { $count } offener Raum
       *[other] { $count } offene Räume
    }
web-cap-single = Einzelspieler an einem Bildschirm
web-cap-local = Bis zu { $count } Spieler an einem Bildschirm, jeder mit eigenem Controller
web-cap-online = Online mit bis zu { $count } Spielern
web-cap-online-soon = Onlinespiel (bis zu { $count }) kommt noch
web-cap-mods = Mods aus dem Archiv
web-cap-mods-soon = Mod-Unterstützung kommt noch
web-cap-ladder = Rangliste mit Saisons
web-cap-ladder-soon = Gewertete Partien kommen noch
web-no-release-page = Noch kein Release · Projektseite
web-no-release = Noch kein Release
web-preview = Vorschau
web-release-notes = Versionshinweise
web-any-language = jede Sprache
web-skill-beginners = Anfänger willkommen
web-skill-mixed = gemischtes Niveau
web-skill-experienced = erfahren
web-style-casual = locker
web-style-serious = ernsthaft
web-style-learning = zum Lernen
web-rooms-none = Momentan keine offenen Räume. Hoste einen aus einem Spiel oder dem Launcher heraus.
web-th-game = Spiel
web-th-room = Raum
web-th-players = Spieler
web-th-for = Für
web-th-details = Details
web-room-approves = Host bestätigt
web-room-code = Code
web-join = Beitreten
web-needs = Benötigt: { $what }
web-plays = Engine für die Spieldateien von { $what }
web-deck = <b>Steam Deck:</b> Lade im Desktop-Modus { $file } herunter und öffne es – es installiert den Launcher und fügt ihn mit Bildern zu Steam hinzu, bereit für den Gaming-Modus.
web-launcher-github = Launcher-Builds auf GitHub
web-launcher-source = Warpzone ist Open Source (MIT): Quellcode und alle Versionen auf GitHub
web-open-source = Warpzone ist Open Source (MIT)
web-launcher-soon = Das erste Launcher-Release ist unterwegs; bis dahin funktionieren die Spiele auch allein.
web-hero-1 = Gemeinsam spielen.
web-hero-2 = Über Spiele hinweg.
web-lead = Warpzone verbindet Spieler unabhängiger Spiele direkt – per NAT-Hole-Punching, mit einem Relay, falls das fehlschlägt – und bietet dazu Räume, private Spiele, Ranglisten mit Saisons, Bestenlisten und ein moderiertes Mod-Archiv. Spiele binden eine kleine Bibliothek ein; der Launcher zeigt alles an einem Ort. Zum Spielen brauchst du ihn nie.
web-browse = Spiele entdecken
web-get-launcher = Launcher holen
web-stat-games = Spiele
web-stat-rooms = offene Räume
web-stat-players = Spieler in Räumen
web-stat-mods = Mods
web-games-sub = Manche Spiele hier sind neue Engines für Klassiker. Sie lesen die Dateien aus deiner eigenen Kopie des Originals und verändern daran nichts. Installiert und aktualisiert werden nur die Engines.
web-rooms-sub = Aktuelle öffentliche Räume. Private Spiele nutzen einen Beitrittscode oder Einladungslink und werden nie aufgelistet.
web-how = So funktioniert es
web-how-sub = Keine Konten mit Passwort, keine E-Mail, kein Chat – einfach spielen.
web-step-1 = Hol dir ein Spiel
web-step-1-text = Lade es hier herunter oder installiere es mit dem Launcher, der es aktuell hält und zeigt, was sich geändert hat.
web-step-2 = Raum finden oder hosten
web-step-2-text = Durchsuche offene Räume nach Sprache, Können und Spielstil oder hoste einen privaten und teile seinen 6-stelligen Code oder Einladungslink.
web-step-3 = Direkt verbinden
web-step-3-text = Spieler verbinden sich Peer-to-Peer (zuerst IPv6, dann IPv4-Hole-Punching). Klappt das nicht, übernimmt das Relay den Datenverkehr – Ende-zu-Ende-verschlüsselt.
web-step-4 = Antreten und kreativ werden
web-step-4-text = Optionale gewertete Warteschlangen mit Saisons pro Quartal und Bestenlisten. Mods werden automatisch abgeglichen, wenn du einem gemoddeten Raum beitrittst.
web-launcher-title = Warpzone-Launcher
web-launcher-sub = Eine kleine App für alle Warpzone-Spiele: Spiele installieren und aktualisieren, Räume aller Spiele durchsuchen, ohne sie zu starten, mit einem Klick beitreten, Mods verwalten. Für Linux, Windows und Steam Deck sowie für Android mit den Spielen, die dort laufen.
web-description = Unabhängige Spiele gemeinsam spielen: Räume, Hole-Punching mit Relay als Ausweichlösung, Ranglisten, Bestenlisten und Mods.
web-project-page = Projektseite
web-you-need = Du brauchst: { $what }
web-ladder = Rangliste
web-ladder-sub = Gewertete Partien sind optional. Saisons folgen dem Kalender; Wertungen werden mit einem sanften Reset übernommen.
web-season = Saison { $season }
web-placing = {" · "}{ $count } in der Platzierung
web-th-player = Spieler
web-th-rating = Wertung
web-th-games = Spiele
web-season-empty = Saison { $season } hat noch keine gewerteten Spieler.
web-season-placing = {" "}{ $count } in der Platzierung.
web-unavailable = Nicht verfügbar.
web-leaderboards = Bestenlisten
web-th-record = Rekord
web-th-board = Tafel
web-board-players = { $count ->
    [one] 1 Spieler
   *[other] { $count } Spieler
}
web-no-records = Noch keine Rekorde.
web-mods = Mods
web-mods-sub = Kategorien: { $categories }. Jede Mod-Version wird von einem Moderator geprüft, bevor sie erscheint.
web-mods-code-short = {" "}Mods für dieses Spiel können Code enthalten.
web-mods-none = Noch keine Mods veröffentlicht.
web-th-mod = Mod
web-th-category = Kategorie
web-th-author = Autor
web-th-version = Version
web-th-downloads = Downloads
web-whats-new = Neuigkeiten
web-whats-new-sub = Aus den Versionshinweisen des Projekts. Spiele und der Launcher zeigen sie nach jedem Update an.
web-on-github = auf GitHub
web-mod-by = von { $author } · { $license } · { $count } Downloads
web-homepage = Homepage
web-mods-code = Mods für dieses Spiel können Code enthalten. Installiere nur Mods von Autoren, denen du vertraust.
web-th-dependencies = Abhängigkeiten
web-th-size = Größe
web-th-published = Veröffentlicht
web-yanked = zurückgezogen
web-download = Herunterladen
web-mods-auto = Der Launcher und Spiele, die Warpzone nutzen, installieren Mods samt Abhängigkeiten automatisch.
web-join-title = Einem Spiel beitreten
web-join-looking = Raum wird gesucht …
web-join-open = Im Warpzone-Launcher öffnen
web-join-own-menu = Spiele mit integriertem Warpzone können auch über ihr eigenes Online-Menü mit dem Code des Raums beitreten.
web-join-how = So funktioniert der Beitritt
web-join-private = Dieser Raum ist privat oder nicht mehr offen. Wenn du einen Einladungslink hast, öffne ihn im Launcher.
web-join-line = { $game } · { $players }/{ $max } Spieler · Version { $version }
web-join-description = Einem Warpzone-Raum beitreten
web-not-found = Nicht gefunden
web-not-found-text = Diese Seite existiert nicht. <a href="/">Zurück zur Startseite</a>.
web-tip-yes = ja
web-tip-partly = teilweise
web-tip-no = noch nicht unterstützt
web-tip-na = trifft nicht zu
web-badges-label = Warpzone-Funktionen, die dieses Spiel noch nicht unterstützt
web-features = Warpzone-Funktionen
web-features-unstated = Dieses Spiel hat noch nicht angegeben, welche der <a href="/warpzone-game">empfohlenen Funktionen</a> es unterstützt.
web-features-sub = Welche der <a href="/warpzone-game">empfohlenen Funktionen</a> dieses Spiel heute unterstützt. Noch nicht unterstützte Funktionen sind auf seinem Bild markiert, hier und im Launcher.
web-status-yes = Ja
web-status-partly = Teilweise
web-status-no = Noch nicht
web-status-na = Trifft nicht zu
web-status-unstated = Keine Angabe
web-baseline-title = Empfohlene Funktionen
web-baseline-sub = Was wir einem Spiel auf Warpzone empfehlen und was die Bibliothek bei jeder Funktion übernimmt. Was Spiele noch nicht unterstützen, markieren sie mit diesen Symbolen, durchgestrichen, auf ihrem Bild.
web-baseline-agents = Für KI-Agenten: Warpzone in ein Spiel einbauen
web-tip-unstated = { $feature }: keine Angabe
web-chip-singleplayer = Allein spielen
web-chip-bots = Computerspieler
web-chip-local_players = Bis zu { $n } an einem Bildschirm
web-chip-local_modes = Gemeinsam auf dem Sofa
web-chip-online_players = Bis zu { $n } online
web-chip-coop_campaign = Kampagne zusammen
web-chip-archon = Eine Seite gemeinsam steuern
web-chip-resilient = Jederzeit ein- und aussteigen
web-chip-input = Steuerung
web-chip-ladder = Gewertete Spiele
web-chip-leaderboards = Bestenlisten
web-chip-achievements = Erfolge
web-chip-mods = Mods
web-chip-replays = Wiederholungen
web-chip-spectators = Zuschauen
web-chip-sync = Cloud-Sync
web-chip-offline = Spielbar offline
web-chip-translations = Sprachen
web-chips-partly = Teilweise:
web-chips-not-yet = Noch nicht:
web-chips-all = Alle Funktionen
web-how-to-play = So spielst du: <a href="/download">Warpzone holen</a>, bei diesem Spiel auf Installieren drücken, fertig.
web-how-to-play-data = So spielst du: <a href="/download">Warpzone holen</a>, bei diesem Spiel auf Installieren drücken – der Launcher findet deine eigenen Spieldateien von selbst.
web-how-to-play-data-optional = So spielst du: <a href="/download">Warpzone holen</a>, bei diesem Spiel auf Installieren drücken – der Launcher findet deine eigenen Spieldateien von selbst, falls du sie hast.
web-matrix-legend = { $yes } ja · { $partly } teilweise · { $no } noch nicht · { $na } trifft nicht zu · ? keine Angabe. Fahre über eine Markierung für Details.
web-glance = Auf einen Blick
web-glance-sub = Die Funktionen, die wir einem Spiel auf { $name } empfehlen. Was ein Spiel noch nicht unterstützt, markiert es – mit demselben Symbol, durchgestrichen, auf seinem Bild im Launcher und hier.
web-which = Welches Spiel was bietet
web-developers = Für Entwickler: das <a href="{ $src }/blob/main/docs/descriptors.md#features"><code>[features]</code></a> des Deskriptors, die <a href="{ $src }/blob/main/docs/integration.md">Integrationsanleitung</a> und <a href="/for-ai-agents">das Briefing für KI-Agenten</a>.
web-baseline-description = Die Funktionen, die wir einem Spiel auf Warpzone empfehlen, was die Bibliothek dafür tut und welches Spiel was unterstützt.
web-english-only = Dieses Dokument gibt es nur auf Englisch.
web-agents-formats = Dasselbe als Markdown: <a href="/for-ai-agents.md">/for-ai-agents.md</a> · für Crawler und Agenten: <a href="/llms.txt">/llms.txt</a>
web-agents-description = Falls du ein Spiel zu einem warpzone.gg-Spiel machen sollst: die Schritte und die Checkliste.
web-legal-contact = Kontakt: { $link }
web-legal-no-contact = Diese Instanz hat keine Kontaktadresse veröffentlicht.
web-legal-description = Was dieser Dienst speichert, wer es sehen kann und wie es gelöscht wird.
web-download-none = Hier ist noch kein Launcher veröffentlicht.
web-download-sub = Der Launcher für diesen Server: Er installiert und aktualisiert alle Spiele hier und sich selbst.
web-download-android = Auf Android: Öffne diese Seite auf dem Telefon, tippe auf Android und erlaube deinem Browser, Apps zu installieren, wenn er fragt.

# The public start page (X-Warpzone-View: public).
web-pub-nav-offers = Was es bietet
web-pub-nav-features = Empfohlene Funktionen
web-pub-sign-in = Anmelden
web-pub-hero-1 = Eine Bibliothek.
web-pub-hero-2 = Jedes Spiel online.
web-pub-lead = Warpzone ist eine Bibliothek, die Spiele einbinden – als Rust-Crate oder kleine C-Bibliothek – und ein Server, der den Rest erledigt: Räume und private Spiele, direkte Verbindungen mit Relay, wenn sie scheitern, Ranglisten, Bestenlisten, Cloud-Sync, Replays und Mods. Ein Launcher installiert und aktualisiert jedes Spiel, das darauf aufbaut.
web-pub-description = Warpzone ist eine Bibliothek, die Spiele online bringt: Räume, direkte Verbindungen mit Relay, Ranglisten, Bestenlisten, Cloud-Sync, Replays, Mods und ein Launcher.
web-pub-offers-sub = Ein kleiner Server und eine Bibliothek. Ein Spiel nutzt, was es braucht, und lässt den Rest.
web-pub-o-rooms = Räume und private Spiele
web-pub-o-rooms-text = Öffentliche Räume nach Sprache, Können und Spielstil; private Spiele mit sechsstelligem Code oder Einladungslink.
web-pub-o-net = Direkte Verbindungen
web-pub-o-net-text = Peer-to-Peer, zuerst IPv6, dann IPv4-Hole-Punching. Kommt nichts durch, trägt ein Relay den Verkehr, Ende-zu-Ende-verschlüsselt.
web-pub-o-ranked = Ranglisten und Bestenlisten
web-pub-o-ranked-text = Gewertetes Matchmaking mit OpenSkill-Wertung und Saisons; Punkte und Zeiten je Tabelle und Level verglichen.
web-pub-o-accounts = Konten und Freunde
web-pub-o-accounts-text = Konten ohne Passwort und E-Mail, eins pro Controller, mit Freunden, Gruppen, Online-Status und Erfolgen.
web-pub-o-sync = Cloud-Sync
web-pub-o-sync-text = Einstellungen, Fortschritt und Spielstände folgen jedem Spieler auf jedes Gerät, und alles funktioniert auch offline.
web-pub-o-replays = Replays und Zuschauer
web-pub-o-replays-text = Partien werden aufgezeichnet, lassen sich live oder später ansehen und ab jeder Stelle weiterspielen.
web-pub-o-mods = Mod-Archiv
web-pub-o-mods-text = Moderierte Mods je Spiel, samt Abhängigkeiten installiert, sobald jemand einem Raum mit Mods beitritt.
web-pub-o-launcher = Launcher und Updates
web-pub-o-launcher-text = Eine App für Linux, Windows, Steam Deck und Android installiert und aktualisiert die Spiele, zeigt, was neu ist, und tritt Räumen mit einem Klick bei.
web-pub-features-sub = Was jedes Spiel auf Warpzone nach unserer Empfehlung unterstützt. Jedes Spiel gibt an, was es hat; was fehlt, ist markiert.
web-pub-games-sub = Spiele auf Warpzone und welche der empfohlenen Funktionen jedes davon umsetzt.
web-pub-games-none = Noch keine Spiele aufgeführt.

# The private beta (2026-12-21): /beta, where the beta key is entered.
web-beta-link = Beta-Schlüssel
web-beta-title = Private Beta
web-beta-text = Einige Spiele sind noch in einer privaten Beta. Der Beta-Schlüssel schaltet sie auf dieser Website frei; im Launcher (Einstellungen) eingegeben, lassen sie sich installieren und spielen.
web-beta-placeholder = Beta-Schlüssel
web-beta-submit = Freischalten
web-beta-wrong = Dieser Schlüssel stimmt nicht.
web-beta-on = Dieser Browser ist in der privaten Beta: alle Spiele werden gezeigt.
web-beta-leave = Beta verlassen
