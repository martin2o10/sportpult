//! Selbst eingetragene Aktivitaeten und was passiert, wenn dieselbe Einheit
//! spaeter doch noch von einem Geraet kommt. Alle Werte sind erfunden.

use chrono::{DateTime, Local, TimeZone};
use sportpult_core::{db, rusqlite::{params, Connection}};
use sportpult_sync::eigene::{self, Eigene, Saetze};
use sportpult_sync::{merge, MergeEngine};

fn jetzt() -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 3, 10, 20, 0, 0).unwrap()
}

fn eintrag(art: &str, tag: &str, min: f64) -> Eigene {
    Eigene { art: art.into(), datum: tag.parse().unwrap(), dauer_min: min, ..Default::default() }
}

fn speichern(conn: &Connection, e: &Eigene) -> i64 {
    eigene::speichern(conn, e, jetzt()).unwrap()
}

/// `stunde` in Ortszeit, damit der Tag in jeder Zeitzone stimmt.
fn geraet(conn: &Connection, quelle: &str, sport: &str, genau: &str, stunde: u32, min: f64) -> i64 {
    let start = Local.with_ymd_and_hms(2026, 3, 10, stunde, 5, 0).unwrap().to_utc().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_sport, source_master, avg_heart_rate) VALUES (?1, ?2, ?3, ?4, ?5, 140)",
        params![start, min * 60.0, sport, genau, quelle],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, ?2, ?3)", params![id, quelle, format!("{quelle}-{id}")]).unwrap();
    id
}

fn zahl(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn eintragen_aendern_loeschen() {
    let conn = db::open_in_memory().unwrap();
    let mut e = Eigene {
        empfinden: Some("hart".into()),
        notiz: Some(" Testnotiz ".into()),
        uebungen: vec![
            Saetze { uebung: "Kniebeuge".into(), saetze: 3, wiederholungen: Some(8), sekunden: None, kg: Some(20.0) },
            Saetze { uebung: "Liegestütz".into(), saetze: 2, wiederholungen: Some(10), sekunden: None, kg: None },
            Saetze { uebung: "Unterarmstütz".into(), saetze: 2, wiederholungen: None, sekunden: Some(30), kg: None },
        ],
        ..eintrag("strength", "2026-03-10", 40.0)
    };
    let id = speichern(&conn, &e);
    let da = eigene::laden(&conn, id).unwrap().unwrap();
    assert_eq!(da, Eigene { id: Some(id), notiz: Some("Testnotiz".into()), ..e.clone() });
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM strength_set"), 7);

    e = Eigene { id: Some(id), art: "road_biking".into(), uhrzeit: Some("18:30".into()), dauer_min: 60.0, distanz_m: Some(20_000.0), hoehenmeter: Some(150.0), ..Default::default() };
    e.datum = "2026-03-09".parse().unwrap();
    assert_eq!(speichern(&conn, &e), id);
    assert_eq!(eigene::laden(&conn, id).unwrap().unwrap(), e);
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity WHERE sport_type = 'cycling'"), 1);
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM strength_set"), 0);

    conn.execute("INSERT INTO planned_workouts (planned_at, sport_type, title, activity_id, zuordnung) VALUES ('2026-03-09', 'cycling', 'T', ?1, 'fest')", [id]).unwrap();
    eigene::loeschen(&conn, id).unwrap();
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity"), 0);
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM planned_workouts WHERE zuordnung = 'auto' AND activity_id IS NULL"), 1);
}

#[test]
fn aufgezeichnetes_bleibt_unangetastet_und_falsche_angaben_fallen_auf() {
    let conn = db::open_in_memory().unwrap();
    let id = geraet(&conn, "garmin", "running", "running", 9, 40.0);
    assert!(eigene::laden(&conn, id).unwrap().is_none());
    assert!(eigene::loeschen(&conn, id).is_err());
    assert!(eigene::speichern(&conn, &Eigene { id: Some(id), ..eintrag("running", "2026-03-10", 30.0) }, jetzt()).is_err());
    for e in [
        eintrag("running", "2026-03-11", 30.0),
        eintrag("running", "2026-03-10", 0.0),
        eintrag("", "2026-03-10", 30.0),
        Eigene { uhrzeit: Some("21:00".into()), ..eintrag("running", "2026-03-10", 30.0) },
        Eigene { empfinden: Some("super".into()), ..eintrag("running", "2026-03-10", 30.0) },
        Eigene { uebungen: vec![Saetze { saetze: 3, ..Default::default() }], ..eintrag("strength", "2026-03-10", 30.0) },
    ] {
        assert!(eigene::speichern(&conn, &e, jetzt()).is_err(), "{e:?}");
    }
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity"), 1);
}

#[test]
fn spaeter_vom_geraet_zaehlt_nur_einmal() {
    let conn = db::open_in_memory().unwrap();
    let m = speichern(&conn, &Eigene { empfinden: Some("leicht".into()), notiz: Some("N".into()), distanz_m: Some(6000.0), ..eintrag("running", "2026-03-10", 40.0) });
    conn.execute("INSERT INTO planned_workouts (planned_at, sport_type, title, activity_id, zuordnung) VALUES ('2026-03-10', 'running', 'T', ?1, 'fest')", [m]).unwrap();
    let g = geraet(&conn, "garmin", "running", "trail_running", 8, 43.0);
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (1, 0));
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity"), 1);
    let (dauer, puls, km, gefuehl, notiz): (f64, i64, f64, String, String) = conn
        .query_row(
            "SELECT a.duration_s, a.avg_heart_rate, a.distance_m, w.empfinden, w.notiz FROM activity a JOIN aktivitaet_eigen w ON w.activity_id = a.id WHERE a.id = ?1",
            [g],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!((dauer, puls, km, gefuehl.as_str(), notiz.as_str()), (43.0 * 60.0, 140, 6000.0, "leicht", "N"));
    assert_eq!(zahl(&conn, "SELECT activity_id FROM planned_workouts"), g);
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity_source_link WHERE source = 'manual'"), 0);
    assert_eq!(MergeEngine::new(&conn).run().unwrap().merged, 0);
}

#[test]
fn eigene_saetze_weichen_nur_gemessenen() {
    let conn = db::open_in_memory().unwrap();
    let e = Eigene { uebungen: vec![Saetze { uebung: "Kniebeuge".into(), saetze: 3, wiederholungen: Some(8), sekunden: None, kg: None }], ..eintrag("strength", "2026-03-10", 40.0) };
    speichern(&conn, &e);
    let g = geraet(&conn, "garmin", "strength", "strength_training", 8, 41.0);
    MergeEngine::new(&conn).run().unwrap();
    assert_eq!(zahl(&conn, &format!("SELECT COUNT(*) FROM strength_set WHERE activity_id = {g}")), 3);

    conn.execute("DELETE FROM activity", []).unwrap();
    speichern(&conn, &e);
    let g = geraet(&conn, "garmin", "strength", "strength_training", 8, 41.0);
    conn.execute("INSERT INTO strength_set (activity_id, set_number, performed_at, source) VALUES (?1, 1, '', 'garmin')", [g]).unwrap();
    MergeEngine::new(&conn).run().unwrap();
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM strength_set"), 1);
}

#[test]
fn ungewisses_wird_gefragt_und_die_antwort_gilt() {
    let conn = db::open_in_memory().unwrap();
    speichern(&conn, &eintrag("running", "2026-03-10", 40.0));
    let g = geraet(&conn, "garmin", "running", "running", 8, 70.0);
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (0, 1));
    conn.execute("UPDATE merge_review SET status = 'ignored'", []).unwrap();
    // Auch wenn das Geraet spaeter eine passende Dauer meldet.
    conn.execute("UPDATE activity SET duration_s = 2400 WHERE id = ?1", [g]).unwrap();
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (0, 0));

    conn.execute("UPDATE merge_review SET status = 'pending'", []).unwrap();
    let id = zahl(&conn, "SELECT id FROM merge_review");
    assert!(merge::pruefung_zusammenlegen(&conn, id).unwrap());
    assert_eq!(zahl(&conn, "SELECT id FROM activity"), g);
}

#[test]
fn verschiedenes_bleibt_getrennt() {
    let conn = db::open_in_memory().unwrap();
    // Zwei eigene Einheiten ohne Uhrzeit, gleiche Dauer: beide gemeint.
    speichern(&conn, &eintrag("rowing", "2026-03-10", 30.0));
    speichern(&conn, &eintrag("rowing", "2026-03-10", 30.0));
    // Andere Sportart und anderer Tag.
    speichern(&conn, &eintrag("yoga", "2026-03-10", 45.0));
    speichern(&conn, &eintrag("running", "2026-03-09", 45.0));
    geraet(&conn, "garmin", "running", "running", 8, 45.0);
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (0, 0));
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity"), 5);

    // Eine Aufnahme gehoert nur zu einem Eintrag.
    geraet(&conn, "concept2", "rowing", "rower", 18, 30.0);
    assert_eq!(MergeEngine::new(&conn).run().unwrap().merged, 1);
    assert_eq!(zahl(&conn, "SELECT COUNT(*) FROM activity WHERE source_master = 'manual' AND sport_type = 'rowing'"), 1);
}

#[test]
fn was_beim_eintragen_schon_da_war_bleibt_getrennt() {
    let conn = db::open_in_memory().unwrap();
    let g = geraet(&conn, "garmin", "running", "running", 8, 40.0);
    conn.execute("UPDATE activity SET created_at = '2026-03-10T09:00:00Z' WHERE id = ?1", [g]).unwrap();
    speichern(&conn, &eintrag("running", "2026-03-10", 40.0));
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (0, 0));
}

#[test]
fn genannte_uhrzeit_zaehlt() {
    let conn = db::open_in_memory().unwrap();
    speichern(&conn, &Eigene { uhrzeit: Some("18:00".into()), ..eintrag("running", "2026-03-10", 40.0) });
    geraet(&conn, "garmin", "running", "running", 7, 40.0);
    let r = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((r.merged, r.reviews), (0, 1));
}
