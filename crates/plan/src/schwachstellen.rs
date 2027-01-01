//! Schwachstellen: wo es sich beim Training meldet, wobei und wie stark. Keine
//! Diagnosen. Alles bleibt auf dem PC, ausser der Nutzer erlaubt der KI, es beim
//! Planen zu beruecksichtigen.

use chrono::{DateTime, Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection};
use sportpult_core::sportart::bezeichnung;

use crate::{gemerkt, merken, mitreden, profil, uebungen, PlanFehler};

const ERLAUBT: &str = "schwachstellen_im_plan";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Schwachstelle {
    pub id: Option<i64>,
    pub stelle: String,
    /// "schmerz", "krampf", "schwaeche" oder "steif"
    pub art: String,
    /// Grobe Sportarten, leer heisst bei allen
    pub sportarten: Vec<String>,
    /// Anlaesse in Worten, leer heisst immer
    pub wann: Vec<String>,
    /// 1 leicht, 2 deutlich, 3 stark
    pub staerke: i64,
    pub notiz: Option<String>,
    #[serde(skip_deserializing)]
    pub beendet: bool,
}

pub fn im_plan(conn: &Connection) -> Result<bool, PlanFehler> {
    Ok(gemerkt(conn, ERLAUBT)?.as_deref() == Some("1"))
}

pub fn im_plan_setzen(conn: &Connection, an: bool) -> Result<(), PlanFehler> {
    merken(conn, ERLAUBT, if an { "1" } else { "0" })
}

pub fn alle(conn: &Connection) -> Result<Vec<Schwachstelle>, PlanFehler> {
    let liste = |j: String| serde_json::from_str(&j).unwrap_or_default();
    let v = conn
        .prepare("SELECT id, stelle, art, sportarten, wann, staerke, notiz, beendet_at IS NOT NULL FROM schwachstelle ORDER BY beendet_at IS NOT NULL, id")?
        .query_map([], |r| {
            Ok(Schwachstelle { id: r.get(0)?, stelle: r.get(1)?, art: r.get(2)?, sportarten: liste(r.get(3)?), wann: liste(r.get(4)?), staerke: r.get(5)?, notiz: r.get(6)?, beendet: r.get(7)? })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn speichern(conn: &Connection, s: &Schwachstelle) -> Result<i64, PlanFehler> {
    let e = |t: &str| Err(PlanFehler::Eingabe(t.into()));
    if s.stelle.trim().is_empty() {
        return e("Bitte sag, wo du es spürst.");
    }
    if !matches!(s.art.as_str(), "schmerz" | "krampf" | "schwaeche" | "steif") || !(1..=3).contains(&s.staerke) {
        return e("Bitte wähl aus, was du spürst und wie stark.");
    }
    let j = |v: &[String]| serde_json::to_string(v).unwrap_or_else(|_| "[]".into());
    let werte = params![s.stelle.trim(), s.art, j(&s.sportarten), j(&s.wann), s.staerke, s.notiz.as_deref().map(str::trim).filter(|n| !n.is_empty()), s.id];
    if s.id.is_some() {
        conn.execute("UPDATE schwachstelle SET stelle = ?1, art = ?2, sportarten = ?3, wann = ?4, staerke = ?5, notiz = ?6 WHERE id = ?7", werte)?;
        return Ok(s.id.unwrap_or_default());
    }
    conn.execute("INSERT INTO schwachstelle (stelle, art, sportarten, wann, staerke, notiz, id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", werte)?;
    Ok(conn.last_insert_rowid())
}

pub fn loeschen(conn: &Connection, id: i64) -> Result<(), PlanFehler> {
    conn.execute("DELETE FROM schwachstelle WHERE id = ?1", [id])?;
    Ok(())
}

/// "Ist weg": bleibt mit Verlauf lesbar, zaehlt aber nicht mehr.
pub fn beenden(conn: &Connection, id: i64, beendet: bool) -> Result<(), PlanFehler> {
    conn.execute("UPDATE schwachstelle SET beendet_at = CASE WHEN ?2 THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END WHERE id = ?1", params![id, beendet])?;
    Ok(())
}

pub fn antworten(conn: &Connection, id: i64, activity_id: i64, datum: NaiveDate, wie: i64) -> Result<(), PlanFehler> {
    conn.execute(
        "INSERT INTO schwachstelle_eintrag (schwachstelle_id, activity_id, datum, wie) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(schwachstelle_id, activity_id) DO UPDATE SET wie = excluded.wie",
        params![id, activity_id, datum.to_string(), wie.clamp(0, 3)],
    )?;
    Ok(())
}

/// Die eine Frage nach dem letzten passenden Training, hoechstens drei Tage
/// zurueck. Nur Einheiten nach dem Eintragen zaehlen.
pub fn frage(conn: &Connection, heute: NaiveDate) -> Result<Option<Value>, PlanFehler> {
    let ab = (heute - Duration::days(3)).to_string();
    for s in alle(conn)?.iter().filter(|s| !s.beendet) {
        let letzte: Vec<(i64, String, String, Option<String>)> = conn
            .prepare(
                "SELECT a.id, a.start_time, a.sport_type, a.source_sport FROM einheit a JOIN schwachstelle s ON s.id = ?1
                 WHERE a.start_time >= ?2 AND a.start_time >= substr(s.created_at, 1, 10) ORDER BY a.start_time DESC",
            )?
            .query_map(params![s.id, ab], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        // Nur die neueste passende Einheit, damit sich keine Fragen stauen.
        let Some((id, start, sport, genau)) = letzte.into_iter().find(|(_, _, sp, _)| s.sportarten.is_empty() || s.sportarten.contains(sp)) else { continue };
        let da: i64 = conn.query_row("SELECT COUNT(*) FROM schwachstelle_eintrag WHERE schwachstelle_id = ?1 AND activity_id = ?2", params![s.id, id], |r| r.get(0))?;
        if da == 0 {
            let datum = DateTime::parse_from_rfc3339(&start).map(|t| t.with_timezone(&Local).date_naive()).unwrap_or(heute);
            return Ok(Some(json!({"id": s.id, "stelle": s.stelle, "art": s.art, "activity_id": id, "datum": datum, "sport": bezeichnung(&sport, genau.as_deref())})));
        }
    }
    Ok(None)
}

/// Verlauf und Satz dazu: die letzten vier Antworten gegen die vier davor.
fn verlauf(conn: &Connection, id: i64) -> Result<(Vec<(String, i64)>, Option<&'static str>), PlanFehler> {
    let mut v: Vec<(String, i64)> = conn
        .prepare("SELECT datum, wie FROM schwachstelle_eintrag WHERE schwachstelle_id = ?1 ORDER BY datum DESC, id DESC LIMIT 20")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    v.reverse();
    let n = v.len();
    let mittel = |x: &[(String, i64)]| x.iter().map(|e| e.1 as f64).sum::<f64>() / x.len() as f64;
    let satz = (n >= 4).then(|| {
        let halb = (n / 2).min(4);
        let (neu, alt) = (mittel(&v[n - halb..]), mittel(&v[n - 2 * halb..n - halb]));
        if neu == 0.0 {
            "Zuletzt hast du nichts davon gespürt."
        } else if neu <= alt - 0.5 {
            "Es wird besser."
        } else if neu >= alt + 0.5 {
            "Es ist zuletzt stärker geworden. Lass es ärztlich oder physiotherapeutisch anschauen, wenn das so bleibt."
        } else {
            "Es ist etwa gleich geblieben."
        }
    });
    Ok((v, satz))
}

/// Alles fuer die Seite: Schwachstellen mit Verlauf und passenden Uebungen.
pub fn seite(conn: &Connection) -> Result<Value, PlanFehler> {
    let g = uebungen::geraete(&profil::laden(conn)?.ausruestung);
    let gesperrt = mitreden::gesperrte(conn)?;
    let mut liste = Vec::new();
    for s in alle(conn)? {
        let (v, satz) = verlauf(conn, s.id.unwrap_or_default())?;
        // Bei Schmerzen schlaegt die App keine Uebungen vor, das gehoert in Fachhaende.
        let passend: Vec<Value> = if s.art == "schmerz" || s.beendet { Vec::new() } else { passende(&s.stelle, &g, &gesperrt).iter().map(|e| json!({"key": e.key, "name": e.name})).collect() };
        liste.push(json!({"schwachstelle": s, "verlauf": v, "satz": satz, "uebungen": passend}));
    }
    Ok(json!({"liste": liste, "im_plan": im_plan(conn)?}))
}

fn passende(stelle: &str, g: &uebungen::Geraete, gesperrt: &[String]) -> Vec<&'static uebungen::Eintrag> {
    let k = stelle.to_lowercase();
    let mut v: Vec<&uebungen::Eintrag> = uebungen::alle()
        .iter()
        .filter(|e| uebungen::passt(e, g) && !gesperrt.iter().any(|n| uebungen::finden(n).is_some_and(|x| x.key == e.key)))
        .filter(|e| e.stellen.iter().any(|s| k.contains(&s.to_lowercase())))
        .collect();
    // Zuerst, was genau diese Stelle trifft.
    v.sort_by_key(|e| e.stellen.iter().position(|s| k.contains(&s.to_lowercase())));
    v.truncate(3);
    v
}

fn art_wort(art: &str) -> &'static str {
    match art {
        "schmerz" => "Schmerzen",
        "krampf" => "Krämpfe",
        "steif" => "Steifheit",
        _ => "schnelle Ermüdung oder Schwäche",
    }
}

/// Abschnitt im Auftrag an die KI. Leer, solange der Nutzer es nicht erlaubt.
pub fn fuer_plan(conn: &Connection) -> Result<String, PlanFehler> {
    let da: Vec<Schwachstelle> = alle(conn)?.into_iter().filter(|s| !s.beendet).collect();
    if da.is_empty() || !im_plan(conn)? {
        return Ok(String::new());
    }
    let mut t = String::from("\nSCHWACHSTELLEN (vom Nutzer selbst beschrieben, keine Diagnosen)\n");
    for s in &da {
        t += &format!("- {}: {}, {}", s.stelle, art_wort(&s.art), ["leicht", "deutlich", "stark"][(s.staerke.clamp(1, 3) - 1) as usize]);
        if !s.sportarten.is_empty() {
            t += &format!(", bei {}", s.sportarten.iter().map(|x| bezeichnung(x, None)).collect::<Vec<_>>().join(", "));
        }
        if !s.wann.is_empty() {
            t += &format!(", {}", s.wann.join(", "));
        }
        if let Some(n) = &s.notiz {
            t += &format!(". {}", n.replace('\n', " "));
        }
        if let (_, Some(satz)) = verlauf(conn, s.id.unwrap_or_default())? {
            t += &format!(" Verlauf: {satz}");
        }
        t.push('\n');
    }
    t += "Berücksichtige sie: steigere die Belastung dort langsamer, baue passende Kräftigung ein und schreib bei jeder Einheit, die darauf eingeht, unter „warum“ in einem Satz, wie. Stell keine Diagnose und versprich keine Besserung.\n";
    Ok(t)
}
