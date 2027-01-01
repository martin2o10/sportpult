//! Urlaub, Krankheit, lange Pause: Einheiten fallen aus, danach geht es sanft
//! weiter. Grundlage in docs/sportwissen.md, Abschnitt "Pause und Hitze".

use chrono::{DateTime, Duration, Local, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::Connection;

use crate::kalender::{self, datum_kurz};
use crate::struktur::Einheit;
use crate::{gemerkt, merken, uebungen, PlanFehler};

/// Ab so vielen Tagen ohne Training beginnt die App sanfter.
pub const PAUSE_AB: i64 = 10;
const ERLEDIGT: &str = "wiedereinstieg_ab";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Wiedereinstieg {
    pub tage: i64,
    pub text: String,
    pub einheiten: usize,
}

/// Anteil des geplanten Umfangs in der ersten und zweiten Woche danach.
fn anteile(tage: i64) -> [f64; 2] {
    if tage >= 14 { [0.5, 0.7] } else { [0.7, 1.0] }
}

fn trainingstage(conn: &Connection, heute: NaiveDate) -> Result<Vec<NaiveDate>, PlanFehler> {
    let ab = (heute - Duration::days(400)).to_string();
    let roh: Vec<String> = conn.prepare("SELECT start_time FROM einheit WHERE start_time >= ?1 ORDER BY start_time")?.query_map([ab], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(roh.iter().filter_map(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Local).date_naive()).filter(|d| *d <= heute).collect())
}

fn offene(conn: &Connection, von: NaiveDate, bis: NaiveDate, heute: NaiveDate) -> Result<Vec<kalender::Eintrag>, PlanFehler> {
    // Mit Rand, weil eine Einheit auch an einem anderen Tag der Woche erledigt sein kann.
    let (g, _) = kalender::zeitraum_am(conn, von - Duration::days(6), bis + Duration::days(6), heute)?;
    Ok(g.into_iter().filter(|e| e.status == "planned" && (von..=bis).contains(&e.datum)).collect())
}

/// Liegt gerade eine lange Pause hinter dem Nutzer, und kommt noch Training?
pub fn stand(conn: &Connection, heute: NaiveDate) -> Result<Option<Wiedereinstieg>, PlanFehler> {
    let tage = trainingstage(conn, heute)?;
    let Some(letzter) = tage.last() else { return Ok(None) };
    let (beginn, pause) = match tage.windows(2).rev().find(|w| (w[1] - w[0]).num_days() >= PAUSE_AB) {
        _ if (heute - *letzter).num_days() >= PAUSE_AB => (*letzter, (heute - *letzter).num_days()),
        // Gerade erst wieder angefangen.
        Some(w) if (heute - w[1]).num_days() <= 3 => (w[0], (w[1] - w[0]).num_days()),
        _ => return Ok(None),
    };
    if gemerkt(conn, ERLEDIGT)?.as_deref() == Some(beginn.to_string().as_str()) {
        return Ok(None);
    }
    let einheiten = offene(conn, heute, heute + Duration::days(13), heute)?.len();
    if einheiten == 0 {
        return Ok(None);
    }
    let [a, b] = anteile(pause);
    let text = if b < 1.0 {
        format!("Diese Woche etwa {:.0} Prozent des Plans, nächste Woche {:.0} Prozent, alles ruhig. Danach geht es normal weiter.", a * 100.0, b * 100.0)
    } else {
        format!("Eine Woche lang etwa {:.0} Prozent des Plans und alles ruhig. Danach geht es normal weiter.", a * 100.0)
    };
    Ok(Some(Wiedereinstieg { tage: pause, text, einheiten }))
}

/// Merkt, dass der Vorschlag fuer diese Pause erledigt ist, mit oder ohne Aenderung.
pub fn erledigen(conn: &Connection, sanft: bool, heute: NaiveDate) -> Result<usize, PlanFehler> {
    let tage = trainingstage(conn, heute)?;
    let w = stand(conn, heute)?;
    let Some(w) = w else { return Ok(0) };
    let beginn = match tage.last() {
        Some(l) if (heute - *l).num_days() >= PAUSE_AB => *l,
        _ => tage.windows(2).rev().find(|w| (w[1] - w[0]).num_days() >= PAUSE_AB).map(|w| w[0]).unwrap_or(heute),
    };
    merken(conn, ERLEDIGT, &beginn.to_string())?;
    if sanft { sanft_ab(conn, heute, w.tage, heute) } else { Ok(0) }
}

fn sanft_ab(conn: &Connection, ab: NaiveDate, tage: i64, heute: NaiveDate) -> Result<usize, PlanFehler> {
    let mut n = 0;
    for (woche, anteil) in anteile(tage).into_iter().enumerate().filter(|(_, a)| *a < 1.0) {
        let von = ab + Duration::days(7 * woche as i64);
        for e in offene(conn, von, von + Duration::days(6), heute)? {
            let neu = sanfter(&e.als_einheit(), anteil);
            conn.execute(
                "UPDATE planned_workouts SET duration_s = ?2, distance_m = ?3 WHERE id = ?1",
                sportpult_core::rusqlite::params![e.id, neu.dauer_min.map(|m| m * 60.0), neu.strecke_km.map(|k| k * 1000.0)],
            )?;
            uebungen::einheit_setzen(conn, e.id.unwrap_or_default(), &neu)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Kuerzer und ruhig. Kraft behaelt die Uebungen, mit weniger Saetzen.
pub fn sanfter(e: &Einheit, anteil: f64) -> Einheit {
    let mut n = e.clone();
    let fuenfer = |m: f64| ((m * anteil / 5.0).round() * 5.0).max(10.0);
    n.dauer_min = e.dauer_min.map(fuenfer);
    n.strecke_km = e.strecke_km.map(|k| (k * anteil * 2.0).round() / 2.0).filter(|k| *k > 0.0);
    n.intensitaet = "locker".into();
    for u in &mut n.uebungen {
        u.saetze = u.saetze.map(|s| ((s as f64 * anteil).ceil() as u32).clamp(1, 2));
        u.gewicht_kg = u.gewicht_kg.map(|k| (k * anteil.max(0.6) * 2.0).round() / 2.0);
        u.hinweis = "Nimm deutlich weniger Gewicht als vor der Pause.".into();
    }
    if e.sport != "strength" {
        // Schnelle Stuecke passen nach einer Pause nicht, darum ein einziger ruhiger Teil.
        n.aufbau = vec![crate::struktur::Abschnitt {
            teil: "Ganz ruhig".into(),
            dauer_min: n.dauer_min,
            intensitaet: "locker".into(),
            vorgabe: format!("Du kannst die ganze Zeit in Sätzen reden.{}", if e.sport == "running" { " Gehpausen sind in Ordnung." } else { "" }),
            ..Default::default()
        }];
    }
    n.warum = "Nach einer Pause lässt die Ausdauer zuerst nach. Ein sanfter Anfang gibt deinem Körper Zeit, sich wieder zu gewöhnen.".into();
    n
}

/// Urlaub eintragen: was in der Zeit liegt, faellt aus, danach geht es sanft los.
pub fn urlaub(conn: &Connection, von: NaiveDate, bis: NaiveDate, heute: NaiveDate) -> Result<String, PlanFehler> {
    if bis < von || bis < heute {
        return Err(PlanFehler::Eingabe("Bitte prüf die beiden Tage: Das Ende liegt vor dem Anfang oder in der Vergangenheit.".into()));
    }
    if (bis - von).num_days() > 120 {
        return Err(PlanFehler::Eingabe("Bei mehr als vier Monaten Pause erstellst du danach am besten einen neuen Plan.".into()));
    }
    let weg = offene(conn, von.max(heute), bis, heute)?;
    for e in &weg {
        kalender::ausfallen(conn, e.id.unwrap_or_default(), true)?;
    }
    let tage = (bis - von).num_days() + 1;
    let danach = if tage >= PAUSE_AB { sanft_ab(conn, bis + Duration::days(1), tage, heute)? } else { 0 };
    let aus = match weg.len() {
        0 => "In dieser Zeit war nichts geplant.".to_string(),
        1 => "Eine Einheit fällt aus.".into(),
        n => format!("{n} Einheiten fallen aus."),
    };
    Ok(if danach > 0 { format!("{aus} Ab {} steigst du mit {danach} kürzeren, ruhigen Einheiten wieder ein.", datum_kurz(bis + Duration::days(1))) } else { aus })
}
