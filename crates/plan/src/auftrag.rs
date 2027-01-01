//! Baut den Auftrag fuer den Trainingsplan aus Zielen, Profil und Daten.
//! Derselbe Text geht an die Claude-API und in die Zwischenablage.

use chrono::{DateTime, Duration, Local, NaiveDate};
use serde_json::{json, Value};
use sportpult_core::rusqlite::Connection;
use sportpult_core::sportart::bezeichnung;

use crate::feedback::{self, Art, Feedback, Offen};
use crate::kalender::{self, Eintrag};
use crate::struktur::{self, Einheit};
use crate::{fassungen, mitreden, profil, schwachstellen, wochen, PlanFehler};

/// So viele Wochen stehen als genaue Einheiten im Plan, fernere nur als Phase.
pub const GENAUE_WOCHEN: i64 = 4;

/// Regeln fuer den Plan. Fachliche Grundlage: docs/sportwissen.md.
pub const REGELN: &str = "\
Du bist ein erfahrener Ausdauer- und Krafttrainer und schreibst einen persönlichen Trainingsplan auf Deutsch.

So arbeitest du:
- Richte den Plan nach den Zielen, dem Zeitrahmen und der Zahl der Einheiten. Überschreite beides nicht. Wenn der Rahmen für ein Ziel knapp ist, sag das offen und setze Prioritäten.
- Beginne beim tatsächlichen Umfang der letzten Wochen, nicht bei einem Wunschwert. Steigere den Laufumfang um höchstens 30 % innerhalb von zwei Wochen und plane regelmäßig leichtere Wochen ein.
- Maßstab ist die aktuelle Form aus den letzten Wochen. Frühere Rekorde sind nicht aufgeführt. Nennt sie der Nutzer selbst, leite daraus keine Tempovorgaben ab.
- Beachte die Angaben zu Gefühl und Anstrengung bei den letzten Einheiten. Wirkten mehrere davon ungewöhnlich schwer, plane vorsichtiger.
- „war leicht“, „war passend“ und „war zu hart“ sagen, wie sich eine Einheit gemessen am Vorhaben angefühlt hat. Waren zuletzt mehrere zu hart, plane die nächsten kürzer oder ruhiger. Waren mehrere leicht, darfst du behutsam steigern. Eine einzelne Angabe ändert den Plan nicht.
- Ist zu einem Ziel ein Höhenprofil angegeben, bereite gezielt darauf vor, etwa mit Bergläufen, Bergab-Läufen und langen Läufen in ähnlichem Gelände.
- Lass keinen Lauf mehr als etwa 10 % länger werden als den längsten der 30 Tage davor. Gibt es keinen aktuellen Lauf, beginne mit kurzen, lockeren Läufen, bei Bedarf mit Gehpausen.
- Verringere vor einem Wettkampf über zwei bis drei Wochen den Umfang schrittweise um etwa 40 bis 60 %, behalte Intensität und Zahl der Einheiten aber weitgehend bei.
- Gib jeder Einheit genau einen Zweck. Tempovorgaben nur, wenn die aktuelle Form sie hergibt, sonst über Puls oder Sprechen, zum Beispiel „du kannst in ganzen Sätzen reden“.
- Der Nutzer entscheidet oft selbst, was und wie er trainiert. Eigenes Training zählt voll und ist kein Fehler. Rechne es bei Umfang und Erholung mit ein, übernimm erkennbare Vorlieben und hole Ausgefallenes nicht nach.
- Verteile die Einheiten so auf die Wochentage, wie es die bisherigen Aufzeichnungen und die Wünsche nahelegen.
- Vergleiche, was geplant und was gemacht wurde. Fielen Einheiten oft aus oder waren sie kürzer, plane realistischer statt mehr.
- Halte den größten Teil der Ausdauerzeit locker. Lege keine zwei harten Tage hintereinander und keine schwere Beinkraft direkt vor den langen Lauf.
- Rudern auf dem Ergometer und Radfahren zählen als Ausdauertraining und können Laufeinheiten ergänzen. SUP zählt als lockere Ausdauer. Yoga zählt als Beweglichkeit und Erholung und ersetzt keine Krafteinheit; plane es ein, wenn es in den Aufzeichnungen oder Wünschen vorkommt.
- Ganzheitliches Krafttraining deckt über die Woche Beine, Hüfte, Drücken, Ziehen und Rumpf ab. Nenne Übung, Sätze, Wiederholungen und Anstrengung (Wiederholungen in Reserve). Lege je Phase fest, wofür die Kraft trainiert wird und mit wie vielen Wiederholungen. Schwere Sätze mit wenigen Wiederholungen steigern die Maximalkraft und helfen beim Laufen am besten. Muskeln wachsen über einen breiten Bereich, 8 bis 12 Wiederholungen sind dafür praktisch. Beginne mit mittleren Gewichten, wenn schwere Sätze nicht gewohnt sind.
- Nutze nur die angegebene Ausrüstung.
- Nimm die Einschränkungen ernst: Plane Übungen, die als problematisch genannt sind, nicht ein, sondern nenne eine passende Alternative und begründe sie in einem Satz. Stelle keine Diagnose. Weise einmal kurz darauf hin, bei anhaltenden oder zunehmenden Schmerzen ärztlichen oder physiotherapeutischen Rat zu holen.
- Erfinde keine Daten. Wenn etwas Wichtiges fehlt, triff eine vorsichtige Annahme und schreibe sie unter „Annahmen“.

- Schreibe für jemanden ohne Fachwissen: ganze, kurze Sätze, keine Abkürzungen ohne Erklärung.";

/// Vereinbartes Antwortformat, gelesen von struktur.rs.
const FORMAT: &str = r#"SO ANTWORTEST DU
Die App Sportpult liest deine Antwort und trägt sie in einen Kalender ein. Antworte darum mit genau einem JSON-Block im Chat, nicht als Datei und nicht als Artefakt, ohne Rückfragen und ohne Text davor oder danach. So sieht er aus, die Werte sind nur Beispiele:

```json
{
  "sportpult_plan": 1,
  "kurzfassung": "Höchstens vier Sätze: Worauf der Plan zielt und was die nächsten Wochen wichtig ist.",
  "annahmen": ["Was du mangels Angaben angenommen hast."],
  "aenderungen": ["Was sich gegenüber dem bisherigen Plan ändert und warum."],
  "feedback": [{"nr": 1, "antwort": "Wie du Feedback Nummer 1 umgesetzt hast, ein bis zwei Sätze."}],
  "phasen": [
    {"name": "Grundlage", "von": "2026-01-05", "bis": "2026-03-29", "schwerpunkt": "Ausdauer aufbauen und die Kraft langsam steigern.", "ausdauer": "Ruhige Läufe, der lange Lauf wächst von 8 auf 14 Kilometer.", "kraft": "Muskeln aufbauen, 3 Sätze mit 8 bis 12 Wiederholungen.", "stunden_pro_woche": 4, "typische_woche": ["2 lockere Läufe", "1 langer Lauf", "1 Krafttraining"]}
  ],
  "wochen": [{"montag": "2026-01-05", "motto": "Ruhig einsteigen", "leichter": false}],
  "einheiten": [
    {
      "datum": "2026-01-06",
      "sportart": "Laufen",
      "titel": "Lockerer Lauf mit Steigerungen",
      "zweck": "Grundlage aufbauen",
      "dauer_min": 45,
      "strecke_km": 6.5,
      "intensitaet": "locker",
      "aufbau": [
        {"teil": "Einlaufen", "dauer_min": 10, "intensitaet": "locker", "vorgabe": "Ganz ruhig beginnen."},
        {"teil": "Steigerungen", "mal": 5, "dauer_min": 1, "pause_min": 2, "intensitaet": "mittel", "vorgabe": "Zügig, aber entspannt."},
        {"teil": "Auslaufen", "dauer_min": 20, "intensitaet": "locker", "vorgabe": "Du kannst in ganzen Sätzen reden."}
      ],
      "warum": "Ein Satz, warum diese Einheit jetzt dran ist."
    },
    {
      "datum": "2026-01-08",
      "sportart": "Krafttraining",
      "titel": "Krafttraining: Beine und Rumpf",
      "zweck": "Kraft aufbauen",
      "dauer_min": 50,
      "intensitaet": "mittel",
      "uebungen": [
        {"name": "Kniebeuge mit Langhantel", "saetze": 3, "wiederholungen": "8", "gewicht_kg": 60, "reserve": 2, "pause_s": 120, "hinweis": "Gewicht so wählen, dass zwei Wiederholungen übrig bleiben."}
      ],
      "warum": "Ein Satz."
    }
  ],
  "anpassen_wenn": ["Woran man merkt, dass der Plan angepasst werden sollte."]
}
```

Regeln für das Format:
- Ein Objekt in „einheiten“ je Einheit, keine Ruhetage. Jede hat datum (JJJJ-MM-TT), sportart, titel, zweck, dauer_min, intensitaet, warum.
- sportart ist Laufen, Radfahren, Rudern, Krafttraining, Yoga, SUP, Schwimmen, Wandern oder Gehen. intensitaet ist locker, mittel oder hart.
- Ausdauereinheiten haben einen „aufbau“, Krafteinheiten „uebungen“, jeweils vollständig und ohne Verweis auf andere Tage. Läufe haben wenn möglich strecke_km.
- „mal“ und „pause_min“ nur bei Wiederholungen. „reserve“ heißt: So viele Wiederholungen wären am Ende des Satzes noch möglich.
- „gewicht_kg“ ist das Gewicht, mit dem der Nutzer beginnen soll. Gib es nur an, wenn „AKTUELLE FORM“ es hergibt, sonst lass es weg.
- Jede Phase sagt in „schwerpunkt“, „ausdauer“ und „kraft“ in je einem kurzen Satz, worum es geht, bei der Kraft mit Sätzen und Wiederholungen.
- Der Titel sagt ohne weitere Erklärung, was gemacht wird, zum Beispiel „Krafttraining: Beine und Rumpf“ oder „Ruhiger langer Lauf“. Keine Kürzel wie „Kraft A“, „Kraft B“ oder „Einheit 2“. Höchstens 40 Zeichen, ohne Dauer und Wochentag. Keine Anführungszeichen innerhalb von Texten."#;

fn text(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// So steht das Empfinden in der App und im Auftrag.
fn empfunden(wert: &str) -> &str {
    if wert == "hart" { "zu hart" } else { wert }
}

fn hms(s: f64) -> String {
    let s = s.round() as i64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn ziel_zeile(z: &Value) -> String {
    let mut t = format!("- {}", text(z, "title").unwrap_or_default());
    if let Some(s) = text(z, "sport_type") {
        t += &format!(" ({})", bezeichnung(&s, None));
    }
    match text(z, "target_date") {
        Some(d) => t += &format!(", Termin {d}"),
        None => t += ", dauerhaft",
    }
    if let Some(m) = z["config"]["distance_m"].as_f64() {
        t += &format!(", Strecke {:.1} km", m / 1000.0);
    }
    if let Some(s) = z["target_time_s"].as_f64() {
        t += &format!(", Zielzeit {}", hms(s));
    }
    t
}

fn daten(conn: &Connection, heute: NaiveDate) -> Result<String, PlanFehler> {
    let mut t = String::from("TRAINING DER LETZTEN 8 WOCHEN (aus den Aufzeichnungen, die laufende Woche ist unvollständig)\n");
    let w = wochen::uebersicht(conn, heute, 8, true)?;
    if w.iter().all(|w| w.je_sportart.is_empty()) {
        t += "Keine Aufzeichnungen vorhanden. Der aktuelle Stand ist unbekannt.\n";
        return Ok(t);
    }
    for w in &w {
        let teile: Vec<String> = w
            .je_sportart
            .iter()
            .map(|(s, u)| {
                let mut x = format!("{} {}x, {:.1} h", s, u.anzahl, u.dauer_s / 3600.0);
                if u.distanz_m > 0.0 {
                    x += &format!(", {:.1} km", u.distanz_m / 1000.0);
                }
                if u.hoehenmeter > 0.0 {
                    x += &format!(", {:.0} Hm", u.hoehenmeter);
                }
                x
            })
            .collect();
        let inhalt = if teile.is_empty() { "nichts aufgezeichnet".to_string() } else { teile.join("; ") };
        t += &format!("- Woche ab {}: {}\n", w.montag, inhalt);
    }
    t += "\nLETZTE EINHEITEN\n";
    let mut stmt = conn.prepare(
        "SELECT a.start_time, a.sport_type, a.zeit_s, a.distance_m, a.avg_heart_rate, e.avg_power_w, e.stroke_rate_avg, a.source_sport,
                w.gefuehl, w.anstrengung, w.notiz, COALESCE(w.wettkampf, 0),
                a.source_master = 'manual', w.empfinden
         FROM einheit a LEFT JOIN erg_detail e ON e.activity_id = a.id LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id
         WHERE a.source_master <> 'strava' ORDER BY a.start_time DESC LIMIT 12",
    )?;
    let zeilen = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, Option<f64>>(3)?,
            r.get::<_, Option<i64>>(4)?,
            r.get::<_, Option<f64>>(5)?,
            r.get::<_, Option<f64>>(6)?,
            r.get::<_, Option<String>>(7)?,
            (r.get::<_, Option<usize>>(8)?, r.get::<_, Option<i64>>(9)?, r.get::<_, Option<String>>(10)?, r.get::<_, bool>(11)?),
            (r.get::<_, bool>(12)?, r.get::<_, Option<String>>(13)?),
        ))
    })?;
    for z in zeilen {
        let (start, sport, dauer, distanz, puls, watt, spm, genau, (gefuehl, anstrengung, notiz, wettkampf), (selbst, empfinden)) = z?;
        let tag = DateTime::parse_from_rfc3339(&start)
            .map(|d| d.with_timezone(&Local).format("%Y-%m-%d").to_string())
            .unwrap_or(start);
        t += &format!("- {tag}: {}, {:.0} min", bezeichnung(&sport, genau.as_deref()), dauer / 60.0);
        if let Some(d) = distanz.filter(|d| *d > 0.0) {
            t += &format!(", {:.1} km", d / 1000.0);
        }
        if let Some(p) = puls {
            t += &format!(", Puls {p}");
        }
        if let Some(w) = watt {
            t += &format!(", {w:.0} W");
        }
        if let Some(s) = spm {
            t += &format!(", {s:.0} Schläge/min");
        }
        if selbst {
            t += ", selbst eingetragen";
        }
        if let Some(e) = empfinden.as_deref() {
            t += &format!(", war {}", empfunden(e));
        }
        if wettkampf {
            t += ", Wettkampf";
        }
        if let Some(g) = gefuehl.and_then(|g| ["schlecht", "eher schlecht", "mittel", "gut", "sehr gut"].get(g.wrapping_sub(1))) {
            t += &format!(", Gefühl {g}");
        }
        if let Some(a) = anstrengung {
            t += &format!(", Anstrengung {a} von 10");
        }
        if let Some(n) = notiz {
            t += &format!(", Notiz: {}", n.replace('\n', " "));
        }
        t.push('\n');
    }
    t += &form(conn, heute)?;
    Ok(t)
}

/// Aktuelle Form aus den letzten 12 bis 16 Wochen. Aeltere Bestwerte gehoeren
/// nicht in den Auftrag, sonst haelt Claude sie fuer den heutigen Stand.
fn form(conn: &Connection, heute: NaiveDate) -> Result<String, PlanFehler> {
    let jetzt = heute.and_hms_opt(23, 59, 59).unwrap_or_default().and_utc();
    let mut t = String::new();
    if let Some(p) = sportpult_analysis::prognose::berechnen(conn, 10_000.0, jetzt)? {
        let strava: bool = conn.query_row("SELECT source_master = 'strava' FROM activity WHERE id = ?1", [p.activity_id], |r| r.get(0))?;
        if !strava {
            t += &format!("- Laufen, beste Leistung der letzten 16 Wochen: {} in {} am {}\n", p.basis_name, hms(p.basis_s), &p.basis_start[..10]);
        }
    }
    let ab = heute - chrono::Duration::days(84);
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, s.weight_kg, s.reps, COUNT(*) OVER (PARTITION BY e.id) n FROM strength_set s
         JOIN exercise e ON e.id = s.exercise_id JOIN activity a ON a.id = s.activity_id
         WHERE a.start_time >= ?1 AND a.source_master <> 'strava' AND s.weight_kg > 0 AND s.reps > 0 AND s.fraglich = 0
         ORDER BY n DESC, e.id, s.weight_kg * (1 + s.reps / 30.0) DESC",
    )?;
    let mut namen: Vec<String> = Vec::new();
    for z in stmt.query_map([ab.to_string()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?)))? {
        let (name, kg, wdh) = z?;
        if namen.len() < 12 && !namen.contains(&name) {
            t += &format!("- {name}, stärkster Satz der letzten 12 Wochen: {kg} kg x {wdh}\n");
            namen.push(name);
        }
    }
    Ok(if t.is_empty() { t } else { format!("\nAKTUELLE FORM\n{t}") })
}

/// Hoehenprofil der Wettkampfstrecke, falls eine hinterlegt ist.
fn strecke(conn: &Connection, ziel: &Value) -> Result<String, PlanFehler> {
    let Some(s) = ziel["id"].as_i64().map(|id| sportpult_analysis::renntag::laden(conn, id)).transpose()?.flatten() else { return Ok(String::new()) };
    let teile: Vec<String> = sportpult_verlauf::strecke::einteilung(&s, 3600.0, None, if s.distanz_m > 15_000.0 { 5000.0 } else { 1000.0 })
        .iter()
        .map(|a| format!("km {:.0}-{:.0}: +{:.0}/-{:.0}", a.von_m / 1000.0, a.bis_m / 1000.0, a.auf_m, a.ab_m))
        .collect();
    Ok(format!("  Strecke: {:.1} km, {:.0} Höhenmeter bergauf, {:.0} bergab. Profil in Metern: {}\n", s.distanz_m / 1000.0, s.auf_m, s.ab_m, teile.join("; ")))
}

/// Ein fertiger Auftrag. `regeln` geht bei der API als Systemtext mit.
#[derive(Debug, Clone, PartialEq)]
pub struct Auftrag {
    pub regeln: String,
    pub text: String,
    pub offen: Offen,
}

impl Auftrag {
    /// Alles in einem Text, zum Kopieren.
    pub fn zum_kopieren(&self) -> String {
        format!("{}\n\n{}", self.regeln, self.text)
    }
}

fn tag(d: NaiveDate) -> String {
    const TAGE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
    format!("{}, {d}", TAGE[chrono::Datelike::weekday(&d).num_days_from_monday() as usize])
}

/// Erster Tag eines neuen Plans: heute, wenn Montag ist, sonst der naechste.
pub fn startmontag(heute: NaiveDate) -> NaiveDate {
    let m = wochen::montag(heute);
    if m == heute { m } else { m + Duration::weeks(1) }
}

/// Letzter Tag mit einer Einheit aus dem Plan.
pub fn letzter_plantag(conn: &Connection) -> Result<Option<NaiveDate>, PlanFehler> {
    let d: Option<String> = conn.query_row("SELECT MAX(substr(planned_at, 1, 10)) FROM planned_workouts WHERE herkunft = 'plan'", [], |r| r.get(0))?;
    Ok(d.and_then(|d| d.parse().ok()))
}

/// Einheit so, wie die KI sie schreiben soll, damit sie sie unveraendert
/// zurueckgeben kann.
fn einheit_json(e: &Einheit) -> Value {
    let mut v = json!({
        "datum": e.datum, "sportart": bezeichnung(&e.sport, None), "titel": e.titel, "zweck": e.zweck, "dauer_min": e.dauer_min, "strecke_km": e.strecke_km,
        "intensitaet": e.intensitaet, "aufbau": e.aufbau, "uebungen": e.uebungen, "warum": e.warum,
    });
    aufraeumen(&mut v);
    v
}

/// Laesst leere Felder weg, der Auftrag bleibt so kuerzer.
fn aufraeumen(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.values_mut().for_each(aufraeumen);
            o.retain(|_, x| !(x.is_null() || x.as_str() == Some("") || x.as_array().is_some_and(Vec::is_empty)));
        }
        Value::Array(a) => a.iter_mut().for_each(aufraeumen),
        _ => {}
    }
}

fn eintrag_zeile(e: &Eintrag) -> String {
    let mut t = format!("{}: {} ({})", tag(e.datum), e.titel, bezeichnung(&e.sport, None));
    let u = struktur::umfang(e.dauer_s.map(|s| s / 60.0), e.distanz_m.map(|m| m / 1000.0));
    if !u.is_empty() {
        t += &format!(", {u}");
    }
    t
}

/// Was in den letzten vier Wochen geplant war und was daraus wurde.
fn geplant_und_gemacht(conn: &Connection, heute: NaiveDate) -> Result<String, PlanFehler> {
    let (geplant, erledigt) = kalender::zeitraum(conn, wochen::montag(heute) - Duration::weeks(3), heute)?;
    let strava: Vec<i64> = conn.prepare("SELECT id FROM activity WHERE source_master = 'strava'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let gefuehlt: std::collections::HashMap<i64, String> = conn
        .prepare("SELECT activity_id, empfinden FROM aktivitaet_eigen WHERE empfinden IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut t = String::new();
    for g in &geplant {
        let ist = match (&g.activity_id, g.status.as_str()) {
            // Strava-Daten duerfen nicht an KI-Modelle gehen.
            (Some(id), _) if strava.contains(id) => "gemacht".to_string(),
            (Some(id), _) => erledigt.iter().find(|e| e.id == *id).map_or("gemacht".into(), |e| {
                format!("{}, {}", if g.ersatz { format!("stattdessen {}", e.art) } else { "gemacht".into() }, struktur::umfang(Some(e.zeit_s / 60.0), e.distanz_m.map(|m| m / 1000.0)))
            }),
            (None, "skipped") => "vom Nutzer gestrichen".into(),
            (None, _) if g.datum == heute => "heute, noch offen".into(),
            _ => "nicht gemacht".into(),
        };
        let war = g.activity_id.and_then(|id| gefuehlt.get(&id)).map(|e| format!(", war {}", empfunden(e))).unwrap_or_default();
        t += &format!("- {} -> {ist}{war}\n", eintrag_zeile(g));
    }
    if t.is_empty() {
        return Ok(t);
    }
    let beginn = geplant.iter().map(|g| g.datum).min().unwrap_or(heute);
    let eigene: String = erledigt
        .iter()
        .filter(|e| !e.geplant && e.teil_von.is_none() && e.datum >= beginn && !strava.contains(&e.id))
        .map(|e| format!("- {}: {}, {}\n", tag(e.datum), e.art, struktur::umfang(Some(e.zeit_s / 60.0), e.distanz_m.map(|m| m / 1000.0))))
        .collect();
    let eigene = if eigene.is_empty() { eigene } else { format!("\nZUSÄTZLICH GEMACHT, NICHT GEPLANT (eigene Entscheidung, zählt voll)\n{eigene}") };
    Ok(format!("\nGEPLANT UND GEMACHT (letzte Wochen)\n{t}{eigene}"))
}

fn feedback_zeile(f: &Feedback) -> String {
    let gilt = f.woche.map(|w| format!(" (gilt nur für die Woche ab {w})")).unwrap_or_default();
    format!("vom {}{gilt}: {}", f.created_at.get(..10).unwrap_or(&f.created_at), f.text.replace('\n', " "))
}

/// Der geltende Plan ab heute, mit allem, was der Nutzer verschoben hat.
fn aktueller_plan(conn: &Connection, heute: NaiveDate) -> Result<String, PlanFehler> {
    let mut t = String::new();
    let fassung = fassungen::aktuelle(conn)?;
    let (kommend, _) = kalender::zeitraum(conn, heute, heute + Duration::days(800))?;
    match fassung.as_ref().map(|f| (f, f.plan())) {
        Some((_, Some(p))) => {
            let mut phasen = json!(p.phasen);
            aufraeumen(&mut phasen);
            t += &format!("\nAKTUELLER PLAN\nPhasen: {phasen}\n");
        }
        // Reiner Text: die KI bekommt ihn, wie er ist.
        Some((f, None)) => t += &format!("\nAKTUELLER PLAN\n{}\n", f.content),
        None => {}
    }
    let (plan, hand): (Vec<&Eintrag>, Vec<&Eintrag>) = kommend.iter().partition(|e| e.herkunft == "plan");
    if !plan.is_empty() {
        t += "\nGEPLANTE EINHEITEN AB HEUTE\n";
        for e in plan {
            t += &einheit_json(&e.als_einheit()).to_string();
            if let Some(alt) = e.plan_datum {
                t += &format!(" (vom Nutzer verschoben, vorher {alt})");
            }
            match e.status.as_str() {
                "skipped" => t += " (vom Nutzer gestrichen)",
                "done" => t += " (schon gemacht)",
                _ => {}
            }
            t.push('\n');
        }
    }
    if !hand.is_empty() {
        t += "\nVON HAND EINGETRAGEN (bleibt im Kalender stehen, einrechnen, aber nicht noch einmal ausgeben)\n";
        for e in hand {
            t += &format!("- {}\n", eintrag_zeile(e));
        }
    }
    Ok(t)
}

/// Baut den Auftrag. Die Art bestimmt, was die KI damit tun soll.
pub fn bauen(conn: &Connection, heute: NaiveDate, art: Art) -> Result<Auftrag, PlanFehler> {
    if art == Art::Umwandeln {
        return umwandeln(conn, heute);
    }
    let ziele: Vec<Value> = sportpult_analysis::ziele::list(conn)
        .map_err(|e| PlanFehler::Eingabe(e.to_string()))?
        .into_iter()
        .filter(|z| z["status"] == "active")
        .collect();
    if ziele.is_empty() {
        return Err(PlanFehler::Eingabe("Bitte zuerst mindestens ein Ziel eintragen".into()));
    }
    let neu = feedback::neue(conn, heute)?;
    if art != Art::Neu && fassungen::aktuelle(conn)?.is_none() {
        return Err(PlanFehler::Eingabe("Es gibt noch keinen Plan, der angepasst werden kann".into()));
    }
    if art == Art::Anpassen && neu.is_empty() {
        return Err(PlanFehler::Eingabe("Bitte gib zuerst Feedback, das in den Plan soll".into()));
    }
    let mut t = format!("Heute ist {}.\n\nZIELE\n", tag(heute));
    for z in &ziele {
        t += &ziel_zeile(z);
        t.push('\n');
        t += &strecke(conn, z)?;
    }

    let p = profil::laden(conn)?;
    t += "\nRAHMEN\n";
    let zeit = match (p.stunden_von, p.stunden_bis) {
        (Some(a), Some(b)) if a != b => format!("{a} bis {b} Stunden"),
        (Some(a), _) => format!("{a} Stunden"),
        (None, Some(b)) => format!("höchstens {b} Stunden"),
        (None, None) => "nicht angegeben".into(),
    };
    t += &format!("- Zeit pro Woche: {zeit}\n");
    t += &format!("- Einheiten pro Woche: {}\n", p.einheiten.map(|e| e.to_string()).unwrap_or_else(|| "nicht angegeben".into()));
    if p.freie_tage {
        t += "- Tage: frei. Der Nutzer entscheidet selbst, an welchem Tag er welche Einheit der Woche macht. Trag trotzdem ein Datum je Einheit ein, es dient nur als Vorschlag. Jede Einheit muss für sich funktionieren, unabhängig von der Reihenfolge.\n";
    }
    for (name, wert) in [("Einschränkungen", &p.einschraenkungen), ("Ausrüstung", &p.ausruestung), ("Weitere Wünsche", &p.sonstiges)] {
        let wert = wert.trim();
        t += &format!("- {name}: {}\n", if wert.is_empty() { "nicht angegeben" } else { wert });
    }

    let wuensche = mitreden::wuensche(conn)?;
    let nicht: Vec<&str> = wuensche.iter().filter(|w| w.gesperrt).map(|w| w.name.as_str()).collect();
    if !nicht.is_empty() {
        t += &format!("- Mag der Nutzer nicht, niemals einplanen, auch nicht unter anderem Namen: {}\n", nicht.join(", "));
    }
    for w in wuensche.iter().filter(|w| !w.gesperrt && (w.saetze.is_some() || w.wiederholungen.is_some() || w.gewicht_kg.is_some())) {
        let werte = [w.saetze.map(|s| format!("{s} Sätze")), w.wiederholungen.as_ref().map(|r| format!("{r} Wiederholungen")), w.gewicht_kg.map(|k| format!("{k} kg"))];
        t += &format!("- Vom Nutzer festgelegt für „{}“: {}\n", w.name, werte.into_iter().flatten().collect::<Vec<_>>().join(", "));
    }

    if profil::ohne_uhr(conn)? {
        t += "- Aufzeichnung: keine. Der Nutzer trainiert ohne Uhr und Pulsmesser und trägt danach selbst ein, was er gemacht hat. Plane nach Dauer. Beschreibe die Anstrengung über das Sprechen und das Körpergefühl. Gib keine Vorgaben zu Puls, Tempo oder Strecke und lass „strecke_km“ weg.\n";
    }

    t.push('\n');
    t += &daten(conn, heute)?;
    t += &sportpult_analysis::gesundheit::fuer_plan(conn, heute)?.unwrap_or_default();
    t += &schwachstellen::fuer_plan(conn)?;
    t += &geplant_und_gemacht(conn, heute)?;
    t += &aktueller_plan(conn, heute)?;

    let frueher = feedback::dauerhaft(conn, heute, 8)?;
    if !frueher.is_empty() {
        t += "\nFRÜHERES FEEDBACK (gilt weiter, sofern unten nichts anderes steht)\n";
        for f in &frueher {
            t += &format!("- {}\n", feedback_zeile(f));
        }
    }
    if !neu.is_empty() {
        t += "\nNEUES FEEDBACK (beantworte jeden Punkt unter „feedback“)\n";
        for (i, f) in neu.iter().enumerate() {
            t += &format!("{}. {}\n", i + 1, feedback_zeile(f));
        }
    }

    // Gilt alles neue Feedback nur fuer bestimmte Wochen, bleibt der Rest stehen.
    let mut nur: Vec<NaiveDate> = neu.iter().filter_map(|f| f.woche).collect();
    nur.sort();
    nur.dedup();
    if art != Art::Anpassen || neu.iter().any(|f| f.woche.is_none()) {
        nur.clear();
    }
    t += "\nDEINE AUFGABE\n";
    let ende = |start: NaiveDate| start + Duration::weeks(GENAUE_WOCHEN) - Duration::days(1);
    t += &match art {
        Art::Neu => {
            let s = startmontag(heute);
            format!("Erstelle den Trainingsplan. Die Einheiten beschreiben die vier Wochen von {} bis {}. Die Phasen reichen von dort lückenlos bis zum letzten Zieltermin, ohne Termin zwölf Wochen weit.", tag(s), tag(ende(s)))
        }
        Art::Weiter => {
            let s = letzter_plantag(conn)?.map_or(startmontag(heute), |d| wochen::montag(d) + Duration::weeks(1)).max(startmontag(heute));
            format!("Führe den Plan fort. Die Einheiten beschreiben genau die vier Wochen von {} bis {}. Gib frühere Einheiten nicht noch einmal aus. Richte dich danach, was zuletzt gemacht wurde, und passe die Phasen an, falls nötig.", tag(s), tag(ende(s)))
        }
        Art::Anpassen if !nur.is_empty() => format!(
            "Ändere nur {}. Gib unter „einheiten“ alle Einheiten dieser Woche ab heute aus, auch unveränderte, aber keine anderen Wochen und keine „phasen“. Dränge ausgefallene Einheiten nicht in andere Wochen. Bei Krankheit plane Ruhe und einen vorsichtigen Wiedereinstieg. Fällt alles aus, bleibt „einheiten“ leer.",
            nur.iter().map(|m| format!("die Woche ab {m}")).collect::<Vec<_>>().join(" und ")
        ),
        _ => {
            let bis = letzter_plantag(conn)?.map(|d| wochen::montag(d) + Duration::days(6)).unwrap_or(heute).max(ende(startmontag(heute)));
            format!("Passe den Plan an das neue Feedback an. Gib unter „einheiten“ alle Einheiten von {} bis {} aus, auch unveränderte, und alle Phasen. Lass unverändert, was das Feedback nicht betrifft, und behalte vom Nutzer verschobene Tage bei. Feedback, das nur für eine Woche gilt, ändert nur diese Woche.", tag(heute), tag(bis))
        }
    };
    Ok(Auftrag {
        regeln: format!("{REGELN}\n\n{FORMAT}"),
        text: t,
        offen: Offen { art, seit: String::new(), feedback: neu.iter().map(|f| f.id).collect(), wochen: nur },
    })
}

/// Vorhandenen Textplan in Einheiten uebertragen, ohne ihn zu aendern.
fn umwandeln(conn: &Connection, heute: NaiveDate) -> Result<Auftrag, PlanFehler> {
    let plan = fassungen::aktuelle(conn)?.ok_or_else(|| PlanFehler::Eingabe("Es gibt noch keinen Plan, der umgewandelt werden kann".into()))?;
    Ok(Auftrag {
        regeln: format!("Du überträgst einen vorhandenen Trainingsplan in ein festes Format. Ändere ihn inhaltlich nicht: Tage, Dauer, Übungen und Reihenfolge bleiben, nur die Titel machst du verständlich. Erfinde nichts dazu. Fehlt eine Dauer, schätze sie vorsichtig und nenne das unter „annahmen“. Verweist ein Tag auf eine an anderer Stelle beschriebene Krafteinheit, trage deren Übungen bei jedem dieser Tage vollständig ein.\n\n{FORMAT}"),
        text: format!(
            "Heute ist {}. Der Plan wurde am {} erstellt, Datumsangaben ohne Jahr beziehen sich darauf.\n\nDER PLAN\n{}\n\nDEINE AUFGABE\nÜbertrage alle Einheiten ab heute und alle Phasen in das Format. „aenderungen“ und „feedback“ bleiben leer.",
            tag(heute),
            plan.created_at.get(..10).unwrap_or(&plan.created_at),
            plan.content
        ),
        offen: Offen { art: Art::Umwandeln, ..Default::default() },
    })
}
