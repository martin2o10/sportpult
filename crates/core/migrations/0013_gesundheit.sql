-- Bereich "Gesundheit". Alles bleibt auf diesem PC.

-- Ein Wert je Tag, z. B. ('2026-01-05', 'ruhepuls', 52).
CREATE TABLE gesundheit_tag (
    datum TEXT NOT NULL,
    wert  TEXT NOT NULL,
    zahl  REAL NOT NULL,
    PRIMARY KEY (datum, wert)
) WITHOUT ROWID;
CREATE INDEX idx_gesundheit_wert ON gesundheit_tag (wert, datum);

-- Verlauf innerhalb eines Tages als JSON: [[Minute seit Mitternacht, Zahl], ...]
CREATE TABLE gesundheit_verlauf (
    datum  TEXT NOT NULL,
    art    TEXT NOT NULL,
    punkte TEXT NOT NULL,
    PRIMARY KEY (datum, art)
) WITHOUT ROWID;

-- Was schon geholt ist. `bis` ist der letzte Tag des Abschnitts, `path` die
-- unveraenderte Antwort unter originale/ (leer: Garmin hat nichts).
CREATE TABLE gesundheit_abruf (
    art       TEXT NOT NULL,
    bis       TEXT NOT NULL,
    path      TEXT,
    geholt_am TEXT NOT NULL,
    fehler    TEXT,
    versuche  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (art, bis)
) WITHOUT ROWID;
