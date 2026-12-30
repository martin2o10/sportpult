-- Werte, die die App selbst aus einer gesicherten Originaldatei berechnet.
-- `fassung` ist die Version der Rechnung: aeltere Zeilen werden neu berechnet.
CREATE TABLE datei_auswertung (
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    fassung INTEGER NOT NULL,
    -- JSON [[Meter, Sekunden], ...]
    bestzeiten TEXT NOT NULL DEFAULT '[]',
    -- JSON [[Puls, Sekunden], ...]
    puls TEXT NOT NULL DEFAULT '[]',
    -- JSON [[Breite, Laenge], ...], nur die grobe Form der Strecke
    umriss TEXT NOT NULL DEFAULT '[]',
    distanz_m REAL,
    bewegt_s REAL,
    -- Tempo auf die Ebene umgerechnet (s/km)
    ebene_s_km REAL,
    m_je_schlag REAL,
    drift_pct REAL,
    fehler TEXT,
    berechnet_am TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    PRIMARY KEY (source, external_id)
);

-- Originaldateien, die sich nicht laden liessen. Eine einzelne kaputte Datei
-- haelt so die uebrigen nicht auf und wird spaeter noch einmal versucht.
CREATE TABLE original_fehler (
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    fehler TEXT NOT NULL,
    versuche INTEGER NOT NULL DEFAULT 1,
    zuletzt TEXT NOT NULL,
    PRIMARY KEY (source, external_id)
);

-- Was der Nutzer selbst zu einer Einheit eintraegt. Kein Abgleich aendert das.
CREATE TABLE aktivitaet_eigen (
    activity_id INTEGER PRIMARY KEY REFERENCES activity (id) ON DELETE CASCADE,
    gefuehl INTEGER CHECK (gefuehl BETWEEN 1 AND 5),
    anstrengung INTEGER CHECK (anstrengung BETWEEN 1 AND 10),
    notiz TEXT,
    wettkampf INTEGER NOT NULL DEFAULT 0,
    offiziell_m REAL,
    offiziell_s REAL,
    goal_id INTEGER REFERENCES goals (id) ON DELETE SET NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Strecke eines Wettkampfs aus der GPX-Datei des Veranstalters.
CREATE TABLE ziel_strecke (
    goal_id INTEGER PRIMARY KEY REFERENCES goals (id) ON DELETE CASCADE,
    datei TEXT,
    strecke TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Eintraege aus einem Trainingsplan werden mit dem naechsten Plan ersetzt,
-- von Hand eingetragene nicht.
ALTER TABLE planned_workouts ADD COLUMN herkunft TEXT NOT NULL DEFAULT 'hand';
CREATE INDEX idx_planned_at ON planned_workouts (planned_at);

-- Aktivitaet mit der Zeit ohne Pausen. activity.duration_s ist bei Garmin die
-- Gesamtzeit mit Pausen und ergaebe ein falsches Tempo.
CREATE VIEW einheit AS
SELECT a.*,
       CASE WHEN a.source_master = 'garmin' THEN COALESCE((
           SELECT COALESCE(NULLIF(json_extract(p.payload, '$.duration'), 0),
                           NULLIF(json_extract(p.payload, '$.summaryDTO.duration'), 0))
             FROM activity_source_link l
             JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
            WHERE l.activity_id = a.id AND l.source = 'garmin' AND json_valid(p.payload)
            ORDER BY l.neben, l.id LIMIT 1), a.duration_s)
       ELSE a.duration_s END AS zeit_s
  FROM activity a;
