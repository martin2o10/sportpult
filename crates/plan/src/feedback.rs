//! Feedback zum Plan: jeder Eintrag mit Zeitstempel und der Fassung, die ihn
//! beruecksichtigt. Dazu der offene Auftrag, damit beim Einfuegen der Antwort
//! klar ist, worauf sie sich bezieht, auch nach einem Neustart.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection, OptionalExtension, Row};

use crate::PlanFehler;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Feedback {
    pub id: i64,
    pub text: String,
    /// Montag, falls es nur fuer eine Woche gilt.
    pub woche: Option<NaiveDate>,
    pub plan_id: Option<i64>,
    pub plan_vom: Option<String>,
    pub antwort: Option<String>,
    pub created_at: String,
    pub beendet_at: Option<String>,
}

fn zeile(r: &Row) -> sportpult_core::rusqlite::Result<Feedback> {
    Ok(Feedback {
        id: r.get(0)?,
        text: r.get(1)?,
        woche: r.get::<_, Option<String>>(2)?.and_then(|d| d.parse().ok()),
        plan_id: r.get(3)?,
        plan_vom: r.get(4)?,
        antwort: r.get(5)?,
        created_at: r.get(6)?,
        beendet_at: r.get(7)?,
    })
}

/// Alles Feedback, neuestes zuerst.
pub fn alle(conn: &Connection) -> Result<Vec<Feedback>, PlanFehler> {
    let mut stmt = conn.prepare(
        "SELECT f.id, f.text, f.woche, f.plan_id, p.created_at, f.antwort, f.created_at, f.beendet_at
         FROM plan_feedback f LEFT JOIN training_plan_text p ON p.id = f.plan_id
         WHERE f.deleted_at IS NULL ORDER BY f.created_at DESC, f.id DESC",
    )?;
    let v = stmt.query_map([], zeile)?.collect::<Result<_, _>>()?;
    Ok(v)
}

/// Noch in keiner Fassung beruecksichtigt, aeltestes zuerst. Feedback zu
/// Wochen, die schon vorbei sind, faellt weg.
pub fn neue(conn: &Connection, heute: NaiveDate) -> Result<Vec<Feedback>, PlanFehler> {
    let ab = crate::wochen::montag(heute);
    let mut v: Vec<Feedback> = alle(conn)?.into_iter().filter(|f| f.plan_id.is_none() && f.beendet_at.is_none() && f.woche.map_or(true, |w| w >= ab)).collect();
    v.reverse();
    Ok(v)
}

/// Schon beruecksichtigt und weiter gueltig, damit ein Wunsch nicht bei der
/// naechsten Fassung verloren geht. Aeltestes zuerst.
pub fn dauerhaft(conn: &Connection, heute: NaiveDate, limit: usize) -> Result<Vec<Feedback>, PlanFehler> {
    let ab = crate::wochen::montag(heute);
    let mut v: Vec<Feedback> =
        alle(conn)?.into_iter().filter(|f| f.plan_id.is_some() && f.beendet_at.is_none() && f.woche.map_or(true, |w| w >= ab)).take(limit).collect();
    v.reverse();
    Ok(v)
}

pub fn speichern(conn: &Connection, text: &str, woche: Option<NaiveDate>) -> Result<i64, PlanFehler> {
    let text = text.trim();
    if text.is_empty() {
        return Err(PlanFehler::Eingabe("Bitte schreib kurz, was sich ändern soll".into()));
    }
    conn.execute("INSERT INTO plan_feedback (text, woche) VALUES (?1, ?2)", params![text, woche.map(|w| crate::wochen::montag(w).to_string())])?;
    Ok(conn.last_insert_rowid())
}

/// Neues Feedback wird geloescht. Schon beruecksichtigtes bleibt lesbar, gilt
/// aber fuer kuenftige Fassungen nicht mehr.
pub fn entfernen(conn: &Connection, id: i64) -> Result<(), PlanFehler> {
    conn.execute(
        "UPDATE plan_feedback SET deleted_at = CASE WHEN plan_id IS NULL THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END,
                                  beendet_at = CASE WHEN plan_id IS NOT NULL THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END
         WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

/// Vermerkt, dass die Fassung `plan_id` dieses Feedback beruecksichtigt.
pub fn erledigen(conn: &Connection, id: i64, plan_id: i64, antwort: Option<&str>) -> Result<(), PlanFehler> {
    conn.execute("UPDATE plan_feedback SET plan_id = ?2, antwort = ?3 WHERE id = ?1", params![id, plan_id, antwort])?;
    Ok(())
}

// --- Offener Auftrag -----------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Art {
    /// Ganz neuer Plan
    #[default]
    Neu,
    /// Neues Feedback einarbeiten
    Anpassen,
    /// Die naechsten vier Wochen genau planen
    Weiter,
    /// Vorhandenen Textplan in Einheiten umwandeln
    Umwandeln,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Offen {
    pub art: Art,
    pub seit: String,
    /// Feedback in der Reihenfolge, in der es im Auftrag nummeriert ist.
    pub feedback: Vec<i64>,
    /// Montage, falls nur diese Wochen geaendert werden.
    pub wochen: Vec<NaiveDate>,
}

const SCHLUESSEL: &str = "plan_auftrag";

pub fn offen(conn: &Connection) -> Result<Option<Offen>, PlanFehler> {
    let j: Option<String> = conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [SCHLUESSEL], |r| r.get(0)).optional()?;
    Ok(j.and_then(|j| serde_json::from_str(&j).ok()))
}

pub fn offen_merken(conn: &Connection, o: Option<&Offen>) -> Result<(), PlanFehler> {
    match o.and_then(|o| serde_json::to_string(o).ok()) {
        Some(j) => conn.execute("INSERT INTO app_meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![SCHLUESSEL, j])?,
        None => conn.execute("DELETE FROM app_meta WHERE key = ?1", [SCHLUESSEL])?,
    };
    Ok(())
}
