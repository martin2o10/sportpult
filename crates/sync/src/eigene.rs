//! Aktivitaeten, die der Nutzer selbst eintraegt, weil keine Uhr mitlief. Sie
//! liegen neben den aufgezeichneten in `activity` und zaehlen ueberall mit. Nur
//! sie lassen sich in der App aendern und loeschen.

use chrono::{DateTime, Local, NaiveDate, NaiveTime, SecondsFormat, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::connector::SyncError;
use crate::engine::resolve_exercise;
use crate::merge::EIGEN;
use crate::sport::canonical_sport;

/// Mehrere gleiche Saetze einer Uebung.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Saetze {
    pub uebung: String,
    pub saetze: u32,
    pub wiederholungen: Option<u32>,
    /// Statt Wiederholungen, z. B. beim Unterarmstuetz.
    pub sekunden: Option<u32>,
    pub kg: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Eigene {
    pub id: Option<i64>,
    /// Genaue Sportart wie bei Garmin, z. B. "road_biking" oder "strength".
    pub art: String,
    pub datum: NaiveDate,
    /// "18:30", leer heisst unbekannt
    pub uhrzeit: Option<String>,
    pub dauer_min: f64,
    /// "leicht", "passend" oder "hart"
    pub empfinden: Option<String>,
    pub name: Option<String>,
    pub distanz_m: Option<f64>,
    pub hoehenmeter: Option<f64>,
    pub notiz: Option<String>,
    pub uebungen: Vec<Saetze>,
}

fn eingabe(msg: &str) -> SyncError {
    SyncError::Eingabe(msg.into())
}

fn text(t: &Option<String>) -> Option<&str> {
    t.as_deref().map(str::trim).filter(|t| !t.is_empty())
}

/// Prueft alles und liefert den Beginn in UTC.
fn pruefen(e: &Eigene, jetzt: DateTime<Local>) -> Result<DateTime<Utc>, SyncError> {
    if e.art.trim().is_empty() {
        return Err(eingabe("Bitte eine Sportart wählen."));
    }
    if e.datum > jetzt.date_naive() {
        return Err(eingabe("Das Datum liegt in der Zukunft. Eine Einheit für später kannst du im Kalender planen."));
    }
    if e.datum < jetzt.date_naive() - chrono::Duration::days(36_525) {
        return Err(eingabe("Bitte das Datum prüfen."));
    }
    if !(1.0..=1440.0).contains(&e.dauer_min) {
        return Err(eingabe("Die Dauer muss zwischen einer Minute und 24 Stunden liegen."));
    }
    if e.distanz_m.is_some_and(|m| !(1.0..=1_000_000.0).contains(&m)) {
        return Err(eingabe("Die Strecke muss zwischen 1 m und 1.000 km liegen."));
    }
    if e.hoehenmeter.is_some_and(|m| !(0.0..=20_000.0).contains(&m)) {
        return Err(eingabe("Die Höhenmeter müssen zwischen 0 und 20.000 liegen."));
    }
    if e.empfinden.as_deref().is_some_and(|w| !matches!(w, "leicht" | "passend" | "hart")) {
        return Err(eingabe("Bitte leicht, passend oder zu hart wählen."));
    }
    for u in &e.uebungen {
        if u.uebung.trim().is_empty() {
            return Err(eingabe("Bitte bei jeder Übung einen Namen eintragen."));
        }
        if !(1..=50).contains(&u.saetze) || u.wiederholungen.is_some_and(|w| !(1..=1000).contains(&w)) || u.sekunden.is_some_and(|s| !(1..=7200).contains(&s)) || u.kg.is_some_and(|k| !(0.0..=1000.0).contains(&k)) {
            return Err(eingabe("Bitte Sätze, Wiederholungen und Gewicht prüfen."));
        }
    }
    let zeit = match text(&e.uhrzeit) {
        Some(t) => NaiveTime::parse_from_str(t.get(..5).unwrap_or(t), "%H:%M").map_err(|_| eingabe("Bitte die Uhrzeit prüfen."))?,
        None => NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default(),
    };
    let start = Local.from_local_datetime(&e.datum.and_time(zeit)).earliest().ok_or_else(|| eingabe("Bitte die Uhrzeit prüfen."))?;
    if text(&e.uhrzeit).is_some() && start > jetzt {
        return Err(eingabe("Die Uhrzeit liegt in der Zukunft."));
    }
    Ok(start.with_timezone(&Utc))
}

/// Legt eine Aktivitaet an oder aendert sie. Der Aufrufer fasst alles in eine
/// Transaktion.
pub fn speichern(conn: &Connection, e: &Eigene, jetzt: DateTime<Local>) -> Result<i64, SyncError> {
    let start = pruefen(e, jetzt)?.to_rfc3339_opts(SecondsFormat::Secs, true);
    let sport = canonical_sport(&e.art);
    let werte = params![start, e.dauer_min * 60.0, sport, e.art, text(&e.name), e.distanz_m, e.hoehenmeter, text(&e.uhrzeit).is_none(), e.id];
    let id = match e.id {
        Some(id) => {
            let n = conn.execute(
                "UPDATE activity SET start_time = ?1, duration_s = ?2, sport_type = ?3, source_sport = ?4, name = ?5, distance_m = ?6,
                        elevation_gain_m = ?7, ohne_uhrzeit = ?8, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?9 AND source_master = 'manual'",
                werte,
            )?;
            if n == 0 {
                return Err(eingabe("Diese Aktivität kannst du hier nicht ändern."));
            }
            id
        }
        None => {
            conn.execute(
                "INSERT INTO activity (start_time, duration_s, sport_type, source_sport, name, distance_m, elevation_gain_m, ohne_uhrzeit, id, source_master)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'manual')",
                werte,
            )?;
            let id = conn.last_insert_rowid();
            conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'manual', lower(hex(randomblob(16))))", [id])?;
            id
        }
    };
    conn.execute(
        "INSERT INTO aktivitaet_eigen (activity_id, empfinden, notiz) VALUES (?1, ?2, ?3)
         ON CONFLICT(activity_id) DO UPDATE SET empfinden = excluded.empfinden, notiz = excluded.notiz, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![id, e.empfinden, text(&e.notiz)],
    )?;
    conn.execute("DELETE FROM strength_set WHERE activity_id = ?1", [id])?;
    let mut nr = 0;
    for u in &e.uebungen {
        let uebung = resolve_exercise(conn, EIGEN, u.uebung.trim())?;
        for _ in 0..u.saetze {
            nr += 1;
            conn.execute(
                "INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, duration_s, weight_kg, performed_at, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'manual')",
                params![id, uebung, nr, u.wiederholungen, u.sekunden, u.kg.filter(|k| *k > 0.0), start],
            )?;
        }
    }
    Ok(id)
}

/// Fuer das Formular. None, wenn die Aktivitaet nicht selbst eingetragen ist.
pub fn laden(conn: &Connection, id: i64) -> Result<Option<Eigene>, SyncError> {
    let e = conn
        .query_row(
            "SELECT a.start_time, a.duration_s, COALESCE(a.source_sport, a.sport_type), a.name, a.distance_m, a.elevation_gain_m, a.ohne_uhrzeit, w.empfinden, w.notiz
             FROM activity a LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id WHERE a.id = ?1 AND a.source_master = 'manual'",
            [id],
            |r| {
                let start = DateTime::parse_from_rfc3339(&r.get::<_, String>(0)?).map(|t| t.with_timezone(&Local)).unwrap_or_default();
                Ok(Eigene {
                    id: Some(id),
                    art: r.get(2)?,
                    datum: start.date_naive(),
                    uhrzeit: (!r.get::<_, bool>(6)?).then(|| start.format("%H:%M").to_string()),
                    dauer_min: r.get::<_, f64>(1)? / 60.0,
                    empfinden: r.get(7)?,
                    name: r.get(3)?,
                    distanz_m: r.get(4)?,
                    hoehenmeter: r.get(5)?,
                    notiz: r.get(8)?,
                    uebungen: Vec::new(),
                })
            },
        )
        .optional()?;
    let Some(mut e) = e else { return Ok(None) };
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, s.reps, s.weight_kg, s.duration_s FROM strength_set s JOIN exercise e ON e.id = s.exercise_id WHERE s.activity_id = ?1 ORDER BY s.set_number",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(r) = rows.next()? {
        let neu = Saetze { uebung: r.get(0)?, saetze: 1, wiederholungen: r.get(1)?, sekunden: r.get::<_, Option<f64>>(3)?.map(|s| s.round() as u32), kg: r.get(2)? };
        match e.uebungen.last_mut() {
            Some(u) if (&u.uebung, u.wiederholungen, u.sekunden, u.kg) == (&neu.uebung, neu.wiederholungen, neu.sekunden, neu.kg) => u.saetze += 1,
            _ => e.uebungen.push(neu),
        }
    }
    Ok(Some(e))
}

/// Loescht eine selbst eingetragene Aktivitaet. Eine damit abgehakte Einheit
/// ist danach wieder offen.
pub fn loeschen(conn: &Connection, id: i64) -> Result<(), SyncError> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM merge_review WHERE candidate_source = 'manual'
           AND candidate_external_id IN (SELECT external_id FROM activity_source_link WHERE activity_id = ?1 AND source = 'manual')",
        [id],
    )?;
    tx.execute("UPDATE planned_workouts SET zuordnung = 'auto' WHERE activity_id = ?1", [id])?;
    if tx.execute("DELETE FROM activity WHERE id = ?1 AND source_master = 'manual'", [id])? == 0 {
        return Err(eingabe("Diese Aktivität kannst du hier nicht löschen."));
    }
    tx.commit()?;
    Ok(())
}
