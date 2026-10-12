# Audio

Eigene Dateien hier ablegen – fehlende Dateien werden still übersprungen.

**Ohne Neubau:** Im Dev-Panel (`/dev` → Assets) lassen sich Musik, Soundeffekte und ein Hintergrundbild
hochladen und zuordnen. Diese Zuordnung hat Vorrang vor den Dateien hier und gilt sofort für alle Spieler.

| Datei | Wann |
|---|---|
| `music/*.mp3` + `music/playlist.json` | Musik-Playlists, siehe unten |
| `sfx/click.mp3` | Buttons in der Lobby |
| `sfx/select.mp3` | Karte / Eigenschaft gewählt |
| `sfx/match.mp3` | Spiel gefunden |
| `sfx/turn.mp3` | du bist am Zug |
| `sfx/battle.mp3` | Runde aufgelöst |
| `sfx/win.mp3`, `sfx/loss.mp3` | Spielende |
| `sfx/scan.mp3`, `sfx/shield.mp3` | Chaos-Fähigkeiten (Rapidfire hat keinen Sound) |

Solange eine Datei fehlt, wird – falls vorhanden – der alte Sound aus `public/sounds/` genutzt.
Lautstärken stellt jeder Spieler in den Einstellungen ein.

## Musik-Playlists

Titel in `music/` ablegen und in `music/playlist.json` eintragen:

```json
{
  "lobby": [
    "space-ambient.mp3",
    { "file": "nebula.mp3", "start": "1:23", "fade": 4 }
  ],
  "game": ["battle-1.mp3", "battle-2.mp3"]
}
```

Ein Eintrag ist entweder nur der Dateiname oder ein Objekt mit:

| Feld | Bedeutung | Standard |
|---|---|---|
| `file` | Dateiname im Ordner `music/` | – |
| `start` | Einstiegspunkt: Sekunden (`83`) oder `"m:ss"` / `"h:mm:ss"` (`"1:23"`). Gilt bei jedem Abspielen des Titels. Liegt er hinter dem Ende, startet der Titel von vorn. | `0` |
| `fade` | Einblenden in Sekunden, `0` = aus | `2` |

- Jeder Titel wird beim Start eingeblendet (Standard 2 Sekunden).
- Beim Wechsel (Lobby → Spiel, Spiel → Lobby, „Nächster Titel“) wird der alte Titel über 1,5 Sekunden ausgeblendet, während der neue schon lädt.
- Die Titel laufen nacheinander, Start bei einem zufälligen Titel, danach wieder von vorn.
- Eine leere Liste bedeutet: `lobby.mp3` bzw. `game.mp3` wird genutzt, falls vorhanden.
- Änderungen gelten nach einem Neuladen der Seite, ein Neubau ist nicht nötig. Im Docker-Image muss das Frontend allerdings neu gebaut werden, weil die Dateien im Image liegen.
- Bitte nur Musik mit passender Lizenz verwenden (z.B. CC0/CC-BY, CC-BY mit Namensnennung).
