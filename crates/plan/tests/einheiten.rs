//! Plan in Einheiten: Format, Kalender, Feedback. Alle Werte sind erfunden.

use chrono::NaiveDate;
use sportpult_core::{db, rusqlite::Connection};
use sportpult_plan::feedback::{self, Art};
use sportpult_plan::kalender::{self, Eintrag};
use sportpult_plan::{ablauf, auftrag, fassungen, profil, pruefen, struktur, Trainingsprofil};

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
    conn
}

fn einheit(datum: &str, sport: &str, titel: &str, min: u32) -> String {
    format!(r#"{{"datum":"{datum}","sportart":"{sport}","titel":"{titel}","dauer_min":{min},"intensitaet":"locker","warum":"Test"}}"#)
}

fn plan(extra: &str, einheiten: &[String]) -> String {
    format!("Gern, hier ist dein Plan:\n```json\n{{\"sportpult_plan\": 1, {extra} \"einheiten\": [{}]}}\n```\nViel Erfolg!", einheiten.join(",\n"))
}

fn tage(conn: &Connection) -> Vec<(String, String)> {
    let (g, _) = kalender::zeitraum(conn, d("2026-06-01"), d("2026-12-31")).unwrap();
    g.into_iter().map(|e| (e.datum.to_string(), e.titel)).collect()
}

fn lauf(conn: &Connection, tag: &str, min: f64, km: f64) -> i64 {
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master, distance_m) VALUES (?1, ?2, 'running', 'concept2', ?3)",
        (format!("{tag}T10:00:00Z"), min * 60.0, km * 1000.0),
    )
    .unwrap();
    conn.last_insert_rowid()
}

#[test]
fn format_wird_mit_aufbau_und_uebungen_gelesen() {
    let t = r#"Klar! {"hinweis": "davor"}
{ "sportpult_plan": 1, "kurzfassung": "Kurz.
 Zweite Zeile.", "phasen": [{"name":"Grundlage","von":"2026-06-15","bis":"2026-08-02","schwerpunkt":"Ruhig"}],
 "einheiten": [
  {"datum":"2026-06-16","sportart":"Laufen","titel":"Intervalle {kurz}","zweck":"Tempo","intensitaet":"hart",
   "aufbau":[{"teil":"Einlaufen","dauer_min":"10 min"},{"teil":"Schnell","mal":5,"dauer_min":3,"pause_min":2},{"teil":"Auslaufen","dauer_min":10}]},
  {"datum":"17.06.2026","sportart":"Krafttraining","titel":"Kraft A","dauer_min":50,"uebungen":[{"name":"Kniebeuge","saetze":3,"wiederholungen":8,"reserve":0},]},
  {"datum":"2026-06-18","sportart":"Ruhetag"},
 ],}
Bis dann"#;
    let g = struktur::lesen(t, heute(), false).unwrap();
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
    let e = &g.plan.einheiten;
    assert_eq!(e.len(), 2);
    assert_eq!((e[0].dauer_min, e[0].aufbau[1].mal, e[0].intensitaet.as_str()), (Some(45.0), Some(5), "hart"));
    assert_eq!((e[1].uebungen[0].reserve, e[1].uebungen[0].wiederholungen.as_str(), e[1].datum), (Some(0.0), "8", d("2026-06-17")));
    assert_eq!(g.plan.kurzfassung, "Kurz. Zweite Zeile.");
    let text = struktur::als_text(&g.plan);
    for teil in ["Woche ab 15.06.2026", "Schnell: 5 mal 3 min, dazwischen 2 min Pause", "Kniebeuge, 3 Sätze, 8 Wiederholungen", "Grundlage"] {
        assert!(text.contains(teil), "fehlt: {teil}\n{text}");
    }
}

#[test]
fn unlesbares_wird_verstaendlich_benannt_und_nichts_gespeichert() {
    let conn = leer();
    let voll = plan("", &[einheit("2026-06-16", "Laufen", "Gut", 40), r#"{"sportart":"Laufen","titel":"Ohne Tag","dauer_min":30}"#.into(), r#"{"datum":"2026-06-18","sportart":"Yoga","titel":"Ohne Dauer"}"#.into()]);
    let e = ablauf::antwort(&conn, &voll, "eingefuegt", false, heute()).unwrap();
    assert!(!e.gespeichert && e.einheiten == 1);
    assert_eq!(e.fehler, ["Einheit 2 („Ohne Tag“): Das Datum fehlt.", "Einheit 3 („Ohne Dauer“): Es fehlt, wie lange oder wie weit sie geht."]);
    assert!(e.korrektur.unwrap().contains("Ohne Tag"));
    assert!(tage(&conn).is_empty() && fassungen::aktuelle(&conn).unwrap().is_none());
    // Auf Wunsch gilt der lesbare Teil.
    assert!(ablauf::antwort(&conn, &voll, "eingefuegt", true, heute()).unwrap().gespeichert);
    assert_eq!(tage(&conn).len(), 1);

    let grund = |t: &str| ablauf::antwort(&conn, t, "eingefuegt", false, heute()).unwrap().fehler.remove(0);
    assert!(grund(&voll[..voll.len() / 2]).contains("Ende der Antwort fehlt"));
    assert!(grund("Ich habe den Plan als Datei angelegt.").contains("fehlt der Teil für den Kalender"));
    assert!(grund(&plan("", &[einheit("2026-01-05", "Laufen", "Alt", 30)])).contains("Vergangenheit"));
    assert!(grund("  ").contains("leer"));
}

#[test]
fn feedback_landet_im_auftrag_und_dann_bei_der_fassung() {
    let conn = leer();
    assert!(auftrag::bauen(&conn, heute(), Art::Anpassen).is_err(), "ohne Plan nichts anzupassen");
    ablauf::beginnen(&conn, heute(), Art::Neu).unwrap();
    let erster = plan("", &[einheit("2026-06-16", "Laufen", "Dienstagslauf", 60), einheit("2026-06-18", "Yoga", "Yoga", 30), einheit("2026-06-20", "Laufen", "Lang", 90)]);
    ablauf::antwort(&conn, &erster, "eingefuegt", false, heute()).unwrap();
    assert!(feedback::offen(&conn).unwrap().is_none(), "Auftrag erledigt");
    assert!(auftrag::bauen(&conn, heute(), Art::Anpassen).is_err(), "ohne Feedback nichts anzupassen");

    feedback::speichern(&conn, "Dienstag geht nie", None).unwrap();
    let a = ablauf::beginnen(&conn, heute(), Art::Anpassen).unwrap();
    for teil in ["1. vom ", "Dienstag geht nie", "Dienstagslauf", "Passe den Plan"] {
        assert!(a.text.contains(teil), "fehlt: {teil}\n{}", a.text);
    }
    assert_eq!(feedback::offen(&conn).unwrap().unwrap().feedback.len(), 1);
    // Nach dem Kopieren geschrieben: gehoert nicht zu dieser Antwort.
    feedback::speichern(&conn, "Mehr Rudern", None).unwrap();

    let zweiter = plan(
        r#""feedback":[{"nr":1,"antwort":"Der Dienstag ist frei."}],"#,
        &[einheit("2026-06-17", "Laufen", "Dienstagslauf", 60), einheit("2026-06-18", "Yoga", "Yoga", 45), einheit("2026-06-19", "Rudern", "Rudern", 30)],
    );
    ablauf::antwort(&conn, &zweiter, "eingefuegt", false, heute()).unwrap();
    let alle = feedback::alle(&conn).unwrap();
    let fertig = alle.iter().find(|f| f.text == "Dienstag geht nie").unwrap();
    assert!(fertig.plan_id.is_some() && fertig.antwort.as_deref() == Some("Der Dienstag ist frei."));
    assert_eq!(feedback::neue(&conn, heute()).unwrap()[0].text, "Mehr Rudern");

    let s = ablauf::stand(&conn, heute()).unwrap();
    let arten: Vec<_> = s["plan"]["aenderungen"].as_array().unwrap().iter().map(|a| (a["art"].as_str().unwrap().to_string(), a["text"].as_str().unwrap().to_string())).collect();
    let soll = [("verschoben", "vorher am Di 16.06."), ("geaendert", "45 min statt 30 min"), ("neu", "30 min"), ("entfallen", "")];
    assert_eq!(arten, soll.map(|(a, b)| (a.to_string(), b.to_string())));

    // Gilt fuer weitere Fassungen, bis der Nutzer es beendet.
    assert!(auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("Dienstag geht nie"));
    feedback::entfernen(&conn, fertig.id).unwrap();
    assert!(!auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("Dienstag geht nie"));
}

#[test]
fn feedback_fuer_eine_woche_aendert_nur_diese_woche() {
    let conn = leer();
    ablauf::antwort(&conn, &plan("", &[einheit("2026-06-11", "Laufen", "Diese", 40), einheit("2026-06-16", "Laufen", "Naechste", 40)]), "claude", false, heute()).unwrap();
    kalender::speichern(&conn, &Eintrag { datum: d("2026-06-12"), sport: "yoga".into(), titel: "Eigenes".into(), herkunft: "hand".into(), ..Default::default() }).unwrap();
    feedback::speichern(&conn, "Krank", Some(heute())).unwrap();
    let a = ablauf::beginnen(&conn, heute(), Art::Anpassen).unwrap();
    assert!(a.text.contains("Ändere nur die Woche ab 2026-06-08") && a.text.contains("Eigenes"));
    // Auch wenn die KI mehr schickt, bleibt die naechste Woche stehen.
    ablauf::antwort(&conn, &plan("", &[einheit("2026-06-13", "Yoga", "Sanft", 20), einheit("2026-06-16", "Laufen", "Ueberschritten", 99)]), "claude", false, heute()).unwrap();
    assert_eq!(tage(&conn).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Eigenes", "Sanft", "Naechste"]);
    // Eine ganze Woche darf ausfallen.
    feedback::speichern(&conn, "Doch ganz Pause", Some(heute())).unwrap();
    ablauf::beginnen(&conn, heute(), Art::Anpassen).unwrap();
    assert!(ablauf::antwort(&conn, &plan("", &[]), "claude", false, heute()).unwrap().gespeichert);
    assert_eq!(tage(&conn).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Eigenes", "Naechste"]);
    // Naechste Woche ist die Ausnahme vorbei.
    assert!(!auftrag::bauen(&conn, d("2026-06-17"), Art::Neu).unwrap().text.contains("Krank"));
}

#[test]
fn erledigt_wird_zugeordnet_auch_einen_tag_daneben() {
    let conn = leer();
    let neu = |tag: &str, min: f64| kalender::speichern(&conn, &Eintrag { datum: d(tag), sport: "running".into(), titel: tag.into(), dauer_s: Some(min * 60.0), ..Default::default() }).unwrap();
    let mo = neu("2026-06-08", 40.0);
    let mi = neu("2026-06-10", 90.0);
    let a = lauf(&conn, "2026-06-08", 42.0, 6.0);
    let b = lauf(&conn, "2026-06-09", 85.0, 13.0);
    let woche = || kalender::zeitraum(&conn, d("2026-06-08"), d("2026-06-14")).unwrap();
    let paar = |id: i64| woche().0.into_iter().find(|g| g.id == Some(id)).unwrap();
    assert_eq!((paar(mo).activity_id, paar(mi).activity_id), (Some(a), Some(b)));
    // Derselbe Tag geht vor, und der Nutzer hat das letzte Wort.
    let c = lauf(&conn, "2026-06-10", 30.0, 4.0);
    assert_eq!(paar(mi).activity_id, Some(c));
    kalender::zuordnen(&conn, mi, Some(b), false).unwrap();
    assert_eq!(paar(mi).activity_id, Some(b));
    kalender::zuordnen(&conn, mi, None, false).unwrap();
    assert_eq!((paar(mi).activity_id, paar(mi).status.as_str()), (None, "planned"));
    kalender::zuordnen(&conn, mi, None, true).unwrap();
    assert_eq!(paar(mi).activity_id, Some(c));
    // Ein neuer Plan traegt Erledigtes nicht doppelt ein.
    conn.execute("UPDATE planned_workouts SET herkunft = 'plan'", []).unwrap();
    ablauf::antwort(&conn, &plan("", &[einheit("2026-06-10", "Laufen", "Doppelt", 30), einheit("2026-06-12", "Laufen", "Freitag", 30)]), "claude", false, heute()).unwrap();
    assert_eq!(tage(&conn).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["2026-06-08", "2026-06-10", "Freitag"]);
    assert!(auftrag::bauen(&conn, heute(), Art::Weiter).unwrap().text.contains("gemacht, 42 min, 6 km"));
}

#[test]
fn verschieben_merkt_sich_den_alten_tag() {
    let conn = leer();
    ablauf::antwort(&conn, &plan("", &[einheit("2026-06-16", "Laufen", "Lauf", 40)]), "claude", false, heute()).unwrap();
    let eintrag = || kalender::zeitraum(&conn, d("2026-06-01"), d("2026-06-30")).unwrap().0.remove(0);
    let id = eintrag().id.unwrap();
    kalender::verschieben(&conn, id, d("2026-06-18")).unwrap();
    assert_eq!((eintrag().datum, eintrag().plan_datum), (d("2026-06-18"), Some(d("2026-06-16"))));
    assert!(auftrag::bauen(&conn, heute(), Art::Weiter).unwrap().text.contains("vom Nutzer verschoben, vorher 2026-06-16"));
    kalender::verschieben(&conn, id, d("2026-06-16")).unwrap();
    assert_eq!(eintrag().plan_datum, None);
    kalender::ausfallen(&conn, id, true).unwrap();
    assert_eq!(eintrag().status, "skipped");
    assert!(kalender::verschieben(&conn, 999, heute()).is_err());
}

#[test]
fn textplan_bleibt_und_laesst_sich_umwandeln() {
    let conn = leer();
    let text = "Kurzfassung\nTestplan\nWoche 1 ab 15.06.2026\nDienstag: Laufen, 40 min locker\nDonnerstag: Krafttraining, 50 min";
    fassungen::speichern(&conn, text, "eingefuegt", None).unwrap();
    let s = ablauf::stand(&conn, heute()).unwrap();
    assert_eq!((s["plan"]["in_einheiten"].as_bool(), s["aus_text"].as_u64()), (Some(false), Some(2)));
    let a = ablauf::beginnen(&conn, heute(), Art::Umwandeln).unwrap();
    assert!(a.text.contains("Dienstag: Laufen, 40 min locker") && a.regeln.contains("Ändere ihn inhaltlich nicht"));
    ablauf::antwort(&conn, &plan("", &[einheit("2026-06-16", "Laufen", "Lauf", 40)]), "eingefuegt", false, heute()).unwrap();
    let alle = fassungen::alle(&conn).unwrap();
    assert_eq!((alle.len(), alle[1].content.as_str()), (2, text));
    // Zurueck zum Text: seine Zeilen kommen direkt in den Kalender.
    assert_eq!(ablauf::wiederverwenden(&conn, alle[1].id, heute()).unwrap().einheiten, 2);
    assert_eq!(tage(&conn).len(), 2);
}

#[test]
fn pruefung_nennt_rahmen_harte_tage_und_spruenge() {
    let e = |tag: &str, min: f64, km: f64, stufe: &str| {
        Eintrag::from(&struktur::Einheit { datum: d(tag), sport: "running".into(), titel: "x".into(), dauer_min: Some(min), strecke_km: Some(km), intensitaet: stufe.into(), ..Default::default() })
    };
    let p = Trainingsprofil { stunden_bis: Some(3.0), einheiten: Some(3), ..Default::default() };
    let gut = [e("2026-06-16", 40.0, 6.0, "locker"), e("2026-06-18", 40.0, 6.0, "hart"), e("2026-06-20", 60.0, 6.5, "locker")];
    let h = pruefen::pruefen(&gut, &[], &p);
    assert!(h.len() == 3 && h.iter().all(|h| h.ton == "gut"), "{h:?}");
    let schlecht = [e("2026-06-16", 90.0, 6.0, "hart"), e("2026-06-17", 90.0, 6.0, "hart"), e("2026-06-19", 60.0, 9.0, "locker"), e("2026-06-20", 60.0, 6.0, "locker")];
    let t: Vec<_> = pruefen::pruefen(&schlecht, &[], &p).into_iter().filter(|h| h.ton == "achtung").map(|h| h.text).collect();
    assert_eq!(t.len(), 4, "{t:?}");
    assert!(t[0].contains("5:00 Stunden") && t[1].contains("4 Einheiten") && t[2].contains("harte Tage") && t[3].contains("9 km"));
}

#[test]
fn antwort_der_ki_gilt_auch_als_eigener_plan() {
    let conn = leer();
    let text = plan("", &[einheit("2026-06-16", "Laufen", "Lauf", 40)]);
    // So gespeichert hat es Sportpult bis 0.6.0: nur Text, der Plan blieb unerledigt.
    let id = fassungen::speichern(&conn, &text, "eingefuegt", None).unwrap();
    let s = ablauf::stand(&conn, heute()).unwrap();
    assert_eq!((s["ist_antwort"].as_bool(), s["plan"]["in_einheiten"].as_bool()), (Some(true), Some(false)));
    assert_eq!(ablauf::wiederverwenden(&conn, id, heute()).unwrap().einheiten, 1);
    ablauf::vorschlag_annehmen(&conn, heute()).unwrap();
    let s = ablauf::stand(&conn, heute()).unwrap();
    assert_eq!((s["ist_antwort"].as_bool(), s["plan"]["in_einheiten"].as_bool()), (Some(false), Some(true)));

    let conn = leer();
    ablauf::beginnen(&conn, heute(), Art::Neu).unwrap();
    let r = ablauf::eigener(&conn, &text, heute()).unwrap();
    // Auch diese Antwort liegt erst als Vorschlag da.
    assert!(r.vorschlag && !r.gespeichert && r.einheiten == 1);
    assert!(ablauf::vorschlag_annehmen(&conn, heute()).unwrap().gespeichert);
    assert!(feedback::offen(&conn).unwrap().is_none());
    assert!(!ablauf::eigener(&conn, &text[..text.len() - 30], heute()).unwrap().gespeichert);
}

fn aktivitaet(conn: &Connection, sport: &str, tag: &str, min: f64) -> i64 {
    conn.execute("INSERT INTO activity (start_time, duration_s, sport_type, source_master) VALUES (?1, ?2, ?3, 'garmin')", (format!("{tag}T10:00:00Z"), min * 60.0, sport)).unwrap();
    conn.last_insert_rowid()
}

fn planen(conn: &Connection, tag: &str, sport: &str, titel: &str, min: f64) -> i64 {
    kalender::speichern(conn, &Eintrag { datum: d(tag), sport: sport.into(), titel: titel.into(), dauer_s: Some(min * 60.0), herkunft: "plan".into(), ..Default::default() }).unwrap()
}

#[test]
fn eigenes_training_ersetzt_was_ungefaehr_passt() {
    let conn = leer();
    // Montag, 08.06.2026
    let lauf = planen(&conn, "2026-06-09", "running", "Lauf", 45.0);
    let lang = planen(&conn, "2026-06-13", "running", "Langer Lauf", 90.0);
    let kraft = planen(&conn, "2026-06-12", "strength", "Kraft A und Rudern", 45.0);
    let rudern = aktivitaet(&conn, "rowing", "2026-06-09", 40.0);
    let woche = |heute: &str| kalender::zeitraum_am(&conn, d("2026-06-08"), d("2026-06-14"), d(heute)).unwrap();
    let paar = |heute: &str, id: i64| woche(heute).0.into_iter().find(|g| g.id == Some(id)).unwrap();
    assert_eq!((paar("2026-06-09", lauf).activity_id, paar("2026-06-09", lauf).ersatz), (Some(rudern), true));
    // Ein echter Lauf geht vor, das Rudern ist dann eigenes Training.
    let l = aktivitaet(&conn, "running", "2026-06-10", 40.0);
    assert_eq!((paar("2026-06-10", lauf).activity_id, paar("2026-06-10", lauf).ersatz), (Some(l), false));
    assert!(!woche("2026-06-10").1[0].geplant);
    // Kraft ersetzt keine Ausdauer, und Kommendes bleibt offen.
    assert_eq!((paar("2026-06-10", lang).status.as_str(), paar("2026-06-10", kraft).status.as_str()), ("planned", "planned"));
    // Zwei Aufzeichnungen fuer eine Einheit
    aktivitaet(&conn, "strength", "2026-06-12", 30.0);
    aktivitaet(&conn, "rowing", "2026-06-12", 15.0);
    let teile: Vec<_> = woche("2026-06-12").1.into_iter().filter_map(|e| e.teil_von).collect();
    assert_eq!(teile, ["Kraft A und Rudern"]);
    let a = auftrag::bauen(&conn, d("2026-06-14"), Art::Neu).unwrap().text;
    assert!(a.contains("ZUSÄTZLICH GEMACHT") && a.contains("Dienstag, 2026-06-09: Rudern"), "{a}");
}

#[test]
fn offenes_wird_hoechstens_einmal_nachgeholt() {
    let conn = leer();
    let a = planen(&conn, "2026-06-08", "strength", "Krafttraining", 45.0);
    let b = planen(&conn, "2026-06-09", "running", "Lauf", 40.0);
    planen(&conn, "2026-06-11", "running", "Lauf", 40.0);
    planen(&conn, "2026-06-13", "running", "Langer Lauf", 90.0);
    let stand = || sportpult_plan::woche::stand(&conn, heute()).unwrap();
    // Mittwoch, 10.06.: Kraft fehlt ganz, ein Lauf kommt noch.
    let s = stand();
    assert_eq!(s.offen.iter().map(|o| (o.id, o.auf)).collect::<Vec<_>>(), [(a, Some(d("2026-06-10"))), (b, None)]);
    assert!(!s.abweichend, "zwei Einheiten sind noch kein Muster");
    // Eigenes Training zaehlt dafuer.
    aktivitaet(&conn, "yoga", "2026-06-09", 40.0);
    assert!(stand().offen.iter().all(|o| o.id != a || o.auf.is_none()));
    // Ohne feste Tage gibt es nichts Verpasstes, und jeder Tag zaehlt.
    profil::speichern(&conn, &Trainingsprofil { freie_tage: true, ..Default::default() }).unwrap();
    assert!(stand().offen.is_empty());
    let l = aktivitaet(&conn, "running", "2026-06-10", 85.0);
    let (g, _) = kalender::zeitraum_am(&conn, d("2026-06-08"), d("2026-06-14"), heute()).unwrap();
    assert_eq!(g.iter().filter(|g| g.activity_id == Some(l)).map(|g| g.titel.as_str()).collect::<Vec<_>>(), ["Langer Lauf"]);
    assert!(auftrag::bauen(&conn, heute(), Art::Neu).unwrap().text.contains("- Tage: frei."));
}

#[test]
fn textplan_wird_ohne_ki_verstaendlich() {
    let conn = leer();
    let text = "Weg zum Ziel\n- Grundlage, 01.06.2026 bis 31.07.2026: Ausdauer aufbauen.\n- Aufbau, 01.08.2026 bis 30.09.2026: Längere Läufe.\n\nKrafteinheiten im Detail\nKraft A\n- Kniebeuge: 3 x 8\n- Plank: 3 x 40 Sekunden\nKraft B\n- Bankdrücken: 3 x 12\n- Klimmzüge: 3 x 6\n\nKALENDER\n2026-06-12 | Krafttraining | 45 | Kraft A\n2026-06-13 | Laufen | 40 | Lauf, ganz ruhig\n2026-06-14 | Krafttraining | 30 | Kraft B";
    ablauf::eigener(&conn, text, heute()).unwrap();
    let (g, _) = kalender::zeitraum(&conn, d("2026-06-08"), d("2026-06-14")).unwrap();
    assert_eq!(g.iter().map(|g| (g.titel.as_str(), g.kurz.as_str())).collect::<Vec<_>>(), [("Krafttraining: Beine und Rumpf", "Kniebeuge und Plank"), ("Lauf", "ganz ruhig"), ("Krafttraining: Oberkörper", "Bankdrücken und Klimmzüge")]);
    assert_eq!((g[0].plan_titel.as_deref(), g[0].einheit.as_ref().unwrap().uebungen.len()), (Some("Kraft A"), 2));
    // Gespeichert bleibt der Plan, wie er war.
    assert_eq!(conn.query_row("SELECT title FROM planned_workouts ORDER BY id LIMIT 1", [], |r| r.get::<_, String>(0)).unwrap(), "Kraft A");
    let s = ablauf::stand(&conn, heute()).unwrap();
    assert_eq!((s["abschnitte"][0]["name"].as_str(), s["abschnitte"][0]["kraft"].as_str(), s["abschnitte"][1]["kraft"].as_str()), (Some("Grundlage"), Some("Je Übung 3 Sätze mit 6 bis 12 Wiederholungen."), Some("")));
}
