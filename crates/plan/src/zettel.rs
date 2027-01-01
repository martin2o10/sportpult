//! Ausgefuellte Trainingsblaetter zurueck in die App. Die KI liest das Foto und
//! antwortet in einem festen Format, mit eigenem Key direkt oder per Kopieren.
//! Gespeichert wird erst, was der Nutzer in der Vorschau bestaetigt.

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use sportpult_core::rusqlite::Connection;

use crate::kalender::{datum_kurz, zeitraum_am};
use crate::PlanFehler;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Satz {
    pub name: String,
    pub saetze: Option<u32>,
    pub wiederholungen: Option<u32>,
    pub sekunden: Option<u32>,
    pub gewicht_kg: Option<f64>,
    pub notiz: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Blatt {
    pub nr: i64,
    pub dauer_min: Option<f64>,
    pub strecke_km: Option<f64>,
    /// "leicht", "passend" oder "hart"
    pub empfinden: Option<String>,
    pub notiz: String,
    pub uebungen: Vec<Satz>,
}

#[derive(Deserialize)]
struct Antwort {
    sportpult_zettel: u32,
    #[serde(default)]
    einheiten: Vec<Blatt>,
}

/// Ein Blatt mit der geplanten Einheit, zu der es gehoert.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fund {
    pub blatt: Blatt,
    pub titel: String,
    pub sport: String,
    pub datum: NaiveDate,
    /// Schon aufgezeichnete Einheit: dann kommt nur die Notiz dazu.
    pub activity_id: Option<i64>,
}

/// Auftrag fuer das Foto, mit den Einheiten, die auf dem Blatt stehen koennen.
pub fn auftrag(conn: &Connection, heute: NaiveDate) -> Result<String, PlanFehler> {
    let (g, _) = zeitraum_am(conn, heute - Duration::days(35), heute + Duration::days(7), heute)?;
    let liste: Vec<String> = g
        .iter()
        .filter_map(|e| {
            let namen: Vec<&str> = e.einheit.iter().flat_map(|x| &x.uebungen).map(|u| u.name.as_str()).collect();
            Some(format!("- Nr. {}: {}, {}{}", e.id?, datum_kurz(e.datum), e.titel, if namen.is_empty() { String::new() } else { format!(" ({})", namen.join(", ")) }))
        })
        .collect();
    Ok(format!(
        "Auf dem Foto sind von Hand ausgefüllte Trainingsblätter. Lies ab, was eingetragen ist, und antworte nur mit einem JSON-Block in diesem Format:\n\
         {{\"sportpult_zettel\": 1, \"einheiten\": [{{\"nr\": 12, \"dauer_min\": 50, \"strecke_km\": null, \"empfinden\": \"passend\", \"notiz\": \"\", \
         \"uebungen\": [{{\"name\": \"Kniebeuge\", \"saetze\": 3, \"wiederholungen\": 8, \"sekunden\": null, \"gewicht_kg\": 40, \"notiz\": \"\"}}]}}]}}\n\
         Regeln:\n\
         - \"nr\" steht rechts oben an jeder Einheit.\n\
         - Nimm nur Einheiten auf, bei denen von Hand etwas eingetragen ist.\n\
         - Was leer oder nicht lesbar ist, bleibt null oder \"\". Rate nicht und übernimm keine gedruckten Vorgaben als Ergebnis.\n\
         - \"empfinden\" ist \"leicht\", \"passend\", \"hart\" oder null.\n\
         - Unterscheiden sich die Sätze einer Übung, mach aus jedem Satz einen eigenen Eintrag mit \"saetze\": 1.\n\
         - Haltezeiten gehören in \"sekunden\", nicht in \"wiederholungen\".\n\
         Diese Einheiten gibt es:\n{}",
        liste.join("\n")
    ))
}

/// Liest die Antwort. Liefert, was sich zuordnen liess, und Saetze zum Rest.
pub fn lesen(conn: &Connection, antwort: &str, heute: NaiveDate) -> Result<(Vec<Fund>, Vec<String>), PlanFehler> {
    let falsch = || PlanFehler::Eingabe("Das ist nicht die Antwort zum Trainingsblatt. Kopier die ganze Antwort der KI und füg sie hier ein.".into());
    let (von, bis) = (antwort.find('{').ok_or_else(falsch)?, antwort.rfind('}').ok_or_else(falsch)?);
    let a: Antwort = serde_json::from_str(antwort.get(von..=bis).ok_or_else(falsch)?).map_err(|_| falsch())?;
    if a.sportpult_zettel != 1 {
        return Err(falsch());
    }
    let (g, _) = zeitraum_am(conn, heute - Duration::days(70), heute + Duration::days(28), heute)?;
    let (mut funde, mut fehler): (Vec<Fund>, Vec<String>) = Default::default();
    for mut b in a.einheiten {
        let Some(e) = g.iter().find(|e| e.id == Some(b.nr)) else {
            fehler.push(format!("Die Einheit Nr. {} gibt es in deinem Kalender nicht mehr.", b.nr));
            continue;
        };
        if e.datum > heute {
            fehler.push(format!("„{}“ am {} liegt noch in der Zukunft.", e.titel, datum_kurz(e.datum)));
            continue;
        }
        if funde.iter().any(|f| f.blatt.nr == b.nr) {
            continue;
        }
        b.empfinden = b.empfinden.filter(|w| matches!(w.as_str(), "leicht" | "passend" | "hart"));
        b.dauer_min = b.dauer_min.filter(|m| (1.0..=1440.0).contains(m));
        b.strecke_km = b.strecke_km.filter(|k| (0.001..=1000.0).contains(k));
        b.notiz = b.notiz.trim().chars().take(1000).collect();
        b.uebungen.retain(|u| !u.name.trim().is_empty());
        b.uebungen.truncate(60);
        for u in &mut b.uebungen {
            u.name = u.name.trim().chars().take(60).collect();
            u.notiz = u.notiz.trim().chars().take(300).collect();
            u.saetze = u.saetze.filter(|s| (1..=50).contains(s));
            u.wiederholungen = u.wiederholungen.filter(|w| (1..=1000).contains(w));
            u.sekunden = u.sekunden.filter(|s| (1..=7200).contains(s));
            u.gewicht_kg = u.gewicht_kg.filter(|k| (0.0..=1000.0).contains(k));
        }
        funde.push(Fund { titel: e.titel.clone(), sport: e.sport.clone(), datum: e.datum, activity_id: e.activity_id, blatt: Blatt { dauer_min: b.dauer_min.or(e.dauer_s.map(|s| s / 60.0)), ..b } });
    }
    if funde.is_empty() && fehler.is_empty() {
        fehler.push("Auf dem Foto war nichts von Hand eingetragen.".into());
    }
    Ok((funde, fehler))
}

impl Blatt {
    /// Alle Notizen in einem Text, die zu einer Uebung mit deren Namen davor.
    /// `mit_werten` nimmt auch Saetze und Gewichte auf.
    pub fn notizen(&self, mit_werten: bool) -> String {
        let mut z: Vec<String> = Some(self.notiz.clone()).filter(|n| !n.is_empty()).into_iter().collect();
        for u in &self.uebungen {
            let mut t = Vec::new();
            if mit_werten {
                let menge = match (u.wiederholungen, u.sekunden) {
                    (Some(w), _) => format!("{} × {w}", u.saetze.unwrap_or(1)),
                    (_, Some(s)) => format!("{} × {s} Sekunden", u.saetze.unwrap_or(1)),
                    _ => String::new(),
                };
                let kg = u.gewicht_kg.map(|k| format!("{} kg", format!("{k}").replace('.', ","))).unwrap_or_default();
                t.extend([menge, kg]);
            }
            t.push(u.notiz.clone());
            t.retain(|x| !x.is_empty());
            if !t.is_empty() {
                z.push(format!("{}: {}", u.name, t.join(", ")));
            }
        }
        z.join("\n")
    }
}
