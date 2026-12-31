//! Wenn das Training anders laeuft als geplant: Was ist diese Woche offen
//! geblieben, was laesst sich noch unterbringen, und lohnt es sich, den Plan
//! anzupassen? Es sind Vorschlaege, entscheiden tut der Nutzer.

use chrono::{Duration, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::Connection;

use crate::kalender::{zeitraum_am, Eintrag, Erledigt};
use crate::wochen::montag;
use crate::{profil, PlanFehler};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Offen {
    pub id: i64,
    pub datum: NaiveDate,
    pub sport: String,
    pub titel: String,
    /// Neuer Tag, None heisst: ausfallen lassen.
    pub auf: Option<NaiveDate>,
    pub grund: String,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Stand {
    /// Einheiten dieser Woche, deren Tag vorbei ist, mit Vorschlag.
    pub offen: Vec<Offen>,
    /// In den letzten zwei Wochen lief vieles anders als geplant.
    pub abweichend: bool,
}

fn hart(e: &Eintrag) -> bool {
    e.einheit.as_ref().is_some_and(|x| x.intensitaet == "hart")
}

pub fn stand(conn: &Connection, heute: NaiveDate) -> Result<Stand, PlanFehler> {
    let mo = montag(heute);
    let (geplant, erledigt) = zeitraum_am(conn, mo - Duration::weeks(2), mo + Duration::days(6), heute)?;
    let diese = |d: NaiveDate| d >= mo;
    let g: Vec<&Eintrag> = geplant.iter().filter(|g| diese(g.datum)).collect();
    let e: Vec<&Erledigt> = erledigt.iter().filter(|e| diese(e.datum)).collect();
    Ok(Stand {
        // Ohne feste Tage gibt es innerhalb der Woche nichts Verpasstes.
        offen: if profil::laden(conn)?.freie_tage { Vec::new() } else { vorschlagen(&g, &e, heute) },
        abweichend: abweichend(&geplant, &erledigt, heute),
    })
}

/// Hoechstens eine Einheit wird nachgeholt, und nur an einem freien Tag. Alles
/// andere faellt weg, damit sich am Wochenende nichts staut.
fn vorschlagen(geplant: &[&Eintrag], erledigt: &[&Erledigt], heute: NaiveDate) -> Vec<Offen> {
    let sonntag = montag(heute) + Duration::days(6);
    let mut verpasst: Vec<&&Eintrag> = geplant.iter().filter(|g| g.status == "planned" && g.datum < heute).collect();
    // Zuerst, was diese Woche noch gar nicht vorkam, dann die laengste Einheit.
    let fehlt = |g: &Eintrag| !erledigt.iter().any(|e| e.sport == g.sport) && !geplant.iter().any(|x| x.sport == g.sport && x.datum >= heute && x.status == "planned");
    verpasst.sort_by(|a, b| fehlt(b).cmp(&fehlt(a)).then(b.dauer_s.unwrap_or(0.0).total_cmp(&a.dauer_s.unwrap_or(0.0))));
    let frei = |d: &NaiveDate| !geplant.iter().any(|g| g.datum == *d && g.status != "skipped") && !erledigt.iter().any(|e| e.datum == *d);
    let neben_hart = |d: NaiveDate| geplant.iter().any(|g| hart(g) && g.status != "skipped" && (g.datum - d).num_days().abs() == 1);
    let mut eigenes: f64 = erledigt.iter().filter(|e| !e.geplant && e.teil_von.is_none()).map(|e| e.zeit_s).sum();
    let mut nachgeholt = false;
    let mut out: Vec<Offen> = verpasst
        .into_iter()
        .map(|g| {
            let dauer = g.dauer_s.unwrap_or(2700.0);
            let tag = heute.iter_days().take_while(|d| *d <= sonntag).filter(frei).find(|d| !hart(g) || !neben_hart(*d));
            let (auf, grund) = if eigenes >= dauer * 0.7 {
                eigenes -= dauer;
                (None, "Du hast dafür schon etwas anderes trainiert.")
            } else if nachgeholt {
                (None, "Mehr als eine Einheit nachzuholen, macht den Rest der Woche zu voll.")
            } else if let Some(tag) = tag {
                nachgeholt = true;
                (Some(tag), "An dem Tag ist noch nichts geplant.")
            } else {
                (None, "Bis Sonntag passt sie nicht mehr gut hinein.")
            };
            Offen { id: g.id.unwrap_or_default(), datum: g.datum, sport: g.sport.clone(), titel: g.titel.clone(), auf, grund: grund.into() }
        })
        .collect();
    out.sort_by_key(|o| o.datum);
    out
}

/// Mindestens drei geplante Einheiten in 14 Tagen, davon die Haelfte offen oder
/// gestrichen, oder drei eigene, die ein Drittel der Zeit ausmachen.
fn abweichend(geplant: &[Eintrag], erledigt: &[Erledigt], heute: NaiveDate) -> bool {
    let ab = heute - Duration::days(14);
    let g: Vec<&Eintrag> = geplant.iter().filter(|g| g.datum >= ab && g.datum < heute).collect();
    // Vor der ersten geplanten Einheit gab es keinen Plan, von dem man abweicht.
    let Some(beginn) = g.iter().map(|g| g.datum).min().filter(|_| g.len() >= 3) else { return false };
    let offen = g.iter().filter(|g| g.status != "done").count();
    let e: Vec<&Erledigt> = erledigt.iter().filter(|e| e.datum >= beginn).collect();
    let eigene: Vec<f64> = e.iter().filter(|e| !e.geplant && e.teil_von.is_none()).map(|e| e.zeit_s).collect();
    offen * 2 >= g.len() || (eigene.len() >= 3 && eigene.iter().sum::<f64>() * 3.0 >= e.iter().map(|e| e.zeit_s).sum())
}
