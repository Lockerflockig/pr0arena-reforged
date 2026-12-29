# Änderungen

Übersicht für das Review: welche Datei, was grob geändert wurde. Neueste Schritte oben.
Basis ist der Commit `5da9d64` (Ist-Stand vor dem Umbau). Details: `git log` / `git diff 5da9d64`.

---

## Signierte Karten (eigenes Bild je Spieler), Spieler-IDs im Export

- **`getusercards`:** Einträge `{ "id", "image_url"? }` (reine Zahlen gehen auch). `image_url` ersetzt das Katalogbild im Deck-Editor und im Spiel; Werte, Name und Set bleiben. Besitzt jemand Original und signierte Karte, gilt das signierte Bild. Decks speichern weiter nur IDs.
- Das Bild aus einem einzelnen Deck wird nicht mehr als allgemeines Kartenbild (Dev-Panel, KI-Zufallsdeck, Draft) gemerkt.
- **Export:** `player1_id`/`player2_id` sagen, wer in `raw_data` wer ist; bei der KI der Besitzer des Decks. Ältere Spiele haben die Felder nicht.

---

## Matchdaten-Export ohne Namen und Avatare

- `/api/export/matchresults` liefert für Gewinner und Verlierer nur noch IDs, keine Namen und Avatare (intern bleiben sie für Historie und Bestenliste gespeichert). Datenschutzseite angepasst.

---

## Nicht angemeldet → direkt zu pr0data

- Bei `OWN_LOGIN=0` leitet die Arena nicht angemeldete Besucher (auch nach Abmelden oder abgelaufener Sitzung) sofort zu `LOGIN_URL` weiter (Standard `https://tcg.pr0data.com`).
- Keine Umleitung nach einem fehlgeschlagenen Login (Meldung bleibt stehen, keine Schleife) und wenn ein anderer Tab übernommen hat. Mit eigenen Konten wie bisher.
- Tests: Login-Seite in allen Fällen.

---

## Datenschutzerklärung nur mit eigenen Konten

- Bei `OWN_LOGIN=0` übernimmt pr0data den Datenschutztext: Knöpfe auf Login- und Profilseite fehlen, nginx liefert für `/datenschutz.html` 404. Mit `OWN_LOGIN=1` wie bisher.
- Test: Login-Seite mit und ohne eigene Konten (`loginView.spec.ts`).

---

## Kartenkatalog von pr0data beim Start, Sammlung nur noch als IDs, Matchdaten frei abrufbar

- **Katalog:** Das Backend holt beim Start einmal alle Karten (`getcards`) und merkt sie sich (`DATA_DIR/pr0data_cards.json`); schlägt es fehl, gilt die Kopie und es wird weiter versucht. Eine leere Liste wird nicht übernommen.
- **Dev-Panel → Karten:** Knopf „Karten von pr0data laden“. Kartenliste, KI-Zufallsdeck und Draft-Pool kennen damit sofort alle Karten.
- **Sammlung:** `getusercards` liefert nur noch Karten-IDs; Name, Bild und Werte kommen aus dem Katalog. Unbekannte IDs werden übersprungen und geloggt. **Das frühere Format mit ganzen Karten wird nicht mehr gelesen.**
- **Draft-Pool:** Ohne eigene Konten gilt der pr0data-Katalog, das Karten-Repo nur, solange von pr0data nichts da ist.
- **Matchdaten** (`/api/export/matchresults`) ohne Schlüssel; `EXPORT_API_KEY` und das Secret entfallen, nginx begrenzt die Abrufe je IP. Datenschutzseite ergänzt.
- **devapi:** `getcards` neu, `getusercards` nur IDs (Varianten-IDs statt Exemplare). Lokale Arena-Decks von devapi-Testspielern zeigen danach auf andere Karten → neu anlegen.
- Tests: Integrationstests (Katalog + IDs, Kopie nach Neustart, leere Antwort, Knopf im Dev-Panel, Export ohne Schlüssel).

---

## Schalter für eigene Konten (`OWN_LOGIN`) gilt auch im Backend

- **`OWN_LOGIN=0`** (Standard): Backend lehnt Anmelden, Konto anlegen und bestehende Sitzungen eigener Konten ab (`own_accounts_off`) – nur noch pr0data-Login. Vorher blendete der Schalter nur das Formular aus.
- **Unabhängig vom Kartenkatalog:** `CARDS_DIR` kann gesetzt bleiben (Draft, Dev-Panel), ohne dass sich jemand ein Konto anlegen kann.
- **Achtung bei eigenen Deployments:** wer eigene Konten nutzt, muss `OWN_LOGIN=1` jetzt auch am Backend setzen. Testserver, lokale Entwicklung und E2E sind angepasst (dort weiter an). Frontend-Image: Standard jetzt ebenfalls aus.
- Tests: Integrationstest (an/aus, Login, Registrierung, alte Sitzung; pr0data-Login geht weiter).

---

## Review-Fixes: Abstürze beim Spielstart, Admin-Login, Bestenliste, Rechte

- **pr0data-Antwort kürzen nach Zeichen** statt Bytes (`api/client.rs`) – ein Umlaut an Stelle 500 ließ den Task abstürzen.
- **Spielstart, Draft-Runde und Turnier überwacht:** stürzt ein Task ab, werden die Spieler freigegeben und informiert („Spiel konnte nicht starten“), ein Turnier wertet das Match wie einen Abbruch. Vorher blieben sie bis zum Neustart „im Spiel“ (`already_in_game`).
- **Passwort-Prüfungen begrenzt** (`hashing.rs`): höchstens 4 Argon2-Berechnungen gleichzeitig (je ~19 MiB) für Admin-Login, Spieler-Login/-Registrierung, Passwortänderungen, Konten anlegen; sonst „Gerade sehr viele Anmeldungen“. nginx: `/dev/api/login` höchstens 10 Versuche pro Minute je IP.
- **Admin-Sperre je Name und IP:** fünf Fehlversuche sperren nur diese IP für 10 min – niemand kann `superadmin` oder andere Admins von außen dauerhaft aussperren.
- **Bestenliste zwischengespeichert** (60 s, sofort neu nach jedem Spielende und nach (Ent-)Markierungen), Berechnung nicht mehr auf dem Async-Thread.
- **Dev-Panel → Spieler:** Markierungen nur mit Recht „Integrität“, Dunkle Materie nur mit Recht „Shop“ (vorher reichte „Spiele“).
- **Verbunden/getrennt** in Lobby und Dev-Panel aktuell (vorher immer „verbunden“ vom Spielstart).
- **Datenbank außerhalb des Hub-Locks:** Verdachtsfall-Prüfungen beim Zuschauen und Spielstart blockieren nicht mehr alle Verbindungen.
- Dev-Panel: „→ Rückseite/Hintergrund/Emote“ stürzt nicht mehr ab, wenn der Shop nicht geladen werden konnte.
- Tests: Integrationstest (Absturz beim Spielstart → Spieler sofort wieder spielbereit), Unit (höchstens 4 Passwort-Prüfungen, Sperre je IP).

---

## Turniere unabhängig vom Draft: Regeln und Decks wählbar

**Ergebnis:**
- **Dev-Panel → Einstellungen → Turniere:** „Regeln“ (Draft-Regeln = Classic mit den Werten aus „Draft-Spiel“, Classic, Adventure, Supertrumpf) und „Decks“ (Draft-Runde oder eigene Decks der Spieler). „Draft einmal für alle“ gilt nur bei Draft-Decks.
- **Eigene Decks:** kein Draft; beim Eröffnen/Beitreten zählt das in der Lobby gewählte Deck (wird gegen Deckregeln und Sets geprüft, Name steht in der Spielerliste). KI-Plätze spielen ein KI-Deck.
- **Serie für jeden Modus** (`backend/src/modes/series.rs`): Best of N, Verlierer beginnt, Stechen bei Unentschieden, Zwischenbild – auch mit Adventure (Energie, Fähigkeiten) und Supertrumpf. Der Draft-Modus nutzt dieselbe Serie. Runden zählen über die Teilspiele weiter.
- Modi können mit festem Startspieler beginnen (`GameMode::create_starting`).
- Tests: Unit (jeder Modus als Serie, KI-Simulation für alle Regeln), E2E (Turnier mit eigenen Decks und Adventure-Regeln).

---

## Einstellungen in Bereichen, Turnier-Bereich nur wenn Turniere an

- **Dev-Panel → Einstellungen** in drei Reitern: **Allgemein** (Allgemein, Funktionen, Übergänge, Rundentimer, Decks, Kartensets), **Spielmodi** (Classic, Supertrumpf, Adventure, Draft-Spiel, Draft-Runde, Draft-Bewertung), **Turniere**. Ungespeicherte Änderungen zeigen eine Zahl am Reiter; gewählter Reiter bleibt gemerkt.
- **Lobby:** „Draft-Turniere“ nur, wenn Turniere an sind (und der Draft-Modus aktiv) – sonst nur für Spieler, die noch in einem laufenden Turnier sind. Umschalten wirkt sofort ohne Neuladen.
- Tests: E2E (Bereiche, Turniere aus → Bereich verschwindet beim Spieler sofort).

---

## Tastenkürzel entfernt

- Spiel (1–9, Enter, Esc) und Draft (1–3) ohne Tastenkürzel, Beschreibung in den Einstellungen entfernt. Bedienung per Tastatur bleibt: Tab zu Karten und Knöpfen, Enter/Leertaste löst aus, Esc schließt Dialoge.

---

## Niederlage: Sound mit der Animation

- Der Niederlagen-Sound spielt jetzt sofort beim Spielende, zusammen mit dem Glitch auf dem Brett (vorher erst mit dem Ergebnis-Overlay 1,2 s später). Der Sieg-Sound bleibt beim Overlay, wo die Supernova startet.

---

## Musik: Nennung der Künstler

**Ergebnis:**
- **Dev-Panel → Assets → Musik:** je Titel „Titel“, „Künstler“, „Link“ (nur http/https), gespeichert in der Zuordnung.
- **Einblendung** beim Start jedes Titels (mit Titel): „♪ Titel · Künstler“ gleitet unten links herein und nach 6 s hinaus; Antippen öffnet die Playlist.
- **Playlist** (Lobby „♪ Musik“, Einstellungen „Playlist und Künstler“): Lobby- und Spiel-Titel mit Künstler und Link, der laufende Titel markiert.
- Tests: Unit (Links nur http/https), E2E (Playlist mit Nennung, Einblendung beim Titelstart).

---

## Turnier: Karte zwischen den Matches, Warp-Sound

**Ergebnis:**
- **Vor jedem eigenen Turnier-Match:** Warp raus → **Turnierkarte** für ca. 5 s (Runde, „du vs …“, Best of, ganzer Baum mit Ergebnissen, eigenes Match hervorgehoben) → Warp ins Spiel (`TournamentMapView.vue`, Baum als eigene Komponente `TournamentBracket.vue`). Ohne Animationen nur die Karte.
- **Warp-Sounds** getrennt: „Warp rein“ (ins Spiel, auch nach der Turnierkarte) und „Warp raus“ (zur Lobby, zur Turnierkarte); Standard `public/sounds/warp.wav` bzw. `warp_out.wav`, im Dev-Panel unter Assets → Soundeffekte austauschbar.
- **Dev-Panel → Einstellungen → „Übergänge“:** Dauer des Warps (ms) und Anzeigedauer der Turnierkarte (s); gelten sofort für alle.
- Fix: Serie von außen entschieden (Admin-Sieg, Aufgabe, Trennung) → Sieger bekommt die fehlenden Spiele, der Baum zeigt 1:0 bzw. 2:x statt 0:0.

---

## Draft: Zwischenbild, KI-Plätze im Turnier, Turnierbaum

**Ergebnis:**
- **Zwischenbild** nach jedem Teilspiel einer Serie (`SeriesInterlude.vue`): Sieg/Niederlage mit Sound, Punkte, Runden, „im Stechen entschieden“, Stand der Serie als Punkte; schließt nach 7 s oder mit „Weiter zu Spiel 2“, mit Animationen als Warp ins nächste Spiel. Ersetzt die kurze Meldung.
- **KI-Plätze im Turnier:** der Eröffner füllt freie Plätze mit „+ KI-Platz“ (damit lässt sich allein mit 4, 8 oder 16 testen). KI wählt im Draft sofort; Mensch gegen KI ist ein normales Spiel, **KI gegen KI** wird nach den echten Regeln sofort ausgespielt und erscheint nach ein paar Sekunden im Baum. KI zählt nicht für den Topf und bekommt keine Preise. Dev-Panel: „KI-Plätze erlaubt“, „KI gegen KI: Ergebnis nach (Sekunden)“.
- **Turnierbaum** als Karte: Runden als Spalten mit Verbindungslinien, Ergebnis jedes Matches (gewonnene Spiele), laufende Matches mit Puls, eigene Matches markiert.
- Tests: Unit (Zusammenfassung je Teilspiel, KI-Serie bis zum Ende, Draft nur mit KI ohne Wartezeit), E2E (Zwischenbild nach Spiel 1, 4er-Turnier mit 3 KI-Plätzen bis zum Ende).

---

## Draft, Schritt 3: Turniere

**Ergebnis:**
- **Lobby → „Draft-Turniere“** (`frontend/src/components/TournamentPanel.vue`, `backend/src/tournament.rs`): Turnier eröffnen, beitreten, verlassen; der Eröffner startet – nur mit **2, 4, 8 oder 16** Spielern (bis zur Höchstzahl). Spieler im Turnier können nicht in die Warteschlange.
- **Ablauf:** Standard ein Draft für alle (alle sehen dieselben Angebote), Einstellung „Draft vor jedem Match“. KO-Baum mit zufälliger Setzung; 2 Spieler = Best of 3, sonst KO-Runden Best of 1 und Finale Best of 3. Nächstes Match startet automatisch, sobald beide Gegner feststehen. Laufende Matches kann man aus dem Baum heraus anschauen.
- **Verlassen:** offen → einfach raus (Eröffner geht über); laufend → offene Matches kampflos verloren, im gemeinsamen Draft wählt der Server ab dann zufällig. Ausgeschiedene sind sofort wieder frei.
- **Preise:** Topf = Grundbetrag + Betrag pro Spieler (Standard 50 + 25 je Spieler); Sieger 50 %, Finalist 25 %, Halbfinalisten teilen 25 %; fehlende Plätze werden hochgerechnet (2 Spieler: 66 / 33). Gutschrift als Dunkle Materie mit Meldung.
- **Dev-Panel:** „Einstellungen → Draft-Turnier“ (an/aus, Höchstzahl, Draft einmal/pro Match, Best of je Runde, Lobby-Zeitlimit, Topf, Anteile); „Spiele“ zeigt Turniere mit „Abbrechen“ (ohne Preise, laufende Spiele ohne Wertung).
- Draft-Runde: läuft die Zeit ab, gibt es jetzt eine **zufällige** Karte (statt der bestbewerteten); Bewertung und Stufe sehen die Spieler nicht.
- Tests: Unit (Einstellungen, KO-Baum mit 8, Plätze, Preise), E2E (zwei Spieler: eröffnen, beitreten, Start, gemeinsamer Draft, Best of 3, Preise; Admin bricht ab).

---

## Draft, Schritt 2: Draft-Runde und Serie (1 gegen 1)

**Ergebnis:**
- **Lobby → Modus „Draft“**: kein Deck nötig; gegen Mensch (Warteschlange) oder KI.
- **Draft-Runde** (`backend/src/draft_session.rs`, `frontend/src/views/DraftView.vue`): 8 Runden, jede Runde sehen alle dasselbe Angebot aus 3 Karten einer Stufe und wählen geheim (Klick oder Taste 1–3); Bewertung und Stufe sehen die Spieler nicht. Stufen nach Muster, automatisch symmetrisch (8 Karten, 5 Stufen → 1,2,2,2,1, schwächste so selten wie stärkste), Reihenfolge zufällig, keine Karte doppelt angeboten. 20 s pro Wahl, danach bekommt man eine zufällige Karte. Die KI wählt sofort (meist die beste). „Draft verlassen“ beendet die Runde für beide.
- **Draft-Spiel** (`backend/src/modes/draft.rs`): Classic-Regeln mit dem Draft-Deck, bis 3 Punkte, **Best of 3** in einem Spiel; nach jedem Teilspiel beginnt das nächste mit der Starthand, der Verlierer fängt an. **Stechen** bei Unentschieden: beide wählen geheim eine Karte aus ihrem Deck, dann wird eine Eigenschaft ausgelost (kein Vorteil für den Angreifer). Kopfzeile „Spiel 2 · 1:0 · Best of 3“, Meldung nach jedem Teilspiel.
- **Dev-Panel → Einstellungen**: „Draft-Runde“ (Karten pro Deck, pro Angebot, Sekunden, Stufen-Muster als Text, Wiederholungen, Wahl der Gegner sichtbar) und „Draft-Spiel“ (aktiv, Punkte, Handkarten, 2. Spieler, Best of). Falsches Stufen-Muster wird beim Speichern abgelehnt.
- Tests: Unit (Serie, Verlierer beginnt, Stechen, Aufgabe, Muster, Angebote, Zeitablauf, KI, Verlassen; Zufallsspiele inkl. Draft), E2E (Draft gegen KI mit 8 Wahlen und Serie bis zum Ende).

---

## Draft, Schritt 1: Kartenbewertung und Stufen

**Ergebnis:**
- `backend/src/draft.rs`: Bewertung 0–100 je Basiskarte aus dem aktiven Pool (Karten-Repo bzw. bekannte Karten, mit eigenen Kartenwerten, ohne ausgeschaltete Sets): je Eigenschaft der Anteil der Karten, die sie schlägt; 60 % Angriff (beste 2 Eigenschaften) + 40 % Verteidigung (alle 6). Pool in 5 gleich große Stufen.
- **Dev-Panel → Draft** (Recht „Einstellungen“): Stufen-Übersicht, alle Karten mit Werten, berechneter und geltender Bewertung, Stufe; Suche und Filter. Eigene Bewertung je Karte (leer = wieder berechnen), gespeichert in `DATA_DIR/draft_ratings.json`, steht im Protokoll.
- **Einstellungen → Draft-Bewertung:** Anzahl Stufen, Anteil Angriff, Anzahl bester Eigenschaften.
- Noch ohne Draft-Spiel und Turnier (Schritte 2–4 in PLAN.md 6.4).
- Tests: Unit (seltene 99er zählen mehr, Stufen, Gewichtung, eigene Bewertung, echte Kartenliste), E2E (Ansicht, Bewertung setzen und zurücknehmen).

---

## Profilbild

**Ergebnis:**
- **Emote-Knopf** im Spiel jetzt rechts neben dem eigenen Spielerfeld (Auswahl öffnet nach oben), nicht mehr oben im Menü.
- **Emotes** erscheinen ohne Rahmen an einer zufälligen freien Stelle um die Mitte (Gegner oben, eigene unten) – nicht über der gespielten Karte, Fähigkeiten, Knöpfen, Händen oder Spielerleisten; ohne freie Lücke (Handy) werden sie bis auf die Hälfte kleiner. Man klickt durch sie hindurch.
- **Dev-Panel:** Zahl laufender Spiele im Reiter wird wie bei Tickets alle 30 s nachgeladen.
- **Profil:** „Profilbild hochladen“ (PNG, JPG, WebP, GIF bis 5 MB). Der Browser schneidet quadratisch aus der Mitte zu und verkleinert auf 256 × 256 (WebP); Animationen (GIF und animiertes WebP – erkannt am Inhalt, viele „GIFs“ aus Chats sind WebP) gehen unverändert an den Server, der jedes Bild einzeln verkleinert und ein animiertes GIF speichert (höchstens 2048 px und 400 Bilder), der Server prüft Art und Größe (≤ 1 MB) und legt es unter `DATA_DIR/avatars/` ab (ausgeliefert unter `/avatars/…`, dauerhaft cachebar). Gilt sofort in Lobby und ab dem nächsten Spiel, auch für pr0data-Konten (vor deren Bild). „Bild entfernen“ → wieder das ursprüngliche.
- **Dev-Panel → Spieler:** Vorschaubild neben dem Namen, „Bild entfernen“ (Recht „Laufende Spiele & Spielerliste“, steht im Protokoll); der Spieler sieht es sofort.
- Datenauskunft und Datenschutzerklärung nennen das Profilbild. nginx/Vite leiten `/avatars/` ans Backend.
- Tests: Unit (ursprüngliches Bild bleibt gemerkt), E2E (hochladen, nach Neuladen da, Admin entfernt es).

---

## Kartenkatalog: feste IDs, Bilder aus dem Karten-Repo einordnen

**Ergebnis:**
- `DATA_DIR/cards.json` ist jetzt unsere editierbare Kartenliste mit **festen IDs** (einmalig aus der Position vergeben – bestehende Decks bleiben gültig). Beim ersten Start aus `CARDS_DIR/cards.json` oder der mitgelieferten Liste. Das Karten-Repo auf Codeberg enthält nur Bilder.
- **Dev-Panel → Karten → Karten-Repo:** Bilder ohne Eintrag (z.B. Promos, Signed) mit Vorschau, nach Ordner gefiltert; einordnen als Version einer bestehenden Karte oder als neue Karte (Name, Set, Werte); Zuordnung wieder lösen; „Karten neu laden“ ohne Neustart. Steht im Protokoll.
- `deploy/update-cards.sh`: Karten-Repo klonen bzw. per `git pull` aktualisieren (cron).
- Tests: Unit (IDs, erster Start, Einordnen/Lösen, Pfadprüfung, mitgelieferte Liste = devapi), E2E (einordnen als neue Karte und als Version, lösen, neu laden).

---

## Profil: Hintergrund und Emote-Plätze; Tastenkürzel, Passwort-Wiederholung

**Ergebnis:**
- **Profil → Aussehen:** Hintergrund wählen (eigene + Standard) und **Emote-Plätze** belegen: Antippen nimmt ein Emote raus bzw. legt es hinten rein; die Reihenfolge ist die Reihenfolge in der Auswahl im Spiel. Ohne eigene Wahl die ersten eigenen Emotes. „Mehr im Shop →“.
- **Dev-Panel → Shop → „Emotes im Spiel“:** Anzahl der Plätze (1–24, Standard 6). Weniger Plätze → zu viele werden im Spiel abgeschnitten.
- **Tastenkürzel:** Enter auf der gewählten Karte kontert (vorher: Karte wieder abgewählt); Starthand mit Enter bestätigen.
- **Neues Passwort zweimal** beim Erstellen und Ändern; „Animationen“ und „Aktuelle Werte“ immer an.
- Tests: Unit (Plätze: Reihenfolge, Grenze, Besitz, Rückfall), E2E (Profil-Aussehen, Plätze im Spiel, Tastenkürzel, Passwort-Wiederholung).

---

## Profilseite, kurze Einstellungen, Datenschutz als Dialog

**Ergebnis:**
- **Profil** (Klick auf den eigenen Namen in der Lobby): Statistik (Spiele, Siege gegen Menschen/KI, beste Serie, Platz, Dunkle Materie), Konto (Passwort ändern für eigene Konten, Abmelden, Datenschutz), alle Einstellungen, „Meine Daten“ (lesbar oder JSON herunterladen) und „Konto löschen lassen“ (Meldung an die Admins).
- **⚙ (Spiel und Lobby)** nur noch Ton/Musik, Rundenergebnis und Emotes; Link „Alle Einstellungen im Profil“.
- **Passwort ändern:** altes Passwort nötig; dieses Gerät bleibt angemeldet, andere werden abgemeldet.
- **Datenschutz** als Dialog im Stil des Spiels (Login-Seite und Profil), je nach Sprache Deutsch/Englisch; `/datenschutz.html` bleibt als Seite.
- Behoben: nach einem Fehler blieb „Passwort ändern“ gesperrt. Datenauskunft gemeinsam für Dev-Panel und Profil (`backend/src/gdpr.rs`).
- Tests: Unit (Passwort ändern), E2E (Profil, Datenschutz-Dialog, kurze Einstellungen, Passwort, eigene Daten, Löschantrag; Zuschauer-Test über das Profil).

---

## Datenauskunft (DSGVO) im Dev-Panel

**Ergebnis:**
- Dev-Panel „Spieler“: „Daten (lesbar)“ lädt eine HTML-Seite (zum Verschicken oder als PDF drucken), „Daten (JSON)“ dieselben Daten maschinenlesbar (Datenübertragbarkeit, Art. 20).
- Enthalten: Konto (ohne Passwort-Hash), online zuerst/zuletzt, Einstellungen, Decks, Spiele, Shop (Dunkle Materie, Buchungen, Besitz, Auswahl, Zähler), eigene Meldungen, Integrität (Art und Zeit der Spuren, Markierung, Verdachtsfälle). Ohne Daten anderer Spieler und ohne interne Notizen.
- Jede Auskunft steht im Änderungsprotokoll. Recht: „Laufende Spiele & Spielerliste“.

---

## Emotes im Spiel; Server-Protokolle ohne IP

**Ergebnis:**
- **Emotes:** neue Shop-Kategorie „Emotes“ (Standard = hat jeder, Shop, Meilenstein, von Hand). Bilder in „Assets“ hochladen (jetzt auch GIF, animiert) und mit „→ Emote“ anlegen.
- **Im Spiel:** 😊-Knopf neben der eigenen Leiste → Auswahl der eigenen Emotes; Gegner und Zuschauer sehen eine Sprechblase für 3 s neben der Leiste (Handy: darüber/darunter). Höchstens eins alle 3 s je Spieler, nur eigene Emotes (prüft der Server).
- **Stummschalten:** 🔈 auf der Gegnerleiste für dieses Spiel (Zuschauer auf beiden Leisten); Einstellung „Emotes“ aus = keine zeigen und keine schicken.
- **Datenschutz:** nginx protokolliert ohne IP-Adresse; alle Container-Protokolle auf 3 × 5 MB begrenzt (Testserver, Produktion, lokal).
- Tests: Unit (Standard-/gekaufte Emotes), E2E (GIF hochladen, Emote im Spiel zeigen, Einstellung aus).

---

## Eigene Konten: Name + Passwort, alle Karten für alle

**Ergebnis:**
- **Anmelden / Konto erstellen** auf der Startseite (Name 3–24 Zeichen, Passwort mind. 8). Läuft über die bestehende WebSocket-Verbindung (`login`/`register` als erste Nachricht), danach das gewohnte Sitzungs-Token. „Mit pr0data anmelden“ bleibt daneben.
- Konten in `DATA_DIR/player_accounts.sqlite`, Passwort nur als Argon2-Hash, IDs ab 1 000 000. Namen eindeutig (Groß-/Kleinschreibung egal), reservierte Namen gesperrt; Fehlversuche je Name+IP gedrosselt, höchstens 5 neue Konten je IP und Stunde.
- **Alle Karten für alle:** eigene Konten haben jede Karte in jeder Version aus `CARDS_DIR/cards.json` (Bilder unter `/cards/…`). pr0data-Konten wie bisher.
- **Dev-Panel „Spieler“ → „Passwort“:** neues Einmal-Passwort, wird einmal angezeigt; alte Sitzungen gelten nicht mehr (Passwort-Version im Sitzungs-Token).
- Deploy: `CARDS_DIR` am Backend, `OWN_LOGIN=1` am Frontend (Testserver und lokale Entwicklung eingerichtet).
- Tests: Unit (Konten, Sperre, Zurücksetzen, Karten-Repo, Sitzungs-Version), E2E (Konto anlegen, alle Karten, gegen die KI spielen, Name doppelt, Passwort im Dev-Panel zurücksetzen, altes abgelehnt, neues geht).

---

## Sammlung im pr0data-Format `Card`

**Ergebnis:**
- `getusercards` wird im bisherigen pr0data-Format gelesen: `CardData { cards: [Card] }` (oder Liste) mit `card_name`, `image_url`, `combat_values` (Name → Wert). Die neueren Feldnamen gehen weiter.
- Set und Edition kommen aus dem Bildpfad, wenn pr0data sie nicht schickt (`common-holo/…` → Classic, „Common Holo“; `u1l-holo/Ava_common.gif` → U1L, „Common Animated“; `allstars/723.PNG` → Artwork). Mit den echten Bildern geprüft: alle 133 Karten im richtigen Set, alle Editionen erkannt.
- devapi schickt dasselbe Format (Set/Edition nur bei Platzhalterbildern zusätzlich).
- Overlay: Wertnamen generisch – „REP“ oder „Reputation“ (erste drei Buchstaben).

---

## Wert-Overlays für Artworks, Dev-Panel: laufende Spiele und Spielerliste

**Ergebnis:**
- **Artworks:** 58 Artwork-Bilder (Classic, Allstars inkl. Holo, U1L) und die 2 Tag-Team-Commons bekommen ein Overlay. Jede Karte hat eigene Felder (`frontend/src/artworkLayouts.ts`, aus den Bildern vermessen; Witzkarten mit doppelten Eigenschaften: je Eigenschaft das erste Feld).
- **Dev-Panel „Spiele“:** laufende Spiele mit User-IDs, Verbindung, Zuschauern, Laufzeit; abbrechen, Remis, Sieg 1/2. Aktualisiert alle 10 s.
- **Dev-Panel „Spieler“:** alle, die die Arena benutzt haben – ID, Name, zuletzt gesehen/online/im Spiel, letztes Spiel (Anzahl), Markierung, Dunkle Materie; Suche, Filter, sortierbar; Sprung zu Shop/Integrität. Neue Tabelle `players` in `players.sqlite` (beim Verbinden/Trennen), ältere Konten aus der Integritätsprüfung.
- Neues Recht „games“ (Laufende Spiele & Spielerliste).
- Tests: Unit (Spielerliste), Vitest (Artwork-Layouts), E2E (Spiel in der Liste sehen und beenden).

---

## Dev-Panel: kürzere Beschreibungen, Shop-Artikel leichter anlegen

**Ergebnis:**
- Beschreibungen aller Reiter auf ein, zwei Sätze gekürzt.
- Shop: „Neuer Artikel“ oben neben den Kategorien; neue Zeile erscheint oben, ID wird aus dem Namen gebildet, zuletzt hochgeladenes Bild ist vorgewählt.
- Assets: bei Bildern „→ Rückseite“ / „→ Hintergrund“ – öffnet den Shop mit dem Bild vorgewählt.
- E2E-Stack mit `ASSETS_DIR`; neuer E2E-Test (hochladen, über Assets und über „Neuer Artikel“ anlegen).

---

## Shop mit Kategorien (Rückseiten, Hintergründe), Dev-Panel gruppiert, Rapidfire-Sound

**Ergebnis:**
- **Shop statt Kartenrückseiten:** Ein Katalog für alle Artikel, neues Feld `kind` (`card_back` | `background`; alte Einträge ohne Feld = Rückseite, Besitz bleibt). Freischaltung, Dunkle Materie und Meilensteine wie bisher.
- **Hintergründe:** gelten nur für den Spieler selbst und nur außerhalb von Spielen (Lobby, Deck-Editor); im Spiel bleibt der Hintergrund aus „Assets“. Nicht als „Standard“ möglich, Abdunkeln je Artikel (0–90 %). Gewählt im Shop (`set_background`), gespeichert in neuer Tabelle `equipped`; `session` und `card_backs` liefern den gewählten Hintergrund.
- **Frontend:** Shop-Dialog mit Kategorien (Kartenrückseiten | Hintergründe), Hintergrund verwenden / Standard verwenden. Lobby-Knopf heißt „Shop & Dunkle Materie“.
- **Dev-Panel:** Reiter „Shop“ mit Kategorien; Navigation in „Administration“ (Tickets, Integrität, Shop, Konten) und „Entwicklung“ geteilt. Tickets/Integrität laden ihre Zahl alle 30 s nach und leuchten bei Neuem auf; Zahl auch im Tab-Titel.
- **Sound:** eigener Platz „Rapidfire“ (vorher stumm), Ersatz `explosion.mp3`.
- Tests: Unit (Hintergründe kaufen/wählen, keine Rückseite, Ausblenden), Vitest (Store), E2E (Hintergrund kaufen und verwenden, Dev-Panel-Kategorien).

| Datei | Änderung |
|---|---|
| `backend/src/cardbacks.rs` | `ItemKind`, `dim`, `EquippedBackground`, `background`/`set_background`, Standard-Pflicht nur für Rückseiten |
| `backend/src/net/protocol.rs`, `net/ws.rs` | `set_background`, `background` in `session`/`card_backs` |
| `backend/src/dev.rs`, `accounts.rs` | Protokolltexte je Art, Hintergrund in der Spieleransicht, Recht heißt „Shop & Dunkle Materie“ |
| `backend/src/dev_panel/*` | Nav-Gruppen, Zahlen nachladen/hervorheben, Shop-Kategorien |
| `backend/src/assets.rs`, `frontend/src/utils/audio.ts`, `stores/game.ts` | Soundplatz Rapidfire |
| `frontend/src/components/CardBackShop.vue`, `stores/cardbacks.ts`, `App.vue`, `services/connection.ts`, `i18n/*` | Kategorien, Hintergrund wählen und anzeigen |

---

## Decks auf dem eigenen Server statt bei pr0data

**Ergebnis:**
- **Decks liegen jetzt in `DATA_DIR/decks.sqlite`** (Besitzer, Name, Exemplar-IDs in Reihenfolge, Zeitstempel). Deck-Editor, Lobby, Spielstart, Kartenrückseite je Deck und KI benutzen nur noch diese DB.
- **Einmalige Übernahme:** Beim ersten Login eines Spielers werden seine alten Decks von pr0data übernommen (`getuserdecks` + `getdeckcards`), **mit derselben Deck-ID** – gewählte Kartenrückseiten je Deck bleiben erhalten. Klappt das nicht, wird es beim nächsten Login erneut versucht; danach nie wieder (gelöschte Decks kommen nicht zurück).
- **Spielen aus der Sammlung:** Die Karten eines Decks werden beim Spielstart aus der aktuellen Sammlung (`getusercards`, mit Werten) aufgelöst. Fehlt ein Exemplar (abgegeben, getauscht), meldet die Lobby „{n} Karte(n) aus deinem Deck sind nicht mehr in deiner Sammlung“ und das Deck kann nicht anmelden, bis es angepasst ist.
- **KI-Deck:** erfolgreiche Decks aus der Historie (eigene DB) → sonst ein zufälliges Deck eines anderen Spielers → sonst ein „Zufallsdeck“ der Arena aus bekannten Karten (wenn noch niemand sonst ein Deck hat). `getrandomdeck` wird nicht mehr gebraucht.
- **pr0data nur noch:** JWT und Sammlung; optional Einstellungen, einmalig alte Historie und alte Decks. Genaue Liste: `PLAN.md` Abschnitt 4.1a.
- devapi bleibt unverändert (liefert weiter die Startdecks zum Übernehmen); `saveuserdeck`/`deletedeck`/`getrandomdeck` ruft die Arena nicht mehr auf.
- Tests: Unit (Deck-DB: Besitz, Übernahme mit ID-Kollision, Zufallsdeck, Neustart; Auflösen aus der Sammlung), WS (Übernahme genau einmal, fehlende Karten, KI mit fremdem Deck bzw. Zufallsdeck; Fake-pr0data ohne Deck-Endpunkte).

| Datei | Änderung |
|---|---|
| `backend/src/deck_store.rs` | **Neu:** Deck-DB mit Übernahme. |
| `backend/src/decks.rs` | Laden/Speichern/Löschen über die Deck-DB, `resolve` (Deck aus der Sammlung). |
| `backend/src/hub.rs` | `user_decks` (mit Übernahme), Spielstart und KI-Deck aus der eigenen DB, Zufallsdeck-Rückfall. |
| `backend/src/data.rs` | `DataSource` nur noch Sammlung, Einstellungen, Übernahmen (`legacy_*`); `OwnedCard::to_template`. |
| `backend/src/cards.rs` | `random_templates` (Rückfall-Deck der KI). |
| `backend/src/net/ws.rs` | Decks aus der eigenen DB. |
| `backend/tests/ws.rs` | Fake-pr0data ohne Deck-Endpunkte, neue Tests. |
| `frontend/src/i18n/{de,en}.ts` | Text für `deck_cards_missing`. |
| `PLAN.md`, `deploy/README.md` | Was pr0data liefern muss; Sicherung von `decks.sqlite`. |

---

## Markierte Konten: Gegner bekommen alles normal · Münzen heißen jetzt „Dunkle Materie“

**Ergebnis:**
- **Spiele gegen markierte Konten zählen für den Unmarkierten:** Dunkle Materie, Meilensteine, Siege in der Bestenliste und Platz 1. Das markierte Konto selbst bekommt nichts und steht nicht in der Bestenliste; seine Decks spielt die KI nicht. Bei Mehrfach-Accounts markiert der Admin beide Konten. (Vorher zählte ein Spiel mit einem markierten Konto für niemanden.)
- **Währung umbenannt:** „Arena-Münzen“ → **„Dunkle Materie“** (englisch „dark matter“), Symbol 🌑 – in Lobby, Shop, Hinweisen, Fehlermeldungen und im Dev-Panel (inkl. Recht „Kartenrückseiten & Dunkle Materie“). Im Code und in der Datenbank heißt sie weiter `coins`, gespeicherte Stände bleiben.
- Tests: WS-Test „Spiel gegen markiertes Konto belohnt nur den Unmarkierten“, Bestenlisten-Test angepasst, SQL-Platz-1-Test angepasst.

| Datei | Änderung |
|---|---|
| `backend/src/hub.rs`, `results.rs`, `net/ws.rs` | `leaderboard()` statt `counting()`, Belohnung auch im PvP gegen Markierte, Platz 1 ohne Markierte. |
| `backend/src/integrity.rs`, `dev_panel/*`, `dev.rs`, `accounts.rs`, `cardbacks.rs` | Texte. |
| `frontend/src/i18n/{de,en}.ts`, `components/CardBackShop.vue`, `views/LobbyView.vue` | Dunkle Materie, 🌑. |
| `backend/tests/ws.rs`, `frontend/e2e/arena.spec.ts` | Tests. |
| `PLAN.md`, `deploy/README.md` | Texte. |

---

## Fehler behoben: Dev-Panel speicherte Einstellungen nicht mehr

**Ergebnis:** Beim Entfernen des Buttons „pr0data neu laden“ waren versehentlich auch die Klick-Handler für „Speichern“ und „Verwerfen“ im Reiter „Einstellungen“ mit entfernt worden – die Buttons taten nichts. Wiederhergestellt. Neuer Ende-zu-Ende-Test: Wert im Dev-Panel ändern, speichern, gespeicherten Wert prüfen.

| Datei | Änderung |
|---|---|
| `backend/src/dev_panel/panel.js` | Handler für Speichern/Verwerfen wieder da. |
| `frontend/e2e/arena.spec.ts` | Test „Dev-Panel: Einstellung ändern und speichern“. |

---

## Review-Funde behoben; von pr0data nur noch die Sammlung

**Ergebnis:**
- **pr0data liefert nur noch die Kartensammlung** (`getusercards`, gemeinsamer Schlüssel + User-ID); Name, ID und Profilbild kommen im Login-Token. Entfernt: Spieleinstellungen von pr0data (samt regelmäßigem Neuladen und Button „pr0data neu laden“ im Dev-Panel), einmalige Übernahme der alten Historie und der alten Decks. Einstellungen = `settings.toml` + Dev-Panel.
- **Öffentliche Kartenlayouts** (`/live/card-layouts.json`) ohne Admin-Namen und Zeitstempel; im Dev-Panel weiter sichtbar.
- **Datenbankfehler** bei Decks: Spieler bekommen nur einen Fehlercode („Deck laden fehlgeschlagen“), der echte Fehler steht im Server-Log (für Admins). Vorher hieß es fälschlich „Dieses Deck gehört dir nicht“.
- **Meilensteine sofort:** Ändert ein Admin den Katalog (z.B. 25 → 10 Spiele), werden alle Spieler, die gerade **nicht** spielen, sofort neu geprüft und benachrichtigt; wer spielt, bekommt es nach dem Spiel.
- **Platz 1 nach jedem Spiel** per SQL über die Ergebnis-Spalten statt alle Ergebnisse zu lesen (nur bei Gleichstand an der Spitze die volle Bestenliste).
- **Meldungen:** Hinweis an den Spieler nur, wenn sich Status oder Antwort ändern – nicht bei der internen Notiz.
- **Sammlung kurz zwischengespeichert** (30 s): Deck prüfen und Spiel starten laden sie nicht mehr doppelt von pr0data; Deck-Editor und Speichern laden immer frisch.
- **Kartenlayouts:** höchstens 4 `*` je Muster (jedes Spiel prüft die Muster bei jeder Karte).
- **„lädt…“ hängt nicht mehr:** „Meine Meldungen“ zeigt bei Fehlern „Erneut versuchen“; nach einer Neuverbindung fragen offene Dialoge (Meldungen, Kartenrückseiten) ihre Daten neu an.
- Tests angepasst/neu: Platz 1 per SQL, Meilenstein-Neuprüfung, Ticket-Hinweis nur bei Änderung, Layout-Muster, öffentliches Layout-JSON.

| Datei | Änderung |
|---|---|
| `backend/src/data.rs`, `api/types.rs`, `settings.rs`, `main.rs`, `config.rs`, `results.rs`, `deck_store.rs` | pr0data-Teile außer der Sammlung entfernt. |
| `backend/src/hub.rs` | Sammlungs-Cache, `top_player()` per SQL, `reevaluate_milestones()`, Fehlerbehandlung Deck-DB. |
| `backend/src/{dev,lib,card_layouts,tickets,cardbacks,decks}.rs`, `net/ws.rs` | siehe oben. |
| `backend/src/dev_panel/{index.html,panel.js}` | „pr0data neu laden“ entfernt, Hinweis `*`. |
| `frontend/src/{services/connection.ts,stores/report.ts,components/ReportDialog.vue,i18n/*}` | Neu anfragen, „Erneut versuchen“. |
| `PLAN.md`, `deploy/README.md`, `backend/settings.toml` | pr0data nur noch Sammlung. |

---

## Klick-Werkzeug für Wertfelder (Dev-Panel „Kartenlayouts“)

**Ergebnis:**
- **Neuer Reiter „Kartenlayouts“** (Recht „Einstellungen“): Bild-URL eingeben (bekannte Kartenbilder als Vorschlag), Eigenschaft wählen, Feld um die aufgedruckte Zahl ziehen – springt zur nächsten. Helfer „Gleiche Größe“ und „Ausrichten“, Vorschau mit Testwerten, Schriftgröße wird aus der Feldhöhe vorgeschlagen.
- **Muster** mit `*` bestimmt, für welche Bilder das Layout gilt: einzelnes Bild (`*/artworks/fullart-41.PNG`) oder ganze Vorlage (`*/promo/*_common.png`); Anzeige, ob es auf das geladene Bild passt.
- Gespeichert in `DATA_DIR/card_layouts.json`, öffentlich unter `/live/card-layouts.json`. Das Spiel lädt sie beim Öffnen der Lobby und prüft sie **vor** den eingebauten Vorlagen (genauere Muster zuerst) – neue Sets/Promos ohne Code-Update.
- Im Protokoll (Bereich „Kartenlayouts“) und in Export/Import des Dev-Panels.
- Vite-Entwicklungsserver leitet `/live` ans Backend weiter (Patchnotes/Layouts/Assets auch lokal).
- Tests: Unit (Prüfung, Speichern/Neustart), WS (API, Rechte, Live-JSON, Export), Vitest (Muster, Vorrang), Ende-zu-Ende (Felder mit der Maus aufziehen, speichern, Live-JSON).

| Datei | Änderung |
|---|---|
| `backend/src/card_layouts.rs` | **Neu:** Layouts mit Prüfung, JSON-Datei. |
| `backend/src/{lib,hub,dev}.rs` | `/live/card-layouts.json`, `/dev/api/card-layouts…`, Export/Import. |
| `backend/src/dev_panel/{index.html,panel.js,panel.css}` | Reiter „Kartenlayouts“. |
| `frontend/src/cardLayouts.ts`, `views/LobbyView.vue`, `vite.config.ts` | Server-Layouts laden und vorziehen, `/live`-Proxy. |
| Tests | `backend/tests/ws.rs`, `frontend/src/__tests__/cardLayouts.spec.ts`, `frontend/e2e/arena.spec.ts`. |

---

## Wertfelder für alle normalen Editionen vermessen

**Ergebnis:**
- Aus den Kartenbildern vermessen (Skript findet die aufgedruckten Ziffern, je Vorlage mehrere Karten verglichen – pixelgenau gleich; Holo/Animiert wie das PNG): **Classic Rainbow, Classic Semi-Rare, U1L Rainbow, U1L Semi-Rare, U6 Gold**. Damit überdeckt das Overlay die aufgedruckten Werte jetzt auf allen normalen Editionen aller Sets; offen sind nur Artworks (eigene Anordnung je Karte → Klick-Werkzeug folgt).
- Classic `_Folie19` (Sir Cumalot) nutzt jetzt auch das Classic-Layout.
- U6 Gold ist die U6-Vorlage in doppelter Auflösung → dieselben Felder, eigene Text-/Rückfallfarbe.
- Overlay auch bei „Beste Karte“ im Ergebnis.
- Per Vorschau geprüft: Original und Overlay nebeneinander, Ziffern decken sich.

| Datei | Änderung |
|---|---|
| `frontend/src/cardLayouts.ts` | 5 neue Vorlagen, `_Folie19`. |
| `frontend/src/components/ResultOverlay.vue` | Overlay bei „Beste Karte“. |
| `PLAN.md` | Stand Kartenwerte, Entscheidungen (Klick-Werkzeug, Schrift bleibt). |

---

## Schummel-KI als Testmodus, Testfall-Liste

**Ergebnis:**
- **Dev-Panel → Einstellungen → Allgemein → „KI schummelt“** (Standard: aus, gilt für neue Spiele): Die KI sieht die Hand des Gegners und die nächsten 3 Karten beider Decks. Sie greift dann mit der schwächsten Karte an, die sicher gewinnt (starke Karten hebt sie auf), und wählt in Supertrumpf die Eigenschaft mit dem größten Vorsprung. Nur echte KI-Plätze schummeln – der Autoplay bei verpasstem Zug nie.
- **Simulation** (je 10.000 Partien, gleiche Decks aus echten Karten, Schummler abwechselnd auf beiden Plätzen): Die Schummel-KI gewinnt gegen die normale KI in Classic 78,6 %, in Supertrumpf 94,2 %, in Adventure 98,5 % der entschiedenen Spiele (fair: ~50 %). Die Deckkarten nutzt sie bisher kaum; der Vorteil kommt fast ganz aus der bekannten Gegnerhand.
- **`TESTFAELLE.md`:** Checkliste für manuelle Tests (Verbindung, Lobby, Spiel, Zuschauen, Deck-Editor, Kartenrückseiten, Meldungen, Dev-Panel, Handy, KI).
- `PLAN.md`: E4 (Zoomfaktor) passt so.

| Datei | Änderung |
|---|---|
| `backend/src/bots.rs` | `cheat_view`, Schummel-Strategie, Test (gültige Züge) und Bericht `cheat_report` mit echten Karten. |
| `backend/src/engine/game.rs`, `modes/*.rs` | `Game::peek_deck` (nur für die Test-KI). |
| `backend/src/settings.rs`, `dev.rs`, `settings.toml` | Einstellung `bots.cheat`. |
| `backend/src/game/actor.rs`, `hub.rs` | KI-Plätze bekommen bei `bots.cheat` die Schummel-Sicht. |
| `TESTFAELLE.md` | **Neu.** |

---

## CI repariert: Clippy 1.99

**Ergebnis:** Die CI nutzt das neueste stabile Rust (1.99); dessen Clippy meldet `double_must_use` in Code, den das Makro `async_trait` erzeugt (`backend/src/data.rs`). `async-trait` 0.1.89 → 0.1.92 behebt das. Lokal mit 1.99 geprüft: fmt, clippy, alle Tests grün.

| Datei | Änderung |
|---|---|
| `backend/Cargo.lock` | `async-trait` 0.1.92 (zieht `syn` 3 nach). |

---

## Kartenrückseite pro Deck, Shop mit Reitern, neue Namen · Meldungen für Spieler · Zurück-Taste

**Ergebnis:**
- **Kartenrückseite pro Deck:** gewählt wird im Deck-Editor (Abschnitt „Kartenrückseite“, nur besessene Rückseiten, „Mehr freischalten“ öffnet den Shop). In der Lobby steht neben der Deckwahl eine kleine Vorschau; Klick öffnet das Deck im Editor. Im Spiel zeigt jeder Spieler die Rückseite des Decks, mit dem er spielt. Ohne Wahl für ein Deck gilt die frühere Konto-Wahl, sonst die Standard-Rückseite.
- **Shop-Dialog mit Reitern** „Shop“ (nur Kaufbares) und „Erspielbar“ (Meilensteine und Aktionen, mit Fortschritt). Besessene zeigen „✓ im Besitz“. Kaufen-Buttons stehen unten bündig, auch bei zweizeiligen Namen.
- **Neue Namen:** Erstausgabe, Sternenblatt, Gasriese, Nebelkorsar, Käpt'n pr0, Root-Zugriff, Hintertür, Darknet, Ereignishorizont. Bestehende Server übernehmen sie beim Start automatisch – außer der Name wurde im Dev-Panel schon geändert.
- **Meldungen für Spieler:** „Problem melden“ hat den Reiter „Meine Meldungen“ mit Status (Offen / In Arbeit / Erledigt) und der Antwort des Admins. Im Dev-Panel hat jedes Ticket ein neues Feld „Antwort an den Spieler / Grund fürs Schließen“ (die interne Notiz bleibt intern). Beim Speichern bekommt ein angemeldeter Spieler einen Hinweis „Deine Meldung #… wurde bearbeitet“.
- **Zurück-Taste (Handy/Browser):** schließt Einstellungen, „Problem melden“, Kartenrückseiten, Historie, Bestenliste und Patchnotes; im Deck-Editor zuerst die groß geöffnete Karte, dann zurück zur Lobby (mit Rückfrage bei ungespeicherten Änderungen).
- Dev-Panel, Spieleransicht der Kartenrückseiten: Rückseite je Deck.
- Tests: Unit (Rückseite je Deck mit Rückfall, Umbenennung, Meldungen je Spieler, Migration der Ticket-DB), WS (Deck-Wahl inkl. fremdem Deck, Antwort an den Spieler + Hinweis), Vitest (Store), Ende-zu-Ende (Kauf → Deck-Editor-Wahl → Lobby-Vorschau; Zurück-Taste am Handy; Ticket mit Antwort).

| Datei | Änderung |
|---|---|
| `backend/src/cardbacks.rs` | Tabelle `deck_backs`, `set_deck_back`, `for_deck`, `deck_backs`; neue Namen + Umbenennung; `selected` aus `CardBackView` entfernt. |
| `backend/src/tickets.rs` | Spalte `reply` (mit Migration), `PlayerTicket`, `by_user`; `update` mit Antwort. |
| `backend/src/net/{protocol,ws}.rs`, `hub.rs`, `dev.rs` | `set_deck_card_back` (statt `select_card_back`), `card_backs` mit `deck_backs`/`default_back`; `get_my_reports` → `my_reports`; Hinweis `report_updated`. |
| `backend/src/dev_panel/panel.js` | Antwortfeld im Ticket, Rückseite je Deck in der Spieleransicht. |
| `frontend/src/stores/cardbacks.ts`, `components/CardBackShop.vue` | Deck-Wahl, Reiter. |
| `frontend/src/views/{DeckEditorView,LobbyView}.vue` | Auswahl im Editor, Vorschau in der Lobby, Zurück-Taste. |
| `frontend/src/components/{ReportDialog,SettingsDialog}.vue`, `stores/report.ts` | „Meine Meldungen“, Zurück-Taste. |
| `frontend/src/utils/backButton.ts` | **Neu:** Zurück-Taste über Verlaufseinträge. |
| `frontend/src/i18n/{de,en}.ts`, `src/generated/*` | Texte, Typen. |
| Tests | `backend/tests/ws.rs`, `frontend/e2e/arena.spec.ts`, `src/stores/__tests__/cardbacks.spec.ts`. |

---

## Formatierung mit rustfmt, in der CI geprüft

**Ergebnis:**
- `rustfmt.toml` in der Repo-Wurzel (gilt für `backend/` und `devapi/`): `max_width = 140`, `use_small_heuristics = "Max"`. Von den getesteten Stilen ändert der am wenigsten (Standard 100 hätte ~6.200 Zeilen im Backend umgebrochen, dieser ~870) und passt zum bisherigen Code.
- Backend und devapi einmal komplett formatiert (nur Formatierung, kein Verhalten geändert).
- CI: neuer Schritt „Formatierung“ (`cargo fmt --check`) in den Jobs Backend und devapi.
- `PLAN.md`: Antworten zu E2 (Bambi absichtlich 0, Kreischfluch 1; vretippt: zweite Fassung mit anderen Werten, klärt die pr0data-API), E3 (Signed sind Unikate je Spieler, Promos gehören zu einer Karte/einem Set, kommen aus der pr0data-API), Punktesystem = Arena-Münzen; L5/L7/L8 testet der User später.

| Datei | Änderung |
|---|---|
| `rustfmt.toml` | **Neu.** |
| `backend/**/*.rs`, `devapi/src/*.rs` | Formatiert. |
| `.github/workflows/ci.yml` | `cargo fmt --check`. |
| `PLAN.md` | Offene Punkte aktualisiert. |

---

## Balance: Startvorteil ausgeglichen, Adventure-Aufholmechanik stärker

**Ergebnis:**
- **Wer nicht anfängt, hat eine Handkarte mehr** (das ganze Spiel), in Classic und Adventure. Simulation mit je 20.000 Partien: Der Startspieler gewinnt nicht mehr 63 %, sondern 53 % (Classic) bzw. 51 % (Adventure). Das stärkere Deck gewinnt so oft wie vorher.
- **Adventure: +2 statt +1 Energie pro kassiertem Punkt.** Wende nach 0:2 von 4,7 % auf ~19 % (ohne Extra-Karte) bzw. 14 % (mit), nach 0:1 von 28 % auf 39 %. Partien dauern ~1,4 Runden länger.
- Getestet und verworfen: Extra-Start-Energie für den zweiten Spieler (+1 wirkt nicht wegen des Limits 3, +2 kippt auf 32 %), Start mit 0 Energie zusammen mit der Extra-Karte (45,8 %, zu viel).
- **Dev-Panel → Einstellungen:** neue Felder „2. Spieler: Handkarten mehr“ (Classic, Adventure) und „2. Spieler: Start-Energie mehr“ (Adventure). Auch in `settings.toml`.
- **Handy:** Die eigene Hand passt mit 4 Karten in eine Reihe (vorher brach die 4. Karte um und schob die Spielerleiste aus dem Bild). Die Kartenbreite richtet sich jetzt nach der Anzahl.
- Neue Simulationsberichte: `energy_report`, `second_player_report` (`BALANCE_N=20000 cargo test --release --lib <name> -- --ignored --nocapture`), mit Wende nach 0:1, stärkerem Deck und Rundenzahl.
- Tests: Extra-Karte (Classic, Adventure) und Extra-Energie je Startspieler, Energie +2 bis zum Limit.

| Datei | Änderung |
|---|---|
| `backend/src/modes/classic.rs` | `second_player_extra_cards` (Standard 1). Test. |
| `backend/src/modes/chaos.rs` | `second_player_extra_cards` (1), `second_player_energy` (0), `energy_per_point_conceded` 1 → 2. Tests, Simulationsberichte. |
| `backend/src/dev.rs`, `backend/settings.toml` | Felder im Dev-Panel, Fallback-Werte. |
| `frontend/src/views/GameView.vue` | Handy: Handkarten-Breite nach Anzahl, eine Reihe. |
| `PLAN.md` | Entscheidung E1 mit Messwerten. |

---

## Plan aufgeräumt

**Ergebnis:** `PLAN.md` Abschnitt 4 zeigt nur noch Offenes (CI, Frontend-Tests, ts-rs, Images per Digest, Fokusfalle, Tastenkürzel, Rundentimer, Multi-Account-Erkennung, Verbindungslimits waren erledigt, standen aber noch drin). Neu aufgenommen: Startwerte der Münzen (E5), Handy-Test (L7), hochaufgelöste Kartenrückseiten (L8), `cargo fmt`, Punktesystem. Phasentabelle und Entscheidungen auf den aktuellen Stand gebracht. In `AUDIT.md` zwei veraltete Hinweise korrigiert.

| Datei | Änderung |
|---|---|
| `PLAN.md` | Stand 2026-10-15, Abschnitt 4 neu. |
| `AUDIT.md` | CSS-Hinweis und Tastenkürzel aktualisiert. |

---

## Kartenrückseiten, Arena-Münzen und Meilensteine

**Ergebnis:**
- **Spieler:** Neuer Button „🪙 <Münzen>“ in der Lobby öffnet „Kartenrückseiten“:
  - alle Rückseiten mit Besitz, gewählter Rückseite, Bedingung („25 Spiele“, „10 Siege in Adventure“, „Einmal Platz 1 der Bestenliste“) und Fortschrittsbalken;
  - Shop-Rückseiten mit Preis kaufen (mit Rückfrage);
  - eigene Rückseite wählen (gilt ab dem nächsten Spiel).
  - Nach einem Spiel: Hinweis „+15 Arena-Münzen“ und „Neue Kartenrückseite: …“.
- **Im Spiel:** Verdeckte Karten zeigen die gewählte Rückseite des jeweiligen Spielers (Gegner und Zuschauer sehen sie). KI und Fehlerfall: Standard-Rückseite; lädt das Bild nicht, bleibt die bisherige gezeichnete Rückseite.
- **Münzen** (Regeln im Dev-Panel; Standard: 5 pro Spiel, +10 pro Sieg, ab 3 Runden, Tageslimit 300, auch gegen die KI).
  - Keine Münzen und kein Meilenstein-Fortschritt:
    - für markierte Konten;
    - für PvP gegen ein markiertes Konto (auch der Gegner bekommt nichts);
    - für Spiele, die vor der Mindest-Rundenzahl enden;
    - für abgebrochene Spiele.
  - Unentschieden zählen als Spiel.
- **Meilensteine:** Spiele, Siege (je optional pro Modus und/oder nur PvP), längste Siegesserie, einmal Platz 1 der Bestenliste (Bestenliste ohne markierte Konten, wie in der Lobby). Geprüft nach jedem Spiel.
- **Dev-Panel, neuer Reiter „Kartenrückseiten“** (neues Recht „Kartenrückseiten & Münzen“):
  - Münzregeln bearbeiten;
  - Katalog: Name, Bild (eingebaut oder im Reiter „Assets“ hochgeladen), Freischaltung (Standard / Shop mit Preis / Meilenstein / von Hand), aktiv, Reihenfolge; Rückseiten anlegen und löschen. Es bleibt immer eine aktive Standard-Rückseite.
  - Spieler per User-ID: Münzen, Besitz, Zähler, Münzbuch. Rückseiten vergeben oder wegnehmen, Münzen buchen (mit Grund).
  - Alle Änderungen stehen im Protokoll (Bereich „Kartenrückseiten“).
- **Eingebauter Katalog** (beim ersten Start übernommen, danach nur im Dev-Panel geändert):

  | Rückseite | Freischaltung |
  |---|---|
  | pr0game TCG (`standard`) | Standard |
  | Sternenfächer (`classic`) | 10 Siege |
  | Jupiter | 25 Spiele |
  | Nebula Corsairs | 10 Siege in Adventure (Modus `chaos`) |
  | Adventure (`pirate_adventure`) | 25 Spiele in Adventure |
  | Leiterbahn (`circuit_orange`) | Shop, 300 Münzen |
  | Schlüsselloch Silber / Dunkel | Shop, je 500 Münzen |
  | Schwarzes Loch | einmal Platz 1 der Bestenliste |

- Daten: `DATA_DIR/cardbacks.sqlite` (Katalog, Münzregeln, Besitz, Auswahl, Münzstand, Münzbuch, Zähler).
- Protokoll: `get_card_backs`, `buy_card_back`, `select_card_back` → `card_backs`; nach dem Spiel `rewards`. `session.coins` und `PlayerInfo.card_back` sind neu.
- **Tests:**
  - 8 Unit-Tests (Kauf/Auswahl, Tageslimit, Meilenstein mit Fortschritt, Serie und Platz 1, Katalogregeln, Neustart);
  - 3 WS-Tests (Shop + Gegner sieht Rückseite, Münzen nach Spielende / keine bei früher Aufgabe, Dev-Panel-API);
  - Vitest für den Store;
  - Ende-zu-Ende-Test: Münzen buchen, kaufen, wählen, Dev-Panel.

| Datei | Änderung |
|---|---|
| `backend/src/cardbacks.rs` | **Neu:** Katalog, Münzen, Besitz, Auswahl, Zähler, Meilensteine. |
| `backend/src/hub.rs` | `cardbacks`, `reward_game()` nach Spielende, `send_to()`, Rückseite beim Spielstart. |
| `backend/src/game/actor.rs`, `game/result.rs` | `Participant::Human.card_back`; Belohnung beim Schließen (eigener Thread). |
| `backend/src/net/protocol.rs`, `net/ws.rs` | Neue Nachrichten, Münzen in `session`. |
| `backend/src/dev.rs`, `accounts.rs` | API `/dev/api/cardbacks/…`, Recht „cardbacks“. |
| `backend/src/dev_panel/{index.html,panel.js,panel.css}` | Reiter „Kartenrückseiten“. |
| `backend/tests/ws.rs` | Tests. |
| `frontend/src/stores/cardbacks.ts`, `components/CardBackShop.vue` | **Neu:** Store und Dialog. |
| `frontend/src/components/CardBack.vue` | Zeigt das Bild der Rückseite. |
| `frontend/src/views/{LobbyView,GameView}.vue`, `App.vue`, `services/connection.ts`, `protocol.ts` | Einbindung. |
| `frontend/src/i18n/{de,en}.ts` | Texte. |
| `frontend/src/generated/*` | Neue Typen (ts-rs). |
| `frontend/e2e/arena.spec.ts`, `src/stores/__tests__/cardbacks.spec.ts` | Tests. |
| `deploy/README.md`, `frontend/public/cardbacks/README.md` | Doku. |

---

## Dev-Panel: Reiter „Integrität“; lokale Entwicklung ohne IP-Fehlalarme

**Ergebnis:**
- **Neuer Reiter „Integrität“** (Recht „Integrität“); die Zahl offener Fälle steht im Reiter.
  - Verdachtsfälle mit Filter (offen / bestätigt / harmlos / alle). Pro Fall: beide Konten mit einem Klick markieren (Grund vorausgefüllt, änderbar) und als „Bestätigt“, „Harmlos“ oder „Wieder öffnen“ einordnen.
  - „Konto prüfen“: per User-ID die verknüpften Konten anzeigen (gleiche IP/Gerät) und das Konto direkt markieren.
  - Liste der markierten Konten mit „Markierung entfernen“ (mit Rückfrage). Markieren und Entfernen stehen im Protokoll (Bereich „Integrität“).
- **Fehler behoben:** Ohne Proxy-Header (lokal mit Vite, Loopback) zählte `127.0.0.1` als IP aller Spieler. Dadurch sah jeder Zuschauer keine Hände, und jedes PvP-Spiel galt als verdächtig. Jetzt wird lokal keine IP gespeichert; in Produktion setzt nginx den Header. Unit-Test dazu.
- **Ende-zu-Ende-Test:** zwei Konten auf demselben Gerät spielen PvP, einer gibt sofort auf. Ein Admin nur mit Recht „Integrität“ sieht beide Fälle, markiert Testspieler2 und entfernt die Markierung wieder.

| Datei | Änderung |
|---|---|
| `backend/src/dev_panel/{index.html,panel.js}` | Reiter „Integrität“, Bereich im Protokoll-Filter. |
| `backend/src/net/ws.rs` | `client_ip`: lokal ohne Proxy-Header keine IP. Test. |
| `frontend/e2e/arena.spec.ts` | Ende-zu-Ende-Test „Integrität“. |
| `deploy/README.md` | Abschnitt Integrität. |

---

## Integrität: Verdachtsfälle und markierte Konten (Backend + API)

**Ergebnis:**
- **Signale:** Bei jeder Anmeldung werden IP und Geräte-ID (Zufallswert im Browser) gespeichert, nur als HMAC (Schlüssel aus dem JWT-Secret, nicht in der DB). Löschung nach 30 Tagen. Datei: `DATA_DIR/integrity.sqlite`.
- **Automatische Verdachtsfälle** (nichts wird automatisch bestraft):
  - PvP über dieselbe IP oder dasselbe Gerät;
  - Zuschauer teilt IP oder Gerät mit einem Spieler – dieser Zuschauer sieht dann keine Hände;
  - PvP vor Runde 3 durch Aufgabe oder Trennung beendet;
  - dasselbe Paar 5+ Mal in 24 h.
- **Markierte Konten** (von Hand):
  - sehen als Zuschauer keine Hände;
  - Spiele mit ihnen zählen nicht für Bestenliste und KI-Deckwahl, auch nicht der Sieg des Hauptaccounts gegen den markierten Zweitaccount;
  - `hub.integrity.is_flagged()` steht fürs spätere Punktesystem bereit.
- **Dev-Panel-API** (neues Recht „Integrität“):
  - `GET /dev/api/integrity`
  - `PUT /dev/api/integrity/suspicions/:id`
  - `POST`/`DELETE /dev/api/integrity/flags`
  - `GET /dev/api/integrity/links/:user_id`
  - Markieren und Entfernen landen im Protokoll.
- Der Reiter „Integrität“ im Dev-Panel kam im nächsten Schritt dazu.
- Tests: 4 Unit-Tests, 4 WS-Tests (Zweitaccount schaut zu, gleiches Gerät + frühe Aufgabe, markiertes Konto, Dev-Panel-API).

| Datei | Änderung |
|---|---|
| `backend/src/integrity.rs` | **Neu:** Spuren, Markierungen, Verdachtsfälle. |
| `backend/src/hub.rs`, `game/actor.rs`, `results.rs` | Prüfungen bei Spielstart, Zuschauen und Spielende; blinde Zuschauer; `counting()`. |
| `backend/src/net/ws.rs`, `protocol.rs`, `main.rs` | Client-IP, Geräte-ID, Schlüssel, tägliches Aufräumen. |
| `backend/src/dev.rs`, `accounts.rs` | API und Recht „integrity“. |
| `frontend/src/services/connection.ts`, `src/generated/*` | Geräte-ID beim Anmelden. |
| `backend/tests/ws.rs` | Tests. |

---

## Problem melden: Tickets für Spieler, Warteschlange im Dev-Panel

**Ergebnis:**
- **Spieler:**
  - Neuer Button „⚑ Problem melden“ in Lobby und Spiel. Der Dialog bietet die Arten Fehler, Spieler melden (mit Spielername; im Spiel ist der Gegner vorausgefüllt) und Sonstiges.
  - Der Text braucht 10–2000 Zeichen; als Bestätigung kommt „Danke! Deine Meldung #N ist eingegangen.“
  - Spieler, Zeitpunkt und laufendes Spiel trägt der **Server** ein, der Client kann sie nicht vorgeben.
  - Höchstens 5 Meldungen pro Spieler und Stunde.
- **Dev-Panel:**
  - Neuer Reiter „Tickets“ mit neuem Recht „Tickets“; die Zahl offener Tickets steht im Reiter.
  - Filter nach Status (Offen / In Arbeit / Erledigt / Alle) und Art.
  - Pro Ticket: Status und interne Notiz, gespeichert mit Admin-Name und Zeit.
- Speicher: `DATA_DIR/tickets.sqlite`.
- Allgemein: Textfelder (`textarea`) haben jetzt denselben Stil wie Eingabefelder.
- **Tests:**
  - 3 Unit-Tests (Speichern/Filtern/Ändern, Stundenlimit, Prüfung von Text und Name).
  - 2 WS-Tests (Melden mit Grenzen; Dev-Panel-API mit und ohne Recht).
  - Ende-zu-Ende: Spieler meldet über den Dialog, ein Admin nur mit Recht „Tickets“ meldet sich im Dev-Panel an, sieht das Ticket und schließt es mit Notiz.

| Datei | Änderung |
|---|---|
| `backend/src/tickets.rs` | **Neu:** `TicketStore` (SQLite), Kategorien, Status, Prüfung. Tests. |
| `backend/src/net/protocol.rs`, `ws.rs` | `report` → `report_received`. Server ergänzt Spieler und Spiel, Limit pro Stunde. |
| `backend/src/dev.rs`, `accounts.rs`, `dev_panel/{index.html,panel.js,panel.css}` | API `GET /dev/api/tickets`, `PUT /dev/api/tickets/:id`, Recht „tickets“, Reiter „Tickets“. |
| `backend/src/hub.rs`, `lib.rs` | Ticket-DB öffnen. |
| `backend/tests/ws.rs` | Tests. |
| `frontend/src/components/ReportDialog.vue`, `stores/report.ts` | **Neu:** Dialog (mit `v-focus-trap`). |
| `frontend/src/App.vue`, `views/LobbyView.vue`, `views/GameView.vue`, `services/connection.ts` | Button ⚑, Dialog einbinden, Antworten. |
| `frontend/src/i18n/de.ts`, `en.ts`, `style.css` | Texte, Stil für `textarea`. |
| `frontend/src/generated/*` | Neu erzeugt. |
| `frontend/e2e/stack.mjs`, `e2e/arena.spec.ts` | Dev-Panel im Test-Stack an, Ende-zu-Ende-Test. |
| `deploy/README.md` | Tickets, Backup-Hinweis. |

---

## Spieler-Einstellung „Karten vor Zuschauern verbergen“

**Ergebnis:**
- Neue Konto-Einstellung im Einstellungsdialog (Abschnitt unter den Geräte-Einstellungen). Sie wird auf dem Server gespeichert (`DATA_DIR/players.sqlite`) und gilt damit auf allen Geräten, ab dem nächsten Spiel.
- Ist sie an, entfernt das Backend die Hand dieses Spielers aus jeder Zuschauer-Sicht, unabhängig vom Modus (Hände stehen nur in `players[].hand`).
  - Kartenzahl, ausgespielte Karten und das Rundenprotokoll bleiben sichtbar.
  - Der Spieler selbst und sein Gegner sehen alles wie bisher.
- Zuschauer sehen stattdessen Kartenrücken mit „🔒 Karten verborgen“ (`PlayerInfo.hides_hand`).
- Protokoll: `set_prefs` → `prefs`; `prefs` in der `session`-Nachricht. Die TS-Typen kommen automatisch aus ts-rs.
- **Tests:**
  - 2 Unit-Tests (Speicher, alte Einträge lesbar).
  - WS-Test: Einstellung setzen, PvP, Zuschauer sieht nur die eine Hand nicht, Einstellung bleibt nach neuem Login.
  - Ende-zu-Ende mit drei Sitzungen: Testspieler1 schaltet es im Dialog an, spielt gegen Testspieler2, Claude-Test schaut zu.
  - Optik per Screenshot geprüft; der Hinweis sitzt mittig über den Kartenrücken.

| Datei | Änderung |
|---|---|
| `backend/src/prefs.rs` | **Neu:** `PlayerPrefs`, `PrefsStore` (SQLite). Tests. |
| `backend/src/hub.rs`, `game/actor.rs`, `game/result.rs` | Einstellung beim Spielstart in `Participant::Human`, `spectator_view()` filtert, `PlayerInfo.hides_hand`. |
| `backend/src/net/protocol.rs`, `ws.rs`, `lib.rs` | `SetPrefs`/`Prefs`, `prefs` in `Session`. |
| `backend/tests/ws.rs` | Test Zuschauer-Filter. |
| `frontend/src/generated/*` | Neu erzeugt (`PlayerPrefs`, Felder). |
| `frontend/src/protocol.ts`, `stores/session.ts`, `services/connection.ts` | `prefs` im Session-Store. |
| `frontend/src/components/SettingsDialog.vue`, `i18n/de.ts`, `en.ts` | Konto-Einstellung im Dialog (wird mit „Übernehmen“ gespeichert). |
| `frontend/src/views/GameView.vue` | Kartenrücken + Hinweis für Zuschauer. |
| `frontend/e2e/arena.spec.ts` | Ende-zu-Ende-Test mit drei Sitzungen. |
| `AUDIT.md`, `PLAN.md`, `deploy/README.md` | Stand nachgezogen, Backup-Hinweis `players.sqlite`. |

---

## Verbindungslimits je IP, Basis-Images festgenagelt, Dependabot

**Ergebnis:**
- **nginx (Frontend-Image) begrenzt `/ws` je Client-IP:**
  - höchstens 50 offene WebSockets (`WS_CONN_LIMIT`);
  - 60 neue Verbindungen pro Minute mit Spitzen bis 30 (`WS_CONN_RATE`);
  - darüber HTTP 429.
  - Hintergrund: Vor dem Login hält jede Verbindung bis zu 10 s, das Backend läuft nur einmal. Ein Skript ohne Account konnte bisher Tausende Verbindungen offen halten.
- **Echte Client-IP** aus `X-Forwarded-For`, nur von Proxys im privaten Netz (Caddy/Traefik/Docker). Sonst hätten hinter einem Proxy alle Spieler dieselbe IP.
- **Geprüft** mit dem echten nginx-Image:
  - `nginx -t` ok.
  - 40 schnelle Anfragen von einer IP: 33 durch, dann 429.
  - Eine andere IP und normale Seiten nicht betroffen.
  - Gebautes Image setzt die Standardwerte ein.
- **Basis-Images per Digest festgenagelt:** rust, distroless, node, nginx-unprivileged, caddy.
- **Dependabot:** wöchentliche, gebündelte Update-PRs gegen `experimental` für Docker, Compose, Cargo, npm und GitHub Actions.

| Datei | Änderung |
|---|---|
| `frontend/nginx.conf.template` | `real_ip` von privaten Netzen, `limit_conn`/`limit_req` auf `/ws`, Status 429. |
| `frontend/Dockerfile` | Standardwerte `WS_CONN_LIMIT=50`, `WS_CONN_RATE=60r/m`. Basis-Images per Digest. |
| `backend/Dockerfile`, `devapi/Dockerfile`, `deploy/testserver/docker-compose.yml` | Basis-Images per Digest. |
| `.github/dependabot.yml` | **Neu.** |
| `deploy/README.md`, `AUDIT.md` | Doku, zwei Audit-Punkte erledigt. |

---

## Dialoge: Fokus bleibt drin und kommt zurück

**Ergebnis:**
- Neue Direktive `v-focus-trap` für alle 7 Dialoge: Einstellungen, Bestätigung, Ergebnis, Historie, Bestenliste, Patchnotes und Karten-Großansicht im Deck-Editor.
  - Beim Öffnen springt der Fokus hinein (`autofocus` bzw. erstes bedienbares Element).
  - Tab und Umschalt+Tab bleiben im Dialog.
  - Beim Schließen kommt der Fokus zum auslösenden Button zurück.
- Liegen zwei Dialoge übereinander, fängt nur der oberste.
- Historie, Bestenliste und Patchnotes haben jetzt `role="dialog"`, `aria-modal` und eine Beschriftung für Screenreader; die übrigen Dialoge `aria-modal`.
- Tests: 4 Unit-Tests (jsdom) und ein Ende-zu-Ende-Test (Einstellungen per Tastatur öffnen, 30× Tab, Esc → Fokus wieder auf ⚙).

| Datei | Änderung |
|---|---|
| `frontend/src/utils/focusTrap.ts` | **Neu:** `v-focus-trap`. |
| `frontend/src/components/{SettingsDialog,ConfirmDialog,ResultOverlay}.vue`, `views/{LobbyView,DeckEditorView}.vue` | Direktive und ARIA-Attribute. |
| `frontend/src/utils/__tests__/focusTrap.spec.ts`, `e2e/arena.spec.ts` | Tests. |
| `AUDIT.md` | Punkt „Dialoge ohne Fokusfalle“ erledigt. |

---

## Anmelden zum Spiel mit eigener Drossel

**Ergebnis:**
- Wer ein Deck speichert und sofort „spielen“ klickt, bekam „Bitte kurz warten“, weil alle teuren Anfragen sich eine 800-ms-Drossel teilten. Gefunden von den Ende-zu-Ende-Tests.
- `queue_join` hat jetzt eine eigene Drossel, wie schon `check_deck`. Mehrfaches Anmelden direkt hintereinander bleibt gedrosselt, ebenso das übrige Anfrage-Limit pro Verbindung.
- Der Ende-zu-Ende-Test klickt jetzt genau einmal; der Umweg „nochmal klicken“ ist entfernt.

| Datei | Änderung |
|---|---|
| `backend/src/net/ws.rs` | `QueueJoin` raus aus der gemeinsamen Drossel, eigene `queue_limit`. |
| `backend/tests/ws.rs` | Test: teure Anfrage → sofort anmelden klappt; zweites Anmelden sofort danach wird gedrosselt. |
| `frontend/e2e/arena.spec.ts` | Ein Klick auf „Classic spielen“ statt Wiederholung. |

---

## Frontend-Tests: Vitest (Logik) + Playwright (Ende-zu-Ende, Desktop + Handy)

**Ergebnis:**
- **Unit-Tests (Vitest, 14 Tests):**
  - Deck-Regeln und -Probleme im Editor, Varianten tauschen, ausgeschaltete Sets.
  - Deck-Prüfung in der Session (Reset bei neuen Einstellungen), gemerktes Deck.
  - Spielstand: alte Versionen verwerfen, Fähigkeiten dem nächsten Kampf zuordnen, unbekannte überspringen, neues Spiel setzt zurück.
  - Übersetzungen: Englisch hat alle deutschen Schlüssel, Platzhalter und Einzahl/Mehrzahl.
  - Aufruf: `npx vitest run`.
- **Ende-zu-Ende (Playwright):**
  - `e2e/stack.mjs` startet devapi, Backend und Vite auf eigenen Ports (18090/18080/15173) mit Wegwerf-Secrets. Classic geht dort auf 1 Punkt.
  - Getestet:
    - Desktop: Login → Deck im Editor anlegen → gegen die KI bis zum Ergebnis → Historie.
    - Handy (Pixel 7, Touch): Spiel gegen die KI bis zum Ende, Antippen im Deck-Editor öffnet die Großansicht.
  - Aufruf: `npm run test:e2e` (einmalig `npx playwright install chromium`). Der erste Lauf kompiliert Backend und devapi, danach etwa 30 s.
- **CI:** Unit-Tests im Frontend-Job, neuer Job „Ende-zu-Ende“; bei Fehlern wird der Playwright-Bericht als Artefakt hochgeladen.
- **Gefunden:** Wer ein Deck speichert und sofort „spielen“ klickt, bekommt „Bitte kurz warten“. Die 800-ms-Drossel gilt für alle teuren Anfragen gemeinsam. Der Test klickt wie ein Mensch nochmal; die Ursache ist als Folgeaufgabe offen.

| Datei | Änderung |
|---|---|
| `frontend/package.json`, `package-lock.json` | vitest, jsdom, @vue/test-utils, @playwright/test. Skripte `test:unit`, `test:e2e`. |
| `frontend/vitest.config.ts`, `tsconfig.vitest.json`, `tsconfig.json`, `e2e/tsconfig.json` | **Neu:** Test-Konfiguration; Tests werden mit typgeprüft. |
| `frontend/vite.config.ts` | Backend-Ziel des `/ws`-Proxys per `VITE_BACKEND_URL` einstellbar. |
| `frontend/src/stores/__tests__/*.spec.ts`, `src/i18n/__tests__/i18n.spec.ts` | **Neu:** Unit-Tests. |
| `frontend/playwright.config.ts`, `e2e/stack.mjs`, `e2e/arena.spec.ts` | **Neu:** Ende-zu-Ende-Tests. |
| `frontend/.gitignore` | Playwright-Ausgaben. |
| `.github/workflows/ci.yml` | Vitest im Frontend-Job, neuer Job `e2e`. |
| `AUDIT.md` | Punkt „Keine automatisierten Frontend-Tests“ erledigt. |

---

## Protokoll-Typen aus dem Rust-Code erzeugt (ts-rs)

**Ergebnis:**
- Die TypeScript-Typen des Protokolls werden aus den Rust-Typen erzeugt, statt sie in `frontend/src/protocol.ts` von Hand zu spiegeln.
  - `cd backend && cargo test` schreibt `frontend/src/generated/*.ts` (29 Typen). `protocol.ts` exportiert sie nur noch weiter, teils unter den bisherigen Namen, und enthält reine Frontend-Ergänzungen (`Ability`, `isAbility`, `LiveAssets`, `GameMsg`).
  - Die CI erzeugt die Dateien neu und schlägt fehl, wenn sie vom Commit abweichen – auch bei Hand-Änderungen oder Dateien zu gelöschten Typen.
- Rust-Attribute, damit die Typen dem tatsächlichen JSON entsprechen:
  - Felder, die bei leerem Wert weggelassen werden, sind optional (`#[ts(optional)]`).
  - `GameResult.data` heißt auf der Leitung `raw_data`.
  - `Seat` ist `0 | 1`.
  - `extra` ist `Record<string, unknown>`, `assets` ist `unknown`.
  - 64-Bit-Zahlen sind `number` (`TS_RS_LARGE_INT`).
- **Gefundene Abweichungen** (kein Datenverlust, aber zu lockere Typen):
  - `ServerText.code` war optional, wird aber immer gesendet.
  - `OwnedCard.stats` war optional, ist aber immer da.
  - `MatchResult` fehlten 6 gesendete Felder (Deck-IDs, Avatare, `human_id`, Rundenprotokoll).
  - Fähigkeiten waren als feste Liste typisiert, das Protokoll erlaubt aber beliebige Texte. Unbekannte werden jetzt übersprungen (`isAbility`), statt das UI zu stören.

| Datei | Änderung |
|---|---|
| `backend/Cargo.toml`, `backend/.cargo/config.toml` | `ts-rs` 12. Exportziel `../frontend/src/generated`, große Zahlen als `number`. |
| `backend/src/{engine,net,data,decks,leaderboard,user_error,settings,api/types}.rs` | `ts_rs::TS` für 29 Protokolltypen, `#[ts(export)]` für `ServerMsg`/`ClientMsg`, `#[ts(...)]`-Anpassungen (siehe oben). |
| `frontend/src/generated/*` | **Neu, erzeugt** – nicht von Hand ändern. |
| `frontend/src/protocol.ts` | Nur noch Re-Exporte und Frontend-Ergänzungen. |
| `frontend/src/stores/game.ts`, `components/AbilityBar.vue`, `views/GameView.vue`, `stores/session.ts` | Fähigkeiten per `isAbility` eingrenzen, `assets` als `LiveAssets`. |
| `.github/workflows/ci.yml` | Prüfung „Protokoll-Typen aktuell?“ nach den Backend-Tests. |
| `AUDIT.md` | Punkt „Protokoll-Typen von Hand gespiegelt“ erledigt. |

---

## CI (GitHub Actions) + Sicherheitsupdates der Rust-Abhängigkeiten

**Ergebnis:**
- Neuer Workflow `.github/workflows/ci.yml`, läuft bei jedem Push und Pull Request:
  - Backend und devapi: `cargo clippy -D warnings`, `cargo test` (beide mit `--locked`).
  - Frontend: ESLint, Typprüfung und Build, `npm audit --omit=dev`.
  - `cargo audit` für Backend und devapi.
- Alle Befehle lokal geprüft, alles grün.
- `cargo fmt` wird noch **nicht** geprüft: 517 Abweichungen, weil der Code breitere Zeilen nutzt als rustfmt-Standard. Erst nach einer Stilentscheidung (`rustfmt.toml`) einschalten.
- **`cargo audit` fand 17 Lücken** in Abhängigkeiten. Alle bis auf eine sind per `cargo update` innerhalb der erlaubten Versionen behoben, ohne Änderung an `Cargo.toml`:
  - bytes, quinn-proto, rustls, rustls-webpki, time (Backend)
  - rustls (devapi)
  - dazu das „unsound“-rand 0.8 und das zurückgezogene spin
- Ausnahme `rsa` (RUSTSEC-2023-0071, kein Fix verfügbar): kommt nur über jsonwebtoken herein. Wir nutzen ausschließlich HS256, deshalb begründet ignoriert in `.cargo/audit.toml`.
- Private Repos: Actions-Minuten zählen gegen das GitHub-Kontingent.

| Datei | Änderung |
|---|---|
| `.github/workflows/ci.yml` | **Neu:** Jobs Backend, devapi, Frontend, Rust-Audit. Cache für Cargo und npm. |
| `backend/Cargo.lock`, `devapi/Cargo.lock` | Sicherheitsupdates (siehe oben). |
| `backend/.cargo/audit.toml`, `devapi/.cargo/audit.toml` | **Neu:** `cargo audit` ignoriert nur RUSTSEC-2023-0071, mit Begründung. |
| `AUDIT.md` | „Keine CI“ und „cargo audit“ erledigt. |

---

## Rundentimer, KI mit Top-Decks, Ergebnisse in eigener DB, Musik auf dem Handy, Tastenkürzel

Übernommen aus einer veralteten Arbeitskopie (`Desktop\pr0arena`) und an reforged angepasst: Dev-Panel statt devapi-Admin, Übersetzungen, Musik-Überblendung.

**Ergebnis:**
- **Rundentimer:**
  - 60 s pro Zug. Läuft die Zeit ab, wählt die KI den Zug für den Spieler; danach gelten 10 s, bis er wieder selbst handelt.
  - Anzeige in der Spielerleiste: Countdown, ablaufender Balken, „Auto“ nach einem verpassten Zug.
  - Einstellbar im Dev-Panel (Abschnitt „Rundentimer“) und in `settings.toml` `[turn_timer]`.
  - Bewusst **nicht** von pr0data: dessen altes `turn_time_limit` (devapi: 30) hätte sonst still die eigenen Werte ersetzt.
  - Ein verpasster Zug zählt nicht als Aktivität, die Inaktivitätsregel greift weiter.
- **KI-Deck:** zufällig eines der 5 erfolgreichsten Decks (Siegquote ab 5 Spielen, danach Siege), nie ein Deck des Gegners. Rangliste 10 min zwischengespeichert. Ohne Historie oder bei gelöschtem Deck nimmt die KI wie bisher ein Zufallsdeck.
- **Spielergebnisse in eigener DB** (`DATA_DIR/results.sqlite`):
  - Historie (jetzt pro User per SQL), Bestenliste und KI-Deckwahl lesen von dort.
  - pr0data bekommt **nichts mehr gemeldet**, sondern holt die Ergebnisse über `GET /api/export/matchresults?after_id=` ab (Bearer `EXPORT_API_KEY`, ohne Schlüssel aus). nginx leitet `/api/export/` ans Backend.
  - Beim ersten Start mit leerer DB wird die bisherige Historie von pr0data/devapi einmal übernommen.
  - Produktion: Volume `backend_data` für `/data` und Secret `pr0arena_export_api_key`.
- **Musik auf dem Handy:**
  - Freischaltung auch per touchend/click (ein Touch-`pointerdown` zählt auf Mobilgeräten nicht als Nutzeraktion). Sie bleibt aktiv, bis wirklich Ton läuft.
  - `play()` läuft synchron in der Geste.
  - Wenige wiederverwendete Musik-Elemente, die beim ersten Antippen freigeschaltet werden; nötig für die Überblendung unter iOS.
  - Auf iOS regelt ein Web-Audio-Gain die Lautstärke, weil iOS `audio.volume` ignoriert.
- **Tastenkürzel** (1–9, Enter, Esc) aufklappbar in den Einstellungen, auf Touch-Geräten ausgeblendet. Deutsch und Englisch.
- **Lokal geprüft:**
  - Übernahme von 6 alten Ergebnissen.
  - KI wählt ein Top-Deck.
  - Timer 20 s/6 s aus dem Dev-Panel, „Auto“ nach verpasstem Zug.
  - Tastenkürzel im Dialog, Musikwechsel Lobby → Spiel.
  - Ergebnis nur lokal (devapi unverändert), Historie, Export mit und ohne Schlüssel.
  - iOS nicht geprüft.

| Datei | Änderung |
|---|---|
| `backend/src/game/actor.rs` | Rundentimer je Sitzplatz, bei Ablauf spielt die KI (`play_for`, ersetzt `bot_turn`). Ergebnis in die eigene DB statt an pr0data (ohne Retry-Task, ohne `data`). |
| `backend/src/settings.rs` | `TurnTimerSettings` (`[turn_timer]`, 1–3600 s), Standardwerte, Tests. |
| `backend/src/results.rs` | **Neu:** SQLite-Ergebnis-DB: speichern, Historie pro User, alle, Export ab ID, einmalige Übernahme. Tests. |
| `backend/src/hub.rs` | Ergebnis-DB öffnen, `import_results_once`, KI-Deck aus Top 5 (Deckname aus den Decks des Besitzers), Timer aus den Einstellungen an den Actor. |
| `backend/src/bots.rs` | `rank_decks`, `top_decks_against`. Tests. |
| `backend/src/lib.rs`, `main.rs`, `config.rs` | Route `/api/export/matchresults`, optionales Secret `EXPORT_API_KEY`, Übernahme beim Start. |
| `backend/src/data.rs` | `submit_result` entfernt. `match_history` nur noch für die Übernahme. |
| `backend/src/net/protocol.rs`, `ws.rs` | `PlayerInfo.turn_timer`. Historie und Bestenliste aus der DB. |
| `backend/src/dev.rs` | Dev-Panel-Abschnitt „Rundentimer“. |
| `backend/settings.toml`, `.env.example`, `Cargo.toml` | `[turn_timer]`, Hinweis Export-Schlüssel, `rusqlite`. |
| `backend/tests/ws.rs` | Tests: Timer (verpasst → Auto → volle Zeit), Timer aus, Ergebnis lokal + Export. Fake ohne `submit_result`. |
| `frontend/src/components/PlayerBar.vue`, `protocol.ts` | Timer-Anzeige, Typ `TurnTimer`. |
| `frontend/src/utils/audio.ts` | Mobile Freischaltung, Element-Pool, iOS-Lautstärke. |
| `frontend/src/components/SettingsDialog.vue`, `i18n/de.ts`, `en.ts` | Tastenkürzel, Timer-Texte. |
| `frontend/nginx.conf.template` | `/api/export/` ans Backend. |
| `deploy/stack.yml`, `create-secrets.sh`, `README.md` | Volume `backend_data`, `DATA_DIR`, Secret `pr0arena_export_api_key`, Doku Ergebnisse/Export. |

---

## Decks: ausgeschaltete Sets sperren das Anmelden, Deckgröße einstellbar

**Ergebnis:**
- Enthält ein Deck Karten aus ausgeschalteten Sets, kann man sich damit **nicht mehr anmelden**.
  - Bisher fielen solche Karten beim Spielstart still heraus.
  - Die Lobby zeigt unter der Deck-Auswahl einen Hinweis mit den betroffenen Karten und dem Link „Deck bearbeiten →“, der das Deck direkt im Editor öffnet. Der Spielen-Button ist dann gesperrt.
- **Deckgröße im Dev-Panel** (neuer Abschnitt „Decks“): mindestens, höchstens, genau. 0 heißt keine Grenze, „genau“ hat Vorrang. min > max wird abgelehnt.
  - Gilt beim Speichern, beim Anmelden und beim Spielstart; die Einstellungen können sich ändern, während jemand wartet.
  - Der Deck-Editor zeigt die Regel neben der Kartenzahl (z.B. „10 Karten · 5–15 Karten“) und nennt das Problem.
- Die KI lässt Karten aus ausgeschalteten Sets weiter einfach weg, weil sie ihr Deck nicht anpassen kann.
- Lokal im Browser geprüft (Allstars aus, 5–15 Karten): Deck mit Allstars-Karte, zu kleines Deck und gültiges Deck in Lobby und Editor.

| Datei | Änderung |
|---|---|
| `backend/src/settings.rs` | `DeckRules` (`[decks]` min_cards/max_cards/exact_cards, 0–200) mit Prüfung, Standardwerte, `test_snapshot` für Tests. Tests. |
| `backend/src/decks.rs` | `validate` prüft die Deckgröße. Neu `check_playable`: Karten aus ausgeschalteten Sets (mit Namen) und Deckgröße. Tests. |
| `backend/src/hub.rs` | `check_deck` für Lobby und Anmelden. Beim Spielstart wird ein Spielerdeck geprüft statt gefiltert, die KI filtert weiter. `deck_rules` in `config`. |
| `backend/src/net/protocol.rs`, `ws.rs` | `check_deck` → `deck_check`. `queue_join` prüft vorher. Eigene Drossel für `check_deck`. `deck_rules` in `session`. |
| `backend/src/dev.rs` | Dev-Panel-Abschnitt „Decks“, Hinweis bei „Kartensets“ angepasst. |
| `backend/settings.toml` | `[decks]` (alles 0 = wie bisher). |
| `backend/tests/ws.rs` | Tests: zu großes/kleines Deck kann nicht anmelden (mit Hinweis), gültiges Deck ok. |
| `frontend/src/protocol.ts`, `services/connection.ts` | `DeckRules`, `check_deck`/`deck_check`, `serverText` exportiert. |
| `frontend/src/stores/session.ts` | `deckRules`, Prüfergebnis je Deck, `deckProblem`. |
| `frontend/src/stores/decks.ts`, `stores/lobby.ts` | Regeltext und Größenprüfung im Editor. `editDeckId`, damit „Deck bearbeiten“ das Deck öffnet. |
| `frontend/src/views/LobbyView.vue` | Deck prüfen bei Auswahl und bei Regeländerungen, Hinweis mit Link, Spielen gesperrt. |
| `frontend/src/views/DeckEditorView.vue` | Regel neben der Kartenzahl, Problem auch bei gespeicherten Decks. Deck aus der Lobby öffnen (nach der Drossel von `get_collection`). |
| `frontend/src/i18n/de.ts`, `en.ts` | Texte für Regeln, Probleme und neue Fehlercodes. |

---

## KI: Rapidfire nur, wenn es die Runde dreht

**Ergebnis:** Nach einem Scan setzte die KI Rapidfire ein, sobald „Rückstand + Bonus > 0“ war – ohne die Obergrenze 99. Bei 99 gegen 99 verschwendete sie so Energie (99 bleibt 99). Jetzt nur, wenn der Wert mit Bonus (max. 99) den besten Gegenwert wirklich übertrifft. Test für 99:99, 90:95, 80:95, 96:95.

| Datei | Änderung |
|---|---|
| `backend/src/bots.rs` | Rapidfire-Prüfung mit Obergrenze. |
| `backend/src/modes/chaos.rs` | Test. |

---

## Handy: Runden-Panel als Schublade

**Ergebnis:** Mit der Einstellung „Panel“ verdeckte die Seitenleiste auf schmalen Bildschirmen (≤ 1100 px) das Spielbrett, das Spiel war nicht bedienbar. Jetzt ist das Panel dort zu; ein Reiter „Verlauf“ am rechten Rand öffnet es als Schublade (✕ oder Tipp daneben schließt sie). Solange es zu ist, kommen die Rundenergebnisse wie bei „Automatisch“ als kurze Leiste. „Noch keine Runde“ erscheint nicht mehr über einem vorhandenen Verlauf (z.B. nach Wiederverbinden).

| Datei | Änderung |
|---|---|
| `frontend/src/components/BattlePanel.vue` | Schublade mit Reiter für schmale Bildschirme. |

---

## Deck-Editor auf dem Handy: Kartenansicht

**Ergebnis:** Auf Touch-Geräten öffnet Antippen einer Karte in der Sammlung eine große Ansicht (Werte lesbar, mit Werte-Overlay), darunter die Editionen (Varianten) zur Auswahl sowie „Ins Deck“ / „Aus dem Deck“ und „Zurück“. Ins Deck/Aus dem Deck schließt die Ansicht. Karten aus ausgeschalteten Sets lassen sich ansehen, aber nicht hinzufügen. Am Desktop unverändert (Klick = hinzufügen/entfernen, Hover-Zoom).

| Datei | Änderung |
|---|---|
| `frontend/src/views/DeckEditorView.vue`, `i18n/*` | Kartenansicht für Touch. |

---

## Touch: Hover überall nur mit Maus · eigene Bestätigungsdialoge

**Ergebnis:**
- Auf Touch-Geräten blieb `:hover` nach dem Antippen hängen und überdeckte Markierungen, z.B. ausgewählte Chips (Mensch/KI, Modus, Sprache), weil `button:hover` spezifischer ist als `.chip.on`. Alle Hover-Regeln (Buttons, Eingaben, Fähigkeiten, Eigenschaften, Deck-Liste) gelten jetzt nur mit Maus.
- Statt der Browser-Abfrage („Abbrechen / OK“) überall eigene Dialoge mit klaren Buttons („Verwerfen“, „Löschen“, „Beenden“ …); Esc bricht ab. Im Spiel: ungespeicherte Deck-Änderungen, Deck löschen, Aufgeben (vorher eingeklappte Bestätigung in der Kopfzeile). Im Dev-Panel und Test-Admin alle Lösch-, Beenden-, Zurücksetzen- und Import-Abfragen.
- Nicht ersetzbar: die Abfrage des Browsers beim Verlassen der Seite mit ungespeicherten Änderungen (Dev-Panel) – die gibt der Browser selbst vor.

| Datei | Änderung |
|---|---|
| `frontend/src/style.css`, `components/AbilityBar.vue`, `StatPicker.vue`, `views/DeckEditorView.vue` | Hover nur mit Maus. |
| `frontend/src/utils/confirm.ts`, `components/ConfirmDialog.vue` | **Neu:** `askConfirm()` und Dialog. |
| `frontend/src/App.vue`, `views/GameView.vue`, `views/DeckEditorView.vue`, `i18n/*` | Dialoge statt `confirm` bzw. eingeklappter Bestätigung. |
| `backend/src/dev_panel/panel.js`, `panel.css`, `devapi/admin.html` | `ask()` mit `<dialog>` statt `confirm`. |

---

## Zweisprachig: Deutsch und Englisch

**Ergebnis:**
- Die Spieloberfläche gibt es auf Deutsch und Englisch. Beim ersten Besuch nach Browsersprache (Deutsch, sonst Englisch), umschaltbar in den Einstellungen und auf der Login-Seite, pro Gerät gemerkt. Umschalten wirkt sofort, auch mitten im Spiel.
- Eigenes kleines Übersetzungsmodul (`frontend/src/i18n`): Texte in `de.ts` / `en.ts`, `t()` mit Platzhaltern, `tp()` für Einzahl/Mehrzahl. `en.ts` muss jeden Schlüssel aus `de.ts` haben – sonst schlägt der Type-Check fehl. Keine neue Abhängigkeit, CSP-sicher.
- Server-Meldungen mit Code: Fehler und Hinweise kommen als `{ code, message, params, cause }`; das Frontend übersetzt den Code, `message` (deutsch) bleibt Rückfall für unbekannte Codes, Logs und Tests. Neuer Typ `UserError` im Backend statt `String`-Fehlern; Regelfehler (`RuleError`) bekommen eigene Codes.
- Die KI heißt je nach Sprache „KI“ oder „AI“; Modusnamen kommen aus den Übersetzungen.
- Bleibt deutsch: Dev-Panel und Test-Admin (intern), Kartennamen/-texte (von pr0data/Bildern), Patchnotes-Inhalte.

| Datei | Änderung |
|---|---|
| `frontend/src/i18n/*` | **Neu:** Modul, deutsche und englische Texte. |
| `frontend/src/views/*`, `components/*`, `modes/*`, `stores/decks.ts`, `sets.ts`, `App.vue`, `services/connection.ts`, `protocol.ts` | Texte über `t()`, Sprachwahl, Server-Codes übersetzen. |
| `frontend/src/utils/players.ts` | **Neu:** Anzeigename (KI/AI). |
| `backend/src/user_error.rs` | **Neu:** `UserError` (Code, Text, Parameter, Ursache). |
| `backend/src/net/*`, `hub.rs`, `decks.rs`, `game/actor.rs`, `main.rs`, `lib.rs` | Fehler und Hinweise mit Codes. Tests prüfen Codes. |

---

## Audio im Hintergrund

**Ergebnis:**
- Handy/Tablet (Touch): Musik und Effekte pausieren, wenn die Seite in den Hintergrund geht (App gewechselt, Bildschirm aus), und laufen beim Zurückkommen an derselben Stelle weiter. Am Desktop läuft die Musik in einem anderen Tab weiter wie bisher.
- Fehler behoben: Im Hintergrund-Tab läuft `requestAnimationFrame` nicht – ein Titelwechsel dort ließ den alten Titel endlos weiterlaufen (Ausblenden wurde nie fertig) und den neuen stumm. Im Hintergrund wird jetzt sofort umgeschaltet statt geblendet.

| Datei | Änderung |
|---|---|
| `frontend/src/utils/audio.ts` | `visibilitychange` (nur Touch), Blenden im Hintergrund sofort, ausblendende Titel mit anhalten. |

---

## Handy: Lobby-Navigation · Auswahl-Rahmen · schnellerer Ladebildschirm

**Ergebnis:**
- Lobby auf dem Handy: Die Navigation lief rechts aus dem Bild (⚙ Einstellungen, Name, Abmelden nicht erreichbar). Sie bricht jetzt um und ist kompakter.
- Handkarten auf dem Handy: Die zuletzt angetippte Karte zeigte keinen Auswahl-Rahmen (z.B. beim Starthand-Tausch), weil der Hover-Zustand nach dem Antippen hängen blieb und die Auswahl überdeckte. Hover-Anheben jetzt nur noch mit Maus.
- Ladebildschirm wartet nicht mehr, bis der erste Lobby-Titel komplett geladen ist (vorher `fetch` des ganzen Songs) – der Titel wird nur angepuffert und lädt beim Abspielen weiter.

| Datei | Änderung |
|---|---|
| `frontend/src/views/LobbyView.vue` | Navigation umbrechen, Handy-Abstände. |
| `frontend/src/components/GameCard.vue` | `:hover` nur bei Maus. |
| `frontend/src/utils/audio.ts`, `utils/preload.ts` | Erster Titel per Vorpuffern statt Komplett-Download. |

---

## Deck-Editor: Hover-Zoom

**Ergebnis:** Karten in der Sammlung wachsen beim Überfahren mit der Maus an Ort und Stelle auf das 1,6-Fache (wie kleine Karten im Spiel) und liegen über den Nachbarn; gleiche weiche Übergänge wie im Spiel. Nur mit Maus, auf Touch-Geräten unverändert.

| Datei | Änderung |
|---|---|
| `frontend/src/views/DeckEditorView.vue` | Hover-Zoom per CSS. |

---

## Dev-Panel: Import und Export (Spielmechaniken, Kartenwerte, Patchnotes)

**Ergebnis:**
- Reiter „Import/Export“: Export als JSON (`pr0arena-balancing-<datum>.json`) mit den Bereichen Spielmechaniken (Dev-Panel-Einstellungen), Kartenwerte und Patchnotes. Assets (Server-Backups) und Konten bewusst nicht.
- Import: Datei prüfen → Vorschau je Bereich in Protokoll-Form („Adventure · Rapidfire: Bonus: 10 → 20“, „Karte Cornag: REP 98 → 50“, „Patchnotes: 3 Einträge (bisher 1)“), Hinweise zu unbekannten Karten; nur ausgewählte Bereiche werden übernommen (ersetzen den Bereich vollständig). Recht des jeweiligen Bereichs, Einträge im Protokoll („Import (von …): …“).
- Kartenwerte: Zuordnung über die ID, wenn der Name passt, sonst über den Namen – Übertragung zwischen Testserver und Produktion möglich.

| Datei | Änderung |
|---|---|
| `backend/src/dev.rs`, `dev_panel/*` | `GET /dev/api/export`, `POST /dev/api/import` (Vorschau/Übernehmen), Reiter. |
| `backend/src/cards.rs` | `export`, `import` (mit Vorschau, Zuordnung über Namen). Test. |
| `backend/src/settings.rs`, `patchnotes.rs` | `preview_overrides`; Prüfung der Patchnotes öffentlich. |

---

## Kartenwerte im Dev-Panel

**Ergebnis:**
- Neuer Reiter „Karten“ im Dev-Panel (Recht „Einstellungen & Balancing“): eigene Werte je Basiskarte über den Werten von pr0data – Suche, Set-Filter, „nur geänderte“, je Karte zurück auf pr0data, alle zurücksetzen. Änderungen im Protokoll („Karte Cornag: REP 98 → 42“).
- Das Backend setzt die eigenen Werte beim Spielstart (Decks beider Seiten, auch KI) und in der Sammlung des Deck-Editors ein. Funktioniert auch mit echtem pr0data. Die Kartenliste lernt das Backend aus geladenen Sammlungen und Decks.
- Deck-Editor lädt die Sammlung bei jedem Öffnen neu (sonst erst nach Neuladen der Seite aktuelle Werte).
- Test-Admin: Reiter „Karten“ entfernt (eine Stelle fürs Balancing). Die devapi-Werte bleiben die „pr0data“-Basis.
- Hinweise auf den Notzugang aus den Oberflächen entfernt (steht nur noch in der README).

| Datei | Änderung |
|---|---|
| `backend/src/cards.rs` | **Neu:** Katalog, eigene Werte anwenden/speichern (`DATA_DIR/card_catalog.json`, `card_overrides.json`). Test. |
| `backend/src/dev.rs`, `dev_panel/*` | API `/dev/api/cards…`, Reiter „Karten“. |
| `backend/src/hub.rs`, `net/ws.rs`, `lib.rs` | Anwenden beim Spielstart und in der Sammlung. |
| `frontend/src/views/DeckEditorView.vue` | Sammlung bei jedem Öffnen laden. |
| `devapi/admin.html` | Karten-Reiter entfernt. |

---

## Admin-Konten mit Rechten · Wechsel zwischen Dev-Panel und Test-Admin

**Ergebnis:**
- Admin-Konten im Arena-Backend (`DATA_DIR/accounts.json`, Passwörter mit Argon2): Rechte je Bereich (Einstellungen & Balancing, Assets, Patchnotes, Test-Admin), Superadmin (alles + Konten verwalten), sperren, Passwort neu setzen, löschen. Notzugang `superadmin` + Admin-Token. Nach 5 Fehlversuchen 10 Minuten Sperre je Name.
- Dev-Panel: Login-Seite mit Sitzungs-Cookie (`HttpOnly`, `Secure`, `SameSite=Lax`), Abmelden, eigenes Passwort ändern, Reiter nur mit passendem Recht, neuer Reiter „Konten“ (Superadmin). Das Namensfeld fürs Protokoll entfällt – eingetragen wird das angemeldete Konto. Kontoänderungen landen im Protokoll.
- Test-Admin (devapi): Anmeldung mit denselben Konten (Recht „Test-Admin“), die devapi prüft beim Backend und die Rechte jede Minute nach. Ohne BACKEND_URL/ADMIN_TOKEN wie früher mit LOGIN_PASSWORD.
- Wechsel ohne neue Anmeldung per Einmal-Ticket (60 s): „Test-Admin ↗“ im Dev-Panel, „Dev-Panel ↗“ im Test-Admin.
- Alle Dev-Panel-Aufrufe brauchen `X-Admin: 1` (auch lesend); Skripte können weiter mit `Authorization: Bearer <Admin-Token>` zugreifen.

| Datei | Änderung |
|---|---|
| `backend/src/accounts.rs` | **Neu:** Konten, Argon2, Sitzungen, Tickets, Sperre nach Fehlversuchen. Tests. |
| `backend/src/dev.rs`, `dev_panel/*` (u.a. **neu** `login.html`, `login.js`) | Anmeldung, Rechteprüfung je Bereich, Konten-API und -Reiter, Übergabe; Endpunkte für die devapi (`/admin/accounts/*`, `/admin/sso/*`). |
| `backend/src/lib.rs`, `hub.rs`, `config.rs`, `Cargo.toml`, `tests/ws.rs` | Routen, `Accounts` im Hub, `TESTADMIN_URL`, `argon2`. |
| `devapi/src/admin.rs`, `main.rs`, `admin.html`, **neu** `admin_login.html`, `Dockerfile` | Sitzungen, Login über das Backend, Übergabe, Benutzer und Buttons oben rechts. |
| `deploy/*` | `TESTADMIN_URL`, Anleitung. |

---

## Musik: fließende Übergänge

**Ergebnis:** Titel laufen ineinander statt „Stille, dann nächster Titel“. 25 s vor dem Ende wird der nächste Titel vorgeladen, 3 s vor dem Ende startet er (mindestens 1 s eingeblendet), der alte blendet bis zu seinem Ende aus. Gilt für Lobby und Spiel, eingebaute und Dev-Panel-Playlists; auch ein einzelner Titel geht so nahtlos in sich selbst über.

| Datei | Änderung |
|---|---|
| `frontend/src/utils/audio.ts` | Vorladen, Überblenden am Titelende, `ended` nur noch als Rückfall. |

---

## Dev-Panel Schritt 3: Änderungsprotokoll und Patchnotes

**Ergebnis:**
- Jede Änderung im Dev-Panel landet im Protokoll (`DATA_DIR/changelog.jsonl`, nur anhängen): Zeit, Name (Feld im Panel, Header `X-Admin-Name`), Bereich und lesbare Zeilen. Einstellungen als „Gruppe · Feld: alt → neu“ (Auswahlwerte mit Beschriftung), Assets als „Soundeffekt „Sieg“: neuer Sound“, „Musik Lobby: Playlist geändert (3 Titel)“, „Hintergrund: neues Bild“, dazu Uploads/Löschungen, pr0data-Neuladen und Patchnotes. Speichern ohne Änderung erzeugt keinen Eintrag.
- Reiter „Protokoll“: Filter nach Bereich, Einträge auswählen → Patchnotes-Entwurf (Uploads/Löschungen werden dabei übersprungen).
- Reiter „Patchnotes“: Datum, Titel, Punkte; veröffentlichen, wieder in den Editor laden, entfernen. Gespeichert in `DATA_DIR/patchnotes.json`, öffentlich unter `/live/patchnotes.json`.
- Lobby: zeigt veröffentlichte und eingebaute Patchnotes zusammen (neueste zuerst) und lädt sie bei jedem Betreten der Lobby und beim Öffnen neu.

| Datei | Änderung |
|---|---|
| `backend/src/changelog.rs`, `backend/src/patchnotes.rs` | **Neu:** Protokoll und Patchnotes speichern/prüfen. Tests. |
| `backend/src/dev.rs`, `dev_panel/*` | Protokollieren in allen ändernden Aufrufen, lesbare Zeilen, API, Reiter „Protokoll“ und „Patchnotes“, Namensfeld. Tests. |
| `backend/src/lib.rs`, `hub.rs`, `config.rs`, `tests/ws.rs` | `DATA_DIR`, `/live/patchnotes.json`. |
| `frontend/src/utils/patchnotes.ts`, `views/LobbyView.vue` | Beide Quellen zusammenführen, neu laden. |
| `deploy/*` | `DATA_DIR=/data`, Anleitung. |

---

## Dev-Panel Schritt 2: Assets (Musik, Soundeffekte, Hintergrund)

**Ergebnis:**
- Reiter „Assets“ im Dev-Panel: Dateien hochladen (mehrere auf einmal), anhören/ansehen, löschen; Zuordnung bearbeiten und speichern:
  - Soundeffekte je Platz (Klick, Auswahl, Spiel gefunden, Zug, Runde, Sieg, Niederlage, Scan, Schild); leer = eingebaut.
  - Playlists Lobby und Spiel: Titel, Reihenfolge, Einstieg (m:ss), Einblenden; leer = eingebaute Playlist.
  - Hintergrundbild mit Abdunkeln, liegt hinter dem Sternenhimmel.
- Dateityp wird am Inhalt erkannt (nicht an der Endung), Namen vergibt der Server (`<name>-<zufall>.<typ>`), max. 40 MB je Datei, 1 GB gesamt. Löschen entfernt die Datei auch aus der Zuordnung.
- Öffentlich unter `/live/files/` (Range-Anfragen für Musik-Einstiege, dauerhaft cachebar, `nosniff`). Die Zuordnung geht mit `session`/`config` an die Clients: neue Effekte gelten sofort, neue Musik blendet über, der Hintergrund wechselt live.

| Datei | Änderung |
|---|---|
| `backend/src/assets.rs` | **Neu:** Speicher, Typprüfung, Zuordnung prüfen/speichern, Löschen. Tests. |
| `backend/src/dev.rs`, `dev_panel/*` | Asset-API (Liste, Upload, Löschen, Zuordnung) und Reiter „Assets“. |
| `backend/src/lib.rs`, `hub.rs`, `config.rs`, `net/protocol.rs`, `net/ws.rs`, `Cargo.toml` | `/live/files` per `tower-http` `ServeDir`, `ASSETS_DIR`, `assets` in `session`/`config`. |
| `frontend/src/utils/liveAssets.ts`, `utils/audio.ts`, `stores/session.ts`, `protocol.ts`, `App.vue`, `style.css` | Live-Zuordnung für Effekte, Playlists, Hintergrund. |
| `frontend/nginx.conf.template` | `/live/` → Backend, Upload-Größe für `/dev/`. |
| `deploy/*`, `frontend/public/audio/README.md` | `ASSETS_DIR`, Anleitung. |

---

## Dev-Panel im Arena-Server (Schritt 1: Balancing & Funktionen)

**Ergebnis:**
- Neues Dev-Panel unter `/dev` im Backend (nur mit `DEV_PANEL=1`, Zugang mit dem Admin-Token als Passwort; ändernde Aufrufe zusätzlich mit `X-Admin: 1`). nginx leitet `/dev` ans Backend weiter. Seite ohne Inline-Skripte, damit die CSP greift.
- Einstellungen als Formular: KI, Funktionen, Kartensets, Classic, Supertrumpf, Adventure. Je Wert die Herkunft (Standard / settings.toml / pr0data / Dev-Panel), Standardwert und „zurücksetzen“.
- Neue Ebene über pr0data: Dev-Panel-Werte haben Vorrang, gespeichert in `OVERRIDES_FILE` (Volume `backend_data`). Ungültige Werte werden mit Meldung abgelehnt. „pr0data neu laden“ statt auf das 5-Minuten-Intervall zu warten.
- Adventure-Regeln einstellbar: `scan_condition`, `overload_when`/`overload_condition`, `shield_when`/`shield_condition` (wann: Angriff/Kontern/beides; Lage: immer/hinten/nicht führend). Ersetzt `scan_only_if_behind` und `shield_only_if_not_leading`. Die Oberfläche erklärt die eingestellten Regeln.
- Funktionen für alle an/aus: Bestenliste, Patchnotes, Werte-Overlay, Übergänge, Spielende-Effekte, Handy-Vorschau. Änderungen gehen per neuer Nachricht `config` sofort an alle Verbundenen (auch Modi/KI).

| Datei | Änderung |
|---|---|
| `backend/src/dev.rs`, `backend/src/dev_panel/*` | **Neu:** Routen, Zugang, Feldbeschreibung; Seite, Skript, Styles. |
| `backend/src/settings.rs` | Ebene „Dev-Panel“ (laden, prüfen, speichern), `features`, `effective` mit Standardwerten. Tests. |
| `backend/src/modes/chaos.rs`, `mod.rs`, `classic.rs`, `supertrumpf.rs` | `When`/`Condition`, Regeln in `view.extra.rules`, `modes::defaults()`. Test. |
| `backend/src/net/protocol.rs`, `ws.rs`, `hub.rs`, `config.rs`, `main.rs`, `lib.rs` | `features` in `session`, `config`-Nachricht, `push_config`, `DEV_PANEL`, `OVERRIDES_FILE`. |
| `backend/settings.toml`, `backend/Dockerfile` | Neue Regelfelder, `[features]`; `/data` für nonroot. |
| `frontend/nginx.conf.template` | `/dev` → Backend. |
| `frontend/src/stores/session.ts`, `services/connection.ts`, `protocol.ts` | `features`, `config`. |
| `frontend/src/App.vue`, `views/GameView.vue`, `views/LobbyView.vue`, `components/ResultOverlay.vue`, `StatOverlay.vue`, `SettingsDialog.vue`, `GameCard.vue` | Funktionen beachten; Konter-Wert mit Rapidfire. |
| `frontend/src/components/AbilityBar.vue` | Erklärungen aus den Regeln des Servers. |
| `deploy/docker-compose.dev.yml`, `deploy/testserver/docker-compose.yml`, `README.md`, `deploy/stack.yml` | `DEV_PANEL=1`, Volume, Anleitung; Produktion: aus. |

---

## Patchnotes in der Lobby · aktuelle Werte im Deck-Editor

**Ergebnis:**
- Lobby: Button „Patchnotes“ mit Dialog. Ein Punkt am Button zeigt neue Einträge, bis man sie geöffnet hat (pro Browser gemerkt). Inhalt steht in `frontend/public/patchnotes.json` (neueste zuerst) – ergänzen ohne Code.
- Deck-Editor: Werte-Overlay mit den aktuellen Werten (wie im Spiel, folgt der Einstellung). Die Sammlung liefert dafür die Werte mit (`combat_values` in `getusercards`; fehlen sie bei pr0data, bleibt das Overlay weg). Das Overlay erscheint erst, wenn das Kartenbild geladen ist, weil die Farbprobe das Bild noch einmal lädt.

| Datei | Änderung |
|---|---|
| `frontend/public/patchnotes.json`, `frontend/src/utils/patchnotes.ts` | **Neu:** Patchnotes und Laden/„gesehen“. |
| `frontend/src/views/LobbyView.vue` | Button und Dialog. |
| `backend/src/api/types.rs`, `data.rs`, `decks.rs`, `tests/ws.rs` | `UserCard.combat_values` → `OwnedCard.stats`; Werte-Umrechnung als `parse_stats`. |
| `devapi/src/main.rs` | `getusercards` mit `combat_values`. |
| `frontend/src/protocol.ts`, `components/StatOverlay.vue`, `views/DeckEditorView.vue` | `OwnedCard.stats`, Overlay im Editor. |

---

## Admin: Spiele mit Ergebnis beenden

**Ergebnis:** Laufende Spiele lassen sich im Admin-Panel beenden mit „Sieg <Spieler 1>“, „Sieg <Spieler 2>“, „Unentschieden“ oder „Abbrechen“ (ohne Wertung, wie bisher). Neuer Endgrund `admin`: Die Spieler sehen SIEG/NIEDERLAGE/UNENTSCHIEDEN mit dem Hinweis „Vom Admin beendet (Test)“. Ein Sieg wird gemeldet (Historie, Bestenliste), ein Unentschieden wie immer nicht.

| Datei | Änderung |
|---|---|
| `backend/src/engine/outcome.rs` | `EndReason::Admin`. |
| `backend/src/game/actor.rs`, `hub.rs` | `GameCmd::Abort` → `GameCmd::End(Outcome)`, `Hub::end_game`. |
| `backend/src/lib.rs` | `POST /admin/games/:id/end` mit `{"result": "abort" \| "draw" \| "win0" \| "win1"}` statt `/abort`. |
| `devapi/src/admin.rs`, `devapi/admin.html` | Proxy und Buttons je Spiel. |
| `frontend/src/protocol.ts`, `components/ResultOverlay.vue` | Endgrund `admin` mit Hinweis. |

---

## Admin: ausführliche Historie · Zahlenfelder ohne Pfeile · Auto-Deploy

**Ergebnis:**
- Historie-Tab: Tabelle der letzten 200 Ergebnisse (Zeit, Modus, PvP/KI, Sieger und Verlierer mit Punkten), aufklappbar mit allen Runden (Karten, gewählte Eigenschaft, Rundensieger). Einzelne Ergebnisse löschbar.
- Karten-Tab: Zahlenfelder ohne Pfeile.
- `autodeploy.sh` für cron: neue Commits auf dem Branch → pull und neu bauen. Ein fehlgeschlagener Build wird beim nächsten Lauf erneut versucht.

| Datei | Änderung |
|---|---|
| `devapi/src/admin.rs` | `GET /admin/api/history` mit Ergebnissen und Runden, `DELETE /admin/api/history/:id`. |
| `devapi/admin.html` | Historie-Tabelle, Spinner aus. |
| `deploy/testserver/autodeploy.sh`, `README.md` | **Neu:** Auto-Deploy, Anleitung. |

---

## Handy: Kartenvorschau im Hearthstone-Stil

**Ergebnis:** Statt „lange drücken → Vollbild → zum Schließen tippen“:
- Finger kurz halten (180 ms) → Karte erscheint groß über der eigenen Hand (bei der Gegnerhand darunter, Tischkarte mittig). Die Karte unter dem Finger hebt sich leicht.
- Über die Hand wischen → Vorschau wechselt sofort zur Karte unter dem Finger.
- Loslassen → Vorschau weg, die Karte wird dabei nicht gewählt. Kurz tippen wählt wie bisher.
- Maus/Desktop unverändert (Hover-Zoom).

| Datei | Änderung |
|---|---|
| `frontend/src/utils/cardPreview.ts`, `frontend/src/components/CardPreview.vue` | **Neu:** Vorschau-Zustand und Anzeige. |
| `frontend/src/components/GameCard.vue` | Halten/Wischen statt Vollbild-Dialog; `touch-action: none` auf Touch-Geräten. |
| `frontend/src/views/GameView.vue` | `CardPreview` eingebunden. |

---

## Rapidfire ohne Sound

**Ergebnis:** Rapidfire spielt keinen eigenen Sound mehr (weder beim eigenen Klick noch beim Gegner). Scan und Schild unverändert.

| Datei | Änderung |
|---|---|
| `frontend/src/stores/game.ts`, `frontend/src/utils/audio.ts` | Effekt `overload` entfernt. |
| `frontend/public/audio/README.md` | Liste angepasst. |

---

## Admin: Spieler löschen · Kartenwerte zurücksetzen · Originalwerte

**Ergebnis:**
- Spieler-Tab: „Löschen“ entfernt den Spieler mit Karten und Decks. Seine Spielergebnisse bleiben in der Historie (Bestenliste der anderen stimmt weiter).
- Karten-Tab: „Alle auf Originalwerte“ setzt alle Werte auf den Stand aus `cards.json` zurück, ohne DB-Reset (Spieler und Historie bleiben).
- `devapi/cards.json` wieder mit den Originalwerten (Stand `main`); die Testwerte 99/1 sind raus.

| Datei | Änderung |
|---|---|
| `devapi/src/admin.rs` | `DELETE /admin/api/users/:id`, `POST /admin/api/cards/reset`. |
| `devapi/admin.html` | Buttons „Löschen“ und „Alle auf Originalwerte“. |
| `devapi/cards.json` | Originalwerte. |

---

## Testserver hinter NAT

**Ergebnis:** Das Backend ruft die devapi über `https://API_DOMAIN` auf. Läuft der Stack in einer VM hinter NAT, kommt die eigene öffentliche IP von innen nicht an (kein Hairpin-NAT), Sammlung und Decks luden nicht. Caddy bekommt deshalb im Compose-Netz beide Domains als Alias: Aufrufe aus dem Stack gehen direkt an Caddy, Zertifikat und `iss`/`aud` bleiben gleich.

| Datei | Änderung |
|---|---|
| `deploy/testserver/docker-compose.yml` | Netzwerk-Aliase `API_DOMAIN`/`ARENA_DOMAIN` für Caddy. |

---

## Test-Admin · persönliche Login-Links · Bestenliste

**Ergebnis:**
- **Admin-Seite** in der devapi unter `/admin`, geschützt mit `LOGIN_PASSWORD`:
  - Spiele: laufende Spiele (vom Backend), beenden ohne Wertung.
  - Spieler: anlegen (alle Karten + Startdeck aus 15 zufälligen Karten), persönlicher Login-Link mit Kopieren und „Neuer Link“.
  - Karten: alle Werte direkt änderbar (0–99), gelten ab dem nächsten Spiel – ohne Neubau und ohne DB-Reset.
  - Historie: Anzahl, zurücksetzen.
  - Ändernde Aufrufe verlangen den Header `X-Admin: 1`, damit fremde Seiten keine Aktionen über das gespeicherte Passwort auslösen können.
- **Login-Link** `/l/<schlüssel>` je Spieler, ohne Passwort. Ältere DBs bekommen die Schlüssel beim Start nachgerüstet.
- **Bestenliste** in der Lobby: Siege gesamt, gegen Menschen, gegen die KI, gespielte Spiele. KI-Spiele zählen nur für den Menschen.

| Datei | Änderung |
|---|---|
| `devapi/src/admin.rs`, `devapi/admin.html` | **Neu:** Admin-API und -Seite. |
| `devapi/src/main.rs`, `seed.sql` | `login_key` je User, Route `/l/:key`, `BACKEND_URL`/`ADMIN_TOKEN`, Admin-Routen. |
| `devapi/Cargo.toml`, `Dockerfile` | `reqwest` (Backend-Aufrufe), `admin.html` ins Image. |
| `backend/src/leaderboard.rs` | **Neu:** Bestenliste aus der Historie, mit Test. |
| `backend/src/lib.rs`, `hub.rs` | `GET /admin/games`. |
| `backend/src/net/protocol.rs`, `net/ws.rs` | `get_leaderboard` → `leaderboard`. |
| `frontend/src/views/LobbyView.vue`, `stores/lobby.ts`, `protocol.ts`, `services/connection.ts` | Bestenliste in der Lobby. |
| `deploy/docker-compose.dev.yml`, `deploy/testserver/docker-compose.yml`, `deploy/testserver/README.md` | devapi bekommt `BACKEND_URL` und das Admin-Token; Anleitung. |

---

## Testserver: alle Kartenwerte auf 99 oder 1

| Datei | Änderung |
|---|---|
| `devapi/cards.json` | Alle 133 Karten: jeder der sechs Werte zufällig 99 oder 1 (Seed 42, 778 von 798 Werten geändert). Nur zum Testen des Werte-Overlays – Originalwerte stehen auf `main`. |

---

## Ladebildschirm nach dem Login

**Ergebnis:**
- Nach dem ersten Login kurzer Ladebildschirm mit Fortschrittsbalken („Lade Sounds & Musik“). Vorgeladen werden alle Effekte (dekodiert), Playlist und erster Lobby-Titel sowie die Schriften.
- Der erste Lobby-Titel wird schon beim Laden ausgewählt, genau dieser startet dann beim ersten Klick, ohne Nachladen.
- Spätestens nach 10 s geht es weiter, auch wenn noch nicht alles da ist. Beim Wiederverbinden kein erneuter Ladebildschirm.

| Datei | Änderung |
|---|---|
| `frontend/src/utils/preload.ts` | **Neu:** `preloadAssets` mit Fortschritt und Zeitlimit. |
| `frontend/src/utils/audio.ts` | `preloadSfx` gibt die Ladevorgänge zurück; `preloadMusic` (Playlist + erster Lobby-Titel). |
| `frontend/src/App.vue` | Ladebildschirm, bis die Assets geladen sind. |

---

## Review vor der Weiterarbeit · Fähigkeitsauswahl sichtbarer

**Geprüft:** Engine, alle drei Modi, Spiel-Actor, Hub, WebSocket-Schicht, Frontend-Verbindung, Stores, Spiel- und Deck-Ansicht, devapi. Ergebnis: keine spielbrechenden Fehler in Backend und Engine. Im Frontend zwei Fehler behoben (s.u.).

**Ergebnis:**
- Fix: **Revanche** setzte „Starte…“ und leerte das Spiel, bevor feststand, dass die Nachricht rausging. Bei Verbindungsabbruch hing die Lobby dauerhaft auf „Starte…“.
- Fix: Sound der **eigenen Fähigkeit** konnte doppelt klingen, wenn zwischen Klick und Server-Echo eine andere Nachricht kam. Das Echo wird jetzt 5 s lang erwartet statt nur bis zur nächsten Nachricht.
- Aufgeräumt: Reste von „Rapidfire beim Kontern“ (Bonus auf Kontern-Wert und Handkarte) entfernt – gibt es seit der Regeländerung nicht mehr. Lange Kopfkommentare gekürzt.
- **Fähigkeitsauswahl (Adventure):** Gewählte Fähigkeit ist farbig gefüllt und minimal größer (vorher nur ein feiner Rahmen). Bewusst ohne zusätzliche Hinweise.

| Datei | Änderung |
|---|---|
| `frontend/src/components/ResultOverlay.vue` | Revanche: erst senden, dann Zustand ändern. |
| `frontend/src/stores/game.ts` | Echo der eigenen Fähigkeit mit Zeitfenster. |
| `frontend/src/views/GameView.vue` | Rapidfire-Reste beim Kontern entfernt. |
| `frontend/src/components/AbilityBar.vue` | Gewählte Fähigkeit gefüllt und minimal größer. |
| `frontend/src/cardLayouts.ts`, `utils/cardBackground.ts`, `utils/audio.ts` | Kommentare gekürzt. |

---

## Test: Kartenwerte überschreiben (Balancing) · Lobby fliegt nach oben ein

**Ergebnis:**
- Über die aufgedruckten Werte der Classic-Karten (Common und Common-Holo) legt sich ein Overlay mit den aktuellen Werten aus den Kartendaten. Ändert man Werte in `cards.json` bzw. später bei pr0data, zeigen die Karten die neuen Werte.
- Die Koordinaten der sechs Wertfelder sind einmal von Hand vermessen. Sie sind bei allen geprüften Classic-Karten pixelgenau gleich, ein Layout reicht für das ganze Set.
- Die Hintergrundfarbe wird je Feld aus dem Bild gemessen: Median links und rechts neben dem Feld, ohne den leuchtenden Kastenrand. Das braucht CORS auf den Bildern; ohne CORS gilt eine Rückfallfarbe.
- Schrift Segoe UI Semibold in Originalfarbe, skaliert mit der Kartengröße (Container-Einheiten). Liegt als HTML über dem Bild, deshalb laufen Holo-GIFs weiter und Zoom/Vollbild skalieren mit.
- Weitere Vorlagen: **Allstars, U6 Heroes, Unbreakable Bonds** (eine gemeinsame Vorlage für Common, Semi-Rare, Rainbow und Holo) und **U1L Common/Common-Holo**. Deren eckige Techno-Schrift wird mit Orbitron Bold nachgebaut (frei, als `@fontsource/orbitron` gebündelt).
- Fix: Die Werte saßen zu weit rechts. Der Textabstand war als Prozent der Feldbreite gedacht, CSS rechnet `padding` in Prozent aber von der Bildbreite.
- Zum Test geändert: Cornag REP 98→85, S2PID ACT 98→80, Cheesus TAC 91→70, Messias AGG 98→77, Aalmann ACT 90→60, Atain AGG 30→60, Anda TAC 92→60, Cornag & Rolf END 72→60.
- Abschaltbar: Einstellung „Aktuelle Kartenwerte anzeigen (Test)“.
- Lobby nach dem Rückwärts-Warp: fliegt als Ganzes klein aus der Bildmitte nach oben an ihren Platz.

| Datei | Änderung |
|---|---|
| `frontend/src/cardLayouts.ts` | **Neu:** Kartenvorlagen mit Wertfeldern (Prozent des Bildes), Schrift, Farben; `layoutFor(url)`. Vorlagen `classic-common`, `modern`, `u1l-common`. |
| `frontend/package.json` | `@fontsource/orbitron`. |
| `frontend/src/utils/cardBackground.ts` | **Neu:** Hintergrundfarbe je Wertfeld aus dem Bild (Canvas, eigener Cache-Eintrag mit `cors=1`). |
| `frontend/src/components/StatOverlay.vue` | **Neu:** Overlay deckungsgleich über dem Bild. |
| `frontend/src/components/GameCard.vue` | Overlay auf Karte und Vollbild-Ansicht. |
| `frontend/src/stores/settings.ts`, `components/SettingsDialog.vue` | Schalter `statOverlay`. |
| `devapi/src/main.rs` | Kartenbilder mit `Access-Control-Allow-Origin: *`. |
| `devapi/cards.json` | Acht Werte zum Test geändert (s.o.). |
| `frontend/src/utils/warp.ts`, `App.vue`, `style.css` | `riseFromCenter` für die Lobby nach dem Rückwärts-Warp. |

---

## Test: Spielende mit Effekten · Revanche · Warp zurück zur Lobby

**Ergebnis:**
- **Sieg „Supernova“:** Das Brett leuchtet kurz auf. Danach erscheint der Ergebnis-Kasten mit gelblich-weißen Funken und zwei Schockwellen-Ringen aus der Bildmitte. Der Titel „SIEG“ tippt sich Buchstabe für Buchstabe auf.
- **Niederlage „Systemausfall“:** Das Brett glitcht (verschobene Streifen, Farbversatz) und wird grau und dunkel. Die eigenen Handkarten fallen nach unten aus dem Bild. Der Kasten hat Scanlines, der Titel „NIEDERLAGE“ flackert kurz.
- **Unentschieden, Abbruch, Zuschauer:** neutral, ohne Effekte.
- **Inhalt:**
  - Rundenverlauf als Kästchen (gewonnen, verloren, ⛉ geblockt)
  - beste Karte (meiste gewonnene Runden)
  - bis zu 4 Highlights: Comeback, zu null, stärkster Angriff, Fähigkeiten, Runden/Dauer
- **Revanche gegen die KI:** sofort ein neues Spiel mit demselben Modus und Deck, wieder mit Warp. Aktiv, sobald das Ergebnis gespeichert ist.
- **Zur Lobby:** Warp rückwärts, die Streifen laufen bremsend in die Mitte. Die Fläche bleibt bis 72 % dunkel, erst dann wird getauscht. Die Lobby baut sich mit 180 ms Verzögerung aus der Mitte auf, während der Warp ausblendet.
- Musik während des Ergebnis-Bildschirms auf 35 %.
- Die Einstellung heißt jetzt „Animationen (Test)“ und gilt für Warp und Spielende.

| Datei | Änderung |
|---|---|
| `frontend/src/components/ResultOverlay.vue` | Neu aufgebaut: Titel, Rundenverlauf, beste Karte, Highlights, Revanche; Supernova-Fläche; Effekte nur mit Einstellung. |
| `frontend/src/views/GameView.vue` | Klassen `end-win` / `end-loss` am Brett: Glitch und Entsättigen nur auf Leisten und Abschnitten (nicht auf dem Overlay), fallende Handkarten. |
| `frontend/src/utils/warp.ts` | `playWarp({ reverse })`, `playSupernova` (Standardfarbe gelblich-weiß), `assembleFromCenter(…, startDelayMs)`. |
| `frontend/src/App.vue` | Warp auch Spiel → Lobby (nicht bei Revanche); Lobby baut sich danach auf. |
| `frontend/src/stores/game.ts` | Gesehene Karten je Basiskarte, eingesetzte Fähigkeiten, Spielbeginn. |
| `frontend/src/utils/audio.ts` | `duckMusic`: Musik weich leiser/lauter. |
| `frontend/src/stores/settings.ts`, `components/SettingsDialog.vue` | Einstellung `fx` (vorher `warp`, alter Wert wird übernommen). |

---

## Test: Warp-Übergang Lobby → Spiel

**Ergebnis:**
- Beim Spielstart ein „Hyperspace“-Effekt: Sterne strecken sich aus der Bildmitte zu Lichtstreifen, am Ende ein weißer Blitz.
- Danach fliegen die Elemente des Spielbretts nacheinander klein aus der Bildmitte an ihren Platz.
- Abschaltbar in den Einstellungen („Warp-Übergang ins Spiel (Test)“). Übersprungen im Hintergrund-Tab und bei „Bewegung reduzieren“.
- Nichts wartet auf ein Animationsende (siehe AUDIT F10). Aufgeräumt wird per Zeitgeber.

| Datei | Änderung |
|---|---|
| `frontend/src/utils/warp.ts` | **Neu:** `playWarp` (Canvas-Sternenflug), `assembleFromCenter` (Versatz zur Mitte je Element als CSS-Variable), `motionAllowed`. |
| `frontend/src/App.vue` | Angezeigter Bildschirm `shown`: Bei Lobby → Spiel bleibt die Lobby bis zum Blitz stehen, dann erscheint das Spielbrett und baut sich auf. |
| `frontend/src/style.css` | `.warp-canvas`, `.assemble` mit Keyframes. |
| `frontend/src/stores/settings.ts`, `components/SettingsDialog.vue` | Schalter `warp` (Standard an). |

---

## Rapidfire-Icon · weicherer Hover-Zoom · Musik mit Einstiegspunkt und Fade-in · Ton an/aus · Sound-Abfolge · Musik-Übergang

| Datei | Änderung |
|---|---|
| `frontend/src/modes/index.ts`, `components/GameCard.vue`, `components/BattlePanel.vue` | Rapidfire-Icon `⚡` (farbiges Emoji) → Textzeichen `↯` in Fähigkeitsfarbe. |
| `frontend/src/utils/audio.ts`, `stores/game.ts`, `views/GameView.vue`, `nginx.conf.template` | Effekte kamen zu spät: werden jetzt einmal vorgeladen und dekodiert (Web Audio) statt pro Sound ein `<audio>`-Element mit Server-Nachfrage. Eigene Fähigkeit (Rapidfire/Schild/Scan) klingt sofort beim Klick, das Server-Echo spielt sie nicht doppelt. nginx: Audiodateien 1 h cachebar (vorher `no-cache`). |
| `frontend/src/utils/audio.ts`, `public/audio/README.md` | Musikwechsel (Lobby ↔ Spiel, nächster Titel): alter Titel blendet über 1,5 s aus, während der neue lädt und sich einblendet. Ein ausblendender Titel schaltet nicht mehr selbst weiter. |
| `frontend/src/stores/game.ts`, `utils/audio.ts` | Sound-Abfolge: Der Kampf-Sound startet frühestens 0,7 s nach einem Fähigkeits-Sound (Rapidfire, Schild, Scan); der Fähigkeits-Sound wird dann kurz ausgeblendet. Vorher liefen beide gleichzeitig (Schild: dieselbe Server-Nachricht; Rapidfire: Explosion ~4 s, KI kontert nach 0,6 s). `playSfx` gibt dafür ein `SfxHandle` mit `fadeOut` zurück. |
| `frontend/src/components/SettingsDialog.vue`, `stores/settings.ts` | Einstellungen: An/Aus-Schalter für Effekte und Musik über dem jeweiligen Regler. Die Lautstärke bleibt beim Ausschalten erhalten; gespeichert als `sfxOn`/`musicOn`. |
| `frontend/src/utils/audio.ts`, `public/audio/README.md` | Musik: Playlist-Einträge auch als `{ "file", "start", "fade" }` – Einstiegspunkt (`83` oder `"1:23"`) und Einblenden (Standard 2 s, folgt der eingestellten Lautstärke). |
| `frontend/src/components/GameCard.vue` | Hover-Zoom ohne Verzögerung, Vergrößern/Verkleinern 220 ms mit derselben Kurve. Die verlassene Karte sinkt schrittweise unter die neue (`z-index` wird mit animiert), statt nach vorn zu springen. |

---

## Kartensets ein-/ausschaltbar · Deck-Editor nach Sets · Mobile-Ansicht

**Ergebnis:**
- **Kartensets:** Jede Karte trägt ihr Set (`card_set`). In `backend/settings.toml` gibt es `[sets]` mit `name = true/false`. pr0data kann das über `combat_settings.enabled_sets` überschreiben.
  - Karten aus ausgeschalteten Sets können nicht ins Deck; der Server lehnt das Speichern ab.
  - Beim Spielstart fallen sie aus dem Deck. Bleibt nichts übrig, startet das Spiel nicht und zeigt eine Meldung.
  - Karten ohne Set-Angabe (falls pr0data keins liefert) sind immer aktiv.
- **Deck-Editor:** Filter nach Set, Sortierung nach Set (mit Überschriften) oder Name. Karten aus ausgeschalteten Sets sind ausgegraut. Im Deck sind sie orange markiert, mit dem Hinweis „bitte entfernen“.
- **Mobile (Hochformat):** Das Spielbrett passt ohne Scrollen auf den Bildschirm. Die Kartengröße richtet sich nach Breite und Höhe, die Handkarten sind auf dem Handy volle Größe.
  - Langes Drücken auf eine Karte zeigt sie bildschirmfüllend, Antippen schließt.
  - Kompakte Fähigkeiten-Leiste. Gesperrte Fähigkeiten lassen sich antippen und zeigen den Grund.
  - Aufgeben-Bestätigung in eigener Zeile. Deck-Editor mit waagrechter Deckliste.
- `settings.toml` ist im Dev- und Testserver-Compose eingehängt: ändern, dann `restart backend`.

| Datei | Änderung |
|---|---|
| `backend/src/api/types.rs`, `data.rs`, `engine/card.rs`, `engine/testutil.rs`, `tests/ws.rs` | `card_set` aus der API → `CardTemplate.set` / `OwnedCard.set`. |
| `backend/src/settings.rs`, `settings.toml` | `[sets]` und `combat_settings.enabled_sets`; `Snapshot::disabled_sets`, `set_enabled`. Test. |
| `backend/src/decks.rs` | Speichern lehnt Karten aus ausgeschalteten Sets ab. Test. |
| `backend/src/hub.rs` | Beim Spielstart werden Karten aus ausgeschalteten Sets entfernt; leeres Deck → Fehler. |
| `backend/src/net/ws.rs`, `net/protocol.rs` | `collection` enthält `disabled_sets`. |
| `devapi/src/main.rs` | `card_set` in `getdeckcards` und `getusercards`. |
| `frontend/src/sets.ts` | **Neu:** Anzeigenamen und Reihenfolge der Sets. |
| `frontend/src/views/DeckEditorView.vue`, `stores/decks.ts`, `protocol.ts`, `services/connection.ts` | Set-Filter, Sortierung, Abschnitte je Set, ausgeschaltete Sets; Mobile-Layout. |
| `frontend/src/components/GameCard.vue` | Langes Drücken → Vollbild-Ansicht (Touch), feste Mobile-Größen entfernt. |
| `frontend/src/views/GameView.vue`, `components/PlayerBar.vue`, `components/AbilityBar.vue` | Mobile-Layout; Fähigkeiten mit `aria-disabled` statt `disabled` (Grund per Tippen). |
| `deploy/docker-compose.dev.yml`, `deploy/testserver/docker-compose.yml`, `deploy/testserver/README.md` | `settings.toml` eingehängt. |
| `PLAN.md` | Mobile erledigt; „Kartenwerte anpassbar (Overlay)“ unter „Später“. |

---

## KI an neue Adventure-Regeln angepasst · Plan mit offenen Punkten

**Ergebnis:**
- Die KI nutzt die Fähigkeiten jetzt aktiv: im Schnitt pro Spiel Rapidfire 3,6-mal (vorher 0,03), Scan 2,5-mal, Schild 0,6-mal.
- Die Aufholquote (Sieg nach 0:2) liegt mit den aktuellen Werten bei 3,6 %. Varianten sind gemessen, die Entscheidung ist offen (`PLAN.md` 4.1, E1).
- `PLAN.md` hat einen neuen Abschnitt 4 mit allen offenen Punkten.

| Datei | Änderung |
|---|---|
| `backend/src/bots.rs` | Scan, wenn danach Rapidfire bezahlbar bleibt. Rapidfire im Angriff, wenn der Bot hinten liegt, die Energie voll ist oder danach noch ein Schild bezahlbar bleibt. Schild nur bei Matchball, wenn der Gegner führt, oder bei voller Energie. Konter-Rapidfire entfernt. |
| `backend/src/modes/chaos.rs` | Balance-Bericht mit neuen Vergleichsvarianten (Schild 1/3, Schild nicht führend, Rapidfire +20, Energie +2/Punkt, Start 0 Energie). |
| `PLAN.md` | Simulationstabelle; neuer Abschnitt 4 „Offene Punkte und nächste Schritte“; Stand aktualisiert. |

---

## Adventure: Rapidfire nur Angriff, Schild nur Konter · Spielbrett-Feinschliff

**Ergebnis:**
- Rapidfire geht nur noch beim Angriff, Schild nur noch beim Kontern. Der Server prüft das, und die Texte sind angepasst.
- Hover-Zoom kleiner: 1,2-fach, kleine Karten 1,6-fach.
- Der zusätzliche Kartenrahmen (Seltenheitsrand, Holo-Glanz) ist weg, nur noch das Kartenbild.
- Eigene Handkarten sind 10 % kleiner, mit mehr Abstand zur Spielerleiste.
- Spielerleiste: „DU“ entfernt. Beim Überfahren von „Deck · N“ steht der Deckname, bei der KI mit Besitzer.

| Datei | Änderung |
|---|---|
| `backend/src/modes/chaos.rs` | `check_battle_ability` mit erlaubter Fähigkeit je Aktion. Angriff bietet nur `overload`, Konter nur `shield` an. Tests angepasst, neuer Test für die falsche Seite. |
| `backend/src/net/protocol.rs`, `game/actor.rs`, `hub.rs`, `data.rs`, `api/types.rs`, `game/result.rs`, `tests/ws.rs` | `deck_name` in `PlayerInfo`. Mensch: aus `user_decks`, KI: aus `getrandomdeck` (`name`, optional). |
| `frontend/src/components/AbilityBar.vue`, `modes/index.ts` | Beschreibungen und Gründe: „nur beim Angriff“ / „nur beim Kontern“. |
| `frontend/src/components/GameCard.vue` | Seltenheitsrahmen und Holo-Effekt entfernt, Zoom 1,2 / 1,6. |
| `frontend/src/components/PlayerBar.vue`, `protocol.ts`, `views/GameView.vue` | „DU“ entfernt, Deckname als Tooltip, Handkarten 90 % (`--card-base`), Abstand unten. |
| `PLAN.md` | Fähigkeiten-Tabelle und neue Simulationswerte. |

---

## Spielbrett (Desktop): größere Karten, Hover-Zoom, Scan-Werte

**Ergebnis:**
- Die Kartengröße richtet sich nach dem Fenster: `clamp(120px, min(25vh − 60px, 15vw), 320px)`. Gegnerhand und Kartenrücken skalieren mit.
- Karten werden nicht mehr beschnitten: Rahmen 2:3 statt 5:7, Bild mit `contain`.
- Hover-Zoom: Beim Überfahren mit der Maus wird die Karte an Ort und Stelle größer (1,7-fach, kleine Karten 2,4-fach). Die eigene Hand wächst nach oben, die Gegnerhand nach unten, die Tischkarte zur Mitte. Nur bei Maus, nicht bei Touch.
- Scan aktiv: Ein Klick auf eine Gegnerkarte zeigt ihre Werte zum Ansehen. Erneuter Klick oder Esc schließt das Panel.
- Das Wert-Badge sitzt jetzt an der Kartenunterkante, damit es den Namen nicht verdeckt.
- Mobile-Variante steht noch aus.

| Datei | Änderung |
|---|---|
| `frontend/src/components/GameCard.vue` | Größe über `--card-w`/`--card-w-small`, Seitenverhältnis 2:3, `object-fit: contain`, Prop `zoom` (`up`/`down`/`center`: Vergrößern per `scale` mit 120 ms Verzögerung, nur bei `hover: hover`), Lift über `--lift`, Badge unten. |
| `frontend/src/components/CardBack.vue` | Größe über `--card-back-w`, Seitenverhältnis 2:3. |
| `frontend/src/components/StatPicker.vue` | Prop `readonly`: zeigt nur die Werte, nichts wählbar. |
| `frontend/src/components/BattlePanel.vue` | Feste Kartengröße in der Seitenleiste. |
| `frontend/src/views/GameView.vue` | Kartengrößen als CSS-Variablen, breiteres Brett (1600 bzw. 1920 px), Zoom für Hand, Gegnerhand und Tisch, Gegnerkarte bei Scan anklickbar (Werte-Panel über den Aktionen), Abstand unter der Tischkarte. |

---

## devapi: echte Karten statt Dummies

**Ergebnis:**
- Die 20 Dummy-Karten sind weg. Die devapi spielt die 133 echten Karten aus `devapi/cards.json` ein.
- Jede Version einer Karte (Common, Holo, Rainbow Rare, Artwork, Gold, …) ist eine Variante derselben Basiskarte. Sie erscheint im Deck-Editor im Varianten-Auswahlfeld.
- Die Stats heißen REP, DIP, AGG, END, TAC, ACT.
- Die Kartenbilder kommen aus einem eingehängten Ordner (`CARD_IMAGES_DIR`) und liegen nicht im Repo. Ohne den Ordner gibt es weiter Platzhalterbilder.

| Datei | Änderung |
|---|---|
| `devapi/cards.json` | **Neu:** Kartenkatalog: Name, Set, Overall, Stats, Bildpfad je Version. |
| `devapi/seed.sql` | Dummy-Karten, Sammlungen und Decks entfernt. Neue Tabelle `card_variants`, `user_cards` zeigt auf die Variante, `base_cards` hat `card_set` statt `image_url`. |
| `devapi/src/main.rs` | `seed_cards`: Karten, Stats, Varianten, Sammlungen (jeder User jede Variante) und Startdecks aus `cards.json`. Alte DB ohne `card_variants` wird beim Start verworfen und neu befüllt. `/images/card/<pfad>` liefert Bilder aus `CARD_IMAGES_DIR`, aber nur Pfade aus der DB. Platzhalter liegen jetzt unter `/images/placeholder/N.svg`. `getusercards` liefert die Variante als `internal_name`. |
| `devapi/Dockerfile`, `.dockerignore` | `cards.json` ins Image, `card-images/` nicht in den Build-Kontext. |
| `deploy/docker-compose.dev.yml`, `deploy/testserver/docker-compose.yml`, `deploy/testserver/.env.example` | Bilderordner als Volume `/cards` (Pfad per `CARD_IMAGES_DIR`). |
| `.gitignore` | `devapi/card-images/`, `deploy/testserver/card-images/`. |
| `deploy/README.md`, `deploy/testserver/README.md`, `PLAN.md` | Doku zu `cards.json` und Kartenbildern. |

---

## Adventure: Expedition entfernt, Anzeige entschlackt

| Datei | Änderung |
|---|---|
| `backend/src/modes/chaos.rs`, `bots.rs`, `engine/event.rs`, `settings.toml` | Fähigkeit „Expedition“ komplett entfernt (Konfiguration, Spiellogik, Event, Bot, Tests). |
| `frontend/src/components/AbilityBar.vue`, `modes/index.ts`, `protocol.ts`, `stores/game.ts`, `views/GameView.vue`, `utils/audio.ts` | Expedition aus Leiste, Tooltip, Protokoll und Sounds entfernt. |
| `frontend/src/components/PlayerBar.vue` | „Deck · 12“ statt „Deck von … · 12 im Stapel“. |
| `frontend/src/modes/ClassicInfo.vue` | Nur noch „Runde X“ (ohne Punktziel). |
| `frontend/src/components/ResultOverlay.vue`, `stores/game.ts` | Sieg-/Niederlagen-Sound erst, wenn das Ergebnis-Overlay erscheint. Grund nur, wenn du gewonnen hast, weil der Gegner aufgegeben hat, getrennt oder inaktiv war. |

---

## Audit + Testserver (Details: `AUDIT.md`)

**Ergebnis:**
- 16 Probleme behoben: 14 im Frontend, 5 in Backend/devapi.
- Unsicherheiten und offene Punkte stehen in `AUDIT.md`.
- Neues Testserver-Paket mit HTTPS.
- Der Modus „Chaos“ heißt in der Anzeige vorläufig „Adventure“.

| Datei | Änderung |
|---|---|
| `AUDIT.md` | **Neu:** Audit-Bericht (behoben / Unsicherheiten / offen). |
| `backend/src/game/actor.rs`, `hub.rs` | Absturz-Überwachung für Spiel-Tasks (`game_crashed`); begrenzter Sendepuffer (`Outbox` mit `try_send`, Trennung bei Überlauf). |
| `backend/src/net/ws.rs` | Ratenbegrenzung (Token-Bucket + Mindestabstand für pr0data-Anfragen), `game_id` in der `session`-Nachricht. Tests. |
| `backend/src/config.rs`, `.env.example` | `EXPENSIVE_COOLDOWN_MS`. |
| `backend/src/auth/jwt.rs` | `nbf` wird geprüft. |
| `backend/src/modes/chaos.rs` | Anzeigename „Adventure“ (intern weiter `chaos`). |
| `backend/tests/ws.rs` | Tests: Drosselung, `game_id` beim Fortsetzen. |
| `frontend/src/services/connection.ts` | Abgleich nach Reconnect (veraltetes Spiel, Warteschlange), Rückkehr zur Lobby bei Spielende ohne Ergebnis, Sperre bei Fehlern aufheben. |
| `frontend/src/stores/game.ts`, `views/GameView.vue` | Doppelklick-Schutz (`waiting`), Auswahl bleibt bei fremden Updates, ungültige Fähigkeit wird abgewählt, Enter auf Buttons nicht doppelt. |
| `frontend/src/stores/session.ts`, `utils/audio.ts` | Max. 4 Meldungen; Sound-Prüfung per HEAD, jede Datei einmal. |
| `frontend/src/views/LobbyView.vue`, `DeckEditorView.vue` | KI-Auswahl zurücksetzen, Esc schließt Historie, „erneut versuchen“. |
| `frontend/nginx.conf.template` | CSP ohne `unsafe-inline`, Sicherheits-Header für `/config.js`. |
| `frontend/package-lock.json` | Sicherheitsupdates (u.a. vue 3.5.43, vite 7.3.7). |
| `devapi/src/main.rs`, `Cargo.toml` | Optionaler Passwortschutz der Login-Seite, `/health`, HTML-Escaping. |
| `deploy/testserver/*` | **Neu:** Compose mit Caddy (HTTPS), devapi, Backend, Frontend; `setup.sh`, README inkl. Gegentest mit anderem Backend. |

---

## Chaos: „Überladung“ heißt jetzt „Rapidfire“

| Datei | Änderung |
|---|---|
| `frontend/src/modes/index.ts` | Anzeigename „Rapidfire“ (Leiste, Tooltip, Kampf-Panel übernehmen ihn automatisch). |
| `backend/src/modes/chaos.rs`, `backend/src/bots.rs`, `frontend/src/components/GameCard.vue`, `StatPicker.vue`, `PLAN.md` | Kommentare, Modusbeschreibung und Doku angepasst. |

Intern heißt die Fähigkeit weiterhin `overload`, damit Protokoll und Konfiguration (`overload_cost`, `overload_bonus`) unverändert bleiben. Ältere Einträge in dieser Datei sprechen noch von „Überladung“.

---

## Chaos: 4. Fähigkeit „Expedition“

**Ergebnis:** Einmal pro Spiel, vor dem eigenen Angriff, kostenlos: zufälliges Ereignis wie in pr0game:
- Nichts gefunden 30 %
- Ressourcenfund 25 % (+2 Energie)
- Schiffsfund 10 % (+1 Karte)
- Piraten 15 % (−1 Energie)
- Aliens 12 % (Handkarte zerstört)
- Schwarzes Loch 8 % (ganze Hand weg, neu gezogen)

Serverseitig ausgewürfelt, Ergebnis als Meldung für beide Spieler. Balance bleibt gut (Startspieler 53,6 %, Wende nach 0:2 23,2 %). Im Browser getestet.

| Datei | Änderung |
|---|---|
| `backend/src/modes/chaos.rs` | Expedition (Gewichte/Werte konfigurierbar, mit Spiel-RNG), Sicherung „letzte Karte weg + Deck leer → Spielende statt Hänger“, Chancen und Werte in der View. 4 Tests (jedes Ereignis, einmal pro Spiel, Schwarzes Loch bei leerem Deck, Prozentanzeige). |
| `backend/src/engine/event.rs` | Neues Event `Expedition { seat, result }` (nur öffentliche Infos, zerstörte Karten bleiben geheim). |
| `backend/src/bots.rs` | KI geht auf Expedition, wenn sie hinten liegt. |
| `backend/settings.toml` | Expeditions-Werte und `[modes.chaos.expedition_weights]`. |
| `frontend/src/components/AbilityBar.vue` | 🚀 Expedition in der Leiste („einmal · Glück“, Chancen im Tooltip, Grund wenn nicht nutzbar). |
| `frontend/src/stores/game.ts` | Expeditions-Ergebnis als Meldung für beide („Deine Expedition: Piraten – −1 Energie“). |
| `frontend/src/modes/index.ts`, `protocol.ts`, `utils/audio.ts`, `views/GameView.vue` | Texte der Ereignisse, Typen, Sound-Platz `sfx/expedition.mp3`. |
| `frontend/public/audio/README.md` | Sound-Platz `sfx/expedition.mp3` ergänzt. |
| `PLAN.md` | Expedition in den Chaos-Regeln. |

---

## Einstellungen mit Übernehmen/Verwerfen, eckige Buttons, Einblenden ohne Hänger

| Datei | Änderung |
|---|---|
| `frontend/src/components/SettingsDialog.vue` | Entwurf statt sofortiger Änderung: **Übernehmen** speichert (nur aktiv, wenn sich etwas geändert hat), **Verwerfen**, Esc oder Klick daneben stellen den alten Stand wieder her. Lautstärken wirken beim Schieben vorläufig zum Vorhören. |
| `frontend/src/style.css` | Neue Variable `--btn-radius` (0 = eckig) für alle Buttons und Chips. Globale Einblend-Animation `.pop-in`. |
| `frontend/src/views/LobbyView.vue`, `components/AbilityBar.vue` | Eckige Modus-Kacheln, Spielen-Button, Fähigkeiten. |
| `frontend/src/components/ResultOverlay.vue`, `BattlePanel.vue`, `ToastHost.vue`, `SettingsDialog.vue`, `views/LobbyView.vue` | Aus-Animationen entfernt, nur noch Einblenden per CSS. Geschlossenes verschwindet sofort; nichts bleibt in Hintergrund-Tabs hängen (gleiche Fehlerklasse wie beim Bildschirmwechsel). |

---

## Chaos: Fähigkeiten-Leiste und sichtbare Wirkung

| Datei | Änderung |
|---|---|
| `frontend/src/components/AbilityBar.vue` | **Neu:** Alle Chaos-Fähigkeiten immer sichtbar, mit Kosten und Kurzwirkung („Hand sehen“, „+10“, „Punkt blocken“). Nicht nutzbar → ausgegraut mit Grund („nur wenn du hinten liegst“, „braucht 2 Energie“, „nur bei Angriff oder Konter“ …). Überladung/Schild lassen sich schon vor der Kartenwahl vormerken. |
| `frontend/src/views/GameView.vue` | Leiste statt einzeln auftauchender Knöpfe. |
| `frontend/src/components/StatPicker.vue` | Mit vorgemerkter Überladung: Werte als „53 → 63“. |
| `frontend/src/components/GameCard.vue` | Badge mit Überladung: alter Wert durchgestrichen, neuer Wert ⚡ violett. |
| `frontend/src/stores/game.ts`, `components/BattlePanel.vue` | Eingesetzte Fähigkeiten werden der Runde zugeordnet; das Kampf-Panel zeigt „⚡ +10“, „⛉“ bzw. „◎“ bei der jeweiligen Seite. |

---

## Chaos: Feintuning nach Feedback

| Datei | Änderung |
|---|---|
| `backend/src/modes/chaos.rs` | Standard jetzt **Schild 2** (statt 3), **Scan nur für den Zurückliegenden** (neue Option `scan_only_if_behind`, ersetzt `scan_only_if_not_leading`; bei Gleichstand kein Scan). Test dafür; Simulationsvarianten aktualisiert. |
| `backend/settings.toml`, `PLAN.md` | Werte und Simulationsergebnis angepasst (Startspieler 51,4 %, Wende nach 0:2 24,4 %). |

---

## Redesign „Space“ + Chaos-Oberfläche + Audio

**Ergebnis:** Neues Frontend-Design: minimalistisch, dunkel, Weltraum-Look, kurze Animationen. Chaos ist im Browser spielbar und getestet: Scan zeigt die Gegnerhand, Überladung auf beiden Seiten, Energie steigt und fällt korrekt. Sounds und Musik lassen sich per Datei austauschen; Musik als Playlist. Das alte Design liegt in `frontend/.old/`.

| Datei | Änderung |
|---|---|
| `frontend/src/style.css` | **Neu geschrieben:** Design-System (Farben, Radien, Tempo als Variablen), Sternenfeld als reines CSS (kein Bild, langsamer Drift), Grundbausteine `.panel`, `.label`, `.chip`, Buttons (`primary`, `ghost`, `danger`). „Bewegung reduzieren“ wird respektiert. |
| `frontend/src/main.ts`, `package.json` | Schrift „Space Grotesk“ lokal eingebunden (`@fontsource-variable/space-grotesk`, OFL); Audio-Vorladen. |
| `frontend/src/App.vue` | Sternenfeld, Bildschirmwechsel per reiner CSS-Animation (**blockiert nie**; das vorherige `out-in` hing in Hintergrund-Tabs), Musik je Bildschirm. |
| `frontend/src/views/GameView.vue` | Neu gestaltet + **Chaos-Oberfläche:** Scan-Button, Überladung/Schild als Chips zu Angriff/Konter (mit Kosten), eingesetzte Fähigkeit am Tisch, Scan-Rahmen um die offene Gegnerhand, Bonus im Wert-Badge. **Tastatur:** 1–9 Eigenschaft, Enter bestätigen, Esc abwählen. |
| `frontend/src/views/LobbyView.vue` | Neu gestaltet: Modus-Kacheln, Deck + Mensch/KI, großer Spielen-Button, Navigation oben (Decks, Historie, ⚙, Abmelden). |
| `frontend/src/views/LoginView.vue` | Neu gestaltet (Orbit-Animation). |
| `frontend/src/views/DeckEditorView.vue` | Farben auf das Design-System umgestellt. |
| `frontend/src/components/GameCard.vue` | Minimal: Bild + feiner Rand, Seltenheit als Randfarbe bzw. animierter Holo-Rand. Badge zeigt Überladungs-Bonus violett. |
| `frontend/src/components/CardBack.vue` | **Neu:** Kartenrückseite als CSS (ersetzt `card_back.png`). |
| `frontend/src/components/PlayerBar.vue` | Neu gestaltet; Chaos-Energie als leuchtende Punkte; Markierung „am Zug“. |
| `frontend/src/components/StatPicker.vue`, `BattlePanel.vue`, `ResultOverlay.vue`, `ToastHost.vue`, `SettingsDialog.vue` | Neu gestaltet. Kampf-Panel zeigt **„Geblockt“** (Schild) und ⛉ im Verlauf. Einstellungen: Effekt- und Musiklautstärke, „Nächster Titel“. |
| `frontend/src/utils/audio.ts` | **Neu**, ersetzt `sounds.ts`: Effekt-Plätze (`public/audio/sfx/<name>.mp3`, Fallback alte Sounds), **Musik-Playlists** pro Bereich über `public/audio/music/playlist.json` (der Reihe nach, Start zufällig, Schleife), Start erst nach erster Interaktion, Schutz gegen endloses Überspringen fehlender Dateien. |
| `frontend/public/audio/README.md`, `public/audio/music/playlist.json` | Anleitung und leere Playlist. |
| `frontend/src/stores/settings.ts` | Lautstärken statt An/Aus (alte Einstellung wird übernommen). |
| `frontend/src/stores/game.ts` | Sounds für Fähigkeiten und „du bist dran“. |
| `frontend/src/protocol.ts`, `modes/index.ts` | Chaos-Typen (Fähigkeiten, `blocked`, `ability_used`), Chaos im Modus-Register, Anzeige-Texte der Fähigkeiten. |
| entfernt | `utils/sounds.ts`, Saison-Themes (`config/seasons.ts`, `useSeason.ts`, `SeasonalAnimation.vue`), Hintergrund- und Saisonbilder, ungenutzte Sounds. Alles liegt in `frontend/.old/v2`. |

---

## Chaos v2 – neuer, ausbalancierter Chaos-Modus

**Ergebnis:** Chaos ist zurück, mit neuen Regeln (Details und Begründung in `PLAN.md`, „Chaos v2“): Classic + Energie (+1 pro kassiertem Punkt) + **Scan** (1), **Überladung** (1, +10) und **Schild** (3, verhindert den gegnerischen Punkt). Die Werte sind per Simulation mit je 4.000 Bot-Partien abgestimmt:
- Startspieler-Vorteil ~53 % statt ~63 % in Classic
- Aufholen nach 0:2 ~26 % statt ~16 %

| Datei | Änderung |
|---|---|
| `backend/src/modes/chaos.rs` | **Neu:** Chaos v2 auf Basis von `ClassicGame`. Alle Werte konfigurierbar. 7 Regeltests (Überladung, Deckel 99, Schild, Energie, Kosten, Scan nur für den Scanner und nur diese Runde, sichtbare Angreifer-Fähigkeit). 2 Analyse-Tests (`balance_report`, `ability_report`, mit `--ignored`). |
| `backend/src/modes/classic.rs` | Erweiterungspunkt `BattleMods` (Bonus/Schild je Seite); `blocked` im Kampf und im Protokoll; Hilfsfunktionen für Chaos `pub(crate)`. Classic-Regeln unverändert. |
| `backend/src/modes/mod.rs` | Chaos registriert; Leck-Test erlaubt die Gegnerhand nur beim Chaos-Scan, und nur für den Scanner. |
| `backend/src/engine/action.rs` | `Attack`/`Defend` mit optionaler `ability`, neue Aktion `Special { name }`; `AllowedAction` mit `abilities` bzw. `Special`. |
| `backend/src/engine/event.rs`, `engine/view.rs` | `Battle.blocked`, `RoundRecord.blocked`, neues Event `AbilityUsed`. |
| `backend/src/engine/error.rs` | Fehler `UnknownAbility`, `NotEnoughEnergy`, `AlreadyUsed`. |
| `backend/src/engine/testutil.rs` | Zufallsaktionen nutzen auch Fähigkeiten und Spezialaktionen. |
| `backend/src/bots.rs` | Bot nutzt Chaos-Fähigkeiten: Scan nur bei voller Energie, nach Scan die gezielt beste Eigenschaft, Überladung nur wenn sie den Kampf dreht, Schild nur wenn er sonst verliert. Berücksichtigt die Überladung des Angreifers. |
| `backend/src/settings.rs` | pr0data → Chaos: `enabled_modes.chaos`, `max_score`, `initial_hand_size`, `chaos.chaos_counter_bonus` (→ Überladungs-Bonus). |
| `backend/settings.toml` | Abschnitt `[modes.chaos]` mit allen Werten. |
| `devapi/seed.sql` | Chaos in den Dummy-Einstellungen aktiviert. |
| `PLAN.md` | Chaos-v2-Regeln, Simulationsergebnisse, Erkenntnisse. |

---

## Kleine Fixes – Neustart, KI-Name, Spielmodus-Meldung

| Datei | Änderung |
|---|---|
| `backend/src/session.rs` | **Neu:** Signierte Sitzungs-Tokens (HMAC-SHA256, Schlüssel aus dem JWT-Secret abgeleitet). Nichts liegt mehr im Server-Speicher → **Logins überleben einen Neustart**. Das Token wird bei jedem Fortsetzen erneuert. Tests: Fälschung, falsches Secret, Ablauf. |
| `backend/src/hub.rs` | In-Memory-Sitzungen entfernt. Neu `shutdown()`: Beim Herunterfahren werden alle Spiele sauber abgebrochen und alle Verbundenen informiert. |
| `backend/src/main.rs` | Beim Herunterfahren `hub.shutdown()` + kurze Wartezeit zum Zustellen. |
| `backend/src/net/ws.rs`, `backend/src/lib.rs` | Login/Fortsetzen über `SessionSigner`. |
| `backend/src/net/protocol.rs` | `PlayerInfo.deck_owner`, neue Nachricht `notice`. |
| `backend/src/game/actor.rs` | KI heißt „KI“, der Deck-Besitzer wird separat angezeigt (`Participant::public_info`). |
| `backend/src/game/result.rs` | Spielmodus bei KI-Spielen wieder kompatibel zur bisherigen Historie: Classic → `ai`, sonst `<modus>_ai`. `pvp_flag`/`human_id` unverändert. |
| `backend/Cargo.toml` | `hmac`, `sha2`, `base64`. |
| `backend/tests/ws.rs` | Tests: Sitzung übersteht Neustart; KI wird als „KI“ mit Deck-Besitzer angezeigt. |
| `frontend/src/protocol.ts`, `services/connection.ts` | `notice` als Hinweis-Meldung, `deck_owner`. |
| `frontend/src/components/PlayerBar.vue` | „Deck von X“ bei der KI. |
| `frontend/src/views/LobbyView.vue` | Historie zeigt `ai` / `…_ai` als passenden Modusnamen. |

Hinweis: Laufende Spiele können einen Neustart weiterhin nicht überleben (der Spielzustand liegt im Speicher), sie werden aber jetzt sauber beendet statt einfach abzureißen.

---

## Phase 7 – Deck-Editor

**Ergebnis:** Decks lassen sich in der Arena anlegen, bearbeiten und löschen, mit Besitzprüfung auf dem Server. Im Browser durchgetestet mit einem eigenen Test-User:
- kein Deck → Editor öffnen → Deck anlegen → Variante tauschen → speichern
- mit dem Deck spielen
- Deck laden, Warnung bei ungespeicherten Änderungen, löschen

| Datei | Änderung |
|---|---|
| `backend/src/decks.rs` | **Neu:** Laden/Speichern/Löschen mit Besitzprüfung. Prüfung (unit-getestet): Name nötig (max. 40 Zeichen), mindestens 1 Karte, nur eigene Karten, jede Basiskarte nur einmal (wie bisher). **Sicherheitsfix:** Der alte Server ließ das **Löschen und Ansehen fremder Decks** zu. |
| `backend/src/data.rs` | `DataSource` um Sammlung, Deck-Karten, Speichern, Löschen erweitert (pr0data `getusercards`, `getdeckcards`, `saveuserdeck`, `deletedeck`). |
| `backend/src/net/protocol.rs` | Nachrichten `get_collection`, `get_deck`, `save_deck`, `delete_deck` bzw. `collection`, `deck`, `deck_saved`, `deck_deleted`. |
| `backend/src/net/ws.rs` | Deck-Nachrichten verarbeiten; nach Speichern/Löschen wird die Deckliste neu geschickt. |
| `backend/src/lib.rs` | Modul `decks`. |
| `backend/tests/ws.rs` | Test: anlegen, laden, ändern, Regeln, fremde Decks weder ansehen/ändern/löschen, eigenes löschen. |
| `frontend/src/views/DeckEditorView.vue` | **Neu:** Links Deckliste und „Neues Deck“. Rechts Name, „Im Deck“ (Klick entfernt), Sammlung nach Basiskarte gruppiert mit Suche und Variantenwahl. Speichern ist nur aktiv, wenn es etwas zu speichern gibt; Löschen mit Rückfrage; Warnung bei ungespeicherten Änderungen. |
| `frontend/src/stores/decks.ts` | **Neu:** Bearbeitungszustand des Editors. |
| `frontend/src/protocol.ts`, `services/connection.ts` | Deck-Nachrichten. |
| `frontend/src/stores/lobby.ts`, `App.vue`, `views/LobbyView.vue` | Seite „Decks“, Link in der Lobby. Ohne Deck: „Jetzt eins erstellen“ statt Verweis auf pr0data. |
| `devapi/seed.sql` | Test-User **Claude-Test (1099)** ohne Deck, mit zwei Varianten bei 4 Karten – für automatische Tests, damit Testspieler1/2 nicht verdrängt werden. |

---

## Review-Feedback 2 – Lobby knapper

| Datei | Änderung |
|---|---|
| `frontend/src/views/LobbyView.vue` | Leere Listen zeigen nur „leer“. Modus-Kacheln zeigen nur den Namen (Classic / Supertrumpf), ohne Beschreibung. |
| `frontend/src/modes/index.ts` | Nicht mehr benötigte Kurzanleitungen (`howTo`) entfernt. |

---

## Review-Feedback 1 – Kampf-Panel, kürzere Texte, Einstellungen

| Datei | Änderung |
|---|---|
| `frontend/src/components/BattlePanel.vue` | **Neu**, ersetzt `BattleOverlay.vue`. Die letzte Runde (beide Karten, Werte, Ergebnis) und der Rundenverlauf stehen in einem Panel rechts. Auf schmalen Bildschirmen erscheint stattdessen kurz eine Leiste. Blockiert nie; kein Stau mehr, wenn die KI schnell hintereinander spielt. |
| `frontend/src/components/BattleOverlay.vue` | **Entfernt** (blockierendes Overlay; bei schnellen KI-Zügen stauten sich die Anzeigen). |
| `frontend/src/components/SettingsDialog.vue` | **Neu:** Spieler-Einstellungen: Rundenergebnis als „Automatisch / Panel / Kurze Leiste“, Sounds an/aus. |
| `frontend/src/stores/settings.ts` | **Neu:** Einstellungen, vorerst pro Gerät im Browser gespeichert. |
| `frontend/src/utils/sounds.ts` | `setMuted()` für den Sound-Schalter. |
| `frontend/src/stores/game.ts` | Statt Warteschlange nur noch „letzter Kampf“ + Zähler. |
| `frontend/src/components/GameCard.vue` | **Fix:** `played` blendete Karten komplett aus (alte Bedeutung „aus der Hand entfernt“). Dadurch fehlten die Karten in der Kampfanzeige und die offene Angriffskarte auf dem Tisch. Jetzt klare Zustände: `interactive` (klickbar), `selected`, `dimmed` (gerade nicht wählbar), sonst nur Anzeige. |
| `frontend/src/views/GameView.vue` | Kürzere Hinweise („Dein Zug“, „Kontern“, „Gegner ist dran“, „Starthand tauschen?“). **Fix:** Die eigene Supertrumpf-Karte wurde abgedunkelt. Einstellungs-Button (⚙), Platz für das Panel. |
| `frontend/src/components/ResultOverlay.vue` | „Gewonnen“ / „Verloren“ / „Unentschieden“; erscheint 1,5 s verzögert, damit die letzte Runde sichtbar bleibt. |
| `frontend/src/views/LobbyView.vue`, `frontend/src/App.vue` | Link „Einstellungen“ in der Lobby, Dialog global eingebunden. |

---

## Phase 6 – Frontend neu (Anzeige ohne Spiellogik)

**Ergebnis:** Neues, schlankes Frontend: rund 3.200 statt rund 13.800 Zeilen, inklusive der übernommenen Kartendarstellung und Saison-Themes. Es zeigt nur an, was der Server schickt. Was klickbar ist, bestimmt `view.allowed` vom Server.

Im Browser gegen den Docker-Stack getestet:
- Login über die devapi, Token verschwindet aus der URL
- komplette Classic-Partie über die Oberfläche
- Neuladen mitten im Spiel stellt das Spiel wieder her
- Zuschauen und Verlassen
- Historie

Typprüfung (`vue-tsc`), Build und ESLint sind fehlerfrei.

### Neu
| Datei | Änderung |
|---|---|
| `frontend/src/protocol.ts` | Typen des Server-Protokolls (Spiegel von `backend/src/net/protocol.rs` + Engine). |
| `frontend/src/services/connection.ts` | WebSocket auf gleicher Origin (`/ws`).<br>JWT aus `?userToken=` wird einmal gesendet und sofort aus der URL entfernt, nie gespeichert. Gespeichert wird nur die Server-Session-ID.<br>Automatischer Reconnect mit wachsender Pause, auch beim Wechsel zurück in den Tab bzw. wieder online.<br>Abgelehnte Anmeldung → Login-Seite statt Endlosschleife. |
| `frontend/src/stores/session.ts` | User, Decks, Modi, Verbindungsstatus, Meldungen; zuletzt gewähltes Deck und Modus werden gemerkt. |
| `frontend/src/stores/lobby.ts` | Warteschlange, laufende Spiele, Suchstatus, Historie. |
| `frontend/src/stores/game.ts` | Aktuelles Spiel = letzte Server-View. Ältere Versionen werden verworfen. Events nur für Kampf-Anzeige und Sounds. |
| `frontend/src/views/LoginView.vue` | „Anmelden“ (Link aus Laufzeit-Config) bzw. Hinweis, wenn ein anderer Tab übernommen hat. |
| `frontend/src/views/LobbyView.vue` | Simpel: 1. Modus-Kachel, 2. Deck + Mensch/KI, großer „Spielen“-Button. Daneben laufende Spiele (Zuschauen) und Warteschlange. Historie als Dialog. |
| `frontend/src/views/GameView.vue` | Ein Spielbrett für Spieler **und** Zuschauer. Hinweiszeile sagt immer, was zu tun ist. Mulligan, Angriff (Karte → Eigenschaft), Kontern, Supertrumpf-Auswahl, Aufgeben mit Rückfrage. |
| `frontend/src/components/PlayerBar.vue` | Name, Avatar, Punkte/Karten, Deck/Hand, „am Zug“-Markierung, Verbindungsabbruch mit Countdown. |
| `frontend/src/components/StatPicker.vue` | Eigenschaft wählen (Name + Wert). |
| `frontend/src/components/BattleOverlay.vue` | Kampfanzeige nacheinander, per Klick überspringbar; rein dekorativ, der Spielstand dahinter ist schon aktuell. |
| `frontend/src/components/ResultOverlay.vue` | Sieg/Niederlage/Unentschieden mit Grund, „Zur Lobby“. |
| `frontend/src/components/ToastHost.vue` | Fehler- und Infomeldungen. |
| `frontend/src/modes/` | Modus-Registry fürs UI (Punkte-Beschriftung, Kopfzeilen-Info, Kurzanleitung). Ohne Eintrag funktioniert ein Modus trotzdem. |
| `README.md` | Überblick, Schnellstart, Tests. |
| `frontend/src/runtimeConfig.ts`, `frontend/public/config.js` | Laufzeit-Konfiguration (`loginUrl`), damit ein Image für alle Umgebungen reicht. |

### Geändert
| Datei | Änderung |
|---|---|
| `frontend/src/components/GameCard.vue` | Auf neues Kartenformat umgestellt; Seltenheits-Effekte unverändert. Neu: `small`, `disabled`, bedienbar per Tastatur/Screenreader (`role=button`). |
| `frontend/src/App.vue` | Nur noch Bildschirmwahl (Login / Lobby / Spiel), Hinweis-Leiste bei Verbindungsabbruch. |
| `frontend/src/style.css` | Farb-Variablen und Grundstil für Buttons. |
| `frontend/src/env.d.ts`, `frontend/.env.example` | `VITE_WS_URL` optional (Standard: gleiche Origin). |
| `frontend/index.html` | Lädt `/config.js`, `referrer=no-referrer`, Zoomen wieder erlaubt. |
| `frontend/vite.config.ts` | Dev-Proxy `/ws` → `localhost:8080` (wie nginx im Image). |
| `frontend/nginx.conf.template`, `frontend/Dockerfile` | `/config.js` aus `LOGIN_URL`. |
| `deploy/docker-compose.dev.yml`, `deploy/stack.yml` | `LOGIN_URL` (Dev: devapi, Prod: pr0data). |
| `backend/src/net/ws.rs` | **Fix:** Historie zeigte KI-Spiele anderer User, wenn die KI mit dem eigenen Deck spielte. Bei KI-Spielen zählt jetzt `human_id`. |
| `backend/tests/ws.rs` | Test für den Historien-Fix. |

### Entfernt
| Datei | Grund |
|---|---|
| `frontend/src/stores/gameStore.ts` (1766 Zeilen), `services/websocket.ts`, `types/game.ts` | Ersetzt durch Stores + `connection.ts` + `protocol.ts`; enthielt Spiellogik (u. a. erratene Zuschauer-Kämpfe). |
| `frontend/src/views/SpectatorView.vue`, alte `GameView.vue`, `LobbyView.vue`, `ResultView.vue` | Ersetzt (Zuschauer nutzen dasselbe Spielbrett). |
| `frontend/src/components/*` (24 Dateien) | Ersetzt oder nicht mehr nötig. Chaos-Animationen kommen mit dem Chaos-Rework zurück. |
| `frontend/src/views/DeckEditorView.vue`, `components/MatchHistory.vue` | Deck-Editor folgt in Phase 7; Historie ist jetzt ein kleiner Dialog in der Lobby. |
| `frontend/src/utils/cardHelpers.ts`, `stores/counter.ts` | Nicht mehr benötigt. |

Unverändert übernommen: Saison-Themes (`config/seasons.ts`, `useSeason.ts`, `SeasonalAnimation.vue`), Sounds, Logger, Bilder.

---

## Phase 4 + 5 – Docker, Swarm Secrets, Deployment

**Ergebnis:** Der Dev-Stack startet mit `docker compose` (devapi + Backend + Frontend). Ein komplettes Supertrumpf-Spiel lief durch den Stack: nginx-Proxy, Origin-Prüfung, Backend, devapi. Der Produktions-Stack für Swarm ist geprüft (`docker stack config`), Swarm selbst wurde lokal nicht aktiviert.
Phase 4 (Supertrumpf + KI) war schon mit Phase 1/3 erledigt.

| Datei | Änderung |
|---|---|
| `backend/Dockerfile` | **Neu:** Rust-Build → distroless, non-root, Healthcheck. Secrets nur als `/run/secrets/*`. |
| `backend/.dockerignore`, `devapi/.dockerignore`, `frontend/.dockerignore` | **Neu:** Build-Artefakte und `.env` bleiben aus den Images. |
| `backend/src/main.rs` | Unterbefehl `healthcheck` für Docker (Image hat kein curl). Erstes Laden der Einstellungen mit 5 Versuchen (pr0data/devapi evtl. noch nicht bereit). |
| `backend/src/settings.rs` | `refresh` gibt zurück, ob neu geladen wurde. |
| `devapi/Dockerfile` | **Neu:** nur für Entwicklung. |
| `frontend/Dockerfile` | **Neu:** Vite-Build → nginx (non-root). |
| `frontend/nginx.conf.template` | **Neu:** Auslieferung, `/ws`-Proxy zum Backend (gleiche Origin, kein CORS), Sicherheits-Header (`Referrer-Policy: no-referrer` gegen Token-Leck über die URL, CSP, nosniff, Frame-Schutz). `/admin` wird nicht weitergeleitet. |
| `deploy/docker-compose.dev.yml` | **Neu:** Dev-Stack mit Datei-Secrets aus `deploy/dev-secrets/`. |
| `deploy/stack.yml` | **Neu:** Produktions-Stack für Swarm: externe Secrets, `settings.toml` als Config, Backend genau 1 Instanz, Pflichtvariable `PUBLIC_ORIGIN`. |
| `deploy/dev-setup.sh` | **Neu:** erzeugt zufällige Dev-Secrets. |
| `deploy/create-secrets.sh` | **Neu:** legt Swarm-Secrets an bzw. rotiert sie; die Werte werden verdeckt abgefragt (nicht in der Shell-History). |
| `deploy/build.sh` | **Neu:** baut die Images mit dem Git-Commit als Tag. |
| `deploy/README.md` | **Neu:** Anleitung für Dev, Swarm (inkl. Autolock), Rotation, Admin, Einstellungen. |

---

## Phase 3 – Server über WebSocket spielbar

**Ergebnis:** Classic und Supertrumpf sind über das Netzwerk spielbar, gegen Menschen und gegen die KI. Getestet mit 7 Integrationstests (echte WebSocket-Clients) und einem Ende-zu-Ende-Spiel gegen die devapi.

### Neu
| Datei | Änderung |
|---|---|
| `backend/src/config.rs` | Konfiguration aus ENV. Secrets nur aus Dateien (`*_FILE`), kein Fallback, kein Klartext-ENV. Typ `Secret` zeigt in Logs nur `***`. Fehlt ein Secret → Start bricht mit klarer Meldung ab. |
| `backend/src/settings.rs` | Spieleinstellungen in drei Schichten: Standardwerte → `settings.toml` → pr0data `/api/getsettings` (hat Vorrang, Feld für Feld). Werden regelmäßig neu geladen; bei Fehlern bleibt der letzte gültige Stand. Übersetzt das pr0data-Format in die Modus-Konfiguration. |
| `backend/src/data.rs` | Schnittstelle `DataSource` (Decks, Karten, Bot-Deck, Ergebnisse, Historie, Settings) + pr0data-Umsetzung. Wandelt pr0data-Karten in Engine-Karten um (Werte als String oder Zahl). |
| `backend/src/bots.rs` | KI als Gegnertyp für alle Modi. Sieht nur ihre eigene gefilterte View (kann nicht schummeln). Test: Bot gegen Bot beendet jedes Spiel. |
| `backend/src/hub.rs` | Zentrale Verwaltung: Online-User, Sessions, Warteschlange, Matchmaking, laufende Spiele, Zuschauer, Lobby-Broadcast. Prüft, dass das gewählte Deck dem User gehört (alter Code tat das nicht). Zweiter Login ersetzt die alte Verbindung. |
| `backend/src/game/actor.rs` | Ein Task pro Spiel, besitzt den Zustand allein. Versionierte Views an alle, Disconnect-Frist mit Countdown, Inaktivitäts-Watchdog, Bot-Züge, **ein** Weg für jedes Spielende, Ergebnis-Meldung mit Retry. Abgelehnte Aktion → Fehler + aktueller Stand (Resync). |
| `backend/src/game/result.rs` | Spielende → pr0data-`GameResult` (bisheriges Format inkl. Rundenprotokoll). Unentschieden/Abbruch werden wie bisher nicht gemeldet. |
| `backend/src/net/protocol.rs` | Neues Protokoll (Client ↔ Server). Kein `session_token` mehr pro Nachricht. |
| `backend/src/net/ws.rs` | WebSocket: Login per JWT oder Session-ID, Ping/Pong, Nachrichten an den Hub. Optionaler Origin-Check. Der API-Token aus dem JWT wird nicht gespeichert. |
| `backend/tests/ws.rs` | Integrationstests: komplettes PvP-Spiel, Resume nach Abbruch, Aufgabe, Disconnect-Frist, Zuschauer, fremdes Deck, ungültiger Login, zweiter Login. |
| `backend/settings.toml` | Fallback-Spieleinstellungen. |

### Geändert
| Datei | Änderung |
|---|---|
| `backend/src/main.rs` | Start: Config + Secrets laden, Settings von pr0data holen, Hub starten, Hintergrund-Tasks (Settings-Refresh, Session-Aufräumen), sauberes Herunterfahren. |
| `backend/src/lib.rs` | Module, `App`-Zustand, Router: `/ws`, `/health`, `/admin/status`, `/admin/games/:id/abort` (Admin nur mit `Bearer ADMIN_TOKEN`, eigenes Secret). |
| `backend/src/api/client.rs` | Neu geschrieben: ein generisches GET/POST, Key-Header an einer Stelle, Key nie im Log. |
| `backend/src/api/types.rs` | Auf benötigte pr0data-Typen reduziert, `RoundLog` hierher verschoben. |
| `backend/src/api/mod.rs` | Exporte angepasst. |
| `backend/src/auth/jwt.rs` | Nur Clippy-Kleinigkeit; Prüfung unverändert (HS256, iss/aud = API-URL). |
| `backend/src/engine/outcome.rs` | Neuer Endgrund `Inactivity`. |
| `backend/Cargo.toml` | Paket umbenannt (`pr0_arena`), unbenutzte Abhängigkeiten entfernt (`tower-http`, `dashmap`, `uuid`, `once_cell`), `toml` + `thiserror` neu, `tokio-tungstenite` für Tests. |
| `backend/.env.example` | Neu geschrieben: nur nicht geheime Werte und `*_FILE`-Pfade. |
| `.gitignore` | IDE-Ordner (`.idea/`, `.vscode/`) ignoriert; `.idea/` war versehentlich committet und ist wieder aus Git entfernt (Dateien bleiben lokal). |

### Entfernt
| Datei | Grund |
|---|---|
| `backend/src/api/endpoints.rs` | Ersetzt durch `data.rs` (enthielt u. a. nie genutzte „hypothetische“ Endpunkte). |
| `backend/env.example`, `backend/.settings.example.json` | Ersetzt durch `.env.example` + `settings.toml`. |

### Lokal, nicht im Repo (gitignored)
| Datei | Inhalt |
|---|---|
| `backend/.env` | Lokale Konfiguration gegen devapi. |
| `deploy/dev-secrets/*` | Dummy-Secrets passend zur devapi. |

---

## devapi – Dummy-pr0data (Commits `a01da8c`, `f41f414`)

| Datei | Änderung |
|---|---|
| `devapi/Cargo.toml` | Neues Projekt (axum, SQLite, JWT). |
| `devapi/src/main.rs` | Nachbau aller vom Arena-Server genutzten pr0data-Endpunkte inkl. `getsettings`, Dummy-Login mit echten JWTs + Weiterleitung ans Frontend, SVG-Platzhalterbilder. |
| `devapi/seed.sql` | 2 Test-User, 20 Karten mit 5 Eigenschaften, je 1 Deck mit 15 Karten, Spieleinstellungen. |
| `PLAN.md` | Abschnitt 1.9 (devapi) ergänzt. |
| `.gitignore` | `devapi/target/` ergänzt. |

---

## Phase 1 + 2 – Spiel-Engine (Commit `fdad1db`)

| Datei | Änderung |
|---|---|
| `backend/src/engine/*` | **Neu:** reine Spiellogik ohne IO. `table.rs` (gemeinsame Bausteine), `view.rs` (serverseitiger Sichtfilter), `event.rs` (nur öffentliche Infos), `action.rs`, `card.rs` (zufällige Karten-IDs pro Spiel), `outcome.rs`, `error.rs`, `game.rs` (Traits), `testutil.rs`. |
| `backend/src/modes/classic.rs` | **Neu:** Classic-Regeln wie bisher; prüft jetzt, ob die Eigenschaft auf der Karte existiert. |
| `backend/src/modes/supertrumpf.rs` | **Neu:** Supertrumpf-Regeln (oberste Karte, Gewinner nimmt beide, Mittelstapel, Rundenlimit). |
| `backend/src/modes/mod.rs` | **Neu:** Modus-Registry (neuer Modus = 1 Datei + 1 Zeile), Tests mit 600 Zufallspartien. |
| `backend/src/{actions,ai,handlers,messages,models,modes(alt),services}/`, `config.rs` (alt) | **Entfernt** – alter Code, in der Git-Historie erhalten. |

---

## Phase 0 – Struktur (Commit `5da9d64`)

| Datei | Änderung |
|---|---|
| `pr0_arena-master/` → `frontend/` | umbenannt |
| `pr0_arena_wss-master/` → `backend/` | umbenannt |
| `pr0game_arena_server-master/` | gelöscht (veraltetes Backend) |
| `.gitignore`, `.gitattributes` | neu (Secrets/Build ignorieren, LF-Zeilenenden) |
| `PLAN.md` | Umbauplan |
