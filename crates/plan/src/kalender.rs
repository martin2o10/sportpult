//! Kalender: geplante Einheiten aus dem Trainingsplan oder von Hand, neben den
//! erledigten. Erledigt ist, was am selben Tag oder kurz davor oder danach in
//! derselben Sportart aufgezeichnet wurde.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection};
use sportpult_core::sportart::bezeichnung;

use crate::struktur::Einheit;
use crate::wochen::montag;
use crate::PlanFehler;

/// Ueberschrift des maschinenlesbaren Abschnitts am Ende eines Plans.
pub const ABSCHNITT: &str = "KALENDER";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Eintrag {
    pub id: Option<i64>,
    pub datum: NaiveDate,
    pub sport: String,
    pub titel: String,
    pub beschreibung: Option<String>,
    pub dauer_s: Option<f64>,
    pub distanz_m: Option<f64>,
    /// "planned", "done" oder "skipped"
    pub status: String,
    pub herkunft: String,
    /// Aufgezeichnete Einheit, die dazu passt.
    pub activity_id: Option<i64>,
    /// Aufbau, Uebungen und Grund, falls der Plan sie enthaelt.
    pub einheit: Option<Einheit>,
    /// Urspruenglicher Tag einer verschobenen Einheit.
    pub plan_datum: Option<NaiveDate>,
    /// "auto", "fest" oder "keine", siehe Migration 0012
    pub zuordnung: String,
    /// Titel im Plan, falls er nur ein Kuerzel war (klartext.rs).
    #[serde(skip_deserializing)]
    pub plan_titel: Option<String>,
    /// Eine Zeile unter dem Titel, z. B. die wichtigsten Uebungen.
    #[serde(skip_deserializing)]
    pub kurz: String,
    /// Eine andere Ausdauersportart hat diese Einheit ersetzt.
    #[serde(skip_deserializing)]
    pub ersatz: bool,
}

impl Eintrag {
    /// Als Einheit des Plans, mit den Angaben, die im Kalender gelten.
    pub fn als_einheit(&self) -> Einheit {
        Einheit {
            datum: self.datum,
            sport: self.sport.clone(),
            titel: self.titel.clone(),
            dauer_min: self.dauer_s.map(|s| s / 60.0),
            strecke_km: self.distanz_m.map(|m| m / 1000.0),
            ..self.einheit.clone().unwrap_or_else(|| Einheit { zweck: self.beschreibung.clone().unwrap_or_default(), ..Default::default() })
        }
    }
}

impl From<&Einheit> for Eintrag {
    fn from(e: &Einheit) -> Self {
        Eintrag {
            datum: e.datum,
            sport: e.sport.clone(),
            titel: e.titel.clone(),
            beschreibung: Some(e.zweck.clone()).filter(|z| !z.is_empty()),
            dauer_s: e.dauer_min.map(|m| m * 60.0),
            distanz_m: e.strecke_km.map(|k| k * 1000.0),
            status: "planned".into(),
            herkunft: "plan".into(),
            // Reine Textzeilen haben keinen Aufbau, dann reicht der Eintrag.
            einheit: (!e.aufbau.is_empty() || !e.uebungen.is_empty() || !e.intensitaet.is_empty() || !e.warum.is_empty()).then(|| e.clone()),
            ..Default::default()
        }
    }
}

/// "Mo 05.01."
pub fn datum_kurz(d: NaiveDate) -> String {
    const TAGE: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
    format!("{} {}", TAGE[d.weekday().num_days_from_monday() as usize], d.format("%d.%m."))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Erledigt {
    pub id: i64,
    pub datum: NaiveDate,
    pub sport: String,
    pub art: String,
    pub zeit_s: f64,
    pub distanz_m: Option<f64>,
    pub puls: Option<i64>,
    pub geplant: bool,
    /// Zweiter Teil einer geplanten Einheit, z. B. Rudern bei "Kraft und Rudern".
    pub teil_von: Option<String>,
}

// --- Plan lesen --------------------------------------------------------------

/// Trennt den Kalender-Abschnitt vom lesbaren Plan.
pub fn trennen(plan: &str) -> (&str, Option<&str>) {
    let mut ab = 0;
    let mut treffer = None;
    for zeile in plan.split_inclusive('\n') {
        if zeile.trim_matches(|c: char| !c.is_alphanumeric()) == ABSCHNITT {
            treffer = Some((ab, ab + zeile.len()));
        }
        ab += zeile.len();
    }
    match treffer {
        Some((a, b)) => (plan[..a].trim_end(), Some(&plan[b..])),
        None => (plan, None),
    }
}

/// Einheiten eines Plans: aus dem Kalender-Abschnitt, sonst aus Zeilen mit
/// Datum oder Wochentag. `heute` ergaenzt ein fehlendes Jahr.
pub fn lesen(plan: &str, heute: NaiveDate) -> Vec<Eintrag> {
    let (text, kalender) = trennen(plan);
    let aus_kalender: Vec<Eintrag> = kalender.unwrap_or("").lines().filter_map(|z| spaltenzeile(z, heute)).collect();
    if !aus_kalender.is_empty() {
        return aus_kalender;
    }
    let mut woche: Option<NaiveDate> = None;
    let mut out = Vec::new();
    for zeile in text.lines() {
        if let Some(e) = spaltenzeile(zeile, heute) {
            out.push(e);
            continue;
        }
        let z = zeile.trim().trim_start_matches(['-', '*', '•', '#', ' ']);
        let klein = z.to_lowercase();
        if klein.starts_with("woche") {
            // "Woche 1 (ab 05.01.2026)" legt den Montag fuer die folgenden Tage fest
            woche = klein.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).find_map(|w| datum(w, heute)).map(montag);
            continue;
        }
        let (tag, rest) = wochentag(z);
        let rest = rest.trim_start_matches([',', ':', ' ', '.', '(']);
        let erstes = rest.split([' ', ':', ',', ')']).next().unwrap_or("");
        let (d, inhalt) = match datum(erstes, heute) {
            Some(d) => {
                // Folgende Tage ohne Datum gehoeren in dieselbe Woche.
                woche = Some(montag(d));
                (Some(d), &rest[erstes.len()..])
            }
            None => (tag.zip(woche).map(|(t, w)| w + Duration::days(t)), rest),
        };
        let inhalt = inhalt.trim_start_matches([':', ',', ')', ' ', '-', '–', '.']).trim();
        if let (Some(d), Some(sport)) = (d, sportart(inhalt)) {
            out.push(neu(d, sport, inhalt, minuten(inhalt)));
        }
    }
    out
}

fn neu(datum: NaiveDate, sport: &str, text: &str, min: Option<f64>) -> Eintrag {
    // Der erste Teil ist der Titel, der ganze Text die Beschreibung.
    let titel: String = text.split([',', ':', '.', ';']).next().unwrap_or(text).trim().chars().take(80).collect();
    Eintrag {
        datum,
        sport: sport.into(),
        beschreibung: (titel != text).then(|| text.to_string()),
        titel,
        dauer_s: min.map(|m| m * 60.0),
        status: "planned".into(),
        herkunft: "plan".into(),
        ..Default::default()
    }
}

/// "2026-01-05 | Laufen | 45 | Lockerer Lauf"
fn spaltenzeile(zeile: &str, heute: NaiveDate) -> Option<Eintrag> {
    let z = zeile.trim().trim_start_matches(['-', '*', '|', ' ']).trim_end_matches(['|', ' ']);
    let teile: Vec<&str> = z.split('|').map(str::trim).collect();
    if teile.len() < 3 {
        return None;
    }
    let d = datum(teile[0].rsplit(' ').next()?, heute)?;
    let sport = sportart(teile[1])?;
    let min = teile[2].trim_matches(|c: char| !c.is_ascii_digit()).parse().ok().or_else(|| minuten(teile[2]));
    let text = teile[3..].join(", ");
    let mut e = neu(d, sport, &text, min.filter(|m: &f64| *m > 0.0));
    if e.titel.is_empty() {
        e.titel = teile[1].to_string();
    }
    Some(e)
}

pub(crate) fn datum(s: &str, heute: NaiveDate) -> Option<NaiveDate> {
    let s = s.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
    if let Ok(d) = s.parse::<NaiveDate>() {
        return Some(d);
    }
    let t: Vec<u32> = s.trim_end_matches('.').split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match t[..] {
        [t, m, j] => NaiveDate::from_ymd_opt(if j < 100 { 2000 + j as i32 } else { j as i32 }, m, t),
        [t, m] => {
            // Ohne Jahr ist der Termin gemeint, der naeher an heute liegt.
            [heute.year() - 1, heute.year(), heute.year() + 1]
                .iter()
                .filter_map(|j| NaiveDate::from_ymd_opt(*j, m, t))
                .min_by_key(|d| (*d - heute).num_days().abs())
        }
        _ => None,
    }
}

fn wochentag(z: &str) -> (Option<i64>, &str) {
    const TAGE: [&str; 7] = ["montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag"];
    let wort: String = z.chars().take_while(|c| c.is_alphabetic()).collect();
    let klein = wort.to_lowercase();
    let i = TAGE.iter().position(|t| klein == *t || klein == t[..2]);
    match i {
        Some(i) => (Some(i as i64), &z[wort.len()..]),
        None => (None, z),
    }
}

/// Grobe Sportart aus einem Text, None bei Ruhetagen und Unbekanntem.
pub(crate) fn sportart(text: &str) -> Option<&'static str> {
    let klein = text.to_lowercase();
    klein.split(|c: char| !c.is_alphanumeric()).find_map(|w| {
        let beginnt = |l: &[&str]| l.iter().any(|x| w.starts_with(x));
        Some(match w {
            "" => return None,
            _ if beginnt(&["ruder", "erg"]) => "rowing",
            _ if beginnt(&["kraft", "strength", "ganzkörper", "oberkörper", "unterkörper"]) => "strength",
            _ if beginnt(&["rad", "gravel", "rennrad", "mountainbike", "mtb", "bike", "rolle"]) => "cycling",
            _ if beginnt(&["yoga", "mobil", "dehn", "beweglich"]) => "yoga",
            "sup" => "sup",
            _ if beginnt(&["schwimm"]) => "swimming",
            _ if beginnt(&["wander"]) => "hiking",
            "ablauf" | "verlauf" => return None,
            _ if beginnt(&["lauf", "läuf", "trail", "running", "jog", "marathon"]) || w.ends_with("lauf") || w.ends_with("läufe") => "running",
            _ => return None,
        })
    })
}

/// "45 min", "1,5 Stunden", "1:30 h", "1 h 15 min"
fn minuten(text: &str) -> Option<f64> {
    let klein = text.to_lowercase().replace(',', ".");
    let w: Vec<&str> = klein.split_whitespace().collect();
    let mut summe = 0.0;
    for (i, teil) in w.iter().enumerate() {
        let zahl = teil.trim_end_matches(char::is_alphabetic).trim_matches(|c: char| !c.is_ascii_digit());
        // "45-60 min": der groessere Wert
        let zahl = zahl.rsplit(['-', '–']).next().unwrap_or(zahl);
        let einheit = teil.trim_start_matches(|c: char| !c.is_alphabetic());
        let einheit = if einheit.is_empty() { w.get(i + 1).copied().unwrap_or("") } else { einheit };
        let einheit = einheit.trim_matches(|c: char| !c.is_alphabetic());
        let faktor = match einheit {
            "h" | "std" | "stunde" | "stunden" => 60.0,
            "min" | "minuten" | "minute" => 1.0,
            _ => continue,
        };
        let wert = match zahl.split_once(':') {
            Some((h, m)) => h.parse::<f64>().ok().zip(m.parse::<f64>().ok()).map(|(h, m)| h * 60.0 + m),
            None => zahl.parse::<f64>().ok().map(|z| z * faktor),
        };
        let Some(wert) = wert else { continue };
        summe += wert;
        // Auf Stunden duerfen Minuten folgen, sonst zaehlt die erste Angabe.
        if faktor == 1.0 || zahl.contains(':') {
            break;
        }
    }
    (summe > 0.0 && summe <= 1440.0).then_some(summe)
}

// --- Datenbank ---------------------------------------------------------------

/// Eine Aenderung am Kalender durch eine neue Planfassung.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Aenderung {
    /// "neu", "entfallen", "verschoben" oder "geaendert"
    pub art: String,
    pub datum: NaiveDate,
    pub sport: String,
    pub titel: String,
    /// Was genau anders ist, z. B. "45 min statt 60 min".
    pub text: String,
}

/// Traegt die Einheiten eines Plans ein und liefert, was sich dadurch aendert.
/// Mit `wochen` (Montage) aendert sich nur in diesen Wochen etwas, egal was die
/// KI sonst noch schickt. Vergangenes, schon Erledigtes und von Hand
/// Eingetragenes bleibt. Der Aufrufer fasst alles in eine Transaktion.
pub fn uebernehmen(conn: &Connection, neue: &[Einheit], wochen: &[NaiveDate], heute: NaiveDate) -> Result<Vec<Aenderung>, PlanFehler> {
    let gilt = |d: NaiveDate| d >= heute && (wochen.is_empty() || wochen.contains(&montag(d)));
    let neue: Vec<&Einheit> = neue.iter().filter(|e| gilt(e.datum)).collect();
    // Ersetzt werden ganze Wochen, ein Gesamtplan ab der Woche seiner ersten
    // Einheit. Sonst bliebe ein alter Dienstag vor einem neuen Mittwoch stehen.
    let ab = match neue.iter().map(|e| e.datum).min() {
        _ if !wochen.is_empty() => heute,
        Some(d) => montag(d).max(heute),
        None => return Ok(Vec::new()),
    };
    let (alle, _) = zeitraum(conn, ab, heute + Duration::days(800))?;
    let (bleibt, weg): (Vec<Eintrag>, Vec<Eintrag>) =
        alle.into_iter().filter(|e| e.herkunft == "plan" && e.datum >= ab && gilt(e.datum)).partition(|e| e.status == "done");
    for e in &weg {
        loeschen(conn, e.id.unwrap_or_default())?;
    }
    let mut dazu = Vec::new();
    for e in neue {
        // Heute schon erledigt: nicht noch einmal eintragen.
        if !bleibt.iter().any(|b| b.datum == e.datum && b.sport == e.sport) {
            speichern(conn, &e.into())?;
            dazu.push(e.clone());
        }
    }
    Ok(vergleichen(&weg.iter().filter(|e| e.status == "planned").map(Eintrag::als_einheit).collect::<Vec<_>>(), &dazu))
}

fn vergleichen(alt: &[Einheit], neu: &[Einheit]) -> Vec<Aenderung> {
    let zeile = |art: &str, e: &Einheit, text: String| Aenderung { art: art.into(), datum: e.datum, sport: e.sport.clone(), titel: e.titel.clone(), text };
    let mut offen: Vec<&Einheit> = alt.iter().collect();
    let mut rest = Vec::new();
    let mut out = Vec::new();
    for n in neu {
        let Some(i) = offen.iter().position(|a| a.datum == n.datum && a.sport == n.sport) else {
            rest.push(n);
            continue;
        };
        let a = offen.remove(i);
        let mut was = Vec::new();
        let (vor, nach) = (crate::struktur::umfang(a.dauer_min, a.strecke_km), crate::struktur::umfang(n.dauer_min, n.strecke_km));
        if vor != nach {
            was.push(format!("{nach} statt {vor}"));
        }
        if a.titel != n.titel {
            was.push(format!("vorher „{}“", a.titel));
        }
        if a.intensitaet != n.intensitaet && !a.intensitaet.is_empty() && !n.intensitaet.is_empty() {
            was.push(format!("{} statt {}", n.intensitaet, a.intensitaet));
        }
        if a.uebungen != n.uebungen && !a.uebungen.is_empty() {
            was.push("andere Übungen oder Sätze".into());
        } else if was.is_empty() && a.aufbau != n.aufbau && !a.aufbau.is_empty() {
            was.push("anderer Aufbau".into());
        }
        if !was.is_empty() {
            out.push(zeile("geaendert", n, was.join(", ")));
        }
    }
    // Gleiche Titel zuerst, damit bei zwei Laeufen der richtige als verschoben gilt.
    rest.sort_by_key(|n| !alt.iter().any(|a| a.titel == n.titel && a.sport == n.sport));
    for n in rest {
        let woanders = |a: &&Einheit| a.sport == n.sport && montag(a.datum) == montag(n.datum);
        let i = offen.iter().position(|a| woanders(a) && a.titel == n.titel).or_else(|| offen.iter().position(woanders));
        match i {
            Some(i) => {
                let a = offen.remove(i);
                out.push(zeile("verschoben", n, format!("vorher am {}{}", datum_kurz(a.datum), if a.titel == n.titel { String::new() } else { format!(" als „{}“", a.titel) })));
            }
            None => out.push(zeile("neu", n, crate::struktur::umfang(n.dauer_min, n.strecke_km))),
        }
    }
    out.extend(offen.into_iter().map(|a| zeile("entfallen", a, String::new())));
    out.sort_by_key(|a| a.datum);
    out
}

/// Verschiebt eine geplante Einheit, ohne den Plan neu zu schreiben.
pub fn verschieben(conn: &Connection, id: i64, auf: NaiveDate) -> Result<(), PlanFehler> {
    let n = conn.execute(
        "UPDATE planned_workouts SET plan_datum = NULLIF(COALESCE(plan_datum, substr(planned_at, 1, 10)), ?2), planned_at = ?2, status = 'planned' WHERE id = ?1",
        params![id, auf.to_string()],
    )?;
    gefunden(n)
}

/// Laesst eine Einheit ausfallen oder nimmt sie wieder auf.
pub fn ausfallen(conn: &Connection, id: i64, aus: bool) -> Result<(), PlanFehler> {
    gefunden(conn.execute("UPDATE planned_workouts SET status = ?2 WHERE id = ?1", params![id, if aus { "skipped" } else { "planned" }])?)
}

/// Legt fest, welche Aktivitaet zu einer Einheit gehoert. `None` heisst keine,
/// `auto` ueberlaesst es wieder der App.
pub fn zuordnen(conn: &Connection, id: i64, activity_id: Option<i64>, auto: bool) -> Result<(), PlanFehler> {
    let art = if auto { "auto" } else if activity_id.is_some() { "fest" } else { "keine" };
    gefunden(conn.execute(
        "UPDATE planned_workouts SET zuordnung = ?2, activity_id = ?3, status = CASE WHEN ?2 = 'fest' THEN 'planned' ELSE status END WHERE id = ?1",
        params![id, art, activity_id.filter(|_| !auto)],
    )?)
}

fn gefunden(n: usize) -> Result<(), PlanFehler> {
    if n == 0 {
        return Err(PlanFehler::Eingabe("Den Eintrag gibt es nicht mehr".into()));
    }
    Ok(())
}

pub fn speichern(conn: &Connection, e: &Eintrag) -> Result<i64, PlanFehler> {
    let titel = e.titel.trim();
    if titel.is_empty() || e.sport.trim().is_empty() {
        return Err(PlanFehler::Eingabe("Bitte Sportart und Titel angeben".into()));
    }
    let status = match e.status.as_str() {
        s @ ("done" | "skipped") => s,
        _ => "planned",
    };
    let herkunft = if e.herkunft == "plan" { "plan" } else { "hand" };
    let einheit = e.einheit.as_ref().and_then(|x| serde_json::to_string(x).ok());
    let werte = params![e.datum.to_string(), e.sport.trim(), titel, e.beschreibung, e.dauer_s, e.distanz_m, status, herkunft, e.id, einheit];
    if e.id.is_some() {
        // Ein von Hand geaenderter Eintrag soll den naechsten Plan ueberstehen.
        gefunden(conn.execute(
            "UPDATE planned_workouts SET planned_at = ?1, sport_type = ?2, title = ?3, description = ?4, duration_s = ?5, distance_m = ?6, status = ?7, herkunft = ?8, einheit = ?10 WHERE id = ?9",
            werte,
        )?)?;
        return Ok(e.id.unwrap_or_default());
    }
    conn.execute(
        "INSERT INTO planned_workouts (planned_at, sport_type, title, description, duration_s, distance_m, status, herkunft, id, einheit) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        werte,
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn loeschen(conn: &Connection, id: i64) -> Result<(), PlanFehler> {
    conn.execute("DELETE FROM planned_workouts WHERE id = ?1", [id])?;
    Ok(())
}

/// Geplantes und Erledigtes von `von` bis `bis`, beide eingeschlossen.
pub fn zeitraum(conn: &Connection, von: NaiveDate, bis: NaiveDate) -> Result<(Vec<Eintrag>, Vec<Erledigt>), PlanFehler> {
    zeitraum_am(conn, von, bis, Local::now().date_naive())
}

/// Wie `zeitraum`. `heute` entscheidet, ob ein geplanter Tag schon vorbei ist.
pub fn zeitraum_am(conn: &Connection, von: NaiveDate, bis: NaiveDate, heute: NaiveDate) -> Result<(Vec<Eintrag>, Vec<Erledigt>), PlanFehler> {
    let mut geplant: Vec<Eintrag> = conn
        .prepare(
            "SELECT id, substr(planned_at, 1, 10), sport_type, COALESCE(title, ''), description, duration_s, distance_m, status, herkunft,
                    einheit, plan_datum, zuordnung, activity_id
             FROM planned_workouts WHERE substr(planned_at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY 2, id",
        )?
        .query_map([von.to_string(), bis.to_string()], |r| {
            Ok(Eintrag {
                id: r.get(0)?,
                datum: r.get::<_, String>(1)?.parse().unwrap_or_default(),
                sport: r.get(2)?,
                titel: r.get(3)?,
                beschreibung: r.get(4)?,
                dauer_s: r.get(5)?,
                distanz_m: r.get(6)?,
                status: r.get(7)?,
                herkunft: r.get(8)?,
                einheit: r.get::<_, Option<String>>(9)?.and_then(|j| serde_json::from_str(&j).ok()),
                plan_datum: r.get::<_, Option<String>>(10)?.and_then(|d| d.parse().ok()),
                zuordnung: r.get(11)?,
                activity_id: r.get(12)?,
                ..Default::default()
            })
        })?
        .collect::<Result<_, _>>()?;
    // Ein Tag Reserve, weil start_time UTC ist, der Kalender aber Ortszeit.
    let grenze = |d: NaiveDate| d.to_string();
    let mut erledigt: Vec<Erledigt> = conn
        .prepare("SELECT id, start_time, sport_type, source_sport, zeit_s, distance_m, avg_heart_rate FROM einheit WHERE start_time >= ?1 AND start_time < ?2 ORDER BY start_time")?
        .query_map([grenze(von - Duration::days(1)), grenze(bis + Duration::days(2))], |r| {
            let sport: String = r.get(2)?;
            Ok((
                r.get::<_, String>(1)?,
                Erledigt {
                    id: r.get(0)?,
                    datum: von,
                    art: bezeichnung(&sport, r.get::<_, Option<String>>(3)?.as_deref()),
                    sport,
                    zeit_s: r.get(4)?,
                    distanz_m: r.get(5)?,
                    puls: r.get(6)?,
                    geplant: false,
                    teil_von: None,
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(t, mut e)| {
            e.datum = DateTime::parse_from_rfc3339(&t).ok()?.with_timezone(&Local).date_naive();
            (e.datum >= von && e.datum <= bis).then_some(e)
        })
        .collect();
    paaren(&mut geplant, &mut erledigt, crate::profil::laden(conn)?.freie_tage, heute);
    crate::klartext::ergaenzen(&mut geplant, || crate::fassungen::aktuelle(conn).ok().flatten().map(|f| f.content));
    Ok((geplant, erledigt))
}

/// Diese Sportarten trainieren die Ausdauer und koennen einander ersetzen.
fn ausdauer(sport: &str) -> bool {
    matches!(sport, "running" | "cycling" | "rowing" | "swimming" | "hiking" | "sup")
}

/// Ordnet Aufgezeichnetes dem Geplanten zu, von sicher nach ungefaehr: was der
/// Nutzer festgelegt hat, derselbe Tag, ein anderer Tag derselben Woche, und
/// zuletzt eine andere Ausdauersportart. Was uebrig bleibt, ist eigenes Training.
fn paaren(geplant: &mut [Eintrag], erledigt: &mut [Erledigt], freie_tage: bool, heute: NaiveDate) {
    for g in geplant.iter_mut() {
        let fest = g.activity_id.take().filter(|_| g.zuordnung == "fest");
        if let Some(id) = fest {
            // Die Aktivitaet kann ausserhalb des Zeitraums liegen, sie gilt trotzdem.
            g.activity_id = Some(id);
            g.status = "done".into();
            if let Some(e) = erledigt.iter_mut().find(|e| e.id == id) {
                e.geplant = true;
                g.ersatz = e.sport != g.sport;
            }
        }
    }
    let mut runde = |passt: &dyn Fn(&Eintrag, &Erledigt, i64, Option<f64>) -> bool| {
        for g in geplant.iter_mut().filter(|g| g.status != "skipped" && g.zuordnung != "keine" && g.activity_id.is_none()) {
            let soll = g.dauer_s;
            let naechste = erledigt
                .iter_mut()
                .filter(|e| !e.geplant && passt(g, e, (e.datum - g.datum).num_days().abs(), soll.map(|s| e.zeit_s / s)))
                .min_by(|a, b| (a.zeit_s - soll.unwrap_or(0.0)).abs().total_cmp(&(b.zeit_s - soll.unwrap_or(0.0)).abs()));
            if let Some(e) = naechste {
                e.geplant = true;
                g.status = "done".into();
                g.activity_id = Some(e.id);
                g.ersatz = e.sport != g.sport;
            }
        }
    };
    let woche = |g: &Eintrag, e: &Erledigt| montag(e.datum) == montag(g.datum);
    let zwischen = |v: Option<f64>, von: f64, bis: f64| v.is_some_and(|v| (von..=bis).contains(&v));
    let hart = |g: &Eintrag| g.einheit.as_ref().is_some_and(|x| x.intensitaet == "hart");
    if freie_tage {
        // Der Tag ist nur ein Platzhalter, es zaehlt, was am besten passt.
        runde(&|g, e, _, v| e.sport == g.sport && woche(g, e) && (v.is_none() || zwischen(v, 0.5, 2.0)));
    } else {
        for abstand in 0..=6 {
            // An einem anderen Tag muss auch die Dauer ungefaehr stimmen, und ein
            // weit entfernter Lauf ersetzt keine harte Einheit.
            runde(&|g, e, a, v| e.sport == g.sport && a == abstand && (a == 0 || (woche(g, e) && zwischen(v, 0.5, 2.0) && (a <= 2 || !hart(g)))));
        }
    }
    // Rudern statt Laufen: nur fuer ruhige Einheiten, deren Tag da oder vorbei ist.
    runde(&|g, e, a, v| {
        ausdauer(&g.sport) && ausdauer(&e.sport) && !hart(g) && woche(g, e) && zwischen(v, 0.7, 1.5) && if freie_tage { montag(g.datum) < montag(heute) } else { a == 0 || (a <= 2 && g.datum < heute) }
    });
    // "Kraft und Rudern" besteht aus zwei Aufzeichnungen.
    for g in geplant.iter().filter(|g| g.status == "done" && !g.ersatz) {
        let tag = erledigt.iter().find(|e| Some(e.id) == g.activity_id).map_or(g.datum, |e| e.datum);
        for teil in g.titel.split([',', '+', '&']).flat_map(|t| t.split(" und ")).filter_map(sportart).filter(|s| *s != g.sport) {
            if let Some(e) = erledigt.iter_mut().find(|e| !e.geplant && e.teil_von.is_none() && e.datum == tag && e.sport == teil) {
                e.teil_von = Some(g.titel.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn abschnitt_von_claude() {
        let plan = "Kurzfassung\nLos geht's.\n\nKALENDER\n2026-01-05 | Laufen | 45 | Lockerer Dauerlauf, Zone 2\n2026-01-06 | Krafttraining | 50 | Ganzkörper A\n2026-01-07 | Ruhetag | 0 | Pause\n";
        let (text, rest) = trennen(plan);
        assert_eq!(text, "Kurzfassung\nLos geht's.");
        assert!(rest.is_some());
        let e = lesen(plan, d("2026-01-01"));
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!((e[0].datum, e[0].sport.as_str(), e[0].titel.as_str(), e[0].dauer_s), (d("2026-01-05"), "running", "Lockerer Dauerlauf", Some(2700.0)));
        assert_eq!(e[1].sport, "strength");
        // Auch mit Markdown-Zeichen
        assert!(trennen("a\n**KALENDER**\nx").1.is_some());
        assert!(trennen("Der Kalender ist voll").1.is_none());
    }

    #[test]
    fn eigener_plan_in_freier_form() {
        let plan = "Mein Plan\nWoche 1 (ab 05.01.2026)\nMontag: Ruhetag\nDienstag: Laufen 45 min locker\n- Do: Rudern, 30 Minuten\nWoche 2 ab 12.01.\nSa 17.01.: Langer Lauf 1:45 h\nSo, 18.01.2026: Gravel 2,5 Stunden\nNoch ein Satz zum Ablauf.";
        let e = lesen(plan, d("2026-01-02"));
        let kurz: Vec<_> = e.iter().map(|e| (e.datum.to_string(), e.sport.as_str(), e.dauer_s.map(|s| s / 60.0))).collect();
        assert_eq!(
            kurz,
            [
                ("2026-01-06".to_string(), "running", Some(45.0)),
                ("2026-01-08".to_string(), "rowing", Some(30.0)),
                ("2026-01-17".to_string(), "running", Some(105.0)),
                ("2026-01-18".to_string(), "cycling", Some(150.0)),
            ]
        );
    }

    #[test]
    fn dauer_und_jahreswechsel() {
        assert_eq!(minuten("1 h 15 min"), Some(75.0));
        assert_eq!(minuten("45-60 min locker"), Some(60.0));
        assert_eq!(minuten("8 x 400 m"), None);
        assert_eq!(datum("03.01.", d("2026-12-30")), Some(d("2027-01-03")));
        assert_eq!(datum("31.02.2026", d("2026-01-01")), None);
    }

    #[test]
    fn wochentag_nach_einem_datum_gehoert_in_dieselbe_woche() {
        // 05.01.2026 ist ein Montag.
        let e = lesen("05.01.2026: Laufen, 45 min\n- **Freitag:** Krafttraining, 50 min", d("2026-01-01"));
        assert_eq!(e.iter().map(|e| e.datum).collect::<Vec<_>>(), [d("2026-01-05"), d("2026-01-09")]);
    }
}
