//! "Ich habe jetzt 30 Minuten": ein paar passende Einheiten nach Zeit, Lust,
//! Tagesform, Ausruestung und dem, was davor war und danach kommt.

use chrono::{DateTime, Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::Connection;

use crate::kalender;
use crate::struktur::{Abschnitt, Einheit};
use crate::uebungen::{self, Eintrag, Geraete};
use crate::{mitreden, pause, profil, PlanFehler};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Laune {
    Muede,
    Normal,
    Fit,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Vorschlag {
    pub einheit: Einheit,
    /// Steht schon so im Kalender.
    pub plan_id: Option<i64>,
    pub grund: String,
}

/// Was die Auswahl bestimmt, aus der Datenbank zusammengetragen.
struct Lage {
    minuten: f64,
    ruhig: bool,
    frisch: bool,
    /// Sportarten von gestern und heute, dazu die der letzten sieben Tage.
    zuletzt: Vec<String>,
    woche: Vec<String>,
    langer_lauf_morgen: bool,
    hart_morgen: bool,
}

/// `form`: Stufe der Tagesform ("hart", "locker", "pause"), falls bekannt.
pub fn vorschlaege(conn: &Connection, minuten: u32, laune: Laune, form: Option<&str>, heute: NaiveDate) -> Result<Vec<Vorschlag>, PlanFehler> {
    let minuten = minuten.clamp(10, 180) as f64;
    let p = profil::laden(conn)?;
    // Eine Woche herum, sonst fehlt, was an einem anderen Tag schon erledigt ist.
    let (um, _) = kalender::zeitraum_am(conn, heute - Duration::days(7), heute + Duration::days(7), heute)?;
    let um: Vec<_> = um.into_iter().filter(|e| e.datum == heute || e.datum == heute + Duration::days(1)).collect();
    let morgen: Vec<Einheit> = um.iter().filter(|e| e.datum > heute && e.status == "planned").map(|e| e.als_einheit()).collect();
    let trainiert: Vec<(NaiveDate, String)> = conn
        .prepare("SELECT start_time, sport_type FROM einheit WHERE start_time >= ?1")?
        .query_map([(heute - Duration::days(8)).to_string()], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(t, s): (String, String)| Some((DateTime::parse_from_rfc3339(&t).ok()?.with_timezone(&Local).date_naive(), s)))
        .collect();
    let ruhig = laune == Laune::Muede || form == Some("pause");
    let l = Lage {
        minuten,
        ruhig,
        frisch: !ruhig && laune == Laune::Fit && form != Some("locker"),
        zuletzt: trainiert.iter().filter(|(d, _)| *d >= heute - Duration::days(1)).map(|t| t.1.clone()).collect(),
        woche: trainiert.into_iter().map(|t| t.1).collect(),
        langer_lauf_morgen: morgen.iter().any(|e| e.sport == "running" && (e.dauer_min.unwrap_or(0.0) >= 75.0 || e.titel.to_lowercase().contains("lange"))),
        hart_morgen: morgen.iter().any(|e| e.intensitaet == "hart"),
    };

    let mut out = Vec::new();
    for e in um.iter().filter(|e| e.datum == heute && e.status == "planned") {
        out.extend(geplantes(&e.als_einheit(), e.id, &l));
    }
    let (g, gesperrt) = (uebungen::geraete(&p.ausruestung), mitreden::gesperrte(conn)?);
    out.extend(freie(&l, &g, &gesperrt, &p.ausruestung, heute));
    // Zweimal dieselbe Sportart hintereinander waere keine Auswahl.
    let mut gesehen: Vec<String> = Vec::new();
    out.retain(|v| !gesehen.contains(&v.einheit.sport) && { gesehen.push(v.einheit.sport.clone()); true });
    out.truncate(3);
    Ok(out)
}

/// Die Einheit von heute, wenn sie in die Zeit passt, sonst eine kurze Fassung.
fn geplantes(e: &Einheit, id: Option<i64>, l: &Lage) -> Option<Vorschlag> {
    let soll = e.dauer_min?;
    if l.ruhig && e.intensitaet == "hart" {
        return None;
    }
    if soll <= l.minuten * 1.1 {
        return Some(Vorschlag { einheit: e.clone(), plan_id: id, grund: "Das steht heute in deinem Plan und passt in deine Zeit.".into() });
    }
    let anteil = l.minuten / soll;
    (anteil >= 0.4 && e.intensitaet != "hart").then(|| {
        let mut kurz = pause::sanfter(e, anteil);
        kurz.dauer_min = Some(l.minuten);
        kurz.titel = format!("{}, kurze Fassung", e.titel);
        kurz.intensitaet = e.intensitaet.clone();
        kurz.warum = "Kurz ist besser als gar nicht. Die Einheit von heute zählt damit als gemacht.".into();
        kurz.aufbau = e.aufbau.clone();
        for a in &mut kurz.aufbau {
            a.dauer_min = a.dauer_min.map(|m| (m * anteil).round().max(1.0));
            a.strecke_km = None;
        }
        for (u, alt) in kurz.uebungen.iter_mut().zip(&e.uebungen) {
            (u.gewicht_kg, u.hinweis) = (alt.gewicht_kg, alt.hinweis.clone());
        }
        Vorschlag { einheit: kurz, plan_id: id, grund: format!("Dein Plan sieht heute {soll:.0} Minuten vor. Das ist die kurze Fassung davon.") }
    })
}

fn teil(name: &str, min: f64, wie: &str, vorgabe: &str) -> Abschnitt {
    Abschnitt { teil: name.into(), dauer_min: Some(min), intensitaet: wie.into(), vorgabe: vorgabe.into(), ..Default::default() }
}

fn freie(l: &Lage, g: &Geraete, gesperrt: &[String], ausruestung: &str, heute: NaiveDate) -> Vec<Vorschlag> {
    let war = |s: &str| l.zuletzt.iter().any(|x| x == s);
    let klein = ausruestung.to_lowercase();
    let mut v: Vec<(i32, Vorschlag)> = Vec::new();
    let mut dazu = |punkte: i32, sport: &str, titel: &str, wie: &str, aufbau: Vec<Abschnitt>, warum: &str, grund: String| {
        let einheit = Einheit { datum: heute, sport: sport.into(), titel: titel.into(), dauer_min: Some(l.minuten), intensitaet: wie.into(), aufbau, warum: warum.into(), ..Default::default() };
        v.push((punkte, Vorschlag { einheit, plan_id: None, grund }));
    };

    // Beweglichkeit geht immer und ist erste Wahl, wenn die Kraft fehlt.
    let m = (l.minuten.min(40.0) - 5.0) / 3.0;
    dazu(
        if l.ruhig { 10 } else { 1 },
        "yoga",
        "Locker bewegen und dehnen",
        "locker",
        vec![
            teil("Warm werden", 5.0, "locker", "Geh auf der Stelle, kreise Schultern, Hüfte und Fußgelenke."),
            teil("Hüfte und Beine", m.round(), "locker", "Dehne Hüftbeuger, Oberschenkel und Waden. Halte jede Seite etwa 30 Sekunden, ohne dass es schmerzt."),
            teil("Rücken und Schultern", m.round(), "locker", "Katze und Kuh im Vierfüßlerstand, dann den Oberkörper langsam nach links und rechts drehen."),
            teil("Ruhig ausklingen", m.round(), "locker", "Leg dich auf den Rücken und atme langsam in den Bauch."),
        ],
        "Leichte Bewegung tut gut, ohne dich weiter zu ermüden.",
        if l.ruhig { "Heute ist weniger mehr. Das hält dich in Bewegung und lässt dich erholen.".into() } else { "Das geht immer und macht dich nicht müde.".into() },
    );

    let gelaufen = war("running");
    if l.frisch && !gelaufen && !l.langer_lauf_morgen && !l.hart_morgen && (25.0..=75.0).contains(&l.minuten) {
        let mal = ((l.minuten - 15.0) / 3.0).floor().clamp(3.0, 10.0);
        let rest = l.minuten - 3.0 * mal - 10.0;
        dazu(
            7,
            "running",
            "Lauf mit Tempowechseln",
            "hart",
            vec![
                teil("Einlaufen", 10.0, "locker", "Ganz ruhig, du kannst dich dabei unterhalten."),
                Abschnitt { mal: Some(mal as u32), pause_min: Some(2.0), ..teil("Zügig", 1.0, "hart", "Schnell, aber so, dass die letzte Minute so schnell ist wie die erste. Dazwischen ganz locker traben.") },
                teil("Auslaufen", rest.max(5.0), "locker", "Zum Schluss wieder ruhig."),
            ],
            "Kurze schnelle Stücke bringen viel in wenig Zeit.",
            "Du bist fit, und gestern und heute bist du noch nicht gelaufen.".into(),
        );
    } else {
        let p = if gelaufen { 0 } else if l.ruhig { 5 } else { 6 };
        dazu(p, "running", "Ruhiger Lauf", "locker", vec![teil("Ruhig laufen", l.minuten, "locker", "So langsam, dass du in ganzen Sätzen reden kannst. Gehpausen sind in Ordnung.")], "Ruhige Läufe sind die Grundlage deiner Ausdauer.", if gelaufen { "Nur, wenn sich deine Beine frisch anfühlen, denn du bist gerade erst gelaufen.".into() } else { "Du bist gestern und heute noch nicht gelaufen. Ruhig reicht völlig.".into() });
    }
    if ["ruder", "ergo", "concept2"].iter().any(|w| klein.contains(w)) || l.woche.iter().any(|s| s == "rowing") {
        let locker = l.minuten.min(60.0);
        dazu(
            if war("rowing") { 0 } else if gelaufen { 6 } else { 4 },
            "rowing",
            "Ruhig rudern",
            "locker",
            vec![teil("Gleichmäßig rudern", locker, "locker", "Ruhige Schläge, kräftig aus den Beinen, und so locker, dass du noch reden kannst.")],
            "Rudern trainiert deine Ausdauer und schont dabei Füße und Knie.",
            if gelaufen { "Nach dem Laufen ist Rudern eine gute Abwechslung für deine Beine.".into() } else { "Gute Ausdauer ohne Stöße auf die Gelenke.".into() },
        );
    }
    let mit_beinen = !l.langer_lauf_morgen && !gelaufen && !l.ruhig;
    let kraft = krafteinheit(l, g, gesperrt, mit_beinen, heute);
    let grund = if l.langer_lauf_morgen { "Morgen steht ein langer Lauf an. Darum bleiben deine Beine heute geschont." } else if gelaufen { "Deine Beine waren gerade dran. Heute sind Rumpf und Oberkörper an der Reihe." } else { "Deine letzte Krafteinheit ist lang genug her. Alle Übungen passen zu deiner Ausrüstung." };
    v.push((if war("strength") { 0 } else if l.woche.iter().any(|s| s == "strength") { 5 } else { 8 } - if l.ruhig { 4 } else { 0 }, Vorschlag { einheit: kraft, plan_id: None, grund: grund.into() }));

    v.sort_by_key(|x| -x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// Kurzes Krafttraining aus dem Katalog: je nach Zeit zwei bis sechs Uebungen
/// fuer verschiedene Bereiche, von Tag zu Tag andere.
fn krafteinheit(l: &Lage, g: &Geraete, gesperrt: &[String], mit_beinen: bool, heute: NaiveDate) -> Einheit {
    let reihe: &[&str] = if mit_beinen { &["Beine", "Rücken", "Rumpf", "Brust", "Hüfte", "Schultern"] } else { &["Rücken", "Rumpf", "Brust", "Rumpf", "Schultern", "Rücken"] };
    let anzahl = ((l.minuten - 5.0) / 7.0).floor().clamp(2.0, 6.0) as usize;
    let mut wahl: Vec<&Eintrag> = Vec::new();
    for (i, bereich) in reihe.iter().take(anzahl).enumerate() {
        let frei: Vec<&Eintrag> = uebungen::alle()
            .iter()
            .filter(|e| e.bereich == *bereich && uebungen::passt(e, g) && (mit_beinen || !uebungen::beine(&e.name)))
            .filter(|e| !wahl.iter().any(|w| w.key == e.key) && !gesperrt.iter().any(|n| uebungen::finden(n).is_some_and(|x| x.key == e.key)))
            .collect();
        if !frei.is_empty() {
            let tag = heute.signed_duration_since(NaiveDate::default()).num_days() as usize;
            wahl.push(frei[(tag + i) % frei.len()]);
        }
    }
    let saetze = if l.minuten < 25.0 || l.ruhig { 2 } else { 3 };
    let uebungen = wahl.iter().map(|e| crate::struktur::Uebung { saetze: Some(saetze), ..e.als_uebung() }).collect();
    Einheit {
        datum: heute,
        sport: "strength".into(),
        titel: if mit_beinen { "Kraft für den ganzen Körper" } else { "Kraft für Rumpf und Oberkörper" }.into(),
        dauer_min: Some(l.minuten),
        intensitaet: if l.ruhig { "locker" } else { "mittel" }.into(),
        aufbau: vec![teil("Aufwärmen", 5.0, "locker", "Beweg dich locker, bis dir warm ist, und mach dann von jeder Übung ein paar leichte Wiederholungen."), teil("Übungen", l.minuten - 5.0, "mittel", "Hör auf, wenn du noch zwei bis drei saubere Wiederholungen schaffen würdest.")],
        uebungen,
        warum: "Regelmäßiges Krafttraining macht dich stabiler, auch beim Laufen.".into(),
        ..Default::default()
    }
}

/// Traegt die gewaehlte Einheit fuer heute ein und liefert ihre Nummer.
pub fn machen(conn: &Connection, einheit: &Einheit, plan_id: Option<i64>) -> Result<i64, PlanFehler> {
    match plan_id {
        // Eine kurze Fassung ersetzt den Umfang, die Einheit bleibt dieselbe.
        Some(id) => {
            uebungen::einheit_setzen(conn, id, einheit)?;
            conn.execute("UPDATE planned_workouts SET title = ?2, duration_s = ?3, distance_m = ?4 WHERE id = ?1", sportpult_core::rusqlite::params![id, einheit.titel, einheit.dauer_min.map(|m| m * 60.0), einheit.strecke_km.map(|k| k * 1000.0)])?;
            Ok(id)
        }
        None => kalender::speichern(conn, &kalender::Eintrag { herkunft: "hand".into(), ..kalender::Eintrag::from(einheit) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beine;

    fn lage(minuten: f64) -> Lage {
        Lage { minuten, ruhig: false, frisch: false, zuletzt: vec![], woche: vec![], langer_lauf_morgen: false, hart_morgen: false }
    }

    fn tag() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 10).unwrap()
    }

    #[test]
    fn muede_bekommt_etwas_ruhiges() {
        let v = freie(&Lage { ruhig: true, ..lage(30.0) }, &Geraete::new(), &[], "", tag());
        assert_eq!(v[0].einheit.sport, "yoga");
        assert!(v.iter().all(|x| x.einheit.intensitaet == "locker"));
    }

    #[test]
    fn fit_bekommt_tempo_und_die_zeit_geht_auf() {
        let v = freie(&Lage { frisch: true, woche: vec!["strength".into()], ..lage(30.0) }, &Geraete::new(), &[], "", tag());
        assert_eq!((v[0].einheit.sport.as_str(), v[0].einheit.intensitaet.as_str()), ("running", "hart"));
        let summe: f64 = v[0].einheit.aufbau.iter().map(|a| a.mal.unwrap_or(1) as f64 * (a.dauer_min.unwrap() + a.pause_min.unwrap_or(0.0))).sum();
        assert_eq!(summe, 30.0);
    }

    #[test]
    fn vor_dem_langen_lauf_keine_beine() {
        for d in 0..14 {
            let v = freie(&Lage { langer_lauf_morgen: true, ..lage(45.0) }, &uebungen::geraete("Langhantel, Bank"), &[], "", tag() + Duration::days(d));
            let kraft = v.iter().find(|x| x.einheit.sport == "strength").unwrap();
            assert!(kraft.einheit.uebungen.len() >= 4 && !beine::schwer(&kraft.einheit) && kraft.einheit.uebungen.iter().all(|u| !uebungen::beine(&u.name)), "{:?}", kraft.einheit.uebungen);
        }
    }
}
