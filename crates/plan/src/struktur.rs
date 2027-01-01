//! Festes Format des Trainingsplans: Die KI antwortet mit einem JSON-Block, die
//! App prueft ihn und macht Einheiten daraus. Text drumherum stoert nicht, und
//! was fehlt, wird in ganzen Saetzen benannt.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kalender::{self, datum_kurz};

/// Kennung im JSON, an der die App den Plan in einer Antwort erkennt.
pub const KENNUNG: &str = "sportpult_plan";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Plan {
    pub kurzfassung: String,
    pub annahmen: Vec<String>,
    /// Was die KI nach eigener Aussage geaendert hat.
    pub aenderungen: Vec<String>,
    /// Antwort je Feedback, Nummer wie im Auftrag.
    pub feedback: Vec<Antwort>,
    pub phasen: Vec<Phase>,
    pub wochen: Vec<Wocheninfo>,
    /// Woran man merkt, dass angepasst werden sollte.
    pub anpassen_wenn: Vec<String>,
    pub einheiten: Vec<Einheit>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Antwort {
    pub nr: usize,
    pub antwort: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Phase {
    pub name: String,
    pub von: NaiveDate,
    pub bis: NaiveDate,
    pub schwerpunkt: String,
    pub stunden_pro_woche: Option<f64>,
    /// Typische Woche in Stichpunkten, weil ferne Wochen nur grob feststehen.
    pub typische_woche: Vec<String>,
    /// Was in diesem Abschnitt bei Ausdauer und Kraft dran ist, je ein Satz.
    pub ausdauer: String,
    pub kraft: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Wocheninfo {
    pub montag: NaiveDate,
    pub motto: String,
    pub leichter: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Einheit {
    pub datum: NaiveDate,
    /// Schluessel der App, z. B. "running"
    pub sport: String,
    pub titel: String,
    pub zweck: String,
    pub dauer_min: Option<f64>,
    pub strecke_km: Option<f64>,
    /// "locker", "mittel", "hart" oder leer
    pub intensitaet: String,
    pub aufbau: Vec<Abschnitt>,
    pub uebungen: Vec<Uebung>,
    pub warum: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Abschnitt {
    pub teil: String,
    pub mal: Option<u32>,
    pub dauer_min: Option<f64>,
    pub strecke_km: Option<f64>,
    pub pause_min: Option<f64>,
    pub intensitaet: String,
    pub vorgabe: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Uebung {
    pub name: String,
    pub saetze: Option<u32>,
    /// Text, weil "8 bis 10" oder "30 Sekunden" vorkommen
    pub wiederholungen: String,
    /// So viele Wiederholungen waeren am Satzende noch moeglich
    pub reserve: Option<f64>,
    pub pause_s: Option<f64>,
    /// Gewicht in kg, falls es feststeht
    pub gewicht_kg: Option<f64>,
    pub hinweis: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gelesen {
    pub plan: Plan,
    /// Verstaendliche Saetze zu dem, was nicht lesbar war.
    pub fehler: Vec<String>,
}

// --- Lesen -------------------------------------------------------------------

/// Liest eine Antwort der KI. `Err` heisst: nichts davon ist brauchbar.
/// `leer_erlaubt`: eine Woche darf auch ganz ausfallen.
pub fn lesen(antwort: &str, heute: NaiveDate, leer_erlaubt: bool) -> Result<Gelesen, String> {
    if antwort.trim().is_empty() {
        return Err("Das Feld ist leer. Füge die Antwort der KI ein.".into());
    }
    let Some(ab) = beginn(antwort) else { return aus_text(antwort, heute) };
    let Some(block) = objekt(&antwort[ab..]) else {
        return Err("Das Ende der Antwort fehlt. Vermutlich wurde sie nicht ganz kopiert oder die KI war noch nicht fertig.".into());
    };
    let v: Value = serde_json::from_str(block)
        .or_else(|_| serde_json::from_str(&reparieren(block)))
        .map_err(|e| format!("Der Kalenderteil der Antwort ist beschädigt, und zwar in Zeile {} des Blocks.", e.line()))?;
    aus_json(&v, heute, leer_erlaubt)
}

/// Enthaelt der Text den vereinbarten Kalenderteil?
pub fn im_format(text: &str) -> bool {
    beginn(text).is_some()
}

/// Stelle der oeffnenden Klammer, zu der die Kennung gehoert.
fn beginn(t: &str) -> Option<usize> {
    let k = t.find(KENNUNG)?;
    t[..k].rfind('{')
}

/// Text bis zur passenden schliessenden Klammer.
fn objekt(t: &str) -> Option<&str> {
    let (mut tiefe, mut in_text, mut flucht) = (0usize, false, false);
    for (i, c) in t.char_indices() {
        if in_text {
            match c {
                _ if flucht => flucht = false,
                '\\' => flucht = true,
                '"' => in_text = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_text = true,
            '{' | '[' => tiefe += 1,
            '}' | ']' => {
                tiefe = tiefe.checked_sub(1)?;
                if tiefe == 0 {
                    return Some(&t[..i + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Behebt, was beim Kopieren oder Schreiben haeufig passiert: Zeilenumbrueche
/// in Texten, geschuetzte Leerzeichen und Kommas vor einer Klammer.
fn reparieren(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let (mut in_text, mut flucht) = (false, false);
    for c in t.chars() {
        if in_text {
            match c {
                '\n' | '\r' | '\t' => {
                    out.push(' ');
                    continue;
                }
                _ if flucht => flucht = false,
                '\\' => flucht = true,
                '"' => in_text = false,
                _ => {}
            }
            out.push(c);
            continue;
        }
        match c {
            '"' => in_text = true,
            '}' | ']' => {
                let ende = out.trim_end().len();
                if out[..ende].ends_with(',') {
                    out.truncate(ende - 1);
                }
            }
            '\u{a0}' | '\u{200b}' | '\u{feff}' => {
                out.push(' ');
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn text(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn texte(v: &Value, k: &str) -> Vec<String> {
    match &v[k] {
        Value::String(s) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// Zahl groesser null, auch als "45", "6,5" oder "45 min".
fn zahl(v: &Value, k: &str) -> Option<f64> {
    let z = match &v[k] {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let s = s.trim().replace(',', ".");
            s.split(|c: char| !(c.is_ascii_digit() || c == '.')).next().and_then(|z| z.parse().ok())
        }
        _ => None,
    };
    z.filter(|z| z.is_finite() && *z > 0.0)
}

fn liste<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn stufe(s: &str) -> String {
    let k = s.to_lowercase();
    let hat = |w: &[&str]| w.iter().any(|w| k.contains(w));
    // "locker bis mittel" zaehlt als mittel: die hoehere Stufe gilt.
    if hat(&["hart", "schnell", "intensiv", "schwer"]) {
        "hart"
    } else if hat(&["mittel", "moderat", "zügig"]) {
        "mittel"
    } else if hat(&["locker", "leicht", "ruhig", "erhol"]) {
        "locker"
    } else {
        ""
    }
    .into()
}

fn aus_json(v: &Value, heute: NaiveDate, leer_erlaubt: bool) -> Result<Gelesen, String> {
    let mut fehler = Vec::new();
    let mut plan = Plan {
        kurzfassung: text(v, "kurzfassung"),
        annahmen: texte(v, "annahmen"),
        aenderungen: texte(v, "aenderungen"),
        anpassen_wenn: texte(v, "anpassen_wenn"),
        ..Default::default()
    };
    for (i, f) in liste(v, "feedback").iter().enumerate() {
        let antwort = text(f, "antwort");
        if !antwort.is_empty() {
            plan.feedback.push(Antwort { nr: zahl(f, "nr").map_or(i + 1, |n| n as usize), antwort });
        }
    }
    for p in liste(v, "phasen") {
        let name = text(p, "name");
        match (kalender::datum(&text(p, "von"), heute), kalender::datum(&text(p, "bis"), heute)) {
            (Some(von), Some(bis)) if von <= bis && !name.is_empty() => plan.phasen.push(Phase {
                name,
                von,
                bis,
                schwerpunkt: text(p, "schwerpunkt"),
                stunden_pro_woche: zahl(p, "stunden_pro_woche"),
                typische_woche: texte(p, "typische_woche"),
                ausdauer: text(p, "ausdauer"),
                kraft: text(p, "kraft"),
            }),
            _ => fehler.push(format!("Bei der Phase „{}“ fehlt ein gültiger Zeitraum.", if name.is_empty() { "ohne Namen" } else { &name })),
        }
    }
    plan.phasen.sort_by_key(|p| p.von);
    for w in liste(v, "wochen") {
        if let Some(d) = kalender::datum(&text(w, "montag"), heute) {
            plan.wochen.push(Wocheninfo { montag: crate::wochen::montag(d), motto: text(w, "motto"), leichter: w["leichter"].as_bool().unwrap_or(false) });
        }
    }
    let roh = liste(v, "einheiten");
    if roh.is_empty() && !(leer_erlaubt && v["einheiten"].is_array()) {
        return Err("In der Antwort stehen keine Einheiten.".into());
    }
    for (i, e) in roh.iter().enumerate() {
        match einheit(e, heute) {
            Ok(Some(e)) => plan.einheiten.push(e),
            Ok(None) => {}
            Err(grund) => {
                let titel = text(e, "titel");
                let wer = if titel.is_empty() { String::new() } else { format!(" („{titel}“)") };
                fehler.push(format!("Einheit {}{wer}: {grund}", i + 1));
            }
        }
    }
    plan.einheiten.sort_by_key(|e| e.datum);
    if plan.einheiten.is_empty() && !(leer_erlaubt && fehler.is_empty()) {
        return Err(format!("Keine der Einheiten ist lesbar. {}", fehler.first().cloned().unwrap_or_else(|| "Es sind nur Ruhetage eingetragen.".into())));
    }
    Ok(Gelesen { plan, fehler })
}

/// `None` bei Ruhetagen: ein leerer Tag im Kalender sagt dasselbe.
fn einheit(v: &Value, heute: NaiveDate) -> Result<Option<Einheit>, String> {
    let art = text(v, "sportart");
    let klein = art.to_lowercase();
    if klein.starts_with("ruhe") || klein.starts_with("pause") || klein == "frei" {
        return Ok(None);
    }
    let roh = text(v, "datum");
    let datum = kalender::datum(&roh, heute).ok_or_else(|| if roh.is_empty() { "Das Datum fehlt.".to_string() } else { format!("„{roh}“ ist kein gültiges Datum.") })?;
    if art.is_empty() {
        return Err("Die Sportart fehlt.".into());
    }
    let sport = match kalender::sportart(&art) {
        Some(s) => s,
        None if ["geh", "spazier", "walk"].iter().any(|w| klein.starts_with(w)) => "walking",
        None => "other",
    };
    let aufbau: Vec<Abschnitt> = liste(v, "aufbau")
        .iter()
        .map(|a| Abschnitt {
            teil: text(a, "teil"),
            mal: zahl(a, "mal").map(|n| n as u32).filter(|n| (2..=100).contains(n)),
            dauer_min: zahl(a, "dauer_min"),
            strecke_km: zahl(a, "strecke_km"),
            pause_min: zahl(a, "pause_min"),
            intensitaet: stufe(&text(a, "intensitaet")),
            vorgabe: text(a, "vorgabe"),
        })
        .filter(|a| !a.teil.is_empty() || !a.vorgabe.is_empty())
        .collect();
    let uebungen: Vec<Uebung> = liste(v, "uebungen")
        .iter()
        .map(|u| Uebung {
            name: text(u, "name"),
            saetze: zahl(u, "saetze").map(|n| n as u32),
            wiederholungen: text(u, "wiederholungen"),
            // 0 in Reserve ist eine gueltige Angabe
            reserve: u["reserve"].as_f64().filter(|r| (0.0..=10.0).contains(r)).or_else(|| zahl(u, "reserve")),
            pause_s: zahl(u, "pause_s"),
            gewicht_kg: zahl(u, "gewicht_kg"),
            hinweis: text(u, "hinweis"),
        })
        .filter(|u| !u.name.is_empty())
        .collect();
    let strecke_km = zahl(v, "strecke_km");
    let dauer_min = zahl(v, "dauer_min").or_else(|| dauer_aus_aufbau(&aufbau));
    if dauer_min.is_none() && strecke_km.is_none() {
        return Err("Es fehlt, wie lange oder wie weit sie geht.".into());
    }
    if dauer_min.is_some_and(|d| d > 1440.0) {
        return Err("Die Dauer ist länger als ein Tag.".into());
    }
    let titel = text(v, "titel");
    Ok(Some(Einheit {
        datum,
        sport: sport.into(),
        titel: if titel.is_empty() { art } else { titel.chars().take(80).collect() },
        zweck: text(v, "zweck"),
        dauer_min,
        strecke_km,
        intensitaet: stufe(&text(v, "intensitaet")),
        aufbau,
        uebungen,
        warum: text(v, "warum"),
    }))
}

fn dauer_aus_aufbau(a: &[Abschnitt]) -> Option<f64> {
    // Nur wenn jeder Teil eine Zeit hat, sonst waere die Summe zu klein.
    let summe: Option<f64> = a.iter().map(|a| a.dauer_min.map(|d| (d + a.pause_min.unwrap_or(0.0)) * a.mal.unwrap_or(1) as f64)).sum();
    summe.filter(|s| *s > 0.0)
}

/// Antwort ohne JSON: Einheiten aus Zeilen mit Tag und Sportart, ohne Aufbau.
fn aus_text(antwort: &str, heute: NaiveDate) -> Result<Gelesen, String> {
    let einheiten = nur_text(antwort, heute);
    if einheiten.is_empty() {
        return Err("In der Antwort fehlt der Teil für den Kalender. Vielleicht hat die KI ihn in eine eigene Datei geschrieben oder es wurde nur ein Teil kopiert.".into());
    }
    let n = einheiten.len();
    Ok(Gelesen {
        plan: Plan { einheiten, ..Default::default() },
        fehler: vec![format!("Der vereinbarte Kalenderteil fehlt. Sportpult hat aus dem Text {n} {} mit Tag und Sportart gelesen, Aufbau und Übungen fehlen aber.", if n == 1 { "Einheit" } else { "Einheiten" })],
    })
}

/// Einheiten aus frei geschriebenem Text, z. B. einem eigenen Plan.
pub fn nur_text(text: &str, heute: NaiveDate) -> Vec<Einheit> {
    kalender::lesen(text, heute).iter().map(kalender::Eintrag::als_einheit).collect()
}

// --- Lesbarer Text -------------------------------------------------------------

fn minuten(m: f64) -> String {
    let m = m.round() as i64;
    if m < 60 { format!("{m} min") } else { format!("{}:{:02} h", m / 60, m % 60) }
}

fn komma(z: f64) -> String {
    format!("{}", (z * 10.0).round() / 10.0).replace('.', ",")
}

pub fn umfang(dauer_min: Option<f64>, strecke_km: Option<f64>) -> String {
    [dauer_min.map(minuten), strecke_km.map(|k| format!("{} km", komma(k)))].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

impl Abschnitt {
    pub fn zeile(&self) -> String {
        let mut t = format!("{}: ", self.teil);
        if let Some(n) = self.mal {
            t += &format!("{n} mal ");
        }
        t += &umfang(self.dauer_min, self.strecke_km);
        if let Some(p) = self.pause_min {
            t += &format!(", dazwischen {} Pause", minuten(p));
        }
        for x in [&self.intensitaet, &self.vorgabe] {
            if !x.is_empty() {
                t += &format!(", {x}");
            }
        }
        t.replace(": , ", ": ")
    }
}

impl Uebung {
    fn zeile(&self) -> String {
        let mut t = self.name.clone();
        if let Some(s) = self.saetze {
            t += &format!(", {s} {}", if s == 1 { "Satz" } else { "Sätze" });
        }
        if !self.wiederholungen.is_empty() {
            t += &format!(", {}", self.wiederholungen);
            if self.wiederholungen.chars().all(|c| !c.is_alphabetic()) {
                t += " Wiederholungen";
            }
        }
        if let Some(g) = self.gewicht_kg {
            t += &format!(", {} kg", komma(g));
        }
        if let Some(r) = self.reserve {
            t += &format!(", {} Wiederholungen in Reserve", komma(r));
        }
        if !self.hinweis.is_empty() {
            t += &format!(". {}", self.hinweis);
        }
        t
    }
}

/// Der Plan als Text, zum Kopieren, Speichern und fuer fruehere Fassungen.
pub fn als_text(p: &Plan) -> String {
    let mut t = String::new();
    let mut absatz = |titel: &str, zeilen: Vec<String>| {
        if !zeilen.is_empty() {
            t += &format!("## {titel}\n{}\n\n", zeilen.join("\n"));
        }
    };
    let punkte = |v: &[String]| v.iter().map(|x| format!("- {x}")).collect::<Vec<_>>();
    absatz("Kurzfassung", Some(p.kurzfassung.clone()).filter(|k| !k.is_empty()).into_iter().collect());
    absatz("Annahmen", punkte(&p.annahmen));
    absatz(
        "Weg zum Ziel",
        p.phasen.iter().map(|f| format!("- {}, {} bis {}: {}", f.name, f.von.format("%d.%m.%Y"), f.bis.format("%d.%m.%Y"), [&f.schwerpunkt, &f.ausdauer, &f.kraft].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" "))).collect(),
    );
    let mut woche = None;
    let mut zeilen = Vec::new();
    let mut bloecke = Vec::new();
    for e in &p.einheiten {
        let m = crate::wochen::montag(e.datum);
        if woche != Some(m) {
            if let Some(alt) = woche.replace(m) {
                bloecke.push((alt, std::mem::take(&mut zeilen)));
            }
        }
        zeilen.push(format!(
            "- **{}: {}**, {}{}",
            datum_kurz(e.datum),
            e.titel,
            umfang(e.dauer_min, e.strecke_km),
            if e.intensitaet.is_empty() { String::new() } else { format!(", {}", e.intensitaet) }
        ));
        zeilen.extend(e.aufbau.iter().map(Abschnitt::zeile));
        zeilen.extend(e.uebungen.iter().map(Uebung::zeile));
        if !e.warum.is_empty() {
            zeilen.push(format!("Warum: {}", e.warum));
        }
    }
    bloecke.extend(woche.map(|m| (m, zeilen)));
    for (m, z) in bloecke {
        let motto = p.wochen.iter().find(|w| w.montag == m).map(|w| w.motto.as_str()).filter(|m| !m.is_empty());
        absatz(&format!("Woche ab {}{}", m.format("%d.%m.%Y"), motto.map(|m| format!(": {m}")).unwrap_or_default()), z);
    }
    absatz("Wann du den Plan anpassen solltest", punkte(&p.anpassen_wenn));
    t.trim_end().to_string()
}
