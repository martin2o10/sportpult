-- Migration 0010: Link einer Aufzeichnung, die in einer anderen Aktivitaet
-- aufgegangen ist (z. B. die Uhr neben dem Logbook). Sie wird weiter
-- abgeglichen, ueberschreibt aber die Werte der Aktivitaet nicht mehr.
ALTER TABLE activity_source_link ADD COLUMN neben INTEGER NOT NULL DEFAULT 0;

-- Bei Intervallen lag der Start von Logbook-Einheiten um die Pausen zu spaet:
-- date ist das Ende, time nur die Arbeitszeit, rest_time (Zehntelsekunden) die Pausen.
UPDATE activity SET start_time = strftime('%Y-%m-%dT%H:%M:%SZ', activity.start_time,
        '-' || CAST(json_extract(p.payload, '$.rest_time') / 10 AS INTEGER) || ' seconds')
  FROM activity_source_link l
  JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
 WHERE l.activity_id = activity.id AND l.source = 'concept2' AND activity.source_master = 'concept2'
   AND json_valid(p.payload) AND json_extract(p.payload, '$.rest_time') > 0;
