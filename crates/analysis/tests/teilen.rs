//! Zahlen fuer teilbare Bilder. Alle Werte sind erfunden.

use chrono::NaiveDate;
use sportpult_analysis::teilen::{self, zeitraum};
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
fn einheit_zaehlt_woche_und_monat_derselben_sportart() {
    let conn = db::open_in_memory().unwrap();
    // Donnerstag, 1. Mai 2025: Woche und Monat ueberschneiden sich nur teilweise.
    for (id, start) in [(1, "2025-04-28"), (2, "2025-05-01"), (3, "2025-05-04"), (4, "2025-05-05"), (5, "2025-05-31"), (6, "2025-06-01")] {
        einheit(&conn, id, &format!("{start}T12:00:00Z"), "yoga", "garmin", 900.0, r#"{"duration": 600.0}"#);
    }
    einheit(&conn, 7, "2025-05-02T12:00:00Z", "running", "garmin", 600.0, "{}");
    conn.execute("UPDATE activity SET sport_type = 'yoga' WHERE id < 7", []).unwrap();
    let e = teilen::einheit(&conn, 2).unwrap().unwrap();
    assert_eq!((e.dauer_s, e.in_woche, e.in_monat), (600.0, 3, 4));
    assert!(e.saetze.is_empty() && e.schlagfrequenz.is_none());
    assert!(teilen::einheit(&conn, 99).unwrap().is_none());
}

#[test]
fn einheit_liefert_saetze_in_reihenfolge_und_schlagfrequenz() {
    let conn = db::open_in_memory().unwrap();
    einheit(&conn, 1, "2025-03-03T12:00:00Z", "strength", "garmin", 600.0, "{}");
    conn.execute_batch(
        "INSERT INTO exercise (id, canonical_name) VALUES (1, 'testübung langhantel'), (2, 'ohne alias');
         INSERT INTO exercise_alias (exercise_id, source, raw_name) VALUES (1, 'garmin', 'Testübung Langhantel');
         INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source) VALUES
           (1, NULL, 3, NULL, NULL, 'x', 'garmin'), (1, 2, 2, 8, NULL, 'x', 'garmin'), (1, 1, 1, 10, 20.0, 'x', 'garmin');
         INSERT INTO erg_detail (activity_id, source, external_id, stroke_rate_avg) VALUES (1, 'concept2', '1', 24.0);",
    )
    .unwrap();
    let e = teilen::einheit(&conn, 1).unwrap().unwrap();
    assert_eq!(e.schlagfrequenz, Some(24.0));
    let s: Vec<_> = e.saetze.iter().map(|s| (s.uebung.as_deref(), s.wdh, s.kg)).collect();
    assert_eq!(s, [(Some("Testübung Langhantel"), Some(10), Some(20.0)), (Some("ohne alias"), Some(8), None), (None, None, None)]);
}
