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
pub mod claude;
pub mod fassungen;
pub mod feedback;
pub mod kalender;
pub mod klartext;
pub mod profil;
pub mod pruefen;
pub mod struktur;
pub mod woche;
pub mod wochen;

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
