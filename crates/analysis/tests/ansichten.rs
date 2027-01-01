//! Aktivitaetsseite und Bereich "Analyse". Alle Daten sind erfunden.

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use sportpult_analysis::eigen::{self, Eigen};
use sportpult_analysis::ziele::{self, ZielEingabe};
use sportpult_analysis::{dateien, einzel, renntag, zonen, zustand};
use sportpult_core::rusqlite::{params, Connection};
use sportpult_core::{db, rusqlite};
use sportpult_verlauf::{Punkt, Verlauf};

fn jetzt() -> DateTime<Utc> {
    "2026-06-28T18:00:00Z".parse().unwrap()
}

fn iso(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Gleichmaessiger Lauf nach Osten, 5 m Hoehe je km.
fn verlauf(km: f64, s_km: f64, puls: f64) -> Verlauf {
    let n = (km * s_km) as usize;
    let v = 1000.0 / s_km;
    let punkte = (0..=n)
        .map(|t| {
            let m = t as f64 * v;
            Punkt { t: t as f64, m: Some(m), lat: Some(48.0), lon: Some(13.0 + m / 74_500.0), hoehe: Some(300.0 + m * 0.005), puls: Some(puls), ..Default::default() }
        })
        .collect();
    Verlauf { punkte, runden: vec![] }
}

fn lauf(conn: &Connection, id: i64, start: DateTime<Utc>, km: f64, s_km: f64, puls: f64) {
    conn.execute(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master, distance_m, avg_heart_rate, max_heart_rate, elevation_gain_m)
         VALUES (?1, ?2, ?3, 'running', 'running', 'garmin', ?4, ?5, ?5 + 10, 20)",
        params![id, iso(start), km * s_km, km * 1000.0, puls],
    )
    .unwrap();
    conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'garmin', ?1)", [id]).unwrap();
    conn.execute("INSERT INTO original_file (source, external_id, path) VALUES ('garmin', ?1, 'x.zip')", [id]).unwrap();
    let o = dateien::offene(conn, 1).unwrap().remove(0);
    dateien::speichern(conn, &o, &Ok(dateien::auswerten(&verlauf(km, s_km, puls), true))).unwrap();
}

fn hfmax(conn: &Connection, wert: u32) {
    conn.execute("INSERT INTO app_meta (key, value) VALUES ('training_profile', ?1)", [json!({"hfmax": wert}).to_string()]).unwrap();
}

/// 18 Wochen mit drei Laeufen; in den letzten sechs Wochen 5 % schneller bei
/// gleichem Puls.
fn halbes_jahr(conn: &Connection) {
    let mut id = 0;
    for w in 0..18 {
        for (d, km) in [(1, 8.0), (3, 6.0), (5, 12.0)] {
            id += 1;
            let tempo = if w < 6 { 342.0 } else { 360.0 };
            lauf(conn, id, jetzt() - Duration::days(w * 7 + d), km, tempo, 140.0);
        }
    }
}

fn ziel(conn: &Connection, zeit: f64) -> i64 {
    ziele::save(
        conn,
        &ZielEingabe {
            kind: "event".into(),
            title: "Stadtmarathon".into(),
            sport_type: Some("running".into()),
            target_date: Some("2026-10-18".into()),
            target_time_s: Some(zeit),
            distance_m: Some(42195.0),
            ..Default::default()
        },
    )
    .unwrap()
}

fn aussage<'a>(v: &'a Value, thema: &str) -> &'a Value {
    v["aussagen"].as_array().unwrap().iter().find(|a| a["thema"] == thema).unwrap_or_else(|| panic!("{thema} fehlt: {}", v["aussagen"]))
}

#[test]
fn analyse_mit_genug_daten() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    halbes_jahr(&conn);
    ziel(&conn, 14400.0);
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    let a = aussage(&v, "Ausdauer");
    assert_eq!(a["ton"], "gut", "{a}");
    assert_eq!(v["ausdauer"]["puls"], 145.0);
    // 140 von 190 sind 74 %: alles in Zone 2, also locker
    let z = aussage(&v, "Locker und hart");
    assert!(z["text"].as_str().unwrap().contains("100 %"), "{z}");
    let b = aussage(&v, "Belastung");
    assert!(b["text"].as_str().unwrap().contains("etwa so viel wie"), "{b}");
    // 10 km in 57:00 auf Marathon: 3420 x 4,2195^1,07 = 15.961 s
    let p = &v["ziel"]["prognose"];
    assert!((p["rechnerisch_s"].as_f64().unwrap() - 15961.0).abs() < 15.0, "{p}");
    let text = aussage(&v, "Ziel")["text"].as_str().unwrap().to_string();
    assert!(text.contains("oft 10 bis 20 Minuten zu schnell") && text.contains("Bis zu deiner Zielzeit von 4:00:00 fehlen"), "{text}");
    assert!(v["entwicklung"]["monate"].as_array().unwrap().len() == 24);
    // Die laufende Woche zaehlt als volle sieben Tage, egal welcher Wochentag heute ist.
    let bloecke = v["belastung"]["bloecke"].as_array().unwrap();
    assert_eq!((bloecke.len(), &bloecke[15]["bis"], &bloecke[15]["punkte"]), (16, &json!("2026-06-28"), &v["belastung"]["sieben_tage"]));
    let tage = v["tage"].as_array().unwrap();
    assert_eq!((tage.len(), tage[13]["datum"].as_str()), (14, Some("2026-06-28")));
    assert_eq!(tage.iter().filter(|t| !t["einheiten"].as_array().unwrap().is_empty()).count(), 6);
    assert!((v["belastung"]["stunden_sieben"].as_f64().unwrap() - 26.0 * 342.0 / 3600.0).abs() < 0.01, "{}", v["belastung"]);
}

#[test]
fn analyse_ohne_daten_behauptet_nichts() {
    let conn = db::open_in_memory().unwrap();
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert!(v["aussagen"].as_array().unwrap().iter().all(|a| a["ton"] == "neutral"), "{}", v["aussagen"]);
    assert!(v["ausdauer"].is_null());
    assert!(v["verteilung"]["zonen"].is_null());
    lauf(&conn, 1, jetzt() - Duration::days(1), 10.0, 330.0, 150.0);
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert!(aussage(&v, "Belastung")["text"].as_str().unwrap().contains("fehlen noch"));
}

/// Wie weit es bis zu einer Aussage noch ist, zeigt die Analyse als Zaehler.
#[test]
fn analyse_zaehlt_was_noch_fehlt() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    lauf(&conn, 1, jetzt() - Duration::days(2), 6.0, 360.0, 140.0);
    lauf(&conn, 2, jetzt() - Duration::days(60), 6.0, 360.0, 140.0);
    conn.execute_batch("INSERT INTO exercise (id, canonical_name) VALUES (901, 'Testübung')").unwrap();
    for (id, tag) in [(11, 3), (12, 5), (13, 70)] {
        conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master) VALUES (?1, ?2, 3000, 'strength', 'strength', 'garmin')", params![id, iso(jetzt() - Duration::days(tag))]).unwrap();
        conn.execute("INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, performed_at, source) VALUES (?1, 901, 1, 5, 60, '2026-06-01T10:00:00Z', 'garmin')", [id]).unwrap();
    }
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert_eq!((&v["ausdauer"]["laeufe_neu"], &v["ausdauer"]["laeufe_alt"]), (&json!(1), &json!(1)));
    assert!(v["verteilung"]["zonen"].is_null());
    assert!((v["verteilung"]["gemessen_s"].as_f64().unwrap() - 2160.0).abs() < 2.0, "{}", v["verteilung"]);
    assert_eq!(v["verteilung"]["noetig_s"], 10800.0);
    assert_eq!((&v["kraft"]["tage_neu"], &v["kraft"]["tage_alt"]), (&json!(2), &json!(1)));
}

#[test]
fn zieltitel_mit_punkt_bleibt_ein_satz() {
    let conn = db::open_in_memory().unwrap();
    ziele::save(
        &conn,
        &ZielEingabe { kind: "event".into(), title: "Stadtlauf schaffen.".into(), sport_type: Some("running".into()), target_date: Some("2026-10-18".into()), distance_m: Some(42195.0), ..Default::default() },
    )
    .unwrap();
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    let text = aussage(&v, "Ziel")["text"].as_str().unwrap().to_string();
    assert!(text.starts_with("Bis zu deinem Ziel „Stadtlauf schaffen“ sind es noch 16 Wochen."), "{text}");
}

/// Alte Bestzeiten duerfen die Prognose nicht schoenen.
#[test]
fn prognose_nutzt_nur_die_aktuelle_form() {
    let conn = db::open_in_memory().unwrap();
    lauf(&conn, 1, jetzt() - Duration::days(3000), 10.0, 240.0, 170.0);
    let p = |c: &Connection| sportpult_analysis::prognose::berechnen(c, 42195.0, jetzt()).unwrap();
    assert!(p(&conn).is_none());
    lauf(&conn, 2, jetzt() - Duration::days(20), 10.0, 360.0, 150.0);
    assert_eq!(p(&conn).unwrap().activity_id, 2);
}

#[test]
fn aktivitaetsseite_eines_laufs() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    halbes_jahr(&conn);
    let v = einzel::ansicht(&conn, 1, Some(&verlauf(8.0, 342.0, 140.0)), jetzt()).unwrap().unwrap();
    assert_eq!(v["art"], "Laufen");
    assert_eq!(v["abschnitte"].as_array().unwrap().len(), 8);
    assert_eq!(v["bestzeiten"].as_array().unwrap().len(), 2, "1 km und 5 km: {}", v["bestzeiten"]);
    assert!(v["verlauf"].as_array().unwrap().len() > 300);
    assert_eq!(v["zonen"]["sekunden"][1].as_f64().unwrap().round(), 2736.0);
    // Gleiche Strecke, gleiche Laenge in den Wochen davor
    assert_eq!(v["aehnliche"]["art"], "strecke");
    assert!(v["bewertung"]["gut"].as_array().unwrap().iter().any(|p| p["text"].as_str().unwrap().contains("Bei gleichem Puls")), "{}", v["bewertung"]);
    assert!(einzel::ansicht(&conn, 999, None, jetzt()).unwrap().is_none());

    // Passt die Datei nicht zur Strecke (in Garmin gekuerzt), gibt es keine Zwischenzeiten.
    let v = einzel::ansicht(&conn, 1, Some(&verlauf(9.0, 342.0, 140.0)), jetzt()).unwrap().unwrap();
    assert!(v["abschnitte"].is_null());
}

#[test]
fn pulszonen_aus_garmin_ohne_eigene_angabe() {
    let conn = db::open_in_memory().unwrap();
    halbes_jahr(&conn);
    let zonen = json!([{"sport": "DEFAULT", "max": 185.0, "ab": [90.0, 110.0, 130.0, 150.0, 170.0]}, {"sport": "RUNNING", "max": 190.0, "ab": [95.0, 114.0, 133.0, 152.0, 171.0]}]);
    conn.execute("INSERT INTO app_meta (key, value) VALUES ('garmin_pulszonen', ?1)", [zonen.to_string()]).unwrap();
    let seite = |c: &Connection| einzel::ansicht(c, 1, Some(&verlauf(8.0, 342.0, 140.0)), jetzt()).unwrap().unwrap()["zonen"].clone();
    let z = seite(&conn);
    assert_eq!((&z["hfmax"]["herkunft"], &z["hfmax"]["wert"]), (&json!("garmin"), &json!(185.0)));
    assert_eq!((&z["ab"][2], &z["namen"][2]), (&json!(133.0), &json!("Zone 3")), "Laufen hat eigene Grenzen");
    assert_eq!(z["sekunden"][2].as_f64().unwrap().round(), 2736.0);
    // 140 von 185 sind 76 %: Zone 3 in Garmin, trotzdem locker
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert_eq!((&v["verteilung"]["locker"], &v["verteilung"]["namen"][0]), (&json!(1.0), &json!("Zone 1")));
    assert!(v["verteilung"]["zonen"][2].as_f64().unwrap() > 10800.0);
    // Die eigene Angabe geht vor.
    hfmax(&conn, 200);
    let z = seite(&conn);
    assert_eq!((&z["hfmax"]["herkunft"], &z["ab"][1]), (&json!("eigen"), &json!(144.0)));
}

#[test]
fn rudern_mit_intervallen_und_tipps() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    let roh = json!({"distance": 2000, "workout_type": "FixedDistanceInterval", "workout": {"intervals": [
        {"time": 2400, "distance": 1000, "stroke_rate": 24, "rest_time": 600, "heart_rate": {"average": 150}},
        {"time": 2500, "distance": 1000, "stroke_rate": 23, "heart_rate": {"average": 158}}]}});
    conn.execute_batch(
        "INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master, distance_m) VALUES (1, '2026-06-20T10:00:00Z', 490, 'rowing', 'indoor_rowing', 'concept2', 2000);
         INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (1, 'concept2', '1');
         INSERT INTO erg_detail (activity_id, source, external_id, split_500m_s, stroke_rate_avg, drag_factor) VALUES (1, 'concept2', '1', 122.5, 24, 128);",
    )
    .unwrap();
    conn.execute("INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('concept2', '1', 'h', ?1)", [roh.to_string()]).unwrap();
    // Schlagdaten: im zweiten Intervall beginnt die Uhr neu
    let start: DateTime<Utc> = "2026-06-20T10:00:00Z".parse().unwrap();
    let mut seq = 0;
    for teil in 0..2 {
        for i in 0..80 {
            seq += 1;
            let t = (start + Duration::seconds(i * 3)).to_rfc3339();
            for (feld, wert) in [("erg_pace_s500", 120.0 + teil as f64 * 5.0), ("erg_hr", 150.0 + teil as f64 * 20.0), ("erg_spm", 24.0)] {
                conn.execute("INSERT INTO activity_samples (activity_id, seq, ts, field, value) VALUES (1, ?1, ?2, ?3, ?4)", params![seq, t, feld, wert]).unwrap();
            }
        }
    }
    let v = einzel::ansicht(&conn, 1, None, jetzt()).unwrap().unwrap();
    assert_eq!(v["erg_stuecke"]["intervalle"], true);
    assert_eq!(v["erg_stuecke"]["stuecke"][0]["split_s"], 120.0);
    assert_eq!(v["erg_stuecke"]["stuecke"][1]["puls"], 158.0);
    let letzter = v["verlauf"].as_array().unwrap().last().unwrap().clone();
    assert!((letzter["t"].as_f64().unwrap() - 474.0).abs() < 2.0, "{letzter}");
    assert!((500.0 / letzter["tempo"].as_f64().unwrap() - 125.0).abs() < 1.0);
    // 150 von 190 = Zone 2, 170 = Zone 4
    assert!(v["zonen"]["sekunden"][1].as_f64().unwrap() > 200.0 && v["zonen"]["sekunden"][3].as_f64().unwrap() > 200.0, "{}", v["zonen"]);
    let titel: Vec<&str> = v["tipps"].as_array().unwrap().iter().map(|t| t["titel"].as_str().unwrap()).collect();
    assert_eq!(titel, ["Hebel so lassen", "Der Ablauf", "Vorschlag für die nächste Rudereinheit"]);
}

#[test]
fn rudertipps_ohne_schlagdaten_aus_teilstuecken() {
    let conn = db::open_in_memory().unwrap();
    // Vier Einheiten: die ersten drei setzen den ueblichen Drag-Faktor.
    for (id, drag) in [(1, 116.0), (2, 118.0), (3, 120.0), (4, 135.0)] {
        conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_sport, source_master, distance_m) VALUES (?1, ?2, 1420, 'rowing', 'indoor_rowing', 'concept2', 5000)", params![id, format!("2026-06-{:02}T10:00:00Z", 10 + id)]).unwrap();
        conn.execute("INSERT INTO erg_detail (activity_id, source, external_id, split_500m_s, stroke_rate_avg, drag_factor) VALUES (?1, 'concept2', ?1, 142, 24, ?2)", params![id, drag]).unwrap();
    }
    conn.execute_batch("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (4, 'concept2', '4');").unwrap();
    let splits: Vec<Value> = [2700, 2800, 2850, 2900, 2950].iter().map(|t| json!({"time": t, "distance": 1000, "stroke_rate": 24})).collect();
    conn.execute("INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('concept2', '4', 'h', ?1)", [json!({"workout": {"splits": splits}}).to_string()]).unwrap();
    let v = einzel::ansicht(&conn, 4, None, jetzt()).unwrap().unwrap();
    let t = v["tipps"].as_array().unwrap();
    assert_eq!(t[0]["titel"], "Ruhiger beginnen");
    assert_eq!(t[1]["titel"], "Widerstand war höher als sonst");
    assert!(t[1]["text"].as_str().unwrap().contains("sonst meist bei 118"), "{}", t[1]);
}

#[test]
fn eigene_angaben_und_wettkampf_mit_strecke() {
    let conn = db::open_in_memory().unwrap();
    lauf(&conn, 1, jetzt(), 10.0, 330.0, 160.0);
    let g = ziele::save(
        &conn,
        &ZielEingabe { kind: "event".into(), title: "Zehner".into(), sport_type: Some("running".into()), target_date: Some("2026-06-28".into()), target_time_s: Some(3240.0), distance_m: Some(10000.0), ..Default::default() },
    )
    .unwrap();
    let e = Eigen { gefuehl: Some(4), anstrengung: Some(8), notiz: Some("  lief gut ".into()), wettkampf: true, empfinden: Some("passend".into()), offiziell_m: Some(10000.0), offiziell_s: Some(3290.0), goal_id: Some(g) };
    eigen::speichern(&conn, 1, &e).unwrap();
    assert_eq!(eigen::laden(&conn, 1).unwrap().notiz.as_deref(), Some("lief gut"));
    assert!(eigen::speichern(&conn, 1, &Eigen { anstrengung: Some(11), ..Default::default() }).is_err());

    let gpx: String = (0..=200).map(|i| format!("<trkpt lat=\"48.0\" lon=\"{}\"><ele>{}</ele></trkpt>", 13.0 + i as f64 * 50.0 / 74_400.0, if i < 100 { 300.0 + i as f64 } else { 500.0 - i as f64 })).collect();
    let gpx = format!("<gpx><trk><trkseg>{gpx}</trkseg></trk></gpx>");
    renntag::speichern(&conn, g, "strecke.gpx", &gpx).unwrap();
    let a = renntag::ansicht(&conn, g, jetzt()).unwrap().unwrap();
    let plan = a["einteilung"].as_array().unwrap();
    assert_eq!(plan.len(), 10);
    assert!(plan[2]["s_km"].as_f64() > plan[7]["s_km"].as_f64(), "bergauf langsamer");
    let v = einzel::ansicht(&conn, 1, Some(&verlauf(10.0, 330.0, 160.0)), jetzt()).unwrap().unwrap();
    let r = v["rennen"].as_array().unwrap();
    assert_eq!(r.len(), 10);
    assert!((r.iter().map(|x| x["plan_s"].as_f64().unwrap()).sum::<f64>() - 3240.0).abs() < 1.0);
    renntag::entfernen(&conn, g).unwrap();
    assert!(renntag::ansicht(&conn, g, jetzt()).unwrap().is_none());
    assert!(renntag::speichern(&conn, g, "x", "<html/>").is_err());
}

#[test]
fn hfmax_braucht_genug_werte() -> rusqlite::Result<()> {
    let conn = db::open_in_memory().unwrap();
    for i in 0..9 {
        lauf(&conn, i + 1, jetzt() - Duration::days(i), 1.0, 330.0, 160.0 + i as f64);
    }
    assert!(zonen::einteilung(&conn, jetzt())?.is_none());
    lauf(&conn, 10, jetzt(), 1.0, 330.0, 205.0);
    // Der Ausreisser 215 zaehlt nicht, sondern der dritthoechste Wert
    assert_eq!(zonen::einteilung(&conn, jetzt())?.unwrap().hfmax.wert, 177.0);
    hfmax(&conn, 200);
    let grenzen = zonen::einteilung(&conn, jetzt())?.unwrap().grenzen("running");
    assert_eq!(zonen::verteilen(&[(100.0, 1.0), (164.0, 2.0)], &grenzen), [1.0, 0.0, 2.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn liste_sucht_filtert_und_summiert() {
    use sportpult_analysis::liste::{suche, Filter};
    let conn = db::open_in_memory().unwrap();
    lauf(&conn, 1, "2026-06-10T08:00:00Z".parse().unwrap(), 12.0, 360.0, 140.0);
    lauf(&conn, 2, "2026-05-10T08:00:00Z".parse().unwrap(), 6.0, 360.0, 140.0);
    conn.execute_batch(
        "UPDATE activity SET name = 'Seerunde MÜHLTAL' WHERE id = 2;
         INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, name) VALUES (3, '2026-06-12T08:00:00Z', 2400, 'strength', 'garmin', 'Abends');
         INSERT INTO exercise (id, canonical_name) VALUES (900, 'Kniebeuge Langhantel');
         INSERT INTO strength_set (activity_id, exercise_id, set_number, weight_kg, reps, performed_at, source) VALUES (3, 900, 1, 50, 8, '2026-06-12T08:05:00Z', 'garmin'), (3, 900, 2, 50, 8, '2026-06-12T08:09:00Z', 'garmin');",
    )
    .unwrap();
    eigen::speichern(&conn, 1, &Eigen { wettkampf: true, notiz: Some("Rückenwind".into()), ..Default::default() }).unwrap();
    let ids = |f: Filter| -> Vec<i64> {
        suche(&conn, &Filter { limit: 50, ..f }).unwrap()["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect()
    };
    let text = |t: &str| ids(Filter { text: t.into(), ..Default::default() });
    assert_eq!(ids(Filter::default()), [3, 1, 2]);
    assert_eq!(text("mühltal"), [2]);
    assert_eq!(text("rückenwind"), [1]);
    assert_eq!(text("KNIEBEUGE"), [3]);
    assert_eq!(text("juni 2026"), [3, 1]);
    assert_eq!(text("laufen mai"), [2]);
    assert_eq!(ids(Filter { von: Some("2026-06-01".into()), sport: Some("running".into()), ..Default::default() }), [1]);
    assert_eq!(ids(Filter { min_km: Some(10.0), ..Default::default() }), [1]);
    assert_eq!(ids(Filter { wettkampf: true, ..Default::default() }), [1]);
    assert_eq!(ids(Filter { sortierung: "strecke".into(), ..Default::default() }), [1, 2, 3]);
    let v = suche(&conn, &Filter { limit: 1, ..Default::default() }).unwrap();
    assert_eq!((v["total"].as_i64(), v["distance_m"].as_f64()), (Some(3), Some(18000.0)));
    assert_eq!((v["items"][0]["sets"].as_i64(), v["items"][0]["volume_kg"].as_f64()), (Some(2), Some(800.0)));
}

/// Eine Zeile des Trainingszustands.
fn zeile<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["trainingszustand"]["zeilen"].as_array().unwrap().iter().find(|z| z["name"] == name).unwrap()
}

#[test]
fn trainingszustand_aus_laeufen() {
    let conn = db::open_in_memory().unwrap();
    assert!(zustand::ansicht(&conn, jetzt()).unwrap()["trainingszustand"].is_null());
    hfmax(&conn, 190);
    halbes_jahr(&conn);
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert_eq!(v["trainingszustand"]["wort"], "Im Aufbau", "{}", v["trainingszustand"]);
    assert_eq!(zeile(&v, "Leistung")["text"], "Laufen besser");
    assert_eq!(zeile(&v, "Erholung")["ton"], "offen");
}

/// Schwanken die Laeufe staerker als der Unterschied, ist das kein Fortschritt.
#[test]
fn schwankende_laeufe_sind_keine_tendenz() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    for (i, (tag, tempo)) in [(3, 330.0), (12, 372.0), (20, 338.0), (30, 361.0), (50, 340.0), (65, 382.0), (80, 352.0), (100, 369.0)].into_iter().enumerate() {
        lauf(&conn, i as i64 + 1, jetzt() - Duration::days(tag), 8.0, tempo, 140.0);
    }
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    assert_eq!(v["ausdauer"]["vergleich"]["tendenz"], "unklar", "{}", v["ausdauer"]["vergleich"]);
    assert_eq!(v["trainingszustand"]["art"], "stabil");
}

#[test]
fn krafttraining_zaehlt_nach_anstrengung_nicht_nach_puls() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    let punkte = |conn: &Connection| zustand::ansicht(conn, jetzt()).unwrap()["belastung"]["sieben_tage"].as_f64().unwrap();
    conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, avg_heart_rate) VALUES (1, ?1, 3600, 'strength', 'garmin', 112)", [iso(jetzt() - Duration::days(1))]).unwrap();
    assert_eq!(punkte(&conn), 150.0, "ohne Angabe mittlere Anstrengung");
    conn.execute("INSERT INTO aktivitaet_eigen (activity_id, anstrengung) VALUES (1, 8)", []).unwrap();
    assert_eq!(punkte(&conn), 240.0);
    conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, avg_heart_rate) VALUES (2, ?1, 3600, 'strength', 'garmin', 112)", [iso(jetzt() - Duration::days(2))]).unwrap();
    assert_eq!(punkte(&conn), 480.0, "ohne Angabe gilt der uebliche eigene Wert");
}

#[test]
fn rudern_bei_aehnlichem_puls() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    let mut id = 0;
    let mut rudern = |tag: i64, watt: f64, puls: Option<i64>, pause: i64| {
        id += 1;
        conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, avg_heart_rate) VALUES (?1, ?2, 1800, 'rowing', 'concept2', ?3)", params![id, iso(jetzt() - Duration::days(tag)), puls]).unwrap();
        conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'concept2', ?1)", [id]).unwrap();
        conn.execute("INSERT INTO erg_detail (activity_id, source, external_id, avg_power_w) VALUES (?1, 'concept2', ?1, ?2)", params![id, watt]).unwrap();
        conn.execute("INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('concept2', ?1, 'h', ?2)", params![id, json!({"rest_time": pause}).to_string()]).unwrap();
    };
    for w in 0..4 {
        rudern(w * 7 + 1, 132.0, Some(140), 0);
        rudern(w * 7 + 50, 120.0, Some(141), 0);
    }
    // Ohne Puls, mit Pausen oder deutlich haerter: zaehlt nicht mit.
    rudern(3, 60.0, None, 0);
    rudern(4, 300.0, Some(140), 600);
    rudern(5, 220.0, Some(163), 0);
    let v = zustand::ansicht(&conn, jetzt()).unwrap();
    let z = zeile(&v, "Leistung");
    assert_eq!(z["text"], "Rudern besser");
    assert_eq!(z["genau"][0], "Rudern: Bei Puls 140 leistest du 132 Watt, in den drei Monaten davor 119.");
}

#[test]
fn ermuedet_braucht_zwei_zeichen() {
    let conn = db::open_in_memory().unwrap();
    hfmax(&conn, 190);
    halbes_jahr(&conn);
    for i in 0..60 {
        let d = (jetzt() - Duration::days(i)).date_naive().to_string();
        for (wert, zahl) in [("ruhepuls", if i < 7 { 58.0 } else { 50.0 }), ("hrv", 50.0 + (i % 5) as f64)] {
            conn.execute("INSERT INTO gesundheit_tag VALUES (?1, ?2, ?3)", params![d, wert, zahl]).unwrap();
        }
    }
    let wort = |c: &Connection| zustand::ansicht(c, jetzt()).unwrap()["trainingszustand"]["wort"].clone();
    assert_eq!(wort(&conn), "Im Aufbau");
    conn.execute("UPDATE gesundheit_tag SET zahl = 35 WHERE wert = 'hrv' AND datum > ?1", [(jetzt() - Duration::days(7)).date_naive().to_string()]).unwrap();
    assert_eq!(wort(&conn), "Ermüdet");
}

/// Fertige Werte einer Uhr duerfen die eigene Rechnung nie aendern.
#[test]
fn belastung_und_bestzeiten_ohne_werte_von_garmin() {
    let rechnen = |extras: bool| {
        let conn = db::open_in_memory().unwrap();
        hfmax(&conn, 190);
        halbes_jahr(&conn);
        if extras {
            let w = json!({"duration": 2736.0, "activityTrainingLoad": 999.0, "vO2MaxValue": 80.0, "aerobicTrainingEffect": 5.0, "fastestSplit_5000": 900.0});
            conn.execute("INSERT OR REPLACE INTO raw_payload (source, external_id, hash, payload) SELECT source, external_id, 'x', json_patch(?1, json_object('duration', (SELECT duration_s FROM activity a WHERE a.id = l.activity_id))) FROM activity_source_link l", [w.to_string()]).unwrap();
        }
        let v = zustand::ansicht(&conn, jetzt()).unwrap();
        let best = sportpult_analysis::bestleistungen::berechnen(&conn, jetzt()).unwrap();
        (v["belastung"].clone(), v["trainingszustand"].clone(), v["ausdauer"].clone(), best)
    };
    assert_eq!(rechnen(true), rechnen(false));
}
