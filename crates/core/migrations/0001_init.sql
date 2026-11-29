-- Sportpult Schema, Migration 0001: Fundament mit allen Tabellen.
-- Konventionen:
--   Zeitfelder sind ISO 8601 UTC als TEXT ("2026-11-29T12:00:00Z").
--   Datumfelder sind "YYYY-MM-DD".
--   JSON-Spalten speichern JSON als TEXT.
--   PRAGMA foreign_keys = ON wird beim Oeffnen der Verbindung gesetzt.

CREATE TABLE activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    start_time TEXT NOT NULL,
    duration_s REAL NOT NULL,
    sport_type TEXT NOT NULL,
    source_master TEXT NOT NULL,
    distance_m REAL,
    calories_kcal REAL,
    training_effect REAL,
    name TEXT,
    avg_heart_rate INTEGER,
    max_heart_rate INTEGER,
    elevation_gain_m REAL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX idx_activity_start_time ON activity (start_time);
CREATE INDEX idx_activity_sport_type ON activity (sport_type);
CREATE INDEX idx_activity_source_master ON activity (source_master);

CREATE TABLE activity_source_link (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    first_seen_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    last_synced_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (source, external_id)
);
CREATE INDEX idx_asl_activity ON activity_source_link (activity_id);

CREATE TABLE activity_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    snapshot TEXT NOT NULL,
    source TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT 'upsert',
    changed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX idx_history_activity ON activity_history (activity_id, version);

CREATE TABLE raw_payload (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    hash TEXT NOT NULL,
    payload TEXT NOT NULL,
    format TEXT NOT NULL DEFAULT 'json',
    byte_size INTEGER,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (source, external_id)
);
CREATE INDEX idx_raw_payload_hash ON raw_payload (source, hash);

CREATE TABLE sync_state (
    source TEXT PRIMARY KEY,
    last_sync_at TEXT,
    last_success_at TEXT,
    last_error TEXT,
    last_error_at TEXT,
    window_start TEXT,
    window_end TEXT,
    cursor TEXT,
    stats TEXT
);

CREATE TABLE erg_detail (
    activity_id INTEGER PRIMARY KEY REFERENCES activity (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    distance_m REAL,
    duration_s REAL,
    stroke_count INTEGER,
    stroke_rate_avg REAL,
    drag_factor REAL,
    split_500m_s REAL,
    avg_power_w REAL,
    energy_j REAL,
    calories_kcal REAL,
    fetched_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE exercise (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    canonical_name TEXT NOT NULL UNIQUE,
    muscle_groups TEXT NOT NULL DEFAULT '[]',
    equipment TEXT,
    source_default TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE exercise_alias (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    exercise_id INTEGER NOT NULL REFERENCES exercise (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    raw_name TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (source, raw_name)
);

CREATE TABLE strength_set (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER REFERENCES activity (id) ON DELETE CASCADE,
    exercise_id INTEGER REFERENCES exercise (id) ON DELETE SET NULL,
    set_number INTEGER NOT NULL,
    reps INTEGER,
    weight_kg REAL,
    rpe REAL,
    duration_s REAL,
    performed_at TEXT NOT NULL,
    source TEXT NOT NULL,
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX idx_strength_activity ON strength_set (activity_id);
CREATE INDEX idx_strength_exercise ON strength_set (exercise_id);

CREATE TABLE daily_health (
    date TEXT NOT NULL,
    source TEXT NOT NULL,
    weight_g INTEGER,
    sleep_s INTEGER,
    sleep_score INTEGER,
    stress_avg INTEGER,
    stress_max INTEGER,
    hrv_rmss_ms REAL,
    resting_hr INTEGER,
    steps INTEGER,
    active_calories INTEGER,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (date, source)
);

CREATE TABLE activity_samples (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    ts TEXT,
    field TEXT NOT NULL,
    value REAL NOT NULL,
    unit TEXT
);
CREATE INDEX idx_samples_activity ON activity_samples (activity_id, seq);

CREATE TABLE goals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    type TEXT NOT NULL CHECK (type IN ('direction', 'event')),
    title TEXT NOT NULL,
    description TEXT,
    sport_type TEXT,
    metric TEXT,
    target_value REAL,
    target_date TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'reached', 'abandoned')),
    config TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE guidelines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    condition_json TEXT NOT NULL,
    action_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 100,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE planned_workouts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    planned_at TEXT NOT NULL,
    sport_type TEXT NOT NULL,
    title TEXT,
    description TEXT,
    duration_s REAL,
    distance_m REAL,
    status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'done', 'skipped')),
    activity_id INTEGER REFERENCES activity (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE insight (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    type TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    message TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'dismissed')),
    rule_id INTEGER REFERENCES guidelines (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    decided_at TEXT
);

CREATE TABLE chat_message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'system')),
    content TEXT NOT NULL,
    channel TEXT NOT NULL DEFAULT 'app' CHECK (channel IN ('app', 'telegram', 'email')),
    insight_id INTEGER REFERENCES insight (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Lokale Ablage fuer Secrets (Fallback, wenn kein OS-Keychain verfuegbar).
-- Nie synchronisieren, nie loggen, nie im Repo.
CREATE TABLE secret_store (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    backend TEXT NOT NULL DEFAULT 'sqlite',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
