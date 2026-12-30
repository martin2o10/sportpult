//! Wettkampfstrecke zu einem Ziel: Hoehenprofil, Renneinteilung mit
//! gleichmaessiger Anstrengung [Minetti 2002] und Vergleich nach dem Rennen.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection, Error, OptionalExtension};
use sportpult_verlauf::strecke::{self, Strecke};
use sportpult_verlauf::{rechnen, Verlauf};

use crate::ziele::ZielFehler;
use crate::prognose;

/// Laenge eines Rennabschnitts, damit es uebersichtlich bleibt.
fn laenge(distanz_m: f64) -> f64 {
    if distanz_m > 15_000.0 { 5000.0 } else { 1000.0 }
}

pub fn speichern(conn: &Connection, goal_id: i64, datei: &str, gpx: &str) -> Result<Strecke, ZielFehler> {
    let s = strecke::aus_gpx(gpx).map_err(|e| ZielFehler::Eingabe(e.to_string()))?;
    conn.execute(
        "INSERT OR REPLACE INTO ziel_strecke (goal_id, datei, strecke) VALUES (?1, ?2, ?3)",
        params![goal_id, datei, serde_json::to_string(&s).unwrap_or_default()],
    )?;
    Ok(s)
}

pub fn entfernen(conn: &Connection, goal_id: i64) -> Result<(), Error> {
    conn.execute("DELETE FROM ziel_strecke WHERE goal_id = ?1", [goal_id])?;
    Ok(())
}

pub fn laden(conn: &Connection, goal_id: i64) -> Result<Option<Strecke>, Error> {
    let json: Option<String> =
        conn.query_row("SELECT strecke FROM ziel_strecke WHERE goal_id = ?1", [goal_id], |r| r.get(0)).optional()?;
    Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
}

struct Ziel {
    zeit_s: Option<f64>,
    distanz_m: Option<f64>,
    laufen: bool,
}

fn ziel(conn: &Connection, id: i64) -> Result<Option<Ziel>, Error> {
    conn.query_row("SELECT metric, target_value, config, sport_type FROM goals WHERE id = ?1", [id], |r| {
        let cfg: Option<String> = r.get(2)?;
        Ok(Ziel {
            zeit_s: if r.get::<_, Option<String>>(0)?.as_deref() == Some("time_s") { r.get(1)? } else { None },
            distanz_m: cfg.and_then(|c| serde_json::from_str::<Value>(&c).ok()).and_then(|v| v["distance_m"].as_f64()),
            laufen: r.get::<_, Option<String>>(3)?.map_or(true, |s| s == "running"),
        })
    })
    .optional()
}

/// Strecke, Hoehenprofil und Einteilung fuer die Anzeige. Ohne Zielzeit wird
/// mit der Prognose aus der aktuellen Form gerechnet.
pub fn ansicht(conn: &Connection, goal_id: i64, heute: DateTime<Utc>) -> Result<Option<Value>, Error> {
    let (Some(s), Some(z)) = (laden(conn, goal_id)?, ziel(conn, goal_id)?) else { return Ok(None) };
    let distanz = passende_distanz(&z, &s);
    let (zeit, aus_prognose) = match z.zeit_s {
        Some(t) => (Some(t), false),
        None if z.laufen => (prognose::berechnen(conn, distanz, heute)?.map(|p| p.realistisch_s.map_or(p.rechnerisch_s, |r| r.0)), true),
        None => (None, false),
    };
    // Die Umrechnung von Steigungen gilt nur fuers Laufen.
    let einteilung = zeit.filter(|_| z.laufen).map(|t| strecke::einteilung(&s, t, Some(distanz), laenge(distanz)));
    let schritt = (s.punkte.len() / 500).max(1);
    let letzte = s.punkte.len() - 1;
    let punkte: Vec<_> = s.punkte.iter().enumerate().filter(|(i, _)| i % schritt == 0 || *i == letzte).map(|(_, p)| p).collect();
    Ok(Some(json!({
        "name": s.name, "distanz_m": s.distanz_m, "auf_m": s.auf_m, "ab_m": s.ab_m, "punkte": punkte,
        "zielzeit_s": zeit, "aus_prognose": aus_prognose, "einteilung": einteilung,
        "abweichung": z.distanz_m.map(|m| (s.distanz_m / m - 1.0) * 100.0).filter(|p| p.abs() > 5.0),
    })))
}

/// Ausgeschriebene Distanz, wenn die Datei dazu passt, sonst die der Datei.
fn passende_distanz(z: &Ziel, s: &Strecke) -> f64 {
    z.distanz_m.filter(|m| (s.distanz_m / m - 1.0).abs() <= 0.05).unwrap_or(s.distanz_m)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Vergleich {
    pub von_m: f64,
    pub bis_m: f64,
    pub auf_m: f64,
    pub plan_s: f64,
    pub ist_s: f64,
}

/// Geplante gegen gelaufene Zeit je Abschnitt.
pub fn vergleich(conn: &Connection, goal_id: i64, v: &Verlauf) -> Result<Option<Vec<Vergleich>>, Error> {
    let (Some(s), Some(z)) = (laden(conn, goal_id)?, ziel(conn, goal_id)?) else { return Ok(None) };
    let distanz = passende_distanz(&z, &s);
    let Some(zeit) = z.zeit_s.filter(|_| z.laufen) else { return Ok(None) };
    // Die Uhr misst nie genau die ausgeschriebene Distanz.
    let mass = v.distanz() / distanz;
    if !(0.95..=1.05).contains(&mass) {
        return Ok(None);
    }
    let plan = strecke::einteilung(&s, zeit, Some(distanz), laenge(distanz));
    let ist = rechnen::abschnitte(v, laenge(distanz) * mass);
    Ok(Some(
        plan.iter()
            .zip(&ist)
            .scan(0.0, |vorher, (p, i)| {
                let plan_s = p.durchgang_s - *vorher;
                *vorher = p.durchgang_s;
                Some(Vergleich { von_m: p.von_m, bis_m: p.bis_m, auf_m: p.auf_m, plan_s, ist_s: i.zeit_s })
            })
            .collect(),
    ))
}
