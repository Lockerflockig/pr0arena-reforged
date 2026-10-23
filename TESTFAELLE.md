# Testfälle zum Durchprobieren

Checkliste für manuelle Tests, vor allem Fehlbedienung und Grenzfälle. Automatisch geprüft wird schon
viel (Backend-, WS- und Ende-zu-Ende-Tests), aber nicht alles, was echte Spieler anstellen.
Zum Testen zwei Browser oder ein normales + ein privates Fenster nehmen (pro Konto nur eine Verbindung).

Hilfreich im Dev-Panel: Spieler-Konten im Test-Admin, Münzen buchen (Kartenrückseiten → Spieler),
„KI schummelt“ (Einstellungen → Allgemein), Rundentimer kurz stellen (z.B. 10 s).

## Verbindung und Anmeldung
- [ ] Mitten im Spiel WLAN aus/an (oder Handy in den Flugmodus) → Spiel geht weiter, Stand stimmt.
- [ ] Tab schließen und innerhalb der Wartezeit neu öffnen → zurück im Spiel.
- [ ] Tab schließen und länger wegbleiben → automatische Niederlage, Gegner bekommt den Sieg.
- [ ] Dasselbe Konto in zweitem Tab öffnen → erster Tab zeigt „in einem anderen Tab geöffnet“, „Hier weiterspielen“ holt es zurück.
- [ ] Seite während der Suche („Suche läuft…“) neu laden → nicht mehr in der Warteschlange, keine Geister-Einträge in der Lobby.
- [ ] Server-Neustart während eines Spiels → Hinweis, danach sauber in der Lobby (laufendes Spiel ist verloren – bekannt).
- [ ] Abgelaufene Sitzung (lange inaktiv) → Login-Seite statt Fehlerschleife.

## Lobby und Matchmaking
- [ ] Doppelklick / schnelles Mehrfachklicken auf „Spielen“ → nur ein Spiel bzw. ein Warteschlangen-Eintrag.
- [ ] Suche starten, abbrechen, sofort wieder starten.
- [ ] Zwei Spieler in verschiedenen Modi suchen → kein Match; gleicher Modus → Match.
- [ ] Gegen KI starten, während ein Mensch in der Warteschlange wartet.
- [ ] Deck wählen, das gegen die Deckregeln verstößt (Größe, ausgeschaltetes Set) → Hinweis, kein Start.
- [ ] Im Dev-Panel einen Modus ausschalten, während jemand darin sucht → sinnvolle Meldung.
- [ ] KI im Dev-Panel ausschalten → Schalter „KI“ in der Lobby gesperrt.

## Im Spiel
- [ ] Sehr schnell Karten/Eigenschaften klicken (auch doppelt) → keine doppelten Aktionen, kein Hänger.
- [ ] Rundentimer ablaufen lassen → KI spielt für dich, danach kürzere Zeit; selbst handeln → wieder volle Zeit.
- [ ] Beide Spieler lassen den Timer laufen → Spiel endet irgendwann (Inaktivität).
- [ ] Aufgeben bestätigen / abbrechen.
- [ ] Zurück-Taste am Handy im Spiel → was passiert? (Erwartung festlegen: aufgeben-Dialog? nichts?)
- [ ] Adventure: Scan nur, wenn hinten; Rapidfire nur im Angriff; Schild nur beim Kontern; mit zu wenig Energie gesperrt.
- [ ] Zweiter Spieler hat 4 Handkarten, der Startspieler 3 (Classic und Adventure).
- [ ] Spiel bis „keine Karten mehr“ spielen (kleines Deck) → Ende nach Punkten bzw. Unentschieden.
- [ ] Handy quer halten während des Spiels.

## Zuschauen
- [ ] Zuschauen, während ein Spieler „Karten vor Zuschauern verbergen“ an hat → nur Rückseiten.
- [ ] Mit einem markierten Konto zuschauen → keine Handkarten.
- [ ] Zuschauen und dann selbst „Spielen“ drücken → Zuschauen endet sauber.
- [ ] Spiel endet, während man zuschaut → zurück zur Lobby.

## Deck-Editor
- [ ] Deck mit Namen aus nur Leerzeichen / 40+ Zeichen / Emojis speichern.
- [ ] Zu wenige/zu viele Karten speichern (je nach Deckregeln im Dev-Panel).
- [ ] Ungespeicherte Änderungen → Zurück-Taste / „← Lobby“ / anderes Deck öffnen → Rückfrage; „Abbrechen“ behält die Änderungen.
- [ ] Deck löschen, das gerade in der Lobby gewählt ist.
- [ ] Deck löschen, für das eine Kartenrückseite gewählt war → kein Fehler, anderes Deck behält seine Rückseite.
- [ ] Kartenrückseite beim neuen (noch nicht gespeicherten) Deck → Hinweis „Nach dem ersten Speichern wählbar“.

## Kartenrückseiten und Münzen
- [ ] Kaufen mit zu wenig Münzen → Button gesperrt; mit genau passendem Betrag → klappt, Stand 0.
- [ ] Zweimal schnell auf „Kaufen“ → nur ein Kauf, nur einmal abgebucht.
- [ ] Rückseite im Dev-Panel wegnehmen, die gerade für ein Deck gewählt ist → Deck spielt mit Standard.
- [ ] Rückseite im Dev-Panel ausblenden → verschwindet aus Shop und Auswahl, Besitz bleibt (wieder einblenden prüfen).
- [ ] Spiel vor Runde 3 aufgeben → keine Münzen, kein Meilenstein-Fortschritt.
- [ ] Tageslimit erreichen → keine weiteren Münzen bis zum nächsten Tag (UTC).
- [ ] Mit markiertem Konto spielen → keine Münzen (auch der Gegner nicht).
- [ ] Gegner/Zuschauer sehen die Rückseite des gespielten Decks.

## Problem melden
- [ ] Text unter 10 Zeichen / über 2000 Zeichen → Hinweis, Senden gesperrt.
- [ ] Mehr als 5 Meldungen in einer Stunde → Hinweis.
- [ ] Im Dev-Panel Antwort schreiben und schließen → Spieler bekommt Hinweis, sieht Status und Antwort unter „Meine Meldungen“; interne Notiz sieht er nicht.
- [ ] HTML/Script in Meldung oder Antwort (`<b>x</b>`, `<script>`) → wird als Text angezeigt, nicht ausgeführt.

## Dev-Panel
- [ ] Konto nur mit einem Recht (z.B. „Tickets“) → andere Reiter nicht sichtbar, API verweigert.
- [ ] Ungültige Werte eingeben (negative Zahlen, riesige Preise, leerer Name, Bild-URL von außen) → Fehlermeldung, nichts kaputt.
- [ ] Letzte Standard-Rückseite löschen / auf Shop umstellen → wird verhindert.
- [ ] Einstellungen ändern, während Spiele laufen → laufende Spiele behalten ihre Regeln, neue nutzen die neuen.
- [ ] Zwei Admins ändern gleichzeitig dieselbe Einstellung → letzte Änderung gilt, Protokoll zeigt beide.

## Handy
- [ ] Zurück-Taste in Einstellungen, Kartenrückseiten, Problem melden, Historie, Bestenliste, Patchnotes, Deck-Editor, Großansicht einer Karte.
- [ ] Bildschirm drehen in jedem Dialog.
- [ ] Kleines Handy (iPhone SE-Größe): passt die Hand mit 4 Karten, sind Buttons erreichbar?
- [ ] Tastatur auf dem Handy (Deckname, Meldung) verdeckt nichts Wichtiges.

## KI
- [ ] „KI schummelt“ an → spürbar stärker? (sieht deine Hand und die nächsten Deckkarten)
- [ ] „KI schummelt“ an, eigenen Zug verpassen → der Autoplay für dich schummelt nicht.
- [ ] KI-Spiel aufgeben / Verbindung trennen → Spiel endet, kein Ergebnis-Chaos in der Historie.

## Neu seit 16.10. (Shop, Konten, Profil, Emotes) – bitte durchprobieren

### Konten (Name + Passwort)
- [ ] Konto erstellen: Name zu kurz / mit Leerzeichen / „admin“ → Fehlermeldung; Passwort < 8 Zeichen oder Wiederholung anders → Knopf gesperrt, Hinweis „nicht gleich“.
- [ ] Gleichen Namen in anderer Groß-/Kleinschreibung nochmal → „Den Namen gibt es schon“.
- [ ] Anmelden mit falschem Passwort, 5× hintereinander → danach „Zu viele Versuche“ (10 Minuten, nur für dieses Gerät/diese IP).
- [ ] Nach einem Fehler beim Anmelden bleibt der Name im Feld stehen.
- [ ] Abmelden → Login-Seite zeigt „Anmelden“ (nicht „Konto erstellen“), kein eigener Hintergrund.
- [ ] Neues Konto hat alle Karten in allen Versionen (Deck-Editor: Classic 29, Allstars 16, Uni1 Legends 33, Heroes of Uni 6 36, Unbreakable Bonds 19).

### Draft (1 gegen 1)
- [ ] Lobby → „Draft“: kein Deck-Feld, Hinweis „Kein Deck nötig“; gegen KI und gegen einen zweiten Spieler (zwei Browser) starten.
- [ ] 8 Runden: jedes Angebot hat 3 Karten derselben Stufe; Wahl per Klick; Zeitbalken; ohne Wahl nach 20 s automatisch eine zufällige.
- [ ] Zu zweit: „Warte auf …“, bis beide gewählt haben; „Draft verlassen“ → beide zurück in der Lobby mit Hinweis.
- [ ] Spiel: „Spiel 1 · 0:0 · Best of 3“ im Kopf; nach einem Teilspiel Meldung und neue Starthand, Verlierer beginnt; nach 2 Siegen Ergebnis.
- [ ] Unentschieden (z.B. Punkte zum Sieg im Dev-Panel hoch setzen): Stechen – Karte wählen, Eigenschaft wird ausgelost.
- [ ] Neu laden während des Drafts → Draft geht weiter.

### Draft-Turnier
- [ ] Lobby → „Turnier eröffnen“; zweiter Spieler „Beitreten“; mit 3 Spielern ist „Turnier starten“ gesperrt („Start mit 2, 4, 8 Spielern“).
- [ ] Im Turnier: „Draft spielen“ in der Lobby → Hinweis „Du bist in einem Turnier“.
- [ ] Start: gemeinsamer Draft für alle, dann starten die Matches automatisch; im Baum „läuft“ bzw. für andere „Zuschauen“.
- [ ] 4 Spieler: Halbfinale Best of 1, Finale Best of 3; Finale startet erst, wenn beide Halbfinale vorbei sind; Ausgeschiedene können sofort anderes spielen.
- [ ] Ende: Plätze und Preise (+Dunkle Materie, Meldung), Turnier bleibt 10 min als „beendet“ sichtbar.
- [ ] Verlassen während des Turniers → offene Matches kampflos verloren. Dev-Panel → Spiele → Turniere → „Abbrechen“.
- [ ] Dev-Panel „Draft vor jedem Match“ einschalten → vor jedem Match ein eigener Draft der beiden Gegner.

### Draft: Zwischenbild, KI-Plätze, Turnierbaum
- [ ] Draft gegen KI: nach Spiel 1 Zwischenbild (Sieg/Niederlage, Punkte, Runden, Punkte der Serie); „Weiter zu Spiel 2“ oder nach 7 s; mit Animationen Warp.
- [ ] Turnier eröffnen, 3× (bzw. 7×, 15×) „+ KI-Platz“, starten: Draft, eigenes Match, KI-Matches erscheinen nach ein paar Sekunden mit Ergebnis im Baum.
- [ ] Baum: Linien zwischen den Runden, Ergebnis je Match, eigenes Match gestrichelt, laufende pulsieren; Topf zählt nur Menschen.

### Turnier: Karte zwischen den Matches
- [ ] Turnier mit KI-Plätzen: nach dem Draft Warp raus, ca. 5 s Turnierkarte (Runde, Gegner, Baum, eigenes Match leuchtet), Warp ins Spiel; ebenso vor dem nächsten Match.
- [ ] Warp-Sounds: rein (Lobby/Turnierkarte → Spiel) und raus (Spiel → Lobby/Turnierkarte) unterschiedlich; im Dev-Panel → Assets → „Warp rein“/„Warp raus“ austauschen.
- [ ] Dev-Panel → Einstellungen → „Übergänge“: Warp-Dauer (z.B. 3000 ms) und Turnierkarte (z.B. 10 s) – wirkt ohne Neuladen.
- [ ] Dev-Panel → Spiele → Sieg von Hand für ein Turniermatch → im Baum 1:0 (Best of 3: 2:0).

### Musik: Nennung der Künstler
- [ ] Dev-Panel → Assets → Musik: bei jedem Titel Titel/Künstler/Link eintragen, speichern.
- [ ] Lobby: beim Titelstart unten links „♪ Titel · Künstler“, verschwindet nach ein paar Sekunden; Antippen öffnet die Playlist.
- [ ] Lobby „♪ Musik“ und Einstellungen „Playlist und Künstler“: beide Playlists, laufender Titel markiert, Links öffnen in neuem Tab.

### Turnier: Regeln und Decks
- [ ] Dev-Panel → Einstellungen → Turniere: Regeln „Adventure“, Decks „eigene Decks“ → Lobby: Turnier zeigt „Adventure · eigene Decks“, Spielerliste mit Deckname; ohne gewähltes Deck kein Beitritt.
- [ ] Start: kein Draft, Turnierkarte, Match mit Energie und Fähigkeiten; Best of 3 im Finale mit Zwischenbild.
- [ ] Regeln „Supertrumpf“ bzw. „Classic“ mit eigenen Decks; Regeln „Draft-Regeln“ mit Draft-Runde wie bisher.

### Profil (Klick auf den eigenen Namen in der Lobby)
- [ ] Profilbild hochladen (PNG/JPG/WebP/GIF bis 5 MB, z.B. ein Handyfoto) → quadratisch zugeschnitten, sofort oben im Profil, in der Lobby und beim Gegner im nächsten Spiel; bleibt nach Neuladen. „Bild ändern“ ersetzt es, „Bild entfernen“ → wieder das ursprüngliche (pr0data) bzw. der Anfangsbuchstabe.
- [ ] Dev-Panel → Spieler: kleines Bild neben dem Namen; „Bild entfernen“ → der Spieler sieht es sofort ohne Neuladen.
- [ ] Statistik stimmt mit Historie/Bestenliste überein (Spiele, Siege gegen Menschen/KI, Platz, Dunkle Materie).
- [ ] Passwort ändern: falsches altes → Fehler; neues 2× gleich → „Passwort geändert“; dieses Gerät bleibt angemeldet, ein zweites Gerät wird abgemeldet.
- [ ] Alle Einstellungen hier (Sprache, Ton, Rundenergebnis, Emotes, Karten vor Zuschauern verbergen) – „Übernehmen“ speichert, „Verwerfen“ setzt zurück.
- [ ] „Meine Daten“: lesbar und als JSON herunterladen – stehen die eigenen Decks, Spiele, Käufe drin?
- [ ] „Konto löschen lassen“ → Bestätigung, danach Meldung im Dev-Panel unter „Tickets“.
- [ ] Datenschutz-Knopf (Profil und Login-Seite) öffnet den Dialog, in Englisch der englische Text.

### Einstellungen
- [ ] ⚙ im Spiel zeigt nur Effekte/Musik, Rundenergebnis, Emotes. In der Lobby gibt es kein ⚙ mehr.
- [ ] Animationen und aktuelle Kartenwerte sind immer an (kein Schalter mehr).

### Shop
- [ ] Kategorien Kartenrückseiten / Hintergründe / Emotes; kaufen mit Dunkler Materie, „zu wenig“ wird verhindert.
- [ ] Hintergrund verwenden → in Lobby, Profil, Deck-Editor sichtbar, im Spiel nicht; Text bleibt lesbar.
- [ ] Dev-Panel → Shop: „Neuer Artikel“ und in Assets „→ Rückseite / → Hintergrund / → Emote“; ID entsteht aus dem Namen.
- [ ] Upload: PNG, JPG, WebP, GIF (animiert), AVIF.

### Emotes
- [ ] Profil → Aussehen: Emotes in die Plätze legen/herausnehmen, Reihenfolge = Auswahl im Spiel; volle Plätze sperren weitere.
- [ ] Dev-Panel → Shop → „Emotes im Spiel“: Plätze ändern (z.B. 2) → Profil und Spiel zeigen höchstens so viele.
- [ ] Profil → Aussehen: Hintergrund wechseln und „Standard“.
- [ ] Sprechblasen-Symbol oben rechts im Spiel → Auswahl, Emote erscheint am linken Rand (eigene unten, Gegner oben), bei Zuschauern auch.
- [ ] Mehrfach schnell klicken → höchstens eins alle 3 s.
- [ ] 🔈 auf der Gegnerleiste stummschaltet nur für dieses Spiel; Einstellung „Emotes“ aus → kein Knopf, keine fremden Emotes.

### Dev-Panel
- [ ] „Draft“: Stufen-Übersicht und Kartenliste; stärkste Karten oben (z.B. Cornag & Rolf, DMANROLF). Eigene Bewertung eintragen → Stufe ändert sich, Zeile hervorgehoben; Feld leeren → wieder berechnet. „Einstellungen → Draft-Bewertung“ (z.B. 3 Stufen) wirkt beim Neuladen des Reiters.
- [ ] Reiter in „Administration“ und „Entwicklung“; Tickets/Integrität leuchten bei Neuem auf (ohne Neuladen, ca. 30 s).
- [ ] „Spiele“: laufende Spiele mit User-IDs; abbrechen / Remis / Sieg 1/2.
- [ ] „Spieler“: Suche, Filter, Sortierung; „Passwort“ (eigene Konten) zeigt ein neues Einmal-Passwort; „Daten (lesbar/JSON)“.
- [ ] Neues Recht „Laufende Spiele & Spielerliste“ für Admin-Konten.

### Karten-Overlay
- [ ] Artworks (z.B. Aalmann/Allstars, Classic-Fullarts, Uni1-Legends-Artworks) zeigen die aktuellen Werte über den aufgedruckten.
- [ ] Deck-Editor: Version wählen (Dropdown) geht auch direkt nach dem Hover-Zoom.
