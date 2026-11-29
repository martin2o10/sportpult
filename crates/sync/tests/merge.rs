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
    insert_activity(&conn, 1, "2026-02-25T07:00:00Z", "other", 3600.0, "manual");
    insert_link(&conn, 1, "manual", "m-1");
    insert_activity(&conn, 2, "2026-02-25T07:00:10Z", "other", 3600.0, "custom");
    insert_link(&conn, 2, "custom", "c-1");
    // Rang für 'custom' explizit gleich 20 setzen wie manual
    conn.execute(
        "INSERT INTO source_priority (sport_type, source, rank) VALUES ('other', 'custom', 20)",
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
