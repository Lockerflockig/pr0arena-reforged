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
