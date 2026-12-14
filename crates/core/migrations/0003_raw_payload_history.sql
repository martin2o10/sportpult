-- Migration 0003: Rohdaten-Historie und Hash-Trennung (Review P2).
-- raw_payload bleibt die aktuelle Fassung (UNIQUE source, external_id),
-- alte Fassungen landen in raw_payload_history. list_hash ist der Stufe-1-Hash
-- ueber die Aktivitaetsliste, detail_hash der Stufe-2-Hash ueber den Detail-Payload.
-- Bestehende Migrationen werden nicht geaendert.

ALTER TABLE raw_payload ADD COLUMN list_hash TEXT;
ALTER TABLE raw_payload ADD COLUMN detail_hash TEXT;
UPDATE raw_payload SET list_hash = hash, detail_hash = hash WHERE list_hash IS NULL;

CREATE TABLE raw_payload_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    list_hash TEXT,
    detail_hash TEXT NOT NULL,
    payload TEXT NOT NULL,
    format TEXT NOT NULL DEFAULT 'json',
    byte_size INTEGER,
    fetched_at TEXT NOT NULL,
    superseded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX idx_raw_history_lookup ON raw_payload_history (source, external_id, detail_hash);
