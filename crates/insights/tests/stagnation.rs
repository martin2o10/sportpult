//! Fixture-Tests fuer Stagnations-Detektor und Insight-Engine.

use chrono::{TimeZone, Utc};
use sportpult_core::db;
use sportpult_core::rusqlite::params;
use sportpult_insights::{InsightEngine, SuggestionCatalog};

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap()
}

fn exercise(conn: &sportpult_core::rusqlite::Connection, name: &str) -> i64 {
    conn.execute(
        "INSERT INTO exercise (canonical_name, muscle_groups) VALUES (?1, '[\"brust\"]')",
        params![name],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn set(conn: &sportpult_core::rusqlite::Connection, ex: i64, tag: &str, weight: f64) {
    conn.execute(
        "INSERT INTO strength_set (exercise_id, set_number, reps, weight_kg, performed_at, source)
         VALUES (?1, 1, 8, ?2, ?3, 'garmin')",
        params![ex, weight, format!("{}T10:00:00Z", tag)],
    )
    .unwrap();
}

fn count(conn: &sportpult_core::rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn stagnation_wird_erkannt_mit_zahlenbasis_in_der_meldung() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "bankdruecken");
    // 8 Wochen, 2 Einheiten pro Woche, alles 80 kg
    for i in 0..16 {
        let day = 4 + i * 3; // ab 2026-01-04 alle 3 Tage
        let tag = format!("2026-{:02}-{:02}", if day <= 31 { 1 } else { 2 }, if day <= 31 { day } else { day - 31 });
        set(&conn, ex, &tag, 80.0);
    }
    let engine = InsightEngine::new(&conn);
    let report = engine.run(None, now()).unwrap();
    assert_eq!(report.created, 1);
    let (msg, snapshot): (String, String) = conn
        .query_row(
            "SELECT message, snapshot FROM insight WHERE type = 'stagnation'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(msg.contains("bankdruecken"), "Meldung nennt die Uebung: {}", msg);
    assert!(msg.contains("80,0 kg"), "Meldung enthaelt Zahlenbasis: {}", msg);
    assert!(msg.contains("Einheiten im Fenster"), "Meldung enthaelt Einheitenzahl: {}", msg);
    assert!(snapshot.contains("\"best_recent_kg\":80.0"), "Snapshot hat Zahlen: {}", snapshot);
}

#[test]
fn verbesserung_ist_keine_stagnation() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "kniebeugen");
    // vor 4 Wochen 70 kg, aktuell 80 kg -> +14%
    for i in 0..8 {
        let day = 4 + i * 3;
        let (m, d) = if day <= 31 { (1, day) } else { (2, day - 31) };
        set(&conn, ex, &format!("2026-{:02}-{:02}", m, d), 70.0);
    }
    for i in 0..8 {
        let day = 1 + i * 3; // Februar
        set(&conn, ex, &format!("2026-02-{:02}", day), 80.0);
    }
    let engine = InsightEngine::new(&conn);
    let report = engine.run(None, now()).unwrap();
    assert_eq!(report.created, 0, "klare Verbesserung ist keine Stagnation");
}

#[test]
fn zu_wenige_einheiten_keine_meldung() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "schulterdruecken");
    set(&conn, ex, "2026-02-20", 40.0);
    set(&conn, ex, "2026-02-27", 40.0);
    let engine = InsightEngine::new(&conn);
    let report = engine.run(None, now()).unwrap();
    assert_eq!(report.created, 0, "unter min_sessions (4) keine Meldung");
}

#[test]
fn kein_doppelter_pending_insight() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "bankdruecken");
    for i in 0..16 {
        let day = 4 + i * 3;
        let (m, d) = if day <= 31 { (1, day) } else { (2, day - 31) };
        set(&conn, ex, &format!("2026-{:02}-{:02}", m, d), 80.0);
    }
    let engine = InsightEngine::new(&conn);
    let r1 = engine.run(None, now()).unwrap();
    let r2 = engine.run(None, now()).unwrap();
    assert_eq!(r1.created, 1);
    assert_eq!(r2.created, 0);
    assert_eq!(r2.skipped_duplicate, 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM insight"), 1);
}

#[test]
fn feedback_angenommen_verworfen() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "bankdruecken");
    for i in 0..16 {
        let day = 4 + i * 3;
        let (m, d) = if day <= 31 { (1, day) } else { (2, day - 31) };
        set(&conn, ex, &format!("2026-{:02}-{:02}", m, d), 80.0);
    }
    let engine = InsightEngine::new(&conn);
    engine.run(None, now()).unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM insight LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(engine.accept(id).unwrap());
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = ?1", params![id], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "accepted");
    let decided: String = conn
        .query_row("SELECT decided_at FROM insight WHERE id = ?1", params![id], |r| r.get(0))
        .unwrap();
    assert!(!decided.is_empty(), "decided_at ist gesetzt");
    assert!(!engine.accept(id).unwrap(), "erneutes Feedback auf nicht-pending ist false");
    assert!(engine.dismiss(id).unwrap() == false, "bereits entschieden: kein Change");
}

#[test]
fn katalog_wird_lokal_geladen_und_trifft_ueber_uebungsnamen() {
    let conn = db::open_in_memory().unwrap();
    let ex = exercise(&conn, "bankdruecken");
    for i in 0..16 {
        let day = 4 + i * 3;
        let (m, d) = if day <= 31 { (1, day) } else { (2, day - 31) };
        set(&conn, ex, &format!("2026-{:02}-{:02}", m, d), 80.0);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suggestions.json");
    std::fs::write(
        &path,
        r#"{"entries": [{"id": "s1", "title": "Deload", "body": "Katalog-Vorschlag: eine Woche 60 Prozent", "applies_exercise": ["bankdruecken"], "applies_muscle_group": []}]}"#,
    )
    .unwrap();
    let catalog = SuggestionCatalog::load(&path).unwrap();
    let engine = InsightEngine::new(&conn);
    engine.run(Some(&catalog), now()).unwrap();
    let msg: String = conn
        .query_row("SELECT message FROM insight LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(msg.contains("Katalog-Vorschlag"), "Katalog-Vorschlag in der Meldung: {}", msg);
}

#[test]
fn leere_datenbank_insights_run_ohne_fehler() {
    let conn = db::open_in_memory().unwrap();
    let engine = InsightEngine::new(&conn);
    let report = engine.run(None, now()).unwrap();
    assert_eq!(report.scanned_exercises, 0);
    assert_eq!(report.created, 0);
}
