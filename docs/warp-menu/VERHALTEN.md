# Warp-Menü: Verhaltensnotizen

Stand 2026-11-15. Das ist die verbindliche Beschreibung, wie sich das Warp-Menü in jedem Warpzone-Spiel verhält. Der Prototyp (`prototype.html` in diesem Ordner) zeigt es zum Durchklicken. Wenn Prototyp und dieser Text sich widersprechen, gilt dieser Text, und einer von beiden wird korrigiert.

Für die Spiele: Bau das Verhalten genau so nach, in der Engine des Spiels (C, Rust, …). Den HTML-Code nicht übernehmen. Grafik, Schrift und Farben dürfen vom Spiel kommen. Aufbau, Reihenfolge, Tastenbelegung und alles, was unten mit „muss“ steht, sind fest. Was ein Spiel nicht hat (z. B. Teams oder Wappen), lässt es weg. Es erfindet nichts Neues an diese Stelle.

## 1. Grundregeln

1. **Alles ist mit dem Controller erreichbar.** Jede Funktion, die man mit Maus oder Finger erreicht, erreicht man auch nur mit dem Controller: jeder Knopf, jedes ✕, jedes Textfeld. Das wird vor jedem Release mit einem Controller durchprobiert (Abschnitt 10).
2. **Keine Tastaturtasten auf Knöpfen.** Wer Tastatur spielt, hat auch eine Maus und klickt. Controller-Symbole (A, B, X, Y, LB, RB, ☰, ⧉, ✚) erscheinen nur, solange die letzte Eingabe vom Controller kam. Ein echter Klick oder Tipp blendet sie wieder aus.
3. **Einstellungen gelten sofort.** Keine Änderung braucht einen Neustart des Spiels oder der Runde. Das gilt auch für die Karte (Abschnitt 6).
4. **Nichts geht verloren.** Bevor etwas den laufenden Stand ersetzt (Warp, Kartenwechsel, Neu starten, Hauptmenü, Beenden, Spielstand laden), wird automatisch gespeichert. Weil man alles zurückholen kann, fragt der Warp nicht mehr nach.
5. **Überall gleich, aber im Look des Spiels** (2026-11-09). Inhalt, Layout und Bedienung des Warp-Menüs sind in jedem Spiel gleich: dieselben Tabs an derselben Stelle, dieselbe Fußleiste, dieselben Tasten. Wer es in einem Spiel kennt, erkennt es in jedem anderen sofort und bedient es ohne Nachdenken. Die Optik dagegen gehört zum Spiel: Hintergrund, Rahmen, Schrift, Farben und Klänge wie im Hauptmenü des jeweiligen Spiels, damit es wie ein Menü dieses Spiels wirkt und nicht wie ein Fremdkörper. Die Optik darf das Layout nie verändern.
6. **Pause.** Das Spiel hält sofort an (2026-11-09), auch online für alle Geräte der Runde:
   - wenn irgendwer das Warp-Menü öffnet, lokal oder online;
   - wenn an irgendeinem Gerät der Runde ein Controller angesteckt oder abgezogen wird. Das Spiel muss das also mitbekommen, auf jedem Gerät. Das Warp-Menü geht dann von selbst auf, im Tab Spieler, und man klärt in Ruhe, wer welchen Controller hat.
   - Weiter geht es erst, wenn alle, die das Menü offen haben, Weiterspielen gewählt haben. Online zeigen die anderen Geräte solange „Pause · Maren ist im Warp-Menü“.
7. **Ansicht 16:9.** Das Menü liegt als Overlay über dem laufenden Spiel und passt in ein 16:9-Bild, auch in ein kleines (Handy, Deck). Bei wenig Höhe werden Tabs und Fußleiste einzeilig und die Mini-Zusammenfassungen in den Tabs fallen weg, damit der Tab-Inhalt Platz behält.

## 2. Aufbau

- Oben vier Tabs: **Spieler · Spielmodus · Spielstand · Spiel wechseln**. Links LB, rechts RB als Symbol, wenn ein Controller benutzt wird.
- Jeder Tab zeigt unter seinem Namen eine Mini-Zusammenfassung:
  - Spieler: ein farbiger Punkt pro Platz (KI-Plätze eckig), dazu „4 Spieler · 2 KI“.
  - Spielmodus: das Wichtigste des Spiels, z. B. „Jeder gegen jeden · 5 Siege“ oder „Gefecht · Gletscherbucht“. Jedes Spiel legt selbst fest, welche ein bis zwei Optionen das sind.
  - Spielstand: Anzahl der Stände und Zeit des neuesten.
  - Spiel wechseln: wie viele Spiele für diese Runde passen.
- Darunter der Inhalt des offenen Tabs, scrollbar.
- Eine Hinweiszeile (nur im Controller-Modus): ✚ Bewegen · A Auswählen · B Zurück · LB/RB Tab. Dazu „◀▶ Knöpfe in der Zeile“, wenn die markierte Zeile eigene Knöpfe hat.
- Unten die Fußleiste: **▶ Weiterspielen** (hervorgehoben) · **↻ Neu starten** · **⌂ Hauptmenü** · **⏻ Spiel beenden** (rot).

## 3. Bedienung

Controller:

- **Start (☰)**: öffnet das Menü im Spiel. Im Menü bedeutet Start „Weiterspielen“. In einem Dialog bricht Start ab, auf der Bildschirmtastatur heißt es „Fertig“.
- **Ansicht (⧉)**: Spiel beenden, mit Rückfrage.
- **Steuerkreuz und linker Stick**: bewegen sich nur innerhalb des offenen Tabs. Sie erreichen nie die Tabs und nie die Fußleiste.
  - Gedrückt halten wiederholt: erste Wiederholung nach etwa 320 ms, danach alle 140 ms. Beim Stick gilt ab etwa 60 % Ausschlag dasselbe.
  - Auf einer Optionszeile ändern ◀▶ den Wert.
  - Auf einer Listenzeile mit eigenen Knöpfen (✕, Umbenennen) wandern ◀▶ von der Zeile zu ihren Knöpfen und zurück. ▲▼ springen von dort zur nächsten Zeile. Ohne diese Regel ist z. B. „Bot löschen“ oder „Spielstand umbenennen“ mit dem Controller nicht erreichbar. Genau das war der Fehler im ersten Prototyp.
- **A**: auswählen. Auf einem Textfeld öffnet A die Bildschirmtastatur. Auf einer Optionszeile öffnet A die **Werteliste** (siehe unten).
- **B**: zurück, in dieser Reihenfolge: Dialog schließen → in den Figurenkarten: Werteliste bzw. Untermenü der Karte schließen, dann „dieser Controller ist fertig“ (Abschnitt 4) → Menü schließen. Schließt sich ein Dialog (egal wie), steht die Markierung wieder auf dem Element, von dem aus er geöffnet wurde.
- **LB / RB**: vorheriger / nächster Tab, im Kreis. In den Figurenkarten stattdessen vorige / nächste Figur (siehe dort).
- **X**: Neu starten (mit Rückfrage). Auf der Bildschirmtastatur löscht X ein Zeichen.
- **Y**: Hauptmenü (mit Rückfrage).
- X, Y, Start und Ansicht sind die Knöpfe der Fußleiste. In einem Dialog tun sie nichts, außer wie oben beschrieben.

**Werteliste**: Überall, wo man mit ◀▶ zwischen mehreren Werten wählt (alle Optionen im Tab Spielmodus, Karte, und in den Figurenkarten Steuerung, Farbe, Variante, Team, eigene Spielregeln), gibt es zusätzlich eine Liste:

- A auf der Zeile öffnet ein Popup mit dem Namen der Option als Überschrift und allen Werten untereinander. Der aktuelle Wert ist hervorgehoben (✓) und hat die Markierung.
- ▲▼ wählt, A übernimmt den Wert und schließt die Liste. Die Markierung steht danach wieder auf derselben Optionszeile, nie oben im Tab.
- Abbrechen liegt fest auf **B**. Das D-Pad erreicht den Abbrechen-Knopf nicht: ▲▼ bleiben in den Werten. Der Knopf ist nur für Maus und Touch da (Klick/Antippen). Auch nach Abbrechen steht die Markierung wieder auf derselben Optionszeile.
- Nicht wählbare Werte (z. B. Farben anderer Plätze) stehen blass mit „vergeben“ in der Liste und werden übersprungen.
- Übernehmen wirkt genau wie ◀▶: gilt sofort, mit derselben Meldung; ein Kartenwechsel speichert vorher automatisch (Abschnitt 6).
- Maus und Touch: Klick auf den Wert in der Mitte öffnet dieselbe Liste, ‹ › blättern weiter direkt.

Maus und Touch: Alles ist anklickbar, auch die Tabs und die Fußleiste. ‹ › an Optionen, Farbfelder, ✕.

Tastatur: Pfeile, Enter, Esc, Q/E für Tabs. Die Tastatur ist nur ein Ersatz-Controller. Auf Knöpfen steht nie eine Taste (Regel 2).

**Textfelder** (Spielstand benennen, umbenennen, neues Konto): Was zählt, ist die letzte Eingabe.

- Maus und Tastatur: ein Klick auf das Feld oder die Pfeile darauf setzen den Cursor sofort hinein, man tippt direkt.
- Controller (auch der Touch-Controller): das Feld wird beim Hinbewegen nur markiert. Erst **A** öffnet die eigene Bildschirmtastatur. Nie darf eine Tastatur aufgehen, nur weil die Markierung auf dem Feld gelandet ist.
- Touch: Antippen des Felds ist das A. Erst dann kommt die Tastatur des Systems. Kein Feld bekommt von selbst den Fokus (beim Öffnen eines Tabs oder Dialogs), sonst springt auf Handy und Tablet ungefragt die Tastatur auf.

**Bildschirmtastatur** (Controller):

- Aufbau: Ziffern, QWERTZ mit Umlauten und ß, die Satzzeichen - . !, darunter ⇧, Leerzeichen, ⌫ und Fertig.
- Das erste Zeichen ist groß, danach geht es klein weiter.
- Bedienung: A tippt ein Zeichen, X löscht eins, Start ist Fertig, B bricht ab.
- Höchstens 40 Zeichen. Bleibt das Feld leer, gilt der automatische Name.
- Auf dem Deck darf statt der eigenen Tastatur die von Steam kommen, aber nur, wenn sie sich zuverlässig von selbst öffnet und schließt.

## 4. Tab Spieler

### Vier Dinge und drei Verbindungen (2026-11-09)

Der Tab Spieler zeigt eine Kette: **Eingabe → Spieler → Figur**.

- **Gerät**: Laptop, PC, Handy, Tablet, Steam Deck. An einer Runde können beliebig viele Geräte beteiligt sein, im selben Raum oder online.
- **Eingabe**: Jedes Gerät hat genau eine **Haupteingabe** (Laptop/PC: Tastatur + Maus, Handy/Tablet: Touch, Steam Deck: eingebauter Controller) und dazu beliebig viele angesteckte Controller. Android, Linux, Windows und das Deck können alle Controller. **Jede Eingabe jedes Geräts der Runde steht im Tab Spieler.**
- **Spieler**: ein Warpzone-Konto oder ein Gast.
- **Figur**: das, was im Spiel gesteuert wird (Blob, Archer, Basis).

Die Verbindungen:

1. **Eingabe → Spieler** wird **auf dem Gerät gespeichert**, an dem die Eingabe hängt, und bleibt, bis jemand sie aktiv ändert: über Warps in andere Spiele, Spielende und Neustart des Geräts hinweg. Steckt Sam morgen denselben Controller an, ist es wieder Max. So steuern nach einem Warp dieselben Controller dieselben Konten. Der Controller wird dabei an seiner festen Kennung erkannt (Bluetooth-Adresse bzw. Hersteller, Modell und Seriennummer), nicht an der Steckreihenfolge.
2. **Spieler → Figur**: Welche Figur ein Spieler in einem Spiel bekommt (Farbe, Variante, spielspezifische Optionen), steht in seinem **Warpzone-Konto** (Abschnitt „Spieleroptionen im Konto“).
3. **Figur ← KI**: KI-Figuren haben keine Eingabe und kein Gerät. Sie gehören zum Spiel, sind wie jede Figur einstellbar und können **jederzeit von einem Spieler übernommen werden**.

Jede Verbindung darf fehlen, und das wird gezeigt, nicht versteckt:

- ein Controller, der keinem Spieler gehört;
- ein Spieler, der einen Controller hat, aber gerade keine Figur;
- ein Spieler ohne Controller (hat seinen abgegeben, schaut zu);
- eine Figur, die gerade niemand steuert.

### Aufbau des Tabs

- Oben: **＋ Spieler**, **＋ KI**, **✎ Figuren einstellen**, **🌐 Online einladen** und „x von y Figuren · n Geräte“. Sind alle Plätze voll, sind ＋ Spieler und ＋ KI gesperrt. Online einladen gibt es nur hier, nicht noch einmal unten.
- Dann die Kette in drei Spalten **Eingabe · Gerät → Spieler → Figur im Spiel**, als **eine einzige Liste ohne Zwischenüberschriften** (2026-11-15: die vielen Abschnitte waren zu viel). Jede Gruppe ist ein Spieler (oder eine KI-Figur) mit seinen Eingaben links und seinen Figuren rechts; hat jemand zwei Controller oder zwei Figuren, stehen sie untereinander in seiner Gruppe. Eine fehlende Verbindung zeigt die Zelle selbst, gestrichelt, statt eines eigenen Abschnitts. Reihenfolge:
  1. Spieler mit Figur;
  2. KI-Figuren (links „KI · kein Controller“, Mitte „🤖 KI · Stärke“);
  3. Figuren ohne Steuerung (Mitte „niemand · steht still“ bzw. „KI übernimmt gleich“, Gruppe rötlich umrandet);
  4. Spieler ohne Figur (rechts „＋ Figur geben“ mit dem, was das Konto vorsieht: „aus dem Konto: Orange (vergeben, hier ein Ersatz)“; Gruppe gestrichelt);
  5. Controller ohne Spieler (Mitte „Wer spielt?“; Gruppe gestrichelt);
  6. zum Schluss eine schmale Zeile „＋ 3 freie Plätze“, solange Plätze frei sind.
- Eine eigene Geräte-Zeile gibt es nicht mehr: Jede Eingabe nennt ihr Gerät selbst („💻 Laptop (hier)“, „Kims Handy“).
- Jede Zelle ist ein eigenes Ziel für Steuerkreuz und Stick: ◀▶ wechseln die Spalte, ▲▼ die Zeile. A auf einer Zelle:
  - **Eingabe** oder „Wer spielt?“: „Wer spielt?“ (siehe unten), gefragt ist diese Eingabe. Frei wird ein Controller dort mit „Spielt nicht mit“ in der Liste oder ohne Wahl und ☰ (2026-11-18).
  - **Spieler**: was dieser Spieler hat und tun kann: Eingaben, Konto-Optionen für dieses Spiel, „＋ Figur aus dem Konto“, „<Farbe> übernehmen“ für jede KI-Figur und jede Figur ohne Steuerung, „<Farbe> abgeben“ für die eigenen Figuren.
  - **KI** oder **niemand** in der Mitte: „Wer steuert <Farbe>?“: jeder Spieler der Runde, 🤖 KI oder „Niemand · Figur steht still“, dazu „Details“.
  - **Figur**: die Figurenkarten (alle Figuren gleichzeitig, siehe „Figuren einstellen“); die Markierung dieses Controllers steht dann auf dieser Figur.
  - **＋ Figur geben**: legt eine Figur aus dem Konto an; sind alle Plätze voll, öffnet es die Spieler-Ansicht zum Übernehmen.
- Eine Eingabe zeigt Gerät, „Haupteingabe“, „📌 gemerkt“, wenn sie jemandem zugeordnet ist, „🎛 eigene Tasten“ bei eigener Tastenbelegung und „🔌 getrennt · wartet“, wenn sie abgezogen ist. Eine Figur zeigt Farbe, Variante, Team, Platz und „✎ n eigene Regeln“ (Abschnitt 5).
- Im kleinen 16:9-Bild bleiben die drei Spalten; Zusatzinfos wie „Haupteingabe“ und das Wappen fallen dort weg.
- Zuordnungen von Eingaben anderer Geräte darf man von jedem Gerät der Runde aus ändern; gespeichert wird die Änderung auf dem Gerät, an dem die Eingabe hängt. Tasten neu zuordnen geht nur am Gerät selbst (man muss die Tasten drücken).

### Wer spielt? als ein großer Controller (2026-11-18)

Erst nur im Prototyp, zum Ausprobieren (die Anfrage: „Erstmal nur im Prototypen anpassen, damit ich testen kann“). Der Launcher zeigt bis dahin noch die Fassung vom 2026-11-17 (ein Feld pro Controller, feste Aktionen auf den Sticks, ☰ „nicht mitspielen“); sie wird erst umgebaut, wenn der Eigentümer den Prototyp freigibt.

„Wer spielt?“ ist **ein einziger großer gezeichneter Controller für alle**, und jeder Controller antwortet **auf sich selbst** mit einem Knopfdruck (die Anfrage: „Die Aufteilung in verschiedene Controller pro Spieler gefällt mir nicht. Einen großen Controller anzeigen.“). Er erscheint beim Spielstart, beim Anstecken eines neuen Controllers und über A auf eine Eingabe im Tab Spieler.

- **Die Zeichnung**: Umriss eines Controllers in PlayStation-Anordnung: Steuerkreuz oben links, A/B/X/Y oben rechts, die beiden Sticks unten links und rechts, ⧉ „Liste“ und ☰ „Los“ in der Mitte, LB/RB und LT/RT oben. Die Namen stehen außen **neben dem Knopf** (linke Hälfte links, rechte Hälfte rechts), mit einer Linie zum Knopf und dem Knopfsymbol davor (A grün, B rot, X blau, Y gelb). **Nur belegte Knöpfe** haben einen Namen und sind hell; unbelegte sind dunkel.
- **Alles außer ☰ und ⧉ ist ein Konto** (die Anfrage: „alles mit Spielern belegen, außer Start“; ⧉ schaltet zur Liste). Jedes Konto hat einen festen Knopf, auf diesem Gerät in der Reihenfolge, in der die Konten dazugekommen sind: **A, B, X, Y, Steuerkreuz ▲ ▶ ▼ ◀, linker Stick ▲ ▶ ▼ ◀, rechter Stick ▲ ▶ ▼ ◀, LB, RB, LT, RT, L3, R3** – 22 Knöpfe. Die Sticks zählen wieder in **vier Richtungen** (die Anfrage: „Die Sticks bitte wieder die verschiedenen Richtungen belegen“). Das 23. Konto und alle weiteren gibt es nur in der Liste.
- **Wählen**: Jeder Controller drückt den Knopf seines Namens. Am Namen erscheint die Marke dieses Controllers („🎮2“ in seiner Farbe), der Knopf bekommt einen Ring in dieser Farbe; oben steht pro Controller sein Stand („✓ Kim“, „Kim · bisher“, „wählt noch …“, „spielt nicht mit“). Alle wählen **gleichzeitig**. Wählt ein Controller ein Konto, das ein anderer gerade hat, wechselt es; der andere hat wieder niemanden („Kim ist zu 🎮2 gewechselt“). Umentscheiden: einfach einen anderen Knopf drücken.
- **Vorbelegt** ist, wer den Controller gerade hält bzw. beim Spielstart die gemerkte Zuordnung (gestrichelte Marke, „bisher“).
- **☰ startet sofort**, auf jedem Controller, mit der Zuordnung, wie sie gerade ist (die Anfrage: „Startet sofort mit allen Controllern, wie sie aktuell [belegt] sind. Wer noch nichts ausgewählt hat, spielt nicht mit.“). Ein Controller ohne Wahl ist danach frei; hatte er jemanden, behält der seine Figur, sie wartet. Meldung: „Los geht’s · 🎮1 Robin, 🎮2 Kim · 🎮3 spielt nicht mit · gemerkt“.
- **Von selbst zu**: Haben alle gefragten Controller selbst gewählt (beim Start alle, bei einem neuen Controller nur er) und tippt niemand, schließt es nach **3 Sekunden** („Alle haben gewählt · los in 3 …“); jeder weitere Druck startet die 3 Sekunden neu, ☰ sofort. So bleibt die Regel vom 2026-11-17 („soll sich … automatisch beenden“), ein verdrückter Knopf lässt sich aber noch korrigieren.
- **⧉ schaltet für alle um zur Liste** und zurück (die Anfrage: „Back schaltet um zu einer Listenansicht für alle im Vollbild, wo alle Accounts gelistet sind“). Vollbild, **nie scrollend**: Spalten und Größe werden so gewählt, dass alle Konten und die Aktionen auf einmal passen, damit alle Controller gleichzeitig bedienen können. **Ein Cursor pro Controller** (Rahmen und Marke in seiner Farbe; stehen mehrere auf demselben Eintrag, sieht man alle), bewegt mit Steuerkreuz oder linkem Stick, A wählt. Jedes Konto zeigt seinen Knopf und wer es gewählt hat.
- **Nur in der Liste**: „＋ Neues Konto“, „Als Gast spielen“, „🔗 Link-Code eingeben“, außerdem „Spielt nicht mit“ (die eigene Wahl zurücknehmen) und „🎛 Tasten neu zuordnen“ (nur an Controllern dieses Geräts).
- **Eintippen für alle gleichzeitig** (Name eines neuen Kontos, Link-Code): unter der Liste stehen die Textfelder der tippenden Controller (in ihrer Farbe) und **eine gemeinsame Bildschirmtastatur** mit **einem Cursor pro Controller**. Steuerkreuz/Stick bewegt den eigenen Cursor, A tippt, X löscht, Y Leerzeichen, ☰ fertig, B bricht ab. Die anderen wählen währenddessen weiter. Namen: erster Buchstabe groß; ein Name, den es schon gibt, wird abgelehnt. Link-Code: 6 Zeichen, nach dem sechsten wird er sofort geprüft; der Code steht auf dem Handy in der Warpzone-App „Konto › Gerät verbinden“. Ein neues Konto bekommt den nächsten freien Knopf, die Meldung sagt ihn („Neues Konto Pia · Knopf L▲“). Wechselt jemand mit ⧉ zum Controller, ruht sein Tippen, bis die Liste wieder offen ist.
- Maus und Touch tippen einen Namen, einen Knopf oder einen Listeneintrag an. Solange „Wer spielt?“ offen ist, ist das Spiel pausiert (Grundregel 6).
- Prototyp: die Leiste oben wählt, als welcher Controller Maus, Touch-Controller und Tastatur drücken (Tastatur: Pfeile = Steuerkreuz, Enter/A/B/X/Y, Tab = ⧉, Esc = ☰); echte Gamepads drücken jeder für sich, mit allen Knöpfen und beiden Sticks. „Wer spielt?“ eines anderen Geräts erscheint dort, nicht hier.

### Spielstart und Weitergabe (2026-11-17)

- **Kein oder ein Controller**: keine Frage. Das Spiel übernimmt die Zuordnung, die es bekommen hat (vom Launcher bzw. vom vorigen Spiel), sonst das Konto des Geräts. Umstellen geht jederzeit im Warp-Menü › Spieler.
- **Zwei oder mehr Controller**: Beim Start erscheint sofort „Wer spielt?“, damit jeder Controller einmal sagt, wer ihn hält. Die gespeicherte Zuordnung vom letzten Mal ist vorbelegt („bisher“); ☰ übernimmt sie sofort, von selbst schließt es erst, wenn jeder Controller gedrückt hat (2026-11-18).
- **Weitergabe**: Was im Launcher (oder im ersten Spiel) beantwortet wurde, geht an das nächste Spiel und von dort an das übernächste, auch beim Warp. Solange **dieselben Controller angeschlossen bleiben**, fragt kein weiteres Spiel. Erkannt wird ein Controller an seiner festen Kennung (Abschnitt „Vier Dinge und drei Verbindungen“).
- **Ein neuer Controller** (auch beim Start, zu den weitergegebenen dazu): nur er wird gefragt, die anderen spielen mit ihrer Zuordnung.
- **Ein Controller geht aus oder wird abgezogen**: Pause, das Warp-Menü öffnet den Tab Spieler; die Figur wartet („🔌 getrennt · wartet“). Kommt derselbe Controller wieder, gehört er wieder demselben Spieler, ohne Frage. Ein Controller ohne Spieler, der wiederkommt, wird gefragt.
- Alles bleibt jederzeit im Warp-Menü › Spieler änderbar.
- **In den Spielen ab 2026-11-18**, zuerst in einem Arenaspiel, dann in VERA20k: das Spiel fragt mit dem Kit-Modell `warp_ui::who_plays` (ein großer Controller) und liest die Weitergabe (`WARPZONE_INPUTS`, `inputs` im Hand-off). Vorher (2026-11-17) hatte es nur der Launcher.

### Hauptkonto (2026-11-09)

Ein Spiel hat immer genau **ein Hauptkonto**. Mitspielen können beliebig viele Konten, aber im Hauptkonto speichert das Spiel, was nicht der ganzen Runde gehört. Jedes Spiel legt fest, was das ist, und nennt es; typisch:

- Kampagnen-Fortschritt (Siedler II: Römer-Kampagne, Kapitel 1);
- freigeschaltete Missionen, Türme, Arenen, Figuren, Fähigkeiten;
- Bestzeiten und Statistik;
- Kampagnen-Spielstände;
- die zuletzt benutzten Spieleinstellungen (womit „neue Partie“ und ein Warp ohne gespeicherten Stand beginnen).

Darstellung und Bedienung:

- **Keine eigene Hauptkonto-Zeile** über der Kette (2026-11-16: sie nahm zu viel Platz). Der Spieler, der Hauptkonto ist, trägt in der Kette am Namen das Abzeichen **„★ Hauptkonto · Spielstand“**, damit klar ist, wofür der Stern steht.
- „★ Zum Hauptkonto machen“ in der Ansicht eines Spielers (A auf seinen Namen) zeigt alle Konten der Runde mit ihrem Stand in diesem Spiel. Gäste sind nicht wählbar („Gast, ohne Konto“).
- Vorgabe beim Start: das Konto des Geräts, auf dem das Spiel gestartet wurde. Ein Warp nimmt das Hauptkonto mit, solange es mitspielt; geht es, wird das Konto des eigenen Geräts Hauptkonto.
- **Wechsel**: Wählt man ein anderes Konto, kommt eine kurze Frage „Hauptkonto: Robin → Kim“. Sie zeigt die Liste dessen, was am Hauptkonto hängt, mit dem Stand beider Konten nebeneinander, und zwei Wege:
  1. **„Robins Stand zu Kim kopieren“**: Man spielt weiter, wo man ist (z. B. Kapitel 1). Kims bisheriger Stand wird vorher in ihrem Konto gesichert und lässt sich wiederherstellen.
  2. **„Kims Stand laden“**: Das Spiel springt sofort dorthin (z. B. Kapitel 10). Der jetzige Stand wird vorher automatisch gespeichert („automatisch · vor Wechsel des Hauptkontos“). Hat Kim noch keinen Stand, sagt der Knopf das („Fortschritt beginnt von vorn“).
  
  Dazu Abbrechen. Nichts geht dabei verloren (Grundregel 4).

### KI und Figuren ohne Steuerung

- **Übernehmen**: Ein Spieler kann jede KI-Figur und jede Figur ohne Steuerung jederzeit übernehmen, mitten im Spiel und ohne Neustart. Er spielt **diese Figur mit ihrem Stand** weiter (Leben, Einheiten, Geld, Siege). Ihre Farbe und Variante bleiben; sein Konto ändert sich dadurch nicht.
- **Abgeben**: Gibt ein Spieler eine Figur ab (oder wird ihm die Figur genommen), tut sie, was bei ihr unter **„Wenn niemand steuert“** steht: **steht still** oder **KI übernimmt**. Vorgabe: Figuren, die als KI angelegt wurden, gehen wieder an die KI; Figuren von Spielern stehen still.
- Eine Figur, die niemand steuert, bleibt im Spiel. Sie zählt nicht als Spieler für „Spiel wechseln“.
- KI-Figuren haben alle Einstellungen einer Figur (Farbe, Variante, Team, eigene Spielregeln). Ihre Stärke steht in derselben Zeile wie „wer steuert“ (Steuerung, siehe unten).
- **KI-Gegner gemeinsam einstellen (2026-11-16)**: Tab Spielmodus › **KI-Gegner** hat „Anzahl KI-Gegner“ (legt KI-Figuren an bzw. nimmt die letzten heraus, höchstens so viele wie Plätze frei sind) und „Stärke aller KI“. Eine einzelne KI steht in ihrer Karte auf **„KI · wie alle“** und folgt dieser Stärke, oder hat eine eigene („KI · Schwer“). Die Untermenü-Zeile zeigt „2 · Normal“, darunter die KIs mit eigener Stärke. Das ist dasselbe Muster wie „pro Spieler überschreiben“ (Abschnitt 5). ＋ KI im Tab Spieler legt eine KI „wie alle“ an.

### Figuren und Plätze

- **Ein Spieler auf mehreren Figuren, mehrere Spieler auf einer Figur.** Beides ist erlaubt. Die Mitte zeigt dann „2 Figuren“. Steuern mehrere Spieler eine Figur, gelten die Eingaben aller.
- Start auf einem freien Controller im laufenden Spiel bringt den Spieler sofort auf einen freien Platz.
- **＋ Spieler** fragt, wer den Platz bekommt. Wer schon spielt, bekommt eine weitere Figur dazu. Wählbar ist auch „KI-Gegner“. Die Figur wird aus den Konto-Optionen gebaut.
- Entfernen (Figurenkarte › Platz entfernen) fragt nur nach, wenn es die letzte Figur eines Spielers ist („schaut dann nur zu, die Liste der passenden Spiele ändert sich mit“). KI-Figuren und zusätzliche Figuren verschwinden ohne Rückfrage.
- Alles in den Figurenkarten gilt sofort im laufenden Spiel. Ändert ein Spieler Farbe oder Variante seiner eigenen Figur, ist das eine aktive Änderung und wird in seinem Konto gespeichert („Gilt sofort · in Robins Konto gespeichert“).

### Figuren einstellen: alle gleichzeitig (2026-11-15, überarbeitet 2026-11-16)

Wer an einer Figur etwas einstellt, stellt nie allein ein: Alle stellen ihre Figur (Charakter, Fraktion, Volk) **gleichzeitig** ein, jeder mit seinem eigenen Controller. Niemand wartet, bis ein anderer fertig ist, und niemand reicht den Controller herum.

- **Öffnen**: A auf irgendeine Figur, A auf „Spieler“ › Details, oder **✎ Figuren einstellen** oben im Tab. Es geht immer dieselbe Ansicht auf: **eine Karte pro Figur**. Auch KI-Figuren und Figuren ohne Steuerung haben ihre Karte.
- **Die Karten haben das ganze Menü für sich** (2026-11-16): solange sie offen sind, sind die **Tab-Leiste und die Fußleiste (Weiterspielen · Neu starten · Hauptmenü · Beenden) ausgeblendet**, das Menü nimmt die volle Breite, und die Karten werden mit dem Platz größer: Schrift, Zeilen und Figur wachsen gemeinsam, so weit, wie die Grundzeilen jeder Karte (ohne aufgeklappte Untermenüs und Wertelisten) noch hineinpassen. Die Größe wird nur neu bestimmt, wenn sich Bildschirm oder Kartenzahl ändern, damit nichts springt, während jemand blättert; was dann nicht passt, scrollt in der Karte.
- **Die Ansicht passt immer auf den Bildschirm und scrollt nie als Ganzes** (2026-11-16). Spalten und Zeilen werden so gewählt, dass jede Karte möglichst viel Platz bekommt (6 Figuren bei 1280×720: 6 nebeneinander; 12 Figuren: 6×2). **Nur die Zeilen innerhalb einer Karte scrollen**, jede Karte für sich, und zwar so, dass die Markierung jedes Controllers in seiner Karte immer sichtbar ist. Auf kleinen Karten wird verdichtet: Bezeichnung über dem Wert, ohne ‹ ›, ohne Unterzeile und Wappen im Kopf.
- **Eine Markierung pro Controller.** Jede Eingabe an diesem Gerät, deren Spieler eine Figur hat, bekommt ihre eigene Markierung, umrandet in der Farbe des Spielers und mit Schild „🎮2 Kim“. Sie steht zu Beginn auf der ersten eigenen Figur dieses Spielers (bzw. auf der Figur, auf die A gedrückt wurde, für den Controller, der gedrückt hat), und zwar auf der Zeile Fraktion/Volk/Bogenschütze (gibt es die direkt nicht, auf Team), **nie auf Steuerung**.
- **Mitmachen zählt erst ab dem ersten Druck** (2026-11-16). Eine Markierung, deren Controller in den Karten noch nichts gedrückt hat, ist gestrichelt und hält niemanden auf. Wer die Karten öffnet, ist sofort dabei.
- **Jeder Controller bedient nur seine eigene Markierung**, alle gleichzeitig:
  - ▲▼: Zeile in der Karte (im Kreis), über den Kopf der Karte hinweg;
  - **LB / RB**: die eigene Markierung auf die vorige/nächste Figur setzen, im Kreis, auch auf KI-Figuren und die Figuren anderer (z. B. um einem Kind zu helfen) (2026-11-16). Die Markierung bleibt dabei auf derselben Zeile (Team bleibt Team), wenn die Figur sie hat; ist die Zeile dort zugeklappt, steht sie auf deren Untermenü-Zeile, sonst auf der Startzeile. Eine offene Werteliste schließt sich, ein „fertig“ wird zurückgenommen;
  - ◀▶: Wert ändern; auf einer Untermenü-Zeile ▶ auf-, ◀ zuklappen; auf dem Kopf der Karte („◀ Figur ▶“) ebenfalls die Figur wechseln;
  - ◀▶ auf **Steuerung** wechselt nur die Stärke einer KI. Bei einer Figur, die ein Spieler steuert, öffnet es stattdessen die Werteliste: ein versehentlicher Druck gibt nie eine Figur ab;
  - A: die Werteliste, **in der Karte direkt unter der Zeile** statt als Dialog über allem, damit die anderen weiter sehen und weiter einstellen können. ▲▼ wählt, A übernimmt, B bricht ab. Vergebene Werte (Farben anderer Figuren) werden übersprungen. A auf einer Untermenü-Zeile klappt sie auf oder zu;
  - A auf „＋ Weiterer Platz“ legt ihn an und setzt die Markierung dorthin; A auf „Platz entfernen“ wie bisher (die Rückfrage dabei ist ein normaler Dialog);
  - **B**: eine Ebene zurück (Werteliste zu; in einem Untermenü: Untermenü zuklappen, Markierung auf dessen Zeile); auf der obersten Ebene „fertig“. Die Markierung bleibt als „✓“ stehen, die Karte wird blasser. Jeder andere Knopf macht weiter. **Sind alle mitmachenden Controller fertig, geht die Ansicht von selbst zurück zur Übersicht**, mit der Markierung auf der zuletzt bearbeiteten Figur.
  - **Rauskommen, ohne dass alle bestätigen** (2026-11-16): **Start** spielt weiter, von jedem Controller, und beendet die Kartenansicht für alle; nichts geht verloren, denn jede Änderung galt schon sofort. Maus/Touch: „‹ Übersicht“. **X, Y und Ansicht tun hier nichts**: ihre Knöpfe stehen in der Fußleiste, und die ist ausgeblendet, also lösen sie nichts Unsichtbares aus (schon gar nicht Hauptmenü oder Beenden). LB/RB wechseln hier nicht den Tab, sondern die Figur (oben).
- Oben stehen „‹ Übersicht“ und ein Schild pro Controller mit seinem Stand („🎮1 Robin …“ bearbeitet, „✓“ fertig, „–“ noch nicht dabei), in einer Zeile. Die Hinweiszeile sagt hier: ✚ Zeile / Wert · A Liste · aufklappen · B Zurück · fertig · LB/RB Figur · ☰ Weiterspielen.
- **Gleichzeitige Änderungen**: Jede Änderung gilt sofort und ist sofort für alle sichtbar. Wollen zwei dieselbe Farbe, bekommt sie, wer zuerst drückt; beim anderen ist sie danach „vergeben“. Stehen zwei Markierungen auf derselben Figur, gilt die letzte Änderung. Ob ein Untermenü einer Karte offen ist, gilt für alle Markierungen auf dieser Karte; klappt einer es zu, springen Markierungen darin auf die Untermenü-Zeile.
- **Online**: Jedes Gerät zeigt dieselben Karten und die Markierungen seiner eigenen Controller. Spieler an anderen Geräten stellen dort ein; ihre Karte trägt „🌐 Kim stellt an Kims Handy ein“, und ihre Änderungen erscheinen live.
- **Maus und Touch** brauchen keine Markierung: ‹ › blättern direkt, ein Klick auf den Wert öffnet die Werteliste als Dialog, ein Klick auf eine Untermenü-Zeile klappt sie auf.
- **Inhalt einer Karte** (2026-11-16): **Direkt** in der Karte steht nur, was man im Originalspiel für einen Spieler funktional einstellt. Alles andere steckt in zugeklappten Untermenüs, die nichts überdecken, sondern beim Aufklappen nur die Zeilen darunter nach unten schieben (innerhalb der Karte, die dann scrollt).
  - Kopf: Figur, Name (Spieler, „KI · Stärke“ oder „niemand steuert“), Platz, Siege und spielspezifische Werte (Geld, Leben, Fähigkeiten, …), Wappen, Markierungen.
  - **Steuerung**: alle Spieler der Runde, „KI · wie alle“, „KI · Leicht“ … „KI · Gnadenlos“, „niemand“. Eine Zeile für wer steuert und wie stark die KI ist.
  - **Die spielentscheidende Wahl des Spielers**: Volk (Siedler), Fraktion (Yuris Rache, legt auch Gebäude und Wappen fest), Bogenschütze (Arrow Arena), Figur (Critter Clash). Was rein kosmetisch ist (der Hut in Blob Brawl), steht unter Aussehen.
  - **Team**.
  - **› Spielregeln** (nur wenn das Spiel Optionen „👤 optional auch pro Spieler“ hat): die eigenen Werte dieser Figur (Abschnitt 5). Kurzfassung „wie im Spiel“ bzw. „2 eigene“.
  - **› Aussehen**: Farbe (Farben anderer Figuren sind blass und werden übersprungen), kosmetische Varianten. Kurzfassung „Grün · Krone“.
  - **› Platz**: Wenn niemand steuert (steht still / KI übernimmt), „＋ Weiterer Platz für <Name>“, „Platz entfernen“.
- Im Prototyp gibt es nur einen Touch-Controller und eine Tastatur: Die Schilder oben wählen, für wen sie drücken. Echte Controller am Rechner sind jeder für sich (Controller 1 = erster Gamepad usw.).
- **Tempo** (2026-11-16: „sehr langsam geworden“): Ein Tastendruck zeichnet nur neu, was sich geändert hat (die eine Karte, nicht alle Karten, Figuren und den Hintergrund). Hinter dem Menü wird nicht weichgezeichnet. Jede Eingabe muss im selben Bild sichtbar werden, auch mit 12 Karten auf einem Steam Deck.

## 5. Tab Spielmodus

- **Alle** Optionen des Spiels stehen hier, als Liste. ▲▼ wählt eine Option, ◀▶ (oder ‹ ›) ändert sie, A öffnet die Werteliste (Abschnitt 3). Die markierte Option zeigt eine Zeile Hilfe.
- **Jede Änderung gilt sofort, mitten im Spiel, ohne Neustart.** Eine kurze Meldung bestätigt sie („Siege zum Gewinnen: 7 – gilt sofort“, im Untermenü mit dessen Namen: „Zeitlupe bei Treffer · Dauer: 2 s – gilt sofort“).
- Was erst zum nächsten Rundenwechsel wirken kann (z. B. die Regel, wie das nächste Level gewählt wird), sagt das in der Hilfe („Gilt ab der nächsten Runde“). Ein Neustart wird dafür nie verlangt.
- Die Optionen sind die des Originalspiels, dieselben wie im Lobby- oder Spielmenü des Spiels.

### Untermenüs (2026-11-09)

Spiele können sehr viele Optionen haben. Beispiel Arrow Arena im Prototyp: Spielart Versus, Koop, Koop Shadow Realm (mit Schwierigkeit bis Extrem), Trials; zu jeder Spielart andere Modifier; dazu Mods mit eigenen Einstellungen. Deshalb:

- Optionen können in **Untermenüs** stehen, beliebig tief verschachtelt (z. B. „Modifier“, „Mods › Mehr Pfeiltypen“). Ein Untermenü ist eine Zeile mit einer Kurzfassung („Standard“, „3 geändert“, bei einem Mod „An“/„Aus“, bei „Mods“ „2 von 3 an“), muss aber **sofort als Untermenü erkennbar sein und darf nicht wie eine Option mit fehlendem ‹ aussehen** (2026-11-16): eigener Farbbalken links, ein Menü-Symbol (☰) vor dem Namen und rechts ein Knopf **„Untermenü ›“** statt eines einzelnen Pfeils. Dasselbe in den Figurenkarten: Untermenü-Zeilen haben Farbbalken, ☰ und › bzw. ▾.
- **A**, **▶** (oder Klick) öffnet das Untermenü im selben Tab; **◀** auf einer Zeile, die keine Option ist (Untermenü-Zeile, Zurück-Knopf), geht eine Ebene zurück. Oben stehen dann ein Zurück-Knopf mit dem Namen der Ebene darüber („‹ Mods“) und der Pfad („Spielmodus › Mods › Zeitlupe bei Treffer“).
- **B** geht eine Ebene zurück, nicht aus dem Menü; die Markierung steht dann auf der Untermenü-Zeile, aus der man kam. Erst auf der obersten Ebene schließt B das Menü. LB/RB wechseln den Tab und vergessen die Ebene.
- Oben stehen die wichtigsten Optionen (Spielart, Regel, Siege, Karte), darunter die Untermenüs.
- **Optionen hängen voneinander ab.** Was zur gewählten Spielart nicht passt, wird ausgeblendet, nicht ausgegraut: Bei Versus gibt es Siege und Schatzkisten, bei Koop Extra-Leben und Gegner-Tempo, bei Shadow Realm den Dark-World-Turm und die Schwierigkeit Extrem. Die Einstellung eines Mods erscheint erst, wenn der Mod an ist. Ausgeblendete Werte bleiben gespeichert und gelten wieder, wenn die Option zurückkommt.
- Wird das offene Untermenü durch eine Änderung leer, springt die Ansicht eine Ebene höher.

### Pro Spieler überschreiben (2026-11-09)

Manche Optionen gelten für das ganze Spiel, dürfen aber für einzelne Spieler anders sein. **Jedes Spiel bietet das für alle Optionen an, bei denen es Sinn ergibt** (2026-11-16), und nur für die: was zur Karte oder zur ganzen Partie gehört, bleibt für alle gleich.

- **Yuris Rache** (Beispiel vom 2026-11-09): pro Spieler Startgeld (z. B. alle 10.000 $, einer 20.000 $), Starteinheiten, Superwaffen an/aus, Einheiten aus Kisten an/aus, Bauen an alliierten Bauhöfen an/aus, Tech-Level. Für alle gleich: Karte, **Kisten an/aus** (gehören zur Karte), Spielgeschwindigkeit.
- **Arrow Arena** (ein Bogenschützen-Arenaspiel): Startpfeile, Max. Pfeile, Spezialpfeile, Unsichtbar, Kein Fangen, Extra-Leben, die Pfeile eines Mods. Für alle gleich: Turm, Schatzkisten, Superschnell.
- **Blob Brawl** (ein Arenaspiel mit Fähigkeiten): Siege zum Gewinnen (als Vorgabe), wie man Fähigkeiten bekommt und ob man sie tauschen darf. Für alle gleich: Level, Rundenzeit, Tempo.
- **Critter Clash**: Leben, Waffen. **Siedler II**: Startwaren.
- Neue Spiele: jede Option prüfen, ob das Original sie pro Spieler kennt oder ob sie pro Spieler technisch möglich ist, ohne Karte und Simulation für alle zu ändern.

- Im Tab Spielmodus wird der **Wert für das ganze Spiel** eingestellt. Solche Optionen tragen „👤 optional auch pro Spieler“ – die Kennzeichnung muss klarmachen, dass ein eigener Wert pro Spieler möglich, aber nicht nötig ist (2026-11-16) – und, wenn jemand abweicht, „2 abweichend“.
- Den **Wert für einen Spieler** stellt man im **Tab Spieler** ein, in der Karte seiner Figur (Figuren einstellen), im zugeklappten Untermenü **› Spielregeln**. So überdeckt es nichts von dem, was jeder direkt einstellt. Jede Zeile steht zuerst auf **„wie im Spiel: <Spielwert>“** und folgt dann jeder Änderung im Tab Spielmodus. ◀▶ oder die Werteliste wählen einen eigenen Wert; „wie im Spiel“ ist der erste Eintrag der Liste und nimmt den eigenen Wert wieder weg.
- Ein eigener Wert ist **ausdrücklich**: Er gilt auch dann, wenn er zufällig gleich dem Spielwert ist, und bleibt, wenn der Spielwert sich ändert. Die Zeile trägt „eigener Wert“, die Figur in der Kette „✎ n eigene Regeln“.
- **Sonderregeln des Spiels bleiben**, solange kein eigener Wert gesetzt ist. Beispiel Yuris Rache: Startgeld im Spiel 10.000 $, gnadenlose KIs bekommen 50 % mehr. Die KI-Figur zeigt dann „wie im Spiel: 15.000 (10.000 + 50 % KI-Bonus)“. Setzt man für diese KI ausdrücklich ein Startgeld, gilt genau das, ohne Bonus.
- Auch eigene Werte gelten sofort. Werte, die nur zu Beginn wirken (Startgeld), gelten ab der nächsten Runde bzw. beim nächsten Neustart; das sagt die Hilfe der Option.
- Eigene Regeln gehören zur Figur in dieser Partie und werden mit dem Spielstand gespeichert, nicht im Konto.

## 6. Kartenwechsel

Ändert sich die Karte (Arena, Level, Turm), dann gilt:

1. Der Wechsel passiert erst, wenn der Wert etwa 1,2 s nicht mehr geändert wurde. Wer durch fünf Karten blättert, lädt nicht fünfmal. Das Menü zeigt solange „Karte: X …“.
2. Vorher wird **automatisch gespeichert** („automatisch · vor Kartenwechsel“).
3. Das Spiel läuft auf der neuen Karte weiter. Es ist keine neue Partie. **Alles, was den Spielern gehört, kommt mit:**
   - **Strategiespiele** (Yuris Rache, Generals, Tiberian Sun, Siedler II/IV, …): alle **Gebäude** werden möglichst genau im alten Layout wieder aufgebaut (2026-11-09: nur Geld zurück kostet zu viel Zeit). Gleiche Anordnung relativ zum Startpunkt des Spielers; jedes Gebäude wird nur so weit verschoben, wie nötig ist, damit es auf der neuen Karte auf einem gültigen Bauplatz steht. Geht ein Gebäude auch dann nirgends hin, gibt es seinen Preis zurück (Geld bzw. Baustoffe im Lager). Dazu alle Einheiten mit Erfahrung/Veteranenstufe und Lebenspunkten, Geld und Rohstoffe, Upgrades und Tech-Stufe, Forschung, Superwaffen-Ladestand, Volk, Team, Farbe. Bei Siedler sind das Siedler, Soldaten mit Rang, Waren und Werkzeuge. Die Einheiten stehen auf der neuen Karte gesammelt am Startpunkt ihres Spielers.
   - **Arena- und Rundenspiele** (Arrow Arena, Blob Brawl, Critter Clash, Duel Cards, …): Siege, Leben, Fähigkeiten, Karten, Pfeile, Waffen. Die laufende Runde beginnt auf der neuen Karte neu, der Spielstand der Partie bleibt.
   - **Andere Spiele**: sinngemäß. Was der Spieler sich erspielt hat, bleibt, nur der Ort wechselt.
4. Die Meldung sagt, was mitgenommen wurde („Neue Karte: Lake Blitzen · Basis, Einheiten, Geld und Upgrades mitgenommen · alter Stand gespeichert“).

## 7. Tab Spielstand

- Oben „Aktuelles Spiel speichern“: ein Namensfeld und **Speichern**.
  - Der Name ist freiwillig. Grau vorgeschlagen ist eine Zusammenfassung: Spielmodus · Spieler + KI · Runde, z. B. „Jeder gegen jeden · 5 Siege · 4 Spieler + 2 KI · Runde 7“.
  - Ohne Namen heißt der Stand so.
- Darunter alle Stände, der neueste oben. Jede Zeile zeigt:
  - ein Vorschaubild mit den Figuren der Spieler;
  - Name oder Zusammenfassung;
  - die Zeit;
  - bei automatischen Ständen den Anlass („automatisch · beim Warp zu Siedler II“).
  - Mit ◀▶ erreicht man **Umbenennen** und **✕ Löschen** (Abschnitt 3).
- **A auf einer Zeile** lädt den Stand. Vorher kommt eine Rückfrage, und der aktuelle Stand wird automatisch gespeichert.
- **Umbenennen**: im Controller-Modus öffnet sich sofort die Bildschirmtastatur. Leer heißt wieder automatischer Name.
- **Löschen** fragt nach.
- **Automatische Stände** entstehen bei: Warp in ein anderes Spiel, Kartenwechsel, Neu starten, Hauptmenü, Spiel beenden, Spielstand laden. Von den automatischen bleiben die **5 neuesten** pro Spiel. Benannte und von Hand gespeicherte Stände löscht nur der Spieler selbst.
- Spielstände gehören zum Spiel und merken sich die Plätze: wer auf welchem Platz, Farbe, Variante, Team, KI.

## 8. Tab Spiel wechseln (Warp)

- Hier stehen die Cover aller anderen Spiele mit Warp-Menü, **die alle, die gerade spielen, gemeinsam spielen können**:
  - nicht mehr Spieler als das Spiel kann;
  - nicht mehr Spieler an einem Gerät, als das Spiel lokal kann (Beispiel: 4 Controller am Sofa → nur Spiele mit 4 lokalen Spielern);
  - jeder Online-Mitspieler hat die Spieldateien. Beispiel: 5 Leute online → nur Spiele, die alle 5 besitzen.
  - Wer nur zuschaut, zählt nicht.
- Oben steht: „Nur Spiele, die alle N (Namen) gemeinsam spielen können. Alle wechseln mit.“
- Erste Zeile: **„Zuletzt mit genau euch gespielt“**. Das sind die zuletzt gespielten Spiele dieser Spieler-Kombination, das neueste zuerst. Darunter „Alle anderen“.
- Zugeklappt am Ende: „N ausgeblendet (passen nicht für diese Runde)“. Jedes Cover nennt dort den Grund („nur bis 4 Spieler“, „Maren fehlt das Spiel“) und ist nicht wählbar.
- **A auf einem Cover warpt sofort, ohne Rückfrage:**
  1. Das laufende Spiel wird automatisch gespeichert („automatisch · beim Warp zu X“).
  2. Alle Spieler wechseln mit, mit denselben Plätzen, so weit das Zielspiel sie hat. Farben werden übernommen, wo frei.
  3. Das Zielspiel **lädt sofort den letzten Stand genau dieser Spieler-Kombination**. Man spielt weiter, wo man aufgehört hat. Gibt es keinen, startet direkt eine neue Partie mit allen, mit den zuletzt benutzten Einstellungen.
  4. Das Menü ist danach zu und es wird gespielt. Eine Meldung sagt, was passiert ist („Yuris Rache gespeichert · Siedler II: weiter, wo ihr aufgehört habt“).
- Ein Fehlgriff ist harmlos: ein Warp zurück lädt den gerade gespeicherten Stand.

## 9. Fußleiste

**Weiterspielen** schließt das Menü. Die anderen drei fragen einmal nach und speichern vorher automatisch:

- **Neu starten**: neue Partie mit denselben Spielern und Einstellungen.
- **Hauptmenü**: in das eigene Hauptmenü des Spiels.
- **Spiel beenden**: schließt das Spiel und kehrt zum Warpzone-Launcher zurück.

## 10. Abnahme vor jedem Release

Mit nur einem Controller, ohne Maus und Tastatur, in einem 16:9-Fenster mit 1280×720 und mit 854×480:

- jeden Tab mit LB/RB erreichen;
- jede Zeile und jeden Knopf in jeder Zeile erreichen: Spieler ✕, Figurenkarten, Spielstand umbenennen und ✕, ausgeblendete Spiele aufklappen;
- einen Bot hinzufügen und wieder löschen;
- einen Spielstand mit Namen speichern, umbenennen, laden und löschen;
- eine Option über ◀▶ und eine über die Werteliste ändern, die Karte ändern, ohne dass das Spiel neu startet; nach dem Kartenwechsel stehen die Gebäude im alten Layout und Einheiten, Geld und Upgrades sind noch da;
- in ein anderes Spiel warpen und zurück und dort weiterspielen, wo man war;
- eine Spieler-Option ändern, das Spiel beenden, auf einem anderen Gerät mit demselben Konto anmelden: die Option ist da;
- Weiterspielen, Neu starten, Hauptmenü und Beenden auslösen.
- mit vier Controllern gleichzeitig die Figurenkarten bedienen: alle ändern zugleich Fraktion, Team und (unter Aussehen) Farbe, einer öffnet die Werteliste, während die anderen weiter ◀▶ drücken; zwei wollen dieselbe Farbe; alle drücken B, die Ansicht geht zurück; dabei scrollt nie die ganze Ansicht, nur Zeilen in einer Karte;
- mit 12 Figuren bei 854×480 die Figurenkarten öffnen: alle Karten sind ganz zu sehen, jede Markierung bleibt sichtbar;
- die Figurenkarten öffnen, einen Wert ändern und mit B (andere Controller haben nichts gedrückt) und mit Start wieder verlassen, ohne dass die anderen bestätigen; X, Y und Ansicht tun dort nichts;
- in den Figurenkarten sind Tab-Leiste und Fußleiste weg und die Karten größer als mit ihnen; mit LB/RB springt ein Controller durch alle Figuren (auch die der anderen und die KI) und ändert dort einen Wert, die Markierung bleibt auf derselben Zeile;
- in Spielmodus › KI-Gegner die Anzahl und die Stärke aller KI ändern; einer KI eine eigene Stärke geben, die Stärke aller ändern (die eigene bleibt);
- einen zweiten Controller anstecken, mit Start „wer spielt?“ beantworten (vorhandenes Konto, neues Konto, Link-Code, Gast), einen Controller abziehen und wieder anstecken, einen Controller an eine andere Person übergeben (sie spielt mit ihren eigenen Optionen aus dem Konto); dabei pausiert das Spiel jedes Mal, auch online auf dem anderen Gerät;
- im Tab Spieler jede Eingabe jedes Geräts der Runde sehen; einen Controller einem Konto zuordnen, das Spiel beenden und neu starten bzw. in ein anderes Spiel warpen: derselbe Controller gehört wieder demselben Konto;
- eine KI-Figur übernehmen und wieder abgeben (sie geht an die KI zurück), eine Figur auf „niemand“ stellen, einem Spieler ohne Figur eine Figur geben;
- in einem Untermenü zwei Ebenen tief eine Option ändern und mit B zurück bis zur obersten Ebene; die Spielart wechseln, die abhängigen Optionen wechseln mit;
- für einen Spieler einen eigenen Wert setzen, den Spielwert ändern (der eigene Wert bleibt) und den eigenen Wert wieder auf „wie im Spiel“ stellen;
- die Tasten eines Controllers neu zuordnen, einmal nicht bestätigen (die alte Belegung bleibt) und einmal bestätigen; in einem zweiten Warpzone-Spiel gilt die neue Belegung;
- das Hauptkonto wechseln, einmal mit „kopieren“ (es geht weiter wie bisher) und einmal mit „laden“ (das Spiel springt zum Stand des anderen Kontos);
- einen Online-Einladungscode erzeugen, teilen und mit einem zweiten Gerät über den Link direkt ins laufende Spiel kommen;
- auf keinem Weg geht eine Tastatur auf, ohne dass A gedrückt oder das Feld angetippt wurde.

Was sich davon nicht automatisch testen lässt, kommt als Video oder Screenshots in die Release-Notiz.

## Entschieden (2026-11-09)

- Gebäude beim Kartenwechsel: im alten Layout wieder aufbauen, nur so weit verschoben wie nötig (Abschnitt 6). Nicht als Geld zurück.
- Controller-Wechsel: keine Übernahme der alten Figur, die Spieleroptionen kommen aus dem Konto der neuen Person (Abschnitt 4).
- Pause: auch online, und bei jedem angesteckten oder abgezogenen Controller auf irgendeinem Gerät der Runde (Grundregel 6).
- Tab Spieler als Kette Eingabe → Spieler → Figur über alle Geräte der Runde; Controller-Zuordnung lokal auf dem Gerät gespeichert; KI-Figuren jederzeit übernehmbar (Abschnitt 4).
- Untermenüs im Tab Spielmodus, Optionen pro Spieler überschreibbar im Tab Spieler, Sonderregeln wie der KI-Bonus gelten bis zu einem ausdrücklichen eigenen Wert (Abschnitt 5).
- Tasten neu zuordnen: in der Liste von „Wer spielt?“ (⧉), lokal pro Controller für alle Warpzone-Spiele (Abschnitt 4).
- Hauptkonto: immer genau eins pro Spiel, im Tab Spieler wählbar; beim Wechsel kopieren oder laden (Abschnitt 4).
- Figuren einstellen alle gleichzeitig, jeder Controller mit eigener Markierung; Übersicht im Tab Spieler als eine Liste ohne Abschnitte (2026-11-15, Abschnitt 4).
- Figurenkarten passen immer auf den Bildschirm, nur Zeilen in einer Karte scrollen; direkt nur die funktionale Wahl, eigene Spielregeln/Aussehen/Platz in zugeklappten Untermenüs; Optionen pro Spieler in jedem Spiel, wo es Sinn ergibt; KI-Gegner gemeinsam im Spielmodus; raus ohne Bestätigung aller (2026-11-16, Abschnitte 4 und 5).

## Entschieden am 2026-11-17 (vorher offene Fragen)

- **Fortschritt beim Controller-Wechsel**: Der Platz mit seinem Stand in der Partie bleibt im Spiel und spielt für die neue Person weiter (Figur und Optionen aber aus deren Konto); die vorige Person nimmt ihren Stand nicht mit.
- **Übernommene KI-Figur**: Wer eine KI-Figur übernimmt, spielt sie mit ihrem Stand, ihrer Farbe und Variante weiter; seine Konto-Optionen werden dafür nicht angewendet und nicht verändert.
- **Zuordnung fremder Geräte**: Von jedem Gerät aus änderbar, gespeichert am Gerät des Controllers.
- **Launcher**: „Wer spielt?“ im Launcher bearbeitet dieselbe Zuordnung wie die Spiele.
