-- Migration 0008: Trainingsplan als Text. Jede Aenderung ist eine neue Fassung,
-- fruehere Fassungen bleiben lesbar. uuid und deleted_at sind fuer einen
-- spaeteren Abgleich mit dem Handy vorgesehen.
CREATE TABLE training_plan_text (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
    content TEXT NOT NULL,
    -- 'claude' (direkt erstellt), 'eingefuegt' (Antwort von Hand uebernommen)
    -- oder 'bearbeitet' (vom Nutzer geaendert)
    origin TEXT NOT NULL CHECK (origin IN ('claude', 'eingefuegt', 'bearbeitet')),
    -- Rueckmeldung des Nutzers, aus der diese Fassung entstanden ist
    feedback TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    deleted_at TEXT
);
