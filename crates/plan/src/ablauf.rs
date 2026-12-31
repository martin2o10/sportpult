//! Vom Auftrag zur neuen Fassung: merkt sich den offenen Auftrag, prueft die
//! Antwort und traegt sie ein. Alles, was die Oberflaeche dafuer braucht.

use chrono::{Duration, Local, NaiveDate};
use serde::Serialize;
use serde_json::{json, Value};
use sportpult_core::rusqlite::Connection;

use crate::auftrag::{self, Auftrag};
use crate::feedback::{self, Art, Offen};
use crate::kalender::{self, Aenderung};
use crate::struktur::{self, Einheit, Plan};
use crate::wochen::montag;
use crate::{fassungen, klartext, profil, pruefen, woche, PlanFehler};

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Ergebnis {
    pub gespeichert: bool,
    pub id: Option<i64>,
    /// Einheiten, die im Kalender stehen oder stehen koennten.
    pub einheiten: usize,
    pub fehler: Vec<String>,
    /// Nachricht an die KI, damit sie die Antwort berichtigt.
    pub korrektur: Option<String>,
}

/// Baut den Auftrag und merkt ihn als offen, bis die Antwort da ist.
pub fn beginnen(conn: &Connection, heute: NaiveDate, art: Art) -> Result<Auftrag, PlanFehler> {
    let mut a = auftrag::bauen(conn, heute, art)?;
    a.offen.seit = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    feedback::offen_merken(conn, Some(&a.offen))?;
    Ok(a)
}

fn abgelehnt(fehler: Vec<String>, einheiten: usize) -> Ergebnis {
    let korrektur = format!(
        "Die App konnte deine Antwort nicht vollständig lesen:\n{}\nBitte schicke den ganzen Plan noch einmal als einen vollständigen JSON-Block im vereinbarten Format, direkt im Chat und ohne Text davor oder danach.",
        fehler.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n")
    );
    Ergebnis { einheiten, fehler, korrektur: Some(korrektur), ..Default::default() }
}

/// Uebernimmt die Antwort der KI. Fehlt etwas, wird nichts gespeichert, ausser
/// mit `trotzdem`: dann gilt, was lesbar ist.
pub fn antwort(conn: &Connection, text: &str, origin: &str, trotzdem: bool, heute: NaiveDate) -> Result<Ergebnis, PlanFehler> {
    let offen = feedback::offen(conn)?.unwrap_or_default();
    let gelesen = match struktur::lesen(text, heute, !offen.wochen.is_empty()) {
        Ok(g) => g,
        Err(e) => return Ok(abgelehnt(vec![e], 0)),
    };
    let gilt = |e: &&Einheit| e.datum >= heute && (offen.wochen.is_empty() || offen.wochen.contains(&montag(e.datum)));
    let brauchbar = gelesen.plan.einheiten.iter().filter(gilt).count();
    if brauchbar == 0 && !gelesen.plan.einheiten.is_empty() {
        let grund = if offen.wochen.is_empty() {
            "Alle Einheiten liegen in der Vergangenheit. Vielleicht ist das eine ältere Antwort."
        } else {
            "Die Antwort enthält keine Einheit für die Woche, um die es ging."
        };
        return Ok(abgelehnt(vec![grund.into()], 0));
    }
    if !gelesen.fehler.is_empty() && !trotzdem {
        return Ok(abgelehnt(gelesen.fehler, brauchbar));
    }
    let id = ablegen(conn, text, origin, gelesen.plan, &offen, heute)?;
    Ok(Ergebnis { gespeichert: true, id: Some(id), einheiten: brauchbar, ..Default::default() })
}

/// Speichert die Fassung, aendert den Kalender und schliesst den Auftrag, ganz
/// oder gar nicht.
fn ablegen(conn: &Connection, text: &str, origin: &str, neu: Plan, offen: &Offen, heute: NaiveDate) -> Result<i64, PlanFehler> {
    conn.execute_batch("SAVEPOINT plan_ablegen")?;
    let r = (|| {
        let alt = fassungen::aktuelle(conn)?.and_then(|f| f.plan());
        let alles = feedback::alle(conn)?;
        let betroffen: Vec<_> = offen.feedback.iter().map(|id| alles.iter().find(|f| f.id == *id)).collect();
        let feedbacktext = betroffen.iter().flatten().map(|f| f.text.as_str()).collect::<Vec<_>>().join("\n");
        let id = fassungen::speichern(conn, text, origin, Some(&feedbacktext))?;
        let aenderungen = kalender::uebernehmen(conn, &neu.einheiten, &offen.wochen, heute)?;
        for (i, f) in betroffen.iter().enumerate() {
            if let Some(f) = f {
                let antwort = neu.feedback.iter().find(|a| a.nr == i + 1).map(|a| a.antwort.as_str());
                feedback::erledigen(conn, f.id, id, antwort)?;
            }
        }
        fassungen::struktur_setzen(conn, id, &verbinden(alt, neu, offen, heute), &aenderungen)?;
        feedback::offen_merken(conn, None)?;
        Ok(id)
    })();
    conn.execute_batch(if r.is_ok() { "RELEASE plan_ablegen" } else { "ROLLBACK TO plan_ablegen; RELEASE plan_ablegen" })?;
    r
}

/// Der geltende Gesamtplan: Was die Antwort nicht betrifft, kommt aus dem alten.
fn verbinden(alt: Option<Plan>, mut neu: Plan, offen: &Offen, heute: NaiveDate) -> Plan {
    let Some(alt) = alt.filter(|_| offen.art != Art::Neu) else { return neu };
    let ab = neu.einheiten.iter().map(|e| e.datum).min().unwrap_or(heute).max(heute);
    let ersetzt = |d: NaiveDate| if offen.wochen.is_empty() { d >= ab } else { d >= heute && offen.wochen.contains(&montag(d)) };
    neu.einheiten.retain(|e| ersetzt(e.datum));
    neu.einheiten.extend(alt.einheiten.into_iter().filter(|e| !ersetzt(e.datum)));
    neu.einheiten.sort_by_key(|e| e.datum);
    if !offen.wochen.is_empty() || neu.phasen.is_empty() {
        neu.phasen = alt.phasen;
    }
    if !offen.wochen.is_empty() || neu.kurzfassung.is_empty() {
        neu.kurzfassung = alt.kurzfassung;
    }
    for w in alt.wochen {
        if !neu.wochen.iter().any(|n| n.montag == w.montag) {
            neu.wochen.push(w);
        }
    }
    for (n, a) in [(&mut neu.annahmen, alt.annahmen), (&mut neu.anpassen_wenn, alt.anpassen_wenn)] {
        if n.is_empty() {
            *n = a;
        }
    }
    neu
}

/// Ein fertiger Plan von anderswo: der Text bleibt, Zeilen mit Tag und
/// Sportart kommen in den Kalender.
///
/// Steht darin eine Antwort der KI im vereinbarten Format, gilt sie als solche.
pub fn eigener(conn: &Connection, text: &str, heute: NaiveDate) -> Result<Ergebnis, PlanFehler> {
    if struktur::im_format(text) {
        return antwort(conn, text, "eingefuegt", false, heute);
    }
    let einheiten = struktur::nur_text(text, heute);
    let n = einheiten.iter().filter(|e| e.datum >= heute).count();
    if n == 0 {
        let id = fassungen::speichern(conn, text, "eingefuegt", None)?;
        return Ok(Ergebnis { gespeichert: true, id: Some(id), ..Default::default() });
    }
    let id = ablegen(conn, text, "eingefuegt", Plan { einheiten, ..Default::default() }, &Offen::default(), heute)?;
    Ok(Ergebnis { gespeichert: true, id: Some(id), einheiten: n, ..Default::default() })
}

/// Macht eine fruehere Fassung wieder zur geltenden.
pub fn wiederverwenden(conn: &Connection, id: i64, heute: NaiveDate) -> Result<Ergebnis, PlanFehler> {
    let f = fassungen::eine(conn, id)?.ok_or_else(|| PlanFehler::Eingabe("Diese Fassung gibt es nicht mehr".into()))?;
    let Some(plan) = f.plan() else { return eigener(conn, &f.content, heute) };
    let n = plan.einheiten.iter().filter(|e| e.datum >= heute).count();
    if n == 0 {
        return Err(PlanFehler::Eingabe("Alle Einheiten dieser Fassung liegen in der Vergangenheit".into()));
    }
    let id = ablegen(conn, &f.content, &f.origin, plan, &Offen::default(), heute)?;
    Ok(Ergebnis { gespeichert: true, id: Some(id), einheiten: n, ..Default::default() })
}

/// Alles fuer die Seite "Mein Plan" ausser Zielen, Profil und Kalendertagen.
pub fn stand(conn: &Connection, heute: NaiveDate) -> Result<Value, PlanFehler> {
    let alle = fassungen::alle(conn)?;
    let aktuell = alle.first();
    let plan = aktuell.and_then(|f| f.plan());
    let letzter = auftrag::letzter_plantag(conn)?;
    let (kommend, _) = kalender::zeitraum(conn, heute, heute + Duration::days(120))?;
    // Ein Textplan hat keine Phasen als Daten, oft aber im Text.
    let mut abschnitte = plan.as_ref().map(|p| p.phasen.clone()).unwrap_or_default();
    if let Some(f) = aktuell.filter(|f| abschnitte.is_empty() && !struktur::im_format(&f.content)) {
        abschnitte = klartext::phasen(&f.content, erstellt(&f.created_at).unwrap_or(heute));
    }
    klartext::kraft_nachtragen(&mut abschnitte, &kommend, heute);
    let (_, gelaufen) = kalender::zeitraum(conn, heute - Duration::days(30), heute)?;
    // Bis 0.6.0 landete eine Antwort der KI unter "Eigenen Plan einfuegen" als blosser Text.
    let ist_antwort = plan.is_none() && aktuell.is_some_and(|f| struktur::im_format(&f.content));
    let aus_text = match aktuell {
        Some(f) if plan.is_none() && !ist_antwort => struktur::nur_text(&f.content, erstellt(&f.created_at).unwrap_or(heute)).iter().filter(|e| e.datum >= heute).count(),
        _ => 0,
    };
    Ok(json!({
        "plan": aktuell.map(|f| json!({
            "id": f.id, "created_at": f.created_at, "origin": f.origin, "in_einheiten": plan.is_some(),
            "aenderungen": f.aenderungen.as_deref().and_then(|a| serde_json::from_str::<Vec<Aenderung>>(a).ok()).unwrap_or_default(),
            "struktur": plan.as_ref().map(|p| json!({
                "kurzfassung": p.kurzfassung, "annahmen": p.annahmen, "aenderungen": p.aenderungen, "phasen": p.phasen, "wochen": p.wochen, "anpassen_wenn": p.anpassen_wenn,
            })),
        })),
        "abschnitte": abschnitte,
        "woche": woche::stand(conn, heute)?,
        "aus_text": aus_text,
        "ist_antwort": ist_antwort,
        "letzter_tag": letzter,
        "feedback": feedback::alle(conn)?,
        "offen": feedback::offen(conn)?,
        "hinweise": pruefen::pruefen(&kommend, &gelaufen, &profil::laden(conn)?),
        "fassungen": alle.iter().map(|f| json!({"id": f.id, "created_at": f.created_at, "origin": f.origin, "feedback": f.feedback, "text": f.als_text()})).collect::<Vec<_>>(),
    }))
}

fn erstellt(iso: &str) -> Option<NaiveDate> {
    Some(chrono::DateTime::parse_from_rfc3339(iso).ok()?.with_timezone(&Local).date_naive())
}
