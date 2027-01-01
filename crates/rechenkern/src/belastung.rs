//! Belastung einer Einheit in Punkten, fuer alle Sportarten auf einer Skala.
//!
//! Mit Puls waechst sie mit der Intensitaet stark und mit der Dauer immer
//! langsamer, so wie der Sauerstoffbedarf nach dem Training [Firstbeat EPOC].
//! Die Formel ist ein eigenes, einfaches Modell mit zwei gerundeten Zahlen.

use crate::puls::{grenzen, reserve};
use crate::{Guete, Koerper, Sport, Wert};

/// Wie stark harte Minuten mehr zaehlen als lockere.
const STEIGUNG: f64 = 4.0;
/// Nach dieser Zeit in Minuten laesst der Zuwachs deutlich nach.
const SAETTIGUNG_MIN: f64 = 120.0;
/// Legt nur die Groesse der Zahlen fest: eine Stunde bei 65 % der Pulsreserve
/// sind rund 100 Punkte.
const SKALA: f64 = 0.25;
/// Kraft ohne Angabe: mittlere Anstrengung.
const KRAFT_MITTEL: f64 = 5.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Eingabe<'a> {
    pub dauer_s: f64,
    /// [(Puls, Sekunden)], die Reihenfolge ist egal.
    pub puls: Option<&'a [(f64, f64)]>,
    pub puls_mittel: Option<f64>,
    /// Eigene Angabe von 1 bis 10.
    pub anstrengung: Option<f64>,
    /// Was der Nutzer beim Krafttraining sonst angibt.
    pub kraft_ueblich: Option<f64>,
}

fn gewicht(x: f64) -> f64 {
    x * (STEIGUNG * x).exp()
}

fn punkte(gewicht: f64, dauer_s: f64) -> f64 {
    SKALA * gewicht * SAETTIGUNG_MIN * (1.0 - (-dauer_s / 60.0 / SAETTIGUNG_MIN).exp())
}

/// Anteil der Pulsreserve, der einer Anstrengung von 1 bis 10 entspricht
/// (eigene Festlegung: 5 sind 70 %, 10 sind 100 %).
fn aus_anstrengung(a: f64) -> f64 {
    0.4 + 0.06 * a.clamp(1.0, 10.0)
}

pub fn belastung(e: &Eingabe, sport: Sport, k: &Koerper) -> Wert {
    let wert = |zahl, guete| Wert { zahl, guete };
    let dauer = e.dauer_s.max(0.0);
    // Der Puls bildet Krafttraining schlecht ab, dort zaehlt die Anstrengung
    // [Haddad 2017].
    if sport == Sport::Kraft {
        let a = e.anstrengung.or(e.kraft_ueblich).unwrap_or(KRAFT_MITTEL);
        return wert(dauer / 60.0 * a / 2.0, if e.anstrengung.is_some() { Guete::Mittel } else { Guete::Grob });
    }
    if let Some(g) = grenzen(k, sport) {
        if let Some(p) = e.puls {
            let zeit: f64 = p.iter().map(|x| x.1).sum();
            if zeit > 0.0 && zeit >= 0.5 * dauer {
                let mittel = p.iter().map(|(p, s)| gewicht(reserve(*p, g)) * s).sum::<f64>() / zeit;
                return wert(punkte(mittel, dauer), Guete::Genau);
            }
        }
        if let Some(m) = e.puls_mittel {
            return wert(punkte(gewicht(reserve(m, g)), dauer), Guete::Mittel);
        }
    }
    if let Some(a) = e.anstrengung {
        return wert(punkte(gewicht(aus_anstrengung(a)), dauer), Guete::Mittel);
    }
    // Nur die Dauer: wie eine lockere Einheit, sonst wie ruhige Bewegung.
    let x = if sport == Sport::Andere { 0.45 } else { 0.6 };
    wert(punkte(gewicht(x), dauer), Guete::Grob)
}
