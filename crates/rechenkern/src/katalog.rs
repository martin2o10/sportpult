//! Welche Auswertung welche Daten braucht. Damit kann die App bei jeder Quelle
//! sagen, was moeglich ist und was fehlt.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Daten {
    Strecke,
    /// Strecke ueber die Zeit, aus GPS oder einem Sensor.
    Streckenverlauf,
    Hoehenverlauf,
    PulsMittel,
    Pulsverlauf,
    Watt,
    Anstrengung,
    Kraftsaetze,
    HfMax,
    Ruhepuls,
    Hrv,
    Schlaf,
    Gewicht,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Auswertung {
    pub name: &'static str,
    /// Jede Zeile reicht fuer sich, die erste ist die beste.
    pub wege: &'static [&'static [Daten]],
}

use Daten::*;

/// Sportart, Datum und Dauer sind immer da und stehen deshalb nicht dabei.
pub const KATALOG: &[Auswertung] = &[
    Auswertung { name: "Umfang und Häufigkeit", wege: &[&[]] },
    Auswertung { name: "Belastung", wege: &[&[Pulsverlauf, HfMax], &[PulsMittel, HfMax], &[Anstrengung], &[]] },
    Auswertung { name: "Durchschnittstempo", wege: &[&[Strecke]] },
    Auswertung { name: "Bestzeiten", wege: &[&[Streckenverlauf]] },
    Auswertung { name: "Höhenmeter", wege: &[&[Streckenverlauf, Hoehenverlauf]] },
    Auswertung { name: "Tempo auf der Ebene", wege: &[&[Streckenverlauf, Hoehenverlauf]] },
    Auswertung { name: "Zeit in Pulszonen", wege: &[&[Pulsverlauf, HfMax]] },
    Auswertung { name: "Tempo bei gleichem Puls", wege: &[&[Streckenverlauf, Pulsverlauf]] },
    Auswertung { name: "VO2max und Schwellentempo", wege: &[&[Streckenverlauf, Pulsverlauf, HfMax]] },
    Auswertung { name: "Schwellenpuls", wege: &[&[HfMax, Ruhepuls], &[HfMax]] },
    Auswertung { name: "Leistungskurve", wege: &[&[Watt]] },
    Auswertung { name: "Energieverbrauch", wege: &[&[Watt], &[Strecke, Gewicht], &[Pulsverlauf, HfMax, Gewicht]] },
    Auswertung { name: "Maximalkraft und Trainingsvolumen", wege: &[&[Kraftsaetze]] },
    Auswertung { name: "Erholung", wege: &[&[Hrv, Ruhepuls, Schlaf], &[Ruhepuls, Schlaf], &[Ruhepuls], &[Hrv]] },
];

/// Was mit diesen Daten geht: (Name, Nummer des besten Wegs).
pub fn moeglich(da: &[Daten]) -> Vec<(&'static str, usize)> {
    KATALOG.iter().filter_map(|a| Some((a.name, a.wege.iter().position(|w| w.iter().all(|d| da.contains(d)))?))).collect()
}
