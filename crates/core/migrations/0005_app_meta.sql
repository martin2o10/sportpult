-- Migration 0005: App-Meta fuer Scheduler-Zeitstempel (letzter Tages-/Wochenlauf).
CREATE TABLE app_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
