//! Planfassungen: jede Aenderung ist eine neue Zeile, die juengste gilt.

use serde::Serialize;
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::PlanFehler;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Fassung {
    pub id: i64,
    pub content: String,
    pub origin: String,
    pub feedback: Option<String>,
    pub created_at: String,
}

const FELDER: &str = "id, content, origin, feedback, created_at";

fn zeile(r: &sportpult_core::rusqlite::Row) -> sportpult_core::rusqlite::Result<Fassung> {
    Ok(Fassung {
        id: r.get(0)?,
        content: r.get(1)?,
        origin: r.get(2)?,
        feedback: r.get(3)?,
        created_at: r.get(4)?,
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

/// Letzte Rueckmeldungen, aelteste zuerst. Sie gelten weiter, damit ein Wunsch
/// nicht bei der naechsten Anpassung verloren geht.
pub fn rueckmeldungen(conn: &Connection, limit: i64) -> Result<Vec<String>, PlanFehler> {
    let mut stmt = conn.prepare(
        "SELECT feedback FROM training_plan_text
         WHERE deleted_at IS NULL AND feedback IS NOT NULL ORDER BY id DESC LIMIT ?1",
    )?;
    let mut v: Vec<String> = stmt.query_map([limit], |r| r.get(0))?.collect::<Result<_, _>>()?;
    v.reverse();
    Ok(v)
}
