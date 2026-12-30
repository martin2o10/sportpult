-- Migration 0009: genaue Sportart, Loeschmarkierung und Originaldateien.

-- Sportart, wie die Quelle sie nennt (z. B. gravel_cycling, yoga). sport_type
-- bleibt die grobe Einteilung fuer Vereinigung und Analyse.
ALTER TABLE activity ADD COLUMN source_sport TEXT;

-- Seit wann die Quelle die Aktivitaet nicht mehr liefert. Die App loescht
-- dann nichts von selbst: sie ist auch die Sicherung des Nutzers.
ALTER TABLE activity_source_link ADD COLUMN missing_since TEXT;

-- Lokal gesicherte Originaldateien (z. B. FIT im ZIP von Garmin).
CREATE TABLE original_file (
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    -- relativ zum Sicherungsordner; NULL, wenn die Quelle keine Datei hat
    -- (z. B. von Hand eingetragene Aktivitaeten)
    path TEXT,
    byte_size INTEGER,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (source, external_id)
);
