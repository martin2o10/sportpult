//! Zahlen fuer teilbare Bilder. Garmins `duration` zaehlt ohne Pausen, so wie
//! Garmin Connect die Zeit anzeigt. activity.duration_s ist dagegen die
//! Gesamtzeit mit Pausen und wuerde ein falsches Tempo ergeben.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Weekday};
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

/// Ein Kraftsatz mit den Angaben, die auf dem Bild stehen koennen.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Satz {
    /// None: Garmin hat die Uebung nicht erkannt.
    pub uebung: Option<String>,
    pub wdh: Option<i64>,
    pub kg: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Einheit {
    pub dauer_s: f64,
    pub schlagfrequenz: Option<f64>,
    /// Einheiten derselben Sportart in der Kalenderwoche und im Monat.
    pub in_woche: u32,
    pub in_monat: u32,
    pub saetze: Vec<Satz>,
}

/// Was die Aktivitaetenliste nicht enthaelt, fuer das Bild einer Einheit.
pub fn einheit(conn: &Connection, id: i64) -> Result<Option<Einheit>, Error> {
    let bezug: Option<(String, String, f64, Option<f64>)> = conn
        .query_row(
            &format!(
                "SELECT a.start_time, a.sport_type, {AKTIV}, e.stroke_rate_avg
                 FROM activity a LEFT JOIN erg_detail e ON e.activity_id = a.id WHERE a.id = ?1"
            ),
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((start, sport, dauer_s, schlagfrequenz)) = bezug else { return Ok(None) };
    let (mut in_woche, mut in_monat) = (0, 0);
    if let Ok(t) = DateTime::parse_from_rfc3339(&start) {
        let tag = t.with_timezone(&Local).date_naive();
        let montag = tag.week(Weekday::Mon).first_day();
        let monat = |d: NaiveDate| (d.year(), d.month());
        for w in zeitraum(conn, tag - Duration::days(31), tag + Duration::days(31))?.iter().filter(|w| w.sport == sport) {
            if w.datum.week(Weekday::Mon).first_day() == montag {
                in_woche += w.anzahl;
            }
            if monat(w.datum) == monat(tag) {
                in_monat += w.anzahl;
            }
        }
    }
    // Der Rohname der Quelle hat die richtige Gross- und Kleinschreibung.
    let mut stmt = conn.prepare(
        "SELECT COALESCE((SELECT x.raw_name FROM exercise_alias x WHERE x.exercise_id = s.exercise_id AND x.source = s.source LIMIT 1),
                         e.canonical_name), s.reps, s.weight_kg
         FROM strength_set s LEFT JOIN exercise e ON e.id = s.exercise_id
         WHERE s.activity_id = ?1 ORDER BY s.set_number, s.id",
    )?;
    let saetze = stmt
        .query_map([id], |r| Ok(Satz { uebung: r.get(0)?, wdh: r.get(1)?, kg: r.get(2)? }))?
        .collect::<Result<_, _>>()?;
    Ok(Some(Einheit { dauer_s, schlagfrequenz, in_woche, in_monat, saetze }))
}
