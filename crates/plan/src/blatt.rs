//! Der Trainingsplan zum Ausdrucken: vorn vier Wochen auf einer Seite, danach
//! Trainingsblaetter mit Platz zum Eintragen. Die Nummer jeder Einheit ist ihre
//! id, damit ein ausgefuelltes Blatt zurueck in die App findet (zettel.rs).

use chrono::{Datelike, Duration, NaiveDate};
use sportpult_core::rusqlite::Connection;

use crate::kalender::{datum_kurz, zeitraum_am, Eintrag};
use crate::pdf::{breite, umbrechen, Pdf, KURZ, LANG};
use crate::struktur::{umfang, Uebung};
use crate::wochen::montag;
use crate::{fassungen, PlanFehler};

const RAND: f64 = 36.0;
/// Gold des Logos, Linien und Text bleiben grau, damit das Drucken billig ist.
const GOLD: [f64; 3] = [0.96, 0.78, 0.42];
const HELL: [f64; 3] = [0.97, 0.95, 0.90];
const LEISE: f64 = 0.4;

/// Liefert das PDF und die Zahl der Trainingsblaetter-Einheiten.
pub fn erstellen(conn: &Connection, heute: NaiveDate) -> Result<Vec<u8>, PlanFehler> {
    let von = montag(heute);
    let bis = von + Duration::days(27);
    // Etwas Rand, damit verschobene und schon gemachte Einheiten zusammenfinden.
    let (alle, _) = zeitraum_am(conn, von - Duration::days(6), bis + Duration::days(6), heute)?;
    let alle: Vec<Eintrag> = alle.into_iter().filter(|e| (von..=bis).contains(&e.datum) && e.status != "skipped").collect();
    if !alle.iter().any(|e| e.datum >= heute && e.status == "planned") {
        return Err(PlanFehler::Eingabe("In den nächsten vier Wochen steht noch nichts im Kalender. Erstell zuerst einen Plan.".into()));
    }
    let wochen = fassungen::aktuelle(conn)?.and_then(|f| f.plan()).map(|p| p.wochen).unwrap_or_default();
    let mut pdf = Pdf::default();
    uebersicht(&mut pdf, &alle, von, heute, |m| wochen.iter().find(|w| w.montag == m).map(|w| w.motto.clone()).unwrap_or_default());
    blaetter(&mut pdf, alle.iter().filter(|e| e.datum >= heute && e.status == "planned"));
    Ok(pdf.fertig(&format!("Trainingsplan {} bis {}", von.format("%d.%m."), bis.format("%d.%m.%Y"))))
}

fn uebersicht(p: &mut Pdf, alle: &[Eintrag], von: NaiveDate, heute: NaiveDate, motto: impl Fn(NaiveDate) -> String) {
    p.seite(true);
    p.text(RAND, 50.0, "Dein Trainingsplan", 20.0, true, 0.0);
    let bis = von + Duration::days(27);
    p.text(RAND, 67.0, &format!("{} bis {}", von.format("%d.%m.%Y"), bis.format("%d.%m.%Y")), 11.0, false, LEISE);
    p.flaeche(RAND, 76.0, LANG - 2.0 * RAND, 2.0, GOLD);
    let (oben, links) = (100.0, RAND);
    let spalte = (LANG - 2.0 * RAND) / 7.0;
    for (i, t) in ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"].iter().enumerate() {
        p.text(links + spalte * i as f64 + 4.0, oben - 6.0, t, 9.0, true, LEISE);
    }
    let hoch = (KURZ - oben - RAND) / 4.0;
    for w in 0..4 {
        let m = von + Duration::days(7 * w);
        let y = oben + hoch * w as f64;
        let text = motto(m);
        p.text(links + 4.0, y + 10.0, &format!("Woche ab {}{}", m.format("%d.%m."), if text.is_empty() { String::new() } else { format!(": {text}") }), 8.5, false, LEISE);
        for t in 0..7 {
            let d = m + Duration::days(t);
            let (x, oben, hoch) = (links + spalte * t as f64, y + 15.0, hoch - 20.0);
            if d == heute {
                p.flaeche(x, oben, spalte, hoch, HELL);
            }
            p.kasten(x, oben, spalte, hoch, 0.5, 0.75);
            p.text(x + 4.0, oben + 11.0, &d.format("%d.%m.").to_string(), 8.0, false, LEISE);
            let mut zeile = oben + 23.0;
            let heute_dran: Vec<&Eintrag> = alle.iter().filter(|e| e.datum == d).collect();
            // Bei mehreren Einheiten am Tag bekommt jede gleich viel Platz.
            let platz = ((hoch - 14.0) / heute_dran.len().max(1) as f64 / 10.0).floor() as usize;
            for e in heute_dran {
                let fertig = e.status == "done";
                let titel = if fertig { format!("{} (gemacht)", e.titel) } else { e.titel.clone() };
                let mut zeilen: Vec<(String, bool)> = umbrechen(&titel, spalte - 8.0, 9.0, true).into_iter().map(|z| (z, true)).collect();
                let menge = umfang(e.dauer_s.map(|s| s / 60.0), e.distanz_m.map(|m| m / 1000.0));
                zeilen.truncate(platz.saturating_sub(1).max(1));
                if platz > 1 && !menge.is_empty() {
                    zeilen.push((menge, false));
                }
                for (z, fett) in zeilen {
                    p.text(x + 4.0, zeile, &z, if fett { 9.0 } else { 8.0 }, fett, if fertig { 0.55 } else { 0.1 });
                    zeile += 10.0;
                }
                zeile += 3.0;
            }
        }
    }
    p.text(RAND, KURZ - 22.0, "Auf den nächsten Seiten findest du jede Einheit mit Platz für deine Notizen.", 9.0, false, LEISE);
}

/// Was auf einem Trainingsblatt steht, schon umbrochen.
struct Block<'a> {
    e: &'a Eintrag,
    einleitung: Vec<String>,
    aufbau: Vec<String>,
    uebungen: Vec<(Uebung, Vec<String>)>,
}

const BREIT: f64 = KURZ - 2.0 * RAND;
const JE_UEBUNG: f64 = 46.0;
const KOPF: f64 = 34.0;
const FUSS: f64 = 74.0;

impl Block<'_> {
    fn hoehe(&self) -> f64 {
        KOPF + 12.0 * (self.einleitung.len() + self.aufbau.len()) as f64 + self.uebungen.iter().map(|u| JE_UEBUNG + 11.0 * u.1.len() as f64).sum::<f64>() + FUSS + 14.0
    }
}

fn vorgabe(u: &Uebung) -> String {
    let mut t = match u.saetze {
        Some(s) => format!("{s} × {}", u.wiederholungen),
        None => u.wiederholungen.clone(),
    };
    if let Some(k) = u.gewicht_kg {
        t += &format!(" mit {} kg", format!("{k}").replace('.', ","));
    }
    if let Some(s) = u.pause_s {
        t += &format!(", {s:.0} s Pause");
    }
    t
}

fn blaetter<'a>(p: &mut Pdf, einheiten: impl Iterator<Item = &'a Eintrag>) {
    let mut y = LANG;
    for e in einheiten {
        let plan = e.als_einheit();
        let satz = if plan.zweck.is_empty() { plan.warum.clone() } else { plan.zweck.clone() };
        let b = Block {
            e,
            einleitung: umbrechen(&satz, BREIT, 9.5, false),
            aufbau: plan.aufbau.iter().flat_map(|a| umbrechen(&format!("• {}", a.zeile()), BREIT, 9.5, false)).collect(),
            uebungen: plan.uebungen.into_iter().map(|u| { let h = umbrechen(&u.hinweis, BREIT - 20.0, 8.5, false).into_iter().take(2).collect(); (u, h) }).collect(),
        };
        // Passt die Einheit ganz auf eine Seite, wird sie nicht geteilt.
        if y + b.hoehe().min(LANG - 2.0 * RAND - 20.0) > LANG - RAND {
            y = neue_seite(p);
        }
        y = block(p, &b, y);
    }
}

fn neue_seite(p: &mut Pdf) -> f64 {
    p.seite(false);
    let t = format!("Seite {}", p.anzahl());
    p.text(KURZ - RAND - breite(&t, 8.0, false), LANG - 20.0, &t, 8.0, false, LEISE);
    p.text(RAND, LANG - 20.0, "Ausgefüllt? Fotografier die Seite und lies sie in Sportpult unter „Plan“ wieder ein.", 8.0, false, LEISE);
    RAND
}

fn feld(p: &mut Pdf, x: f64, y: f64, name: &str, lang: f64, einheit: &str) -> f64 {
    p.text(x, y, name, 9.0, false, LEISE);
    let x = x + breite(name, 9.0, false) + 4.0;
    p.linie(x, y + 2.0, x + lang, y + 2.0, 0.6, 0.5);
    p.text(x + lang + 3.0, y, einheit, 9.0, false, LEISE);
    x + lang + 3.0 + breite(einheit, 9.0, false) + 14.0
}

fn block(p: &mut Pdf, b: &Block, oben: f64) -> f64 {
    let mut y = oben;
    p.flaeche(RAND, y, 3.0, 22.0, GOLD);
    p.text(RAND + 10.0, y + 10.0, &b.e.titel.chars().take(70).collect::<String>(), 13.0, true, 0.0);
    let menge = umfang(b.e.dauer_s.map(|s| s / 60.0), b.e.distanz_m.map(|m| m / 1000.0));
    p.text(RAND + 10.0, y + 22.0, &[datum_kurz(b.e.datum), menge].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "), 9.5, false, LEISE);
    let nr = format!("Nr. {}", b.e.id.unwrap_or_default());
    p.text(KURZ - RAND - breite(&nr, 11.0, true), y + 10.0, &nr, 11.0, true, 0.2);
    y += KOPF;
    for z in b.einleitung.iter().chain(&b.aufbau) {
        y += 12.0;
        p.text(RAND, y - 4.0, z, 9.5, false, 0.15);
    }
    for (nr, (u, hinweis)) in b.uebungen.iter().enumerate() {
        if y + JE_UEBUNG + 11.0 * hinweis.len() as f64 > LANG - RAND {
            y = neue_seite(p);
            p.text(RAND, y + 10.0, &format!("{} (Fortsetzung, Nr. {})", b.e.titel, b.e.id.unwrap_or_default()), 11.0, true, 0.0);
            y += 20.0;
        }
        y += 14.0;
        let name = format!("{}. {}", nr + 1, u.name);
        p.text(RAND, y, &name, 10.5, true, 0.0);
        p.text(RAND + breite(&name, 10.5, true) + 8.0, y, &vorgabe(u), 9.5, false, LEISE);
        for z in hinweis {
            y += 11.0;
            p.text(RAND + 14.0, y, z, 8.5, false, LEISE);
        }
        y += 18.0;
        let x = feld(p, RAND + 14.0, y, "Sätze", 28.0, "");
        let x = feld(p, x, y, "Wiederholungen", 60.0, "");
        let x = feld(p, x, y, "Gewicht", 36.0, "kg");
        p.text(x, y, "Notiz", 9.0, false, LEISE);
        p.linie(x + 26.0, y + 2.0, KURZ - RAND, y + 2.0, 0.6, 0.5);
        y += 14.0;
    }
    if y + FUSS > LANG - RAND {
        y = neue_seite(p);
    }
    y += 20.0;
    let kraft = !b.uebungen.is_empty() || b.e.sport == "strength";
    let mut x = feld(p, RAND, y, "Dauer", 36.0, "min");
    if !kraft && b.e.sport != "yoga" {
        x = feld(p, x, y, "Strecke", 36.0, "km");
    }
    for w in ["leicht", "passend", "zu hart"] {
        p.kasten(x, y - 8.0, 9.0, 9.0, 0.7, 0.4);
        p.text(x + 13.0, y, w, 9.0, false, 0.2);
        x += 13.0 + breite(w, 9.0, false) + 12.0;
    }
    y += 22.0;
    p.text(RAND, y, "Notizen", 9.0, false, LEISE);
    p.linie(RAND + 40.0, y + 2.0, KURZ - RAND, y + 2.0, 0.6, 0.5);
    y += 18.0;
    p.linie(RAND, y + 2.0, KURZ - RAND, y + 2.0, 0.6, 0.5);
    y + 28.0
}

/// Dateiname, z. B. "Trainingsplan-2027-01-04.pdf"
pub fn dateiname(heute: NaiveDate) -> String {
    let m = montag(heute);
    format!("Trainingsplan-{}-{:02}-{:02}.pdf", m.year(), m.month(), m.day())
}
