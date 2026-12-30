//! Kalender: geplante Einheiten aus dem Trainingsplan oder von Hand, neben den
//! erledigten. Erledigt ist, was am selben Tag in derselben Sportart
//! aufgezeichnet wurde.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::{params, Connection};
use sportpult_core::sportart::bezeichnung;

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
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Erledigt {
    pub id: i64,
    pub datum: NaiveDate,
    pub sport: String,
    pub art: String,
    pub zeit_s: f64,
    pub distanz_m: Option<f64>,
    pub geplant: bool,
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

fn datum(s: &str, heute: NaiveDate) -> Option<NaiveDate> {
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
fn sportart(text: &str) -> Option<&'static str> {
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

/// Ersetzt die kuenftigen Eintraege aus dem alten Plan durch die des neuen.
/// Von Hand Eingetragenes und Vergangenes bleibt. Liefert die Zahl der neuen
/// Eintraege; ohne lesbare Einheiten bleibt alles, wie es ist.
pub fn uebernehmen(conn: &Connection, plan: &str, heute: NaiveDate) -> Result<usize, PlanFehler> {
    let neue: Vec<Eintrag> = lesen(plan, heute).into_iter().filter(|e| e.datum >= heute).collect();
    let Some(ab) = neue.iter().map(|e| e.datum).min() else { return Ok(0) };
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM planned_workouts WHERE herkunft = 'plan' AND substr(planned_at, 1, 10) >= ?1", [ab.to_string()])?;
    for e in &neue {
        speichern(&tx, e)?;
    }
    tx.commit()?;
    Ok(neue.len())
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
    let werte = params![e.datum.to_string(), e.sport.trim(), titel, e.beschreibung, e.dauer_s, e.distanz_m, status, herkunft, e.id];
    if e.id.is_some() {
        // Ein von Hand geaenderter Eintrag soll den naechsten Plan ueberstehen.
        let n = conn.execute(
            "UPDATE planned_workouts SET planned_at = ?1, sport_type = ?2, title = ?3, description = ?4, duration_s = ?5, distance_m = ?6, status = ?7, herkunft = ?8 WHERE id = ?9",
            werte,
        )?;
        if n == 0 {
            return Err(PlanFehler::Eingabe("Den Eintrag gibt es nicht mehr".into()));
        }
        return Ok(e.id.unwrap_or_default());
    }
    conn.execute(
        "INSERT INTO planned_workouts (planned_at, sport_type, title, description, duration_s, distance_m, status, herkunft, id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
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
    let mut geplant: Vec<Eintrag> = conn
        .prepare(
            "SELECT id, substr(planned_at, 1, 10), sport_type, COALESCE(title, ''), description, duration_s, distance_m, status, herkunft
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
                activity_id: None,
            })
        })?
        .collect::<Result<_, _>>()?;
    // Ein Tag Reserve, weil start_time UTC ist, der Kalender aber Ortszeit.
    let grenze = |d: NaiveDate| d.to_string();
    let mut erledigt: Vec<Erledigt> = conn
        .prepare("SELECT id, start_time, sport_type, source_sport, zeit_s, distance_m FROM einheit WHERE start_time >= ?1 AND start_time < ?2 ORDER BY start_time")?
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
                    geplant: false,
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
    for g in geplant.iter_mut().filter(|g| g.status != "skipped") {
        if let Some(e) = erledigt.iter_mut().find(|e| !e.geplant && e.datum == g.datum && e.sport == g.sport) {
            e.geplant = true;
            g.status = "done".into();
            g.activity_id = Some(e.id);
        }
    }
    Ok((geplant, erledigt))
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
