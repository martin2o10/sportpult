//! Mitreden, Vorschlag, Rueckgaengig, Schwachstellen und Pause. Alle Werte sind erfunden.

use chrono::NaiveDate;
use sportpult_core::{db, rusqlite::Connection};
use sportpult_plan::feedback::Art;
use sportpult_plan::kalender::{self, Eintrag};
use sportpult_plan::schwachstellen::{self, Schwachstelle};
use sportpult_plan::struktur::{Einheit, Uebung};
use sportpult_plan::{ablauf, auftrag, beine, mitreden, pause, profil, rueckgaengig, uebungen, Trainingsprofil};

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

/// Mittwoch
fn heute() -> NaiveDate {
    d("2026-06-10")
}

fn leer() -> Connection {
    let conn = db::open_in_memory().unwrap();
    conn.execute_batch("INSERT INTO goals (type, title, sport_type, target_date) VALUES ('event', 'Testlauf', 'running', '2026-10-04');").unwrap();
    profil::speichern(&conn, &Trainingsprofil { ausruestung: "Langhantel, Kurzhantel, Bank".into(), ..Default::default() }).unwrap();
    conn
}

fn kraft(conn: &Connection, tag: &str, namen: &[&str]) -> i64 {
    let uebungen = namen.iter().map(|n| Uebung { name: n.to_string(), saetze: Some(4), wiederholungen: "8".into(), gewicht_kg: Some(40.0), ..Default::default() }).collect();
    let einheit = Einheit { datum: d(tag), sport: "strength".into(), titel: "Kraft".into(), dauer_min: Some(50.0), intensitaet: "mittel".into(), uebungen, ..Default::default() };
    kalender::speichern(conn, &Eintrag { herkunft: "plan".into(), ..Eintrag::from(&einheit) }).unwrap()
}

fn lauf(conn: &Connection, tag: &str, min: f64) -> i64 {
    kalender::speichern(conn, &Eintrag { datum: d(tag), sport: "running".into(), titel: "Langer Lauf".into(), dauer_s: Some(min * 60.0), herkunft: "plan".into(), ..Default::default() }).unwrap()
}

fn gemacht(conn: &Connection, tag: &str, sport: &str) -> i64 {
    conn.execute("INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES (?1, 3000, ?2, 'garmin')", (format!("{tag}T10:00:00Z"), sport)).unwrap();
    conn.last_insert_rowid()
}

fn einheit(conn: &Connection, id: i64) -> Einheit {
    let (g, _) = kalender::zeitraum(conn, d("2026-06-01"), d("2026-12-31")).unwrap();
    g.iter().find(|e| e.id == Some(id)).unwrap().als_einheit()
}

const KRAFTPLAN: &str = r#"{"sportpult_plan": 1, "einheiten": [
  {"datum":"2026-06-20","sportart":"Krafttraining","titel":"Beine","dauer_min":50,"intensitaet":"mittel","uebungen":[{"name":"Kniebeuge","saetze":3,"wiederholungen":"8"},{"name":"Kreuzheben","saetze":3,"wiederholungen":"5"}]},
  {"datum":"2026-06-21","sportart":"Laufen","titel":"Langer Lauf","dauer_min":120,"intensitaet":"locker"}]}"#;

#[test]
fn einmal_oder_immer_aendern() {
    let conn = leer();
    let (a, b) = (kraft(&conn, "2026-06-12", &["Kniebeuge", "Bankdrücken"]), kraft(&conn, "2026-06-19", &["Kniebeuge"]));
    let neu = Uebung { name: "Kniebeuge".into(), saetze: Some(3), wiederholungen: "10".into(), gewicht_kg: Some(50.0), ..Default::default() };
    assert_eq!(mitreden::aendern(&conn, a, 0, Some(&neu), false, heute()).unwrap(), 1);
    assert_eq!((einheit(&conn, a).uebungen[0].saetze, einheit(&conn, b).uebungen[0].saetze), (Some(3), Some(4)));
    assert!(mitreden::wuensche(&conn).unwrap().is_empty());

    assert_eq!(mitreden::aendern(&conn, a, 0, Some(&neu), true, heute()).unwrap(), 2);
    assert_eq!(einheit(&conn, b).uebungen[0].gewicht_kg, Some(50.0));
    // Gilt auch fuer einen neuen Plan.
    ablauf::vorschlagen(&conn, KRAFTPLAN, "eingefuegt", false, heute()).unwrap();
    let v = ablauf::vorschlag(&conn).unwrap().unwrap();
    assert_eq!(v.plan.einheiten[0].uebungen[0].wiederholungen, "10");
    assert!(mitreden::aendern(&conn, a, 0, Some(&Uebung::default()), false, heute()).is_err());
    assert!(mitreden::aendern(&conn, a, 9, None, false, heute()).is_err());
}

#[test]
fn was_er_nicht_mag_kommt_nicht_wieder() {
    let conn = leer();
    let a = kraft(&conn, "2026-06-12", &["Kniebeuge mit Langhantel", "Bankdrücken"]);
    let s = mitreden::nicht_moegen(&conn, "Kniebeuge", heute()).unwrap();
    assert_eq!(s.len(), 1, "{s:?}");
    let e = einheit(&conn, a);
    assert!(e.uebungen.len() == 2 && uebungen::finden(&e.uebungen[0].name).unwrap().key != "kniebeuge", "{:?}", e.uebungen);
    assert_eq!(e.uebungen[0].saetze, Some(4));
    // Der Auftrag nennt es, und ein Plan, der sich nicht daran haelt, wird angepasst.
    assert!(auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("niemals einplanen, auch nicht unter anderem Namen: Kniebeuge"));
    ablauf::vorschlagen(&conn, KRAFTPLAN, "eingefuegt", false, heute()).unwrap();
    let v = ablauf::vorschlag(&conn).unwrap().unwrap();
    assert!(v.angepasst[0].contains("nicht magst") && v.plan.einheiten.iter().all(|e| e.uebungen.iter().all(|u| u.name != "Kniebeuge")));
    mitreden::sperren(&conn, "Kniebeuge mit Langhantel", false).unwrap();
    assert!(mitreden::gesperrte(&conn).unwrap().is_empty());
}

#[test]
fn vorschlag_gilt_erst_nach_dem_annehmen() {
    let conn = leer();
    ablauf::beginnen(&conn, heute(), Art::Neu).unwrap();
    let r = ablauf::vorschlagen(&conn, KRAFTPLAN, "eingefuegt", false, heute()).unwrap();
    assert!(r.vorschlag && !r.gespeichert && r.einheiten == 2, "{r:?}");
    let anzahl = || conn.query_row("SELECT COUNT(*) FROM planned_workouts", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(anzahl(), 0);
    // Beintraining ist vom Tag vor dem langen Lauf weggerueckt.
    let v = ablauf::vorschlag(&conn).unwrap().unwrap();
    assert!(v.plan.einheiten[0].datum == d("2026-06-19") && v.angepasst.len() == 1, "{v:?}");
    let mut e = v.plan.einheiten.clone();
    e.remove(1);
    ablauf::vorschlag_aendern(&conn, e).unwrap();

    rueckgaengig::merken(&conn).unwrap();
    assert!(ablauf::vorschlag_annehmen(&conn, heute()).unwrap().gespeichert);
    assert_eq!(anzahl(), 1);
    assert!(ablauf::vorschlag(&conn).unwrap().is_none());
    // Auch das Annehmen laesst sich zuruecknehmen.
    assert!(rueckgaengig::zurueck(&conn).unwrap());
    assert!(anzahl() == 0 && ablauf::vorschlag(&conn).unwrap().is_some());
    assert!(!rueckgaengig::zurueck(&conn).unwrap());

    ablauf::vorschlag_verwerfen(&conn).unwrap();
    assert!(ablauf::stand(&conn, heute()).unwrap()["vorschlag"].is_null());
}

#[test]
fn rueckgaengig_stellt_alles_her() {
    let conn = leer();
    let a = kraft(&conn, "2026-06-12", &["Kniebeuge"]);
    let s = schwachstellen::speichern(&conn, &Schwachstelle { stelle: "Schulter".into(), art: "steif".into(), staerke: 1, ..Default::default() }).unwrap();
    schwachstellen::antworten(&conn, s, gemacht(&conn, "2026-06-09", "rowing"), heute(), 2).unwrap();
    rueckgaengig::merken(&conn).unwrap();
    kalender::loeschen(&conn, a).unwrap();
    schwachstellen::loeschen(&conn, s).unwrap();
    kraft(&conn, "2026-06-13", &[]);
    conn.execute("DELETE FROM goals", []).unwrap();
    assert!(rueckgaengig::zurueck(&conn).unwrap());
    assert_eq!(einheit(&conn, a).uebungen[0].name, "Kniebeuge");
    let n: (i64, i64, i64) = conn.query_row("SELECT (SELECT COUNT(*) FROM planned_workouts), (SELECT COUNT(*) FROM goals), (SELECT COUNT(*) FROM schwachstelle_eintrag)", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!(n, (1, 1, 1));
}

#[test]
fn beine_im_kalender_schonen() {
    let conn = leer();
    let k = kraft(&conn, "2026-06-13", &["Kniebeuge", "Kreuzheben"]);
    lauf(&conn, "2026-06-14", 110.0);
    let v = beine::im_kalender(&conn, heute()).unwrap();
    assert_eq!(v[0].wege, vec![(k, d("2026-06-12"))]);
    for (id, tag) in &v[0].wege {
        kalender::verschieben(&conn, *id, *tag).unwrap();
    }
    assert!(beine::im_kalender(&conn, heute()).unwrap().is_empty());
}

#[test]
fn schwachstelle_fragt_einmal_und_geht_nur_mit_erlaubnis_an_die_ki() {
    let conn = leer();
    let s = Schwachstelle { stelle: "Schulter".into(), art: "schwaeche".into(), sportarten: vec!["rowing".into()], wann: vec!["bei langen Einheiten".into()], staerke: 2, ..Default::default() };
    let id = schwachstellen::speichern(&conn, &s).unwrap();
    conn.execute("UPDATE schwachstelle SET created_at = '2026-06-01T08:00:00Z'", []).unwrap();
    assert!(schwachstellen::frage(&conn, heute()).unwrap().is_none());
    gemacht(&conn, "2026-06-09", "running");
    assert!(schwachstellen::frage(&conn, heute()).unwrap().is_none());
    let a = gemacht(&conn, "2026-06-09", "rowing");
    assert_eq!(schwachstellen::frage(&conn, heute()).unwrap().unwrap()["activity_id"], a);
    schwachstellen::antworten(&conn, id, a, heute(), 3).unwrap();
    assert!(schwachstellen::frage(&conn, heute()).unwrap().is_none());
    for (tag, wie) in [("2026-06-10", 3), ("2026-06-11", 1), ("2026-06-12", 0)] {
        schwachstellen::antworten(&conn, id, gemacht(&conn, tag, "rowing"), d(tag), wie).unwrap();
    }
    assert_eq!(schwachstellen::seite(&conn).unwrap()["liste"][0]["satz"], "Es wird besser.");

    assert!(!auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("Schulter"));
    schwachstellen::im_plan_setzen(&conn, true).unwrap();
    let t = auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text;
    assert!(t.contains("- Schulter: schnelle Ermüdung oder Schwäche, deutlich, bei Rudern, bei langen Einheiten"), "{t}");
    schwachstellen::beenden(&conn, id, true).unwrap();
    assert!(!auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("Schulter"));
}

#[test]
fn nach_einer_pause_geht_es_sanft_weiter() {
    let conn = leer();
    gemacht(&conn, "2026-05-20", "running");
    let (a, k) = (lauf(&conn, "2026-06-11", 60.0), kraft(&conn, "2026-06-12", &["Kniebeuge"]));
    let s = pause::stand(&conn, heute()).unwrap().unwrap();
    assert_eq!((s.tage, s.einheiten), (21, 2));
    assert_eq!(pause::erledigen(&conn, true, heute()).unwrap(), 2);
    assert!(pause::stand(&conn, heute()).unwrap().is_none());
    let (l, k) = (einheit(&conn, a), einheit(&conn, k));
    assert_eq!((l.dauer_min, l.intensitaet.as_str()), (Some(30.0), "locker"));
    assert_eq!((k.uebungen[0].saetze, k.uebungen[0].gewicht_kg), (Some(2), Some(24.0)));
}

#[test]
fn urlaub_laesst_einheiten_ausfallen() {
    let conn = leer();
    lauf(&conn, "2026-06-15", 60.0);
    lauf(&conn, "2026-06-29", 60.0);
    let t = pause::urlaub(&conn, d("2026-06-14"), d("2026-06-27"), heute()).unwrap();
    assert!(t.starts_with("Eine Einheit fällt aus.") && t.contains("1 kürzeren"), "{t}");
    assert!(pause::urlaub(&conn, d("2026-06-14"), d("2026-06-13"), heute()).is_err());

    // Am Montag schon gelaufen: der Lauf vom Mittwoch ist erledigt und faellt nicht aus.
    let conn = leer();
    lauf(&conn, "2026-06-10", 50.0);
    gemacht(&conn, "2026-06-08", "running");
    assert!(pause::urlaub(&conn, heute(), d("2026-06-13"), heute()).unwrap().starts_with("In dieser Zeit war nichts geplant."));
}

#[test]
fn uebung_der_woche_wechselt_und_laesst_sich_einplanen() {
    let conn = leer();
    let erste = uebungen::der_woche(&conn, heute()).unwrap();
    assert_eq!(uebungen::der_woche(&conn, d("2026-06-14")).unwrap()["uebung"]["key"], erste["uebung"]["key"]);
    let mut gesehen = std::collections::BTreeSet::new();
    let mut laufen = 0;
    for w in 0..15 {
        let e = uebungen::der_woche(&conn, heute() + chrono::Duration::weeks(w)).unwrap();
        laufen += e["uebung"]["laufen"].as_bool().unwrap() as u32;
        assert!(gesehen.insert(e["uebung"]["key"].as_str().unwrap().to_string()), "doppelt");
    }
    assert_eq!(laufen, 10);

    let key = erste["uebung"]["key"].as_str().unwrap();
    assert!(uebungen::einplanen(&conn, key, heute()).is_err());
    let id = kraft(&conn, "2026-06-12", &["Kniebeuge"]);
    uebungen::einplanen(&conn, key, heute()).unwrap();
    assert_eq!(einheit(&conn, id).uebungen[1].saetze, Some(2));
    assert!(uebungen::einplanen(&conn, key, heute()).is_err());
}

#[test]
fn fokus_lenkt_die_uebung_der_woche() {
    let conn = leer();
    let fokus = |b: &str, g: &str| uebungen::Fokus { bereich: b.into(), geraet: g.into() };
    assert!(uebungen::fokus_setzen(&conn, &fokus("", "kettlebell")).is_err(), "Geraet fehlt im Profil");
    profil::speichern(&conn, &Trainingsprofil { ausruestung: "Kettlebell, Langhantel".into(), ..Default::default() }).unwrap();
    assert!(uebungen::fokus_setzen(&conn, &fokus("Waden", "kettlebell")).is_err() && uebungen::fokus_setzen(&conn, &fokus("Bart", "")).is_err());

    let vorher = uebungen::der_woche(&conn, heute()).unwrap()["uebung"]["key"].clone();
    rueckgaengig::merken(&conn).unwrap();
    uebungen::fokus_setzen(&conn, &fokus("Hüfte", "kettlebell")).unwrap();
    let mut letzte = String::new();
    let mut gesehen = std::collections::BTreeSet::new();
    for w in 0..8 {
        let r = uebungen::der_woche(&conn, heute() + chrono::Duration::weeks(w)).unwrap();
        let key = r["uebung"]["key"].as_str().unwrap().to_string();
        assert_eq!(r["uebung"]["bereich"], "Hüfte");
        assert!(r["uebung"]["geraete"].to_string().contains("kettlebell") && key != letzte, "{key}");
        gesehen.insert(key.clone());
        letzte = key;
    }
    assert_eq!(gesehen.len(), 4, "{gesehen:?}");
    // Faellt alles davon weg, kommt trotzdem eine Uebung.
    for k in &gesehen {
        let name = &uebungen::alle().iter().find(|e| e.key == *k).unwrap().name;
        mitreden::sperren(&conn, name, true).unwrap();
    }
    assert_ne!(uebungen::der_woche(&conn, heute()).unwrap()["uebung"]["bereich"], "");
    assert!(rueckgaengig::zurueck(&conn).unwrap());
    let r = uebungen::der_woche(&conn, heute()).unwrap();
    assert_eq!((&r["uebung"]["key"], &r["fokus"]["bereich"]), (&vorher, &serde_json::json!("")));
}
