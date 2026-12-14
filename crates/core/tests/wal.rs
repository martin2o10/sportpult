//! P6: WAL + busy_timeout erlauben zwei Verbindungen auf derselben Datei.

use sportpult_core::db;

#[test]
fn zwei_verbindungen_auf_einer_datei_kein_sqlite_busy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sportpult.db");
    let a = db::open(&path).unwrap();
    let b = db::open(&path).unwrap();
    a.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES ('2026-02-25T07:00:00Z', 3600, 'running', 'garmin')",
        [],
    )
    .unwrap();
    b.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES ('2026-02-26T07:00:00Z', 3600, 'running', 'garmin')",
        [],
    )
    .unwrap();
    let n: i64 = a
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2);
    let mode: String = a
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
}
