-- Migration 0007: Erg-Technikwerte (Issue #4, 3.4).
-- Quelle: Concept2 Logbook API, Endpunkt GET /api/users/me/results/{id}/strokes
-- liefert pro Schlag u. a. strokeLength, peakForce, peakForcePosition
-- (geprueft gegen oeffentliche Referenzen und Community-Doku am 2026-12-14;
-- offizielle Doku: log.concept2.com/developers/documentation). Alle nullable,
-- weil nicht jede Aufnahme Schlagdaten enthaelt (z. B. manuell eingetragen).
ALTER TABLE erg_detail ADD COLUMN stroke_length_cm REAL;
ALTER TABLE erg_detail ADD COLUMN peak_force_n REAL;
ALTER TABLE erg_detail ADD COLUMN peak_force_position_pct REAL;
