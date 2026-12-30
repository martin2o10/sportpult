//! Trainingsplan als Text (erste Version). Der Nutzer gibt Ziele und ein
//! Trainingsprofil ein; daraus und aus den Trainingsdaten entsteht ein Auftrag.
//! Den bearbeitet Claude direkt (eigener API-Key) oder der Nutzer kopiert ihn
//! nach claude.ai und fuegt die Antwort ein. Rueckmeldung ergibt eine neue
//! Fassung.
//!
//! Profil, Ziele und Plaene liegen nur in der lokalen Datenbank.

pub mod auftrag;
pub mod claude;
pub mod fassungen;
pub mod kalender;
pub mod profil;
pub mod wochen;

pub use profil::Trainingsprofil;

#[derive(Debug, thiserror::Error)]
pub enum PlanFehler {
    #[error("{0}")]
    Eingabe(String),
    #[error("SQLite: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
    #[error("Claude: {0}")]
    Claude(String),
}
