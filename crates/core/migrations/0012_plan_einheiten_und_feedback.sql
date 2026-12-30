-- Trainingsplan aus klaren Einheiten statt Fliesstext.
-- einheit: JSON mit Zweck, Intensitaet, Aufbau, Uebungen und Grund.
ALTER TABLE planned_workouts ADD COLUMN einheit TEXT;
-- Urspruenglicher Tag, falls der Nutzer die Einheit verschoben hat.
ALTER TABLE planned_workouts ADD COLUMN plan_datum TEXT;
-- 'auto': die App sucht die passende Aktivitaet. 'fest': activity_id gilt.
-- 'keine': der Nutzer hat die Zuordnung aufgehoben.
ALTER TABLE planned_workouts ADD COLUMN zuordnung TEXT NOT NULL DEFAULT 'auto';

-- struktur: der ganze geltende Plan als JSON, NULL bei reinem Text.
ALTER TABLE training_plan_text ADD COLUMN struktur TEXT;
-- aenderungen: JSON, was diese Fassung am Kalender geaendert hat.
ALTER TABLE training_plan_text ADD COLUMN aenderungen TEXT;

-- Feedback mit Zeitstempel. plan_id ist die Fassung, die es beruecksichtigt.
CREATE TABLE plan_feedback (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
    text TEXT NOT NULL,
    -- Montag, falls es nur fuer eine Woche gilt
    woche TEXT,
    plan_id INTEGER REFERENCES training_plan_text (id) ON DELETE SET NULL,
    -- Was die KI dazu geantwortet hat
    antwort TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    -- Ab dann gilt es fuer weitere Fassungen nicht mehr
    beendet_at TEXT,
    deleted_at TEXT
);

-- Bisheriges Feedback stand nur bei der Fassung, die daraus entstanden ist.
INSERT INTO plan_feedback (text, woche, plan_id, created_at)
SELECT CASE WHEN feedback GLOB 'Nur f*r die Woche ab ????-??-??: *' THEN substr(feedback, instr(feedback, ': ') + 2) ELSE feedback END,
       CASE WHEN feedback GLOB 'Nur f*r die Woche ab ????-??-??: *' THEN substr(feedback, instr(feedback, ': ') - 10, 10) END,
       id, created_at
  FROM training_plan_text
 WHERE feedback IS NOT NULL AND trim(feedback) <> '' AND deleted_at IS NULL
 ORDER BY id;
