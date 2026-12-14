-- Migration 0004: Vereinigung robust machen (Review P5).
-- merge_review bekommt UNIQUE(activity_id, candidate_source, candidate_external_id),
-- damit wiederholte Laeufe keine Duplikate anlegen. Quelle fuer rowing:
-- Concept2 (Erg) vor Garmin (Uhr-Sync). Bestehende Migrationen bleiben unveraendert.

CREATE TABLE merge_review_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    candidate_source TEXT NOT NULL,
    candidate_external_id TEXT NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'merged', 'ignored')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    resolved_at TEXT,
    UNIQUE (activity_id, candidate_source, candidate_external_id)
);
INSERT OR IGNORE INTO merge_review_new (activity_id, candidate_source, candidate_external_id, reason, status, created_at, resolved_at)
    SELECT activity_id, candidate_source, candidate_external_id, reason, status, created_at, resolved_at FROM merge_review;
DROP TABLE merge_review;
ALTER TABLE merge_review_new RENAME TO merge_review;
CREATE INDEX idx_merge_review_status ON merge_review (status);

INSERT OR IGNORE INTO source_priority (sport_type, source, rank) VALUES
    ('rowing', 'concept2', 1),
    ('rowing', 'garmin', 2);
