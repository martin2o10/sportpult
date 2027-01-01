-- Garmin kennzeichnet Wettkaempfe selbst (eventType "race"). `wettkampf` bleibt
-- der Wert, der ueberall gilt. `wettkampf_eigen` haelt fest, was der Nutzer dazu
-- gesagt hat: NULL heisst nichts, dann entscheidet Garmin.
ALTER TABLE aktivitaet_eigen ADD COLUMN wettkampf_eigen INTEGER;
UPDATE aktivitaet_eigen SET wettkampf_eigen = 1 WHERE wettkampf = 1;
