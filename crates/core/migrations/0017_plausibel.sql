-- Werte, die nicht zum Ueblichen passen. Bis der Nutzer antwortet, zaehlen sie
-- nicht in Bestleistungen und Vergleichen. Eine Korrektur gilt nur in Sportpult
-- und entfaellt, sobald die Quelle selbst einen anderen Wert liefert.
CREATE TABLE plausibel (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    activity_id INTEGER NOT NULL REFERENCES activity (id) ON DELETE CASCADE,
    -- gewicht, wiederholungen, tempo, strecke, dauer, hoehenmeter, puls, puls_max
    art TEXT NOT NULL,
    -- Nummer des Satzes, 0 bei einer ganzen Aktivitaet
    satz INTEGER NOT NULL DEFAULT 0,
    -- Wert der Quelle im geprueften Feld
    wert REAL NOT NULL,
    -- was gezeigt wird, beim Tempo m/s
    auffaellig REAL NOT NULL,
    -- bisher hoechster Wert, NULL bei einer festen Grenze
    vergleich REAL,
    antwort TEXT CHECK (antwort IN ('stimmt', 'korrigiert', 'nicht')),
    neu REAL,
    erstellt TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (activity_id, art, satz)
);
ALTER TABLE strength_set ADD COLUMN fraglich INTEGER NOT NULL DEFAULT 0;
ALTER TABLE activity ADD COLUMN fraglich INTEGER NOT NULL DEFAULT 0;
-- Wann Details zuletzt mit der Quelle verglichen wurden.
ALTER TABLE activity_source_link ADD COLUMN geprueft_am TEXT;
DROP VIEW einheit;
CREATE VIEW einheit AS
SELECT a.*,
       COALESCE((SELECT k.neu FROM plausibel k WHERE k.activity_id = a.id AND k.art = 'dauer' AND k.antwort = 'korrigiert'),
       CASE WHEN a.source_master = 'garmin' THEN COALESCE((
           SELECT COALESCE(NULLIF(json_extract(p.payload, '$.duration'), 0),
                           NULLIF(json_extract(p.payload, '$.summaryDTO.duration'), 0))
             FROM activity_source_link l
             JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
            WHERE l.activity_id = a.id AND l.source = 'garmin' AND json_valid(p.payload)
            ORDER BY l.neben, l.id LIMIT 1), a.duration_s)
       ELSE a.duration_s END) AS zeit_s
  FROM activity a;
