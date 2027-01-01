//! Beim Plan mitreden: Uebungen tauschen, sperren und eigene Werte festlegen,
//! einmal oder fuer immer. Was hier steht, gilt auch fuer jeden neuen Plan.

use chrono::{Duration, NaiveDate};
use serde::Serialize;
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::struktur::{Einheit, Uebung};
use crate::uebungen::{self, einheit_setzen};
use crate::{ablauf, kalender, profil, PlanFehler};

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Wunsch {
    pub name: String,
    pub gesperrt: bool,
    pub saetze: Option<u32>,
    pub wiederholungen: Option<String>,
    pub gewicht_kg: Option<f64>,
}

pub fn wuensche(conn: &Connection) -> Result<Vec<Wunsch>, PlanFehler> {
    let v = conn
        .prepare("SELECT name, gesperrt, saetze, wiederholungen, gewicht_kg FROM uebung_wunsch ORDER BY name")?
        .query_map([], |r| Ok(Wunsch { name: r.get(0)?, gesperrt: r.get(1)?, saetze: r.get(2)?, wiederholungen: r.get(3)?, gewicht_kg: r.get(4)? }))?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn gesperrte(conn: &Connection) -> Result<Vec<String>, PlanFehler> {
    Ok(wuensche(conn)?.into_iter().filter(|w| w.gesperrt).map(|w| w.name).collect())
}

/// "Mag ich nicht" setzen oder wieder erlauben. Beim Erlauben gilt das auch
/// fuer dieselbe Uebung unter anderem Namen.
pub fn sperren(conn: &Connection, name: &str, gesperrt: bool) -> Result<(), PlanFehler> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PlanFehler::Eingabe("Bitte eine Übung angeben".into()));
    }
    if gesperrt {
        conn.execute("INSERT INTO uebung_wunsch (name, gesperrt) VALUES (?1, 1) ON CONFLICT(name) DO UPDATE SET gesperrt = 1", [name])?;
        return Ok(());
    }
    for n in gesperrte(conn)?.iter().filter(|n| gleich(n, name)) {
        conn.execute("UPDATE uebung_wunsch SET gesperrt = 0 WHERE name = ?1", [n])?;
    }
    Ok(())
}

/// Vergisst feste Werte, eine Sperre bleibt.
pub fn aufheben(conn: &Connection, name: &str) -> Result<(), PlanFehler> {
    conn.execute("UPDATE uebung_wunsch SET saetze = NULL, wiederholungen = NULL, gewicht_kg = NULL WHERE name = ?1", [name])?;
    Ok(())
}

fn gleich(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase() || uebungen::finden(a).zip(uebungen::finden(b)).is_some_and(|(a, b)| a.key == b.key)
}

fn pruefen(u: &Uebung) -> Result<(), PlanFehler> {
    let e = |t: &str| Err(PlanFehler::Eingabe(t.into()));
    if u.name.trim().is_empty() {
        return e("Bitte einen Namen für die Übung eintragen.");
    }
    if u.saetze.is_some_and(|s| !(1..=20).contains(&s)) {
        return e("Die Zahl der Sätze muss zwischen 1 und 20 liegen.");
    }
    if u.gewicht_kg.is_some_and(|k| !(0.0..=1000.0).contains(&k)) {
        return e("Bitte das Gewicht prüfen.");
    }
    if u.wiederholungen.chars().count() > 40 {
        return e("Die Wiederholungen sind zu lang, zum Beispiel reicht „8 bis 10“.");
    }
    Ok(())
}

/// Bringt Einheiten mit den Wuenschen in Einklang: Gesperrtes wird getauscht,
/// feste Werte gelten. Liefert ganze Saetze zu dem, was sich geaendert hat.
pub fn anwenden(conn: &Connection, einheiten: &mut [Einheit]) -> Result<Vec<String>, PlanFehler> {
    let w = wuensche(conn)?;
    if w.is_empty() {
        return Ok(Vec::new());
    }
    let g = uebungen::geraete(&profil::laden(conn)?.ausruestung);
    let gesperrt: Vec<String> = w.iter().filter(|w| w.gesperrt).map(|w| w.name.clone()).collect();
    let mut saetze: Vec<String> = Vec::new();
    for e in einheiten.iter_mut() {
        let mut i = 0;
        while i < e.uebungen.len() {
            let name = e.uebungen[i].name.clone();
            if gesperrt.iter().any(|n| gleich(n, &name)) {
                let schon: Vec<String> = e.uebungen.iter().map(|u| u.name.clone()).collect();
                let text = match uebungen::alternativen(&name, &g, &gesperrt, &schon).first() {
                    Some(neu) => {
                        let alt = &e.uebungen[i];
                        e.uebungen[i] = Uebung { saetze: alt.saetze.or(Some(neu.saetze)), ..neu.als_uebung() };
                        format!("Statt „{name}“, das du nicht magst, steht jetzt „{}“ im Plan.", neu.name)
                    }
                    None => {
                        e.uebungen.remove(i);
                        format!("„{name}“ magst du nicht, die Übung ist gestrichen.")
                    }
                };
                if !saetze.contains(&text) {
                    saetze.push(text);
                }
                continue;
            }
            if let Some(x) = w.iter().find(|w| !w.gesperrt && w.name.to_lowercase() == name.to_lowercase()) {
                let u = &mut e.uebungen[i];
                u.saetze = x.saetze.or(u.saetze);
                u.gewicht_kg = x.gewicht_kg.or(u.gewicht_kg);
                if let Some(t) = &x.wiederholungen {
                    u.wiederholungen = t.clone();
                }
            }
            i += 1;
        }
    }
    Ok(saetze)
}

/// Aendert, tauscht, ergaenzt oder streicht eine Uebung einer Einheit.
/// `nr`: Stelle in der Liste, hinter dem Ende wird ergaenzt. `neu` None streicht.
/// `immer`: gilt fuer alle kommenden Einheiten und jeden neuen Plan.
pub fn aendern(conn: &Connection, id: i64, nr: usize, neu: Option<&Uebung>, immer: bool, heute: NaiveDate) -> Result<usize, PlanFehler> {
    if let Some(u) = neu {
        pruefen(u)?;
    }
    let datum: Option<String> = conn.query_row("SELECT substr(planned_at, 1, 10) FROM planned_workouts WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    let tag: NaiveDate = datum.and_then(|d| d.parse().ok()).ok_or_else(|| PlanFehler::Eingabe("Den Eintrag gibt es nicht mehr".into()))?;
    // Ueber den Kalender lesen, damit auch Uebungen aus einem Textplan da sind.
    let (am_tag, _) = kalender::zeitraum_am(conn, tag, tag, heute)?;
    let eintrag = am_tag.iter().find(|e| e.id == Some(id)).ok_or_else(|| PlanFehler::Eingabe("Den Eintrag gibt es nicht mehr".into()))?;
    let mut e = eintrag.als_einheit();
    let alt = e.uebungen.get(nr).cloned();
    match (neu, &alt) {
        (Some(u), Some(_)) => e.uebungen[nr] = u.clone(),
        (Some(u), None) => e.uebungen.push(u.clone()),
        (None, Some(_)) => {
            e.uebungen.remove(nr);
        }
        (None, None) => return Err(PlanFehler::Eingabe("Diese Übung steht nicht mehr in der Einheit".into())),
    }
    einheit_setzen(conn, id, &e)?;
    let mut n = 1;
    let (true, Some(alt)) = (immer, alt) else { return Ok(n) };
    festlegen(conn, &alt, neu)?;
    let (kommend, _) = kalender::zeitraum_am(conn, heute, heute + Duration::days(400), heute)?;
    for k in kommend.iter().filter(|k| k.status == "planned" && k.id != Some(id)) {
        let mut e = k.als_einheit();
        let Some(i) = e.uebungen.iter().position(|u| u.name.to_lowercase() == alt.name.to_lowercase()) else { continue };
        match neu {
            Some(u) => e.uebungen[i] = u.clone(),
            None => {
                e.uebungen.remove(i);
            }
        }
        einheit_setzen(conn, k.id.unwrap_or_default(), &e)?;
        n += 1;
    }
    Ok(n)
}

/// Haelt feste Werte fuer jeden neuen Plan fest, wenn es dieselbe Uebung bleibt.
fn festlegen(conn: &Connection, alt: &Uebung, neu: Option<&Uebung>) -> Result<(), PlanFehler> {
    if let Some(u) = neu.filter(|u| u.name.to_lowercase() == alt.name.to_lowercase()) {
        conn.execute(
            "INSERT INTO uebung_wunsch (name, saetze, wiederholungen, gewicht_kg) VALUES (?1, ?2, NULLIF(?3, ''), ?4)
             ON CONFLICT(name) DO UPDATE SET saetze = excluded.saetze, wiederholungen = excluded.wiederholungen, gewicht_kg = excluded.gewicht_kg",
            params![u.name.trim(), u.saetze, u.wiederholungen.trim(), u.gewicht_kg],
        )?;
    }
    Ok(())
}

/// Wie `aendern`, aber im Vorschlag. `einheit`: Stelle im Plan.
pub fn im_vorschlag(conn: &Connection, einheit: usize, nr: usize, neu: Option<&Uebung>, immer: bool) -> Result<(), PlanFehler> {
    if let Some(u) = neu {
        pruefen(u)?;
    }
    let weg = || PlanFehler::Eingabe("Diese Übung steht nicht mehr im Vorschlag".into());
    let mut alle = ablauf::vorschlag(conn)?.ok_or_else(weg)?.plan.einheiten;
    let liste = &mut alle.get_mut(einheit).ok_or_else(weg)?.uebungen;
    let alt = liste.get(nr).cloned();
    match (neu, &alt) {
        (Some(u), Some(_)) => liste[nr] = u.clone(),
        (Some(u), None) => liste.push(u.clone()),
        (None, Some(_)) => {
            liste.remove(nr);
        }
        (None, None) => return Err(weg()),
    }
    if let (true, Some(alt)) = (immer, alt) {
        festlegen(conn, &alt, neu)?;
        for e in &mut alle {
            match neu {
                Some(u) => e.uebungen.iter_mut().filter(|x| x.name.to_lowercase() == alt.name.to_lowercase()).for_each(|x| *x = u.clone()),
                None => e.uebungen.retain(|x| x.name.to_lowercase() != alt.name.to_lowercase()),
            }
        }
    }
    ablauf::vorschlag_aendern(conn, alle)
}

/// "Mag ich nicht": sperrt die Uebung und tauscht sie ueberall, wo sie noch kommt.
pub fn nicht_moegen(conn: &Connection, name: &str, heute: NaiveDate) -> Result<Vec<String>, PlanFehler> {
    sperren(conn, name, true)?;
    if let Some(v) = ablauf::vorschlag(conn)? {
        let mut e = v.plan.einheiten;
        anwenden(conn, &mut e)?;
        ablauf::vorschlag_aendern(conn, e)?;
    }
    let (kommend, _) = kalender::zeitraum_am(conn, heute, heute + Duration::days(400), heute)?;
    let mut saetze = Vec::new();
    for k in kommend.iter().filter(|k| k.status == "planned" && k.einheit.is_some()) {
        let alt = k.als_einheit();
        let mut neu = [alt.clone()];
        for s in anwenden(conn, &mut neu)? {
            if !saetze.contains(&s) {
                saetze.push(s);
            }
        }
        if neu[0] != alt {
            einheit_setzen(conn, k.id.unwrap_or_default(), &neu[0])?;
        }
    }
    Ok(saetze)
}
