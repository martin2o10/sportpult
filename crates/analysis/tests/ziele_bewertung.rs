//! Tests fuer "was war gut, was geht besser" mit Saisonziel und Richtung.
//! Alle Daten sind erfunden (keine echten Gesundheitsdaten).

use chrono::{DateTime, Duration, Utc};
use sportpult_analysis::ziele::{self, Budget, ZielEingabe};
use sportpult_analysis::AnalysisEngine;
use sportpult_core::db;
use sportpult_core::rusqlite::{Connection, params};

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn now() -> DateTime<Utc> {
    t("2026-12-20T18:00:00Z")
}

fn iso(d: DateTime<Utc>) -> String {
    d.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn lauf(conn: &Connection, id: i64, start: DateTime<Utc>, km: f64, pace_s: f64, hm: f64) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m, elevation_gain_m)
         VALUES (?1, ?2, ?3, 'running', 'garmin', ?4, ?5)",
        params![id, iso(start), km * pace_s, km * 1000.0, hm],
    )
    .unwrap();
}

fn einheit(conn: &Connection, id: i64, start: DateTime<Utc>, sport: &str, dauer_s: f64) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (?1, ?2, ?3, ?4, 'garmin')",
        params![id, iso(start), dauer_s, sport],
    )
    .unwrap();
}

fn marathon(conn: &Connection, datum: &str, budget: Option<Budget>) -> i64 {
    ziele::save(
        conn,
        &ZielEingabe {
            kind: "event".into(),
            title: "Herbstmarathon".into(),
            sport_type: Some("running".into()),
            target_date: Some(datum.into()),
            target_time_s: Some(14400.0),
            distance_m: Some(42195.0),
            budget,
            ..Default::default()
        },
    )
    .unwrap()
}

fn trail(conn: &Connection) -> i64 {
    ziele::save(
        conn,
        &ZielEingabe {
            kind: "direction".into(),
            title: "Trailrunning".into(),
            sport_type: Some("running".into()),
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn umfangssprung_ueber_30_prozent_kommt_unter_besser_machen() {
    let conn = db::open_in_memory().unwrap();
    let heute = t("2026-12-20T08:00:00Z");
    // 2 Wochen davor: 2 x 10 km, letzte 2 Wochen: 3 x 10 km (inkl. heute) -> +50 %
    lauf(&conn, 1, heute - Duration::days(25), 10.0, 360.0, 50.0);
    lauf(&conn, 2, heute - Duration::days(18), 10.0, 360.0, 50.0);
    lauf(&conn, 3, heute - Duration::days(10), 10.0, 360.0, 50.0);
    lauf(&conn, 4, heute - Duration::days(4), 10.0, 360.0, 50.0);
    lauf(&conn, 5, heute, 10.0, 360.0, 50.0);
    let res = AnalysisEngine::new(&conn).analyze(5, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Besser machen:"), "{}", res.verdict);
    assert!(res.verdict.contains("50 % mehr als die 2 Wochen davor"), "{}", res.verdict);
    assert!(res.verdict.contains("[Nielsen 2014]"), "{}", res.verdict);
    assert_eq!(res.basis["volume_change_pct"], 50.0);
    assert!(res.suggestions.unwrap().contains("Nielsen 2014"));
}

#[test]
fn moderate_steigerung_ist_gut() {
    let conn = db::open_in_memory().unwrap();
    let heute = t("2026-12-20T08:00:00Z");
    lauf(&conn, 1, heute - Duration::days(25), 10.0, 360.0, 0.0);
    lauf(&conn, 2, heute - Duration::days(18), 10.0, 360.0, 0.0);
    lauf(&conn, 3, heute - Duration::days(10), 11.0, 360.0, 0.0);
    lauf(&conn, 4, heute, 11.0, 360.0, 0.0);
    let res = AnalysisEngine::new(&conn).analyze(4, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Gut:"), "{}", res.verdict);
    assert!(res.verdict.contains("+10 %"), "{}", res.verdict);
    assert!(!res.verdict.contains("Besser machen:"), "{}", res.verdict);
}

#[test]
fn saisonziel_und_richtung_stehen_im_zielbezug() {
    let conn = db::open_in_memory().unwrap();
    marathon(&conn, "2027-10-10", None);
    trail(&conn);
    lauf(&conn, 1, t("2026-12-20T08:00:00Z"), 12.0, 370.0, 240.0);
    let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
    // 4:00:00 auf 42,195 km = 5:41 min/km
    assert!(
        res.verdict.contains("Zielbezug: Herbstmarathon am 10.10.2027 (noch 42 Wochen, Zielpace 5:41 min/km); Richtung: Trailrunning."),
        "{}",
        res.verdict
    );
    assert!(res.verdict.contains("Pace 6:10 min/km, 29 s/km langsamer als die Zielpace 5:41"), "{}", res.verdict);
    assert!(res.verdict.contains("Trailrunning: 240 Hoehenmeter heute"), "{}", res.verdict);
    assert!(res.verdict.contains("Bis zum Saisonziel steht es im Vordergrund"), "{}", res.verdict);
    assert_eq!(res.basis["ziele"]["saison"]["target_pace_s_per_km"], 341.0);
    assert_eq!(res.basis["ziele"]["richtungen"][0], "Trailrunning");
}

#[test]
fn ohne_saisonziel_bleibt_die_richtung_ohne_vorrang_hinweis() {
    let conn = db::open_in_memory().unwrap();
    // Saisonziel liegt in der Vergangenheit -> zaehlt nicht
    marathon(&conn, "2026-10-11", None);
    trail(&conn);
    lauf(&conn, 1, t("2026-12-20T08:00:00Z"), 12.0, 370.0, 240.0);
    let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
    assert!(!res.verdict.contains("Herbstmarathon"), "{}", res.verdict);
    assert!(res.verdict.contains("Zielbezug: Richtung: Trailrunning."), "{}", res.verdict);
    assert!(!res.verdict.contains("Vordergrund"), "{}", res.verdict);
    assert!(res.basis["ziele"]["saison"].is_null());
}

#[test]
fn first_rahmen_zu_wenige_laeufe() {
    let conn = db::open_in_memory().unwrap();
    marathon(&conn, "2027-10-10", None);
    let heute = t("2026-12-20T08:00:00Z");
    // 4 Wochen mit je 2 Laeufen, langsam (nicht schneller als Zielpace)
    let mut id = 1;
    for w in 0..4 {
        for d in [0, 3] {
            lauf(&conn, id, heute - Duration::days(w * 7 + d), 8.0, 400.0, 0.0);
            id += 1;
        }
    }
    let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Im Schnitt 2,0 Laeufe pro Woche. Das FIRST-Programm"), "{}", res.verdict);
    assert!(res.verdict.contains("[FIRST]"), "{}", res.verdict);
    assert_eq!(res.basis["week_structure_4w"]["runs_per_week"], 2.0);
    // Alle Laeufe langsamer als Zielpace -> Verteilung gut
    assert!(res.verdict.contains("Nur 0 % der Laufzeit"), "{}", res.verdict);
}

#[test]
fn zu_viele_laeufe_schneller_als_zielpace() {
    let conn = db::open_in_memory().unwrap();
    marathon(&conn, "2027-10-10", None);
    let heute = t("2026-12-20T08:00:00Z");
    // 3 Laeufe/Woche, alle mit 5:20 min/km (schneller als 5:41)
    let mut id = 1;
    for w in 0..4 {
        for d in [0, 2, 4] {
            lauf(&conn, id, heute - Duration::days(w * 7 + d), 8.0, 320.0, 0.0);
            id += 1;
        }
    }
    let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
    assert!(res.verdict.contains("100 % deiner Laufzeit der letzten 4 Wochen war schneller als die Zielpace 5:41"), "{}", res.verdict);
    assert!(res.verdict.contains("[Stoeggl 2015]"), "{}", res.verdict);
    assert!(res.verdict.contains("3,0 Laeufe pro Woche, wie im FIRST-Rahmen"), "{}", res.verdict);
}

#[test]
fn erg_zaehlt_als_cross_training_und_schneller_ist_gut() {
    let conn = db::open_in_memory().unwrap();
    marathon(&conn, "2027-10-10", None);
    einheit(&conn, 1, t("2026-12-13T08:00:00Z"), "rowing", 1800.0);
    einheit(&conn, 2, t("2026-12-20T08:00:00Z"), "rowing", 1800.0);
    for (id, split, w) in [(1, 130.0, 160.0), (2, 128.0, 168.0)] {
        conn.execute(
            "INSERT INTO erg_detail (activity_id, source, external_id, distance_m, duration_s, stroke_rate_avg, drag_factor, split_500m_s, avg_power_w)
             VALUES (?1, 'concept2', ?2, 6900, 1800, 20, 120, ?3, ?4)",
            params![id, format!("e{}", id), split, w],
        )
        .unwrap();
    }
    let res = AnalysisEngine::new(&conn).analyze(2, now()).unwrap().unwrap();
    assert!(res.verdict.contains("2,0 s/500 m schneller"), "{}", res.verdict);
    assert!(res.verdict.contains("Cross-Training"), "{}", res.verdict);
    // 168 W x 60 / 20 spm = 504 J
    assert!(res.verdict.contains("Arbeit pro Schlag 504 J"), "{}", res.verdict);
}

fn uebung(conn: &Connection, id: i64, name: &str, gruppen: &str) {
    conn.execute(
        "INSERT INTO exercise (id, canonical_name, muscle_groups) VALUES (?1, ?2, ?3)",
        params![id, name, gruppen],
    )
    .unwrap();
}

fn satz(conn: &Connection, act: i64, ex: i64, nr: i64, reps: i64, kg: f64, wann: &str) {
    conn.execute(
        "INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'garmin')",
        params![act, ex, nr, reps, kg, wann],
    )
    .unwrap();
}

#[test]
fn kraft_e1rm_bestwert_und_saetze_je_muskelgruppe() {
    let conn = db::open_in_memory().unwrap();
    marathon(&conn, "2027-10-10", None);
    uebung(&conn, 1, "Kniebeuge", r#"["Beine","Rumpf"]"#);
    uebung(&conn, 2, "Klimmzug", r#"["Ruecken"]"#);
    einheit(&conn, 1, t("2026-12-16T08:00:00Z"), "strength", 2400.0);
    einheit(&conn, 2, t("2026-12-20T08:00:00Z"), "strength", 2400.0);
    // Vorher: 80 kg x 5 -> e1RM 93,3; 60 kg x 15 (ueber 10 Wdh., zaehlt nicht)
    satz(&conn, 1, 1, 1, 5, 80.0, "2026-12-16T08:10:00Z");
    satz(&conn, 1, 1, 2, 15, 70.0, "2026-12-16T08:15:00Z");
    satz(&conn, 1, 2, 3, 6, 0.0, "2026-12-16T08:20:00Z");
    // Heute: 85 kg x 5 -> e1RM 99,2; Klimmzug 8 Wdh. ohne Zusatzgewicht
    satz(&conn, 2, 1, 1, 5, 85.0, "2026-12-20T08:10:00Z");
    satz(&conn, 2, 1, 2, 5, 85.0, "2026-12-20T08:15:00Z");
    satz(&conn, 2, 2, 3, 8, 0.0, "2026-12-20T08:20:00Z");
    let res = AnalysisEngine::new(&conn).analyze(2, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Neuer Bestwert Kniebeuge: geschaetztes 1RM 99,2 kg (vorher 93,3 kg)."), "{}", res.verdict);
    assert!(res.verdict.contains("[LeSuer 1997]"), "{}", res.verdict);
    assert!(res.verdict.contains("Neuer Wiederholungs-Bestwert Klimmzug: 8 (vorher 6)."), "{}", res.verdict);
    // 7 Tage: Kniebeuge 4 Saetze (Beine+Rumpf), Klimmzug 2 Saetze
    assert!(res.verdict.contains("Saetze je Muskelgruppe (7 Tage): Beine 4, Rumpf 4, Ruecken 2."), "{}", res.verdict);
    assert!(res.verdict.contains("[Berryman 2018]"), "{}", res.verdict);
    assert_eq!(res.basis["exercises"][0]["e1rm_kg"], 99.2);
}

#[test]
fn wochenrahmen_ueberschritten() {
    let conn = db::open_in_memory().unwrap();
    marathon(
        &conn,
        "2027-10-10",
        Some(Budget { days_per_week: Some(4), hours_min: Some(6.0), hours_max: Some(8.0) }),
    );
    // Woche ab Montag 14.12.: 5 Tage mit je 2 h
    for (i, tag) in ["14", "15", "16", "17", "18"].iter().enumerate() {
        einheit(&conn, i as i64 + 1, t(&format!("2026-12-{}T08:00:00Z", tag)), "cycling", 7200.0);
    }
    let res = AnalysisEngine::new(&conn).analyze(5, now()).unwrap().unwrap();
    assert!(
        res.verdict.contains("Dein Wochenrahmen: Diese Woche schon 10,0 h (Rahmen bis 8,0 h) und 5 Trainingstage (Rahmen 4)."),
        "{}",
        res.verdict
    );
    assert_eq!(res.basis["week_so_far"]["days"], 5);
}

#[test]
fn ohne_daten_und_ziel_keine_erfundene_bewertung() {
    let conn = db::open_in_memory().unwrap();
    einheit(&conn, 1, t("2026-12-20T08:00:00Z"), "cycling", 3600.0);
    let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
    assert!(res.verdict.contains("Noch keine Bewertung"), "{}", res.verdict);
    assert!(res.suggestions.is_none());
}

#[test]
fn ziele_speichern_aendern_und_pruefen() {
    let conn = db::open_in_memory().unwrap();
    let id = marathon(&conn, "2027-10-10", Some(Budget { days_per_week: Some(4), hours_min: None, hours_max: Some(8.0) }));
    let alle = ziele::list(&conn).unwrap();
    assert_eq!(alle.len(), 1);
    assert_eq!(alle[0]["target_time_s"], 14400.0);
    assert_eq!(alle[0]["config"]["distance_m"], 42195.0);
    assert_eq!(alle[0]["config"]["budget"]["days_per_week"], 4);

    // Aendern behaelt die ID
    let id2 = ziele::save(
        &conn,
        &ZielEingabe { id: Some(id), kind: "event".into(), title: "Herbstmarathon".into(), sport_type: Some("running".into()), target_date: Some("2027-10-10".into()), target_time_s: Some(14000.0), distance_m: Some(42195.0), budget: None },
    )
    .unwrap();
    assert_eq!(id, id2);
    let z = ziele::load(&conn, now());
    assert_eq!(z.saison.as_ref().unwrap().target_time_s, Some(14000.0));
    assert!(z.saison.as_ref().unwrap().budget.is_none());

    // Erreicht -> kein aktives Saisonziel mehr
    assert!(ziele::set_status(&conn, id, "reached").unwrap());
    assert!(ziele::load(&conn, now()).saison.is_none());

    // Validierung
    assert!(ziele::save(&conn, &ZielEingabe { kind: "event".into(), title: "Ohne Datum".into(), ..Default::default() }).is_err());
    assert!(ziele::save(&conn, &ZielEingabe { kind: "direction".into(), title: "  ".into(), ..Default::default() }).is_err());
    assert!(ziele::set_status(&conn, id, "egal").is_err());
}
