//! Auffaellige Werte: gefragt wird selten, und bis zur Antwort zaehlen sie nicht.

use sportpult_analysis::{bestleistungen, plausibel};
use sportpult_core::{db, rusqlite::Connection};

fn kraft(conn: &Connection, id: i64, tag: &str, saetze: &[(i64, f64)]) {
    conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (?1, ?2, 1800, 'strength', 'garmin')", (id, format!("{tag}T10:00:00Z"))).unwrap();
    saetze_neu(conn, id, tag, saetze);
}

fn saetze_neu(conn: &Connection, id: i64, tag: &str, saetze: &[(i64, f64)]) {
    conn.execute("DELETE FROM strength_set WHERE activity_id = ?1", [id]).unwrap();
    for (i, (wdh, kg)) in saetze.iter().enumerate() {
        conn.execute("INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source) VALUES (?1, 1, ?2, ?3, ?4, ?5, 'garmin')", (id, i as i64 + 1, wdh, kg, tag)).unwrap();
    }
}

fn lauf(conn: &Connection, id: i64, m: f64, s: f64, max: i64) {
    conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m, max_heart_rate) VALUES (?1, printf('2026-02-%02dT10:00:00Z', ?1 % 28 + 1), ?3, 'running', 'garmin', ?2, ?4)", (id, m, s, max)).unwrap();
}

fn offen(conn: &Connection) -> Vec<(i64, String)> {
    plausibel::liste(conn, None).unwrap().iter().map(|f| (f["activity_id"].as_i64().unwrap(), f["art"].as_str().unwrap().to_string())).collect()
}

fn bestes_gewicht(conn: &Connection) -> f64 {
    let heute = "2026-03-01T00:00:00Z".parse().unwrap();
    bestleistungen::berechnen(conn, heute).unwrap().iter().find(|b| b.gruppe == "Kraft").unwrap().immer.wert
}

#[test]
fn tippfehler_beim_gewicht() {
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO exercise (id, canonical_name) VALUES (1, 'Rudern Kurzhantel')", []).unwrap();
    kraft(&conn, 1, "2026-01-05", &[(10, 20.0), (10, 20.0), (8, 22.0)]);
    kraft(&conn, 2, "2026-01-12", &[(10, 20.0), (10, 200.0), (8, 22.0)]);
    assert_eq!(plausibel::pruefen(&conn).unwrap(), [2]);
    assert_eq!(offen(&conn), [(2, "gewicht".to_string())]);
    assert_eq!(bestes_gewicht(&conn), 22.0);
    assert!(plausibel::pruefen(&conn).unwrap().is_empty(), "zweiter Lauf aendert nichts");
    let nr = [plausibel::liste(&conn, None).unwrap()[0]["id"].as_i64().unwrap()];

    plausibel::antworten(&conn, &nr, "stimmt", None).unwrap();
    assert!(offen(&conn).is_empty() && bestes_gewicht(&conn) == 200.0);
    plausibel::antworten(&conn, &nr, "nicht", None).unwrap();
    assert!(offen(&conn).is_empty() && bestes_gewicht(&conn) == 22.0);
    plausibel::antworten(&conn, &nr, "korrigiert", Some(24.0)).unwrap();
    assert_eq!(bestes_gewicht(&conn), 24.0);
    assert!(plausibel::antworten(&conn, &nr, "korrigiert", Some(-1.0)).is_err());
    assert_eq!(bestes_gewicht(&conn), 24.0, "eine falsche Eingabe aendert nichts");

    // Der Abgleich schreibt die Saetze neu: die Korrektur bleibt.
    saetze_neu(&conn, 2, "2026-01-12", &[(10, 20.0), (10, 200.0), (8, 22.0)]);
    plausibel::pruefen(&conn).unwrap();
    assert!(offen(&conn).is_empty() && bestes_gewicht(&conn) == 24.0);
    // In der Quelle korrigiert: dann gilt die Quelle.
    saetze_neu(&conn, 2, "2026-01-12", &[(10, 20.0), (10, 23.0), (8, 22.0)]);
    plausibel::pruefen(&conn).unwrap();
    assert!(plausibel::liste(&conn, Some(2)).unwrap().is_empty() && bestes_gewicht(&conn) == 23.0);
}

#[test]
fn zuruecknehmen_stellt_die_frage_wieder() {
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO exercise (id, canonical_name) VALUES (1, 'Rudern Kurzhantel')", []).unwrap();
    kraft(&conn, 1, "2026-01-05", &[(10, 20.0), (10, 20.0), (8, 22.0), (8, 22.0)]);
    // In allen Saetzen vertippt: trotzdem auffaellig.
    kraft(&conn, 2, "2026-01-12", &[(10, 200.0), (10, 200.0)]);
    kraft(&conn, 3, "2026-01-19", &[(10, 20.0)]);
    plausibel::pruefen(&conn).unwrap();
    assert_eq!(offen(&conn).len(), 2);
    let nr: Vec<i64> = plausibel::liste(&conn, None).unwrap().iter().map(|f| f["id"].as_i64().unwrap()).collect();
    plausibel::antworten(&conn, &nr, "korrigiert", Some(20.0)).unwrap();
    assert!(offen(&conn).is_empty());
    plausibel::antworten(&conn, &nr, "offen", None).unwrap();
    assert_eq!(offen(&conn).len(), 2);
    assert_eq!(plausibel::liste(&conn, None).unwrap()[0]["kg"], 200.0);
}

#[test]
fn uebliches_wird_nicht_gefragt() {
    let conn = db::open_in_memory().unwrap();
    conn.execute("INSERT INTO exercise (id, canonical_name) VALUES (1, 'Kniebeuge')", []).unwrap();
    // Aufwaermen mit leerer Stange, dann schwer, und das an mehreren Tagen.
    for (i, kg) in [60.0, 65.0, 70.0].into_iter().enumerate() {
        kraft(&conn, 100 + i as i64, &format!("2026-01-1{i}"), &[(15, 20.0), (15, 20.0), (10, 20.0), (5, kg)]);
    }
    for id in 1..=12 {
        lauf(&conn, id, 8000.0 + 500.0 * id as f64, 3000.0, 170);
    }
    lauf(&conn, 13, 21_100.0, 7200.0, 184); // erster Halbmarathon
    plausibel::pruefen(&conn).unwrap();
    assert!(offen(&conn).is_empty(), "{:?}", offen(&conn));
}

#[test]
fn tempo_strecke_dauer_und_wettkampf() {
    let conn = db::open_in_memory().unwrap();
    for id in 1..=21 {
        lauf(&conn, id, 8000.0, 2880.0, 175);
    }
    lauf(&conn, 22, 30_000.0, 3000.0, 175); // mit dem Auto weitergefahren
    lauf(&conn, 23, 8000.0, 30_000.0, 175); // Uhr nicht gestoppt
    lauf(&conn, 24, 42_195.0, 14_000.0, 175); // Marathon, angekreuzt
    lauf(&conn, 25, 8000.0, 2880.0, 210); // Aussetzer des Pulsgurts
    conn.execute("INSERT INTO aktivitaet_eigen (activity_id, wettkampf) VALUES (24, 1)", []).unwrap();
    plausibel::pruefen(&conn).unwrap();
    let mut o = offen(&conn);
    o.sort();
    assert_eq!(o, [(22, "tempo".to_string()), (25, "puls_max".to_string())], "der Marathon ist der Vergleich fuer die Dauer");
    conn.execute("DELETE FROM activity WHERE id = 24", []).unwrap();
    plausibel::pruefen(&conn).unwrap();
    assert!(offen(&conn).contains(&(23, "dauer".to_string())));
    let nr = |art: &str| [plausibel::liste(&conn, None).unwrap().iter().find(|f| f["art"] == art).unwrap()["id"].as_i64().unwrap()];
    plausibel::antworten(&conn, &nr("dauer"), "korrigiert", Some(2900.0)).unwrap();
    assert_eq!(conn.query_row("SELECT zeit_s FROM einheit WHERE id = 23", [], |r| r.get::<_, f64>(0)).unwrap(), 2900.0);
    plausibel::antworten(&conn, &nr("puls_max"), "korrigiert", Some(176.4)).unwrap();
    assert_eq!(conn.query_row("SELECT max_heart_rate FROM activity WHERE id = 25", [], |r| r.get::<_, i64>(0)).unwrap(), 176);
    assert_eq!(offen(&conn), [(22, "tempo".to_string())]);
}
