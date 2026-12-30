//! Zahlen fuer teilbare Bilder. Alle Werte sind erfunden.

use chrono::NaiveDate;
use sportpult_analysis::teilen::{vergleich, zeitraum};
use sportpult_core::{db, rusqlite::Connection};

fn einheit(conn: &Connection, id: i64, start: &str, genau: &str, quelle: &str, gesamt: f64, roh: &str) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master, distance_m, elevation_gain_m, calories_kcal)
         VALUES (?1, ?2, ?3, 'running', ?4, ?5, 10000, 100, 500)",
        (id, start, gesamt, genau, quelle),
    )
    .unwrap();
    conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'garmin', ?1)", [id]).unwrap();
    conn.execute("INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('garmin', ?1, 'h', ?2)", (id.to_string(), roh))
        .unwrap();
}

#[test]
fn zeitraum_zaehlt_ohne_pausen_und_nur_innerhalb_der_grenzen() {
    let conn = db::open_in_memory().unwrap();
    einheit(&conn, 1, "2025-03-03T12:00:00Z", "running", "garmin", 4000.0, r#"{"duration": 3600.0}"#);
    einheit(&conn, 2, "2025-03-03T15:00:00Z", "running", "garmin", 2000.0, r#"{"summaryDTO": {"duration": 1800.0}}"#);
    // Ohne Angabe von Garmin oder mit anderer Hauptquelle gilt die gespeicherte Dauer.
    einheit(&conn, 3, "2025-03-09T12:00:00Z", "running", "garmin", 1000.0, "{}");
    einheit(&conn, 4, "2025-03-09T13:00:00Z", "running", "concept2", 1000.0, r#"{"duration": 1.0}"#);
    einheit(&conn, 5, "2025-03-02T12:00:00Z", "running", "garmin", 1000.0, "{}");
    einheit(&conn, 6, "2025-03-10T12:00:00Z", "running", "garmin", 1000.0, "{}");
    let tag = |t| NaiveDate::from_ymd_opt(2025, 3, t).unwrap();
    let w = zeitraum(&conn, tag(3), tag(9)).unwrap();
    assert_eq!(w.len(), 2);
    assert_eq!((w[0].datum, w[0].anzahl, w[0].dauer_s, w[0].distanz_m), (tag(3), 2, 5400.0, 20000.0));
    assert_eq!((w[1].datum, w[1].dauer_s, w[1].kcal), (tag(9), 2000.0, 1000.0));
}

#[test]
fn vergleich_endet_mit_der_einheit_und_bleibt_bei_der_sportart() {
    let conn = db::open_in_memory().unwrap();
    for (id, tag) in [(1, 1), (2, 2), (3, 3), (5, 5)] {
        einheit(&conn, id, &format!("2025-03-0{tag}T12:00:00Z"), "trail_running", "garmin", 600.0, "{}");
    }
    einheit(&conn, 4, "2025-03-02T18:00:00Z", "running", "garmin", 600.0, "{}");
    let ids = |id, n| vergleich(&conn, id, n).unwrap().iter().map(|v| v.id).collect::<Vec<_>>();
    assert_eq!(ids(3, 10), [1, 2, 3]);
    assert_eq!(ids(5, 2), [3, 5]);
    assert!(ids(99, 10).is_empty());
}
