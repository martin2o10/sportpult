//! Dieselbe Rudereinheit aus Logbook, als Logbook-Kopie in Garmin und von der Uhr.

use sportpult_core::db;
use sportpult_core::rusqlite::{params, Connection};
use sportpult_sync::merge::pruefung_zusammenlegen;
use sportpult_sync::MergeEngine;

/// (Quelle, genaue Sportart, Start, Dauer in Minuten, Strecke)
type Einheit<'a> = (&'a str, &'a str, &'a str, f64, f64);

fn einfuegen(conn: &Connection, id: i64, (quelle, genau, start, minuten, m): Einheit) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, source_sport, distance_m, avg_heart_rate)
         VALUES (?1, '2026-02-25T' || ?2 || ':00Z', ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, start, minuten * 60.0, sportpult_sync::canonical_sport(genau), quelle, genau, m, (quelle == "garmin").then_some(140)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, ?2, ?3)",
        params![id, quelle, format!("x{id}")],
    )
    .unwrap();
}

/// Uebrige IDs nach einem Lauf; ein zweiter Lauf darf nichts mehr aendern.
fn uebrig(einheiten: &[Einheit]) -> (Connection, Vec<i64>) {
    let conn = db::open_in_memory().unwrap();
    for (i, e) in einheiten.iter().enumerate() {
        einfuegen(&conn, i as i64 + 1, *e);
    }
    MergeEngine::new(&conn).run().unwrap();
    let zweiter = MergeEngine::new(&conn).run().unwrap();
    assert_eq!((zweiter.merged, zweiter.reviews), (0, 0), "idempotent");
    let ids = ids(&conn);
    (conn, ids)
}

fn ids(conn: &Connection) -> Vec<i64> {
    conn.prepare("SELECT id FROM activity ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

fn offene(conn: &Connection) -> Vec<i64> {
    conn.prepare("SELECT id FROM merge_review WHERE status = 'pending'").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

const LOGBOOK: Einheit = ("concept2", "indoor_rowing", "07:10", 30.0, 7000.0);
const KOPIE: Einheit = ("garmin", "indoor_rowing", "07:10", 30.0, 7000.0);
const UHR: Einheit = ("garmin", "indoor_rowing", "07:02", 45.0, 6400.0);

#[test]
fn logbook_kopie_und_uhr_werden_eine_einheit_mit_puls() {
    let (conn, rest) = uebrig(&[UHR, KOPIE, LOGBOOK]);
    assert_eq!(rest, [3], "das Logbook bleibt");
    let (puls, links, neben): (i64, i64, i64) = conn
        .query_row(
            "SELECT avg_heart_rate, (SELECT COUNT(*) FROM activity_source_link), (SELECT SUM(neben) FROM activity_source_link) FROM activity",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((puls, links, neben), (140, 3, 2));
}

#[test]
fn ohne_concept2_bleibt_von_kopie_und_uhr_eine() {
    assert_eq!(uebrig(&[UHR, KOPIE]).1, [2]);
}

#[test]
fn eine_uhr_aufzeichnung_ueber_mehrere_stuecke() {
    let uhr = ("garmin", "indoor_rowing", "07:00", 60.0, 11000.0);
    let stuecke = [("07:02", 10.0, 2000.0), ("07:14", 30.0, 7000.0), ("07:46", 10.0, 2000.0)];
    let c2 = stuecke.map(|(s, d, m)| ("concept2", "indoor_rowing", s, d, m));
    let kopien = stuecke.map(|(s, d, m)| ("garmin", "indoor_rowing", s, d, m));
    assert_eq!(uebrig(&[uhr, c2[0], c2[1], c2[2]]).1, [2, 3, 4]);
    assert_eq!(uebrig(&[uhr, kopien[0], kopien[1], kopien[2]]).1, [2, 3, 4]);
    assert_eq!(uebrig(&[uhr, kopien[0], kopien[1], kopien[2], c2[0], c2[1], c2[2]]).1, [5, 6, 7]);
}

#[test]
fn cardio_profil_nur_bei_fast_gleicher_zeit() {
    assert_eq!(uebrig(&[("garmin", "indoor_cardio", "07:09", 32.0, 0.0), LOGBOOK]).1, [2]);
    assert_eq!(uebrig(&[("garmin", "indoor_cardio", "07:00", 90.0, 0.0), LOGBOOK]).1, [1, 2], "Zirkel mit Ruderteil");
    assert_eq!(uebrig(&[("garmin", "strength_training", "07:09", 32.0, 0.0), LOGBOOK]).1, [1, 2]);
}

#[test]
fn bikeerg_kopie_wird_zusammengefuehrt() {
    let (_, rest) = uebrig(&[("garmin", "indoor_cycling", "07:00", 30.0, 15000.0), ("concept2", "indoor_cycling", "07:00", 30.0, 15000.0)]);
    assert_eq!(rest, [2]);
}

#[test]
fn getrennte_einheiten_bleiben_getrennt() {
    let zweite = ("garmin", "indoor_rowing", "18:00", 60.0, 13000.0);
    let (conn, rest) = uebrig(&[LOGBOOK, zweite]);
    assert_eq!(rest, [1, 2]);
    assert!(offene(&conn).is_empty());
    let nahtlos = ("concept2", "indoor_rowing", "07:41", 30.0, 7000.0);
    assert_eq!(uebrig(&[LOGBOOK, nahtlos]).1, [1, 2]);
}

#[test]
fn kopie_mit_anderer_uhrzeit() {
    // Zeitzone, Ende statt Start, beliebig verschoben: Dauer und Strecke stimmen.
    for start in ["08:10", "07:40", "09:33"] {
        assert_eq!(uebrig(&[("garmin", "indoor_rowing", start, 30.0, 7004.0), LOGBOOK]).1, [2], "{start}");
    }
}

#[test]
fn zwei_stuecke_kurz_hintereinander_bleiben_zwei() {
    let c2 = |s, d, m| ("concept2", "indoor_rowing", s, d, m);
    let g = |s, d, m| ("garmin", "indoor_rowing", s, d, m);
    // Kopien gleich, eine Stunde verschoben, oder so, dass die erste Kopie auf dem zweiten Stueck liegt.
    for (a, b) in [("07:00", "07:10"), ("08:00", "08:10"), ("07:09", "07:19")] {
        assert_eq!(uebrig(&[c2("07:00", 9.0, 2000.0), c2("07:10", 8.0, 2000.0), g(a, 9.0, 2000.0), g(b, 8.0, 2000.0)]).1, [1, 2]);
        // auch bei ganz gleichen Stuecken
        assert_eq!(uebrig(&[c2("07:00", 8.0, 2000.0), c2("07:10", 8.0, 2000.0), g(a, 8.0, 2000.0), g(b, 8.0, 2000.0)]).1, [1, 2]);
    }
    // Logbook noch nicht geladen
    assert_eq!(uebrig(&[g("07:00", 8.0, 2000.0), g("07:10", 8.0, 2000.0)]).1, [1, 2]);
}

#[test]
fn intervalle_mit_pausen() {
    // 5 x 4 min mit 10 min Pausen; Garmin zaehlt die Pausen mit oder nicht.
    for (start, minuten, m) in [("07:00", 30.0, 5000.0), ("07:00", 30.0, 5300.0), ("07:00", 20.0, 5000.0), ("08:00", 30.0, 5300.0)] {
        let conn = db::open_in_memory().unwrap();
        einfuegen(&conn, 1, ("concept2", "indoor_rowing", "07:00", 20.0, 5000.0));
        conn.execute(
            r#"INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('concept2', 'x1', 'h', '{"rest_time":6000,"rest_distance":300}')"#,
            [],
        )
        .unwrap();
        einfuegen(&conn, 2, ("garmin", "indoor_rowing", start, minuten, m));
        MergeEngine::new(&conn).run().unwrap();
        assert_eq!(ids(&conn), [1], "{start} {minuten} {m}");
    }
}

#[test]
fn aehnlich_aber_andere_zeit_fragt_nach() {
    let aehnlich = ("garmin", "indoor_rowing", "09:33", 30.5, 6900.0);
    let (conn, rest) = uebrig(&[aehnlich, LOGBOOK]);
    assert_eq!(rest, [1, 2]);
    let [frage] = offene(&conn)[..] else { panic!("eine Frage") };
    assert!(pruefung_zusammenlegen(&conn, frage).unwrap());
    assert_eq!(ids(&conn), [2]);
    assert!(!pruefung_zusammenlegen(&conn, frage).unwrap());

    let (conn, _) = uebrig(&[aehnlich, LOGBOOK]);
    conn.execute("UPDATE merge_review SET status = 'ignored'", []).unwrap();
    MergeEngine::new(&conn).run().unwrap();
    assert_eq!(ids(&conn), [1, 2]);
    assert!(offene(&conn).is_empty());
}

#[test]
fn schon_doppelt_geladene_werden_nach_dem_update_zusammengefuehrt() {
    // Stand von 0.2.3: Start des Intervalls ohne Pausen gerechnet, Garmin-Kopie daneben.
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    sportpult_core::migrations::all().to_version(&mut conn, 9).unwrap();
    einfuegen(&conn, 1, ("concept2", "indoor_rowing", "07:10", 20.0, 5000.0));
    conn.execute(
        r#"INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('concept2', 'x1', 'h', '{"rest_time":6000}')"#,
        [],
    )
    .unwrap();
    einfuegen(&conn, 2, ("garmin", "indoor_rowing", "07:00", 30.0, 5000.0));
    einfuegen(&conn, 3, ("garmin", "running", "18:00", 30.0, 5000.0));
    sportpult_core::migrations::apply(&mut conn).unwrap();
    MergeEngine::new(&conn).run().unwrap();
    assert_eq!(ids(&conn), [1, 3]);
    let start: String = conn.query_row("SELECT start_time FROM activity WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(start, "2026-02-25T07:00:00Z");
}
