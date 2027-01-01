//! Pulszonen nach der norwegischen Skala [Olympiatoppen 2024] und was der
//! Rechenkern ueber den Nutzer wissen muss.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sportpult_core::rusqlite::{Connection, Error};
use sportpult_rechenkern::{puls, Koerper};

use crate::evaluators::{median, ts};

/// (Name, untere Grenze in Anteil der maximalen Herzfrequenz)
pub const ZONEN: [(&str, f64); 5] = [("Sehr locker", 0.0), ("Locker", 0.72), ("Zügig", 0.82), ("Hart", 0.87), ("Sehr hart", 0.92)];

/// Name der Zonen, wenn die Grenzen aus Garmin kommen. Die Uhr zeigt Nummern.
pub const GARMIN_NAMEN: [&str; 5] = ["Zone 1", "Zone 2", "Zone 3", "Zone 4", "Zone 5"];

/// Bis hierhin gilt Training als locker, egal wie die Zonen eingeteilt sind. Auf
/// diese Grenze bezieht sich der uebliche Anteil von 70 bis 90 %.
const LOCKER_BIS: f64 = ZONEN[2].1;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hfmax {
    pub wert: f64,
    /// "eigen" (im Profil eingetragen), "garmin" oder "geschaetzt"
    pub herkunft: &'static str,
}

/// Pulszonen einer Sportart, wie sie in Garmin eingestellt sind.
#[derive(Debug, Clone, Deserialize, PartialEq)]
struct GarminZonen {
    sport: String,
    max: f64,
    ab: [f64; 5],
}

/// Maximale Herzfrequenz und Zonengrenzen, auf die sich alles bezieht.
#[derive(Debug, Clone, PartialEq)]
pub struct Einteilung {
    pub hfmax: Hfmax,
    garmin: Vec<GarminZonen>,
}

impl Einteilung {
    pub fn aus_garmin(&self) -> bool {
        !self.garmin.is_empty()
    }

    /// Untergrenzen in Schlaegen pro Minute.
    pub fn grenzen(&self, sport: &str) -> [f64; 5] {
        let name = match sport {
            "running" => "RUNNING",
            "cycling" => "CYCLING",
            _ => "DEFAULT",
        };
        waehlen(&self.garmin, name).map_or_else(|| ZONEN.map(|z| z.1 * self.hfmax.wert), |z| z.ab)
    }

    pub fn namen(&self) -> [&'static str; 5] {
        if self.aus_garmin() { GARMIN_NAMEN } else { ZONEN.map(|z| z.0) }
    }

    /// Sekunden im lockeren Bereich.
    pub fn locker(&self, puls: &[(f64, f64)]) -> f64 {
        puls.iter().filter(|p| p.0 / self.hfmax.wert < LOCKER_BIS).map(|p| p.1).sum()
    }
}

fn waehlen<'a>(z: &'a [GarminZonen], sport: &str) -> Option<&'a GarminZonen> {
    z.iter().find(|z| z.sport == sport).or_else(|| z.iter().find(|z| z.sport == "DEFAULT")).or(z.first())
}

fn meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| r.get(0)).ok()
}

fn garmin(conn: &Connection) -> Vec<GarminZonen> {
    meta(conn, "garmin_pulszonen").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Maximale Herzfrequenz laut Garmin.
pub fn garmin_hfmax(conn: &Connection) -> Option<f64> {
    waehlen(&garmin(conn), "DEFAULT").map(|z| z.max)
}

/// Die eigene Angabe im Profil gilt zuerst, dann Garmin, dann die Schaetzung.
pub fn einteilung(conn: &Connection, heute: DateTime<Utc>) -> Result<Option<Einteilung>, Error> {
    let eigen = meta(conn, "training_profile").and_then(|p| serde_json::from_str::<Value>(&p).ok()).and_then(|v| v["hfmax"].as_f64());
    if let Some(wert) = eigen {
        return Ok(Some(Einteilung { hfmax: Hfmax { wert, herkunft: "eigen" }, garmin: Vec::new() }));
    }
    if let Some(wert) = garmin_hfmax(conn) {
        return Ok(Some(Einteilung { hfmax: Hfmax { wert, herkunft: "garmin" }, garmin: garmin(conn) }));
    }
    Ok(geschaetzt(conn, heute)?.map(|wert| Einteilung { hfmax: Hfmax { wert, herkunft: "geschaetzt" }, garmin: Vec::new() }))
}

/// Schaetzung aus den Hoechstwerten des letzten Jahres, bei zu wenigen Einheiten
/// aus zwei Jahren.
pub fn geschaetzt(conn: &Connection, heute: DateTime<Utc>) -> Result<Option<f64>, Error> {
    let werte: Vec<(String, f64)> = conn
        .prepare("SELECT start_time, max_heart_rate FROM activity a WHERE NOT EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = a.id AND p.art = 'puls_max' AND COALESCE(p.antwort, 'nicht') = 'nicht') AND start_time >= ?1 AND max_heart_rate IS NOT NULL")?
        .query_map([ts(heute - Duration::days(730))], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let seit = |tage: i64| {
        let ab = ts(heute - Duration::days(tage));
        puls::hfmax(&werte.iter().filter(|w| w.0 >= ab).map(|w| w.1).collect::<Vec<_>>())
    };
    Ok(seit(365).or_else(|| seit(730)))
}

/// Angaben fuer den Rechenkern. Der Ruhepuls ist der mittlere der letzten 60 Tage.
pub fn koerper(conn: &Connection, heute: DateTime<Utc>, e: Option<&Einteilung>) -> Result<Koerper, Error> {
    let ab = (heute - Duration::days(60)).date_naive().to_string();
    let ruhe: Vec<f64> = conn
        .prepare("SELECT zahl FROM gesundheit_tag WHERE wert = 'ruhepuls' AND datum >= ?1 AND zahl BETWEEN 25 AND 110")?
        .query_map([ab], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(Koerper { hfmax: e.map(|e| e.hfmax.wert), ruhepuls: median(&ruhe), gewicht_kg: None })
}

fn zone(puls: f64, grenzen: &[f64; 5]) -> usize {
    grenzen.iter().rposition(|g| puls >= *g).unwrap_or(0)
}

/// Sekunden je Zone.
pub fn verteilen(puls: &[(f64, f64)], grenzen: &[f64; 5]) -> [f64; 5] {
    let mut z = [0.0; 5];
    for (p, s) in puls {
        z[zone(*p, grenzen)] += s;
    }
    z
}

/// Pulsverteilung [(Puls, Sekunden)] je Aktivitaet, aus Originaldateien oder
/// den Schlagdaten des Ruderergometers.
pub fn pulsverteilungen(conn: &Connection, ab: &str, bis: &str) -> Result<BTreeMap<i64, Vec<(f64, f64)>>, Error> {
    let mut out: BTreeMap<i64, Vec<(f64, f64)>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT a.id, d.puls FROM activity a JOIN activity_source_link l ON l.activity_id = a.id
         JOIN datei_auswertung d ON d.source = l.source AND d.external_id = l.external_id
         WHERE a.start_time >= ?1 AND a.start_time < ?2 AND d.puls != '[]' ORDER BY l.neben DESC, l.id DESC",
    )?;
    for z in stmt.query_map([ab, bis], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (id, json) = z?;
        if let Ok(p) = serde_json::from_str(&json) {
            out.insert(id, p);
        }
    }
    let mut stmt = conn.prepare(
        "SELECT s.activity_id, s.value, julianday(s.ts) * 86400 FROM activity_samples s JOIN activity a ON a.id = s.activity_id
         WHERE a.start_time >= ?1 AND a.start_time < ?2 AND s.field = 'erg_hr' AND s.ts IS NOT NULL ORDER BY s.activity_id, s.seq",
    )?;
    let zeilen: Vec<(i64, f64, f64)> =
        stmt.query_map([ab, bis], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut erg: BTreeMap<i64, Vec<(f64, f64)>> = BTreeMap::new();
    for w in zeilen.windows(2) {
        let dt = w[1].2 - w[0].2;
        if w[0].0 == w[1].0 && dt > 0.0 && dt <= sportpult_verlauf::rechnen::PAUSE_S {
            erg.entry(w[0].0).or_default().push((w[1].1, dt));
        }
    }
    for (id, p) in erg {
        out.entry(id).or_insert(p);
    }
    Ok(out)
}

/// Anteil der lockeren Zeit in den `tage` bis einschliesslich
/// dieser Einheit. None, wenn dafuer zu wenig Puls aufgezeichnet ist.
pub fn anteil_locker(conn: &Connection, start: DateTime<Utc>, sport: &[&str], tage: i64) -> Result<Option<f64>, Error> {
    let Some(e) = einteilung(conn, start)? else { return Ok(None) };
    let (ab, bis) = (ts(start - Duration::days(tage)), ts(start + Duration::seconds(1)));
    let puls = pulsverteilungen(conn, &ab, &bis)?;
    let einheiten: Vec<(i64, String, f64)> = conn
        .prepare("SELECT id, sport_type, zeit_s FROM einheit WHERE start_time > ?1 AND start_time < ?2")?
        .query_map([&ab, &bis], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let (mut locker, mut gemessen, mut zeit) = (0.0, 0.0, 0.0);
    for (id, _, s) in einheiten.iter().filter(|e| sport.contains(&e.1.as_str())) {
        zeit += s;
        if let Some(p) = puls.get(id) {
            locker += e.locker(p);
            gemessen += p.iter().map(|x| x.1).sum::<f64>();
        }
    }
    Ok((gemessen >= 3600.0 && gemessen >= 0.6 * zeit).then(|| locker / gemessen))
}
