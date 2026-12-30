//! Uebungen aus frueheren Fassungen bekommen beim Start deutsche Namen, ohne
//! dass Saetze verloren gehen.

use sportpult_core::db;
use sportpult_sync::engine::uebungen_angleichen;

#[test]
fn alte_namen_werden_uebersetzt_und_gleiche_zusammengelegt() {
    let conn = db::open_in_memory().unwrap();
    conn.execute_batch(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (1, '2026-01-01T10:00:00Z', 1800, 'strength', 'garmin');
         INSERT INTO exercise (id, canonical_name) VALUES (1, 'bankdrücken langhantel'), (2, 'barbell high pull'), (3, 'leg press'), (4, 'bench press langhantel'), (5, 'Meine Übung');
         INSERT INTO exercise_alias (exercise_id, source, raw_name) VALUES (1, 'garmin', 'Bankdrücken Langhantel'), (2, 'garmin', 'Barbell High Pull'), (3, 'garmin', 'Leg Press'), (4, 'garmin', 'Barbell Bench Press');
         INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, performed_at, source)
           VALUES (1, 1, 1, 8, '2026-01-01T10:00:00Z', 'garmin'), (1, 4, 2, 8, '2026-01-01T10:05:00Z', 'garmin'), (1, 2, 3, 8, '2026-01-01T10:10:00Z', 'garmin');",
    )
    .unwrap();
    assert_eq!(uebungen_angleichen(&conn).unwrap(), 4);
    let namen: Vec<String> = conn
        .prepare("SELECT canonical_name FROM exercise ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(namen, ["Bankdrücken Langhantel", "Hoher Zug Langhantel", "Beinpresse", "Meine Übung"]);
    let saetze: i64 = conn.query_row("SELECT COUNT(*) FROM strength_set WHERE exercise_id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(saetze, 2);
    let muskeln: String = conn.query_row("SELECT muscle_groups FROM exercise WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert!(muskeln.contains("Brust"));
    assert_eq!(uebungen_angleichen(&conn).unwrap(), 0, "zweiter Lauf ändert nichts");
}

/// Datenbank im Stand von 0.2.4 (Migration 10) mit Inhalt: nach dem Update ist
/// alles noch da.
#[test]
fn update_von_0_2_4_behaelt_die_daten() {
    use sportpult_core::rusqlite::Connection;
    let mut conn = Connection::open_in_memory().unwrap();
    sportpult_core::migrations::all().to_version(&mut conn, 10).unwrap();
    conn.execute_batch(
        r#"INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m) VALUES
             (1, '2026-01-01T10:00:00Z', 4000, 'running', 'garmin', 10000), (2, '2026-01-02T10:00:00Z', 1800, 'rowing', 'concept2', 7000);
           INSERT INTO activity_source_link (activity_id, source, external_id, neben) VALUES (1, 'garmin', '11', 0), (2, 'concept2', '22', 0), (2, 'garmin', '33', 1);
           INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('garmin', '11', 'x', '{"duration": 3600.5}'), ('garmin', '33', 'y', '{"duration": 1}');
           INSERT INTO goals (id, type, title) VALUES (1, 'direction', 'Trail');
           INSERT INTO planned_workouts (planned_at, sport_type) VALUES ('2026-01-05', 'running');
           INSERT INTO original_file (source, external_id, path) VALUES ('garmin', '11', '2026/a.zip');"#,
    )
    .unwrap();
    sportpult_core::migrations::apply(&mut conn).unwrap();
    let zahl = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, f64>(0)).unwrap();
    assert_eq!(zahl("SELECT COUNT(*) FROM activity"), 2.0);
    assert_eq!(zahl("SELECT zeit_s FROM einheit WHERE id = 1"), 3600.5);
    assert_eq!(zahl("SELECT zeit_s FROM einheit WHERE id = 2"), 1800.0);
    assert_eq!(zahl("SELECT COUNT(*) FROM planned_workouts WHERE herkunft = 'hand'"), 1.0);
    assert_eq!(zahl("SELECT COUNT(*) FROM original_file"), 1.0);
}
