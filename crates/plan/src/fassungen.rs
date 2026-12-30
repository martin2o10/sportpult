//! Planfassungen: jede Aenderung ist eine neue Zeile, die juengste gilt.

use serde::Serialize;
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::struktur::Plan;
use crate::PlanFehler;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Fassung {
    pub id: i64,
    pub content: String,
    pub origin: String,
    pub feedback: Option<String>,
    pub created_at: String,
    /// JSON des geltenden Plans, None bei reinem Text.
    pub struktur: Option<String>,
    pub aenderungen: Option<String>,
}

impl Fassung {
    pub fn plan(&self) -> Option<Plan> {
        serde_json::from_str(self.struktur.as_deref()?).ok()
    }

    /// Fuer Menschen lesbar, auch wenn die KI JSON geliefert hat.
    pub fn als_text(&self) -> String {
        self.plan().map_or_else(|| crate::kalender::trennen(&self.content).0.to_string(), |p| crate::struktur::als_text(&p))
    }
}

const FELDER: &str = "id, content, origin, feedback, created_at, struktur, aenderungen";

fn zeile(r: &sportpult_core::rusqlite::Row) -> sportpult_core::rusqlite::Result<Fassung> {
    Ok(Fassung {
        id: r.get(0)?,
        content: r.get(1)?,
        origin: r.get(2)?,
        feedback: r.get(3)?,
        created_at: r.get(4)?,
        struktur: r.get(5)?,
        aenderungen: r.get(6)?,
    })
}

pub fn speichern(
    conn: &Connection,
    content: &str,
    origin: &str,
    feedback: Option<&str>,
) -> Result<i64, PlanFehler> {
    let content = content.trim();
    if content.is_empty() {
        return Err(PlanFehler::Eingabe("Der Plan ist leer".into()));
    }
    let feedback = feedback.map(str::trim).filter(|f| !f.is_empty());
    conn.execute(
        "INSERT INTO training_plan_text (content, origin, feedback) VALUES (?1, ?2, ?3)",
        params![content, origin, feedback],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Ergaenzt eine Fassung um den Plan in Einheiten und das, was sich aendert.
pub fn struktur_setzen(conn: &Connection, id: i64, plan: &Plan, aenderungen: &[crate::kalender::Aenderung]) -> Result<(), PlanFehler> {
    let json = |r: serde_json::Result<String>| r.map_err(|e| PlanFehler::Eingabe(e.to_string()));
    conn.execute(
        "UPDATE training_plan_text SET struktur = ?2, aenderungen = ?3 WHERE id = ?1",
        params![id, json(serde_json::to_string(plan))?, json(serde_json::to_string(aenderungen))?],
    )?;
    Ok(())
}

pub fn eine(conn: &Connection, id: i64) -> Result<Option<Fassung>, PlanFehler> {
    Ok(conn.query_row(&format!("SELECT {FELDER} FROM training_plan_text WHERE id = ?1 AND deleted_at IS NULL"), [id], zeile).optional()?)
}

pub fn aktuelle(conn: &Connection) -> Result<Option<Fassung>, PlanFehler> {
    Ok(conn
        .query_row(
            &format!("SELECT {FELDER} FROM training_plan_text WHERE deleted_at IS NULL ORDER BY id DESC LIMIT 1"),
            [],
            zeile,
        )
        .optional()?)
}

/// Alle Fassungen, neueste zuerst.
pub fn alle(conn: &Connection) -> Result<Vec<Fassung>, PlanFehler> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {FELDER} FROM training_plan_text WHERE deleted_at IS NULL ORDER BY id DESC"
    ))?;
    let v = stmt.query_map([], zeile)?.collect::<Result<_, _>>()?;
    Ok(v)
}
