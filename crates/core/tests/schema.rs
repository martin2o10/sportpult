//! Schema-Tests: alle Tabellen vorhanden, Constraints greifen.

use sportpult_core::db;

const EXPECTED_TABLES: &[&str] = &[
    "activity",
    "activity_source_link",
    "activity_history",
    "raw_payload",
    "sync_state",
    "erg_detail",
    "strength_set",
    "exercise",
    "exercise_alias",
    "daily_health",
    "activity_samples",
    "goals",
    "guidelines",
    "planned_workouts",
    "insight",
    "chat_message",
    "secret_store",
    "source_priority",
    "merge_review",
    "raw_payload_history",
    "app_meta",
    "activity_analysis",
    "datei_auswertung",
    "original_fehler",
    "aktivitaet_eigen",
    "ziel_strecke",
    "gesundheit_tag",
    "gesundheit_verlauf",
    "gesundheit_abruf",
];

#[test]
fn alle_tabellen_existieren() {
    let conn = db::open_in_memory().unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap();
    let names: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    for table in EXPECTED_TABLES {
        assert!(
            names.iter().any(|n| n == table),
            "Tabelle fehlt im Schema: {}",
            table
        );
    }
}

#[test]
fn source_external_id_eindeutig() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master)
         VALUES ('2026-01-01T10:00:00Z', 1800, 'running', 'garmin')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id)
         VALUES (1, 'garmin', 'abc-1')",
        [],
    )
    .unwrap();
    let dup = conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id)
         VALUES (1, 'garmin', 'abc-1')",
        [],
    );
    assert!(dup.is_err(), "UNIQUE (source, external_id) muss greifen");
}

#[test]
fn history_eintrag_und_cascade() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master)
         VALUES ('2026-01-01T10:00:00Z', 1800, 'running', 'garmin')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id)
         VALUES (1, 'garmin', 'abc-1')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity_history (activity_id, version, snapshot, source)
         VALUES (1, 1, '{\"start_time\":\"2026-01-01T10:00:00Z\"}', 'garmin')",
        [],
    )
    .unwrap();
    conn.execute("DELETE FROM activity WHERE id = 1", []).unwrap();
    let links: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_source_link WHERE activity_id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let history: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_history WHERE activity_id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(links, 0, "Links muessen per CASCADE geloescht werden");
    assert_eq!(history, 0, "Historie muss per CASCADE geloescht werden");
}

#[test]
fn daily_health_pk_pro_datum_und_quelle() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO daily_health (date, source, weight_g) VALUES ('2026-01-01', 'garmin', 74200)",
        [],
    )
    .unwrap();
    let dup = conn.execute(
        "INSERT INTO daily_health (date, source, weight_g) VALUES ('2026-01-01', 'garmin', 74300)",
        [],
    );
    assert!(dup.is_err(), "PRIMARY KEY (date, source) muss greifen");
    let other_source = conn.execute(
        "INSERT INTO daily_health (date, source, weight_g) VALUES ('2026-01-01', 'manual', 74250)",
        [],
    );
    assert!(other_source.is_ok(), "andere Quelle am selben Tag ist erlaubt");
}

#[test]
fn goals_typ_check() {
    let conn = db::open_in_memory().unwrap();
    let bad = conn.execute(
        "INSERT INTO goals (type, title) VALUES ('irgendwas', 'Test')",
        [],
    );
    assert!(bad.is_err(), "CHECK (type IN ...) muss greifen");
    let ok = conn.execute(
        "INSERT INTO goals (type, title) VALUES ('direction', 'Allgemeine Kraft')",
        [],
    );
    assert!(ok.is_ok());
}

#[test]
fn sha256_bekannter_wert() {
    assert_eq!(
        sportpult_core::hash::sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn erg_detail_hat_technikfelder() {
    // Migration 0007 (Issue #4 3.4): nullable Technikwerte aus den
    // Concept2-Schlagdaten.
    let conn = db::open_in_memory().unwrap();
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(erg_detail)")
        .unwrap()
        .query_map([], |r| r.get(1))
        .unwrap()
        .map(|c| c.unwrap())
        .collect();
    for c in ["stroke_length_cm", "peak_force_n", "peak_force_position_pct"] {
        assert!(cols.iter().any(|x| x == c), "Spalte fehlt: {}", c);
    }
}
