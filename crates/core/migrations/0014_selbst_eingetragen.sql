-- Aktivitaeten ohne Uhr: selbst eingetragen (source_master und Link 'manual').

-- Wie sich die Einheit angefuehlt hat, gemessen an dem, was man sich vorgenommen hat.
ALTER TABLE aktivitaet_eigen ADD COLUMN empfinden TEXT CHECK (empfinden IN ('leicht', 'passend', 'hart'));

-- Der Nutzer hat keine Uhrzeit genannt: start_time steht dann auf 12 Uhr Ortszeit
-- und wird nirgends als Uhrzeit gezeigt.
ALTER TABLE activity ADD COLUMN ohne_uhrzeit INTEGER NOT NULL DEFAULT 0;
