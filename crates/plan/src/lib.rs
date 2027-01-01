//! Trainingsplan aus klaren Einheiten. Der Nutzer gibt Ziele und ein
//! Trainingsprofil ein; daraus und aus den Trainingsdaten entsteht ein Auftrag.
//! Den bearbeitet Claude direkt (eigener API-Key) oder der Nutzer kopiert ihn
//! nach claude.ai und fuegt die Antwort ein. Die App liest daraus Phasen und
//! Einheiten (struktur.rs) und traegt sie in den Kalender ein. Feedback ergibt
//! eine neue Fassung.
//!
//! Profil, Ziele und Plaene liegen nur in der lokalen Datenbank.

pub mod ablauf;
pub mod auftrag;
pub mod beine;
pub mod claude;
pub mod fassungen;
pub mod feedback;
pub mod blatt;
pub mod hinweise;
pub mod hitze;
pub mod jetzt;
pub mod kalender;
pub mod klartext;
pub mod mitreden;
pub mod pause;
pub mod pdf;
pub mod profil;
pub mod pruefen;
pub mod rueckgaengig;
pub mod schwachstellen;
pub mod struktur;
pub mod uebungen;
pub mod woche;
pub mod wochen;
pub mod zettel;

pub use profil::Trainingsprofil;

#[derive(Debug, thiserror::Error)]
pub enum PlanFehler {
    #[error("{0}")]
    Eingabe(String),
    #[error("SQLite: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
    #[error("KI: {0}")]
    Claude(String),
}

/// Legt eine Einstellung in app_meta ab.
pub fn merken(conn: &sportpult_core::rusqlite::Connection, key: &str, wert: &str) -> Result<(), PlanFehler> {
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        [key, wert],
    )?;
    Ok(())
}

pub fn gemerkt(conn: &sportpult_core::rusqlite::Connection, key: &str) -> Result<Option<String>, PlanFehler> {
    use sportpult_core::rusqlite::OptionalExtension;
    Ok(conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}
