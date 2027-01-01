//! Energieverbrauch in Kilokalorien, samt Grundumsatz waehrend der Einheit.

use crate::puls::{grenzen, reserve};
use crate::{Guete, Koerper, Sport, Wert};

/// Kilokalorien je Liter Sauerstoff.
const KCAL_JE_LITER: f64 = 5.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Eingabe<'a> {
    pub dauer_s: f64,
    pub distanz_m: Option<f64>,
    pub watt_mittel: Option<f64>,
    pub puls: Option<&'a [(f64, f64)]>,
    pub vo2max: Option<f64>,
}

/// Watt vor Strecke vor Puls. Beim Krafttraining gibt es keinen Wert, weil der
/// Puls dort mehr steigt als der Verbrauch.
pub fn kcal(e: &Eingabe, sport: Sport, k: &Koerper) -> Option<Wert> {
    // Der Koerper setzt rund 24 % in Tretleistung um. Ein Kilojoule am Pedal
    // kostet damit etwa eine Kilokalorie.
    if let (Sport::Rad, Some(w)) = (sport, e.watt_mittel.filter(|w| *w > 0.0)) {
        return Some(Wert { zahl: w * e.dauer_s / 1000.0, guete: Guete::Genau });
    }
    let kg = k.gewicht_kg?;
    // Laufen kostet fast unabhaengig vom Tempo 1 kcal je kg und km.
    if let (Sport::Laufen, Some(m)) = (sport, e.distanz_m.filter(|m| *m > 0.0)) {
        return Some(Wert { zahl: kg * m / 1000.0, guete: Guete::Mittel });
    }
    if sport == Sport::Kraft {
        return None;
    }
    let (p, vo2, g) = (e.puls?, e.vo2max?, grenzen(k, sport)?);
    let liter: f64 = p.iter().map(|(p, s)| (3.5 + reserve(*p, g) * (vo2 - 3.5)) * s / 60.0).sum::<f64>() * kg / 1000.0;
    Some(Wert { zahl: liter * KCAL_JE_LITER, guete: Guete::Grob })
}
