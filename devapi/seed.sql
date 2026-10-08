-- Dummy-Daten für die lokale Entwicklung. Wird beim Start einer leeren DB eingespielt.
-- Änderungen hier → Container neu starten (bzw. DB-Datei löschen).

CREATE TABLE users (
    id       INTEGER PRIMARY KEY,
    username TEXT NOT NULL,
    avatar   TEXT NOT NULL,
    token    TEXT NOT NULL UNIQUE  -- API-Token des Users (steht im JWT, wie bei pr0data)
);
CREATE TABLE base_cards (
    id        INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    image_url TEXT NOT NULL        -- relativ; die devapi setzt ihre PUBLIC_URL davor
);
CREATE TABLE base_card_stats (
    base_card_id INTEGER NOT NULL REFERENCES base_cards(id),
    unit         TEXT NOT NULL,
    value        INTEGER NOT NULL,
    PRIMARY KEY (base_card_id, unit)
);
CREATE TABLE user_cards (           -- Karten-Exemplare im Besitz eines Users
    id           INTEGER PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id),
    base_card_id INTEGER NOT NULL REFERENCES base_cards(id)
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

INSERT INTO base_cards (id, name, image_url) VALUES
    (1, 'Admin-Kohlrabi', '/images/card/1.svg'),
    (2, 'Bendermann', '/images/card/2.svg'),
    (3, 'Mittelschicht-Max', '/images/card/3.svg'),
    (4, 'Neuling-Nina', '/images/card/4.svg'),
    (5, 'Moderator Momo', '/images/card/5.svg'),
    (6, 'Spender-Spiri', '/images/card/6.svg'),
    (7, 'Fliesentisch', '/images/card/7.svg'),
    (8, 'Veteran-Vroni', '/images/card/8.svg'),
    (9, 'Lurker-Lutz', '/images/card/9.svg'),
    (10, 'Repost-Rudi', '/images/card/10.svg'),
    (11, 'Benis-Bernd', '/images/card/11.svg'),
    (12, 'Gebannter Gustav', '/images/card/12.svg'),
    (13, 'Kommentar-Kai', '/images/card/13.svg'),
    (14, 'Upvote-Uwe', '/images/card/14.svg'),
    (15, 'Tag-Tanja', '/images/card/15.svg'),
    (16, 'Nachtschicht-Nils', '/images/card/16.svg'),
    (17, 'Fragezeichen-Frank', '/images/card/17.svg'),
    (18, 'Sauce-Susi', '/images/card/18.svg'),
    (19, 'Kek-Kevin', '/images/card/19.svg'),
    (20, 'Wichtel-Willi', '/images/card/20.svg');

INSERT INTO base_card_stats (base_card_id, unit, value) VALUES
    (1, 'Reputation', 86),
    (1, 'Diplomatie', 19),
    (1, 'Angriff', 8),
    (1, 'Verteidigung', 99),
    (1, 'Tempo', 40),
    (2, 'Reputation', 36),
    (2, 'Diplomatie', 33),
    (2, 'Angriff', 22),
    (2, 'Verteidigung', 99),
    (2, 'Tempo', 18),
    (3, 'Reputation', 91),
    (3, 'Diplomatie', 99),
    (3, 'Angriff', 74),
    (3, 'Verteidigung', 16),
    (3, 'Tempo', 80),
    (4, 'Reputation', 59),
    (4, 'Diplomatie', 9),
    (4, 'Angriff', 8),
    (4, 'Verteidigung', 16),
    (4, 'Tempo', 32),
    (5, 'Reputation', 34),
    (5, 'Diplomatie', 69),
    (5, 'Angriff', 82),
    (5, 'Verteidigung', 8),
    (5, 'Tempo', 76),
    (6, 'Reputation', 30),
    (6, 'Diplomatie', 96),
    (6, 'Angriff', 88),
    (6, 'Verteidigung', 94),
    (6, 'Tempo', 74),
    (7, 'Reputation', 58),
    (7, 'Diplomatie', 33),
    (7, 'Angriff', 62),
    (7, 'Verteidigung', 80),
    (7, 'Tempo', 40),
    (8, 'Reputation', 5),
    (8, 'Diplomatie', 25),
    (8, 'Angriff', 94),
    (8, 'Verteidigung', 59),
    (8, 'Tempo', 48),
    (9, 'Reputation', 40),
    (9, 'Diplomatie', 24),
    (9, 'Angriff', 32),
    (9, 'Verteidigung', 48),
    (9, 'Tempo', 18),
    (10, 'Reputation', 16),
    (10, 'Diplomatie', 53),
    (10, 'Angriff', 17),
    (10, 'Verteidigung', 50),
    (10, 'Tempo', 49),
    (11, 'Reputation', 82),
    (11, 'Diplomatie', 38),
    (11, 'Angriff', 10),
    (11, 'Verteidigung', 98),
    (11, 'Tempo', 63),
    (12, 'Reputation', 73),
    (12, 'Diplomatie', 20),
    (12, 'Angriff', 53),
    (12, 'Verteidigung', 15),
    (12, 'Tempo', 75),
    (13, 'Reputation', 42),
    (13, 'Diplomatie', 85),
    (13, 'Angriff', 84),
    (13, 'Verteidigung', 51),
    (13, 'Tempo', 78),
    (14, 'Reputation', 29),
    (14, 'Diplomatie', 95),
    (14, 'Angriff', 13),
    (14, 'Verteidigung', 10),
    (14, 'Tempo', 89),
    (15, 'Reputation', 34),
    (15, 'Diplomatie', 42),
    (15, 'Angriff', 15),
    (15, 'Verteidigung', 34),
    (15, 'Tempo', 17),
    (16, 'Reputation', 53),
    (16, 'Diplomatie', 40),
    (16, 'Angriff', 63),
    (16, 'Verteidigung', 86),
    (16, 'Tempo', 51),
    (17, 'Reputation', 25),
    (17, 'Diplomatie', 52),
    (17, 'Angriff', 50),
    (17, 'Verteidigung', 31),
    (17, 'Tempo', 90),
    (18, 'Reputation', 39),
    (18, 'Diplomatie', 94),
    (18, 'Angriff', 92),
    (18, 'Verteidigung', 87),
    (18, 'Tempo', 14),
    (19, 'Reputation', 82),
    (19, 'Diplomatie', 86),
    (19, 'Angriff', 26),
    (19, 'Verteidigung', 73),
    (19, 'Tempo', 98),
    (20, 'Reputation', 36),
    (20, 'Diplomatie', 25),
    (20, 'Angriff', 64),
    (20, 'Verteidigung', 53),
    (20, 'Tempo', 39);

-- Jeder User besitzt alle 20 Karten: User 1001 → Exemplare 1-20, User 1002 → 21-40
INSERT INTO user_cards (id, user_id, base_card_id) VALUES
    (1, 1001, 1),
    (2, 1001, 2),
    (3, 1001, 3),
    (4, 1001, 4),
    (5, 1001, 5),
    (6, 1001, 6),
    (7, 1001, 7),
    (8, 1001, 8),
    (9, 1001, 9),
    (10, 1001, 10),
    (11, 1001, 11),
    (12, 1001, 12),
    (13, 1001, 13),
    (14, 1001, 14),
    (15, 1001, 15),
    (16, 1001, 16),
    (17, 1001, 17),
    (18, 1001, 18),
    (19, 1001, 19),
    (20, 1001, 20),
    (21, 1002, 1),
    (22, 1002, 2),
    (23, 1002, 3),
    (24, 1002, 4),
    (25, 1002, 5),
    (26, 1002, 6),
    (27, 1002, 7),
    (28, 1002, 8),
    (29, 1002, 9),
    (30, 1002, 10),
    (31, 1002, 11),
    (32, 1002, 12),
    (33, 1002, 13),
    (34, 1002, 14),
    (35, 1002, 15),
    (36, 1002, 16),
    (37, 1002, 17),
    (38, 1002, 18),
    (39, 1002, 19),
    (40, 1002, 20);

INSERT INTO decks (id, user_id, name) VALUES
    (1, 1001, 'Starterdeck Testspieler1'),
    (2, 1002, 'Starterdeck Testspieler2');

-- Claude-Test besitzt Karte 1-20 in zwei Varianten (Exemplare 41-60 Common, 61-64 Holo von Basis 1-4)
INSERT INTO user_cards (id, user_id, base_card_id) VALUES
    (41, 1099, 1),
    (42, 1099, 2),
    (43, 1099, 3),
    (44, 1099, 4),
    (45, 1099, 5),
    (46, 1099, 6),
    (47, 1099, 7),
    (48, 1099, 8),
    (49, 1099, 9),
    (50, 1099, 10),
    (51, 1099, 11),
    (52, 1099, 12),
    (53, 1099, 13),
    (54, 1099, 14),
    (55, 1099, 15),
    (56, 1099, 16),
    (57, 1099, 17),
    (58, 1099, 18),
    (59, 1099, 19),
    (60, 1099, 20),
    (61, 1099, 1),
    (62, 1099, 2),
    (63, 1099, 3),
    (64, 1099, 4);

-- Deck 1: Karten 1-15, Deck 2: Karten 6-20 (Überschneidung gewollt)
INSERT INTO deck_cards (deck_id, user_card_id) VALUES
    (1, 1),
    (1, 2),
    (1, 3),
    (1, 4),
    (1, 5),
    (1, 6),
    (1, 7),
    (1, 8),
    (1, 9),
    (1, 10),
    (1, 11),
    (1, 12),
    (1, 13),
    (1, 14),
    (1, 15),
    (2, 26),
    (2, 27),
    (2, 28),
    (2, 29),
    (2, 30),
    (2, 31),
    (2, 32),
    (2, 33),
    (2, 34),
    (2, 35),
    (2, 36),
    (2, 37),
    (2, 38),
    (2, 39),
    (2, 40);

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
    "enabled_modes": { "classic": true, "ai": true, "chaos": false, "supertrumpf": true },
    "supertrumpf": { "max_rounds": 60 }
  }
}');
