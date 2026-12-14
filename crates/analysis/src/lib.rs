//! Aktivitaets-Analyse nach jeder Einheit (Issue #4).
//!
//! Bewertung mit Zielbezug und Zahlenbasis, nie reine Datenaufzaehlung.
//! Regelbasiert immer vollstaendig funktionsfaehig; KI (Mistral BYO) nur optional
//! zur Formulierung, alle Zahlen kommen aus der DB.

pub mod engine;
pub mod evaluators;

pub use engine::{AnalysisEngine, AnalysisResult, AnalysisRunReport, PushBudget};
pub use evaluators::{Verdict, evaluate};
