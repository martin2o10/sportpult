//! Eigene Angaben zu einer Aktivitaet: Gefuehl, Anstrengung, Notiz, Wettkampf.

use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection, Error, OptionalExtension};

use crate::ziele::ZielFehler;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Eigen {
    /// 1 (schlecht) bis 5 (sehr gut)
    pub gefuehl: Option<i64>,
    /// 1 (kaum) bis 10 (alles gegeben)
    pub anstrengung: Option<i64>,
    /// "leicht", "passend" oder "hart", gemessen am Vorhaben
    pub empfinden: Option<String>,
    pub notiz: Option<String>,
    pub wettkampf: bool,
    pub offiziell_m: Option<f64>,
    pub offiziell_s: Option<f64>,
    pub goal_id: Option<i64>,
}

pub fn laden(conn: &Connection, id: i64) -> Result<Eigen, Error> {
    Ok(conn
        .query_row(
            "SELECT gefuehl, anstrengung, notiz, wettkampf, offiziell_m, offiziell_s, goal_id, empfinden FROM aktivitaet_eigen WHERE activity_id = ?1",
            [id],
            |r| {
                Ok(Eigen {
                    gefuehl: r.get(0)?,
                    anstrengung: r.get(1)?,
                    notiz: r.get(2)?,
                    wettkampf: r.get(3)?,
                    offiziell_m: r.get(4)?,
                    offiziell_s: r.get(5)?,
                    goal_id: r.get(6)?,
                    empfinden: r.get(7)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub fn speichern(conn: &Connection, id: i64, e: &Eigen) -> Result<(), ZielFehler> {
    let im = |w: Option<i64>, bis: i64| w.map_or(true, |w| (1..=bis).contains(&w));
    if !im(e.gefuehl, 5) || !im(e.anstrengung, 10) {
        return Err(ZielFehler::Eingabe("Der Wert liegt außerhalb der Skala".into()));
    }
    if e.empfinden.as_deref().is_some_and(|w| !matches!(w, "leicht" | "passend" | "hart")) {
        return Err(ZielFehler::Eingabe("Bitte leicht, passend oder zu hart wählen".into()));
    }
    if e.offiziell_m.is_some_and(|m| !(50.0..=1_000_000.0).contains(&m)) {
        return Err(ZielFehler::Eingabe("Die offizielle Strecke muss zwischen 50 m und 1.000 km liegen".into()));
    }
    if e.offiziell_s.is_some_and(|s| !(1.0..=864_000.0).contains(&s)) {
        return Err(ZielFehler::Eingabe("Bitte die offizielle Zeit prüfen".into()));
    }
    let notiz = e.notiz.as_deref().map(str::trim).filter(|n| !n.is_empty());
    // Nur was er geaendert oder ergaenzt hat, gilt gegenueber Garmin als gesagt.
    let gesagt = (laden(conn, id)?.wettkampf != e.wettkampf || e.wettkampf && (e.offiziell_m.is_some() || e.offiziell_s.is_some() || e.goal_id.is_some())).then_some(e.wettkampf);
    conn.execute(
        "INSERT INTO aktivitaet_eigen (activity_id, gefuehl, anstrengung, notiz, wettkampf, offiziell_m, offiziell_s, goal_id, empfinden, wettkampf_eigen)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(activity_id) DO UPDATE SET gefuehl = excluded.gefuehl, anstrengung = excluded.anstrengung, notiz = excluded.notiz,
           wettkampf = excluded.wettkampf, offiziell_m = excluded.offiziell_m, offiziell_s = excluded.offiziell_s, goal_id = excluded.goal_id, empfinden = excluded.empfinden,
           wettkampf_eigen = COALESCE(excluded.wettkampf_eigen, wettkampf_eigen),
           updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![id, e.gefuehl, e.anstrengung, notiz, e.wettkampf, e.offiziell_m.filter(|_| e.wettkampf), e.offiziell_s.filter(|_| e.wettkampf), e.goal_id.filter(|_| e.wettkampf), e.empfinden, gesagt],
    )?;
    Ok(())
}
