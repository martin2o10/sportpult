//! Aktivitaets-Analyse nach jeder Einheit (Issue #4).
//!
//! Sagt nach jeder Einheit, was gut war und was besser geht, allgemein und mit
//! Blick auf die Ziele (zeitlich begrenztes Saisonziel und dauerhafte
//! Richtung). Jede Wertung hat eine Zahlenbasis und, wo es eine Sportregel
//! ist, eine Quelle aus docs/sportwissen.md. Regelbasiert immer vollstaendig;
//! KI darf spaeter nur formulieren (Issue #6), alle Zahlen kommen aus der DB.

pub mod abgleich;
pub mod bestleistungen;
pub mod bewertung;
pub mod dateien;
pub mod eigen;
pub mod einzel;
pub mod engine;
pub mod evaluators;
pub mod gesundheit;
pub mod liste;
pub mod plausibel;
pub mod prognose;
pub mod renntag;
pub mod rudertipps;
pub mod rueckblick;
pub mod teilen;
pub mod text;
pub mod tipps;
pub mod trainingszustand;
pub mod ziele;
pub mod zonen;
pub mod zustand;

pub use bewertung::{Bewertung, Bezug, Punkt};
pub use engine::{AnalysisEngine, AnalysisResult, AnalysisRunReport, PushBudget};
pub use evaluators::{Verdict, evaluate};
pub use ziele::{Budget, Ziele, ZielEingabe};
