//! Insight-Engine (M4).
//!
//! Stagnations-Detektor mit Trendfenster. Jede Meldung enthaelt die Zahlenbasis.
//! Vorschlaege kommen aus einem kuratierten Katalog, der lokal im Benutzerprofil
//! liegt und nicht ins Repo gehoert. Feedback: angenommen/verworfen.

pub mod catalog;
pub mod engine;
pub mod stagnation;

pub use catalog::{CatalogEntry, SuggestionCatalog, load_catalog};
pub use engine::{InsightEngine, InsightRunReport};
pub use stagnation::{DetectorConfig, Stagnation, detect_stagnation};
