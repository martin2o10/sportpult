//! Trainingszustand der letzten Wochen als Wort: Training, Leistung und
//! Erholung zusammen. Regeln und Quellen: docs/sportwissen.md.
//! Die Tagesform sagt, was heute passt, der Trainingszustand, wohin es geht.

use serde::Serialize;

use crate::gesundheit::Erholung;
use crate::text::und;

/// Was eine Sportart zeigt. `richtung` None: noch zu wenig vergleichbare Daten.
#[derive(Debug, Clone, PartialEq)]
pub struct Leistung {
    pub sport: &'static str,
    /// "steigt", "sinkt", "stabil" oder "unklar"
    pub richtung: Option<&'static str>,
    /// Die Zahlen dahinter oder was noch fehlt, ein ganzer Satz.
    pub genau: String,
}

/// Belastung der letzten sieben Tage gegen den Schnitt der vier Wochen davor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Training {
    pub verhaeltnis: Option<f64>,
    /// Tage seit der letzten Einheit, None ohne Einheit in den letzten 16 Wochen.
    pub letzte_vor_tagen: Option<i64>,
    pub genau: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Zeile {
    pub name: &'static str,
    /// "gut", "achtung", "neutral" oder "offen"
    pub ton: &'static str,
    /// "hoch", "runter" oder "gleich", sonst None
    pub richtung: Option<&'static str>,
    pub text: String,
    /// Ganze Saetze mit den Zahlen dahinter.
    pub genau: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Trainingszustand {
    pub art: &'static str,
    pub wort: &'static str,
    pub ton: &'static str,
    pub satz: String,
    pub zeilen: Vec<Zeile>,
}

/// So viele Zeichen muessen zusammenkommen. Ein einzelner Wert schwankt zu stark
/// und steht nicht fuer Ermuedung [Buchheit 2014].
const ZEICHEN_MIN: usize = 2;
/// Ab so vielen Tagen ohne Einheit ist es eine Pause.
const PAUSE_TAGE: i64 = 7;

pub fn bestimmen(t: &Training, leistung: &[Leistung], e: &Erholung) -> Trainingszustand {
    let mit = |r: &str| -> Vec<String> { leistung.iter().filter(|l| l.richtung == Some(r)).map(|l| l.sport.to_string()).collect() };
    let (besser, schwaecher) = (mit("steigt"), mit("sinkt"));
    let bekannt = leistung.iter().any(|l| l.richtung.is_some());
    let muede = e.zeichen.len() >= ZEICHEN_MIN;
    let v = t.verhaeltnis;
    let erholt = if e.gemessen && e.zeichen.is_empty() { " und erholst dich wie sonst" } else { "" };
    let (art, wort, ton, satz): (_, _, _, String) = if t.letzte_vor_tagen.is_some_and(|n| n >= PAUSE_TAGE) {
        ("pause", "Pause", "neutral", format!("Seit {} Tagen ist kein Training aufgezeichnet. Fang mit kurzen, ruhigen Einheiten wieder an.", t.letzte_vor_tagen.unwrap_or_default()))
    } else if muede && v.is_some_and(|v| v >= 0.9) {
        let viel = if v.is_some_and(|v| v > 1.1) { "Du hast mehr trainiert als sonst, und dein Körper erholt sich" } else { "Du trainierst so viel wie sonst, aber dein Körper erholt sich" };
        ("ermuedet", "Ermüdet", "achtung", format!("{viel} gerade schlechter. Plane zwei bis drei ruhige Tage ein."))
    } else if muede {
        ("erholung_fehlt", "Schlecht erholt", "achtung", "Dein Körper erholt sich gerade schlechter als sonst, und das liegt wohl nicht am Training. Häufige Gründe sind wenig Schlaf, Stress oder ein Infekt. Trainiere ruhig, bis es besser wird.".into())
    } else if v.is_some_and(|v| v > 1.3) {
        ("viel", "Viel auf einmal", "achtung", "Du trainierst deutlich mehr als in den Wochen davor. Halte die nächsten Tage ruhig, damit dein Körper hinterherkommt.".into())
    } else if v.is_some_and(|v| v < 0.7) {
        ("erholung", "Erholungsphase", "neutral", "Du trainierst deutlich weniger als in den Wochen davor. Als Erholung ist das gut. Steig danach in Stufen wieder ein.".into())
    } else if !besser.is_empty() && schwaecher.is_empty() {
        ("aufbau", "Im Aufbau", "gut", format!("Du wirst besser: {}. Mach so weiter.", und(&besser)))
    } else if besser.is_empty() && !schwaecher.is_empty() {
        ("nachlassend", "Form lässt nach", "neutral", format!("Zurzeit etwas schwächer als in den drei Monaten davor: {}. Wenn das nicht geplant ist, trainiere dort wieder regelmäßig.", und(&schwaecher)))
    } else if !besser.is_empty() {
        ("gemischt", "Gemischt", "neutral", format!("Besser geworden: {}. Etwas schwächer: {}. Das ist normal, wenn du deinen Schwerpunkt verschiebst.", und(&besser), und(&schwaecher)))
    } else if bekannt {
        ("stabil", "Stabil", "neutral", format!("Du hältst deine Leistung{erholt}. Für mehr Fortschritt kannst du Umfang oder Gewicht langsam steigern."))
    } else {
        ("offen", "Noch keine Aussage", "neutral", "Für deine Leistung fehlen noch vergleichbare Einheiten. Was genau fehlt, steht unten.".into())
    };
    Trainingszustand { art, wort, ton, satz, zeilen: vec![training(t), leistungszeile(leistung), erholung(e)] }
}

fn training(t: &Training) -> Zeile {
    let (ton, richtung, text) = match t.verhaeltnis {
        None => ("offen", None, "Noch zu wenig Wochen für einen Vergleich"),
        Some(v) if v > 1.3 => ("achtung", Some("hoch"), "Deutlich mehr als in den vier Wochen davor"),
        Some(v) if v > 1.1 => ("neutral", Some("hoch"), "Etwas mehr als in den vier Wochen davor"),
        Some(v) if v < 0.7 => ("neutral", Some("runter"), "Deutlich weniger als in den vier Wochen davor"),
        Some(v) if v < 0.9 => ("neutral", Some("runter"), "Etwas weniger als in den vier Wochen davor"),
        Some(_) => ("neutral", Some("gleich"), "Etwa so viel wie in den vier Wochen davor"),
    };
    Zeile { name: "Training", ton, richtung, text: text.into(), genau: vec![t.genau.clone()] }
}

fn leistungszeile(l: &[Leistung]) -> Zeile {
    let gibt = |r: &str| l.iter().any(|x| x.richtung == Some(r));
    let (ton, richtung) = match (gibt("steigt"), gibt("sinkt")) {
        (true, false) => ("gut", Some("hoch")),
        (false, true) => ("neutral", Some("runter")),
        _ if l.iter().any(|x| x.richtung.is_some()) => ("neutral", Some("gleich")),
        _ => ("offen", None),
    };
    let text = if ton == "offen" {
        "Noch zu wenig vergleichbare Einheiten".to_string()
    } else {
        l.iter()
            .map(|x| {
                let wie = match x.richtung {
                    Some("steigt") => "besser",
                    Some("sinkt") => "etwas schwächer",
                    Some("stabil") => "stabil",
                    Some(_) => "ohne klare Richtung",
                    None => "noch offen",
                };
                format!("{} {wie}", x.sport)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let genau = if l.is_empty() { vec!["Verglichen werden ruhige Läufe mit Puls, ruhiges Rudern mit Puls und Kraftübungen mit Gewicht.".into()] } else { l.iter().map(|x| x.genau.clone()).collect() };
    Zeile { name: "Leistung", ton, richtung, text, genau }
}

fn erholung(e: &Erholung) -> Zeile {
    let (ton, richtung, text) = match (e.gemessen, e.zeichen.len()) {
        (false, _) => ("offen", None, "Noch zu wenig Messwerte".to_string()),
        (_, 0) => ("gut", None, "Wie sonst".to_string()),
        (_, n) => {
            let mut liste = und(&e.zeichen.iter().map(|z| z.to_string()).collect::<Vec<_>>());
            if let Some(c) = liste.get(..1).map(str::to_uppercase) {
                liste.replace_range(..1, &c);
            }
            (if n >= ZEICHEN_MIN { "achtung" } else { "neutral" }, Some("runter"), liste)
        }
    };
    Zeile { name: "Erholung", ton, richtung, text, genau: e.genau.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(v: f64) -> Training {
        Training { verhaeltnis: Some(v), letzte_vor_tagen: Some(1), genau: String::new() }
    }

    fn l(sport: &'static str, richtung: Option<&'static str>) -> Leistung {
        Leistung { sport, richtung, genau: String::new() }
    }

    fn e(zeichen: &[&'static str]) -> Erholung {
        Erholung { gemessen: true, zeichen: zeichen.to_vec(), genau: vec![] }
    }

    #[test]
    fn jeder_zustand_hat_seine_regel() {
        let (auf, ab, gleich) = (l("Laufen", Some("steigt")), l("Kraft", Some("sinkt")), l("Laufen", Some("stabil")));
        let zwei = e(&["Ruhepuls höher", "Herzratenvariabilität niedriger"]);
        let art = |t: &Training, l: &[Leistung], e: &Erholung| bestimmen(t, l, e).art;
        assert_eq!(art(&t(1.0), &[auf.clone()], &e(&[])), "aufbau");
        assert_eq!(art(&t(1.0), &[ab.clone()], &e(&[])), "nachlassend");
        assert_eq!(art(&t(1.0), &[auf.clone(), ab], &e(&[])), "gemischt");
        assert_eq!(art(&t(1.0), &[gleich], &e(&[])), "stabil");
        assert_eq!(art(&t(1.0), &[l("Laufen", None)], &e(&[])), "offen");
        assert_eq!(art(&t(1.0), &[], &Erholung::default()), "offen");
        assert_eq!(art(&t(1.4), &[auf.clone()], &e(&[])), "viel");
        assert_eq!(art(&t(0.5), &[auf.clone()], &e(&[])), "erholung");
        assert_eq!(art(&t(1.2), &[auf.clone()], &zwei), "ermuedet");
        assert_eq!(art(&t(0.6), &[auf.clone()], &zwei), "erholung_fehlt");
        assert_eq!(art(&Training { letzte_vor_tagen: Some(9), ..t(0.0) }, &[auf.clone()], &e(&[])), "pause");
        assert_eq!(art(&t(1.0), &[auf], &e(&["Ruhepuls höher"])), "aufbau", "ein Zeichen allein reicht nicht");
    }

    #[test]
    fn offenes_bleibt_sichtbar() {
        let z = bestimmen(&t(1.0), &[l("Laufen", Some("steigt")), l("Rudern", None)], &e(&["wenig Schlaf"]));
        assert_eq!(z.zeilen[1].text, "Laufen besser, Rudern noch offen");
        assert_eq!(z.zeilen[2].text, "Wenig Schlaf");
    }
}
