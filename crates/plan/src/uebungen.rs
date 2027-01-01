//! Katalog der Kraftuebungen (daten/uebungen.json): Anleitung, typische Fehler,
//! noetige Geraete und die Haltungen fuer die Zeichnung. Daraus kommen die
//! Uebung der Woche, Vorschlaege zum Tauschen und die Einheiten fuer "30 Minuten".

use std::collections::BTreeSet;
use std::sync::OnceLock;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection, OptionalExtension};

use crate::kalender;
use crate::struktur::{Einheit, Uebung};
use crate::wochen::montag;
use crate::{klartext, mitreden, profil, PlanFehler};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Eintrag {
    pub key: String,
    pub name: String,
    pub englisch: String,
    pub bereich: String,
    /// Gleiche Muster ersetzen einander, z. B. "ziehen_senkrecht".
    pub muster: String,
    /// Aus jeder Gruppe wird ein Geraet gebraucht, leer heisst ohne Geraete.
    pub geraete: Vec<Vec<String>>,
    pub laufen: bool,
    pub gewicht: bool,
    pub saetze: u32,
    pub wiederholungen: String,
    pub pause_s: f64,
    pub je_seite: bool,
    pub warum: String,
    pub schritte: Vec<String>,
    pub fehler: Vec<String>,
    /// Woran die Uebung in einem Plan zu erkennen ist.
    pub woerter: Vec<String>,
    /// Koerperstellen, die sie kraeftigt.
    pub stellen: Vec<String>,
    pub bild: Value,
}

pub type Geraete = BTreeSet<&'static str>;

pub fn alle() -> &'static [Eintrag] {
    static K: OnceLock<Vec<Eintrag>> = OnceLock::new();
    K.get_or_init(|| serde_json::from_str(include_str!("../daten/uebungen.json")).expect("uebungen.json"))
}

/// Liest Geraete aus dem freien Text im Profil. Unbekanntes wird uebergangen.
pub fn geraete(text: &str) -> Geraete {
    let klein = text.to_lowercase();
    let mut g = Geraete::new();
    let mut nicht = false;
    for w in klein.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if w.starts_with("kein") || w == "ohne" {
            nicht = true;
            continue;
        }
        let hat = |t: &[&str]| t.iter().any(|t| w.contains(t));
        let ist = |t: &[&str]| t.contains(&w);
        let neu: &[&'static str] = if w == "lang" {
            &["langhantel"]
        } else if w == "kurz" {
            &["kurzhantel"]
        } else if hat(&["langhantel"]) {
            &["langhantel"]
        } else if hat(&["kurzhantel"]) {
            &["kurzhantel"]
        } else if hat(&["kettlebell", "kugelhantel"]) || ist(&["kb"]) {
            &["kettlebell"]
        } else if ist(&["sz"]) || w.starts_with("szstange") {
            &["sz-stange"]
        } else if w.ends_with("bank") || w.ends_with("bänke") {
            &["bank"]
        } else if hat(&["plyobox"]) || ist(&["kasten", "box", "stufe", "treppe", "stepper"]) {
            &["kasten"]
        } else if hat(&["klimmzug"]) {
            &["klimmzugstange"]
        } else if w.starts_with("dip") {
            &["dipstange"]
        } else if ist(&["ringe", "ringen"]) || hat(&["turnring", "gymnastikring"]) {
            &["ringe"]
        } else if hat(&["seilzug", "kabelzug", "latzug"]) || ist(&["lat"]) {
            &["seilzug"]
        } else if hat(&["bauchroll", "bauchrad", "abwheel"]) || ist(&["wheel"]) {
            &["bauchroller"]
        } else if hat(&["fitnessstudio", "gym"]) && !hat(&["gymnastik"]) {
            &["langhantel", "kurzhantel", "kettlebell", "sz-stange", "bank", "kasten", "klimmzugstange", "dipstange", "seilzug"]
        } else {
            &[]
        };
        if !neu.is_empty() && !nicht {
            g.extend(neu);
        }
        if !neu.is_empty() {
            nicht = false;
        }
    }
    g
}

pub fn passt(e: &Eintrag, g: &Geraete) -> bool {
    e.geraete.iter().all(|gruppe| gruppe.iter().any(|x| g.contains(x.as_str())))
}

/// Uebung im Katalog zu einem Namen aus dem Plan oder von der Uhr.
pub fn finden(name: &str) -> Option<&'static Eintrag> {
    let k = name.trim().to_lowercase();
    alle().iter().find(|e| e.name.to_lowercase() == k || e.key == k || e.englisch == k).or_else(|| {
        alle()
            .iter()
            .flat_map(|e| e.woerter.iter().map(move |w| (e, w)))
            .filter(|(_, w)| k.contains(w.as_str()))
            .max_by_key(|(_, w)| w.len())
            .map(|(e, _)| e)
    })
}

/// Belastet die Uebung die Beine so, dass ein langer Lauf am Tag danach leidet?
pub fn beine(name: &str) -> bool {
    match finden(name) {
        Some(e) => matches!(e.bereich.as_str(), "Beine" | "Hüfte") && !matches!(e.muster.as_str(), "huefte_seite") && e.key != "bruecke",
        None => klartext::bereich(name) == Some("Beine"),
    }
}

impl Eintrag {
    pub fn als_uebung(&self) -> Uebung {
        Uebung {
            name: self.name.clone(),
            saetze: Some(self.saetze),
            wiederholungen: if self.je_seite { format!("{} je Seite", self.wiederholungen) } else { self.wiederholungen.clone() },
            pause_s: Some(self.pause_s),
            hinweis: self.schritte.get(1).cloned().unwrap_or_default(),
            ..Default::default()
        }
    }
}

/// Drei Uebungen fuer dieselben Muskeln, die zur Ausruestung passen.
pub fn alternativen(name: &str, g: &Geraete, gesperrt: &[String], schon: &[String]) -> Vec<&'static Eintrag> {
    let selbst = finden(name);
    let bereich = selbst.map(|e| e.bereich.as_str()).or_else(|| klartext::bereich(name)).unwrap_or("Rumpf");
    let belegt = |e: &Eintrag| {
        Some(e.key.as_str()) == selbst.map(|s| s.key.as_str()) || gesperrt.iter().chain(schon).any(|n| finden(n).is_some_and(|x| x.key == e.key))
    };
    let mut v: Vec<(u32, &Eintrag)> = alle()
        .iter()
        .filter(|e| passt(e, g) && !belegt(e))
        .filter_map(|e| {
            let muster = selbst.is_some_and(|s| s.muster == e.muster);
            let stellen = selbst.map_or(0, |s| s.stellen.iter().filter(|x| e.stellen.contains(x)).count() as u32);
            let gleich = e.bereich == bereich;
            // Mit Gewicht bleibt mit Gewicht, sofern es passt.
            let art = selbst.is_some_and(|s| s.gewicht == e.gewicht) as u32;
            (muster || gleich || stellen > 1).then_some((muster as u32 * 8 + gleich as u32 * 4 + stellen * 2 + art * 7, e))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(3).map(|(_, e)| e).collect()
}

// --- Fokus ------------------------------------------------------------------------

const FOKUS: &str = "uebung_fokus";
pub const BEREICHE: [&str; 8] = ["Beine", "Hüfte", "Waden", "Rumpf", "Brust", "Schultern", "Rücken", "Arme"];
/// Auswahl fuer Uebungen, die ohne Geraete gehen.
pub const OHNE: &str = "ohne";

/// Worauf die Uebungsvorschlaege zielen. Leer heisst gemischt.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fokus {
    pub bereich: String,
    pub geraet: String,
}

impl Fokus {
    fn trifft(&self, e: &Eintrag) -> bool {
        (self.bereich.is_empty() || e.bereich == self.bereich)
            && match self.geraet.as_str() {
                "" => true,
                OHNE => e.geraete.is_empty(),
                g => e.geraete.iter().flatten().any(|x| x == g),
            }
    }
}

/// Ein Geraet, das nicht mehr im Profil steht, zaehlt nicht mehr.
fn fokus(conn: &Connection, g: &Geraete) -> Result<Fokus, PlanFehler> {
    let json: Option<String> = conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [FOKUS], |r| r.get(0)).optional()?;
    let mut f: Fokus = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    if f.geraet != OHNE && !g.contains(f.geraet.as_str()) {
        f.geraet.clear();
    }
    Ok(f)
}

pub fn fokus_setzen(conn: &Connection, f: &Fokus) -> Result<(), PlanFehler> {
    let g = geraete(&profil::laden(conn)?.ausruestung);
    if !f.bereich.is_empty() && !BEREICHE.contains(&f.bereich.as_str()) {
        return Err(PlanFehler::Eingabe("Diese Muskelgruppe gibt es nicht.".into()));
    }
    if !f.geraet.is_empty() && f.geraet != OHNE && !g.contains(f.geraet.as_str()) {
        return Err(PlanFehler::Eingabe("Dieses Gerät steht nicht in deinem Profil.".into()));
    }
    if !alle().iter().any(|e| passt(e, &g) && f.trifft(e)) {
        return Err(PlanFehler::Eingabe("Dazu gibt es keine Übung. Wähle eine andere Muskelgruppe oder ein anderes Gerät.".into()));
    }
    crate::merken(conn, FOKUS, &serde_json::to_string(f).unwrap_or_default())
}

// --- Uebung der Woche -----------------------------------------------------------

const WOCHE: &str = "uebung_der_woche";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Gezeigt {
    montag: NaiveDate,
    key: String,
    frueher: Vec<String>,
}

/// Feste, aber gemischte Reihenfolge.
fn streuung(key: &str) -> u32 {
    key.bytes().fold(2_166_136_261, |h, b| (h ^ b as u32).wrapping_mul(16_777_619))
}

/// Dieselbe Uebung die ganze Woche lang, naechste Woche eine neue. Zwei von
/// drei helfen besonders beim Laufen. Was er schon macht, kommt zuletzt. Ein
/// neuer Fokus wirkt sofort, sofern die jetzige Uebung nicht dazu passt.
pub fn der_woche(conn: &Connection, heute: NaiveDate) -> Result<Value, PlanFehler> {
    let g = geraete(&profil::laden(conn)?.ausruestung);
    let gesperrt = mitreden::gesperrte(conn)?;
    let frei = |e: &&Eintrag| passt(e, &g) && !gesperrt.iter().any(|n| finden(n).is_some_and(|x| x.key == e.key));
    let mut fokus = fokus(conn, &g)?;
    // Mag er nichts davon, gilt wieder die ganze Auswahl.
    if !alle().iter().any(|e| frei(&e) && fokus.trifft(e)) {
        fokus = Fokus::default();
    }
    let erlaubt = |e: &&Eintrag| frei(e) && fokus.trifft(e);
    let json: Option<String> = conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [WOCHE], |r| r.get(0)).optional()?;
    let mut z: Gezeigt = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    let mo = montag(heute);
    let jetzige = alle().iter().find(|e| e.key == z.key).filter(erlaubt);
    let e = match jetzige.filter(|_| z.montag == mo) {
        Some(e) => e,
        None => {
            // Nach einem Wechsel mitten in der Woche darf die alte wiederkommen.
            if z.montag == mo && z.frueher.last() == Some(&z.key) {
                z.frueher.pop();
            }
            let bekannt = bekannte(conn)?;
            let mut frei: Vec<&Eintrag> = alle().iter().filter(erlaubt).filter(|e| !z.frueher.contains(&e.key)).collect();
            if frei.is_empty() {
                // Alles gezeigt: von vorn, aber nicht gleich mit der letzten.
                let durch: BTreeSet<&str> = alle().iter().filter(erlaubt).map(|e| e.key.as_str()).collect();
                z.frueher.retain(|k| !durch.contains(k.as_str()));
                frei = alle().iter().filter(erlaubt).collect();
            }
            let laufen = z.frueher.len() % 3 != 2;
            let vorige = alle().iter().find(|e| e.key == z.key).map(|e| e.bereich.clone());
            frei.sort_by_key(|e| (e.key == z.key, bekannt.contains(&e.key), e.laufen != laufen, Some(&e.bereich) == vorige.as_ref(), streuung(&e.key)));
            let e = frei.first().copied().ok_or_else(|| PlanFehler::Eingabe("Keine Übung passt zu deiner Auswahl".into()))?;
            z = Gezeigt { montag: mo, key: e.key.clone(), frueher: z.frueher };
            z.frueher.push(e.key.clone());
            crate::merken(conn, WOCHE, &serde_json::to_string(&z).unwrap_or_default())?;
            e
        }
    };
    let (kommend, _) = kalender::zeitraum(conn, heute, heute + chrono::Duration::days(13))?;
    let drin = kommend.iter().any(|k| k.einheit.as_ref().is_some_and(|x| x.uebungen.iter().any(|u| u.name == e.name)));
    Ok(json!({"uebung": e, "im_plan": drin, "nummer": z.frueher.len(), "fokus": fokus, "von": alle().iter().filter(erlaubt).count()}))
}

/// Was in den letzten Monaten schon vorkam.
fn bekannte(conn: &Connection) -> Result<BTreeSet<String>, PlanFehler> {
    let namen: Vec<String> = conn
        .prepare("SELECT DISTINCT e.canonical_name FROM strength_set s JOIN exercise e ON e.id = s.exercise_id")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(namen.iter().filter_map(|n| finden(n)).map(|e| e.key.clone()).collect())
}

/// Alle Uebungen mit der Angabe, ob sie zur Ausruestung passen.
pub fn liste(conn: &Connection) -> Result<Value, PlanFehler> {
    let text = profil::laden(conn)?.ausruestung;
    let (g, gesperrt) = (geraete(&text), mitreden::gesperrte(conn)?);
    Ok(json!({
        "ausruestung": g,
        "fokus": fokus(conn, &g)?,
        "uebungen": alle().iter().map(|e| json!({"uebung": e, "passt": passt(e, &g), "gesperrt": gesperrt.iter().any(|n| finden(n).is_some_and(|x| x.key == e.key))})).collect::<Vec<_>>(),
    }))
}

/// Haengt eine Uebung mit zwei Saetzen an die naechste Krafteinheit an.
pub fn einplanen(conn: &Connection, key: &str, heute: NaiveDate) -> Result<Value, PlanFehler> {
    let e = alle().iter().find(|e| e.key == key).ok_or_else(|| PlanFehler::Eingabe("Diese Übung gibt es nicht".into()))?;
    let (kommend, _) = kalender::zeitraum_am(conn, heute, heute + chrono::Duration::days(28), heute)?;
    let naechste = kommend
        .iter()
        .find(|k| k.sport == "strength" && k.status == "planned")
        .ok_or_else(|| PlanFehler::Eingabe("In den nächsten vier Wochen ist kein Krafttraining geplant. Plane zuerst eins im Kalender.".into()))?;
    let mut einheit = naechste.als_einheit();
    if einheit.uebungen.iter().any(|u| u.name == e.name) {
        return Err(PlanFehler::Eingabe("Die Übung steht schon in deiner nächsten Krafteinheit.".into()));
    }
    let neu = Uebung { saetze: Some(e.saetze.min(2)), ..e.als_uebung() };
    einheit.uebungen.push(neu);
    einheit_setzen(conn, naechste.id.unwrap_or_default(), &einheit)?;
    Ok(json!({"datum": naechste.datum, "titel": naechste.titel}))
}

/// Schreibt Aufbau und Uebungen zurueck, der Eintrag bleibt sonst gleich.
pub(crate) fn einheit_setzen(conn: &Connection, id: i64, e: &Einheit) -> Result<(), PlanFehler> {
    let j = serde_json::to_string(e).map_err(|e| PlanFehler::Eingabe(e.to_string()))?;
    conn.execute("UPDATE planned_workouts SET einheit = ?2 WHERE id = ?1", params![id, j])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn katalog_ist_vollstaendig() {
        for e in alle() {
            assert!(e.schritte.len() == 3 && e.fehler.len() >= 2 && !e.warum.is_empty(), "{}", e.key);
            assert!(!e.woerter.is_empty() && finden(&e.name).unwrap().key == e.key && finden(&e.englisch).unwrap().key == e.key, "{}", e.key);
            assert!(e.bild["start"]["r"].is_number() && e.bild["ende"]["b"].is_array(), "{}", e.key);
        }
    }

    #[test]
    fn liest_ausruestung() {
        let g = geraete("Kurz-/Langhantel, SZ-Stange, Turnringe, Kettlebell 12 kg, Bank, Ab-Wheel, kein Seilzug, Springseil");
        assert_eq!(g, ["bank", "bauchroller", "kettlebell", "kurzhantel", "langhantel", "ringe", "sz-stange"].into());
        assert!(geraete("").is_empty() && geraete("Rennrad und Rudergerät").is_empty());
    }

    #[test]
    fn tauscht_gegen_gleiche_muskeln() {
        let g = geraete("Kurzhantel, Bank");
        let a = alternativen("Kniebeuge mit Langhantel", &g, &[], &[]);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].muster, "kniebeuge");
        assert!(a.iter().all(|e| passt(e, &g) && e.key != "kniebeuge"));
        let b = alternativen("Kniebeuge mit Langhantel", &g, &[a[0].name.clone()], &[]);
        assert!(b.iter().all(|e| e.key != a[0].key));
        assert_eq!(alternativen("Seltsame Übung", &Geraete::new(), &[], &[]).len(), 3);
    }
}
