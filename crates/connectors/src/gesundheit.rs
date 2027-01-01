//! Holt Garmins Gesundheitswerte, neueste zuerst, und legt jede Antwort
//! unveraendert unter originale/ ab. Was Garmin nicht hat oder nicht
//! herausgibt, haelt den Rest nicht auf.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Duration as Tage, NaiveDate, NaiveDateTime, Timelike, Utc};
use serde_json::Value;
use sportpult_core::rusqlite::{params, Connection};

use crate::garmin::{Datei, GarminConnector};

/// So weit reicht der Abruf zurueck, wie bei den Aktivitaeten.
const ZURUECK: i64 = 3653;
/// So lange nach dem letzten Tag koennen sich Werte noch aendern.
const NACHTRAG: i64 = 3;
/// Frische Werte hoechstens so oft neu holen.
const FRISCH_MINUTEN: i64 = 120;
/// So viele verschiedene Arten ohne eine Antwort dazwischen: Garmin streikt insgesamt.
const ABBRUCH_NACH: usize = 6;
/// Absagen, nach denen eine Art fuer heute ruht. Die anderen laufen weiter.
const ART_PAUSE_NACH: usize = 3;

struct Art {
    name: &'static str,
    /// Tage je Abruf.
    schritt: i64,
    /// Nur so weit zurueck (Werte, die Garmin erst seit Kurzem kennt oder die
    /// sich kaum aendern).
    zurueck: i64,
    /// Nur Tage mit getragener Uhr lohnen einen eigenen Abruf.
    je_tag: bool,
    /// Die Adresse enthaelt den Anzeigenamen.
    mit_name: bool,
    pfad: fn(&str, NaiveDate, NaiveDate) -> String,
}

/// Reihenfolge = Rang bei gleichem Datum. "ruhepuls" steht vorn, weil er zeigt,
/// an welchen Tagen die Uhr getragen wurde.
const ARTEN: [Art; 14] = [
    Art { name: "ruhepuls", schritt: 365, zurueck: ZURUECK, je_tag: false, mit_name: true, pfad: |n, a, b| format!("/userstats-service/wellness/daily/{n}?fromDate={a}&untilDate={b}&metricId=60") },
    Art { name: "schlaf", schritt: 1, zurueck: ZURUECK, je_tag: true, mit_name: true, pfad: |n, _, b| format!("/wellness-service/wellness/dailySleepData/{n}?date={b}&nonSleepBufferMinutes=60") },
    Art { name: "tag", schritt: 1, zurueck: ZURUECK, je_tag: true, mit_name: true, pfad: |n, _, b| format!("/usersummary-service/usersummary/daily/{n}?calendarDate={b}") },
    Art { name: "stress", schritt: 1, zurueck: ZURUECK, je_tag: true, mit_name: false, pfad: |_, _, b| format!("/wellness-service/wellness/dailyStress/{b}") },
    Art { name: "hrv", schritt: 28, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/hrv-service/hrv/daily/{a}/{b}") },
    Art { name: "gewicht", schritt: 90, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/weight-service/weight/range/{a}/{b}?includeAll=true") },
    Art { name: "vo2max", schritt: 28, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/metrics-service/metrics/maxmet/daily/{a}/{b}") },
    Art { name: "bereitschaft", schritt: 28, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/metrics-service/metrics/trainingreadiness/{a}/{b}") },
    Art { name: "blutdruck", schritt: 365, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/bloodpressure-service/bloodpressure/range/{a}/{b}?includeAll=true") },
    Art { name: "ausdauer", schritt: 84, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/metrics-service/metrics/endurancescore/stats?startDate={a}&endDate={b}&aggregation=weekly") },
    Art { name: "berg", schritt: 28, zurueck: ZURUECK, je_tag: false, mit_name: false, pfad: |_, a, b| format!("/metrics-service/metrics/hillscore/stats?startDate={a}&endDate={b}&aggregation=daily") },
    Art { name: "fitnessalter", schritt: 7, zurueck: 364, je_tag: false, mit_name: false, pfad: |_, _, b| format!("/fitnessage-service/fitnessage/{b}") },
    Art { name: "trainingsstatus", schritt: 1, zurueck: 28, je_tag: true, mit_name: false, pfad: |_, _, b| format!("/metrics-service/metrics/trainingstatus/aggregated/{b}") },
    // Gilt immer fuer jetzt, darum nur der laufende Abschnitt.
    Art { name: "pulszonen", schritt: 7, zurueck: 0, je_tag: false, mit_name: false, pfad: |_, _, _| "/biometric-service/heartRateZones/v2".to_string() },
];

/// Was von einem Abruf in die Datenbank kommt.
#[derive(Debug, Default, PartialEq)]
pub struct Gelesen {
    pub werte: BTreeMap<(String, &'static str), f64>,
    pub verlaeufe: Vec<(String, &'static str, Vec<(i64, f64)>)>,
    /// JSON [{"sport", "max", "ab": [fuenf Untergrenzen]}], siehe sportpult_analysis::zonen.
    pub pulszonen: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Auftrag {
    art: usize,
    von: NaiveDate,
    bis: NaiveDate,
}

/// Holt bis zu `n` Abschnitte. 0 heisst, es ist gerade alles da.
pub fn paket(conn: &Connection, garmin: &GarminConnector, basis: &Path, heute: NaiveDate, jetzt: DateTime<Utc>, n: usize, pause: Duration) -> Result<usize, String> {
    let offen = offene(conn, heute, jetzt).map_err(e2s)?;
    if offen.is_empty() {
        return Ok(0);
    }
    // Ohne Anzeigenamen gehen immer noch alle Arten, deren Adresse ihn nicht braucht.
    let name = garmin.anzeigename().map_err(e2s);
    let mut bearbeitet = 0;
    // Absagen zaehlen erst, wenn Garmin danach etwas anderes herausgibt. Sonst
    // waere nach einer kurzen Stoerung alles fuer einen Tag gesperrt.
    let mut absagen: Vec<(&str, NaiveDate, String)> = Vec::new();
    let mut streikt: BTreeMap<usize, usize> = BTreeMap::new();
    for a in offen {
        if bearbeitet == n {
            break;
        }
        if streikt.get(&a.art) >= Some(&ART_PAUSE_NACH) {
            continue;
        }
        let art = &ARTEN[a.art];
        let pfad = match &name {
            Ok(n) => (art.pfad)(n, a.von, a.bis.min(heute)),
            Err(_) if art.mit_name => continue,
            Err(_) => (art.pfad)("", a.von, a.bis.min(heute)),
        };
        let antwort = garmin.roh(&pfad).map_err(e2s)?;
        bearbeitet += 1;
        // Kein JSON ist eine Stoerung, keine leere Antwort.
        let antwort = match antwort {
            Datei::Da(d) => match serde_json::from_slice::<Value>(&d) {
                Ok(v) => Ok(Some((d, lesen(art.name, &v, a.bis.min(heute))))),
                Err(_) => Err("unlesbare Antwort".to_string()),
            },
            Datei::Keine => Ok(None),
            Datei::Abgelehnt(s) => Err(format!("HTTP {s}")),
        };
        match antwort {
            Err(f) => {
                *streikt.entry(a.art).or_default() += 1;
                absagen.push((art.name, a.bis, f.clone()));
                if absagen.iter().map(|x| x.0).collect::<HashSet<_>>().len() >= ABBRUCH_NACH {
                    return Err(format!("Garmin gibt die Werte gerade nicht heraus ({f}). Sportpult versucht es später wieder"));
                }
            }
            Ok(inhalt) => {
                absagen_merken(conn, &mut absagen, jetzt).map_err(e2s)?;
                let path = match &inhalt {
                    Some((d, _)) => Some(ablegen(basis, art.name, a.bis, d).map_err(|e| format!("Die Datei ließ sich nicht auf diesem PC speichern: {e}"))?),
                    None => None,
                };
                speichern(conn, art.name, a.bis, path, inhalt.map(|i| i.1).unwrap_or_default(), jetzt).map_err(e2s)?;
            }
        }
        std::thread::sleep(pause);
    }
    absagen_merken(conn, &mut absagen, jetzt).map_err(e2s)?;
    // Was ohne Namen ging, ist geholt. Der Rest wartet, das soll man erfahren.
    match name {
        Err(e) if bearbeitet == 0 => Err(e),
        _ => Ok(bearbeitet),
    }
}

fn absagen_merken(conn: &Connection, absagen: &mut Vec<(&str, NaiveDate, String)>, jetzt: DateTime<Utc>) -> Result<(), sportpult_core::rusqlite::Error> {
    for (art, bis, f) in absagen.drain(..) {
        conn.execute(
            "INSERT INTO gesundheit_abruf (art, bis, geholt_am, fehler, versuche) VALUES (?1, ?2, ?3, ?4, 1)
             ON CONFLICT DO UPDATE SET geholt_am = excluded.geholt_am, fehler = excluded.fehler, versuche = versuche + 1",
            params![art, bis.to_string(), zeit(jetzt), f],
        )?;
    }
    Ok(())
}

/// Stand fuer die Oberflaeche: (geholt, insgesamt).
pub fn stand(conn: &Connection, heute: NaiveDate, jetzt: DateTime<Utc>) -> Result<(usize, usize), sportpult_core::rusqlite::Error> {
    let alle = abschnitte(conn, heute)?.len();
    Ok((alle - offene(conn, heute, jetzt)?.len().min(alle), alle))
}

fn speichern(conn: &Connection, art: &str, bis: NaiveDate, path: Option<String>, g: Gelesen, jetzt: DateTime<Utc>) -> Result<(), sportpult_core::rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    for ((datum, wert), zahl) in &g.werte {
        tx.execute("INSERT OR REPLACE INTO gesundheit_tag (datum, wert, zahl) VALUES (?1, ?2, ?3)", params![datum, wert, zahl])?;
    }
    for (datum, name, punkte) in &g.verlaeufe {
        tx.execute("INSERT OR REPLACE INTO gesundheit_verlauf (datum, art, punkte) VALUES (?1, ?2, ?3)", params![datum, name, serde_json::json!(punkte).to_string()])?;
    }
    if let Some(z) = &g.pulszonen {
        tx.execute("INSERT INTO app_meta (key, value) VALUES ('garmin_pulszonen', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [z])?;
    }
    // Eine spaetere leere Antwort verdraengt nichts Gesichertes.
    tx.execute(
        "INSERT INTO gesundheit_abruf (art, bis, path, geholt_am) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET path = COALESCE(excluded.path, path), geholt_am = excluded.geholt_am, fehler = NULL, versuche = 0",
        params![art, bis.to_string(), path, zeit(jetzt)],
    )?;
    tx.commit()
}

fn ablegen(basis: &Path, art: &str, bis: NaiveDate, daten: &[u8]) -> std::io::Result<String> {
    let ordner = format!("gesundheit-{}", bis.format("%Y"));
    let relativ = format!("{ordner}/{bis}_{art}.json.gz");
    std::fs::create_dir_all(basis.join(&ordner))?;
    let ziel = basis.join(&relativ);
    let teil = ziel.with_extension("teil");
    let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&teil)?, flate2::Compression::default());
    gz.write_all(daten)?;
    gz.finish()?;
    std::fs::rename(&teil, &ziel)?;
    Ok(relativ)
}

/// Alle Abschnitte bis zurueck zum Beginn der Aufzeichnungen, neueste zuerst.
/// Die Grenzen haengen nicht vom heutigen Tag ab, sonst gaelte morgen alles als neu.
fn abschnitte(conn: &Connection, heute: NaiveDate) -> Result<Vec<Auftrag>, sportpult_core::rusqlite::Error> {
    let getragen: HashSet<String> = conn
        .prepare("SELECT DISTINCT datum FROM gesundheit_tag WHERE wert = 'ruhepuls'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let null = NaiveDate::default();
    let mut out = Vec::new();
    for (i, art) in ARTEN.iter().enumerate() {
        let block = |d: NaiveDate| (d - null).num_days().div_euclid(art.schritt);
        for b in block(heute - Tage::days(art.zurueck))..=block(heute) {
            let von = null + Tage::days(b * art.schritt);
            let bis = von + Tage::days(art.schritt - 1);
            if !art.je_tag || heute - bis < Tage::days(30) || getragen.contains(&bis.to_string()) {
                out.push(Auftrag { art: i, von, bis });
            }
        }
    }
    // Der Ruhepuls zuerst ganz, danach alles vom Neuesten zum Aeltesten.
    out.sort_by_key(|a| (a.art != 0, std::cmp::Reverse(a.bis.min(heute)), a.art));
    Ok(out)
}

fn offene(conn: &Connection, heute: NaiveDate, jetzt: DateTime<Utc>) -> Result<Vec<Auftrag>, sportpult_core::rusqlite::Error> {
    let mut fertig = HashSet::new();
    let mut absagen: BTreeMap<String, usize> = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT art, bis, geholt_am, fehler IS NOT NULL, versuche FROM gesundheit_abruf")?;
    let zeilen = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, i64>(4)?)))?;
    for z in zeilen {
        let (art, bis, am, fehler, versuche) = z?;
        let (Ok(tag), Ok(am)) = (bis.parse::<NaiveDate>(), am.parse::<DateTime<Utc>>()) else { continue };
        let alt = jetzt - am;
        if fehler && alt < Tage::hours(20) {
            *absagen.entry(art.clone()).or_default() += 1;
        }
        let erledigt = if fehler {
            alt < if versuche < 5 { Tage::hours(20) } else { Tage::days(30) }
        } else {
            am.date_naive() > tag + Tage::days(NACHTRAG) || alt < Tage::minutes(FRISCH_MINUTEN)
        };
        if erledigt {
            fertig.insert((art, tag));
        }
    }
    let mut alle = abschnitte(conn, heute)?;
    alle.retain(|a| absagen.get(ARTEN[a.art].name) < Some(&ART_PAUSE_NACH) && !fertig.contains(&(ARTEN[a.art].name.to_string(), a.bis)));
    Ok(alle)
}

fn zeit(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// --- Lesen ----------------------------------------------------------------------

/// Garmin kennzeichnet fehlende Werte mit null, 0 oder negativen Zahlen.
fn zahl(v: &Value, feld: &str) -> Option<f64> {
    v[feld].as_f64().filter(|z| *z > 0.0)
}

/// Besucht jedes Objekt der Antwort mit dem Datum, das fuer es gilt.
fn besuchen(v: &Value, datum: Option<&str>, f: &mut dyn FnMut(&str, &Value)) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| besuchen(x, datum, f)),
        Value::Object(o) => {
            let d = ["calendarDate", "summaryDate", "measurementTimestampLocal"].iter().find_map(|k| o.get(*k)?.as_str()?.get(..10)).or(datum);
            if let Some(d) = d {
                f(d, v);
            }
            for (k, x) in o {
                // Manche Listen haben das Datum als Schluessel.
                let k = (k.len() == 10 && k.parse::<NaiveDate>().is_ok()).then_some(k.as_str());
                besuchen(x, k.or(d), f);
            }
        }
        _ => {}
    }
}

/// Uebersetzt eine Antwort in Tageswerte. Unbekannte Felder bleiben in der Rohdatei.
pub fn lesen(art: &str, v: &Value, tag: NaiveDate) -> Gelesen {
    let mut g = Gelesen::default();
    let tag = tag.to_string();
    let mut felder = |d: &str, o: &Value, liste: &[(&'static str, &str, f64)]| {
        for (wert, feld, faktor) in liste {
            if let Some(z) = zahl(o, feld) {
                g.werte.insert((d.to_string(), *wert), z * faktor);
            }
        }
    };
    match art {
        "ruhepuls" => besuchen(&v["allMetrics"]["metricsMap"]["WELLNESS_RESTING_HEART_RATE"], None, &mut |d, o| felder(d, o, &[("ruhepuls", "value", 1.0)])),
        "tag" => {
            felder(&tag, v, &[
                ("schritte", "totalSteps", 1.0), ("schritte_ziel", "dailyStepGoal", 1.0), ("weg_km", "totalDistanceMeters", 0.001),
                ("kcal_aktiv", "activeKilocalories", 1.0), ("kcal", "totalKilocalories", 1.0), ("etagen", "floorsAscended", 1.0),
                ("ruhepuls", "restingHeartRate", 1.0), ("stress", "averageStressLevel", 1.0), ("stress_max", "maxStressLevel", 1.0),
                ("akku_hoch", "bodyBatteryHighestValue", 1.0), ("akku_tief", "bodyBatteryLowestValue", 1.0), ("akku_morgens", "bodyBatteryAtWakeTime", 1.0),
                ("spo2", "averageSpo2", 1.0), ("spo2_tief", "lowestSpo2", 1.0), ("atmung", "avgWakingRespirationValue", 1.0),
            ]);
            // Kraeftige Minuten zaehlen doppelt, wie bei Garmin und der WHO.
            let minuten = v["moderateIntensityMinutes"].as_f64().unwrap_or(0.0) + 2.0 * v["vigorousIntensityMinutes"].as_f64().unwrap_or(0.0);
            if minuten > 0.0 {
                g.werte.insert((tag, "intensiv_min"), minuten);
            }
        }
        "schlaf" => {
            let s = &v["dailySleepDTO"];
            if zahl(s, "sleepTimeSeconds").is_none() {
                return g;
            }
            felder(&tag, s, &[
                ("schlaf_h", "sleepTimeSeconds", 1.0 / 3600.0), ("schlaf_tief_h", "deepSleepSeconds", 1.0 / 3600.0), ("schlaf_leicht_h", "lightSleepSeconds", 1.0 / 3600.0),
                ("schlaf_rem_h", "remSleepSeconds", 1.0 / 3600.0), ("schlaf_wach_h", "awakeSleepSeconds", 1.0 / 3600.0), ("nickerchen_h", "napTimeSeconds", 1.0 / 3600.0),
                ("atmung_schlaf", "averageRespirationValue", 1.0), ("spo2_schlaf", "averageSpO2Value", 1.0), ("spo2_schlaf_tief", "lowestSpO2Value", 1.0),
            ]);
            felder(&tag, &s["sleepScores"]["overall"], &[("schlafwert", "value", 1.0)]);
            felder(&tag, v, &[("hrv", "avgOvernightHrv", 1.0), ("ruhepuls", "restingHeartRate", 1.0), ("akku_schlaf", "bodyBatteryChange", 1.0)]);
            // Uhrzeiten als Minuten seit Mitternacht des Aufwachtags, abends negativ.
            let null = tag.parse::<NaiveDate>().ok().and_then(|d| d.and_hms_opt(0, 0, 0));
            let minute = |f: &str| Some((DateTime::from_timestamp_millis(s[f].as_i64()?)?.naive_utc() - null?).num_minutes());
            let (von, bis) = (minute("sleepStartTimestampLocal"), minute("sleepEndTimestampLocal"));
            for (wert, m) in [("schlaf_von", von), ("schlaf_bis", bis)] {
                if let Some(m) = m {
                    g.werte.insert((tag.clone(), wert), m as f64);
                }
            }
            // Phasen stehen in Weltzeit; der Abstand zur Ortszeit steht im Beginn.
            let versatz = s["sleepStartTimestampLocal"].as_i64().zip(s["sleepStartTimestampGMT"].as_i64()).map(|(l, g)| (l - g) / 60000);
            let phasen: Vec<(i64, f64)> = v["sleepLevels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some((minute_aus_text(p["startGMT"].as_str()?, null?)? + versatz?, p["activityLevel"].as_f64()?)))
                .collect();
            if !phasen.is_empty() {
                g.verlaeufe.push((tag, "schlafphasen", phasen));
            }
        }
        "stress" => {
            let versatz = |v: &Value| Some((zeit_aus_text(v["startTimestampLocal"].as_str()?)? - zeit_aus_text(v["startTimestampGMT"].as_str()?)?).num_milliseconds());
            let null = tag.parse::<NaiveDate>().ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc().timestamp_millis());
            let (Some(versatz), Some(null)) = (versatz(v), null) else { return g };
            for (name, feld) in [("stress", "stressValuesArray"), ("akku", "bodyBatteryValuesArray")] {
                let mut punkte: Vec<(i64, f64)> = Vec::new();
                for p in v[feld].as_array().into_iter().flatten() {
                    // Der Stresswert steht an zweiter Stelle, der Akkustand nach einem Text.
                    let Some((t, z)) = p[0].as_i64().zip(p[1].as_f64().or_else(|| p[2].as_f64())) else { continue };
                    let minute = (t + versatz - null) / 60000;
                    if z >= 0.0 && punkte.last().map_or(true, |l| minute - l.0 >= 6) {
                        punkte.push((minute, z));
                    }
                }
                if punkte.len() > 1 {
                    g.verlaeufe.push((tag.clone(), name, punkte));
                }
            }
        }
        "hrv" => besuchen(&v["hrvSummaries"], None, &mut |d, o| {
            felder(d, o, &[("hrv", "lastNightAvg", 1.0), ("hrv_woche", "weeklyAvg", 1.0), ("hrv_normal_von", "balancedLow", 1.0), ("hrv_normal_bis", "balancedUpper", 1.0)])
        }),
        // Mehrere Messungen am Tag: die letzte der Liste gilt.
        "gewicht" => besuchen(&v["dailyWeightSummaries"], None, &mut |d, o| {
            felder(d, o, &[
                ("gewicht_kg", "weight", 0.001), ("bmi", "bmi", 1.0), ("fett_prozent", "bodyFat", 1.0), ("wasser_prozent", "bodyWater", 1.0),
                ("muskeln_kg", "muscleMass", 0.001), ("knochen_kg", "boneMass", 0.001), ("bauchfett", "visceralFat", 1.0), ("stoffwechselalter", "metabolicAge", 1.0),
            ])
        }),
        "vo2max" => {
            for x in v.as_array().into_iter().flatten() {
                for (teil, wert) in [("generic", "vo2max"), ("cycling", "vo2max_rad")] {
                    besuchen(&x[teil], None, &mut |d, o| {
                        felder(d, o, &[(wert, "vo2MaxValue", 1.0), (wert, "vo2MaxPreciseValue", 1.0)]);
                    });
                }
            }
        }
        // Garmin rechnet mehrmals am Tag. Es gilt der Wert nach dem Aufwachen, sonst der erste.
        "bereitschaft" => {
            let mut morgens = HashSet::new();
            let mut da = HashSet::new();
            besuchen(v, None, &mut |d, o| {
                let auf = o["inputContext"] == "AFTER_WAKEUP_RESET";
                if zahl(o, "score").is_some() && !morgens.contains(d) && (auf || da.insert(d.to_string())) {
                    felder(d, o, &[("bereitschaft", "score", 1.0)]);
                    if auf {
                        morgens.insert(d.to_string());
                    }
                }
            });
        }
        "blutdruck" => besuchen(v, None, &mut |d, o| felder(d, o, &[("blutdruck_oben", "systolic", 1.0), ("blutdruck_unten", "diastolic", 1.0)])),
        "ausdauer" => besuchen(v, None, &mut |d, o| felder(d, o, &[("ausdauerwert", "groupAverage", 1.0), ("ausdauerwert", "overallScore", 1.0)])),
        "berg" => besuchen(v, None, &mut |d, o| felder(d, o, &[("bergwert", "overallScore", 1.0)])),
        "fitnessalter" => felder(&tag, v, &[("fitnessalter", "fitnessAge", 1.0)]),
        "pulszonen" => {
            let sportarten: Vec<Value> = v.as_array().into_iter().flatten().filter_map(pulszonen).collect();
            if !sportarten.is_empty() {
                g.pulszonen = Some(Value::from(sportarten).to_string());
            }
        }
        // Der Trainingsstatus ist Garmins eigene Deutung. Er bleibt in der Rohdatei.
        _ => {}
    }
    g
}

/// Zonen einer Sportart in Schlaegen pro Minute. Unstimmige Angaben zaehlen nicht.
fn pulszonen(z: &Value) -> Option<Value> {
    let max = zahl(z, "maxHeartRateUsed").filter(|m| (120.0..=230.0).contains(m))?;
    let ab = ["zone1Floor", "zone2Floor", "zone3Floor", "zone4Floor", "zone5Floor"].iter().map(|f| zahl(z, f)).collect::<Option<Vec<f64>>>()?;
    (ab.windows(2).all(|p| p[0] < p[1]) && ab[4] < max).then(|| serde_json::json!({"sport": z["sport"].as_str().unwrap_or("DEFAULT"), "max": max, "ab": ab}))
}

fn zeit_aus_text(t: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%.f").ok().map(|t| t.with_nanosecond(0).unwrap_or(t))
}

fn minute_aus_text(t: &str, null: NaiveDateTime) -> Option<i64> {
    Some((zeit_aus_text(t)? - null).num_minutes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn wert(g: &Gelesen, tag: &str, w: &'static str) -> Option<f64> {
        g.werte.get(&(tag.to_string(), w)).copied()
    }

    #[test]
    fn schlaf_mit_phasen_in_ortszeit() {
        // 5.1., 23:00 Ortszeit (22:00 Weltzeit) bis 6:30
        let v = json!({"dailySleepDTO": {"sleepTimeSeconds": 25200, "deepSleepSeconds": 5400, "remSleepSeconds": 0, "sleepStartTimestampGMT": 1767650400000i64,
            "sleepStartTimestampLocal": 1767654000000i64, "sleepEndTimestampLocal": 1767681000000i64, "sleepScores": {"overall": {"value": 81}}},
            "avgOvernightHrv": 48.0, "sleepLevels": [{"startGMT": "2026-01-05T22:00:00.0", "endGMT": "2026-01-05T22:30:00.0", "activityLevel": 1.0}]});
        let g = lesen("schlaf", &v, d("2026-01-06"));
        assert_eq!(wert(&g, "2026-01-06", "schlaf_h"), Some(7.0));
        assert_eq!(wert(&g, "2026-01-06", "schlaf_von"), Some(-60.0));
        assert_eq!(wert(&g, "2026-01-06", "schlaf_bis"), Some(390.0));
        assert_eq!(wert(&g, "2026-01-06", "schlaf_rem_h"), None, "0 heisst nicht gemessen");
        assert_eq!(wert(&g, "2026-01-06", "schlafwert"), Some(81.0));
        assert_eq!(g.verlaeufe, vec![("2026-01-06".into(), "schlafphasen", vec![(-60, 1.0)])]);
        assert_eq!(lesen("schlaf", &json!({"dailySleepDTO": {"sleepTimeSeconds": null}}), d("2026-01-06")), Gelesen::default());
    }

    #[test]
    fn waage_hrv_und_listen_mit_datum_als_schluessel() {
        let w = json!({"dailyWeightSummaries": [{"summaryDate": "2026-01-05", "allWeightMetrics": [{"calendarDate": "2026-01-05", "weight": 70100.0, "bodyFat": 15.5, "muscleMass": 33000}]}]});
        let g = lesen("gewicht", &w, d("2026-03-01"));
        assert!((wert(&g, "2026-01-05", "gewicht_kg").unwrap() - 70.1).abs() < 1e-9);
        assert_eq!(wert(&g, "2026-01-05", "fett_prozent"), Some(15.5));
        let h = json!({"hrvSummaries": [{"calendarDate": "2026-01-05", "weeklyAvg": 50, "lastNightAvg": 47, "baseline": {"balancedLow": 44, "balancedUpper": 58}}]});
        let g = lesen("hrv", &h, d("2026-01-28"));
        assert_eq!((wert(&g, "2026-01-05", "hrv"), wert(&g, "2026-01-05", "hrv_normal_bis")), (Some(47.0), Some(58.0)));
        let a = json!({"groupMap": {"2026-01-05": {"groupAverage": 5100, "groupMax": 5200}}});
        assert_eq!(wert(&lesen("ausdauer", &a, d("2026-01-28")), "2026-01-05", "ausdauerwert"), Some(5100.0));
    }

    #[test]
    fn stress_und_akku_als_verlauf_ohne_luecken_werte() {
        let v = json!({"startTimestampGMT": "2026-01-04T23:00:00.0", "startTimestampLocal": "2026-01-05T00:00:00.0",
            "stressValuesArray": [[1767567600000i64, 20], [1767567780000i64, 90], [1767568200000i64, -1], [1767568800000i64, 30]],
            "bodyBatteryValuesArray": [[1767567600000i64, "MEASURED", 60, 2.0], [1767571200000i64, "MEASURED", 66, 2.0]]});
        let g = lesen("stress", &v, d("2026-01-05"));
        assert_eq!(g.verlaeufe[0], ("2026-01-05".into(), "stress", vec![(0, 20.0), (20, 30.0)]));
        assert_eq!(g.verlaeufe[1], ("2026-01-05".into(), "akku", vec![(0, 60.0), (60, 66.0)]));
    }

    #[test]
    fn pulszonen_nur_wenn_sie_stimmig_sind() {
        let z = |sport: &str, max: i64, vier: i64| json!({"sport": sport, "trainingMethod": "HR_MAX", "maxHeartRateUsed": max, "zone1Floor": 95, "zone2Floor": 114, "zone3Floor": 133, "zone4Floor": vier, "zone5Floor": 171});
        let g = lesen("pulszonen", &json!([z("DEFAULT", 190, 152), z("RUNNING", 0, 152), z("CYCLING", 190, 120)]), d("2026-01-05"));
        assert_eq!(serde_json::from_str::<Value>(&g.pulszonen.unwrap()).unwrap(), json!([{"sport": "DEFAULT", "max": 190.0, "ab": [95.0, 114.0, 133.0, 152.0, 171.0]}]));
        assert_eq!(lesen("pulszonen", &json!([]), d("2026-01-05")), Gelesen::default());
    }

    #[test]
    fn bereitschaft_gilt_nach_dem_aufwachen() {
        let v = json!([{"calendarDate": "2026-01-05", "score": 40, "inputContext": "UPDATE"}, {"calendarDate": "2026-01-05", "score": 72, "inputContext": "AFTER_WAKEUP_RESET"}, {"calendarDate": "2026-01-05", "score": 30}]);
        assert_eq!(wert(&lesen("bereitschaft", &v, d("2026-01-28")), "2026-01-05", "bereitschaft"), Some(72.0));
    }
}
