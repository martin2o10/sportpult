//! Wochenumfang je Sportart, fuer die Uebersicht und als Grundlage des Plans.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::Connection;

use sportpult_core::sportart::bezeichnung;

use crate::PlanFehler;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Umfang {
    /// Grobe Sportart (activity.sport_type), z. B. fuer die Farbe.
    pub sport: String,
    pub anzahl: u32,
    pub dauer_s: f64,
    pub distanz_m: f64,
    pub hoehenmeter: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Woche {
    pub montag: NaiveDate,
    pub dauer_s: f64,
    /// Schluessel ist der deutsche Name, z. B. "Gravel".
    pub je_sportart: BTreeMap<String, Umfang>,
}

pub fn montag(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// Die letzten `n` Wochen bis `heute`, aelteste zuerst, leere Wochen inklusive.
/// `ohne_strava` laesst Aktivitaeten weg, die nur aus Strava stammen: der
/// Strava-API-Vertrag verbietet die Weitergabe an KI-Modelle.
pub fn uebersicht(
    conn: &Connection,
    heute: NaiveDate,
    n: i64,
    ohne_strava: bool,
) -> Result<Vec<Woche>, PlanFehler> {
    let start = montag(heute) - Duration::weeks(n - 1);
    let mut wochen: Vec<Woche> = (0..n)
        .map(|i| Woche { montag: start + Duration::weeks(i), dauer_s: 0.0, je_sportart: BTreeMap::new() })
        .collect();
    let mut stmt = conn.prepare(
        "SELECT start_time, sport_type, duration_s, distance_m, elevation_gain_m, source_sport FROM activity
         WHERE start_time >= ?1 AND (?2 = 0 OR source_master <> 'strava')",
    )?;
    // Ein Tag Reserve, weil start_time UTC ist, die Woche aber Ortszeit.
    let ab = (start - Duration::days(1)).format("%Y-%m-%d").to_string();
    let zeilen = stmt.query_map((ab, ohne_strava), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, Option<f64>>(3)?,
            r.get::<_, Option<f64>>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    for z in zeilen {
        let (t, sport, dauer, distanz, hoehe, genau) = z?;
        let Ok(t) = DateTime::parse_from_rfc3339(&t) else { continue };
        let tag = t.with_timezone(&Local).date_naive();
        let i = (montag(tag) - start).num_weeks();
        if tag < start || i >= n {
            continue;
        }
        let w = &mut wochen[i as usize];
        w.dauer_s += dauer;
        let u = w.je_sportart.entry(bezeichnung(&sport, genau.as_deref())).or_default();
        u.sport = sport;
        u.anzahl += 1;
        u.dauer_s += dauer;
        u.distanz_m += distanz.unwrap_or(0.0);
        u.hoehenmeter += hoehe.unwrap_or(0.0);
    }
    Ok(wochen)
}
