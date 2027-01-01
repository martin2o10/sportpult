//! Benachrichtigungen: hoechstens eine am Tag, zur gewaehlten Uhrzeit, mit allem,
//! was es zu sagen gibt. Ab 21 Uhr Ruhe, kein Nachhaken bei Versaeumtem. Diese
//! Datei entscheidet nur, gezeigt wird in src-tauri/src/benachrichtigung.rs.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};
use sportpult_analysis::{bestleistungen, teilen};
use sportpult_core::rusqlite::{Connection, OptionalExtension};
use sportpult_core::sportart::bezeichnung;

use crate::wochen::montag;
use crate::{gemerkt, kalender, merken, profil, uebungen, PlanFehler};

const EINSTELLUNG: &str = "hinweise";
const ZULETZT: &str = "hinweis_zuletzt";
const RUHE_AB: NaiveTime = match NaiveTime::from_hms_opt(21, 0, 0) {
    Some(t) => t,
    None => NaiveTime::MIN,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Einstellung {
    /// "19:00"
    pub uhrzeit: String,
    pub einheit: bool,
    pub uebung: bool,
    pub auswertung: bool,
    pub bestleistung: bool,
    pub woche: bool,
    /// Beim Schliessen laeuft Sportpult unten rechts weiter.
    pub hintergrund: bool,
}

impl Default for Einstellung {
    fn default() -> Self {
        Self { uhrzeit: "19:00".into(), einheit: true, uebung: true, auswertung: true, bestleistung: true, woche: true, hintergrund: true }
    }
}

impl Einstellung {
    fn zeit(&self) -> NaiveTime {
        NaiveTime::parse_from_str(&self.uhrzeit, "%H:%M").unwrap_or(NaiveTime::from_hms_opt(19, 0, 0).unwrap_or_default())
    }

    pub fn etwas_an(&self) -> bool {
        self.einheit || self.uebung || self.auswertung || self.bestleistung || self.woche
    }
}

pub fn einstellung(conn: &Connection) -> Result<Einstellung, PlanFehler> {
    Ok(gemerkt(conn, EINSTELLUNG)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
}

pub fn einstellen(conn: &Connection, e: &Einstellung) -> Result<(), PlanFehler> {
    let gut = NaiveTime::parse_from_str(&e.uhrzeit, "%H:%M").is_ok_and(|t| t < RUHE_AB && t >= NaiveTime::from_hms_opt(6, 0, 0).unwrap_or_default());
    if !gut {
        return Err(PlanFehler::Eingabe("Bitte wähl eine Uhrzeit zwischen 6 und 21 Uhr. Danach ist Ruhe.".into()));
    }
    merken(conn, EINSTELLUNG, &serde_json::to_string(e).map_err(|e| PlanFehler::Eingabe(e.to_string()))?)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hinweis {
    pub titel: String,
    pub text: String,
}

/// Was jetzt zu zeigen ist. Merkt sich den Tag, auch wenn es nichts gab.
pub fn faellig(conn: &Connection, jetzt: NaiveDateTime) -> Result<Option<Hinweis>, PlanFehler> {
    let e = einstellung(conn)?;
    let heute = jetzt.date();
    let zuletzt: Option<NaiveDate> = gemerkt(conn, ZULETZT)?.and_then(|d| d.parse().ok());
    if !e.etwas_an() || jetzt.time() < e.zeit() || jetzt.time() >= RUHE_AB || zuletzt == Some(heute) {
        return Ok(None);
    }
    merken(conn, ZULETZT, &heute.to_string())?;
    // Nach einer Pause der App keine alten Nachrichten nachholen.
    let seit = zuletzt.unwrap_or(heute - Duration::days(1)).max(heute - Duration::days(3));
    let saetze = sammeln(conn, &e, heute, seit)?;
    let mut s = saetze.into_iter();
    Ok(s.next().map(|(titel, text)| {
        let rest: Vec<String> = [text].into_iter().chain(s.map(|(t, x)| if x.is_empty() { t } else { format!("{t}: {x}") })).filter(|t| !t.is_empty()).collect();
        Hinweis { titel, text: rest.join("\n") }
    }))
}

fn neuer(zeit: &str, seit: NaiveDate) -> bool {
    DateTime::parse_from_rfc3339(zeit).is_ok_and(|t| t.with_timezone(&Local).date_naive() > seit)
}

/// Titel und Text, das Wichtigste zuerst.
fn sammeln(conn: &Connection, e: &Einstellung, heute: NaiveDate, seit: NaiveDate) -> Result<Vec<(String, String)>, PlanFehler> {
    let mut v = Vec::new();
    if e.bestleistung {
        let neu: Vec<String> = bestleistungen::berechnen(conn, chrono::Utc::now())?.iter().filter(|b| neuer(&b.immer.start_time, seit)).map(|b| b.name.clone()).collect();
        if !neu.is_empty() {
            v.push((if neu.len() == 1 { "Neue Bestleistung!" } else { "Neue Bestleistungen!" }.to_string(), neu.into_iter().take(3).collect::<Vec<_>>().join(", ")));
        }
    }
    if e.einheit && !profil::laden(conn)?.freie_tage {
        let morgen = heute + Duration::days(1);
        let (g, _) = kalender::zeitraum_am(conn, heute - Duration::days(6), morgen + Duration::days(6), heute)?;
        let da: Vec<String> = g
            .iter()
            .filter(|x| x.datum == morgen && x.status == "planned")
            .map(|x| x.dauer_s.map_or(x.titel.clone(), |s| format!("{}, {:.0} Minuten", x.titel, s / 60.0)))
            .collect();
        if !da.is_empty() {
            v.push(("Morgen steht an".into(), da.join(" und ")));
        }
    }
    if e.woche && heute.weekday() == Weekday::Sun {
        let tage = teilen::zeitraum(conn, montag(heute), heute)?;
        let (n, s) = tage.iter().fold((0, 0.0), |(n, s), t| (n + t.anzahl, s + t.dauer_s));
        if n > 0 {
            let min = (s / 60.0).round() as i64;
            v.push(("Deine Woche".into(), format!("{n} {} mit zusammen {}:{:02} Stunden.", if n == 1 { "Einheit" } else { "Einheiten" }, min / 60, min % 60)));
        }
    }
    if e.uebung && heute.weekday() == Weekday::Mon {
        let w = uebungen::der_woche(conn, heute)?;
        v.push(("Neue Übung der Woche".into(), w["uebung"]["name"].as_str().unwrap_or_default().to_string()));
    }
    if e.auswertung {
        let letzte: Option<(String, String, Option<String>)> = conn
            .query_row(
                "SELECT a.start_time, a.sport_type, a.source_sport FROM einheit a JOIN activity_analysis x ON x.activity_id = a.id AND x.superseded_by IS NULL
                 ORDER BY a.start_time DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((_, sport, genau)) = letzte.filter(|l| neuer(&l.0, seit)) {
            v.push(("Deine Auswertung ist fertig".into(), format!("Schau dir an, was beim Training gut war ({}).", bezeichnung(&sport, genau.as_deref()))));
        }
    }
    Ok(v)
}
