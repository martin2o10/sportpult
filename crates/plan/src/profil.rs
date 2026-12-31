//! Trainingsprofil: Rahmen, den der Nutzer selbst setzt. Freitext, wo Zahlen
//! nur einengen wuerden. Liegt als JSON in app_meta, nie im Repo oder in Logs.

use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::PlanFehler;

const SCHLUESSEL: &str = "training_profile";
const OHNE_UHR: &str = "ohne_uhr";

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Trainingsprofil {
    pub stunden_von: Option<f64>,
    pub stunden_bis: Option<f64>,
    pub einheiten: Option<u32>,
    /// Maximale Herzfrequenz; leer: aus den Aufzeichnungen geschaetzt.
    pub hfmax: Option<u32>,
    /// Beschwerden, Verletzungen, Uebungen, die nicht gehen.
    pub einschraenkungen: String,
    pub ausruestung: String,
    /// Alles Weitere, z. B. feste Tage, Vorlieben, aktueller Stand.
    pub sonstiges: String,
    /// Einheiten gelten fuer die Woche, den Tag waehlt der Nutzer selbst.
    pub freie_tage: bool,
}

pub fn laden(conn: &Connection) -> Result<Trainingsprofil, PlanFehler> {
    let json: Option<String> = conn
        .query_row("SELECT value FROM app_meta WHERE key = ?1", [SCHLUESSEL], |r| r.get(0))
        .optional()?;
    Ok(json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
}

/// Trainiert der Nutzer ohne Geraet und traegt alles selbst ein?
pub fn ohne_uhr(conn: &Connection) -> Result<bool, PlanFehler> {
    let wert: Option<String> = conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [OHNE_UHR], |r| r.get(0)).optional()?;
    Ok(wert.as_deref() == Some("1"))
}

pub fn ohne_uhr_setzen(conn: &Connection, an: bool) -> Result<(), PlanFehler> {
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![OHNE_UHR, if an { "1" } else { "0" }],
    )?;
    Ok(())
}

pub fn speichern(conn: &Connection, p: &Trainingsprofil) -> Result<(), PlanFehler> {
    let stunde_ok = |s: Option<f64>| s.map_or(true, |s| s > 0.0 && s <= 60.0);
    if !stunde_ok(p.stunden_von) || !stunde_ok(p.stunden_bis) {
        return Err(PlanFehler::Eingabe("Stunden pro Woche müssen zwischen 0 und 60 liegen".into()));
    }
    if let (Some(von), Some(bis)) = (p.stunden_von, p.stunden_bis) {
        if von > bis {
            return Err(PlanFehler::Eingabe("Stunden pro Woche: „von“ ist größer als „bis“".into()));
        }
    }
    if p.einheiten.is_some_and(|e| e == 0 || e > 21) {
        return Err(PlanFehler::Eingabe("Einheiten pro Woche müssen zwischen 1 und 21 liegen".into()));
    }
    if p.hfmax.is_some_and(|h| !(120..=230).contains(&h)) {
        return Err(PlanFehler::Eingabe("Die maximale Herzfrequenz muss zwischen 120 und 230 liegen".into()));
    }
    let json = serde_json::to_string(p).map_err(|e| PlanFehler::Eingabe(e.to_string()))?;
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![SCHLUESSEL, json],
    )?;
    Ok(())
}
