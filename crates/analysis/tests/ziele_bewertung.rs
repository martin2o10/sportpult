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
    assert!(res.verdict.contains("Das geht besser:"), "{}", res.verdict);
    assert!(res.verdict.contains("50 % mehr als in den zwei Wochen davor"), "{}", res.verdict);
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
    assert!(res.verdict.contains("Das war gut:"), "{}", res.verdict);
    assert!(res.verdict.contains("10 % mehr als in den zwei Wochen davor"), "{}", res.verdict);
    assert!(!res.verdict.contains("Das geht besser:"), "{}", res.verdict);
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
        res.verdict.contains("Deine Ziele: Herbstmarathon am 10.10.2027, in 42 Wochen, Zieltempo 5:41 pro km; dauerhafte Richtung Trailrunning."),
        "{}",
        res.verdict
    );
    assert!(res.verdict.contains("Dein Tempo lag 29 Sekunden pro km über dem Zieltempo von 5:41."), "{}", res.verdict);
    assert!(res.verdict.contains("Für Trailrunning zählen auch die Höhenmeter: heute 240"), "{}", res.verdict);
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
    assert!(res.verdict.contains("Deine Ziele: dauerhafte Richtung Trailrunning."), "{}", res.verdict);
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
    assert!(res.verdict.contains("im Schnitt 2 Mal pro Woche gelaufen. Das Marathonprogramm FIRST plant drei"), "{}", res.verdict);
    assert!(res.verdict.contains("[FIRST]"), "{}", res.verdict);
    assert_eq!(res.basis["week_structure_4w"]["runs_per_week"], 2.0);
    // Langsamer als das Zieltempo, aber ohne Puls: kein Lob fuer ruhiges Training.
    assert!(!res.verdict.contains("ruhig"), "{}", res.verdict);
}

#[test]
fn lob_fuer_ruhiges_lauftraining_braucht_einen_ruhigen_puls() {
    // Maximalpuls 190: Puls 140 ist locker, 175 hart. Das Tempo ist gleich.
    for (puls, lob) in [(140, true), (175, false)] {
        let conn = db::open_in_memory().unwrap();
        marathon(&conn, "2027-10-10", None);
        let heute = t("2026-12-20T08:00:00Z");
        for i in 0..12 {
            lauf(&conn, i + 1, heute - Duration::days(i * 2), 8.0, 400.0, 0.0);
            conn.execute("UPDATE activity SET max_heart_rate = 190 WHERE id = ?1", [i + 1]).unwrap();
            conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'garmin', ?1)", [i + 1]).unwrap();
            conn.execute(
                "INSERT INTO datei_auswertung (source, external_id, fassung, puls) VALUES ('garmin', ?1, 1, ?2)",
                params![(i + 1).to_string(), format!("[[{puls},3200]]")],
            )
            .unwrap();
        }
        let res = AnalysisEngine::new(&conn).analyze(1, now()).unwrap().unwrap();
        assert_eq!(res.verdict.contains("überwiegend ruhig"), lob, "Puls {puls}: {}", res.verdict);
    }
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
    assert!(res.verdict.contains("war 100 % deiner Laufzeit schneller als dein Zieltempo von 5:41"), "{}", res.verdict);
    assert!(res.verdict.contains("[Stöggl 2015]"), "{}", res.verdict);
    assert!(res.verdict.contains("im Schnitt 3 Mal pro Woche gelaufen. Drei gezielte Läufe"), "{}", res.verdict);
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
    assert!(res.verdict.contains("2,0 Sekunden pro 500 m schneller"), "{}", res.verdict);
    assert!(res.verdict.contains("Rudern und Radfahren ergänzen dein Lauftraining"), "{}", res.verdict);
    // 168 W x 60 / 20 spm = 504 J
    assert_eq!(res.basis["work_per_stroke_j"], 504.0);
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
    assert!(res.verdict.contains("Kniebeuge: 85 kg × 5 war dein stärkster Satz seit mindestens zwölf Monaten. Bisher waren es 80 kg × 5."), "{}", res.verdict);
    assert!(res.verdict.contains("[LeSuer 1997]"), "{}", res.verdict);
    assert!(res.verdict.contains("Klimmzug: 8 Wiederholungen am Stück ohne Zusatzgewicht"), "{}", res.verdict);
    // 7 Tage: Kniebeuge 4 Saetze (Beine+Rumpf), Klimmzug 2 Saetze
    assert!(res.verdict.contains("Sätze je Muskelgruppe in den letzten sieben Tagen: Beine 4, Rumpf 4, Ruecken 2."), "{}", res.verdict);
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
        res.verdict.contains("Dein Wochenrahmen: Diese Woche hast du schon 10 Stunden trainiert (dein Rahmen: höchstens 8), an 5 Tagen (dein Rahmen: 4)."),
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
    assert!(res.verdict.contains("fehlen noch Vergleichswerte"), "{}", res.verdict);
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

/// Martins Einwand: ein zehn Jahre alter Rekord ist kein Massstab fuer heute.
#[test]
fn alte_rekorde_sind_kein_massstab() {
    let conn = db::open_in_memory().unwrap();
    uebung(&conn, 1, "Bankdrücken Langhantel", "[]");
    for (id, wann) in [(1, "2017-05-01T08:00:00Z"), (2, "2026-11-20T08:00:00Z"), (3, "2026-12-20T08:00:00Z")] {
        einheit(&conn, id, t(wann), "strength", 2400.0);
    }
    satz(&conn, 1, 1, 1, 5, 90.0, "2017-05-01T08:00:00Z");
    satz(&conn, 2, 1, 1, 8, 50.0, "2026-11-20T08:00:00Z");
    satz(&conn, 3, 1, 1, 8, 50.0, "2026-12-20T08:00:00Z");
    let e = AnalysisEngine::new(&conn);
    let v = e.analyze(3, now()).unwrap().unwrap().verdict;
    assert!(v.contains("Auf dem Niveau der letzten zwölf Wochen: Bankdrücken Langhantel."), "{v}");
    assert!(!v.contains("90") && !v.contains("1RM"), "{v}");

    // Deutlich leichter: neutral erklaert, nicht als Fehler
    conn.execute("UPDATE strength_set SET weight_kg = 35 WHERE activity_id = 3", []).unwrap();
    let v = e.analyze(3, now()).unwrap().unwrap();
    assert!(v.verdict.contains("Bankdrücken Langhantel: Diesmal warst du leichter unterwegs als zuletzt, dein stärkster Satz war 35 kg × 8 nach 50 kg × 8"), "{}", v.verdict);
    assert!(v.suggestions.is_none());

    // Laenger als zwoelf Wochen her: kein Vergleich, neuer Ausgangswert
    conn.execute("UPDATE activity SET start_time = '2026-06-20T08:00:00Z' WHERE id = 2", []).unwrap();
    let v = e.analyze(3, now()).unwrap().unwrap().verdict;
    assert!(v.contains("Wieder dabei, das letzte Mal war vor 6 Monaten."), "{v}");
}

/// Kein Satz in den Bewertungen darf Umlaute umschreiben oder Kuerzel ohne
/// Erklaerung enthalten.
#[test]
fn texte_ohne_umschriebene_umlaute_und_kuerzel() {
    let quelle = include_str!("../src/evaluators.rs");
    for zeile in quelle.lines().filter(|z| !z.trim_start().starts_with("//")) {
        for text in zeile.split('"').skip(1).step_by(2) {
            for falsch in ["1RM", "Laeufe", "Saetze", "Hoehen", "fuer ", "naechst", "laengst", "ueber", "geschaetzt", "Pace", "Split"] {
                assert!(!text.contains(falsch), "{falsch} in: {text}");
            }
        }
    }
}
