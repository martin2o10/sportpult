//! Prueft geplante Wochen gegen den Rahmen des Nutzers und gegen belegte
//! Regeln (docs/sportwissen.md). Liefert ganze Saetze, keine Verbote.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};
use serde::Serialize;

use crate::kalender::{datum_kurz, Eintrag, Erledigt};
use crate::wochen::montag;
use crate::Trainingsprofil;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hinweis {
    /// "gut" oder "achtung"
    pub ton: &'static str,
    pub text: String,
}

/// Ab dieser Laenge zaehlt ein Sprung beim laengsten Lauf (eigene Festlegung,
/// darunter ist schon ein Kilometer mehr als 10 %).
const LAUF_AB_KM: f64 = 5.0;

fn stunden(min: f64) -> String {
    format!("{}:{:02}", min.round() as i64 / 60, min.round() as i64 % 60)
}

/// `geplant` sind die kuenftigen Einheiten, `gelaufen` das Aufgezeichnete der
/// letzten 30 Tage.
pub fn pruefen(geplant: &[Eintrag], gelaufen: &[Erledigt], p: &Trainingsprofil) -> Vec<Hinweis> {
    let mut e: Vec<&Eintrag> = geplant.iter().filter(|e| e.status == "planned").collect();
    e.sort_by_key(|e| e.datum);
    if e.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut wochen: BTreeMap<NaiveDate, (f64, u32)> = BTreeMap::new();
    for x in &e {
        let w = wochen.entry(montag(x.datum)).or_default();
        w.0 += x.dauer_s.unwrap_or(0.0) / 60.0;
        w.1 += 1;
    }
    let mut rahmen = true;
    if let Some(max) = p.stunden_bis.or(p.stunden_von) {
        // Fuenf Minuten Luft, damit Rundungen nicht stoeren.
        if let Some((m, (min, _))) = wochen.iter().find(|(_, (min, _))| *min > max * 60.0 + 5.0) {
            rahmen = false;
            out.push(Hinweis { ton: "achtung", text: format!("In der Woche ab {} sind {} Stunden geplant. Dein Rahmen endet bei {}.", m.format("%d.%m."), stunden(*min), stunden(max * 60.0)) });
        }
    }
    if let Some(max) = p.einheiten {
        if let Some((m, (_, n))) = wochen.iter().find(|(_, (_, n))| *n > max) {
            rahmen = false;
            out.push(Hinweis { ton: "achtung", text: format!("In der Woche ab {} stehen {n} Einheiten. Du hast {max} angegeben.", m.format("%d.%m.")) });
        }
    }
    let hart = |x: &Eintrag| x.einheit.as_ref().is_some_and(|x| x.intensitaet == "hart");
    let harte: Vec<NaiveDate> = e.iter().filter(|x| hart(x)).map(|x| x.datum).collect();
    let mut verteilung = true;
    if let Some(w) = harte.windows(2).find(|w| w[1] - w[0] == Duration::days(1)) {
        verteilung = false;
        out.push(Hinweis { ton: "achtung", text: format!("Am {} und am {} liegen zwei harte Tage hintereinander. Dazwischen hilft ein lockerer oder freier Tag.", datum_kurz(w[0]), datum_kurz(w[1])) });
    }
    // Laengster Lauf der 30 Tage davor, geplante Laeufe zaehlen als gelaufen.
    let mut laeufe: Vec<(NaiveDate, f64)> =
        gelaufen.iter().filter(|x| x.sport == "running").filter_map(|x| x.distanz_m.map(|m| (x.datum, m / 1000.0))).collect();
    let mut steigerung = false;
    for x in e.iter().filter(|x| x.sport == "running") {
        let Some(km) = x.distanz_m.map(|m| m / 1000.0) else { continue };
        let vorher = laeufe.iter().filter(|(d, _)| *d < x.datum && (x.datum - *d).num_days() <= 30).map(|(_, k)| *k).fold(0.0, f64::max);
        // Kleine Rundungen (z. B. 11 auf 12,2 km) nicht anmahnen.
        if vorher > 0.0 && km >= LAUF_AB_KM && km > vorher * 1.1 + 0.2 && !steigerung {
            steigerung = true;
            let z = |k: f64| format!("{}", (k * 10.0).round() / 10.0).replace('.', ",");
            out.push(Hinweis { ton: "achtung", text: format!("Der Lauf am {} ist mit {} km deutlich länger als dein längster in den 30 Tagen davor ({} km). In einer großen Studie verletzten sich Läufer häufiger, wenn ein Lauf mehr als 10 % darüber lag.", datum_kurz(x.datum), z(km), z(vorher)) });
        }
        laeufe.push((x.datum, km));
    }
    if rahmen && (p.stunden_bis.or(p.stunden_von).is_some() || p.einheiten.is_some()) {
        out.push(Hinweis { ton: "gut", text: "Jede Woche passt in deinen Rahmen.".into() });
    }
    if verteilung && !harte.is_empty() {
        out.push(Hinweis { ton: "gut", text: "Zwischen harten Tagen liegt immer mindestens ein lockerer oder freier Tag.".into() });
    }
    if !steigerung && laeufe.len() > 1 && e.iter().any(|x| x.sport == "running" && x.distanz_m.is_some()) {
        out.push(Hinweis { ton: "gut", text: "Die Läufe werden Schritt für Schritt länger.".into() });
    }
    out
}
