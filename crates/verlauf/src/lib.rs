//! Aufgezeichnete Verlaeufe: Lesen der Originaldateien (`lesen`), Auswertung
//! einer Einheit (`rechnen`) und Strecken ohne Zeit, z. B. die GPX-Datei eines
//! Wettkampfs (`strecke`). Reine Rechnung, kein Netz, keine Datenbank.

pub mod lesen;
pub mod rechnen;
pub mod strecke;

pub use lesen::{aus_zip, Fehler};

/// Ein Messpunkt. Fehlende Werte bleiben None, sie werden nicht geraten.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Punkt {
    /// Sekunden seit dem ersten Punkt, mit Pausen.
    pub t: f64,
    /// Zurueckgelegte Strecke in Metern, nie fallend.
    pub m: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub hoehe: Option<f64>,
    pub puls: Option<f64>,
    pub watt: Option<f64>,
    /// Schritte oder Schlaege pro Minute, wie die Datei sie nennt (Laufen: ein Bein).
    pub takt: Option<f64>,
}

/// Runde laut Uhr (Taste, Autorunde oder Intervall).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Runde {
    pub dauer_s: f64,
    pub distanz_m: Option<f64>,
    pub puls: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Verlauf {
    pub punkte: Vec<Punkt>,
    pub runden: Vec<Runde>,
}

impl Verlauf {
    /// Gesamtstrecke in Metern.
    pub fn distanz(&self) -> f64 {
        self.punkte.iter().rev().find_map(|p| p.m).unwrap_or(0.0)
    }
}

/// Entfernung zweier Orte in Metern (Kugel, Haversine).
pub fn entfernung(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let h = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * ((b.1 - a.1).to_radians() / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().min(1.0).asin()
}
