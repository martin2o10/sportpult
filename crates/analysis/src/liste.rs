//! Aktivitaetenliste mit Suche und Filtern.

use chrono::Datelike;
use serde::Deserialize;
use serde_json::{json, Value};
use sportpult_core::rusqlite::{Connection, Error};
use sportpult_core::sportart::bezeichnung;

const MONATE: [&str; 12] =
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub id: Option<i64>,
    pub sport: Option<String>,
    /// Alle Woerter muessen vorkommen: in Name, Sportart, Notiz, Uebungen oder Datum.
    pub text: String,
    /// Tage als JJJJ-MM-TT, beide eingeschlossen
    pub von: Option<String>,
    pub bis: Option<String>,
    pub min_km: Option<f64>,
    pub max_km: Option<f64>,
    pub min_minuten: Option<f64>,
    pub wettkampf: bool,
    /// "datum" (Vorgabe), "strecke", "dauer", "hoehenmeter"
    pub sortierung: String,
    pub limit: usize,
    pub offset: usize,
}

struct Kurz {
    id: i64,
    zeit: f64,
    distanz: f64,
    hoehe: f64,
}

/// Liefert {total, distance_m, duration_s, elevation_gain_m, items}. Die Summen
/// gelten fuer alle Treffer, nicht nur fuer die gezeigte Seite.
pub fn suche(conn: &Connection, f: &Filter) -> Result<Value, Error> {
    let woerter: Vec<String> = f.text.split_whitespace().map(str::to_lowercase).collect();
    let mut stmt = conn.prepare(
        "SELECT a.id, a.zeit_s, a.distance_m, a.elevation_gain_m, a.sport_type, a.source_sport, a.name, a.start_time, w.notiz,
                CASE WHEN ?6 THEN (SELECT group_concat(DISTINCT e.canonical_name) FROM strength_set s JOIN exercise e ON e.id = s.exercise_id WHERE s.activity_id = a.id) END
         FROM einheit a LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id
         WHERE (?1 IS NULL OR a.id = ?1) AND (?2 IS NULL OR a.sport_type = ?2)
           AND (?3 IS NULL OR substr(datetime(a.start_time, 'localtime'), 1, 10) >= ?3)
           AND (?4 IS NULL OR substr(datetime(a.start_time, 'localtime'), 1, 10) <= ?4)
           AND (NOT ?5 OR w.wettkampf = 1)
         ORDER BY a.start_time DESC",
    )?;
    let leer = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
    let mut rows = stmt.query((f.id, leer(&f.sport), leer(&f.von), leer(&f.bis), f.wettkampf, !woerter.is_empty()))?;
    let mut treffer: Vec<Kurz> = Vec::new();
    while let Some(r) = rows.next()? {
        let k = Kurz {
            id: r.get(0)?,
            zeit: r.get(1)?,
            distanz: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            hoehe: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
        };
        if f.min_km.is_some_and(|m| k.distanz < m * 1000.0)
            || f.max_km.is_some_and(|m| k.distanz > m * 1000.0)
            || f.min_minuten.is_some_and(|m| k.zeit < m * 60.0)
        {
            continue;
        }
        if !woerter.is_empty() {
            let sport: String = r.get(4)?;
            let start: String = r.get(7)?;
            let mut heu = bezeichnung(&sport, r.get::<_, Option<String>>(5)?.as_deref());
            for i in [6, 8, 9] {
                heu.push('\n');
                heu.push_str(&r.get::<_, Option<String>>(i)?.unwrap_or_default());
            }
            heu.push('\n');
            if let Some(t) = crate::text::ortstag(&start) {
                heu.push_str(&format!("{} {} {}", t.format("%d.%m.%Y"), MONATE[t.month0() as usize], t.year()));
            }
            let heu = heu.to_lowercase();
            if !woerter.iter().all(|w| heu.contains(w.as_str())) {
                continue;
            }
        }
        treffer.push(k);
    }
    drop(rows);
    let nach: Option<fn(&Kurz) -> f64> = match f.sortierung.as_str() {
        "strecke" => Some(|k| k.distanz),
        "dauer" => Some(|k| k.zeit),
        "hoehenmeter" => Some(|k| k.hoehe),
        _ => None,
    };
    if let Some(nach) = nach {
        treffer.sort_by(|a, b| nach(b).total_cmp(&nach(a)));
    }
    let summe = |w: fn(&Kurz) -> f64| treffer.iter().map(w).sum::<f64>();
    let mut stmt = conn.prepare(
        "SELECT a.start_time, a.sport_type, a.source_master, a.distance_m, a.zeit_s, a.calories_kcal, a.name, a.avg_heart_rate,
                a.elevation_gain_m, a.source_sport,
                (SELECT COUNT(*) > 0 AND SUM(missing_since IS NULL) = 0 FROM activity_source_link l WHERE l.activity_id = a.id),
                x.verdict, x.basis, e.avg_power_w, e.stroke_rate_avg,
                (SELECT COUNT(*) FROM strength_set s WHERE s.activity_id = a.id),
                (SELECT SUM(s.weight_kg * s.reps) FROM strength_set s WHERE s.activity_id = a.id AND s.fraglich = 0),
                (SELECT COUNT(DISTINCT s.exercise_id) FROM strength_set s WHERE s.activity_id = a.id),
                w.gefuehl, w.anstrengung, w.notiz, COALESCE(w.wettkampf, 0), a.ohne_uhrzeit
         FROM einheit a
         LEFT JOIN erg_detail e ON e.activity_id = a.id
         LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id
         LEFT JOIN activity_analysis x ON x.id = (SELECT MAX(id) FROM activity_analysis y WHERE y.activity_id = a.id AND y.superseded_by IS NULL)
         WHERE a.id = ?1",
    )?;
    let items: Vec<Value> = treffer
        .iter()
        .skip(f.offset)
        .take(f.limit.clamp(1, 500))
        .map(|k| {
            stmt.query_row([k.id], |r| {
                let sport: String = r.get(1)?;
                Ok(json!({
                    "id": k.id,
                    "start_time": r.get::<_, String>(0)?,
                    "sport_name": bezeichnung(&sport, r.get::<_, Option<String>>(9)?.as_deref()),
                    "sport_type": sport,
                    "source_master": r.get::<_, String>(2)?,
                    "distance_m": r.get::<_, Option<f64>>(3)?,
                    "duration_s": r.get::<_, f64>(4)?,
                    "calories_kcal": r.get::<_, Option<f64>>(5)?,
                    "name": r.get::<_, Option<String>>(6)?,
                    "avg_heart_rate": r.get::<_, Option<f64>>(7)?,
                    "elevation_gain_m": r.get::<_, Option<f64>>(8)?,
                    "missing": r.get::<_, bool>(10)?,
                    "verdict": r.get::<_, Option<String>>(11)?,
                    "basis": r.get::<_, Option<String>>(12)?.and_then(|b| serde_json::from_str::<Value>(&b).ok()),
                    "watt": r.get::<_, Option<f64>>(13)?,
                    "stroke_rate": r.get::<_, Option<f64>>(14)?,
                    "sets": r.get::<_, i64>(15)?,
                    "volume_kg": r.get::<_, Option<f64>>(16)?,
                    "exercises": r.get::<_, i64>(17)?,
                    "gefuehl": r.get::<_, Option<i64>>(18)?,
                    "anstrengung": r.get::<_, Option<i64>>(19)?,
                    "notiz": r.get::<_, Option<String>>(20)?,
                    "wettkampf": r.get::<_, bool>(21)?,
                    "ohne_uhrzeit": r.get::<_, bool>(22)?,
                }))
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(json!({
        "total": treffer.len(),
        "distance_m": summe(|k| k.distanz),
        "duration_s": summe(|k| k.zeit),
        "elevation_gain_m": summe(|k| k.hoehe),
        "items": items,
    }))
}
