-- Migration 0006: Aktivitaets-Analyse nach jeder Einheit (Issue #4).
-- Eigene Tabelle, weil Analysen fluechtige Bewertungen sind (insight bleibt
-- fuer langlebige Vorschlaege mit Feedback-Schleife).
CREATE TABLE activity_analysis (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    verdict TEXT NOT NULL,
    basis TEXT NOT NULL,
    suggestions TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    superseded_by INTEGER REFERENCES activity_analysis (id) ON DELETE SET NULL
);
CREATE INDEX idx_analysis_activity ON activity_analysis (activity_id);

-- App-Meta fuer Zaehler (z. B. Analyse-Push-Limit), IF NOT EXISTS wegen PR #2.
CREATE TABLE IF NOT EXISTS app_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
