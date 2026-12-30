//! Baut den Auftrag fuer den Trainingsplan aus Zielen, Profil und Daten.
//! Derselbe Text geht an die Claude-API und in die Zwischenablage.

use chrono::{DateTime, Local, NaiveDate};
use serde_json::Value;
use sportpult_core::rusqlite::Connection;
use sportpult_core::sportart::bezeichnung;

use crate::{fassungen, profil, wochen, PlanFehler};

/// Regeln fuer den Plan. Fachliche Grundlage: docs/sportwissen.md.
pub const REGELN: &str = "\
Du bist ein erfahrener Ausdauer- und Krafttrainer und schreibst einen persönlichen Trainingsplan auf Deutsch.

So arbeitest du:
- Richte den Plan nach den Zielen, dem Zeitrahmen und der Zahl der Einheiten. Überschreite beides nicht. Wenn der Rahmen für ein Ziel knapp ist, sag das offen und setze Prioritäten.
- Beginne beim tatsächlichen Umfang der letzten Wochen, nicht bei einem Wunschwert. Steigere den Laufumfang um höchstens 30 % innerhalb von zwei Wochen und plane regelmäßig leichtere Wochen ein.
- Halte den größten Teil der Ausdauerzeit locker. Lege keine zwei harten Tage hintereinander und keine schwere Beinkraft direkt vor den langen Lauf.
- Rudern auf dem Ergometer und Radfahren zählen als Ausdauertraining und können Laufeinheiten ergänzen. SUP zählt als lockere Ausdauer. Yoga zählt als Beweglichkeit und Erholung und ersetzt keine Krafteinheit; plane es ein, wenn es in den Aufzeichnungen oder Wünschen vorkommt.
- Ganzheitliches Krafttraining deckt über die Woche Beine, Hüfte, Drücken, Ziehen und Rumpf ab. Nenne Übung, Sätze, Wiederholungen und Anstrengung (Wiederholungen in Reserve).
- Nutze nur die angegebene Ausrüstung.
- Nimm die Einschränkungen ernst: Plane Übungen, die als problematisch genannt sind, nicht ein, sondern nenne eine passende Alternative und begründe sie in einem Satz. Stelle keine Diagnose. Weise einmal kurz darauf hin, bei anhaltenden oder zunehmenden Schmerzen ärztlichen oder physiotherapeutischen Rat zu holen.
- Erfinde keine Daten. Wenn etwas Wichtiges fehlt, triff eine vorsichtige Annahme und schreibe sie unter „Annahmen“.

Aufbau:
1. Kurzfassung in höchstens fünf Sätzen, mit den Annahmen.
2. Weg zum Ziel: die Phasen bis zum Zieltermin mit Zeitraum und Schwerpunkt, je ein bis zwei Sätze.
3. Die nächsten vier Wochen, Woche für Woche ab dem genannten Startmontag. Je Einheit eine Zeile mit Wochentag, Art, Dauer, Intensität und Inhalt.
4. Die Krafteinheiten im Detail, einmal ausgeschrieben.
5. Woran man merkt, dass angepasst werden sollte.

Schreibe reinen Text ohne Markdown-Zeichen und ohne Tabellen. Überschriften stehen allein in einer Zeile. Gib nur den Plan aus, keine Einleitung und keine Rückfragen.";

fn text(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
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
        "SELECT a.start_time, a.sport_type, a.duration_s, a.distance_m, a.avg_heart_rate, e.avg_power_w, e.stroke_rate_avg, a.source_sport
         FROM activity a LEFT JOIN erg_detail e ON e.activity_id = a.id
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
        ))
    })?;
    for z in zeilen {
        let (start, sport, dauer, distanz, puls, watt, spm, genau) = z?;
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
        t.push('\n');
    }
    Ok(t)
}

/// Kennzeichnet eine Rueckmeldung, die nur fuer eine Woche gilt.
const NUR_WOCHE: &str = "Nur für die Woche ab ";

/// Text einer Ausnahme, so wie er mit der Planfassung gespeichert wird.
pub fn nur_woche(montag: NaiveDate, text: &str) -> String {
    format!("{NUR_WOCHE}{montag}: {}", text.trim())
}

/// Montag der Ausnahme, falls die Rueckmeldung eine ist.
fn ausnahme_montag(f: &str) -> Option<NaiveDate> {
    f.strip_prefix(NUR_WOCHE)?.get(..10)?.parse().ok()
}

/// Auftrag ohne die Regeln. Mit `feedback` wird der aktuelle Plan angepasst,
/// ohne entsteht ein neuer.
pub fn bauen(conn: &Connection, heute: NaiveDate, feedback: Option<&str>) -> Result<String, PlanFehler> {
    let ziele: Vec<Value> = sportpult_analysis::ziele::list(conn)
        .map_err(|e| PlanFehler::Eingabe(e.to_string()))?
        .into_iter()
        .filter(|z| z["status"] == "active")
        .collect();
    if ziele.is_empty() {
        return Err(PlanFehler::Eingabe("Bitte zuerst mindestens ein Ziel eintragen".into()));
    }
    let start = wochen::montag(heute) + chrono::Duration::weeks(1);
    let mut t = format!("Heute ist {heute}. Der Plan beginnt am Montag, {start}.\n\nZIELE\n");
    for z in &ziele {
        t += &ziel_zeile(z);
        t.push('\n');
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
    t += &format!(
        "- Einheiten pro Woche: {}\n",
        p.einheiten.map(|e| e.to_string()).unwrap_or_else(|| "nicht angegeben".into())
    );
    for (name, wert) in [
        ("Einschränkungen", &p.einschraenkungen),
        ("Ausrüstung", &p.ausruestung),
        ("Weitere Wünsche", &p.sonstiges),
    ] {
        let wert = wert.trim();
        t += &format!("- {name}: {}\n", if wert.is_empty() { "nicht angegeben" } else { wert });
    }

    t.push('\n');
    t += &daten(conn, heute)?;

    // Ausnahmen vergangener Wochen gelten nicht weiter.
    let mut frueher = fassungen::rueckmeldungen(conn, 5)?;
    frueher.retain(|f| ausnahme_montag(f).map_or(true, |m| m >= wochen::montag(heute)));
    if !frueher.is_empty() {
        t += "\nFRÜHERE RÜCKMELDUNGEN (gelten weiter, sofern unten nichts anderes steht)\n";
        for f in &frueher {
            t += &format!("- {f}\n");
        }
    }
    if let Some(f) = feedback.map(str::trim).filter(|f| !f.is_empty()) {
        let plan = fassungen::aktuelle(conn)?
            .ok_or_else(|| PlanFehler::Eingabe("Es gibt noch keinen Plan, der angepasst werden kann".into()))?;
        t += &format!("\nAKTUELLER PLAN\n{}\n\nNEUE RÜCKMELDUNG\n{f}\n\n", plan.content);
        if let Some(m) = ausnahme_montag(f) {
            t += &format!("Ändere nur die Woche ab {m} und lass alle anderen Wochen wörtlich unverändert, es sei denn, die Belastung direkt danach wäre sonst zu hoch. Dränge ausgefallene Einheiten nicht in andere Wochen. Bei Krankheit plane Ruhe und einen vorsichtigen Wiedereinstieg. Der Rahmen oben gilt danach wieder. Fehlt diese Woche im Plan, stelle sie voran. Gib den vollständigen Plan aus und nenne in der Kurzfassung, was sich geändert hat.");
            return Ok(t);
        }
        t += "Passe den aktuellen Plan an die neue Rückmeldung an. Lass unverändert, was davon nicht betroffen ist, und gib den vollständigen Plan aus. Nenne in der Kurzfassung, was sich geändert hat.";
    } else {
        t += "\nErstelle den Trainingsplan.";
    }
    Ok(t)
}

/// Kompletter Text zum Kopieren nach claude.ai.
pub fn zum_kopieren(auftrag: &str) -> String {
    format!("{REGELN}\n\n{auftrag}")
}
