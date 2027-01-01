//! Bereich "Gesundheit": Tagesform, Schlaf und Vitalwerte im Vergleich zum
//! eigenen Normalbereich. Regeln und Quellen: docs/sportwissen.md.
//! Keine Diagnosen; ohne genug eigene Werte gibt es keine Zahl.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sportpult_core::rusqlite::{Connection, Error};

use crate::text::{dauer, de};
use crate::zustand::{self, Aussage};
use crate::zonen;

/// Der eigene Normalbereich: so viele Tage zurueck, mindestens so viele Messwerte.
const NORMAL_TAGE: i64 = 60;
const NORMAL_MIN: usize = 14;
/// Empfohlener Schlaf fuer Erwachsene (Watson 2015).
const SCHLAF_H: f64 = 7.0;
/// Ein, zwei Schlaege Unterschied sind noch keine Aussage.
const PULS_STREUUNG: f64 = 2.0;
/// Grenzen der Tagesform, eigene Festlegung.
const HART_AB: f64 = 70.0;
const LOCKER_AB: f64 = 45.0;

type Reihe = BTreeMap<NaiveDate, f64>;

struct Werte(BTreeMap<String, Reihe>);

impl Werte {
    fn laden(conn: &Connection, ab: NaiveDate) -> Result<Self, Error> {
        let mut out: BTreeMap<String, Reihe> = BTreeMap::new();
        let mut stmt = conn.prepare("SELECT wert, datum, zahl FROM gesundheit_tag WHERE datum >= ?1")?;
        for z in stmt.query_map([ab.to_string()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))? {
            let (wert, datum, zahl) = z?;
            if let Ok(d) = datum.parse() {
                out.entry(wert).or_default().insert(d, zahl);
            }
        }
        Ok(Self(out))
    }

    fn am(&self, wert: &str, d: NaiveDate) -> Option<f64> {
        self.0.get(wert)?.get(&d).copied()
    }

    /// Werte der `n` Tage bis einschliesslich `bis`.
    fn fenster(&self, wert: &str, bis: NaiveDate, n: i64) -> Vec<f64> {
        self.0.get(wert).map(|r| r.range(bis - Duration::days(n - 1)..=bis).map(|x| *x.1).collect()).unwrap_or_default()
    }

    /// Mittel und Streuung der Tage vor `d`.
    fn normal(&self, wert: &str, d: NaiveDate, f: fn(f64) -> f64) -> Option<(f64, f64)> {
        let w: Vec<f64> = self.fenster(wert, d - Duration::days(1), NORMAL_TAGE).into_iter().map(f).collect();
        (w.len() >= NORMAL_MIN).then(|| {
            let m = mittel(&w);
            (m, (w.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (w.len() - 1) as f64).sqrt())
        })
    }
}

fn mittel(w: &[f64]) -> f64 {
    w.iter().sum::<f64>() / w.len() as f64
}

/// Ein Teil der Tagesform mit allem, was die Oberflaeche offen zeigt.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Teil {
    pub name: &'static str,
    /// 0 bis 100
    pub punkte: f64,
    /// Anteil am Ergebnis in Prozent, nach Verteilung fehlender Teile.
    pub anteil: f64,
    pub wert: String,
    pub vergleich: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Tagesform {
    pub datum: NaiveDate,
    pub zahl: f64,
    /// "hart", "locker" oder "pause"
    pub stufe: &'static str,
    pub satz: String,
    pub teile: Vec<Teil>,
}

/// Normal ergibt 75. Schlechter als sonst zieht staerker als besser hebt, denn
/// ungewoehnlich gute Werte bedeuten nicht immer bessere Erholung (Buchheit 2014).
fn punkte_abstand(z: f64) -> f64 {
    (75.0 + z * if z < 0.0 { 22.0 } else { 12.0 }).clamp(0.0, 100.0)
}

/// Lineare Zwischenwerte auf einer Stuetzstellenliste (x aufsteigend).
fn kurve(x: f64, stuetzen: &[(f64, f64)]) -> f64 {
    let (erste, letzte) = (stuetzen[0], stuetzen[stuetzen.len() - 1]);
    if x <= erste.0 {
        return erste.1;
    }
    stuetzen.windows(2).find(|p| x <= p[1].0).map_or(letzte.1, |p| p[0].1 + (p[1].1 - p[0].1) * (x - p[0].0) / (p[1].0 - p[0].0))
}

fn lage(z: f64, hoch: &'static str, tief: &'static str) -> String {
    match z {
        z if z >= 1.0 => format!("deutlich {hoch} als sonst"),
        z if z >= 0.5 => format!("etwas {hoch} als sonst"),
        z if z <= -1.0 => format!("deutlich {tief} als sonst"),
        z if z <= -0.5 => format!("etwas {tief} als sonst"),
        _ => "wie sonst".into(),
    }
}

/// Belastungspunkte je Tag.
type Last = BTreeMap<NaiveDate, f64>;

fn tagesform(w: &Werte, last: &Last, d: NaiveDate) -> Option<Tagesform> {
    let mut teile: Vec<(f64, Teil)> = Vec::new();
    let mut teil = |gewicht: f64, name, punkte: f64, wert, vergleich| teile.push((gewicht, Teil { name, punkte: punkte.round(), anteil: 0.0, wert, vergleich }));
    let mut messung = false;
    if let Some((h, (m, s))) = w.am("hrv", d).zip(w.normal("hrv", d, f64::ln)) {
        let z = (h.ln() - m) / s.max(0.05);
        teil(35.0, "Herzratenvariabilität", punkte_abstand(z), format!("{} ms", de(h, 0)), format!("{}, sonst um {} ms", lage(z, "höher", "niedriger"), de(m.exp(), 0)));
        messung = true;
    }
    if let Some((p, (m, s))) = w.am("ruhepuls", d).zip(w.normal("ruhepuls", d, |x| x)) {
        let z = (p - m) / s.max(PULS_STREUUNG);
        teil(20.0, "Ruhepuls", punkte_abstand(-z), format!("{} Schläge", de(p, 0)), format!("{}, sonst um {}", lage(z, "höher", "niedriger"), de(m, 0)));
        messung = true;
    }
    // Ohne Messung der letzten Nacht waere die Zahl geraten.
    if !messung {
        return None;
    }
    if let Some(h) = w.am("schlaf_h", d) {
        let p = kurve(h, &[(3.5, 0.0), (5.0, 30.0), (6.0, 55.0), (SCHLAF_H, 80.0), (8.0, 100.0)]);
        let v = if h >= SCHLAF_H { "mindestens sieben Stunden, wie empfohlen".into() } else { format!("{} unter den empfohlenen sieben", dauer((SCHLAF_H - h) * 3600.0)) };
        teil(25.0, "Schlaf", p, dauer(h * 3600.0), v);
    }
    let summe = |von: i64, bis: i64| -> f64 { last.range(d - Duration::days(von)..=d - Duration::days(bis)).map(|x| x.1).sum() };
    let (drei, sonst) = (summe(3, 1), summe(31, 4) / 28.0 * 3.0);
    let aktive_wochen = (0..4).filter(|i| summe(4 + 7 * i + 6, 4 + 7 * i) > 0.0).count();
    if aktive_wochen >= 3 {
        let r = drei / sonst;
        let v = match r {
            r if r > 1.5 => "deutlich mehr als sonst",
            r if r > 1.15 => "etwas mehr als sonst",
            r if r < 0.5 => "deutlich weniger als sonst",
            r if r < 0.85 => "etwas weniger als sonst",
            _ => "wie sonst",
        };
        teil(20.0, "Training der letzten drei Tage", kurve(r, &[(0.4, 100.0), (1.0, 75.0), (2.0, 40.0), (3.0, 10.0)]), format!("{} Punkte", de(drei, 0)), v.into());
    }
    let gewichte: f64 = teile.iter().map(|t| t.0).sum();
    let zahl = (teile.iter().map(|(g, t)| g * t.punkte).sum::<f64>() / gewichte).round();
    let teile: Vec<Teil> = teile.into_iter().map(|(g, t)| Teil { anteil: (g / gewichte * 100.0).round(), ..t }).collect();
    let bremse = teile.iter().filter(|t| t.punkte < 55.0).min_by(|a, b| a.punkte.total_cmp(&b.punkte)).map(|t| match t.name {
        "Herzratenvariabilität" => "Deine Herzratenvariabilität ist niedriger als sonst.",
        "Ruhepuls" => "Dein Ruhepuls ist höher als sonst.",
        "Schlaf" => "Du hast wenig geschlafen.",
        _ => "Die letzten Tage waren anstrengend.",
    });
    let (stufe, rat) = match zahl {
        z if z >= HART_AB => ("hart", "Du wirkst gut erholt, heute passt auch eine harte Einheit."),
        z if z >= LOCKER_AB => ("locker", "Trainiere heute eher locker."),
        _ => ("pause", "Gönn dir heute eine Pause oder nur ruhige Bewegung."),
    };
    let satz = bremse.map_or(rat.to_string(), |b| format!("{b} {rat}"));
    Some(Tagesform { datum: d, zahl, stufe, satz, teile })
}

fn last_je_tag(conn: &Connection, jetzt: DateTime<Utc>, tage: i64) -> Result<Last, Error> {
    let einteilung = zonen::einteilung(conn, jetzt)?;
    let mut out = Last::new();
    for t in zustand::tage(conn, jetzt, tage, einteilung.as_ref())? {
        *out.entry(t.datum).or_default() += t.last.punkte;
    }
    Ok(out)
}

/// Tagesform von heute, fuer Uebersicht und Analyse.
pub fn heute(conn: &Connection, jetzt: DateTime<Utc>) -> Result<Option<Tagesform>, Error> {
    let d = jetzt.with_timezone(&Local).date_naive();
    let w = Werte::laden(conn, d - Duration::days(NORMAL_TAGE))?;
    if w.am("hrv", d).or(w.am("ruhepuls", d)).is_none() {
        return Ok(None);
    }
    Ok(tagesform(&w, &last_je_tag(conn, jetzt, 33)?, d))
}

/// Die ganze Seite. `tage`: Zeitraum der Verlaeufe, None fuer alles.
pub fn ansicht(conn: &Connection, jetzt: DateTime<Utc>, tage: Option<i64>) -> Result<Value, Error> {
    let heute = jetzt.with_timezone(&Local).date_naive();
    let w = Werte::laden(conn, tage.map_or(NaiveDate::default(), |t| heute - Duration::days(t.max(30) + NORMAL_TAGE)))?;
    let last = last_je_tag(conn, jetzt, 90)?;
    let verlauf: Vec<Tagesform> = (0..28).rev().filter_map(|i| tagesform(&w, &last, heute - Duration::days(i))).collect();
    let nacht = w.0.get("schlaf_h").and_then(|r| r.last_key_value()).map(|x| *x.0).filter(|d| heute - *d < Duration::days(3));
    let naechte: Vec<Value> = (0..14)
        .rev()
        .map(|i| heute - Duration::days(i))
        .map(|d| json!({"datum": d, "tief": w.am("schlaf_tief_h", d), "leicht": w.am("schlaf_leicht_h", d), "rem": w.am("schlaf_rem_h", d), "wach": w.am("schlaf_wach_h", d), "gesamt": w.am("schlaf_h", d)}))
        .collect();
    let mut kurven = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT datum, punkte FROM gesundheit_verlauf WHERE art = ?1 AND datum >= ?2 ORDER BY datum DESC LIMIT 1")?;
    for art in ["stress", "akku", "schlafphasen"] {
        let mut rows = stmt.query([art.to_string(), (heute - Duration::days(2)).to_string()])?;
        if let Some(r) = rows.next()? {
            let (datum, punkte): (String, String) = (r.get(0)?, r.get(1)?);
            kurven.insert(art, json!({"datum": datum, "punkte": serde_json::from_str::<Value>(&punkte).unwrap_or_default()}));
        }
    }
    let ab = tage.map(|t| heute - Duration::days(t - 1));
    let schritt = match tage {
        Some(t) if t <= 90 => Schritt::Tag,
        Some(_) => Schritt::Woche,
        None => Schritt::Monat,
    };
    let reihen: BTreeMap<&String, Vec<(NaiveDate, f64)>> = w.0.iter().map(|(k, r)| (k, verdichten(r, ab, schritt))).filter(|r| !r.1.is_empty()).collect();
    let letzte: BTreeMap<&String, Value> = w.0.iter().filter_map(|(k, r)| r.last_key_value().map(|(d, z)| (k, json!({"datum": d, "zahl": z})))).collect();
    let normal: BTreeMap<&str, (f64, f64)> = ["hrv", "ruhepuls"]
        .into_iter()
        .filter_map(|k| {
            let ln = k == "hrv";
            let (m, s) = w.normal(k, heute + Duration::days(1), if ln { f64::ln } else { |x| x })?;
            Some((k, if ln { ((m - s).exp(), (m + s).exp()) } else { (m - s, m + s) }))
        })
        .collect();
    Ok(json!({
        "heute": heute, "tagesform": verlauf.last().filter(|t| t.datum == heute), "tagesform_verlauf": verlauf,
        "nacht": nacht.map(|d| json!({"datum": d, "von": w.am("schlaf_von", d), "bis": w.am("schlaf_bis", d), "gesamt": w.am("schlaf_h", d), "wert": w.am("schlafwert", d)})),
        "naechte": naechte, "kurven": kurven, "aussagen": aussagen(&w, heute), "normal": normal,
        "reihen": reihen, "letzte": letzte, "raster": schritt.name(),
    }))
}

#[derive(Clone, Copy)]
enum Schritt {
    Tag,
    Woche,
    Monat,
}

impl Schritt {
    fn name(self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::Woche => "woche",
            Self::Monat => "monat",
        }
    }
}

/// Mittelwert je Tag, Woche (Montag) oder Monat (Erster).
fn verdichten(r: &Reihe, ab: Option<NaiveDate>, s: Schritt) -> Vec<(NaiveDate, f64)> {
    let mut out: BTreeMap<NaiveDate, Vec<f64>> = BTreeMap::new();
    for (d, z) in r.range(ab.unwrap_or(NaiveDate::MIN)..) {
        let k = match s {
            Schritt::Tag => *d,
            Schritt::Woche => *d - Duration::days(d.weekday().num_days_from_monday() as i64),
            Schritt::Monat => d.with_day(1).unwrap_or(*d),
        };
        out.entry(k).or_default().push(*z);
    }
    out.into_iter().map(|(d, z)| (d, mittel(&z))).collect()
}

/// Erholung der letzten Woche fuer den Trainingszustand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Erholung {
    /// Es gibt genug Werte fuer eine Aussage.
    pub gemessen: bool,
    /// Zeichen schlechter Erholung, in Worten.
    pub zeichen: Vec<&'static str>,
    pub genau: Vec<String>,
}

/// Unter sechs Stunden im Wochenmittel gilt als Zeichen (eigene Festlegung).
/// Empfohlen sind sieben, aber viele schlafen dauerhaft etwas weniger.
const WENIG_SCHLAF_H: f64 = 6.0;

/// Wochenmittel gegen den Normalbereich davor, dazu das eigene Gefuehl nach dem
/// Training. Gefuehl zeigt Belastung oft zuverlaessiger als Messwerte [Saw 2016].
pub(crate) fn erholung(conn: &Connection, heute: NaiveDate) -> Result<Erholung, Error> {
    let w = Werte::laden(conn, heute - Duration::days(NORMAL_TAGE + 7))?;
    let mut e = Erholung::default();
    let vor = heute - Duration::days(6);
    let woche = |k: &str| Some(w.fenster(k, heute, 7)).filter(|v| v.len() >= 4).map(|v| mittel(&v));
    if let Some((p, (m, s))) = woche("ruhepuls").zip(w.normal("ruhepuls", vor, |x| x)) {
        e.gemessen = true;
        if p > m + s.max(PULS_STREUUNG) {
            e.zeichen.push("Ruhepuls höher");
        }
        e.genau.push(format!("Ruhepuls: im Schnitt {} in der letzten Woche, davor {}.", de(p, 0), de(m, 0)));
    }
    if let Some((h, (m, s))) = woche("hrv").zip(w.normal("hrv", vor, f64::ln)) {
        e.gemessen = true;
        if h < (m - s).exp() {
            e.zeichen.push("Herzratenvariabilität niedriger");
        }
        e.genau.push(format!("Herzratenvariabilität: im Schnitt {} Millisekunden in der letzten Woche, davor {}.", de(h, 0), de(m.exp(), 0)));
    }
    if let Some(h) = woche("schlaf_h") {
        e.gemessen = true;
        if h < WENIG_SCHLAF_H {
            e.zeichen.push("wenig Schlaf");
        }
        e.genau.push(format!("Schlaf: im Schnitt {} pro Nacht.", dauer(h * 3600.0)));
    }
    // (schlecht oder zu hart) je Einheit der letzten 14 Tage mit einer Angabe
    let gefuehl: Vec<bool> = conn
        .prepare(
            "SELECT COALESCE(w.gefuehl <= 2, 0) OR COALESCE(w.empfinden = 'hart', 0) FROM aktivitaet_eigen w JOIN activity a ON a.id = w.activity_id
              WHERE (w.gefuehl IS NOT NULL OR w.empfinden IS NOT NULL) AND a.start_time >= ?1",
        )?
        .query_map([(heute - Duration::days(13)).to_string()], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if gefuehl.len() >= 3 {
        e.gemessen = true;
        let n = gefuehl.iter().filter(|x| **x).count();
        if n * 2 >= gefuehl.len() {
            e.zeichen.push("Training fühlt sich schwer an");
        }
        e.genau.push(format!("Dein Gefühl: {n} von {} Einheiten der letzten 14 Tage waren zu hart oder fühlten sich schlecht an.", gefuehl.len()));
    }
    if !e.gemessen {
        e.genau.push("Dafür braucht es Werte aus mindestens vier Nächten der letzten Woche oder dein Gefühl zu drei Einheiten der letzten 14 Tage.".into());
    }
    Ok(e)
}

/// Woche gegen den eigenen Normalbereich. Unter vier Messungen schwankt der
/// Mittelwert zu stark (Buchheit 2014).
fn aussagen(w: &Werte, heute: NaiveDate) -> Vec<Aussage> {
    let mut out = Vec::new();
    let mut sage = |thema, ton, text: String, begriffe, quelle| out.push(Aussage { thema, ton, text, begriffe, quelle });
    let woche = |k: &str| Some(w.fenster(k, heute, 7)).filter(|v| v.len() >= 4).map(|v| (mittel(&v), v.len()));
    if let Some((h, n)) = woche("schlaf_h") {
        let zeit = dauer(h * 3600.0);
        if h < SCHLAF_H {
            sage("Schlaf", "achtung", format!("In {n} gemessenen Nächten der letzten Woche hast du im Schnitt {zeit} geschlafen. Für Erwachsene werden mindestens sieben Stunden empfohlen. Mehr Schlaf hilft dir auch, dich vom Training zu erholen."), &["schlafphasen"][..], Some("Watson 2015"));
        } else {
            sage("Schlaf", "gut", format!("In {n} gemessenen Nächten der letzten Woche hast du im Schnitt {zeit} geschlafen. Empfohlen sind mindestens sieben Stunden."), &["schlafphasen"][..], Some("Watson 2015"));
        }
    }
    let vor = heute - Duration::days(6);
    if let Some(((h, _), (m, s))) = woche("hrv").zip(w.normal("hrv", vor, f64::ln)) {
        let (von, bis) = ((m - s).exp(), (m + s).exp());
        let werte = format!("Dein Schnitt der letzten Woche liegt bei {} Millisekunden, dein Normalbereich reicht von {} bis {}.", de(h, 0), de(von, 0), de(bis, 0));
        let (ton, zusatz) = if h < von { ("achtung", " Das kann an viel Training, wenig Schlaf, Stress oder einem Infekt liegen. Ein paar lockere Tage sind jetzt sinnvoll.") } else if h > bis { ("neutral", " Das ist höher als sonst. Meist ist das ein gutes Zeichen, für sich allein sagt es aber wenig.") } else { ("gut", " Das ist für dich normal.") };
        sage("Herzratenvariabilität", ton, werte + zusatz, &["hrv"], Some("Buchheit 2014"));
    }
    if let Some(((p, _), (m, s))) = woche("ruhepuls").zip(w.normal("ruhepuls", vor, |x| x)) {
        let s = s.max(PULS_STREUUNG);
        let werte = format!("Im Schnitt {} Schläge pro Minute in der letzten Woche, davor {}.", de(p, 0), de(m, 0));
        let (ton, zusatz) = if p > m + s { ("achtung", " Ein höherer Ruhepuls kann von viel Training, wenig Schlaf, Hitze, Alkohol oder einem Infekt kommen.") } else if p < m - s { ("neutral", " Er ist niedriger als sonst.") } else { ("gut", " Das ist für dich normal.") };
        sage("Ruhepuls", ton, werte + zusatz, &["ruhepuls"], Some("Buchheit 2014"));
    }
    // Das Gewicht schwankt von Tag zu Tag, darum zwei Wochenmittel.
    let mitte = |bis: i64| Some(w.fenster("gewicht_kg", heute - Duration::days(bis), 7)).filter(|v| v.len() >= 2).map(|v| mittel(&v));
    if let Some((neu, alt)) = mitte(0).zip(mitte(28)) {
        let d = neu - alt;
        let text = if d.abs() < 0.5 { "Dein Gewicht ist in den letzten vier Wochen etwa gleich geblieben".to_string() } else { format!("Dein Gewicht ist in den letzten vier Wochen um {} kg {}", de(d.abs(), 1), if d > 0.0 { "gestiegen" } else { "gesunken" }) };
        sage("Gewicht", "neutral", format!("{text}. Verglichen sind die Mittelwerte von je einer Woche."), &[], None);
    }
    out
}

// --- Trainingsplan ------------------------------------------------------------------

const SCHALTER: &str = "gesundheit_im_plan";

/// Gesundheitswerte gehen nur an die KI, wenn das eingeschaltet ist.
pub fn im_plan(conn: &Connection) -> bool {
    conn.query_row("SELECT value = '1' FROM app_meta WHERE key = ?1", [SCHALTER], |r| r.get(0)).unwrap_or(false)
}

pub fn im_plan_setzen(conn: &Connection, an: bool) -> Result<(), Error> {
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [SCHALTER, if an { "1" } else { "0" }],
    )
    .map(|_| ())
}

/// Abschnitt fuer den Auftrag an die KI: wenige Mittelwerte, keine Einzeltage.
/// None, solange der Schalter aus ist oder nichts da ist.
pub fn fuer_plan(conn: &Connection, heute: NaiveDate) -> Result<Option<String>, Error> {
    if !im_plan(conn) {
        return Ok(None);
    }
    let w = Werte::laden(conn, heute - Duration::days(NORMAL_TAGE + 7))?;
    let mut zeilen = Vec::new();
    for (name, wert, einheit, stellen) in [("Schlaf je Nacht", "schlaf_h", "h", 1), ("Ruhepuls", "ruhepuls", "Schläge/min", 0), ("Herzratenvariabilität nachts", "hrv", "ms", 0), ("Stress nach Garmin (0 bis 100)", "stress", "", 0)] {
        let (neu, alt) = (w.fenster(wert, heute, 7), w.fenster(wert, heute - Duration::days(7), NORMAL_TAGE));
        if neu.len() >= 4 {
            let davor = if alt.len() >= NORMAL_MIN { format!(", in den zwei Monaten davor {}", de(mittel(&alt), stellen)) } else { String::new() };
            zeilen.push(format!("- {name}: letzte Woche im Schnitt {} {einheit}{davor}", de(mittel(&neu), stellen)).replace(" ,", ","));
        }
    }
    Ok((!zeilen.is_empty()).then(|| format!("\nERHOLUNG (Messwerte der Uhr, keine Diagnose)\n{}\n", zeilen.join("\n"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn setze(conn: &Connection, d: NaiveDate, wert: &str, zahl: f64) {
        conn.execute("INSERT OR REPLACE INTO gesundheit_tag VALUES (?1, ?2, ?3)", (d.to_string(), wert, zahl)).unwrap();
    }

    /// 30 Naechte mit HRV um 50 und Ruhepuls um 50, erfunden.
    fn grundlage() -> (Connection, DateTime<Utc>, NaiveDate) {
        let conn = sportpult_core::db::open_in_memory().unwrap();
        let jetzt = Utc.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        let heute = jetzt.with_timezone(&Local).date_naive();
        for i in 1..=30 {
            let d = heute - Duration::days(i);
            setze(&conn, d, "hrv", 50.0 + (i % 5) as f64 - 2.0);
            setze(&conn, d, "ruhepuls", 50.0 + (i % 3) as f64 - 1.0);
            setze(&conn, d, "schlaf_h", 7.5);
        }
        (conn, jetzt, heute)
    }

    #[test]
    fn ohne_messung_oder_vergleich_keine_zahl() {
        let (conn, jetzt, d) = grundlage();
        assert_eq!(heute(&conn, jetzt).unwrap(), None, "letzte Nacht fehlt");
        setze(&conn, d, "schlaf_h", 8.0);
        assert_eq!(heute(&conn, jetzt).unwrap(), None, "Schlaf allein reicht nicht");
        setze(&conn, d, "hrv", 50.0);
        assert!(heute(&conn, jetzt).unwrap().is_some());
        conn.execute("DELETE FROM gesundheit_tag WHERE datum < ?1", [(d - Duration::days(13)).to_string()]).unwrap();
        assert_eq!(heute(&conn, jetzt).unwrap(), None, "13 Naechte sind zu wenig");
    }

    #[test]
    fn normale_nacht_ist_gut_schlechte_nacht_heisst_pause() {
        let (conn, jetzt, d) = grundlage();
        for (w, z) in [("hrv", 50.0), ("ruhepuls", 50.0), ("schlaf_h", 7.5)] {
            setze(&conn, d, w, z);
        }
        let gut = heute(&conn, jetzt).unwrap().unwrap();
        assert_eq!(gut.stufe, "hart", "{gut:?}");
        assert_eq!(gut.teile.len(), 3, "ohne Training bleibt der Teil weg");
        assert!((gut.teile.iter().map(|t| t.anteil).sum::<f64>() - 100.0).abs() <= 1.0);
        for (w, z) in [("hrv", 40.0), ("ruhepuls", 56.0), ("schlaf_h", 5.0)] {
            setze(&conn, d, w, z);
        }
        let schlecht = heute(&conn, jetzt).unwrap().unwrap();
        assert_eq!(schlecht.stufe, "pause", "{schlecht:?}");
        assert!(schlecht.satz.contains("Pause") && schlecht.satz.contains("als sonst"));
    }

    #[test]
    fn viel_training_drueckt_die_form() {
        let mut w = Werte(BTreeMap::new());
        let d: NaiveDate = "2026-03-02".parse().unwrap();
        for i in 0..30 {
            w.0.entry("ruhepuls".into()).or_default().insert(d - Duration::days(i), 50.0);
        }
        let mut last: Last = (1..=31).step_by(3).map(|i| (d - Duration::days(i), 90.0)).collect();
        let normal = tagesform(&w, &last, d).unwrap();
        last.insert(d - Duration::days(1), 300.0);
        last.insert(d - Duration::days(2), 200.0);
        let viel = tagesform(&w, &last, d).unwrap();
        assert!(viel.zahl < normal.zahl - 20.0, "{} gegen {}", viel.zahl, normal.zahl);
        last.insert(d, 900.0);
        assert_eq!(tagesform(&w, &last, d).unwrap(), viel, "das Training von heute zaehlt erst morgen");
    }

    #[test]
    fn in_den_auftrag_nur_wenn_eingeschaltet() {
        let (conn, _, heute) = grundlage();
        assert_eq!(fuer_plan(&conn, heute).unwrap(), None);
        im_plan_setzen(&conn, true).unwrap();
        let t = fuer_plan(&conn, heute).unwrap().unwrap();
        assert!(t.contains("Ruhepuls: letzte Woche im Schnitt 50 Schläge/min, in den zwei Monaten davor 50") && !t.contains("Stress"), "{t}");
        im_plan_setzen(&conn, false).unwrap();
        assert_eq!(fuer_plan(&conn, heute).unwrap(), None);
    }

    #[test]
    fn seite_verdichtet_lange_zeitraeume_und_vertraegt_leere_daten() {
        let leer = sportpult_core::db::open_in_memory().unwrap();
        let (conn, jetzt, _) = grundlage();
        assert_eq!(ansicht(&leer, jetzt, Some(90)).unwrap()["reihen"], json!({}));
        let v = ansicht(&conn, jetzt, Some(90)).unwrap();
        assert_eq!(v["reihen"]["hrv"].as_array().unwrap().len(), 30);
        assert!(v["tagesform"].is_null() && !v["tagesform_verlauf"].as_array().unwrap().is_empty());
        let texte = v["aussagen"].to_string();
        assert!(texte.contains("7 Stunden und 30 Minuten"), "{texte}");
        assert!(ansicht(&conn, jetzt, None).unwrap()["reihen"]["hrv"].as_array().unwrap().len() <= 3);
    }
}
