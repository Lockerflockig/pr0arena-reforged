-- Dummy-Daten für die lokale Entwicklung. Wird beim Start einer leeren DB eingespielt.
-- Änderungen hier → Container neu starten (bzw. DB-Datei löschen).
-- Karten, Sammlungen und Startdecks kommen aus cards.json (siehe seed_cards in main.rs).

CREATE TABLE users (
    id       INTEGER PRIMARY KEY,
    username TEXT NOT NULL,
    avatar   TEXT NOT NULL,
    token    TEXT NOT NULL UNIQUE, -- API-Token des Users (steht im JWT, wie bei pr0data)
    login_key TEXT UNIQUE          -- persönlicher Login-Link /l/<login_key> (vom Admin herausgegeben)
);
CREATE TABLE base_cards (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    card_set TEXT NOT NULL         -- classic, allstars, u1l, u6heroes, unbreakable_bonds
);
CREATE TABLE base_card_stats (
    base_card_id INTEGER NOT NULL REFERENCES base_cards(id),
    unit         TEXT NOT NULL,
    value        INTEGER NOT NULL,
    PRIMARY KEY (base_card_id, unit)
);
CREATE TABLE card_variants (        -- Versionen einer Basiskarte (common, rainbow_rare_holo, artwork, ...)
    id           INTEGER PRIMARY KEY,
    base_card_id INTEGER NOT NULL REFERENCES base_cards(id),
    variant      TEXT NOT NULL,
    image_path   TEXT NOT NULL         -- relativ zu CARD_IMAGES_DIR
);
CREATE TABLE user_cards (           -- Karten-Exemplare im Besitz eines Users
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id),
    variant_id INTEGER NOT NULL REFERENCES card_variants(id)
);
CREATE TABLE decks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users(id),
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE deck_cards (
    deck_id      INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    user_card_id INTEGER NOT NULL REFERENCES user_cards(id),
    PRIMARY KEY (deck_id, user_card_id)
);
CREATE TABLE match_results (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    fought_at TEXT NOT NULL DEFAULT (datetime('now')),
    payload  TEXT NOT NULL          -- GameResult als JSON, so wie vom Arena-Server geschickt
);

INSERT INTO users (id, username, avatar, token) VALUES
    (1001, 'Testspieler1', '', 'dev-user-token-1001'),
    (1002, 'Testspieler2', '', 'dev-user-token-1002'),
    -- Für automatische Tests (z.B. durch Claude), damit Testspieler1/2 nicht verdrängt werden. Hat bewusst kein Deck.
    (1099, 'Claude-Test', '', 'dev-user-token-1099');

-- Spieleinstellungen im Format von /api/getsettings (pr0data).
-- Hier ändern, um z.B. max_score oder aktive Modi lokal zu testen.
CREATE TABLE settings (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    payload TEXT NOT NULL
);
INSERT INTO settings (id, payload) VALUES (1, '{
  "sitename": "pr0game Arena (dev)",
  "logo": "",
  "combat_settings": {
    "max_score": 5,
    "initial_hand_size": 3,
    "turn_time_limit": 30,
    "enabled_modes": { "classic": true, "ai": true, "chaos": true, "supertrumpf": true },
    "supertrumpf": { "max_rounds": 60 }
  }
}');
