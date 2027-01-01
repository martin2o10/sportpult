-- Was der Nutzer bei einzelnen Uebungen festgelegt hat. Gilt fuer jeden Plan.
-- name: wie im Plan. gesperrt: "Mag ich nicht". Die Werte gelten "ab jetzt immer".
CREATE TABLE uebung_wunsch (
    name TEXT PRIMARY KEY COLLATE NOCASE,
    gesperrt INTEGER NOT NULL DEFAULT 0,
    saetze INTEGER,
    wiederholungen TEXT,
    gewicht_kg REAL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Schwachstellen sind Gesundheitsangaben. Sie bleiben auf dem PC und gehen nur
-- mit eigener Erlaubnis in den Auftrag an die KI.
CREATE TABLE schwachstelle (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    stelle TEXT NOT NULL,
    -- "schmerz", "krampf", "schwaeche" oder "steif"
    art TEXT NOT NULL,
    -- Sportarten und Anlaesse als JSON-Listen, leer heisst immer
    sportarten TEXT NOT NULL DEFAULT '[]',
    wann TEXT NOT NULL DEFAULT '[]',
    staerke INTEGER NOT NULL CHECK (staerke BETWEEN 1 AND 3),
    notiz TEXT,
    -- Ab dann fragt die App nicht mehr danach
    beendet_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Antwort nach einer passenden Einheit: 0 nicht gespuert bis 3 stark.
CREATE TABLE schwachstelle_eintrag (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    schwachstelle_id INTEGER NOT NULL REFERENCES schwachstelle (id) ON DELETE CASCADE,
    activity_id INTEGER REFERENCES activity (id) ON DELETE SET NULL,
    datum TEXT NOT NULL,
    wie INTEGER NOT NULL CHECK (wie BETWEEN 0 AND 3),
    UNIQUE (schwachstelle_id, activity_id)
);
