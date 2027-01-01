//! Alles fuer die Seite einer einzelnen Aktivitaet.

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection, Error, OptionalExtension};
use sportpult_core::sportart;
use sportpult_verlauf::rechnen::{self, gleiche_strecke};
use sportpult_verlauf::{Punkt, Verlauf};

use crate::bestleistungen::LAUF;
use crate::evaluators::{self, bester_satz, load_activity, wdh_grenze, ts, ActivityRow, BEST_TAGE, FORM_TAGE};
use crate::{eigen, renntag, rudertipps, tipps, zonen};

/// Punkte je Diagramm; mehr sieht man auf dem Bildschirm nicht.
const BILDPUNKTE: usize = 400;

/// Schlagdaten des Ergometers als Verlauf. In Intervallen beginnt die Uhr des
/// Logbooks jedes Mal neu, deshalb wird fortlaufend gezaehlt.
fn erg_verlauf(conn: &Connection, id: i64) -> Result<Vec<Punkt>, Error> {
    let mut stmt = conn.prepare(
        "SELECT seq, julianday(MIN(ts)) * 86400,
                MAX(CASE WHEN field = 'erg_pace_s500' THEN value END), MAX(CASE WHEN field = 'erg_power_w' THEN value END),
                MAX(CASE WHEN field = 'erg_spm' THEN value END), MAX(CASE WHEN field = 'erg_hr' THEN value END)
         FROM activity_samples WHERE activity_id = ?1 AND ts IS NOT NULL GROUP BY seq ORDER BY seq",
    )?;
    let mut punkte: Vec<Punkt> = Vec::new();
    let (mut vorher, mut t, mut m) = (None::<f64>, 0.0, 0.0);
    let mut rows = stmt.query([id])?;
    while let Some(r) = rows.next()? {
        let uhr: f64 = r.get(1)?;
        let pace: Option<f64> = r.get(2)?;
        let dt = vorher.map_or(0.0, |v| if uhr > v { uhr - v } else { 0.5 });
        vorher = Some(uhr);
        t += dt;
        if let Some(p) = pace.filter(|p| *p > 0.0) {
            m += dt * 500.0 / p;
        }
        punkte.push(Punkt { t, m: Some(m), watt: r.get(3)?, takt: r.get(4)?, puls: r.get(5)?, ..Default::default() });
    }
    Ok(punkte)
}

/// Teilstuecke oder Intervalle aus dem Logbook-Eintrag. Zeiten stehen dort in
/// Zehntelsekunden.
fn erg_stuecke(conn: &Connection, id: i64) -> Result<Value, Error> {
    let roh: Option<String> = conn
        .query_row(
            "SELECT p.payload FROM activity_source_link l JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
             WHERE l.activity_id = ?1 AND l.source = 'concept2' LIMIT 1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let v: Value = roh.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(Value::Null);
    let intervalle = v["workout"]["intervals"].as_array().filter(|a| a.len() > 1);
    let Some(liste) = intervalle.or(v["workout"]["splits"].as_array()) else { return Ok(Value::Null) };
    let stuecke: Vec<Value> = liste
        .iter()
        .filter_map(|s| {
            let (zeit, m) = (s["time"].as_f64()? / 10.0, s["distance"].as_f64()?);
            (zeit > 0.0 && m > 0.0).then(|| {
                let puls = s["heart_rate"]["average"].as_f64().or(s["heart_rate"].as_f64()).filter(|p| *p > 0.0);
                json!({"zeit_s": zeit, "distanz_m": m, "split_s": zeit / m * 500.0, "schlagzahl": s["stroke_rate"].as_f64(), "puls": puls, "pause_s": s["rest_time"].as_f64().map(|r| r / 10.0)})
            })
        })
        .collect();
    Ok(json!({"intervalle": intervalle.is_some(), "stuecke": stuecke}))
}

/// Tipps aus Schlagdaten, sonst aus den Teilstuecken, dazu der uebliche Drag-Faktor.
fn rudertipps(conn: &Connection, a: &ActivityRow, erg: &Value, schlaege: &[Punkt], stuecke: &Value, anzahl: i64, anteil_locker: Option<f64>, ab: &str) -> Result<Vec<tipps::Tipp>, Error> {
    let liste: &[Value] = stuecke["stuecke"].as_array().map_or(&[], |s| s);
    let intervalle: Vec<rudertipps::Intervall> = if stuecke["intervalle"] == true {
        liste.iter().filter_map(|s| Some(rudertipps::Intervall { zeit_s: s["zeit_s"].as_f64()?, distanz_m: s["distanz_m"].as_f64()? })).collect()
    } else {
        Vec::new()
    };
    let mut aus_stuecken = Vec::new();
    if schlaege.is_empty() && liste.len() >= 4 {
        let (mut t, mut m) = (0.0, 0.0);
        aus_stuecken.push(Punkt { t, m: Some(m), ..Default::default() });
        for s in liste {
            t += s["zeit_s"].as_f64().unwrap_or(0.0);
            m += s["distanz_m"].as_f64().unwrap_or(0.0);
            aus_stuecken.push(Punkt { t, m: Some(m), takt: s["schlagzahl"].as_f64(), puls: s["puls"].as_f64(), ..Default::default() });
        }
    }
    let davor: Vec<f64> = conn
        .prepare(
            "SELECT e.drag_factor FROM erg_detail e JOIN activity a ON a.id = e.activity_id
             WHERE a.sport_type = 'rowing' AND e.drag_factor > 0 AND a.id != ?1 AND a.start_time < ?2 AND a.start_time >= ?3 ORDER BY a.start_time DESC LIMIT 10",
        )?
        .query_map(params![a.id, a.start_time, ab], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(rudertipps::tipps(&rudertipps::Einheit {
        anzahl,
        dauer_s: a.duration_s,
        split_s: erg["split_s"].as_f64(),
        schlagzahl: erg["schlagzahl"].as_f64(),
        drag: erg["drag"].as_f64().filter(|d| *d > 0.0),
        drag_ueblich: if davor.len() >= 3 { evaluators::median(&davor) } else { None },
        punkte: if schlaege.is_empty() { &aus_stuecken } else { schlaege },
        intervalle: &intervalle,
        anteil_locker,
    }))
}

/// Uebungen mit Saetzen, dem letzten Mal und der Entwicklung im letzten Jahr.
fn uebungen(conn: &Connection, a: &ActivityRow, ab: &str) -> Result<Vec<Value>, Error> {
    let mut stmt = conn.prepare(
        "SELECT s.exercise_id, e.canonical_name, s.reps, s.weight_kg, s.duration_s, e.muscle_groups, s.fraglich FROM strength_set s LEFT JOIN exercise e ON e.id = s.exercise_id
         WHERE s.activity_id = ?1 ORDER BY s.set_number, s.id",
    )?;
    type Satz = (Option<i64>, Option<String>, Option<i64>, Option<f64>, Option<f64>, Option<String>, bool);
    let saetze: Vec<Satz> = stmt
        .query_map([a.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<Result<_, _>>()?;
    let mut reihenfolge: Vec<Option<i64>> = Vec::new();
    for s in &saetze {
        if !reihenfolge.contains(&s.0) {
            reihenfolge.push(s.0);
        }
    }
    let mut frueher = conn.prepare(
        "SELECT a.id, a.start_time, s.reps, s.weight_kg FROM strength_set s JOIN activity a ON a.id = s.activity_id
         WHERE s.exercise_id = ?1 AND s.fraglich = 0 AND a.start_time >= ?2 AND a.start_time <= ?3 ORDER BY a.start_time, a.id, s.set_number",
    )?;
    let satz_json = |wdh: Option<i64>, kg: Option<f64>| json!({"wdh": wdh, "kg": kg});
    let mut out = Vec::new();
    for ex in reihenfolge {
        let eigene: Vec<&Satz> = saetze.iter().filter(|s| s.0 == ex).collect();
        // Je Tag: (id, Start, Saetze)
        let mut tage: Vec<(i64, String, Vec<(Option<i64>, Option<f64>)>)> = Vec::new();
        if let Some(ex) = ex {
            for z in frueher.query_map(params![ex, ab, a.start_time], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)))? {
                let (id, start, wdh, kg) = z?;
                match tage.last_mut().filter(|t| t.0 == id) {
                    Some(t) => t.2.push((wdh, kg)),
                    None => tage.push((id, start, vec![(wdh, kg)])),
                }
            }
        }
        let letztes = tage.iter().rev().find(|t| t.0 != a.id);
        let gewertet: Vec<&Satz> = eigene.iter().copied().filter(|s| !s.6).collect();
        let grenze = wdh_grenze(tage.iter().flat_map(|t| &t.2).map(|s| (s.1, s.0)).chain(gewertet.iter().map(|s| (s.3, s.2))));
        let trend: Vec<Value> = tage
            .iter()
            .filter_map(|t| bester_satz(t.2.iter().map(|s| (s.1, s.0)), grenze).map(|b| json!({"start": t.1, "kraft_kg": b.0, "kg": b.1, "wdh": b.2})))
            .collect();
        out.push(json!({
            "name": eigene[0].1,
            "muskeln": eigene[0].5.as_deref().and_then(|m| serde_json::from_str::<Value>(m).ok()),
            "saetze": eigene.iter().map(|s| json!({"wdh": s.2, "kg": s.3, "dauer_s": s.4, "fraglich": s.6})).collect::<Vec<_>>(),
            "volumen_kg": gewertet.iter().map(|s| s.2.unwrap_or(0) as f64 * s.3.unwrap_or(0.0)).sum::<f64>(),
            "kraft_kg": bester_satz(gewertet.iter().map(|s| (s.3, s.2)), grenze).map(|b| b.0),
            "grob": bester_satz(gewertet.iter().map(|s| (s.3, s.2)), grenze).is_some_and(|b| b.2 > evaluators::E1RM_MAX_WDH),
            "letztes": letztes.map(|t| json!({"id": t.0, "start": t.1, "saetze": t.2.iter().map(|s| satz_json(s.0, s.1)).collect::<Vec<_>>(),
                "volumen_kg": t.2.iter().map(|s| s.0.unwrap_or(0) as f64 * s.1.unwrap_or(0.0)).sum::<f64>()})),
            "trend": trend,
        }));
    }
    Ok(out)
}

/// Dieselbe Strecke in allen Jahren, sonst aehnlich lange Einheiten der letzten
/// zwoelf Wochen. Die neuesten zuerst, die Aktivitaet selbst ist nicht dabei.
fn aehnliche(conn: &Connection, a: &ActivityRow, start: DateTime<Utc>) -> Result<Value, Error> {
    let Some(distanz) = a.distance_m.filter(|d| *d > 0.0) else { return Ok(Value::Null) };
    if a.sport_type == "strength" {
        return Ok(Value::Null);
    }
    let mut stmt = conn.prepare(
        "SELECT a.id, a.start_time, a.distance_m, a.zeit_s, a.avg_heart_rate, a.elevation_gain_m,
                (SELECT d.umriss FROM activity_source_link l JOIN datei_auswertung d ON d.source = l.source AND d.external_id = l.external_id
                  WHERE l.activity_id = a.id AND d.umriss != '[]' ORDER BY l.neben LIMIT 1),
                e.stroke_rate_avg, e.drag_factor, a.source_sport
         FROM einheit a LEFT JOIN erg_detail e ON e.activity_id = a.id
         WHERE a.sport_type = ?1 AND a.distance_m BETWEEN ?2 * 0.8 AND ?2 * 1.25 ORDER BY a.start_time DESC",
    )?;
    struct Zeile {
        id: i64,
        start: String,
        m: f64,
        s: f64,
        puls: Option<f64>,
        hoehe: f64,
        umriss: Vec<(f64, f64)>,
        spm: Option<f64>,
        drag: Option<f64>,
        art: Option<String>,
    }
    let alle: Vec<Zeile> = stmt
        .query_map(params![a.sport_type, distanz], |r| {
            Ok(Zeile {
                id: r.get(0)?,
                start: r.get(1)?,
                m: r.get(2)?,
                s: r.get(3)?,
                puls: r.get(4)?,
                hoehe: r.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
                umriss: r.get::<_, Option<String>>(6)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                spm: r.get(7)?,
                drag: r.get(8)?,
                art: r.get(9)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let Some(ich) = alle.iter().find(|z| z.id == a.id) else { return Ok(Value::Null) };
    let zeile = |z: &&Zeile| json!({"id": z.id, "start_time": z.start, "distanz_m": z.m, "zeit_s": z.s, "puls": z.puls, "hoehenmeter": z.hoehe});
    let strecke: Vec<&Zeile> =
        alle.iter().filter(|z| z.id != a.id && (z.m / ich.m - 1.0).abs() <= 0.08 && gleiche_strecke(&ich.umriss, &z.umriss)).take(12).collect();
    if !strecke.is_empty() {
        return Ok(json!({"art": "strecke", "einheiten": strecke.iter().map(zeile).collect::<Vec<_>>()}));
    }
    let nah = |x: Option<f64>, y: Option<f64>, d: f64| x.zip(y).map_or(true, |(x, y)| (x - y).abs() <= d);
    let (ab, bis) = (ts(start - Duration::days(FORM_TAGE)), a.start_time.clone());
    let aehnlich: Vec<&Zeile> = alle
        .iter()
        .filter(|z| {
            z.id != a.id
                && z.start >= ab
                && z.start < bis
                && z.art == ich.art
                && if a.sport_type == "rowing" {
                    (z.s / ich.s - 1.0).abs() <= 0.2 && nah(z.spm, ich.spm, 2.0) && nah(z.drag, ich.drag, 10.0)
                } else {
                    (z.m / ich.m - 1.0).abs() <= 0.15 && (z.hoehe - ich.hoehe).abs() <= 0.3 * ich.hoehe.max(100.0)
                }
        })
        .take(6)
        .collect();
    Ok(if aehnlich.is_empty() { Value::Null } else { json!({"art": "aehnlich", "einheiten": aehnlich.iter().map(zeile).collect::<Vec<_>>()}) })
}

/// Seite einer Aktivitaet. `datei` ist der Verlauf aus der Originaldatei, wenn
/// es eine gibt.
pub fn ansicht(conn: &Connection, id: i64, datei: Option<&Verlauf>, jetzt: DateTime<Utc>) -> Result<Option<Value>, Error> {
    let Some(a) = load_activity(conn, id)? else { return Ok(None) };
    let start = DateTime::parse_from_rfc3339(&a.start_time).map(|t| t.with_timezone(&Utc)).unwrap_or(jetzt);
    let grund = conn.query_row(
        "SELECT a.name, a.duration_s, a.training_effect, a.source_master,
                (SELECT group_concat(DISTINCT l.source) FROM activity_source_link l WHERE l.activity_id = a.id),
                e.split_500m_s, e.avg_power_w, e.stroke_rate_avg, e.drag_factor, e.stroke_count,
                EXISTS (SELECT 1 FROM activity_source_link l JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id
                         WHERE l.activity_id = a.id AND o.path IS NOT NULL),
                a.ohne_uhrzeit
         FROM activity a LEFT JOIN erg_detail e ON e.activity_id = a.id WHERE a.id = ?1",
        [id],
        |r| {
            Ok(json!({
                "name": r.get::<_, Option<String>>(0)?, "gesamt_s": r.get::<_, f64>(1)?, "trainingseffekt": r.get::<_, Option<f64>>(2)?,
                "quelle": r.get::<_, String>(3)?, "quellen": r.get::<_, Option<String>>(4)?,
                "erg": {"split_s": r.get::<_, Option<f64>>(5)?, "watt": r.get::<_, Option<f64>>(6)?, "schlagzahl": r.get::<_, Option<f64>>(7)?,
                        "drag": r.get::<_, Option<f64>>(8)?, "zuege": r.get::<_, Option<i64>>(9)?},
                "hat_datei": r.get::<_, bool>(10)?, "ohne_uhrzeit": r.get::<_, bool>(11)?,
            }))
        },
    )?;
    let laufen = a.sport_type == "running";
    let rudern = a.sport_type == "rowing";
    let erg = if rudern { erg_verlauf(conn, id)? } else { Vec::new() };
    let punkte: &[Punkt] = if erg.is_empty() { datei.map_or(&[], |v| &v.punkte) } else { &erg };
    // Der Verlauf zaehlt nur, wenn er zur (evtl. korrigierten) Strecke passt.
    let passt = datei.filter(|v| a.distance_m.map_or(true, |d| d <= 0.0 || (v.distanz() / d - 1.0).abs() <= 0.02));

    let kennwerte = passt.map(|v| rechnen::kennwerte(v, laufen));
    let laenge = match a.sport_type.as_str() {
        "running" | "walking" | "hiking" | "sup" => Some(1000.0),
        "cycling" => Some(if a.distance_m.unwrap_or(0.0) > 60_000.0 { 10_000.0 } else { 5000.0 }),
        _ => None,
    };
    let abschnitte = passt.zip(laenge).map(|(v, l)| {
        let mut s = rechnen::abschnitte(v, l);
        if !laufen {
            s.iter_mut().for_each(|x| x.ebene_s_km = None);
        }
        s
    });
    let bestzeiten: Vec<Value> = if laufen {
        passt.map_or(Vec::new(), |v| {
            let strecken: Vec<f64> = std::iter::once(1000.0).chain(LAUF.iter().map(|l| l.1)).collect();
            rechnen::bestzeiten(v, &strecken)
                .iter()
                .map(|(m, s)| json!({"name": LAUF.iter().find(|l| l.1 == *m).map_or("1 km", |l| l.0), "distanz_m": m, "zeit_s": s}))
                .collect()
        })
    } else {
        Vec::new()
    };
    let einteilung = zonen::einteilung(conn, start)?;
    let puls: Vec<(f64, f64)> = rechnen::pulsverteilung(punkte).iter().map(|p| (p.0 as f64, p.1)).collect();
    let einteilung = einteilung.filter(|_| !puls.is_empty());

    let bewertung = evaluators::evaluate(conn, &a, jetzt)?;
    let anzahl_rudern: i64 = conn.query_row(
        "SELECT COUNT(*) FROM activity WHERE sport_type = 'rowing' AND start_time <= ?1 AND start_time >= ?2",
        [&a.start_time, &ts(start - Duration::days(BEST_TAGE))],
        |r| r.get(0),
    )?;
    let kraft = if a.sport_type == "strength" { uebungen(conn, &a, &ts(start - Duration::days(BEST_TAGE)))? } else { Vec::new() };
    let stuecke = if rudern { erg_stuecke(conn, id)? } else { Value::Null };
    let gemessen: f64 = puls.iter().map(|p| p.1).sum();
    let locker = einteilung.as_ref().filter(|_| gemessen >= 900.0).map(|e| e.locker(&puls) / gemessen);
    let tipps = match a.sport_type.as_str() {
        "rowing" => rudertipps(conn, &a, &grund["erg"], &erg, &stuecke, anzahl_rudern, locker, &ts(start - Duration::days(BEST_TAGE)))?,
        "running" => {
            let hm_km = a.elevation_gain_m.unwrap_or(0.0) / (a.distance_m.unwrap_or(0.0) / 1000.0).max(1.0);
            tipps::laufen(kennwerte.as_ref().and_then(|k| k.drift_pct), locker, hm_km)
        }
        "strength" => tipps::kraft(
            kraft.iter().any(|u| !u["kraft_kg"].is_null()),
            kraft.iter().any(|u| u["volumen_kg"].as_f64().unwrap_or(0.0) > 0.0),
        ),
        _ => Vec::new(),
    };
    let eigen = eigen::laden(conn, id)?;
    let rennen = match (eigen.goal_id, passt) {
        (Some(g), Some(v)) => renntag::vergleich(conn, g, v)?,
        _ => None,
    };
    let runden = passt.map(|v| &v.runden).filter(|r| r.len() > 1);
    let mut out = json!({
        "id": a.id, "start_time": a.start_time, "sport_type": a.sport_type, "art": sportart::bezeichnung(&a.sport_type, a.source_sport.as_deref()),
        "source_sport": a.source_sport, "zeit_s": a.duration_s, "distanz_m": a.distance_m, "hoehenmeter": a.elevation_gain_m,
        "kcal": a.calories_kcal, "puls": a.avg_heart_rate, "puls_max": a.max_heart_rate,
        "verlauf": rechnen::verdichten(punkte, BILDPUNKTE), "abschnitte": abschnitte, "runden": runden, "kennwerte": kennwerte,
        "bestzeiten": bestzeiten,
        "zonen": einteilung.map(|e| {
            let ab = e.grenzen(&a.sport_type);
            json!({"sekunden": zonen::verteilen(&puls, &ab), "hfmax": e.hfmax, "namen": e.namen(), "ab": ab})
        }),
        "erg_stuecke": stuecke,
        "uebungen": kraft, "aehnliche": aehnliche(conn, &a, start)?,
        "bewertung": bewertung.basis["bewertung"], "kopf": bewertung.basis["kopf"], "zielzeile": bewertung.basis["zielzeile"],
        "tipps": tipps, "eigen": eigen, "rennen": rennen,
    });
    if let (Value::Object(o), Value::Object(g)) = (&mut out, grund) {
        o.extend(g);
    }
    Ok(Some(out))
}
