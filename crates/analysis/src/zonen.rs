//! Pulszonen und Trainingsbelastung. Grenzen nach der norwegischen Skala
//! [Olympiatoppen 2024], Belastung nach Edwards: Minuten mal Zonennummer.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sportpult_core::rusqlite::{Connection, Error};

use crate::evaluators::ts;

/// (Name, untere Grenze in Anteil der maximalen Herzfrequenz)
pub const ZONEN: [(&str, f64); 5] = [("Sehr locker", 0.0), ("Locker", 0.72), ("Zügig", 0.82), ("Hart", 0.87), ("Sehr hart", 0.92)];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hfmax {
    pub wert: f64,
    /// true: selbst eingetragen, sonst aus den Aufzeichnungen geschaetzt
    pub eigene_angabe: bool,
}

/// Maximale Herzfrequenz: eigene Angabe im Profil, sonst der zweithoechste
/// Hoechstwert der letzten zwei Jahre. Der allerhoechste ist oft ein
/// Messfehler. Unter zehn Einheiten mit Puls gibt es keine Schaetzung.
pub fn hfmax(conn: &Connection, heute: DateTime<Utc>) -> Result<Option<Hfmax>, Error> {
    let profil: Option<String> = conn.query_row("SELECT value FROM app_meta WHERE key = 'training_profile'", [], |r| r.get(0)).ok();
    if let Some(w) = profil.and_then(|p| serde_json::from_str::<Value>(&p).ok()).and_then(|v| v["hfmax"].as_f64()) {
        return Ok(Some(Hfmax { wert: w, eigene_angabe: true }));
    }
    let mut werte: Vec<f64> = conn
        .prepare("SELECT max_heart_rate FROM activity a WHERE NOT EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = a.id AND p.art = 'puls_max' AND COALESCE(p.antwort, 'nicht') = 'nicht') AND start_time >= ?1 AND max_heart_rate BETWEEN 100 AND 225 ORDER BY max_heart_rate DESC")?
        .query_map([ts(heute - Duration::days(730))], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let genug = werte.len() >= 10;
    werte.truncate(2);
    Ok(werte.last().copied().filter(|w| genug && *w >= 140.0).map(|wert| Hfmax { wert, eigene_angabe: false }))
}

pub fn zone(puls: f64, hfmax: f64) -> usize {
    ZONEN.iter().rposition(|z| puls / hfmax >= z.1).unwrap_or(0)
}

/// Sekunden je Zone.
pub fn verteilen(puls: &[(f64, f64)], hfmax: f64) -> [f64; 5] {
    let mut z = [0.0; 5];
    for (p, s) in puls {
        z[zone(*p, hfmax)] += s;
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

/// Belastung einer Einheit.
/// Anteil der Zeit in den beiden unteren Zonen in den `tage` bis einschliesslich
/// dieser Einheit. None, wenn dafuer zu wenig Puls aufgezeichnet ist.
pub fn anteil_locker(conn: &Connection, start: DateTime<Utc>, sport: &[&str], tage: i64) -> Result<Option<f64>, Error> {
    let Some(h) = hfmax(conn, start)? else { return Ok(None) };
    let (ab, bis) = (ts(start - Duration::days(tage)), ts(start + Duration::seconds(1)));
    let puls = pulsverteilungen(conn, &ab, &bis)?;
    let einheiten: Vec<(i64, String, f64)> = conn
        .prepare("SELECT id, sport_type, zeit_s FROM einheit WHERE start_time > ?1 AND start_time < ?2")?
        .query_map([&ab, &bis], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let (mut z, mut zeit) = ([0.0; 5], 0.0);
    for (id, _, s) in einheiten.iter().filter(|e| sport.contains(&e.1.as_str())) {
        zeit += s;
        if let Some(p) = puls.get(id) {
            z.iter_mut().zip(verteilen(p, h.wert)).for_each(|(a, b)| *a += b);
        }
    }
    let gemessen: f64 = z.iter().sum();
    Ok((gemessen >= 3600.0 && gemessen >= 0.6 * zeit).then(|| (z[0] + z[1]) / gemessen))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Last {
    pub punkte: f64,
    /// Ohne Puls und ohne eigene Angabe nur aus der Dauer geschaetzt.
    pub geschaetzt: bool,
}

/// Edwards: Minuten x Zone. Ohne Verlauf zaehlt der mittlere Puls, ohne Puls die
/// eigene Angabe zur Anstrengung (1-10, halbiert auf dieselbe Skala), sonst die
/// Dauer wie eine lockere Einheit.
pub fn last(dauer_s: f64, puls: Option<&[(f64, f64)]>, mittel: Option<f64>, anstrengung: Option<f64>, hfmax: Option<f64>) -> Last {
    let min = dauer_s / 60.0;
    let punkte = |f: f64| Last { punkte: min * f, geschaetzt: false };
    match (hfmax, puls, mittel, anstrengung) {
        (Some(h), Some(p), ..) if p.iter().map(|x| x.1).sum::<f64>() >= 0.5 * dauer_s => {
            let z = verteilen(p, h);
            Last { punkte: z.iter().enumerate().map(|(i, s)| s / 60.0 * (i + 1) as f64).sum(), geschaetzt: false }
        }
        (Some(h), _, Some(m), _) => punkte((zone(m, h) + 1) as f64),
        (_, _, _, Some(a)) => punkte(a / 2.0),
        _ => Last { punkte: min * 2.0, geschaetzt: true },
    }
}
