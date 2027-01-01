//! Beine schonen: schweres Beintraining steht nicht am Tag vor dem langen Lauf.
//! Die App schlaegt vor, mit welchem Tag sie es tauscht.

use chrono::{Duration, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::Connection;

use crate::kalender::{self, datum_kurz};
use crate::struktur::Einheit;
use crate::wochen::montag;
use crate::{profil, uebungen, PlanFehler};

/// Ab dieser Dauer zaehlt der laengste Lauf der Woche als langer Lauf.
const LANG_AB_MIN: f64 = 75.0;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Umzug {
    /// Stelle in der Liste, die hereingegeben wurde.
    pub nr: usize,
    pub auf: NaiveDate,
    /// Einheit, die dafuer auf den alten Tag rueckt.
    pub mit: Option<usize>,
    pub text: String,
}

/// Krafttraining mit mindestens zwei Beinuebungen, das nicht locker ist.
pub fn schwer(e: &Einheit) -> bool {
    if e.sport != "strength" || e.intensitaet == "locker" {
        return false;
    }
    let titel = e.titel.to_lowercase();
    e.uebungen.iter().filter(|u| uebungen::beine(&u.name)).count() >= 2 || (e.uebungen.is_empty() && (titel.contains("bein") || titel.contains("ganzer körper")))
}

fn minuten(e: &Einheit) -> f64 {
    e.dauer_min.or(e.strecke_km.map(|k| k * 6.0)).unwrap_or(0.0)
}

/// Der laengste Lauf jeder Woche, sofern er wirklich lang ist.
fn lange_laeufe(einheiten: &[Einheit]) -> Vec<NaiveDate> {
    let mut v: Vec<NaiveDate> = Vec::new();
    for e in einheiten.iter().filter(|e| e.sport == "running") {
        let laengster = einheiten.iter().filter(|x| x.sport == "running" && montag(x.datum) == montag(e.datum)).map(minuten).fold(0.0, f64::max);
        if minuten(e) >= laengster && (minuten(e) >= LANG_AB_MIN || e.titel.to_lowercase().contains("lange")) {
            v.push(e.datum);
        }
    }
    v
}

/// Sucht fuer jede stoerende Krafteinheit den besten anderen Tag ihrer Woche:
/// zuerst einen freien, sonst den Tausch mit einer lockeren Einheit.
pub fn umziehen(einheiten: &[Einheit], ab: NaiveDate) -> Vec<Umzug> {
    let mut stand: Vec<Einheit> = einheiten.to_vec();
    let mut out = Vec::new();
    for nr in 0..stand.len() {
        let lang = lange_laeufe(&stand);
        let (datum, titel) = (stand[nr].datum, stand[nr].titel.clone());
        if datum < ab || !schwer(&stand[nr]) || !lang.contains(&(datum + Duration::days(1))) {
            continue;
        }
        let hart = |s: &[Einheit], d: NaiveDate, ausser: usize| s.iter().enumerate().any(|(i, e)| i != ausser && e.datum == d && e.intensitaet == "hart");
        let gut = |d: &NaiveDate| {
            *d != datum && *d >= ab && !lang.contains(&(*d + Duration::days(1))) && !lang.contains(d) && !(stand[nr].intensitaet == "hart" && (hart(&stand, *d - Duration::days(1), nr) || hart(&stand, *d + Duration::days(1), nr)))
        };
        let tage: Vec<NaiveDate> = (0..7).map(|i| montag(datum) + Duration::days(i)).filter(gut).collect();
        // Moeglichst nah am alten Tag, damit sich die Woche wenig aendert.
        let nah = |d: &NaiveDate| (*d - datum).num_days().abs();
        let frei = tage.iter().filter(|d| !stand.iter().any(|e| e.datum == **d)).min_by_key(|d| nah(d)).copied();
        let tausch = || {
            tage.iter()
                .filter_map(|d| {
                    let am_tag: Vec<usize> = (0..stand.len()).filter(|i| stand[*i].datum == *d).collect();
                    match am_tag[..] {
                        [i] if stand[i].sport != "strength" && stand[i].intensitaet != "hart" => Some((*d, i)),
                        _ => None,
                    }
                })
                .min_by_key(|(d, _)| nah(d))
        };
        let Some((auf, mit)) = frei.map(|d| (d, None)).or_else(|| tausch().map(|(d, i)| (d, Some(i)))) else { continue };
        let text = match mit {
            Some(i) => format!("„{titel}“ und „{}“ tauschen die Tage: Das Krafttraining liegt jetzt am {}, damit deine Beine vor dem langen Lauf frisch sind.", stand[i].titel, datum_kurz(auf)),
            None => format!("„{titel}“ liegt jetzt am {} statt am {}, damit deine Beine vor dem langen Lauf frisch sind.", datum_kurz(auf), datum_kurz(datum)),
        };
        if let Some(i) = mit {
            stand[i].datum = datum;
        }
        stand[nr].datum = auf;
        out.push(Umzug { nr, auf, mit, text });
    }
    out
}

/// Wendet die Umzuege auf einen neuen Plan an.
pub fn schonen(einheiten: &mut Vec<Einheit>, ab: NaiveDate) -> Vec<String> {
    let u = umziehen(einheiten, ab);
    for x in &u {
        if let Some(i) = x.mit {
            einheiten[i].datum = einheiten[x.nr].datum;
        }
        einheiten[x.nr].datum = x.auf;
    }
    einheiten.sort_by_key(|e| e.datum);
    u.into_iter().map(|x| x.text).collect()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Vorschlag {
    pub text: String,
    /// Eintrag und neuer Tag, in dieser Reihenfolge zu verschieben.
    pub wege: Vec<(i64, NaiveDate)>,
}

/// Vorschlaege fuer diese und naechste Woche im Kalender.
pub fn im_kalender(conn: &Connection, heute: NaiveDate) -> Result<Vec<Vorschlag>, PlanFehler> {
    // Wer die Tage frei waehlt, entscheidet selbst.
    if profil::laden(conn)?.freie_tage {
        return Ok(Vec::new());
    }
    let (g, _) = kalender::zeitraum_am(conn, montag(heute), montag(heute) + Duration::days(13), heute)?;
    let offen: Vec<_> = g.iter().filter(|e| e.status == "planned" && e.datum >= heute).collect();
    let einheiten: Vec<Einheit> = offen.iter().map(|e| e.als_einheit()).collect();
    let id = |i: usize| offen[i].id.unwrap_or_default();
    Ok(umziehen(&einheiten, heute)
        .into_iter()
        .map(|u| Vorschlag { wege: [Some((id(u.nr), u.auf)), u.mit.map(|m| (id(m), einheiten[u.nr].datum))].into_iter().flatten().collect(), text: u.text.replace("liegt jetzt", "liegt dann") })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::struktur::Uebung;

    fn e(tag: u32, sport: &str, titel: &str, min: f64, wie: &str) -> Einheit {
        let uebungen = if sport == "strength" { ["Kniebeuge", "Kreuzheben"].iter().map(|n| Uebung { name: n.to_string(), ..Default::default() }).collect() } else { Vec::new() };
        Einheit { datum: NaiveDate::from_ymd_opt(2026, 3, tag).unwrap(), sport: sport.into(), titel: titel.into(), dauer_min: Some(min), intensitaet: wie.into(), uebungen, ..Default::default() }
    }

    #[test]
    fn kraft_rueckt_vom_vortag_weg() {
        let ab = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
        // Woche vom 2. bis 8. Maerz, langer Lauf am Sonntag.
        let mut v = vec![e(3, "running", "Lauf", 40.0, "locker"), e(5, "rowing", "Rudern", 40.0, "locker"), e(7, "strength", "Kraft", 50.0, "mittel"), e(8, "running", "Langer Lauf", 110.0, "locker")];
        let t = schonen(&mut v, ab);
        assert_eq!(t.len(), 1);
        let kraft = v.iter().find(|x| x.sport == "strength").unwrap();
        assert_eq!(kraft.datum.to_string(), "2026-03-06");
        assert!(umziehen(&v, ab).is_empty());
    }

    #[test]
    fn tauscht_wenn_kein_tag_frei_ist() {
        let ab = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
        let mut v: Vec<Einheit> = (2..=6).map(|t| e(t, "rowing", "Rudern", 30.0, "locker")).collect();
        v.extend([e(7, "strength", "Kraft", 50.0, "mittel"), e(8, "running", "Langer Lauf", 110.0, "locker")]);
        let u = umziehen(&v, ab);
        assert_eq!((u.len(), u[0].auf.to_string(), u[0].mit), (1, "2026-03-06".into(), Some(4)));
        // Nur Oberkoerper stoert nicht.
        v[5].uebungen = vec![Uebung { name: "Bankdrücken".into(), ..Default::default() }];
        assert!(umziehen(&v, ab).is_empty());
    }
}
