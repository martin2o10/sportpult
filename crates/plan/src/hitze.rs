//! Hitze: wann am Tag es am kuehlsten ist und wie viel langsamer ein Lauf dann
//! wird. Belege und eigene Festlegungen: docs/sportwissen.md, "Pause und Hitze".

use chrono::{NaiveDate, NaiveDateTime, Timelike};
use serde::Serialize;

use crate::kalender::Eintrag;

/// Ab hier wird ein Lauf spuerbar schwerer, ab da ist Verlegen besser.
const WARM: f64 = 20.0;
const HEISS: f64 = 30.0;
/// Mindestens so viel Prozent langsamer je Grad ueber 15.
const JE_GRAD: f64 = 0.3;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rat {
    pub id: i64,
    pub datum: NaiveDate,
    /// Hoechstwert zwischen 6 und 21 Uhr
    pub grad: f64,
    pub heiss: bool,
    pub text: String,
}

/// Rat fuer jede geplante Einheit draussen, an deren Tag es warm wird.
pub fn raten(geplant: &[Eintrag], stunden: &[(NaiveDateTime, f64)]) -> Vec<Rat> {
    geplant
        .iter()
        .filter(|e| e.status == "planned" && matches!(e.sport.as_str(), "running" | "cycling" | "hiking"))
        .filter_map(|e| {
            let tag: Vec<(u32, f64)> = stunden.iter().filter(|(z, _)| z.date() == e.datum && (6..=21).contains(&z.hour())).map(|(z, g)| (z.hour(), *g)).collect();
            let grad = tag.iter().map(|t| t.1).fold(f64::NEG_INFINITY, f64::max);
            // Erst wenn es mittags richtig warm wird, lohnt sich ein Hinweis.
            if grad < 25.0 {
                return None;
            }
            let (uhr, kuehl) = tag.into_iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
            let mut text = format!("Es werden gefühlt bis zu {grad:.0} Grad. Am kühlsten ist es um {uhr} Uhr mit {kuehl:.0} Grad.");
            if kuehl >= HEISS {
                text += " Verschieb die Einheit lieber auf einen anderen Tag oder mach sie drinnen.";
            } else if kuehl >= WARM && e.sport == "running" {
                let prozent = (kuehl - 15.0) * JE_GRAD;
                text += " Lauf nach Gefühl statt nach Tempo.";
                if let (Some(s), Some(m)) = (e.dauer_s, e.distanz_m.filter(|m| *m > 0.0)) {
                    let mehr = ((s / (m / 1000.0)) * prozent / 100.0 / 5.0).ceil() * 5.0;
                    text += &format!(" Mindestens {mehr:.0} Sekunden mehr pro Kilometer sind dann normal.");
                } else {
                    text += " Langsamer zu sein ist dann normal.";
                }
            }
            if grad >= HEISS {
                text += " Nimm Wasser mit.";
            }
            Some(Rat { id: e.id?, datum: e.datum, grad, heiss: kuehl >= HEISS, text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(nacht: f64, mittag: f64) -> Vec<(NaiveDateTime, f64)> {
        let d = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        (0..24).map(|h| (d.and_hms_opt(h, 0, 0).unwrap(), if h == 6 { nacht } else { nacht + (mittag - nacht) * (1.0 - ((h as f64 - 15.0) / 10.0).powi(2)).max(0.1) })).collect()
    }

    fn lauf() -> Vec<Eintrag> {
        vec![Eintrag { id: Some(1), datum: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(), sport: "running".into(), status: "planned".into(), dauer_s: Some(3600.0), distanz_m: Some(10000.0), ..Default::default() }]
    }

    #[test]
    fn nur_bei_waerme_und_mit_kuehlster_stunde() {
        assert!(raten(&lauf(), &tag(10.0, 22.0)).is_empty());
        let r = raten(&lauf(), &tag(16.0, 28.0));
        assert!(r[0].text.contains("um 6 Uhr mit 16 Grad") && !r[0].text.contains("Gefühl statt") && !r[0].heiss, "{}", r[0].text);
        // 22 Grad: 2,1 Prozent von 6:00 je Kilometer sind rund 8, gerundet 10 Sekunden.
        let r = raten(&lauf(), &tag(22.0, 33.0));
        assert!(r[0].text.contains("Mindestens 10 Sekunden") && r[0].text.contains("Wasser"), "{}", r[0].text);
        assert!(raten(&lauf(), &tag(31.0, 38.0))[0].heiss);
        assert!(raten(&lauf(), &[]).is_empty());
    }
}
