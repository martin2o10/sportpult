//! Macht Plaene verstaendlich, ohne die KI neu zu fragen: "Kraft A" bekommt
//! einen Namen, der sagt, was trainiert wird, und aus einem Textplan kommen die
//! Trainingsabschnitte und die Uebungen der Krafteinheiten.
//!
//! Der gespeicherte Plan bleibt, wie er ist. Gerechnet wird beim Lesen.

use std::sync::LazyLock;

use chrono::{Datelike, Duration, NaiveDate};
use regex::Regex;

use crate::kalender::{trennen, Eintrag};
use crate::struktur::{Einheit, Phase, Uebung};
use crate::wochen::montag;

fn re(muster: &str) -> Regex {
    Regex::new(muster).expect("Muster ist gueltig")
}

/// "Kraft A", "Krafttraining (B)", "Ganzkörper 2", aber nicht "Kraft 2 x 20 min".
static KUERZEL: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i:\b(\w*kraft\w*|\w*körper\w*|workout)(?:[ -]?(?:einheit|training|tag|teil))?)[ -]*\(?([A-F]|[1-6])\)?(\s*(?:$|[:,.;+/&–(-]|und\b|mit\b))"));

struct Kuerzel {
    von: usize,
    bis: usize,
    wort: String,
    zeichen: char,
}

fn kuerzel(titel: &str) -> Option<Kuerzel> {
    let c = KUERZEL.captures(titel)?;
    let ganz = c.get(0)?;
    Some(Kuerzel { von: ganz.start(), bis: c.get(3)?.start(), wort: c[1].to_lowercase(), zeichen: c[2].chars().next()? })
}

// --- Was wird trainiert? --------------------------------------------------------

/// Koerperbereich einer Uebung. Die Reihenfolge zaehlt: "Beinheben" ist Rumpf,
/// "Beinpresse" ist Bein.
pub(crate) fn bereich(uebung: &str) -> Option<&'static str> {
    let k = uebung.to_lowercase();
    let hat = |w: &[&str]| w.iter().any(|w| k.contains(w));
    Some(if hat(&["plank", "unterarmst", "ab-wheel", "ab wheel", "bauch", "rumpf", "dead bug", "crunch", "beinheben", "knieheben", "pallof", "bird dog", "hollow", "sit-up", "seitst"]) {
        "Rumpf"
    } else if hat(&["kniebeuge", "kreuzheben", "ausfallschritt", "bein", "step-up", "wade", "squat", "hip thrust", "hüft", "glute", "swing", "aufsteigen"]) {
        "Beine"
    } else if hat(&["schulterdrück", "überkopf", "seitheben", "military"]) {
        "Schultern"
    } else if hat(&["drück", "liegest", "dips", "press", "trizeps", "butterfly"]) {
        "Brust"
    } else if hat(&["ruder", "klimmz", "latz", "lat-", "zug", "ziehen", "pull", "curl", "bizeps"]) {
        "Rücken"
    } else {
        return None;
    })
}

fn aufzaehlen(teile: &[&str]) -> String {
    match teile {
        [] => String::new(),
        [eins] => eins.to_string(),
        [vorn @ .., letzter] => format!("{} und {letzter}", vorn.join(", ")),
    }
}

/// "Beine und Rumpf", "Oberkörper", "ganzer Körper" oder leer.
fn schwerpunkt(uebungen: &[Uebung]) -> String {
    let da: Vec<&str> = uebungen.iter().filter_map(|u| bereich(&u.name)).collect();
    let hat = |b: &str| da.contains(&b);
    let (beine, druecken, ziehen) = (hat("Beine"), hat("Brust") || hat("Schultern"), hat("Rücken"));
    if beine && druecken && ziehen {
        return "ganzer Körper".into();
    }
    let mut teile = Vec::new();
    if beine {
        teile.push("Beine");
    }
    if druecken && ziehen {
        teile.push("Oberkörper");
    } else {
        teile.extend(["Brust", "Schultern", "Rücken"].into_iter().filter(|b| hat(b)));
    }
    if hat("Rumpf") {
        teile.push("Rumpf");
    }
    aufzaehlen(&teile)
}

/// Sprechender Titel statt eines Kuerzels, None, wenn der Titel schon einer ist.
pub fn klartitel(titel: &str, uebungen: &[Uebung]) -> Option<String> {
    let k = kuerzel(titel)?;
    let rest = titel[k.bis..].trim_end();
    let was = if k.wort.contains("ganzkörper") {
        "ganzer Körper".to_string()
    } else if k.wort.contains("oberkörper") {
        "Oberkörper".into()
    } else if k.wort.contains("unterkörper") {
        "Beine und Rumpf".into()
    } else {
        schwerpunkt(uebungen)
    };
    // "Kraft A: Beine" sagt es schon selbst, "Kraft A und Rudern" waere sonst zu lang.
    let name = if !rest.trim().is_empty() {
        "Krafttraining".to_string()
    } else if !was.is_empty() {
        format!("Krafttraining: {was}")
    } else {
        let n = "ABCDEF".find(k.zeichen).or_else(|| "123456".find(k.zeichen)).unwrap_or(0);
        format!("Krafttraining, {} Variante", ["erste", "zweite", "dritte", "vierte", "fünfte", "sechste"][n])
    };
    Some(format!("{}{name}{rest}", &titel[..k.von]))
}

/// Eine Zeile fuer die Karte: die wichtigsten Uebungen oder das, was im Text
/// hinter dem Titel steht.
fn kurz(e: &Eintrag, titel: &str) -> String {
    let uebungen = e.einheit.as_ref().map(|x| x.uebungen.as_slice()).unwrap_or(&[]);
    if !uebungen.is_empty() {
        let namen: Vec<&str> = uebungen.iter().take(3).map(|u| u.name.split(" mit ").next().unwrap_or(&u.name).split(['(', ',']).next().unwrap_or("").trim()).collect();
        return if uebungen.len() > 3 { format!("{} und mehr", namen.join(", ")) } else { aufzaehlen(&namen) };
    }
    if e.einheit.is_some() {
        return String::new();
    }
    let text = e.beschreibung.as_deref().unwrap_or("");
    let rest = text.strip_prefix(titel).unwrap_or(text).trim_matches(|c: char| c.is_whitespace() || ",:.;".contains(c));
    if rest.chars().count() <= 80 {
        return rest.to_string();
    }
    let gekuerzt: String = rest.chars().take(76).collect();
    format!("{} …", gekuerzt.rsplit_once(' ').map_or(gekuerzt.as_str(), |(a, _)| a))
}

/// Ergaenzt Eintraege des Kalenders um lesbare Titel und, falls im Plantext
/// beschrieben, um die Uebungen.
pub fn ergaenzen(geplant: &mut [Eintrag], plantext: impl FnOnce() -> Option<String>) {
    let braucht = |e: &Eintrag| kuerzel(&e.titel).is_some() && e.einheit.as_ref().map_or(true, |x| x.uebungen.is_empty());
    let kraft = if geplant.iter().any(braucht) { plantext().map(|t| krafteinheiten(&t)).unwrap_or_default() } else { Vec::new() };
    for e in geplant {
        let titel = e.titel.clone();
        if let Some(k) = kuerzel(&titel) {
            if braucht(e) {
                if let Some(d) = kraft.iter().find(|d| d.zeichen == k.zeichen) {
                    let alt = e.als_einheit();
                    // Die Beschreibung wiederholt oft nur den Titel.
                    let zweck = [alt.zweck.as_str(), &d.dazu].into_iter().filter(|t| !t.is_empty() && *t != titel).collect::<Vec<_>>().join(". ");
                    e.einheit = Some(Einheit { uebungen: d.uebungen.clone(), zweck, ..alt });
                }
            }
            let uebungen = e.einheit.as_ref().map(|x| x.uebungen.clone()).unwrap_or_default();
            if let Some(neu) = klartitel(&titel, &uebungen) {
                e.titel = neu;
                e.plan_titel = Some(titel.clone());
            }
        }
        e.kurz = kurz(e, &titel);
    }
}

// --- Krafteinheiten aus einem Textplan --------------------------------------------

/// Zeile ohne Aufzaehlungszeichen und Fettschrift.
fn blank(zeile: &str) -> String {
    zeile.replace("**", "").replace("__", "").trim().trim_start_matches(['-', '*', '•', '#', '|', ' ']).trim().to_string()
}

static UEBUNG: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)(\d{1,2})(?:\s*(?:-|–|bis)\s*(\d{1,2}))?\s*(?:[x×]|sätzen?\s*(?:à|a|mit|zu|von|x|×|je)?(?:\s*je)?)\s*((?:\d{1,3})(?:\s*(?:-|–|bis)\s*\d{1,3})?)(\s*(?:sekunden|sek\b\.?|s\b|m\b|meter|minuten|min\b))?(\s*(?:wiederholungen|wdh\.?))?(\s*(?:je|pro)\s+(?:seite|bein|arm))?")
});

fn uebung(zeile: &str) -> Option<Uebung> {
    let z = blank(zeile);
    let z = z.trim_start_matches(|c: char| c.is_ascii_digit() || c == ')').strip_prefix(". ").unwrap_or(&z).trim();
    let c = UEBUNG.captures(z)?;
    let ganz = c.get(0)?;
    let rand = |s: &str| s.trim_matches(|c: char| c.is_whitespace() || ",:;.–-()|".contains(c)).to_string();
    let (vorn, hinten) = (rand(&z[..ganz.start()]), rand(&z[ganz.end()..]));
    let (name, hinweis) = if vorn.is_empty() {
        let (n, h) = hinten.split_once([',', '(', '.']).unwrap_or((&hinten, ""));
        (rand(n), rand(h))
    } else {
        (vorn, hinten)
    };
    if name.is_empty() || name.chars().count() > 60 || !name.chars().any(char::is_alphabetic) {
        return None;
    }
    let einheit = c.get(4).map_or("", |e| match e.as_str().trim().to_lowercase().as_str() {
        "m" | "meter" => " Meter",
        "min" | "minuten" => " Minuten",
        _ => " Sekunden",
    });
    let mal = c[3].split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" bis ");
    Some(Uebung {
        name,
        saetze: c.get(2).or(c.get(1)).and_then(|s| s.as_str().parse().ok()),
        wiederholungen: format!("{mal}{einheit}{}", c.get(6).map_or(String::new(), |s| format!(" {}", s.as_str().trim()))),
        hinweis,
        ..Default::default()
    })
}

static TAGZEILE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^(?:woche\b|(?:montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag|mo|di|mi|do|fr|sa|so)\b[ .,:(]|\d{4}-\d\d-\d\d|\d{1,2}\.\d{1,2}\.)"));

/// Eine einmal ausgeschriebene Krafteinheit mit ihrem Buchstaben oder ihrer Nummer.
struct Krafteinheit {
    zeichen: char,
    uebungen: Vec<Uebung>,
    /// Saetze ohne Uebung, z. B. "Danach 15 min locker rudern."
    dazu: String,
}

fn krafteinheiten(plan: &str) -> Vec<Krafteinheit> {
    let mut out: Vec<Krafteinheit> = Vec::new();
    let mut offen: Option<Krafteinheit> = None;
    let mut ablegen = |o: Option<Krafteinheit>| {
        // Eine einzelne Uebung ist eher ein Beispiel als eine Beschreibung.
        if let Some(k) = o.filter(|k| k.uebungen.len() > 1) {
            if !out.iter().any(|x| x.zeichen == k.zeichen) {
                out.push(k);
            }
        }
    };
    for zeile in trennen(plan).0.lines() {
        let z = blank(zeile);
        if TAGZEILE.is_match(&z) {
            ablegen(offen.take());
            continue;
        }
        if let Some(k) = kuerzel(&z).filter(|k| k.von == 0) {
            ablegen(offen.take());
            // Alles in einer Zeile: "Kraft A: Kniebeuge 3 x 8, Bankdrücken 3 x 8"
            let rest = &z[k.bis..];
            let trenner = if rest.contains(';') { ';' } else { ',' };
            let mut uebungen: Vec<Uebung> = rest.split(trenner).filter_map(uebung).collect();
            for u in &mut uebungen {
                u.name = u.name.rsplit(": ").next().unwrap_or_default().to_string();
            }
            offen = Some(Krafteinheit { zeichen: k.zeichen, uebungen, dazu: String::new() });
        } else if zeile.trim_start().starts_with('#') {
            ablegen(offen.take());
        } else if let Some(k) = &mut offen {
            match uebung(&z) {
                Some(u) => k.uebungen.push(u),
                None if z.ends_with('.') && k.dazu.len() < 200 => k.dazu = format!("{} {z}", k.dazu).trim().to_string(),
                None => {}
            }
        }
    }
    ablegen(offen);
    out
}

/// "3 Sätze mit 8 bis 12 Wiederholungen" ueber alle Uebungen, leer ohne Angaben.
pub fn kraftzeile<'a>(uebungen: impl Iterator<Item = &'a Uebung>) -> String {
    let (mut saetze, mut mal): (Vec<u32>, Vec<u32>) = Default::default();
    for u in uebungen {
        let w = u.wiederholungen.to_lowercase();
        if ["sek", "min", "meter"].iter().any(|x| w.contains(x)) {
            continue;
        }
        let zahlen: Vec<u32> = w.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse().ok()).filter(|n| (1..=50).contains(n)).collect();
        if !zahlen.is_empty() {
            mal.extend(zahlen);
            saetze.extend(u.saetze);
        }
    }
    let spanne = |v: &[u32]| match (v.iter().min(), v.iter().max()) {
        (Some(a), Some(b)) if a == b => a.to_string(),
        (Some(a), Some(b)) => format!("{a} bis {b}"),
        _ => String::new(),
    };
    if mal.is_empty() {
        return String::new();
    }
    let s = spanne(&saetze);
    format!("Je Übung {}{} Wiederholungen.", if s.is_empty() { String::new() } else { format!("{s} {} mit ", if s == "1" { "Satz" } else { "Sätze" }) }, spanne(&mal))
}

// --- Trainingsabschnitte aus einem Textplan ---------------------------------------

const MONATE: &str = "Januar|Februar|März|April|Mai|Juni|Juli|August|September|Oktober|November|Dezember";
const TAG: &str = r"\d{4}-\d{2}-\d{2}|\d{1,2}\.\s?\d{1,2}\.(?:\s?\d{4}|\d{2}\b)?";

static TAGE_SPANNE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)(?:\b(?:vom|von|ab)\s+)?({TAG})\s*(?:bis(?:\s+zum)?|–|—|-)\s*({TAG})")));
static MONATS_SPANNE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"(?i)(?:\bvon\s+)?(?:\b(anfang|mitte|ende)\s+)?\b({MONATE})\b(?:\s+(\d{{4}}))?(?:\s*(?:bis|–|—|-)\s*(?:(anfang|mitte|ende)\s+)?({MONATE})\b(?:\s+(\d{{4}}))?)?"))
});
static WOCHEN_SPANNE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bwochen?\s+(\d{1,2})\s*(?:bis|–|—|-)\s*(\d{1,2})\b"));
static NUMMER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\d{1,2}[.)]\s+)?(?:(?:phase|abschnitt|block)\s*\d{1,2}\b[\s:,.–-]*)?"));
static UEBERSCHRIFT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\d\.\s*)?(?:der\s+)?(?:weg (?:zum|bis zum) |phasen\b|trainingsphasen|trainingsabschnitte)"));
static ENDE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:\d\.\s*)?(?:die nächsten|nächste|woche\s|wochenplan|krafteinheit|kraft [A-F1-6]\b|woran|wann du|annahmen|kalender)"));

/// Tag aus einem Text; ohne Jahr der erste ab `ab`.
fn tag(s: &str, ab: NaiveDate) -> Option<NaiveDate> {
    let s: String = s.split_whitespace().collect();
    if let Ok(d) = s.parse() {
        return Some(d);
    }
    let t: Vec<u32> = s.trim_end_matches('.').split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match t[..] {
        [t, m, j] => NaiveDate::from_ymd_opt(if j < 100 { 2000 + j as i32 } else { j as i32 }, m, t),
        [t, m] => [ab.year(), ab.year() + 1].iter().filter_map(|j| NaiveDate::from_ymd_opt(*j, m, t)).find(|d| *d >= ab),
        _ => None,
    }
}

fn monatstag(lage: Option<&str>, monat: &str, jahr: Option<&str>, ab: NaiveDate, ende: bool) -> Option<NaiveDate> {
    let m = MONATE.split('|').position(|x| x.to_lowercase() == monat.to_lowercase())? as u32 + 1;
    let letzter = |j: i32| Some(NaiveDate::from_ymd_opt(j + (m / 12) as i32, m % 12 + 1, 1)? - Duration::days(1));
    let im = |j: i32| match (lage.map(str::to_lowercase).as_deref(), ende) {
        (Some("mitte"), false) => NaiveDate::from_ymd_opt(j, m, 16),
        (Some("mitte"), true) => NaiveDate::from_ymd_opt(j, m, 15),
        (Some("anfang"), true) => NaiveDate::from_ymd_opt(j, m, 7),
        (Some("ende"), false) => letzter(j).map(|d| d - Duration::days(6)),
        (_, true) => letzter(j),
        _ => NaiveDate::from_ymd_opt(j, m, 1),
    };
    match jahr.and_then(|j| j.parse().ok()) {
        Some(j) => im(j),
        // Der Monat, in dem `ab` liegt, zaehlt noch mit.
        None => [ab.year(), ab.year() + 1].into_iter().find(|j| letzter(*j).is_some_and(|d| d >= ab)).and_then(im),
    }
}

/// Zeitraum in einer Zeile und die Stelle, an der er steht.
fn spanne(z: &str, ab: NaiveDate, start: NaiveDate) -> Option<(NaiveDate, NaiveDate, std::ops::Range<usize>)> {
    if let Some(c) = TAGE_SPANNE.captures(z) {
        // Der erste Abschnitt darf kurz vor dem Plan begonnen haben.
        let bis = tag(&c[2], ab);
        let von = tag(&c[1], ab - Duration::days(14))?;
        let bis = bis.filter(|b| *b >= von).or_else(|| tag(&c[2], von))?;
        return Some((von, bis, c.get(0)?.range()));
    }
    if let Some(c) = WOCHEN_SPANNE.captures(z) {
        let (a, b): (i64, i64) = (c[1].parse().ok()?, c[2].parse().ok()?);
        return Some((start + Duration::weeks(a - 1), start + Duration::weeks(b) - Duration::days(1), c.get(0)?.range()));
    }
    let c = MONATS_SPANNE.captures(z)?;
    let t = |i: usize| c.get(i).map(|m| m.as_str());
    let (bis_lage, bis_monat, bis_jahr) = if t(5).is_some() { (t(4), t(5)?, t(6)) } else { (t(1), t(2)?, t(3)) };
    // "Januar bis März 2027": Das Jahr gilt fuer beide.
    let von = match (t(3), t(6)) {
        (None, Some(j)) => monatstag(t(1), t(2)?, Some(j), ab, false).filter(|d| monatstag(bis_lage, bis_monat, Some(j), ab, true).is_some_and(|b| *d <= b)).or_else(|| monatstag(t(1), t(2)?, None, ab, false))?,
        (j, _) => monatstag(t(1), t(2)?, j, ab, false)?,
    };
    let bis = monatstag(bis_lage, bis_monat, bis_jahr, von, true)?;
    Some((von, bis, c.get(0)?.range()))
}

/// Trainingsabschnitte eines Textplans, leer, wenn keine zu erkennen sind.
/// `erstellt` ergaenzt fehlende Jahre und "Woche 1".
pub fn phasen(plan: &str, erstellt: NaiveDate) -> Vec<Phase> {
    let zeilen: Vec<String> = trennen(plan).0.lines().map(blank).collect();
    // Mit Ueberschrift nur dort suchen, sonst nach langen Zeitraeumen im ganzen Text.
    let ab_zeile = zeilen.iter().position(|z| UEBERSCHRIFT.is_match(z) && z.chars().count() < 80 && !z.ends_with('.'));
    let start = crate::auftrag::startmontag(erstellt);
    let mut out: Vec<Phase> = Vec::new();
    let mut vorige = "";
    for (i, z) in zeilen.iter().enumerate().skip(ab_zeile.unwrap_or(0)) {
        if z.is_empty() {
            continue;
        }
        let ab = out.last().map_or(erstellt - Duration::days(7), |p| p.bis);
        let kopf = &z[..z.char_indices().nth(90).map_or(z.len(), |(i, _)| i)];
        let treffer = if ENDE.is_match(z) || montagszeile(z) { None } else { spanne(kopf, ab, start) };
        match treffer {
            Some((von, bis, wo)) if bis - von >= Duration::days(6) && von >= out.last().map_or(NaiveDate::MIN, |p| p.von) && (ab_zeile.is_some() || bis - von > Duration::days(13)) => {
                let (name, was) = benennen(&z[..wo.start], &z[wo.end..], vorige);
                if !name.is_empty() {
                    out.push(Phase { name, von, bis, schwerpunkt: was, ..Default::default() });
                }
            }
            _ if ab_zeile == Some(i) => {}
            _ if ab_zeile.is_some() && !out.is_empty() && (ENDE.is_match(z) || montagszeile(z) || !z.contains(' ') || !z.ends_with(['.', '!', ';', ','])) => break,
            _ if ab_zeile.is_some() => {
                // Folgezeilen gehoeren zum Abschnitt darueber.
                if let Some(p) = out.last_mut().filter(|p| p.schwerpunkt.len() < 400) {
                    p.schwerpunkt = format!("{} {z}", p.schwerpunkt).trim().to_string();
                }
            }
            _ => {}
        }
        vorige = z;
    }
    // Ein einzelner Zeitraum irgendwo im Text ist noch kein Weg zum Ziel.
    if ab_zeile.is_none() && out.len() < 2 {
        out.clear();
    }
    out
}

fn montagszeile(z: &str) -> bool {
    static TAG_VORN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag|mo|di|mi|do|fr|sa|so)\b[ .,:(]"));
    TAG_VORN.is_match(z)
}

/// Name und Schwerpunkt aus dem Text vor und nach dem Zeitraum.
fn benennen(vorn: &str, hinten: &str, vorige: &str) -> (String, String) {
    let rand = |s: &str| s.trim_matches(|c: char| c.is_whitespace() || ",:;.–—-()|".contains(c)).to_string();
    let ohne_nummer = |s: &str| rand(&s[NUMMER.find(s).map_or(0, |m| m.end())..]);
    let (vorn, hinten) = (ohne_nummer(vorn.trim_start()), rand(hinten));
    // "Grundlage: Ruhige Kilometer" steht manchmal schon ganz vorn.
    let (mut name, mut was) = match vorn.split_once(": ") {
        Some((n, w)) => (rand(n), [rand(w), hinten].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(". ")),
        None => (vorn, hinten),
    };
    if name.is_empty() {
        let text = was.clone();
        let (n, w) = [": ", ". ", " – ", " - ", ", "].iter().filter_map(|t| text.split_once(t)).min_by_key(|(n, _)| n.len()).unwrap_or((&text, ""));
        (name, was) = (rand(n), rand(w));
        if name.is_empty() {
            name = ohne_nummer(vorige);
        }
    }
    if name.chars().count() > 60 {
        // Ein ganzer Satz ist kein Name, aber ein guter Schwerpunkt.
        was = format!("{name}. {was}").trim().to_string();
        name = "Trainingsabschnitt".into();
    }
    if !was.is_empty() && !was.ends_with(['.', '!']) {
        was.push('.');
    }
    let mut z = was.chars();
    let was = z.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + z.as_str());
    (name, was)
}

/// Ergaenzt beim laufenden (oder ersten kommenden) Abschnitt die
/// Wiederholungen aus den geplanten Krafteinheiten, falls der Plan sie nicht nennt.
pub fn kraft_nachtragen(phasen: &mut [Phase], kommend: &[Eintrag], heute: NaiveDate) {
    let Some(p) = phasen.iter_mut().find(|p| p.bis >= heute) else { return };
    if p.kraft.is_empty() {
        let bis = p.bis.max(montag(heute) + Duration::days(6));
        p.kraft = kraftzeile(kommend.iter().filter(|e| e.sport == "strength" && e.datum <= bis).filter_map(|e| e.einheit.as_ref()).flat_map(|e| &e.uebungen));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn u(name: &str) -> Uebung {
        Uebung { name: name.into(), ..Default::default() }
    }

    #[test]
    fn kuerzel_werden_zu_namen() {
        let beine = [u("Kniebeuge mit Langhantel"), u("Beinheben im Hang")];
        let alles = [u("Kreuzheben"), u("Bankdrücken"), u("Klimmzüge"), u("Plank")];
        let t = |titel: &str, l: &[Uebung]| klartitel(titel, l);
        assert_eq!(t("Kraft A", &beine).unwrap(), "Krafttraining: Beine und Rumpf");
        assert_eq!(t("Krafttraining (B)", &alles).unwrap(), "Krafttraining: ganzer Körper");
        assert_eq!(t("Kraft A und Rudern", &beine).unwrap(), "Krafttraining und Rudern");
        assert_eq!(t("Ganzkörper B", &[]).unwrap(), "Krafttraining: ganzer Körper");
        assert_eq!(t("Kraft B: Oberkörper", &[]).unwrap(), "Krafttraining: Oberkörper");
        assert_eq!(t("Kraft B", &[]).unwrap(), "Krafttraining, zweite Variante");
        for gut in ["Krafttraining", "Kraft 2 x 20 min", "Kraft am Abend", "Lauf A", "Krafttraining: Beine", "Kraft aufbauen"] {
            assert_eq!(t(gut, &beine), None, "{gut}");
        }
    }

    #[test]
    fn uebungen_in_verschiedenen_schreibweisen() {
        let l = |z: &str| uebung(z).map(|u| (u.name, u.saetze.unwrap(), u.wiederholungen, u.hinweis)).unwrap();
        let e = |a: &str, s: u32, w: &str, h: &str| (a.to_string(), s, w.to_string(), h.to_string());
        assert_eq!(l("- Kniebeuge mit Langhantel: 3 x 8, 2 Wiederholungen in Reserve"), e("Kniebeuge mit Langhantel", 3, "8", "2 Wiederholungen in Reserve"));
        assert_eq!(l("2. **Ausfallschritte** – 3 Sätze à 10-12 Wiederholungen je Bein"), e("Ausfallschritte", 3, "10 bis 12 je Bein", ""));
        assert_eq!(l("3×40 Sekunden Unterarmstütz, Bauch fest"), e("Unterarmstütz", 3, "40 Sekunden", "Bauch fest"));
        assert!(uebung("Zwischen den Sätzen 90 Sekunden Pause").is_none());
    }

    #[test]
    fn krafteinheiten_aus_dem_text() {
        let plan = "Woche ab 05.01.2026\n- Di 06.01.: Kraft A, 45 min\n\nKrafteinheiten im Detail\nKraft A (45 min)\n- Kniebeuge: 3 x 8\n- Liegestütze: 3 x 10-12\nDanach 15 Minuten rudern.\n\n**Kraft B:** Kreuzheben 3 x 6, Rudern vorgebeugt 3 x 10\n\nKALENDER\n2026-01-06 | Krafttraining | 45 | Kraft A und 4 x 4 min Rudern";
        let k = krafteinheiten(plan);
        assert_eq!(k.iter().map(|k| (k.zeichen, k.uebungen.iter().map(|u| u.name.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>(), [('A', vec!["Kniebeuge", "Liegestütze"]), ('B', vec!["Kreuzheben", "Rudern vorgebeugt"])]);
        assert_eq!(kraftzeile(k[0].uebungen.iter()), "Je Übung 3 Sätze mit 8 bis 12 Wiederholungen.");
        assert_eq!(k[0].dazu, "Danach 15 Minuten rudern.");
    }

    #[test]
    fn abschnitte_in_verschiedenen_schreibweisen() {
        let kurz = |t: &str| phasen(t, d("2026-12-30")).into_iter().map(|p| (p.name, p.von.to_string(), p.bis.to_string(), p.schwerpunkt)).collect::<Vec<_>>();
        let p = |n: &str, a: &str, b: &str, s: &str| (n.to_string(), a.to_string(), b.to_string(), s.to_string());
        let soll = [p("Grundlage", "2027-01-04", "2027-02-28", "Ruhige Läufe."), p("Aufbau", "2027-03-01", "2027-05-31", "Längere Läufe.")];
        for t in [
            "Weg zum Ziel\n- Grundlage, 04.01.2027 bis 28.02.2027: Ruhige Läufe.\n- Aufbau, 01.03.2027 bis 31.05.2027: Längere Läufe.\n\nDie nächsten vier Wochen\nWoche 1, 04.01. bis 10.01.2027: Los geht es.",
            "## 2. Weg zum Ziel\n**Phase 1: Grundlage (04.01. – 28.02.)**\nRuhige Läufe.\n**Phase 2: Aufbau (01.03. – 31.05.)**\nLängere Läufe.\n## Die nächsten vier Wochen\nText.",
            "Weg zum Ziel\nPhase 1 (04.01.2027 bis 28.02.2027): Grundlage. Ruhige Läufe.\nPhase 2 (März bis Mai 2027): Aufbau. Längere Läufe.",
            "Kurzfassung\nLos.\n\nWochen 1 bis 8: Grundlage. Ruhige Läufe.\nMärz bis Mai: Aufbau. Längere Läufe.",
        ] {
            assert_eq!(kurz(t), soll, "{t}");
        }
        assert!(kurz("Mein Plan\nVom 04.01. bis 31.01. locker.\nMontag: Laufen 45 min").is_empty());
        assert!(kurz("Weg zum Ziel\nErst ruhig, später schneller.").is_empty());
    }
}
