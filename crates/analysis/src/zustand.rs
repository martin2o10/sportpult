//! Bereich "Analyse": Trainingszustand heute, Entwicklung und Weg zum Ziel.
//! Jede Aussage nennt ihre Zahlen. Reichen die Daten nicht, steht das da.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection, Error};
use sportpult_rechenkern::{belastung, Guete, Sport, Wert};

use crate::evaluators::{bester_satz, wdh_grenze, median, saetze_je_gruppe, ts, HART_ANTEIL_MAX};
use crate::text::{dauer, de, km, kurz, mmss, ortstag, und, vor, zeit};
use crate::zonen::{self, Einteilung};
use crate::trainingszustand::{self, Leistung, Training};
use crate::{gesundheit, prognose, ziele};

/// Eine Aussage mit ihrem Thema. `ton`: "gut", "achtung" oder "neutral".
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Aussage {
    pub thema: &'static str,
    pub ton: &'static str,
    pub text: String,
    pub begriffe: &'static [&'static str],
    pub quelle: Option<&'static str>,
}

pub(crate) struct Tag {
    pub(crate) datum: NaiveDate,
    sport: String,
    stunden: f64,
    pub(crate) last: Wert,
    zonen: Option<[f64; 5]>,
    locker_s: f64,
}

/// Mindestabstand, ab dem sich die Ausdauer veraendert hat (eigene Festlegung).
const AUSDAUER_SCHWELLE: f64 = 0.02;
/// Beim Rudern in Watt: Die Leistung waechst mit der dritten Potenz des Tempos.
const RUDERN_SCHWELLE: f64 = 0.04;
/// So viele Einheiten braucht jeder der beiden Zeitraeume.
const VERGLEICH_MIN: usize = 4;

/// Veraenderung der Mediane und ob sie groesser ist als das, was die eigenen
/// Schwankungen von selbst ergeben. Die Grenze waechst mit der Streuung und sinkt
/// mit der Zahl der Einheiten: 1,645 Standardfehler eines Medians.
fn vergleichen(neu: &[f64], alt: &[f64], mindestens: f64) -> Option<(f64, &'static str)> {
    if neu.len() < VERGLEICH_MIN || alt.len() < VERGLEICH_MIN {
        return None;
    }
    let (n, a) = (median(neu)?, median(alt)?);
    let quadrate = |w: &[f64]| -> f64 {
        let m = w.iter().sum::<f64>() / w.len() as f64;
        w.iter().map(|x| (x - m).powi(2)).sum()
    };
    let (k, l) = (neu.len() as f64, alt.len() as f64);
    let streuung = ((quadrate(neu) + quadrate(alt)) / (k + l - 2.0)).sqrt() / a;
    let grenze = mindestens.max(1.645 * 1.2533 * streuung * (1.0 / k + 1.0 / l).sqrt());
    let d = n / a - 1.0;
    Some((d, if d >= grenze { "steigt" } else if d <= -grenze { "sinkt" } else if d.abs() >= mindestens { "unklar" } else { "stabil" }))
}

pub fn ansicht(conn: &Connection, jetzt: DateTime<Utc>) -> Result<Value, Error> {
    let heute = jetzt.with_timezone(&Local).date_naive();
    let einteilung = zonen::einteilung(conn, jetzt)?;
    let hfmax = einteilung.as_ref().map(|e| e.hfmax.clone());
    let mut aussagen = Vec::new();
    let tage = tage(conn, jetzt, 16 * 7 + 1, einteilung.as_ref())?;
    let belastung = belastung(&tage, heute, &mut aussagen);
    let ausdauer = ausdauer(conn, jetzt, hfmax.as_ref().map(|h| h.wert), &mut aussagen)?;
    let verteilung = verteilung(&tage, heute, einteilung.as_ref(), &mut aussagen);
    let kraft = kraft(conn, jetzt, &mut aussagen)?;
    let ziel = ziel(conn, jetzt, &mut aussagen)?;
    let entwicklung = entwicklung(conn, heute)?;
    let zwei_wochen = letzte_14(&tage, heute);
    let zustand = (!tage.is_empty()).then(|| -> Result<_, Error> {
        let leistung = leistungen(conn, jetzt, &ausdauer, &kraft, hfmax.as_ref().map(|h| h.wert))?;
        Ok(trainingszustand::bestimmen(&training(&tage, heute, &belastung), &leistung, &gesundheit::erholung(conn, heute)?))
    });
    let zustand = zustand.transpose()?;
    Ok(json!({
        "tage": zwei_wochen, "trainingszustand": zustand,
        "stand": heute, "aussagen": aussagen, "hfmax": hfmax, "belastung": belastung, "ausdauer": ausdauer,
        "verteilung": verteilung, "kraft": kraft, "ziel": ziel, "entwicklung": entwicklung,
    }))
}

pub(crate) fn tage(conn: &Connection, jetzt: DateTime<Utc>, n: i64, einteilung: Option<&Einteilung>) -> Result<Vec<Tag>, Error> {
    let (ab, bis) = (ts(jetzt - Duration::days(n)), ts(jetzt + Duration::days(1)));
    let puls = zonen::pulsverteilungen(conn, &ab, &bis)?;
    let mut stmt = conn.prepare(
        "SELECT a.id, a.start_time, a.sport_type, a.zeit_s, a.avg_heart_rate, w.anstrengung
         FROM einheit a LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id WHERE a.start_time >= ?1 AND a.start_time < ?2 ORDER BY a.start_time",
    )?;
    let zeilen: Vec<(i64, String, String, f64, Option<f64>, Option<f64>)> = stmt
        .query_map([&ab, &bis], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<Result<_, _>>()?;
    let eigene: Vec<f64> = conn
        .prepare("SELECT w.anstrengung FROM aktivitaet_eigen w JOIN activity a ON a.id = w.activity_id WHERE a.sport_type = 'strength' AND w.anstrengung IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let ueblich = median(&eigene);
    let koerper = zonen::koerper(conn, jetzt, einteilung)?;
    Ok(zeilen
        .into_iter()
        .filter_map(|(id, start, sport, s, mittel, rpe)| {
            let p = puls.get(&id).map(Vec::as_slice);
            let grenzen = einteilung.map(|e| e.grenzen(&sport));
            Some(Tag {
                datum: ortstag(&start)?,
                stunden: s / 3600.0,
                last: belastung::belastung(&belastung::Eingabe { dauer_s: s, puls: p, puls_mittel: mittel, anstrengung: rpe, kraft_ueblich: ueblich }, Sport::aus(&sport), &koerper),
                sport,
                zonen: p.zip(grenzen).map(|(p, g)| zonen::verteilen(p, &g)),
                locker_s: p.zip(einteilung).map_or(0.0, |(p, e)| e.locker(p)),
            })
        })
        .collect())
}

/// Die letzten 14 Tage einzeln, aeltester zuerst, auch die ohne Training.
fn letzte_14(tage: &[Tag], heute: NaiveDate) -> Vec<Value> {
    (0..14)
        .rev()
        .map(|i| {
            let d = heute - Duration::days(i);
            let einheiten: Vec<Value> = tage.iter().filter(|t| t.datum == d).map(|t| json!({"sport": t.sport, "dauer_s": t.stunden * 3600.0})).collect();
            json!({"datum": d, "einheiten": einheiten})
        })
        .collect()
}

fn belastung(tage: &[Tag], heute: NaiveDate, out: &mut Vec<Aussage>) -> Value {
    let montag = |d: NaiveDate| d - Duration::days(d.weekday().num_days_from_monday() as i64);
    let wochen: Vec<Value> = (0..16)
        .rev()
        .map(|w| {
            let m = montag(heute) - Duration::weeks(w);
            let der: Vec<&Tag> = tage.iter().filter(|t| montag(t.datum) == m).collect();
            json!({"montag": m, "punkte": der.iter().map(|t| t.last.zahl).sum::<f64>().round(), "stunden": der.iter().map(|t| t.stunden).sum::<f64>()})
        })
        .collect();
    let im = |von: i64, bis: i64| {
        let (a, b) = (heute - Duration::days(von), heute - Duration::days(bis));
        tage.iter().filter(move |t| t.datum > a && t.datum <= b)
    };
    let summe = |von, bis| im(von, bis).fold((0.0, 0.0, 0.0), |s, t| (s.0 + t.last.zahl, s.1 + t.stunden, s.2 + if t.last.guete == Guete::Grob { t.stunden } else { 0.0 }));
    let (p7, h7, _) = summe(7, 0);
    let (p28, h28, g28) = summe(35, 7);
    // Sieben-Tage-Schritte bis heute: Eine angefangene Kalenderwoche saehe sonst wie ein Einbruch aus.
    let bloecke: Vec<Value> = (0..16)
        .rev()
        .map(|w| {
            let (punkte, stunden, _) = summe(7 * w + 7, 7 * w);
            json!({"von": heute - Duration::days(7 * w + 6), "bis": heute - Duration::days(7 * w), "punkte": punkte.round(), "stunden": stunden})
        })
        .collect();
    let ruhetage = (0..14).filter(|i| !tage.iter().any(|t| t.datum == heute - Duration::days(*i))).count();
    let alte_wochen = (1..5).filter(|w| im(7 * w + 7, 7 * w).next().is_some()).count();
    let verhaeltnis = (p28 > 0.0 && alte_wochen >= 3).then(|| p7 / (p28 / 4.0));
    if let Some(v) = verhaeltnis {
        let vergleich = match v {
            v if v > 1.3 => "deutlich mehr als",
            v if v > 1.1 => "etwas mehr als",
            v if v < 0.7 => "deutlich weniger als",
            v if v < 0.9 => "etwas weniger als",
            _ => "etwa so viel wie",
        };
        let mut text = format!(
            "In den letzten sieben Tagen hast du {} trainiert. Nach Dauer und Anstrengung ist das {vergleich} im Schnitt der vier Wochen davor ({} pro Woche).",
            dauer(h7 * 3600.0),
            dauer(h28 / 4.0 * 3600.0)
        );
        if v > 1.3 {
            text += " Achte jetzt besonders auf Schlaf und lockere Tage.";
        } else if v < 0.7 {
            text += " Als Erholungswoche ist das gut. Steig danach wieder in Stufen ein.";
        }
        out.push(Aussage { thema: "Belastung", ton: if v > 1.3 { "achtung" } else { "neutral" }, text, begriffe: &["belastung"], quelle: Some("Sportpult") });
    } else if !tage.is_empty() {
        out.push(Aussage {
            thema: "Belastung",
            ton: "neutral",
            text: "Für einen Vergleich der Belastung fehlen noch Einheiten aus mindestens drei der letzten fünf Wochen.".into(),
            begriffe: &["belastung"],
            quelle: None,
        });
    }
    if !tage.is_empty() {
        out.push(Aussage {
            thema: "Erholung",
            ton: if ruhetage < 2 { "achtung" } else { "neutral" },
            text: match ruhetage {
                0 => "In den letzten 14 Tagen gab es keinen Tag ohne Training. Plane bald einen freien Tag ein.".into(),
                1 => "In den letzten 14 Tagen gab es nur einen Tag ohne Training. Plane bald einen weiteren freien Tag ein.".into(),
                n => format!("In den letzten 14 Tagen hattest du {n} Tage ohne Training."),
            },
            begriffe: &[],
            quelle: None,
        });
    }
    json!({"wochen": wochen, "bloecke": bloecke, "sieben_tage": p7.round(), "schnitt_vier_wochen": (p28 / 4.0).round(), "verhaeltnis": verhaeltnis, "stunden_sieben": h7, "stunden_schnitt": h28 / 4.0, "ruhetage_14": ruhetage,
           "geschaetzt_anteil": if h28 > 0.0 { g28 / h28 } else { 0.0 }})
}

/// Tempo auf ebener Strecke bei gleichem Puls, je Monat. Bezug ist ein lockerer
/// Puls: 75 % der maximalen Herzfrequenz, auf 5 gerundet.
fn ausdauer(conn: &Connection, jetzt: DateTime<Utc>, hfmax: Option<f64>, out: &mut Vec<Aussage>) -> Result<Value, Error> {
    let Some(hf) = hfmax else {
        out.push(Aussage {
            thema: "Ausdauer",
            ton: "neutral",
            text: "Für die Ausdauer fehlt deine maximale Herzfrequenz. Trag sie unter „Ich“, „Ziel und Zeit“ ein, oder warte, bis zehn Einheiten mit Puls da sind.".into(),
            begriffe: &["hfmax"],
            quelle: None,
        });
        return Ok(Value::Null);
    };
    let bezug = (hf * 0.75 / 5.0).round() * 5.0;
    // Nur ruhige, laengere Laeufe: dort haengen Puls und Tempo verlaesslich zusammen.
    let laeufe: Vec<(NaiveDate, f64)> = conn
        .prepare(
            "SELECT a.start_time, d.m_je_schlag FROM activity a JOIN activity_source_link l ON l.activity_id = a.id
             JOIN datei_auswertung d ON d.source = l.source AND d.external_id = l.external_id
             WHERE a.sport_type = 'running' AND d.m_je_schlag > 0 AND a.duration_s >= 1200 AND a.avg_heart_rate < ?1 AND a.start_time >= ?2 ORDER BY a.start_time",
        )?
        .query_map(params![hf * 0.87, ts(jetzt - Duration::days(3 * 365))], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(s, e)| Some((ortstag(&s)?, e)))
        .collect();
    let tempo = |je_schlag: f64| 1000.0 / (je_schlag * bezug / 60.0);
    let mut monate: BTreeMap<(i32, u32), Vec<f64>> = BTreeMap::new();
    for (d, e) in &laeufe {
        monate.entry((d.year(), d.month())).or_default().push(*e);
    }
    let reihe: Vec<Value> = monate
        .iter()
        .filter(|(_, w)| w.len() >= 2)
        .map(|((j, m), w)| json!({"monat": format!("{j}-{m:02}"), "s_km": tempo(median(w).unwrap()), "laeufe": w.len()}))
        .collect();
    let heute = jetzt.with_timezone(&Local).date_naive();
    let im = |von: i64, bis: i64| -> Vec<f64> {
        laeufe.iter().filter(|(d, _)| *d > heute - Duration::days(von) && *d <= heute - Duration::days(bis)).map(|x| x.1).collect()
    };
    let (neu, alt) = (im(42, 0), im(126, 42));
    let mut vergleich = Value::Null;
    if let Some((_, tendenz)) = vergleichen(&neu, &alt, AUSDAUER_SCHWELLE) {
        let (n, a) = (median(&neu).unwrap(), median(&alt).unwrap());
        vergleich = json!({"tendenz": tendenz, "neu": tempo(n), "alt": tempo(a)});
        let zahlen = format!("bei Puls {bezug:.0} auf ebener Strecke {} pro km, in den drei Monaten davor {}", mmss(tempo(n)), mmss(tempo(a)));
        let (ton, text) = if tendenz == "steigt" {
            ("gut", format!("Deine Ausdauer beim Laufen wird besser: In den letzten sechs Wochen läufst du {zahlen}."))
        } else if tendenz == "unklar" {
            ("neutral", format!("Deine Ausdauer beim Laufen zeigt noch keine klare Richtung: {zahlen}. Deine Läufe schwanken zurzeit stärker als dieser Unterschied."))
        } else if tendenz == "sinkt" {
            ("neutral", format!("Du läufst bei gleichem Puls zurzeit etwas langsamer: {zahlen}. Das kann an Wärme, Gelände, Müdigkeit oder weniger Training liegen."))
        } else {
            ("neutral", format!("Deine Ausdauer beim Laufen ist stabil: {zahlen}."))
        };
        out.push(Aussage { thema: "Ausdauer", ton, text, begriffe: &["tempo_bei_puls", "ebenes_tempo"], quelle: Some("Minetti 2002") });
    } else {
        out.push(Aussage {
            thema: "Ausdauer",
            ton: "neutral",
            text: format!(
                "Für einen Vergleich der Ausdauer braucht es je vier ruhige Läufe mit Puls aus den letzten sechs Wochen (bisher {}) und den drei Monaten davor (bisher {}).",
                neu.len(),
                alt.len()
            ),
            begriffe: &["tempo_bei_puls"],
            quelle: None,
        });
    }
    let punkte: Vec<Value> = laeufe.iter().filter(|(d, _)| *d > heute - Duration::days(126)).map(|(d, e)| json!([d, tempo(*e)])).collect();
    Ok(json!({"puls": bezug, "monate": reihe, "punkte": punkte, "vergleich": vergleich, "laeufe_neu": neu.len(), "laeufe_alt": alt.len()}))
}

/// Ruhiges Rudern mit Puls: Watt je Herzschlag. Nur Einheiten ohne Pausen und mit
/// aehnlichem Puls, sonst vergliche man lockeres mit hartem Rudern.
struct Rudern {
    neu: Vec<f64>,
    alt: Vec<f64>,
    puls: f64,
    /// Rudereinheiten im ganzen Zeitraum, auch die nicht vergleichbaren.
    alle: usize,
}

fn rudern(conn: &Connection, jetzt: DateTime<Utc>, hfmax: Option<f64>) -> Result<Rudern, Error> {
    let heute = jetzt.with_timezone(&Local).date_naive();
    type Zeile = (String, f64, Option<f64>, Option<f64>, bool);
    let zeilen: Vec<Zeile> = conn
        .prepare(
            "SELECT a.start_time, a.duration_s, a.avg_heart_rate, e.avg_power_w,
                    EXISTS (SELECT 1 FROM activity_source_link l JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
                             WHERE l.activity_id = a.id AND l.source = 'concept2' AND json_valid(p.payload) AND json_extract(p.payload, '$.rest_time') > 0)
               FROM activity a LEFT JOIN erg_detail e ON e.activity_id = a.id
              WHERE a.sport_type = 'rowing' AND a.fraglich = 0 AND a.start_time >= ?1 AND a.start_time < ?2",
        )?
        .query_map([ts(jetzt - Duration::days(126)), ts(jetzt + Duration::days(1))], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let ruhig: Vec<(NaiveDate, f64, f64)> = zeilen
        .iter()
        .filter(|z| !z.4 && z.1 >= 900.0)
        .filter_map(|z| Some((ortstag(&z.0)?, z.2?, z.3.filter(|w| *w > 0.0)?)))
        .filter(|z| hfmax.is_some_and(|m| z.1 > 0.5 * m && z.1 < 0.87 * m))
        .collect();
    let neu = |d: NaiveDate| d > heute - Duration::days(42);
    let puls = median(&ruhig.iter().filter(|z| neu(z.0)).map(|z| z.1).collect::<Vec<_>>()).unwrap_or_default();
    let teil = |jung: bool| ruhig.iter().filter(|z| neu(z.0) == jung && (z.1 / puls - 1.0).abs() <= 0.06).map(|z| z.2 / z.1).collect();
    Ok(Rudern { neu: teil(true), alt: teil(false), puls, alle: zeilen.len() })
}

fn training(tage: &[Tag], heute: NaiveDate, b: &Value) -> Training {
    let v = b["verhaeltnis"].as_f64();
    let (h7, h28) = (b["stunden_sieben"].as_f64().unwrap_or_default() * 3600.0, b["stunden_schnitt"].as_f64().unwrap_or_default() * 3600.0);
    let genau = if v.is_some() {
        format!("In den letzten sieben Tagen hast du {} trainiert, in den vier Wochen davor im Schnitt {} pro Woche. Verglichen werden Dauer und Anstrengung zusammen.", dauer(h7), dauer(h28))
    } else {
        "Für den Vergleich braucht es Einheiten aus mindestens drei der letzten fünf Wochen.".into()
    };
    Training { verhaeltnis: v, letzte_vor_tagen: tage.iter().map(|t| (heute - t.datum).num_days()).min(), genau }
}

/// Nur Sportarten, die in den letzten 18 Wochen vorkommen.
fn leistungen(conn: &Connection, jetzt: DateTime<Utc>, ausdauer: &Value, kraft: &Value, hfmax: Option<f64>) -> Result<Vec<Leistung>, Error> {
    let mut out = Vec::new();
    let fehlt = |was: &str, neu: usize, alt: usize, n: usize| {
        format!("{was} braucht es je {n} aus den letzten sechs Wochen (bisher {}) und aus den drei Monaten davor (bisher {}).", neu.min(n), alt.min(n))
    };
    let gelaufen: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM activity WHERE sport_type = 'running' AND start_time >= ?1)", [ts(jetzt - Duration::days(126))], |r| r.get(0))?;
    if gelaufen {
        let v = &ausdauer["vergleich"];
        let richtung = ["steigt", "sinkt", "stabil", "unklar"].into_iter().find(|t| v["tendenz"] == *t);
        let genau = match (richtung, ausdauer["puls"].as_f64()) {
            (Some(_), Some(p)) => format!(
                "Laufen: Bei Puls {p:.0} auf ebener Strecke läufst du {} pro km, in den drei Monaten davor {}.",
                mmss(v["neu"].as_f64().unwrap_or_default()),
                mmss(v["alt"].as_f64().unwrap_or_default())
            ),
            (None, Some(_)) => {
                let n = |k: &str| ausdauer[k].as_u64().unwrap_or_default() as usize;
                fehlt("Laufen: Ruhige Läufe mit Puls zählen, davon", n("laeufe_neu"), n("laeufe_alt"), VERGLEICH_MIN)
            }
            _ => "Laufen: Dafür fehlt deine maximale Herzfrequenz. Trag sie unter „Ich“, „Ziel und Zeit“ ein.".into(),
        };
        out.push(Leistung { sport: "Laufen", richtung, genau });
    }
    let r = rudern(conn, jetzt, hfmax)?;
    if r.alle > 0 {
        let richtung = vergleichen(&r.neu, &r.alt, RUDERN_SCHWELLE).map(|x| x.1);
        let genau = match richtung {
            Some(_) => format!(
                "Rudern: Bei Puls {:.0} leistest du {} Watt, in den drei Monaten davor {}.",
                r.puls,
                de(median(&r.neu).unwrap_or_default() * r.puls, 0),
                de(median(&r.alt).unwrap_or_default() * r.puls, 0)
            ),
            None => fehlt("Rudern: Ruhige Einheiten ab 15 Minuten mit ähnlichem Puls und ohne Pausen zählen, davon", r.neu.len(), r.alt.len(), VERGLEICH_MIN),
        };
        out.push(Leistung { sport: "Rudern", richtung, genau });
    }
    if kraft["mit_gewicht"] == true {
        // Die mittlere Uebung, damit ein einzelner guter Satz nicht alles bestimmt.
        let mut alle: Vec<(f64, &Value)> = kraft["uebungen"].as_array().into_iter().flatten().filter_map(|u| Some((u["veraenderung"].as_f64()?, u))).collect();
        alle.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mitte = median(&alle.iter().map(|x| x.0).collect::<Vec<_>>());
        let richtung = mitte.map(|m| if m >= 0.025 { "steigt" } else if m <= -0.05 { "sinkt" } else { "stabil" });
        let genau = match mitte {
            Some(m) => {
                let wie = match (m * 100.0).round() {
                    p if p >= 1.0 => format!("um {} % höher als", de(p, 0)),
                    p if p <= -1.0 => format!("um {} % niedriger als", de(-p, 0)),
                    _ => "so hoch wie".into(),
                };
                let n = alle.len();
                format!("Kraft: Die geschätzte Maximalkraft ist {wie} in den drei Monaten davor, {}.", if n == 1 { "gemessen an einer Übung".into() } else { format!("als mittlerer Wert von {n} Übungen") })
            }
            None => {
                let n = |k: &str| kraft[k].as_u64().unwrap_or_default() as usize;
                fehlt("Kraft: Tage mit derselben Übung und Gewicht zählen, davon", n("tage_neu"), n("tage_alt"), 2)
            }
        };
        out.push(Leistung { sport: "Kraft", richtung, genau });
    }
    Ok(out)
}

fn verteilung(tage: &[Tag], heute: NaiveDate, einteilung: Option<&Einteilung>, out: &mut Vec<Aussage>) -> Value {
    let ab = heute - Duration::days(28);
    let letzte: Vec<&Tag> = tage.iter().filter(|t| t.datum > ab).collect();
    let mut sport: BTreeMap<&str, (f64, u32)> = BTreeMap::new();
    let mut z = [0.0; 5];
    let (mut ausdauer_h, mut locker_s) = (0.0, 0.0);
    for t in &letzte {
        let e = sport.entry(&t.sport).or_default();
        e.0 += t.stunden;
        e.1 += 1;
        // Bei Kraft und Yoga sagt der Puls nichts ueber die Verteilung.
        if ["running", "cycling", "rowing"].contains(&t.sport.as_str()) {
            ausdauer_h += t.stunden;
            locker_s += t.locker_s;
            if let Some(tz) = t.zonen {
                z.iter_mut().zip(tz).for_each(|(a, b)| *a += b);
            }
        }
    }
    let gemessen: f64 = z.iter().sum();
    // Mindestens drei Stunden und der groessere Teil des Ausdauertrainings
    let noetig = (0.6 * ausdauer_h * 3600.0).max(3.0 * 3600.0);
    let genug = gemessen >= noetig;
    if genug {
        let locker = locker_s / gemessen;
        let anteil = de(locker * 100.0, 0);
        let (ton, text) = if locker < 1.0 - HART_ANTEIL_MAX {
            (
                "achtung",
                format!("Von deinem Lauf-, Rad- und Rudertraining der letzten vier Wochen waren {anteil} % locker. Üblich sind 70 bis 90 %. Nimm dir für die meisten Einheiten vor, so ruhig zu bleiben, dass du dich unterhalten kannst."),
            )
        } else if locker <= 0.9 {
            ("gut", format!("Die Mischung stimmt: {anteil} % deines Ausdauertrainings der letzten vier Wochen waren locker, üblich sind 70 bis 90 %."))
        } else {
            ("neutral", format!("Fast alles war locker: {anteil} % deines Ausdauertrainings der letzten vier Wochen. Üblich sind 70 bis 90 %, eine zügige Einheit pro Woche hat also Platz."))
        };
        out.push(Aussage { thema: "Locker und hart", ton, text, begriffe: &["pulszonen", "locker"], quelle: Some("Stöggl 2015") });
    } else if ausdauer_h > 0.0 {
        out.push(Aussage {
            thema: "Locker und hart",
            ton: "neutral",
            text: "Wie sich lockeres und hartes Training verteilen, zeigt Sportpult ab drei Stunden Ausdauertraining mit Pulsverlauf in vier Wochen.".into(),
            begriffe: &["pulszonen"],
            quelle: None,
        });
    }
    json!({"zonen": genug.then_some(z), "gemessen_s": gemessen, "noetig_s": noetig, "ausdauer_s": ausdauer_h * 3600.0, "locker": genug.then(|| locker_s / gemessen), "namen": einteilung.map(Einteilung::namen), "aus_garmin": einteilung.is_some_and(Einteilung::aus_garmin),
           "sport": sport.iter().map(|(s, (h, n))| json!({"sport": s, "stunden": h, "anzahl": n})).collect::<Vec<_>>()})
}

fn kraft(conn: &Connection, jetzt: DateTime<Utc>, out: &mut Vec<Aussage>) -> Result<Value, Error> {
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, a.id, a.start_time, s.reps, s.weight_kg FROM strength_set s JOIN exercise e ON e.id = s.exercise_id
         JOIN activity a ON a.id = s.activity_id WHERE s.fraglich = 0 AND a.start_time >= ?1 AND a.start_time < ?2 ORDER BY e.canonical_name, a.start_time, a.id",
    )?;
    type Zeile = (String, i64, String, Option<i64>, Option<f64>);
    let zeilen: Vec<Zeile> = stmt
        .query_map([ts(jetzt - Duration::days(365)), ts(jetzt + Duration::days(1))], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let heute = jetzt.with_timezone(&Local).date_naive();
    struct Uebung {
        name: String,
        reihe: Vec<(NaiveDate, f64, f64, i64)>,
    }
    let mut uebungen: Vec<Uebung> = Vec::new();
    for (grenze, tag) in zeilen.chunk_by(|a, b| a.0 == b.0).flat_map(|u| {
        let grenze = wdh_grenze(u.iter().map(|z| (z.4, z.3)));
        u.chunk_by(|a, b| a.1 == b.1).map(move |t| (grenze, t))
    }) {
        let Some((b, d)) = bester_satz(tag.iter().map(|z| (z.4, z.3)), grenze).zip(ortstag(&tag[0].2)) else { continue };
        let punkt = (d, b.0, b.1, b.2);
        match uebungen.last_mut().filter(|u| u.name == tag[0].0) {
            Some(u) => u.reihe.push(punkt),
            None => uebungen.push(Uebung { name: tag[0].0.clone(), reihe: vec![punkt] }),
        }
    }
    // Die Uebung, die einem Vergleich am naechsten ist: Tage in beiden Zeitraeumen
    let mut tage_mit = (0, 0);
    let (mut staerker, mut schwaecher, mut liste) = (Vec::new(), Vec::new(), Vec::new());
    for u in &uebungen {
        let beste = |von: i64, bis: i64| {
            let w: Vec<f64> = u.reihe.iter().filter(|r| r.0 > heute - Duration::days(von) && r.0 <= heute - Duration::days(bis)).map(|r| r.1).collect();
            (w.len(), w.iter().copied().fold(0.0, f64::max))
        };
        let ((n_neu, neu), (n_alt, alt)) = (beste(42, 0), beste(126, 42));
        if n_neu.min(2) + n_alt.min(2) > tage_mit.0 + tage_mit.1 {
            tage_mit = (n_neu.min(2), n_alt.min(2));
        }
        let trend = (n_neu >= 2 && n_alt >= 2).then(|| neu / alt - 1.0);
        match trend {
            Some(t) if t >= 0.025 => staerker.push(format!("{} (+{} %)", u.name, de(t * 100.0, 0))),
            Some(t) if t <= -0.05 => schwaecher.push(u.name.clone()),
            _ => {}
        }
        if u.reihe.len() >= 2 {
            liste.push(json!({
                "name": u.name, "anzahl": u.reihe.len(), "veraenderung": trend, "neu": trend.map(|_| neu), "alt": trend.map(|_| alt), "zuletzt": u.reihe.last().map(|r| r.0),
                "reihe": u.reihe.iter().map(|r| json!({"datum": r.0, "kraft_kg": r.1, "kg": r.2, "wdh": r.3})).collect::<Vec<_>>(),
            }));
        }
    }
    liste.sort_by_key(|u| std::cmp::Reverse(u["anzahl"].as_u64()));
    let tendenz = match (staerker.is_empty(), schwaecher.is_empty()) {
        (false, true) => Some("steigt"),
        (true, false) => Some("sinkt"),
        (false, false) => Some("gemischt"),
        _ => liste.iter().any(|u| !u["veraenderung"].is_null()).then_some("stabil"),
    };
    if !staerker.is_empty() {
        out.push(Aussage {
            thema: "Kraft",
            ton: "gut",
            text: format!("Stärker als in den drei Monaten davor bist du bei: {}. Verglichen wird die geschätzte Maximalkraft der letzten sechs Wochen.", und(&staerker)),
            begriffe: &["maximalkraft"],
            quelle: Some("LeSuer 1997"),
        });
    }
    if !schwaecher.is_empty() {
        out.push(Aussage {
            thema: "Kraft",
            ton: "neutral",
            text: format!("Leichter unterwegs als in den drei Monaten davor bist du bei: {}. Wenn das nicht geplant ist, steigere dort als Nächstes wieder langsam.", und(&schwaecher)),
            begriffe: &["maximalkraft"],
            quelle: None,
        });
    }
    if staerker.is_empty() && schwaecher.is_empty() && !uebungen.is_empty() {
        let text = if liste.iter().any(|u| !u["veraenderung"].is_null()) {
            "Deine Kraft ist stabil: Keine Übung hat sich gegenüber den drei Monaten davor deutlich verändert.".to_string()
        } else {
            "Für die Kraftentwicklung braucht es dieselbe Übung mit Gewicht an je zwei Tagen in den letzten sechs Wochen und in den drei Monaten davor.".to_string()
        };
        out.push(Aussage { thema: "Kraft", ton: "neutral", text, begriffe: &["maximalkraft"], quelle: None });
    }
    let gruppen: Vec<Value> = saetze_je_gruppe(conn, &ts(jetzt - Duration::days(28)), &ts(jetzt + Duration::days(1)))?
        .iter()
        .map(|(g, n)| json!({"gruppe": g, "saetze_pro_woche": *n as f64 / 4.0}))
        .collect();
    Ok(json!({"uebungen": liste, "gruppen": gruppen, "tendenz": tendenz, "tage_neu": tage_mit.0, "tage_alt": tage_mit.1, "mit_gewicht": !uebungen.is_empty()}))
}

fn ziel(conn: &Connection, jetzt: DateTime<Utc>, out: &mut Vec<Aussage>) -> Result<Value, Error> {
    let Some(z) = ziele::load(conn, jetzt).saison else {
        out.push(Aussage {
            thema: "Ziel",
            ton: "neutral",
            text: "Du hast noch kein Ziel mit Termin eingetragen. Mit einem Ziel zeigt Sportpult hier, wo du auf dem Weg dorthin stehst.".into(),
            begriffe: &[],
            quelle: None,
        });
        return Ok(Value::Null);
    };
    let wochen = z.wochen_bis(jetzt);
    let titel = z.title.trim().trim_end_matches('.');
    let frist = format!("Bis zu deinem Ziel „{titel}“ {}.", if wochen == 1 { "ist es noch eine Woche".into() } else { format!("sind es noch {wochen} Wochen") });
    let tage = (z.target_date - jetzt.with_timezone(&Local).date_naive()).num_days();
    let grund = json!({"tage": tage, "id": z.id, "titel": z.title, "datum": z.target_date, "wochen": wochen, "distanz_m": z.distance_m, "zielzeit_s": z.target_time_s});
    let Some(distanz) = z.distance_m.filter(|_| z.ist_sportart("running")) else { return Ok(json!({"ziel": grund})) };
    let p = prognose::berechnen(conn, distanz, jetzt)?;
    // Ein Punkt je Monat, jeder nur aus den Laeufen der 16 Wochen davor
    let mut verlauf = Vec::new();
    for i in (0..12).rev() {
        let t = jetzt - Duration::days(30 * i);
        if let Some(p) = prognose::berechnen(conn, distanz, t)? {
            verlauf.push(json!({"datum": t.date_naive(), "zeit_s": p.realistisch_s.map_or(p.rechnerisch_s, |r| r.0)}));
        }
    }
    match &p {
        None => out.push(Aussage {
            thema: "Ziel",
            ton: "neutral",
            text: format!("{frist} Für eine Prognose fehlt ein Lauf über mindestens 5 km aus den letzten 16 Wochen."),
            begriffe: &["prognose"],
            quelle: None,
        }),
        Some(p) => {
            let alter = ortstag(&p.basis_start).map(|d| vor((jetzt.with_timezone(&Local).date_naive() - d).num_days())).unwrap_or_default();
            let satz = |rest: &str| {
                let (dein, verb) = if p.basis_name.ends_with("km") { ("Deine", "ergeben") } else { ("Dein", "ergibt") };
                format!("{dein} {} in {} ({alter}) {verb} rechnerisch {rest}", p.basis_name, zeit(p.basis_s))
            };
            let mut text = format!("{frist} ");
            text += &match p.realistisch_s {
                Some((von, bis)) => satz(&format!(
                    "{} für {}. Bei Freizeitläufern ist diese Rechnung für einen Marathon oft 10 bis 20 Minuten zu schnell, realistisch sind zurzeit eher {} bis {}.",
                    zeit(p.rechnerisch_s), km(distanz), zeit(von), zeit(bis)
                )),
                None => satz(&format!("{} für {}.", zeit(p.rechnerisch_s), km(distanz))),
            };
            let mut ton = "neutral";
            if let Some(ziel) = z.target_time_s {
                let (von, bis) = p.realistisch_s.unwrap_or((p.rechnerisch_s, p.rechnerisch_s));
                if ziel >= bis {
                    ton = "gut";
                    text += &format!(" Damit liegt deine Zielzeit von {} im Rahmen deiner jetzigen Form.", zeit(ziel));
                } else if ziel >= von {
                    text += &format!(" Deine Zielzeit von {} liegt innerhalb dieser Spanne.", zeit(ziel));
                } else {
                    text += &format!(" Bis zu deiner Zielzeit von {} fehlen also noch rund {}.", zeit(ziel), dauer(von - ziel));
                }
            }
            out.push(Aussage { thema: "Ziel", ton, text, begriffe: &["prognose"], quelle: Some("Vickers 2016") });
        }
    }
    Ok(json!({"ziel": grund, "prognose": p, "verlauf": verlauf}))
}

/// Summen je Monat (letzte 24) und je Jahr, nach Sportart.
fn entwicklung(conn: &Connection, heute: NaiveDate) -> Result<Value, Error> {
    let mut stmt = conn.prepare("SELECT start_time, sport_type, zeit_s, COALESCE(distance_m, 0), COALESCE(elevation_gain_m, 0) FROM einheit")?;
    #[derive(Default, Clone, Serialize)]
    struct Summe {
        anzahl: u32,
        stunden: f64,
        km: f64,
        hoehenmeter: f64,
    }
    let mut je: BTreeMap<String, BTreeMap<String, Summe>> = BTreeMap::new();
    let ab = heute.year() * 12 + heute.month0() as i32 - 23;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let start: String = r.get(0)?;
        let Some(d) = ortstag(&start) else { continue };
        let sport: String = r.get(1)?;
        let (s, m, h): (f64, f64, f64) = (r.get(2)?, r.get(3)?, r.get(4)?);
        let mut keys = vec![format!("{}", d.year())];
        if d.year() * 12 + d.month0() as i32 >= ab {
            keys.push(format!("{}-{:02}", d.year(), d.month()));
        }
        for k in keys {
            let e = je.entry(k).or_default().entry(sport.clone()).or_default();
            e.anzahl += 1;
            e.stunden += s / 3600.0;
            e.km += m / 1000.0;
            e.hoehenmeter += h;
        }
    }
    let monate: Vec<Value> = (0..24)
        .map(|i| {
            let n = ab + i;
            let k = format!("{}-{:02}", n.div_euclid(12), n.rem_euclid(12) + 1);
            json!({"zeit": k, "sport": je.get(&k)})
        })
        .collect();
    let jahre: Vec<Value> = je.iter().filter(|(k, _)| k.len() == 4).map(|(k, s)| json!({"zeit": k, "sport": s})).collect();
    // Gleicher Abschnitt des Vorjahrs, damit ein laufendes Jahr vergleichbar ist
    let km_bis = |jahr: i32| -> Result<f64, Error> {
        conn.query_row(
            "SELECT COALESCE(SUM(distance_m), 0) / 1000.0 FROM activity WHERE sport_type = 'running' AND start_time >= ?1 AND start_time < ?2",
            [format!("{jahr}-01-01"), format!("{jahr}-{}~", heute.format("%m-%d"))],
            |r| r.get(0),
        )
    };
    let (jetzt, vorher) = (km_bis(heute.year())?, km_bis(heute.year() - 1)?);
    let satz = (vorher > 20.0 && jetzt > 0.0)
        .then(|| format!("In diesem Jahr bist du bisher {} km gelaufen, im letzten Jahr waren es bis zum selben Tag {} km.", kurz(jetzt.round()), kurz(vorher.round())));
    Ok(json!({"monate": monate, "jahre": jahre, "satz": satz}))
}
