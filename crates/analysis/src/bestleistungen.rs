//! Persoenliche Bestleistungen. Werden bei jeder Abfrage aus dem aktuellen
//! Datenstand berechnet: eine Korrektur in der Quelle wirkt damit sofort.

use std::collections::BTreeMap;

use serde::Serialize;
use sportpult_core::rusqlite::{Connection, Error};
use sportpult_core::sportart;

use crate::evaluators::e1rm_epley;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bestleistung {
    pub gruppe: String,
    pub name: String,
    pub wert: f64,
    /// "s" (Zeit), "m" (Strecke), "hm" (Hoehenmeter) oder "kg"
    pub einheit: &'static str,
    pub zusatz: String,
    pub activity_id: i64,
    pub start_time: String,
}

const LAUF: &[(&str, f64, &str)] = &[
    ("5 km", 5000.0, "$.fastestSplit_5000"),
    ("10 km", 10000.0, "$.fastestSplit_10000"),
    ("Halbmarathon", 21097.5, "$.fastestSplit_21098"),
    ("Marathon", 42195.0, "$.fastestSplit_42195"),
];
/// Ohne gemessenen Abschnitt zaehlt eine ganze Einheit, wenn sie hoechstens
/// so viel laenger ist als die Distanz (GPS-Abweichung im Wettkampf).
const LAUF_TOLERANZ: f64 = 1.03;

fn km(m: f64) -> String {
    format!("{:.1} km", m / 1000.0).replace('.', ",")
}

pub fn berechnen(conn: &Connection) -> Result<Vec<Bestleistung>, Error> {
    let mut out = laufen(conn)?;
    out.extend(rad(conn)?);
    out.extend(ergo(conn)?);
    out.extend(kraft(conn)?);
    Ok(out)
}

/// Behaelt den besseren Wert; bei Gleichstand den frueheren.
fn besser(alt: &mut Option<Bestleistung>, neu: Bestleistung, klein_ist_gut: bool) {
    let ersetzen = match alt {
        None => true,
        Some(a) if a.wert == neu.wert => neu.start_time < a.start_time,
        Some(a) => (neu.wert < a.wert) == klein_ist_gut,
    };
    if ersetzen {
        *alt = Some(neu);
    }
}

struct Einheit {
    id: i64,
    start: String,
    dauer: f64,
    distanz: f64,
    hoehe: f64,
    art: String,
}

fn einheiten(conn: &Connection, sport: &str) -> Result<Vec<Einheit>, Error> {
    let mut stmt = conn.prepare(
        "SELECT id, start_time, duration_s, COALESCE(distance_m, 0), COALESCE(elevation_gain_m, 0), source_sport
         FROM activity WHERE sport_type = ?1",
    )?;
    let rows = stmt.query_map([sport], |r| {
        Ok(Einheit {
            id: r.get(0)?,
            start: r.get(1)?,
            dauer: r.get(2)?,
            distanz: r.get(3)?,
            hoehe: r.get(4)?,
            art: sportart::bezeichnung(sport, r.get::<_, Option<String>>(5)?.as_deref()),
        })
    })?;
    rows.collect()
}

/// Laengste Einheit und meiste Hoehenmeter einer Gruppe.
fn weiteste(gruppe: &str, lang: &str, liste: &[&Einheit]) -> Vec<Bestleistung> {
    let mut distanz = None;
    let mut hoehe = None;
    for e in liste {
        let neu = |name: &str, wert, einheit, zusatz| Bestleistung {
            gruppe: gruppe.into(),
            name: name.into(),
            wert,
            einheit,
            zusatz,
            activity_id: e.id,
            start_time: e.start.clone(),
        };
        if e.distanz > 0.0 {
            besser(&mut distanz, neu(lang, e.distanz, "m", String::new()), false);
        }
        if e.hoehe > 0.0 {
            besser(&mut hoehe, neu("Meiste Höhenmeter", e.hoehe, "hm", km(e.distanz)), false);
        }
    }
    distanz.into_iter().chain(hoehe).collect()
}

fn laufen(conn: &Connection) -> Result<Vec<Bestleistung>, Error> {
    let laeufe = einheiten(conn, "running")?;
    let mut out = Vec::new();
    for (name, strecke, pfad) in LAUF {
        let mut best = None;
        let neu = |id: i64, start: &str, wert: f64, zusatz: String| Bestleistung {
            gruppe: "Laufen".into(),
            name: name.to_string(),
            wert,
            einheit: "s",
            zusatz,
            activity_id: id,
            start_time: start.to_string(),
        };
        // Garmins schnellster Abschnitt innerhalb eines Laufs
        let mut stmt = conn.prepare_cached(
            "SELECT a.id, a.start_time, json_extract(p.payload, ?1), COALESCE(a.distance_m, 0)
             FROM activity a
             JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'garmin'
             JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
             WHERE a.sport_type = 'running' AND json_extract(p.payload, ?1) > 0",
        )?;
        let abschnitte = stmt.query_map([pfad], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?))
        })?;
        for a in abschnitte {
            let (id, start, zeit, distanz) = a?;
            let zusatz = if distanz > strecke * LAUF_TOLERANZ {
                format!("Abschnitt in {}", km(distanz))
            } else {
                String::new()
            };
            besser(&mut best, neu(id, &start, zeit, zusatz), true);
        }
        for e in laeufe.iter().filter(|e| {
            e.dauer > 0.0 && e.distanz >= *strecke && e.distanz <= strecke * LAUF_TOLERANZ
        }) {
            besser(&mut best, neu(e.id, &e.start, e.dauer, format!("ganzer Lauf, {}", km(e.distanz))), true);
        }
        out.extend(best);
    }
    out.extend(weiteste("Laufen", "Längster Lauf", &laeufe.iter().collect::<Vec<_>>()));
    Ok(out)
}

fn rad(conn: &Connection) -> Result<Vec<Bestleistung>, Error> {
    let fahrten = einheiten(conn, "cycling")?;
    let mut out = Vec::new();
    // "Radfahren" steht fuer Fahrten, bei denen die Quelle keinen Radtyp nennt.
    for typ in ["Gravel", "Rennrad", "Mountainbike", "Radfahren"] {
        let liste: Vec<&Einheit> = fahrten.iter().filter(|e| e.art == typ).collect();
        let gruppe = if typ == "Radfahren" { "Rad ohne Typ" } else { typ };
        out.extend(weiteste(gruppe, "Längste Fahrt", &liste));
    }
    Ok(out)
}

/// Nur durchgehende Ruder-Ergebnisse aus dem Concept2 Logbook, keine Intervalle.
fn ergo(conn: &Connection) -> Result<Vec<Bestleistung>, Error> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.start_time, a.duration_s, json_extract(p.payload, '$.distance')
         FROM activity a
         JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'concept2'
         JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
         WHERE COALESCE(json_extract(p.payload, '$.type'), 'rower') = 'rower'
           AND COALESCE(json_extract(p.payload, '$.workout_type'), '') NOT LIKE '%Interval%'
           AND a.duration_s > 0 AND json_extract(p.payload, '$.distance') > 0",
    )?;
    let rows: Vec<(i64, String, f64, f64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let mut best: [Option<Bestleistung>; 3] = Default::default();
    for (id, start, dauer, distanz) in rows {
        let split = dauer / (distanz / 500.0);
        let neu = |name: &str, wert, einheit| Bestleistung {
            gruppe: "Ergometer".into(),
            name: name.into(),
            wert,
            einheit,
            zusatz: format!("{}:{:04.1} /500 m", (split / 60.0) as i64, split % 60.0).replace('.', ","),
            activity_id: id,
            start_time: start.clone(),
        };
        if distanz == 2000.0 {
            besser(&mut best[0], neu("2.000 m", dauer, "s"), true);
        }
        if distanz == 5000.0 {
            besser(&mut best[1], neu("5.000 m", dauer, "s"), true);
        }
        if (dauer - 1800.0).abs() < 1.0 {
            besser(&mut best[2], neu("30 Minuten", distanz, "m"), false);
        }
    }
    Ok(best.into_iter().flatten().collect())
}

/// Hoechstes Gewicht je Uebung, bei gleichem Gewicht mit mehr Wiederholungen.
fn kraft(conn: &Connection) -> Result<Vec<Bestleistung>, Error> {
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, s.weight_kg, COALESCE(s.reps, 0), a.id, a.start_time
         FROM strength_set s JOIN exercise e ON e.id = s.exercise_id JOIN activity a ON a.id = s.activity_id
         WHERE s.weight_kg > 0 ORDER BY s.weight_kg DESC, s.reps DESC, a.start_time",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    let mut je: BTreeMap<String, Bestleistung> = BTreeMap::new();
    for z in rows {
        let (uebung, kg, wdh, id, start) = z?;
        let mut zusatz = if wdh > 0 { format!("{wdh} Wdh.") } else { String::new() };
        if let Some(e) = e1rm_epley(kg, wdh).filter(|_| wdh > 1) {
            zusatz += &format!(", geschätztes 1RM {e:.0} kg");
        }
        je.entry(uebung.clone()).or_insert(Bestleistung {
            gruppe: "Kraft".into(),
            name: gross(&uebung),
            wert: kg,
            einheit: "kg",
            zusatz,
            activity_id: id,
            start_time: start,
        });
    }
    Ok(je.into_values().collect())
}

fn gross(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
