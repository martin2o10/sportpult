//! Benachrichtigungen, PDF und ausgefuellte Blaetter. Alle Werte sind erfunden.

use chrono::{NaiveDate, NaiveDateTime};
use sportpult_core::{db, rusqlite::Connection};
use sportpult_plan::hinweise::{self, Einstellung};
use sportpult_plan::kalender::{self, Eintrag};
use sportpult_plan::struktur::{Abschnitt, Einheit, Uebung};
use sportpult_plan::{blatt, zettel};

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn um(tag: &str, uhr: &str) -> NaiveDateTime {
    d(tag).and_time(uhr.parse().unwrap())
}

fn mit_plan() -> (Connection, i64, i64) {
    let conn = db::open_in_memory().unwrap();
    let u = |n: &str, w: &str, h: &str| Uebung { name: n.into(), saetze: Some(3), wiederholungen: w.into(), gewicht_kg: Some(42.5), pause_s: Some(90.0), hinweis: h.into(), ..Default::default() };
    let kraft = Einheit { datum: d("2026-06-12"), sport: "strength".into(), titel: "Kraft für die Beine".into(), zweck: "Kräftigt Oberschenkel und Hüfte.".into(), dauer_min: Some(50.0), uebungen: vec![u("Kniebeuge", "8 bis 10", "Die Knie zeigen in Richtung der Zehen."), u("Unterarmstütz", "30 Sekunden", "")], ..Default::default() };
    let lauf = Einheit { datum: d("2026-06-14"), sport: "running".into(), titel: "Langer Lauf".into(), dauer_min: Some(100.0), strecke_km: Some(15.0), aufbau: vec![Abschnitt { teil: "Hauptteil".into(), dauer_min: Some(100.0), vorgabe: "locker".into(), ..Default::default() }], ..Default::default() };
    let s = |e: &Einheit| kalender::speichern(&conn, &Eintrag { herkunft: "plan".into(), ..Eintrag::from(e) }).unwrap();
    let (a, b) = (s(&kraft), s(&lauf));
    (conn, a, b)
}

#[test]
fn hoechstens_einer_am_tag_und_ab_neun_ruhe() {
    let (conn, ..) = mit_plan();
    // Donnerstag, morgen Kraft
    assert_eq!(hinweise::faellig(&conn, um("2026-06-11", "18:59:00")).unwrap(), None);
    assert_eq!(hinweise::faellig(&conn, um("2026-06-11", "21:00:00")).unwrap(), None);
    let h = hinweise::faellig(&conn, um("2026-06-11", "19:30:00")).unwrap().unwrap();
    assert_eq!((h.titel.as_str(), h.text.as_str()), ("Morgen steht an", "Kraft für die Beine, 50 Minuten"));
    assert_eq!(hinweise::faellig(&conn, um("2026-06-11", "20:00:00")).unwrap(), None);
    // Freitag: morgen ist nichts, also keine Nachricht.
    assert_eq!(hinweise::faellig(&conn, um("2026-06-12", "19:00:00")).unwrap(), None);
}

#[test]
fn einzeln_abschaltbar_und_woche_am_sonntag() {
    let (conn, ..) = mit_plan();
    conn.execute_batch("INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES ('2026-06-10T10:00:00Z', 5400, 'yoga', 'garmin');").unwrap();
    let mut e = Einstellung { einheit: false, bestleistung: false, ..Default::default() };
    hinweise::einstellen(&conn, &e).unwrap();
    assert_eq!(hinweise::faellig(&conn, um("2026-06-13", "19:00:00")).unwrap(), None);
    let h = hinweise::faellig(&conn, um("2026-06-14", "19:00:00")).unwrap().unwrap();
    assert_eq!((h.titel.as_str(), h.text.as_str()), ("Deine Woche", "1 Einheit mit zusammen 1:30 Stunden."));
    assert_eq!(hinweise::faellig(&conn, um("2026-06-15", "19:00:00")).unwrap().unwrap().titel, "Neue Übung der Woche");
    e.uhrzeit = "21:30".into();
    assert!(hinweise::einstellen(&conn, &e).is_err());
    hinweise::einstellen(&conn, &Einstellung { uhrzeit: "08:00".into(), uebung: false, woche: false, auswertung: false, ..e }).unwrap();
    assert_eq!(hinweise::faellig(&conn, um("2026-06-21", "19:00:00")).unwrap(), None);
}

#[test]
fn pdf_hat_uebersicht_und_blaetter() {
    let (conn, a, _) = mit_plan();
    let p = blatt::erstellen(&conn, d("2026-06-10")).unwrap();
    let text: String = p.iter().map(|b| *b as char).collect();
    assert!(text.contains("/Count 2") && text.contains(&format!("(Nr. {a})")) && text.contains("3 \u{d7} 8 bis 10 mit 42,5 kg, 90 s Pause"));
    if let Ok(ziel) = std::env::var("BLATT_ZIEL") {
        std::fs::write(ziel, p).unwrap();
    }
    assert!(blatt::erstellen(&db::open_in_memory().unwrap(), d("2026-06-10")).is_err());
    assert_eq!(blatt::dateiname(d("2026-06-10")), "Trainingsplan-2026-06-08.pdf");
}

#[test]
fn zettel_lesen_und_pruefen() {
    let (conn, a, b) = mit_plan();
    assert!(zettel::auftrag(&conn, d("2026-06-12")).unwrap().contains(&format!("Nr. {a}: Fr 12.06., Kraft für die Beine (Kniebeuge, Unterarmstütz)")));
    let antwort = format!(
        "Gern!\n```json\n{{\"sportpult_zettel\":1,\"einheiten\":[{{\"nr\":{a},\"empfinden\":\"super\",\"notiz\":\" gut \",\"uebungen\":[{{\"name\":\"Kniebeuge\",\"saetze\":3,\"wiederholungen\":8,\"gewicht_kg\":42.5,\"notiz\":\"tief\"}},{{\"name\":\"Unterarmstütz\",\"saetze\":2,\"sekunden\":30}}]}},{{\"nr\":{b}}},{{\"nr\":999}}]}}\n```"
    );
    let (f, fehler) = zettel::lesen(&conn, &antwort, d("2026-06-12")).unwrap();
    assert_eq!((f.len(), fehler.len()), (1, 2));
    assert_eq!((f[0].blatt.dauer_min, f[0].blatt.empfinden.as_deref()), (Some(50.0), None));
    assert_eq!(f[0].blatt.notizen(false), "gut\nKniebeuge: tief");
    assert_eq!(f[0].blatt.notizen(true), "gut\nKniebeuge: 3 × 8, 42,5 kg, tief\nUnterarmstütz: 2 × 30 Sekunden");
    assert!(zettel::lesen(&conn, "{\"sportpult_plan\": 1}", d("2026-06-12")).is_err());
    assert!(zettel::lesen(&conn, "kein JSON", d("2026-06-12")).is_err());
}
