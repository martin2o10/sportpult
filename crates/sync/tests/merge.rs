//! Tests fuer die Vereinigung: Fingerprint, Master-Regel, automatischer
//! Master-Wechsel, Review bei Mehrdeutigkeit.

use sportpult_core::db;
use sportpult_core::rusqlite::params;
use sportpult_sync::MergeEngine;

fn insert_activity(conn: &sportpult_core::rusqlite::Connection, id: i64, start: &str, sport: &str, dur: f64, master: &str) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, start, dur, sport, master],
    )
    .unwrap();
}

fn insert_link(conn: &sportpult_core::rusqlite::Connection, activity_id: i64, source: &str, ext: &str) {
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, ?2, ?3)",
        params![activity_id, source, ext],
    )
    .unwrap();
}

fn count(conn: &sportpult_core::rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn garmin_gewinnt_gegen_strava_und_dublette_wird_aufgeloest() {
    let conn = db::open_in_memory().unwrap();
    // gleicher Fingerprint: Startzeit 60s auseinander, gleiche Dauer
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:01:00Z", "running", 3600.0, "strava");
    insert_link(&conn, 2, "strava", "s-1");

    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.groups, 1);
    assert_eq!(report.merged, 1);

    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 1);
    let master: String = conn
        .query_row("SELECT source_master FROM activity WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(master, "garmin", "urspruengliche Quelle (Uhr) gewinnt");
    let links = count(&conn, "SELECT COUNT(*) FROM activity_source_link WHERE activity_id = 1");
    assert_eq!(links, 2, "beide Quell-IDs zeigen auf den Master");
    let hist = count(&conn, "SELECT COUNT(*) FROM activity_history WHERE reason = 'merged'");
    assert_eq!(hist, 1, "Dubletten-Snapshot liegt in der Historie");
}

#[test]
fn master_wechselt_automatisch_wenn_garmin_spaeter_auftaucht() {
    let conn = db::open_in_memory().unwrap();
    // zuerst nur Strava
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "strava");
    insert_link(&conn, 1, "strava", "s-1");
    let r1 = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(r1.groups, 0, "keine Gruppe ohne zweites Pendant");

    // spaeter taucht die Garmin-Uhr-Aufzeichnung auf
    insert_activity(&conn, 2, "2026-02-25T07:00:30Z", "running", 3605.0, "garmin");
    insert_link(&conn, 2, "garmin", "g-1");
    let r2 = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(r2.merged, 1, "Strava-Dublette wird in die Garmin-Aktivitaet uebernommen");
    let master: String = conn
        .query_row("SELECT source_master FROM activity WHERE id = 2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(master, "garmin", "Master wechselt automatisch zur Uhr-Quelle");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 1);
    let hist = count(&conn, "SELECT COUNT(*) FROM activity_history WHERE reason = 'merged'");
    assert_eq!(hist, 1, "Uebernahme ist in der Historie dokumentiert");
}

#[test]
fn mehrdeutige_matches_gehen_in_die_review_ansicht() {
    let conn = db::open_in_memory().unwrap();
    // zwei Quellen ohne expliziten Rang -> beide Default 100 -> mehrdeutig
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "other", 3600.0, "andere");
    insert_link(&conn, 1, "andere", "m-1");
    insert_activity(&conn, 2, "2026-02-25T07:00:10Z", "other", 3600.0, "custom");
    insert_link(&conn, 2, "custom", "c-1");
    // Rang für 'custom' explizit gleich 100 setzen wie bei der anderen Quelle
    conn.execute(
        "INSERT INTO source_priority (sport_type, source, rank) VALUES ('other', 'custom', 100)",
        [],
    )
    .unwrap();

    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.reviews, 1);
    assert_eq!(report.merged, 0, "bei Mehrdeutigkeit wird nicht automatisch gemerged");
    let pending = count(&conn, "SELECT COUNT(*) FROM merge_review WHERE status = 'pending'");
    assert_eq!(pending, 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 2, "beide bleiben erhalten");
}

#[test]
fn fingerprints_ausserhalb_der_toleranz_werden_nicht_gruppiert() {
    let conn = db::open_in_memory().unwrap();
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:10:00Z", "running", 3600.0, "strava"); // 600s Differenz
    insert_link(&conn, 2, "strava", "s-1");
    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.groups, 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 2);
}

#[test]
fn merge_ist_idempotent_3x_gleiche_aktivitaeten() {
    let conn = db::open_in_memory().unwrap();
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:01:00Z", "running", 3600.0, "strava");
    insert_link(&conn, 2, "strava", "s-1");
    let r1 = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(r1.merged, 1);
    let r2 = MergeEngine::new(&conn).run().unwrap();
    let r3 = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(r2.merged, 0, "kein erneutes Mergen");
    assert_eq!(r3.merged, 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity_history"), 1);
}

#[test]
fn dreiergruppe_alle_gleichrangigen_gehen_in_review() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO source_priority (sport_type, source, rank) VALUES ('other', 'c0', 20), ('other', 'c1', 20), ('other', 'c2', 20)",
        [],
    )
    .unwrap();
    for (id, src, ext) in [(1, "c0", "m-1"), (2, "c1", "x-1"), (3, "c2", "y-1")] {
        insert_activity(&conn, id, "2026-02-25T07:00:00Z", "other", 3600.0, src);
        insert_link(&conn, id, src, ext);
    }
    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.reviews, 2, "alle gleichrangigen Kandidaten (nicht nur der zweite)");
    assert_eq!(report.merged, 0);
    // 3 Laeufe -> wegen UNIQUE nur 2 Review-Eintraege
    MergeEngine::new(&conn).run().unwrap();
    MergeEngine::new(&conn).run().unwrap();
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM merge_review WHERE status = 'pending'"),
        2,
        "keine Duplikate bei wiederholten Laeufen"
    );
}

#[test]
fn dazwischenliegende_andere_sportart_verhindert_kein_paar() {
    let conn = db::open_in_memory().unwrap();
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:01:00Z", "cycling", 3600.0, "garmin"); // andere Sportart dazwischen
    insert_link(&conn, 2, "garmin", "g-2");
    insert_activity(&conn, 3, "2026-02-25T07:02:00Z", "running", 3600.0, "strava");
    insert_link(&conn, 3, "strava", "s-1");
    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.groups, 1, "garmin+strava paaren sich trotz dazwischenliegender Cycling-Zeile");
    assert_eq!(report.merged, 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 2);
}

#[test]
fn erg_detail_und_planned_workout_werden_beim_mergen_umgehangen() {
    let conn = db::open_in_memory().unwrap();
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "rowing", 1200.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:01:00Z", "rowing", 1200.0, "concept2");
    insert_link(&conn, 2, "concept2", "c-1");
    // Erg-Details an beiden Zeilen
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, stroke_count, avg_power_w) VALUES (1, 'garmin', 'g-1', 100, 200)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, stroke_count, drag_factor) VALUES (2, 'concept2', 'c-1', 110, 130)",
        [],
    )
    .unwrap();
    // eigene Notizen an beiden: keine geht verloren
    conn.execute_batch(
        "INSERT INTO aktivitaet_eigen (activity_id, notiz, gefuehl) VALUES (1, 'aus Garmin', 4);
         INSERT INTO aktivitaet_eigen (activity_id, notiz) VALUES (2, 'aus dem Logbook');",
    )
    .unwrap();
    // geplante Einheit hängt an der Dublette
    conn.execute(
        "INSERT INTO planned_workouts (planned_at, sport_type, activity_id) VALUES ('2026-02-25T07:01:00Z', 'rowing', 2)",
        [],
    )
    .unwrap();

    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.merged, 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM activity"), 1);
    // Concept2 gewinnt bei rowing (Rang 1) -> Master ist die Concept2-Zeile (id 2)
    let master: String = conn
        .query_row("SELECT source_master FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(master, "concept2");
    let (strokes, drag): (i64, Option<f64>) = conn
        .query_row(
            "SELECT stroke_count, drag_factor FROM erg_detail",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(strokes, 110, "Master-erg_detail bleibt, Felder werden zusammengefuehrt");
    assert_eq!(drag, Some(130.0), "fehlendes Feld wird aus der Dublette ergaenzt");
    let pw: i64 = conn
        .query_row("SELECT activity_id FROM planned_workouts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(pw, 2, "planned_workout zeigt auf den Master, nicht NULL");
    let eigen: (String, i64) = conn
        .query_row("SELECT notiz, gefuehl FROM aktivitaet_eigen WHERE activity_id = 2", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(eigen, ("aus dem Logbook\naus Garmin".to_string(), 4));
}

#[test]
fn andere_sportart_oder_dauer_kein_match() {
    let conn = db::open_in_memory().unwrap();
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "running", 3600.0, "garmin");
    insert_link(&conn, 1, "garmin", "g-1");
    insert_activity(&conn, 2, "2026-02-25T07:00:10Z", "cycling", 3600.0, "strava");
    insert_link(&conn, 2, "strava", "s-1");
    insert_activity(&conn, 3, "2026-02-25T07:00:10Z", "running", 7200.0, "strava");
    insert_link(&conn, 3, "strava", "s-2");
    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.groups, 0);
}

#[test]
fn leere_datenbank_merge_ohne_fehler() {
    let conn = db::open_in_memory().unwrap();
    let report = MergeEngine::new(&conn).run().unwrap();
    assert_eq!(report.groups, 0);
    assert_eq!(report.invalid, 0);
}
