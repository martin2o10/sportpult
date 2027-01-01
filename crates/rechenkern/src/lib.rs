//! Rechenkern: Kennwerte aus Standarddaten, unabhaengig von der Quelle.
//!
//! Pflicht sind nur Sportart und Dauer. Alles andere ist ein Extra, und jede
//! Rechnung nimmt das Beste, was da ist. Fehlt etwas, sagt `Guete`, wie grob das
//! Ergebnis ist, oder es gibt keines. Welche Daten wofuer reichen, steht in
//! `katalog`. Fertige Werte einer Uhr (Belastung, VO2max, Schwelle) gehoeren
//! nicht hierher, sie dienen nur zum Vergleich (`crates/analysis/src/abgleich.rs`).
//!
//! Formeln, Quellen und gemessene Abweichungen: docs/rechenkern.md.

pub mod ausdauer;
pub mod belastung;
pub mod energie;
pub mod hoehe;
pub mod katalog;
pub mod leistung;
pub mod puls;

use serde::Serialize;
pub use sportpult_verlauf::{Punkt, Runde, Verlauf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Sport {
    Laufen,
    Rad,
    Rudern,
    Kraft,
    Andere,
}

impl Sport {
    /// Aus der groben Einteilung in `activity.sport_type`.
    pub fn aus(sport_type: &str) -> Self {
        match sport_type {
            "running" => Self::Laufen,
            "cycling" => Self::Rad,
            "rowing" => Self::Rudern,
            "strength" => Self::Kraft,
            _ => Self::Andere,
        }
    }
}

/// Was ueber den Menschen bekannt ist.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Koerper {
    pub hfmax: Option<f64>,
    pub ruhepuls: Option<f64>,
    pub gewicht_kg: Option<f64>,
}

/// Wie sicher ein Ergebnis ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Guete {
    /// Nur aus der Dauer oder mit angenommenen Werten.
    Grob,
    /// Aus Durchschnittswerten oder der eigenen Angabe.
    Mittel,
    /// Aus dem gemessenen Verlauf.
    Genau,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Wert {
    pub zahl: f64,
    pub guete: Guete,
}

pub(crate) fn median(w: &mut [f64]) -> Option<f64> {
    w.sort_by(f64::total_cmp);
    let n = w.len();
    (n > 0).then(|| (w[(n - 1) / 2] + w[n / 2]) / 2.0)
}
