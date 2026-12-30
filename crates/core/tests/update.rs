//! Update von einer aelteren Version mit gefuellter Datenbank: Nichts geht
//! verloren, und vorher entsteht eine Kopie. Alle Daten sind erfunden.

use std::collections::BTreeMap;

use sportpult_core::rusqlite::{types::Value, Connection};
use sportpult_core::{db, migrations};

const GEFUELLT: &str = "
INSERT INTO goals (title, type, sport_type, target_date) VALUES ('Testlauf', 'event', 'running', '2030-05-05'), ('Kraft', 'direction', 'strength', NULL);
INSERT INTO app_meta (key, value) VALUES ('training_profile', '{\"stunden_von\":3.0,\"einheiten\":4,\"ausruestung\":\"Hantel\"}'), ('last_backup', '2026-01-01T00:00:00Z');
INSERT INTO training_plan_text (content, origin, feedback) VALUES ('Woche 1: laufen', 'eingefuegt', NULL), ('Woche 1: ruhen', 'bearbeitet', 'weniger');
INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m) VALUES (1, '2026-01-02T08:00:00Z', 3000, 'running', 'garmin', 10000), (2, '2026-01-03T08:00:00Z', 1800, 'strength', 'garmin', NULL);
INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (1, 'garmin', '11'), (2, 'garmin', '12');
INSERT INTO exercise (id, canonical_name) VALUES (900, 'Testübung');
INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source) VALUES (2, 900, 1, 8, 40, '2026-01-03T08:05:00Z', 'garmin');
INSERT INTO activity_analysis (activity_id, kind, verdict, basis, created_at) VALUES (1, 'run', 'alt', '{}', '2026-01-02T10:00:00Z');
INSERT INTO original_file (source, external_id, path, byte_size) VALUES ('garmin', '11', '2026/x.zip', 12);
INSERT INTO secret_store (key, value) VALUES ('probe', 'zugang');
INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('garmin', '11', 'h', '{\"duration\": 2900}');
";

type Inhalt = BTreeMap<String, Vec<BTreeMap<String, String>>>;

fn inhalt(conn: &Connection) -> Inhalt {
    let tabellen: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tabellen
        .into_iter()
        .map(|t| {
            let mut stmt = conn.prepare(&format!("SELECT * FROM {t} ORDER BY 1, 2")).unwrap();
            let spalten: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
            let zeilen = stmt
                .query_map([], |r| Ok(spalten.iter().enumerate().map(|(i, s)| (s.clone(), format!("{:?}", r.get::<_, Value>(i).unwrap()))).collect()))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            (t, zeilen)
        })
        .collect()
}

#[test]
fn update_behaelt_alles_und_legt_vorher_eine_kopie_an() {
    // 9 = Version 0.2.3, 10 = Version 0.2.4, 11 = Version 0.3.0, 12 = Version 0.4.0
    for stand in [9, 10, 11, 12] {
        let dir = std::env::temp_dir().join(format!("sportpult-update-{stand}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pfad = db::default_db_path(&dir);
        let vorher = {
            let mut conn = Connection::open(&pfad).unwrap();
            migrations::all().to_version(&mut conn, stand).unwrap();
            conn.execute_batch(GEFUELLT).unwrap();
            inhalt(&conn)
        };
        let kopie = db::vor_update_sichern(&pfad).unwrap().expect("Kopie vor dem Update");
        let nachher = inhalt(&db::open(&pfad).unwrap());
        for (tabelle, zeilen) in &vorher {
            let neu = &nachher[tabelle];
            assert_eq!(zeilen.len(), neu.len(), "{tabelle}");
            for (a, n) in zeilen.iter().zip(neu) {
                for (spalte, wert) in a {
                    assert_eq!(Some(wert), n.get(spalte), "{tabelle}.{spalte} von Stand {stand}");
                }
            }
        }
        assert_eq!(vorher, inhalt(&Connection::open(&kopie).unwrap()));
        assert_eq!(db::vor_update_sichern(&pfad).unwrap(), None, "nur einmal je Update");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn anzahl_passt_zu_den_migrationen() {
    let conn = db::open_in_memory().unwrap();
    assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, usize>(0)).unwrap(), migrations::ANZAHL);
}
