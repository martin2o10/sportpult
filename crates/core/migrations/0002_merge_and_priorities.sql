-- Migration 0002: Vereinigung (M3). Prioritaeten als Konfigurationstabelle
-- und Review-Ansicht fuer mehrdeutige Matches. Keine Secrets.

CREATE TABLE source_priority (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sport_type TEXT NOT NULL,
    source TEXT NOT NULL,
    rank INTEGER NOT NULL,
    UNIQUE (sport_type, source)
);

-- Default-Raenge: Uhr/Erg gewinnen, Strava nur ohne primaeres Pendant.
INSERT INTO source_priority (sport_type, source, rank) VALUES
    ('*', 'garmin', 1),
    ('*', 'concept2', 1),
    ('*', 'strava', 10),
    ('*', 'manual', 20);

CREATE TABLE merge_review (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    candidate_source TEXT NOT NULL,
    candidate_external_id TEXT NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'merged', 'ignored')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    resolved_at TEXT
);
CREATE INDEX idx_merge_review_status ON merge_review (status);
