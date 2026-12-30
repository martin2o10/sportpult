//! Zahlen fuer teilbare Bilder. Garmins `duration` zaehlt ohne Pausen, so wie
//! Garmin Connect die Zeit anzeigt. activity.duration_s ist dagegen die
//! Gesamtzeit mit Pausen und wuerde ein falsches Tempo ergeben.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Local, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::{Connection, Error, OptionalExtension};

/// Zeit ohne Pausen in Sekunden; nur fuer Aktivitaeten, deren Werte aus Garmin
/// stammen, sonst die gespeicherte Dauer.
const AKTIV: &str = "CASE WHEN a.source_master = 'garmin' THEN COALESCE((
        SELECT COALESCE(NULLIF(json_extract(p.payload, '$.duration'), 0), NULLIF(json_extract(p.payload, '$.summaryDTO.duration'), 0))
        FROM activity_source_link l JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
        WHERE l.activity_id = a.id AND l.source = 'garmin' LIMIT 1), a.duration_s) ELSE a.duration_s END";

/// Summe eines Tages in einer groben Sportart.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Tageswert {
    pub datum: NaiveDate,
    pub sport: String,
    pub anzahl: u32,
    pub dauer_s: f64,
    pub distanz_m: f64,
    pub hoehenmeter: f64,
    pub kcal: f64,
}

/// Alle Tage von `von` bis `bis` (beide eingeschlossen, Ortszeit) mit Training.
pub fn zeitraum(conn: &Connection, von: NaiveDate, bis: NaiveDate) -> Result<Vec<Tageswert>, Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT a.start_time, a.sport_type, {AKTIV}, COALESCE(a.distance_m, 0), COALESCE(a.elevation_gain_m, 0),
                COALESCE(a.calories_kcal, 0)
         FROM activity a WHERE a.start_time >= ?1 AND a.start_time < ?2"
    ))?;
    // Ein Tag Reserve auf beiden Seiten, weil start_time UTC ist.
    let grenze = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    let zeilen = stmt.query_map((grenze(von - Duration::days(1)), grenze(bis + Duration::days(2))), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            [r.get::<_, f64>(2)?, r.get(3)?, r.get(4)?, r.get(5)?],
        ))
    })?;
    let mut tage: BTreeMap<(NaiveDate, String), Tageswert> = BTreeMap::new();
    for z in zeilen {
        let (start, sport, [dauer, distanz, hoehe, kcal]) = z?;
        let Ok(t) = DateTime::parse_from_rfc3339(&start) else { continue };
        let datum = t.with_timezone(&Local).date_naive();
        if datum < von || datum > bis {
            continue;
        }
        let w = tage.entry((datum, sport.clone())).or_insert(Tageswert {
            datum,
            sport,
            anzahl: 0,
            dauer_s: 0.0,
            distanz_m: 0.0,
            hoehenmeter: 0.0,
            kcal: 0.0,
        });
        w.anzahl += 1;
        w.dauer_s += dauer;
        w.distanz_m += distanz;
        w.hoehenmeter += hoehe;
        w.kcal += kcal;
    }
    Ok(tage.into_values().collect())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Vergleichswert {
    pub id: i64,
    pub dauer_s: f64,
    pub distanz_m: f64,
}

/// Die Aktivitaet und bis zu `n - 1` fruehere derselben genauen Sportart,
/// aelteste zuerst. Der letzte Eintrag ist die Aktivitaet selbst.
pub fn vergleich(conn: &Connection, id: i64, n: u32) -> Result<Vec<Vergleichswert>, Error> {
    let bezug: Option<(String, String, Option<String>)> = conn
        .query_row("SELECT start_time, sport_type, source_sport FROM activity WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let Some((start, sport, genau)) = bezug else { return Ok(Vec::new()) };
    let mut stmt = conn.prepare(&format!(
        "SELECT a.id, {AKTIV}, COALESCE(a.distance_m, 0) FROM activity a
         WHERE a.id = ?1 OR (a.start_time < ?2 AND a.sport_type = ?3 AND a.source_sport IS ?4)
         ORDER BY a.id = ?1 DESC, a.start_time DESC LIMIT ?5"
    ))?;
    let mut out: Vec<Vergleichswert> = stmt
        .query_map((id, start, sport, genau, n), |r| {
            Ok(Vergleichswert { id: r.get(0)?, dauer_s: r.get(1)?, distanz_m: r.get(2)? })
        })?
        .collect::<Result<_, _>>()?;
    out.reverse();
    Ok(out)
}
