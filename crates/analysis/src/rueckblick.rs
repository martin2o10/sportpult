//! Rueckblick auf die Jahre: Summen, Sportarten, Monate, das Laengste.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Local, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::{Connection, Error};


#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Sport {
    pub sport: String,
    pub einheiten: u32,
    pub zeit_s: f64,
    pub distanz_m: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rekord {
    pub id: i64,
    pub sport: String,
    pub datum: NaiveDate,
    pub wert: f64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Jahr {
    pub jahr: i32,
    pub einheiten: u32,
    pub zeit_s: f64,
    pub distanz_m: f64,
    pub hoehenmeter: f64,
    /// Verschiedene Tage mit Training
    pub tage: u32,
    /// Meiste Wochen in Folge mit mindestens einer Einheit
    pub wochen_am_stueck: u32,
    pub monate_s: [f64; 12],
    /// Nach Zeit, das Meiste zuerst
    pub sportarten: Vec<Sport>,
    pub laengster_lauf: Option<Rekord>,
    pub laengste_einheit: Option<Rekord>,
    /// Im laufenden Jahr der Vorjahreswert bis zum selben Tag, sonst das ganze Vorjahr.
    pub vorher_s: Option<f64>,
}

/// Hoechstens zehn Jahre, das neueste zuerst.
pub fn jahre(conn: &Connection, heute: NaiveDate) -> Result<Vec<Jahr>, Error> {
    let ab = format!("{}-12-30", heute.year() - 11);
    let zeilen: Vec<(i64, String, String, f64, f64, f64)> = conn
        .prepare("SELECT id, start_time, sport_type, zeit_s, COALESCE(distance_m, 0), COALESCE(elevation_gain_m, 0) FROM einheit WHERE start_time >= ?1 ORDER BY start_time")?
        .query_map([ab], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<Result<_, _>>()?;
    let mut je: BTreeMap<i32, (Jahr, BTreeMap<String, Sport>, Vec<NaiveDate>)> = BTreeMap::new();
    let mut bis_heute: BTreeMap<i32, f64> = BTreeMap::new();
    for (id, start, sport, zeit, m, hm) in zeilen {
        let Ok(t) = DateTime::parse_from_rfc3339(&start) else { continue };
        let datum = t.with_timezone(&Local).date_naive();
        if datum.year() <= heute.year() - 10 || datum > heute {
            continue;
        }
        let (j, sportarten, tage) = je.entry(datum.year()).or_default();
        j.jahr = datum.year();
        j.einheiten += 1;
        j.zeit_s += zeit;
        j.distanz_m += m;
        j.hoehenmeter += hm;
        j.monate_s[datum.month0() as usize] += zeit;
        tage.push(datum);
        if (datum.month(), datum.day()) <= (heute.month(), heute.day()) {
            *bis_heute.entry(datum.year()).or_default() += zeit;
        }
        let s = sportarten.entry(sport.clone()).or_insert_with(|| Sport { sport: sport.clone(), ..Default::default() });
        s.einheiten += 1;
        s.zeit_s += zeit;
        s.distanz_m += m;
        let besser = |alt: &Option<Rekord>, w: f64| w > 0.0 && alt.as_ref().is_none_or(|a| w > a.wert);
        if sport == "running" && besser(&j.laengster_lauf, m) {
            j.laengster_lauf = Some(Rekord { id, sport: sport.clone(), datum, wert: m });
        }
        if besser(&j.laengste_einheit, zeit) {
            j.laengste_einheit = Some(Rekord { id, sport, datum, wert: zeit });
        }
    }
    let summen: BTreeMap<i32, f64> = je.iter().map(|(k, v)| (*k, v.0.zeit_s)).collect();
    let mut out: Vec<Jahr> = je
        .into_values()
        .map(|(mut j, sportarten, mut tage)| {
            j.sportarten = sportarten.into_values().collect();
            j.sportarten.sort_by(|a, b| b.zeit_s.total_cmp(&a.zeit_s));
            tage.dedup();
            j.tage = tage.len() as u32;
            j.wochen_am_stueck = am_stueck(&tage);
            j.vorher_s = if j.jahr == heute.year() { bis_heute.get(&(j.jahr - 1)) } else { summen.get(&(j.jahr - 1)) }.copied().filter(|s| *s > 0.0);
            j
        })
        .collect();
    out.reverse();
    Ok(out)
}

fn am_stueck(tage: &[NaiveDate]) -> u32 {
    let mut wochen: Vec<i64> = tage.iter().map(|t| (*t - chrono::Duration::days(t.weekday().num_days_from_monday() as i64)).num_days_from_ce() as i64 / 7).collect();
    wochen.dedup();
    let (mut best, mut lauf) = (0, 0);
    for (i, w) in wochen.iter().enumerate() {
        lauf = if i > 0 && wochen[i - 1] + 1 == *w { lauf + 1 } else { 1 };
        best = best.max(lauf);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use sportpult_core::db;

    #[test]
    fn jahre_mit_vergleich_zum_selben_tag() {
        let conn = db::open_in_memory().unwrap();
        for (t, sport, s, m) in [("2014-05-05", "running", 100.0, 1.0), ("2025-02-03", "running", 3600.0, 10000.0), ("2025-02-10", "rowing", 1800.0, 6000.0), ("2025-02-17", "running", 5400.0, 15000.0), ("2025-11-03", "strength", 3000.0, 0.0), ("2026-02-02", "running", 1200.0, 4000.0)] {
            conn.execute("INSERT INTO activity (start_time, duration_s, sport_type, source_master, distance_m) VALUES (?1, ?2, ?3, 'garmin', ?4)", (format!("{t}T10:00:00Z"), s, sport, m)).unwrap();
        }
        let j = jahre(&conn, NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()).unwrap();
        assert_eq!(j.iter().map(|x| x.jahr).collect::<Vec<_>>(), [2026, 2025]);
        assert_eq!(j[0].vorher_s, Some(10800.0));
        assert_eq!((j[1].einheiten, j[1].tage, j[1].wochen_am_stueck), (4, 4, 3));
        assert_eq!(j[1].sportarten[0].sport, "running");
        assert_eq!(j[1].laengster_lauf.as_ref().unwrap().wert, 15000.0);
        assert_eq!(j[1].monate_s[1], 10800.0);
    }
}
