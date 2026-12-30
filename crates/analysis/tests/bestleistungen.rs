//! Bestleistungen. Alle Werte sind erfunden.

use sportpult_analysis::bestleistungen::{berechnen, Bestleistung};
use sportpult_core::{db, rusqlite::Connection};

#[allow(clippy::too_many_arguments)]
fn einheit(conn: &Connection, id: i64, tag: &str, sport: &str, genau: &str, quelle: &str, dauer: f64, m: f64, hm: f64, roh: &str) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master, distance_m, elevation_gain_m)
         VALUES (?1, ?2 || 'T08:00:00Z', ?3, ?4, ?5, ?6, ?7, ?8)",
        (id, tag, dauer, sport, genau, quelle, m, hm),
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, ?2, ?1)",
        (id, quelle),
    )
    .unwrap();
    conn.execute(
        "INSERT INTO raw_payload (source, external_id, hash, payload) VALUES (?1, ?2, 'h', ?3)",
        (quelle, id.to_string(), roh),
    )
    .unwrap();
}

fn finde<'a>(b: &'a [Bestleistung], gruppe: &str, name: &str) -> &'a Bestleistung {
    b.iter().find(|x| x.gruppe == gruppe && x.name == name).unwrap_or_else(|| panic!("{gruppe}/{name} fehlt: {b:?}"))
}

#[test]
fn laufen_und_rad() {
    let conn = db::open_in_memory().unwrap();
    // 5 km als Abschnitt eines längeren Laufs schlägt den ganzen 5-km-Lauf
    einheit(&conn, 1, "2024-05-01", "running", "running", "garmin", 1500.0, 5050.0, 10.0, "{}");
    einheit(&conn, 2, "2025-05-01", "running", "trail_running", "garmin", 5400.0, 15000.0, 800.0, r#"{"fastestSplit_5000": 1450.5}"#);
    // 5,4 km sind kein 5-km-Lauf
    einheit(&conn, 3, "2025-06-01", "running", "running", "garmin", 1400.0, 5400.0, 0.0, "{}");
    einheit(&conn, 4, "2025-07-01", "cycling", "gravel_cycling", "garmin", 9000.0, 70000.0, 900.0, "{}");
    einheit(&conn, 5, "2025-07-02", "cycling", "road_biking", "garmin", 9000.0, 90000.0, 300.0, "{}");
    einheit(&conn, 6, "2025-07-03", "cycling", "virtual_ride", "garmin", 9000.0, 200000.0, 3000.0, "{}");
    let b = berechnen(&conn).unwrap();
    let fuenf = finde(&b, "Laufen", "5 km");
    assert_eq!((fuenf.wert, fuenf.activity_id), (1450.5, 2));
    assert_eq!(finde(&b, "Laufen", "Längster Lauf").wert, 15000.0);
    assert_eq!(finde(&b, "Laufen", "Meiste Höhenmeter").wert, 800.0);
    assert!(!b.iter().any(|x| x.name == "Marathon"));
    assert_eq!(finde(&b, "Gravel", "Längste Fahrt").wert, 70000.0);
    assert_eq!(finde(&b, "Rennrad", "Meiste Höhenmeter").wert, 300.0);
    assert!(!b.iter().any(|x| x.activity_id == 6), "Rollentrainer zählt nicht");

    // Korrektur in der Quelle wirkt sofort
    conn.execute("UPDATE activity SET distance_m = 9000 WHERE id = 2", []).unwrap();
    assert_eq!(finde(&berechnen(&conn).unwrap(), "Laufen", "Längster Lauf").activity_id, 2);
    conn.execute("UPDATE activity SET distance_m = 1000 WHERE id = 2", []).unwrap();
    assert_eq!(finde(&berechnen(&conn).unwrap(), "Laufen", "Längster Lauf").activity_id, 3);
}

#[test]
fn ergometer_ohne_intervalle_und_kraft_je_uebung() {
    let conn = db::open_in_memory().unwrap();
    let erg = |id, dauer, m: f64, art: &str| {
        let roh = format!(r#"{{"type": "rower", "distance": {m}, "workout_type": "{art}"}}"#);
        einheit(&conn, id, "2025-01-01", "rowing", "indoor_rowing", "concept2", dauer, m, 0.0, &roh);
    };
    erg(1, 500.0, 2000.0, "FixedDistanceSplits");
    erg(2, 400.0, 2000.0, "FixedDistanceInterval");
    erg(3, 1800.0, 7000.0, "FixedTimeSplits");
    erg(4, 1800.0, 7100.0, "FixedTimeSplits");
    einheit(&conn, 9, "2025-02-01", "strength", "strength_training", "garmin", 3600.0, 0.0, 0.0, "{}");
    conn.execute_batch(
        "INSERT INTO exercise (id, canonical_name) VALUES (1, 'testübung');
         INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source) VALUES
           (9, 1, 1, 8, 50, '2025-02-01T08:00:00Z', 'garmin'), (9, 1, 2, 5, 60, '2025-02-01T08:05:00Z', 'garmin'),
           (9, 1, 3, 6, 60, '2025-02-01T08:10:00Z', 'garmin');",
    )
    .unwrap();
    let b = berechnen(&conn).unwrap();
    let zwei = finde(&b, "Ergometer", "2.000 m");
    assert_eq!((zwei.wert, zwei.zusatz.as_str()), (500.0, "2:05,0 /500 m"));
    assert_eq!(finde(&b, "Ergometer", "30 Minuten").wert, 7100.0);
    let k = finde(&b, "Kraft", "Testübung");
    assert_eq!(k.wert, 60.0);
    assert!(k.zusatz.starts_with("6 Wdh."), "{}", k.zusatz);
}
