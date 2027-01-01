//! Maximale Herzfrequenz, Pulsreserve und Schwellen.

use crate::{Koerper, Sport};

/// Ohne gemessenen Ruhepuls. Der genaue Wert aendert die Belastung kaum.
pub const RUHEPULS_ANNAHME: f64 = 60.0;
/// Auf dem Rad liegt die maximale Herzfrequenz tiefer als beim Laufen
/// [Millet 2009]. Der Abzug ist eine Festlegung, geprueft am Vergleich.
const RAD_ANTEIL: f64 = 0.95;
/// Mittlere Lage der Schwellen bei 165 Freizeitlaeufern in Anteilen der
/// Pulsreserve. Der Einzelne weicht um einige Schlaege ab [Schwellen 2025].
const SCHWELLE_1: f64 = 0.73;
const SCHWELLE_2: f64 = 0.87;
/// So viele Einheiten mit Puls braucht die Schaetzung.
const HFMAX_MIN: usize = 10;

/// Schaetzung aus den Hoechstwerten der Einheiten: der dritthoechste, weil die
/// hoechsten oft Messfehler sind. Wer nie ans Limit geht, bekommt einen zu
/// kleinen Wert.
pub fn hfmax(hoechstwerte: &[f64]) -> Option<f64> {
    let mut w: Vec<f64> = hoechstwerte.iter().copied().filter(|x| (100.0..=225.0).contains(x)).collect();
    if w.len() < HFMAX_MIN {
        return None;
    }
    w.sort_by(|a, b| b.total_cmp(a));
    Some(w[2]).filter(|x| *x >= 140.0)
}

/// (Ruhepuls, maximale Herzfrequenz) fuer die Sportart.
pub fn grenzen(k: &Koerper, sport: Sport) -> Option<(f64, f64)> {
    let max = k.hfmax? * if sport == Sport::Rad { RAD_ANTEIL } else { 1.0 };
    let ruhe = k.ruhepuls.unwrap_or(RUHEPULS_ANNAHME);
    (max > ruhe + 30.0).then_some((ruhe, max))
}

/// Anteil der Pulsreserve: 0 in Ruhe, 1 am Maximum [Swain 1998].
pub fn reserve(puls: f64, (ruhe, max): (f64, f64)) -> f64 {
    ((puls - ruhe) / (max - ruhe)).clamp(0.0, 1.05)
}

/// Puls an der ersten und zweiten Schwelle.
pub fn schwellen(k: &Koerper, sport: Sport) -> Option<(f64, f64)> {
    let (ruhe, max) = grenzen(k, sport)?;
    Some((ruhe + SCHWELLE_1 * (max - ruhe), ruhe + SCHWELLE_2 * (max - ruhe)))
}
