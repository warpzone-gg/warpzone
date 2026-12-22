## Was dieser Dienst ist

Dieser Dienst ist ein privates Projekt. Er verbindet Spieler von Open-Source-Spielen:
Räume, Matchmaking, Bestenlisten, ein Mod-Archiv und die Synchronisierung von Einstellungen und Speicherständen.
Für die Nutzung benötigen Sie weder eine E-Mail-Adresse noch ein Passwort.

## Was gespeichert wird und warum

| Was | Warum |
|---|---|
| Benutzername, Zeitpunkt der Erstellung, öffentliche Schlüssel Ihrer Geräte | damit Sie sich anmelden können und Namen eindeutig bleiben |
| Wertungen, Spielergebnisse, Einträge in Bestenlisten | gewertete Partien und Bestenlisten |
| Von Ihnen veröffentlichte Mods, Meldungen, Notizen der Moderatoren | das Mod-Archiv und die Moderation |
| Fortschritt, Einstellungen und Speicherstände, die Spiele synchronisieren, mit dem Namen des Geräts, das sie geschrieben hat | damit sie Ihnen auf Ihre anderen Geräte folgen |
| Freunde, Freundschaftsanfragen, von Ihnen blockierte Spieler, Ihr Freundescode, Ihre Auswahl „Offline erscheinen“ | die Freundesliste |
| Erfolge | Ihr Profil |
| Von Ihnen hochgeladene Replays und welche Konten darin gespielt haben | Ansehen und Teilen von Replays |
| Feedback und Absturzberichte, die Sie freiwillig senden: das Spiel, Ihr Text, die Version und das, was das Programm angehängt hat, etwa Ihr Betriebssystem, Ihre Architektur und aktuelle Logzeilen | zur Behebung von Problemen. Löschung nach 180 Tagen |

Wer online ist, die Räume, in denen Sie sich befinden, und Ihre Netzwerkadressen für den Verbindungsaufbau werden
während des Spielens im Arbeitsspeicher gehalten und nicht gespeichert.

Von diesem Server nicht gespeichert werden: E-Mail-Adressen, Passwörter, IP-Adressen (im
Arbeitsspeicher für Verbindungen und Ratenbegrenzungen verwendet), Chat (es gibt keinen) und ein Protokoll darüber, wann
oder wie lange Sie spielen, wobei ein Speicherstand oder ein Replay angeben kann, wie lange es lief.
Dafür gelten zwei Einschränkungen: Der Webserver vor diesem Dienst führt üblicherweise Zugriffsprotokolle
mit IP-Adressen, und direkt mit Ihnen verbundene Spieler können Ihre IP-Adresse sehen,
wie bei jedem Peer-to-Peer-Spiel.

## Wer was sehen kann

* **Alle**: Benutzernamen, Wertungen, Spielergebnisse, Einträge in Bestenlisten, veröffentlichte
  Mods, Erfolge, öffentliche Räume und gewertete Replays mit den Namen ihrer
  Spieler.
* **Ihre Freunde**: ob Sie online sind und was Sie spielen, sofern Sie nicht offline
  erscheinen, sowie Ihre Räume für Freunde. Niemand sonst sieht diese Angaben, und ein von
  Ihnen blockiertes Konto sieht beides nicht.
* **Die Spieler einer Partie und alle, mit denen sie einen Link teilen**: ein ungewertetes
  Replay.
* **Moderatoren**: Meldungen und das Gemeldete.
* **Die Betreuer von Warpzone, deren KI-Tools sie lesen können, und wer ein Spiel
  betreut**: das dazu gesendete Feedback und die Absturzberichte.
* **Andere Server**, falls dieser mit ihnen zusammenarbeitet: öffentliche Räume und die
  Namen ihrer Hosts. Wenn Sie einem Raum auf einem anderen Server beitreten, sieht dieser Ihren
  Benutzernamen und den öffentlichen Schlüssel Ihres Geräts.
* **Nur Sie**: Ihre Freundesliste, Anfragen und Blockierungen sowie Ihre synchronisierten Daten.

Wer diesen Dienst betreibt, kann alles lesen, was er speichert.

## Wie Sie Ihre Daten löschen

Im Launcher unter *Spieler* → *Konto löschen*, oder mit `wz delete-account`, oder mit
`DELETE /api/v1/accounts/me`. Dadurch werden das Konto, seine Geräte, Wertungen,
Punkte, synchronisierten Daten, Freunde, Anfragen, Blockierungen, Erfolge, die von ihm
hochgeladenen Replays und das Feedback entfernt, das Sie angemeldet gesendet haben. In Replays anderer Spieler
wird Ihr Name zu „gelöschter Spieler“. Von Ihnen veröffentlichte Mods bleiben ohne Besitzer erhalten,
weil andere Mods von ihnen abhängen können. Vergangene Partien und von Ihnen eingereichte Meldungen behalten
anstelle Ihres Kontos eine Nummer, die nicht mehr zu einem Namen führt.

## Wie Sie Inhalte melden

Sie benötigen kein Konto. Schreiben Sie an die Kontaktadresse oben auf dieser Seite,
falls diese Instanz eine veröffentlicht hat, und teilen Sie mit, worum es geht und wo Sie es gesehen haben. Mit
einem Konto nehmen Moderatoren Meldungen auch über `POST /api/v1/reports` entgegen.
