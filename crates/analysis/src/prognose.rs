//! Prognose fuer eine Laufdistanz aus den schnellsten Abschnitten der letzten
//! Wochen nach Riegel: T2 = T1 x (D2 / D1)^1,07 [Vickers 2016].

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sportpult_core::rusqlite::{Connection, Error};

use crate::bestleistungen::{laufzeiten, LAUF};
use crate::evaluators::ts;

const EXPONENT: f64 = 1.07;
/// Aeltere Laeufe sagen nichts ueber die heutige Form (eigene Festlegung).
pub const FENSTER_TAGE: i64 = 112;
/// Bei der Haelfte der Freizeitlaeufer war die Formel fuer den Marathon
/// mindestens 10 Minuten zu schnell, bei einem Viertel ueber 20 [Vickers 2016].
pub const MARATHON_AUFSCHLAG_S: (f64, f64) = (600.0, 1200.0);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Prognose {
    pub distanz_m: f64,
    pub rechnerisch_s: f64,
    /// Nur ab 35 km: Spanne nach den Erfahrungswerten.
    pub realistisch_s: Option<(f64, f64)>,
    pub basis_name: String,
    pub basis_s: f64,
    pub basis_start: String,
    pub activity_id: i64,
}

pub fn riegel(zeit_s: f64, von_m: f64, auf_m: f64) -> f64 {
    zeit_s * (auf_m / von_m).powf(EXPONENT)
}

pub fn berechnen(conn: &Connection, distanz_m: f64, heute: DateTime<Utc>) -> Result<Option<Prognose>, Error> {
    let zeiten = laufzeiten(conn, &ts(heute - Duration::days(FENSTER_TAGE)), &ts(heute + Duration::seconds(1)))?;
    Ok(zeiten
        .iter()
        // Nie weiter hochrechnen als auf das Neunfache (5 km auf Marathon).
        .filter(|z| distanz_m / LAUF[z.strecke].1 <= 9.0)
        .map(|z| (riegel(z.wert.wert, LAUF[z.strecke].1, distanz_m), z))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(s, z)| Prognose {
            distanz_m,
            rechnerisch_s: s,
            realistisch_s: (distanz_m >= 35_000.0 && LAUF[z.strecke].1 < 35_000.0).then(|| (s + MARATHON_AUFSCHLAG_S.0, s + MARATHON_AUFSCHLAG_S.1)),
            basis_name: LAUF[z.strecke].0.to_string(),
            basis_s: z.wert.wert,
            basis_start: z.wert.start_time.clone(),
            activity_id: z.wert.activity_id,
        }))
}
