//! Tests fuer die Aktivitaets-Analyse (Issue #4).
//! Deterministisch, ohne echte APIs und ohne Mistral-Key.

use chrono::{DateTime, Utc};
use sportpult_analysis::{AnalysisEngine, AnalysisRunReport};
use sportpult_core::db;
use sportpult_core::rusqlite::{Connection, params};

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-14T10:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn insert_activity(conn: &Connection, id: i64, start: &str, sport: &str, distance_m: Option<f64>) -> i64 {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m, calories_kcal, avg_heart_rate, elevation_gain_m)
         VALUES (?1, ?2, 3600, ?3, 'garmin', ?4, 500, 140, 100)",
        params![id, start, sport, distance_m],
    )
    .unwrap();
    id
}

fn insert_link(conn: &Connection, activity_id: i64, source: &str, ext: &str) {
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, ?2, ?3)",
        params![activity_id, source, ext],
    )
    .unwrap();
}

#[test]
fn eine_analyse_pro_neuer_aktivitaet_auch_bei_doppelter_quelle() {
    let conn = db::open_in_memory().unwrap();
    // Dieselbe Einheit von Garmin und Strava verlinkt -> eine Aktivitaet
    let id = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "running", Some(10000.0));
    insert_link(&conn, id, "garmin", "g-1");
    insert_link(&conn, id, "strava", "s-1");

    let engine = AnalysisEngine::new(&conn);
    let report: AnalysisRunReport = engine.analyze_new(&[id], now()).unwrap();

    assert_eq!(report.results.len(), 1);
    assert!(report.skipped.is_empty());
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_analysis WHERE activity_id = ?1 AND superseded_by IS NULL",
            params![id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn geaenderte_aktivitaet_erzeugt_neue_version_mit_superseded_by() {
    let conn = db::open_in_memory().unwrap();
    let id = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "running", Some(10000.0));

    let engine = AnalysisEngine::new(&conn);
    let first = engine.analyze(id, now()).unwrap().unwrap();
    // "Aenderung": Distanz aktualisieren, dann erneut analysieren
    conn.execute(
        "UPDATE activity SET distance_m = 12000 WHERE id = ?1",
        params![id],
    )
    .unwrap();
    let second = engine.analyze(id, now()).unwrap().unwrap();

    assert!(second.analysis_id > first.analysis_id);
    let superseded: Option<i64> = conn
        .query_row(
            "SELECT superseded_by FROM activity_analysis WHERE id = ?1",
            params![first.analysis_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(superseded, Some(second.analysis_id));
    // Nur noch eine aktive Analyse
    let active: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_analysis WHERE activity_id = ?1 AND superseded_by IS NULL",
            params![id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(active, 1);
    // Neue Version enthaelt die aktualisierte Distanz in der Zahlenbasis
    assert!(second.verdict.contains("12,0"));
}

#[test]
fn wenig_daten_gibt_kurze_einordnung_mit_echter_zahlenbasis() {
    let conn = db::open_in_memory().unwrap();
    // Einzige Aktivitaet, keine Historie, kein Ziel
    let id = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "running", Some(5000.0));

    let engine = AnalysisEngine::new(&conn);
    let res = engine.analyze(id, now()).unwrap().unwrap();

    assert_eq!(res.kind, "run");
    assert!(!res.verdict.is_empty());
    // Zahlenbasis enthaelt reale Werte, keine Platzhalter
    assert_eq!(res.basis["distance_km"], "5,0");
    assert_eq!(res.basis["runs_last_6_weeks"], 1);
    assert!(res.basis["total_km_last_6_weeks"].is_string());
}

#[test]
fn erg_fortschritt_vergleicht_mit_letzter_einheit() {
    let conn = db::open_in_memory().unwrap();
    let a1 = insert_activity(&conn, 1, "2026-12-10T08:00:00Z", "rowing", Some(5000.0));
    let a2 = insert_activity(&conn, 2, "2026-12-14T08:00:00Z", "rowing", Some(5000.0));
    for (aid, power, split) in [(a1, 180.0, 140.0), (a2, 200.0, 132.0)] {
        conn.execute(
            "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_count, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w)
             VALUES (?1, 'concept2', ?2, 5000, 1260, 120, 24, 130, ?3, ?4)",
            params![aid, format!("erg-{}", aid), split, power],
        )
        .unwrap();
    }

    let engine = AnalysisEngine::new(&conn);
    let res = engine.analyze(a2, now()).unwrap().unwrap();

    assert_eq!(res.kind, "erg");
    assert!(res.verdict.contains("200 W"), "Verdict: {}", res.verdict);
    assert!(res.verdict.contains("+20 W"), "Delta zur Vorwoche fehlt: {}", res.verdict);
    assert_eq!(res.basis["previous_splits_500m_s"][0], 140.0);
    assert!(res.verdict.contains("8,0 s schneller"), "Split-Vergleich fehlt: {}", res.verdict);
    assert_eq!(res.basis["technik_quelle"], "nur PM5-Bluetooth");
}

#[test]
fn erg_pace_streuung_aus_logbook_schlagdaten() {
    let conn = db::open_in_memory().unwrap();
    let a1 = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "rowing", Some(2000.0));
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, split_500m_s, avg_power_w)
         VALUES (?1, 'concept2', 'erg-1', 2000, 480, 120, 203)",
        params![a1],
    )
    .unwrap();
    // 40 synthetische Schlaege abwechselnd 118/122 s/500 m -> Streuung 2,0 s
    for i in 0..40 {
        let p = if i % 2 == 0 { 118.0 } else { 122.0 };
        conn.execute(
            "INSERT INTO activity_samples (activity_id, seq, field, value, unit) VALUES (?1, ?2, 'erg_pace_s500', ?3, 's/500m')",
            params![a1, i + 1, p],
        )
        .unwrap();
    }
    let res = AnalysisEngine::new(&conn).analyze(a1, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Pace-Streuung 2,0 s/500 m ueber 40 Schlaege."), "Verdict: {}", res.verdict);
    // keine unbelegte Wertung der Streuung
    assert!(!res.verdict.contains("gleichmaessig"), "Verdict: {}", res.verdict);
    assert!(!res.verdict.contains("Zuglaenge"), "keine Technikwerte ohne PM5-Quelle: {}", res.verdict);
}

#[test]
fn erg_technikwerte_ohne_absolute_zielbereiche() {
    let conn = db::open_in_memory().unwrap();
    let a1 = insert_activity(&conn, 1, "2026-12-10T08:00:00Z", "rowing", Some(2000.0));
    let a2 = insert_activity(&conn, 2, "2026-12-14T08:00:00Z", "rowing", Some(2000.0));
    // a1: Peak-Position 38 % (unter 40-45 %), Zuglaenge 130 cm, Kraft 400 N
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_count, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w, stroke_length_cm, peak_force_n, peak_force_position_pct)
         VALUES (1, 'concept2', 'e1', 2000, 600, 40, 20, 130, 150, 180, 130.0, 400.0, 38.0)",
        [],
    )
    .unwrap();
    // a2: besser: Position 42 %, Zuglaenge 140 cm, Kraft 430 N
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_count, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w, stroke_length_cm, peak_force_n, peak_force_position_pct)
         VALUES (2, 'concept2', 'e2', 2000, 589, 40, 20, 130, 147, 190, 140.0, 430.0, 42.0)",
        [],
    )
    .unwrap();

    let engine = AnalysisEngine::new(&conn);
    let res = engine.analyze(a2, now()).unwrap().unwrap();

    assert!(res.verdict.contains("Peak-Position 42,0 %"), "{}", res.verdict);
    assert!(res.verdict.contains("Zuglaenge 140,0 cm"), "{}", res.verdict);
    // Faktencheck 20.12.2026: keine Zielbereiche ohne Quelle
    assert!(!res.verdict.contains("Zielbereich"), "{}", res.verdict);
    assert!(!res.verdict.contains("Referenzbereich"), "{}", res.verdict);
    assert!(!res.verdict.contains("Kleshnev"), "{}", res.verdict);
    assert!(res.verdict.contains("Spitzenkraft 430 N"), "{}", res.verdict);
    assert!(res.verdict.contains("+30 N"), "Kraft-Delta fehlt: {}", res.verdict);
    assert_eq!(res.basis["peak_force_position_pct"], 42.0);
}

#[test]
fn backlog_wird_nicht_analysiert() {
    let conn = db::open_in_memory().unwrap();
    // Alte Aktivitaet (Backlog) und eine neue
    insert_activity(&conn, 1, "2026-10-01T08:00:00Z", "running", Some(8000.0));
    let neu = insert_activity(&conn, 2, "2026-12-14T08:00:00Z", "running", Some(8000.0));

    let engine = AnalysisEngine::new(&conn);
    // analyze_new bekommt nur die neuen IDs vom Sync
    let report = engine.analyze_new(&[neu], now()).unwrap();

    assert_eq!(report.results.len(), 1);
    assert_eq!(report.results[0].activity_id, neu);
    let backlog_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_analysis WHERE activity_id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(backlog_count, 0);
}

#[test]
fn tages_push_limit_wird_eingehalten() {
    let conn = db::open_in_memory().unwrap();
    for i in 1..=3 {
        insert_activity(&conn, i, "2026-12-14T08:00:00Z", "running", Some(5000.0 + i as f64));
    }
    let engine = AnalysisEngine::with_push_limit(&conn, 2);
    let report = engine.analyze_new(&[1, 2, 3], now()).unwrap();

    assert_eq!(report.results.len(), 3);
    let pushed: Vec<bool> = report.results.iter().map(|r| r.pushed).collect();
    assert_eq!(pushed, vec![true, true, false]);
    // Ueberlauf landet als Sammel-Meldung (Issue #4 3.6)
    assert_eq!(report.overflow, 1);
    let budget = engine.push_budget(now()).unwrap();
    assert_eq!(budget.used, 2);
    assert_eq!(budget.limit, 2);
    assert_eq!(budget.remaining(), 0);
}

#[test]
fn erst_sync_mit_100_alten_aktivitaeten_pusht_nicht_100_analysen() {
    let conn = db::open_in_memory().unwrap();
    // 100 alte Aktivitaeten (Altbestand), wie beim Erst-Sync vorhanden
    for i in 1..=100 {
        insert_activity(&conn, i, "2026-10-01T08:00:00Z", "running", Some(8000.0));
    }
    // eine neue Aktivitaet kommt im Lookback neu dazu
    let neu = insert_activity(&conn, 101, "2026-12-14T08:00:00Z", "running", Some(8000.0));

    let engine = AnalysisEngine::new(&conn);
    // Der Sync uebergibt nur new_ids; der Altbestand wird nicht analysiert
    let report = engine.analyze_new(&[neu], now()).unwrap();

    assert_eq!(report.results.len(), 1);
    assert_eq!(report.results[0].pushed, true);
    assert_eq!(report.overflow, 0);
    let budget = engine.push_budget(now()).unwrap();
    assert_eq!(budget.used, 1, "nur die neue Einheit darf das Budget belasten");
    let analyzed: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity_analysis", [], |r| r.get(0))
        .unwrap();
    assert_eq!(analyzed, 1);
}

#[test]
fn regelbasiert_vollstaendig_ohne_mistral_key() {
    // Kein MISTRAL_API_KEY in der Umgebung noetig: die Bewertung kommt
    // vollstaendig aus der regelbasierten Engine.
    std::env::remove_var("MISTRAL_API_KEY");
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO goals (type, title, sport_type, status) VALUES ('direction', 'Langstrecken-Trailrunning', 'running', 'active')",
        [],
    )
    .unwrap();
    let id = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "running", Some(15000.0));

    let engine = AnalysisEngine::new(&conn);
    let res = engine.analyze(id, now()).unwrap().unwrap();

    assert!(res.verdict.contains("Zielbezug"), "Ziel fehlt: {}", res.verdict);
    assert!(res.verdict.contains("Langstrecken-Trailrunning"));
    // Basis ist valides JSON mit Zahlen
    assert!(res.basis.is_object());
    assert!(res.basis["distance_km"].is_string());
}

#[test]
fn geloeschte_aktivitaet_wird_uebersprungen() {
    let conn = db::open_in_memory().unwrap();
    // ID 99 existiert nicht (z. B. durch Merge entfernt)
    let engine = AnalysisEngine::new(&conn);
    let report = engine.analyze_new(&[99], now()).unwrap();
    assert!(report.results.is_empty());
    assert_eq!(report.skipped, vec![99]);
}

#[test]
fn lauf_pace_in_minuten_pro_km() {
    let conn = db::open_in_memory().unwrap();
    // 5 km in 25:00 -> 5:00 min/km (Faktencheck 20.12.2026: vorher /1000 statt /60)
    let id = insert_activity(&conn, 1, "2026-12-14T08:00:00Z", "running", Some(5000.0));
    conn.execute("UPDATE activity SET duration_s = 1500 WHERE id = ?1", params![id]).unwrap();
    let res = AnalysisEngine::new(&conn).analyze(id, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Schnitt 5:00 min/km"), "Verdict: {}", res.verdict);
    assert_eq!(res.basis["pace_min_per_km"], "5:00");
    assert_eq!(res.basis["pace_s_per_km"], 300.0);

    // 42,195 km in 4:00:00 -> 5:41 min/km
    let id2 = insert_activity(&conn, 2, "2026-12-14T09:00:00Z", "running", Some(42195.0));
    conn.execute("UPDATE activity SET duration_s = 14400 WHERE id = ?1", params![id2]).unwrap();
    let res2 = AnalysisEngine::new(&conn).analyze(id2, now()).unwrap().unwrap();
    assert_eq!(res2.basis["pace_min_per_km"], "5:41");
}

#[test]
fn erg_vergleicht_nur_mit_aehnlichen_einheiten() {
    let conn = db::open_in_memory().unwrap();
    // a1: kurze Intervall-/Testeinheit (10 min, Schlagzahl 30), a2: lockere Stunde (Schlagzahl 20)
    let a1 = insert_activity(&conn, 1, "2026-12-10T08:00:00Z", "rowing", Some(3000.0));
    conn.execute("UPDATE activity SET duration_s = 600 WHERE id = ?1", params![a1]).unwrap();
    let a2 = insert_activity(&conn, 2, "2026-12-14T08:00:00Z", "rowing", Some(12000.0));
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w)
         VALUES (1, 'concept2', 'e1', 3000, 600, 30, 125, 100, 280)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w)
         VALUES (2, 'concept2', 'e2', 12000, 3600, 20, 125, 150, 104)",
        [],
    )
    .unwrap();
    let res = AnalysisEngine::new(&conn).analyze(a2, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Keine vergleichbare fruehere Einheit"), "Verdict: {}", res.verdict);
    assert!(!res.verdict.contains("langsamer"), "lockere Einheit darf nicht gegen Test verglichen werden: {}", res.verdict);
    assert!(!res.verdict.contains("W zur mittleren Leistung"), "Verdict: {}", res.verdict);
    assert_eq!(res.basis["previous_splits_500m_s"].as_array().unwrap().len(), 0);
}
