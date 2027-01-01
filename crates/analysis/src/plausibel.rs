//! Erkennt Werte, die nicht zu den ueblichen des Nutzers passen, etwa einen
//! Tippfehler beim Gewicht, und haelt seine Antworten fest. Die Grenzen sind
//! eigene Festlegungen, keine Sportregeln: lieber etwas uebersehen als staendig
//! fragen. Nur nach oben, denn nur das verfaelscht Bestleistungen.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};
use sportpult_core::rusqlite::{params, Connection, Error, OptionalExtension};
use sportpult_core::sportart::bezeichnung;

use crate::ziele::ZielFehler;

/// So viele andere Werte braucht es, bevor ein Vergleich etwas sagt.
const SAETZE_MIN: usize = 5;
const EINHEITEN_MIN: usize = 10;

struct Fund {
    id: i64,
    art: &'static str,
    satz: i64,
    wert: f64,
    auffaellig: f64,
    vergleich: Option<f64>,
}

fn gleich(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * a.abs().max(1.0)
}

fn feld(art: &str) -> &'static str {
    match art {
        "gewicht" => "weight_kg",
        "wiederholungen" => "reps",
        "dauer" => "duration_s",
        "hoehenmeter" => "elevation_gain_m",
        "puls" => "avg_heart_rate",
        "puls_max" => "max_heart_rate",
        _ => "distance_m", // strecke und tempo
    }
}

fn im_satz(art: &str) -> bool {
    matches!(art, "gewicht" | "wiederholungen")
}

fn lesen(conn: &Connection, id: i64, art: &str, satz: i64) -> Result<Option<f64>, Error> {
    let f = feld(art);
    let r = if im_satz(art) {
        conn.query_row(&format!("SELECT {f} FROM strength_set WHERE activity_id = ?1 AND set_number = ?2"), [id, satz], |r| r.get(0))
    } else {
        conn.query_row(&format!("SELECT {f} FROM activity WHERE id = ?1"), [id], |r| r.get(0))
    };
    Ok(r.optional()?.flatten())
}

fn setzen(conn: &Connection, id: i64, art: &str, satz: i64, wert: f64) -> Result<(), Error> {
    let f = feld(art);
    // Ganze Zahlen bleiben ganze Zahlen, sonst lassen sie sich nicht mehr lesen.
    let w = if matches!(art, "wiederholungen" | "puls" | "puls_max") { format!("{}", wert.round() as i64) } else { format!("{wert:?}") };
    if im_satz(art) {
        conn.execute(&format!("UPDATE strength_set SET {f} = {w} WHERE activity_id = ?1 AND set_number = ?2"), [id, satz])?;
    } else {
        conn.execute(&format!("UPDATE activity SET {f} = {w} WHERE id = ?1"), [id])?;
    }
    Ok(())
}

/// Nach jedem Abgleich: Korrekturen wieder eintragen, Neues finden, Erledigtes
/// vergessen. Liefert die Aktivitaeten, bei denen jetzt etwas anderes gilt.
pub fn pruefen(conn: &Connection) -> Result<Vec<i64>, Error> {
    let tx = conn.unchecked_transaction()?;
    let mut anders = BTreeSet::new();
    type Zeile = (i64, i64, String, i64, f64, Option<String>, Option<f64>);
    let zeilen: Vec<Zeile> = tx
        .prepare("SELECT id, activity_id, art, satz, wert, antwort, neu FROM plausibel")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<Result<_, _>>()?;
    for (nr, id, art, satz, wert, antwort, neu) in zeilen {
        let jetzt = lesen(&tx, id, &art, satz)?;
        let korrigiert = neu.filter(|_| antwort.as_deref() == Some("korrigiert"));
        match (jetzt, korrigiert) {
            (Some(j), Some(n)) if gleich(j, n) => {}
            (Some(j), Some(n)) if gleich(j, wert) => {
                setzen(&tx, id, &art, satz, n)?;
                anders.insert(id);
            }
            (Some(j), None) if gleich(j, wert) => {}
            // Die Quelle hat inzwischen selbst einen anderen Wert.
            _ => {
                tx.execute("DELETE FROM plausibel WHERE id = ?1", [nr])?;
                anders.insert(id);
            }
        }
    }
    let mut funde = saetze(&tx)?;
    funde.extend(einheiten(&tx)?);
    let gefunden: BTreeSet<(i64, &str, i64)> = funde.iter().map(|f| (f.id, f.art, f.satz)).collect();
    let offen: Vec<(i64, i64, String, i64)> = tx
        .prepare("SELECT id, activity_id, art, satz FROM plausibel WHERE antwort IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (nr, id, art, satz) in offen {
        if !gefunden.contains(&(id, art.as_str(), satz)) {
            tx.execute("DELETE FROM plausibel WHERE id = ?1", [nr])?;
        }
    }
    for f in &funde {
        tx.execute(
            "INSERT INTO plausibel (activity_id, art, satz, wert, auffaellig, vergleich) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (activity_id, art, satz) DO UPDATE SET vergleich = excluded.vergleich WHERE antwort IS NULL",
            params![f.id, f.art, f.satz, f.wert, f.auffaellig, f.vergleich],
        )?;
    }
    for sql in [
        "UPDATE strength_set AS s SET fraglich = 1 - fraglich WHERE fraglich <> EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = s.activity_id
           AND p.satz = s.set_number AND p.art IN ('gewicht', 'wiederholungen') AND (p.antwort IS NULL OR p.antwort = 'nicht')) RETURNING activity_id",
        "UPDATE activity AS a SET fraglich = 1 - fraglich WHERE fraglich <> EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = a.id
           AND p.art IN ('tempo', 'strecke', 'dauer', 'hoehenmeter') AND (p.antwort IS NULL OR p.antwort = 'nicht')) RETURNING id",
    ] {
        for id in tx.prepare(sql)?.query_map([], |r| r.get(0))? {
            anders.insert(id?);
        }
    }
    tx.commit()?;
    Ok(anders.into_iter().collect())
}

/// Ein Satz faellt auf, wenn er weit ueber allem liegt, was zu dieser Uebung
/// sonst da ist. Aehnliche Saetze derselben Einheit gelten nicht als Beleg: wer
/// sich vertippt, tut das oft in allen dreien.
fn saetze(conn: &Connection) -> Result<Vec<Fund>, Error> {
    let mut out = Vec::new();
    for (art, spalte, faktor, ab) in [("gewicht", "weight_kg", 2.5, 2.5), ("wiederholungen", "reps", 3.0, 40.0)] {
        // Was nicht zaehlen soll, taugt auch nicht als Vergleich.
        let alle: Vec<(i64, i64, i64, f64)> = conn
            .prepare(&format!(
                "SELECT s.exercise_id, s.activity_id, s.set_number, s.{spalte} FROM strength_set s
                 WHERE s.exercise_id IS NOT NULL AND s.{spalte} > 0
                   AND NOT EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = s.activity_id AND p.satz = s.set_number AND p.art = ?1 AND p.antwort = 'nicht')"
            ))?
            .query_map([art], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        let mut je: BTreeMap<i64, Vec<(i64, i64, f64)>> = BTreeMap::new();
        for (ex, id, satz, w) in alle {
            je.entry(ex).or_default().push((id, satz, w));
        }
        for mut liste in je.into_values() {
            liste.sort_by(|a, b| b.2.total_cmp(&a.2));
            let mitte = liste[liste.len() / 2].2;
            for &(id, satz, w) in liste.iter().take_while(|s| s.2 >= ab && s.2 >= mitte * faktor) {
                let mut andere = liste.iter().filter(|s| (s.0, s.1) != (id, satz) && !(s.0 == id && s.2 >= w * 0.7)).map(|s| s.2);
                let Some(hoechster) = andere.next() else { continue };
                if andere.count() + 1 >= SAETZE_MIN && w > hoechster * faktor {
                    out.push(Fund { id, art, satz, wert: w, auffaellig: w, vergleich: Some(hoechster) });
                }
            }
        }
    }
    Ok(out)
}

/// Schneller als hier ist zu Fuss, auf dem Rad oder im Boot kaum jemand: (m/s, ab Strecke).
fn tempo_grenze(sport: &str) -> Option<(f64, f64)> {
    Some(match sport {
        "running" => (6.4, 1000.0),
        "walking" | "hiking" => (3.5, 1000.0),
        "cycling" => (15.0, 5000.0),
        "rowing" => (6.0, 1000.0),
        "sup" => (4.0, 1000.0),
        _ => return None,
    })
}

fn einheiten(conn: &Connection) -> Result<Vec<Fund>, Error> {
    struct Zeile {
        id: i64,
        sport: String,
        gruppe: String,
        m: f64,
        s: f64,
        roh_s: f64,
        hm: f64,
        puls: f64,
        max: f64,
        frei: bool,
        nicht: bool,
    }
    let alle: Vec<Zeile> = conn
        .prepare(
            "SELECT a.id, a.sport_type, COALESCE(a.source_sport, ''), COALESCE(a.distance_m, 0), COALESCE(a.zeit_s, 0), a.duration_s, COALESCE(a.elevation_gain_m, 0),
                    COALESCE(a.avg_heart_rate, 0), COALESCE(a.max_heart_rate, 0), COALESCE(w.wettkampf, 0),
                    EXISTS (SELECT 1 FROM plausibel p WHERE p.activity_id = a.id AND p.antwort = 'nicht')
               FROM einheit a LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id",
        )?
        .query_map([], |r| {
            let sport: String = r.get(1)?;
            // Gravel und Rennrad sind verschieden schnell.
            let gruppe = if sport == "cycling" { format!("{sport}{}", r.get::<_, String>(2)?) } else { sport.clone() };
            Ok(Zeile { id: r.get(0)?, sport, gruppe, m: r.get(3)?, s: r.get(4)?, roh_s: r.get(5)?, hm: r.get(6)?, puls: r.get(7)?, max: r.get(8)?, frei: r.get(9)?, nicht: r.get(10)? })
        })?
        .collect::<Result<_, _>>()?;
    let mut je: BTreeMap<&str, Vec<&Zeile>> = BTreeMap::new();
    for z in &alle {
        je.entry(&z.gruppe).or_default().push(z);
    }
    let mut out = Vec::new();
    for liste in je.values() {
        let sport = liste[0].sport.as_str();
        // Hoechster Wert der anderen, wenn es genug davon gibt.
        let spitzen = |w: &dyn Fn(&Zeile) -> f64| {
            let mut v: Vec<(f64, i64)> = liste.iter().filter(|z| !z.nicht && w(z) > 0.0).map(|z| (w(z), z.id)).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            move |id: i64, min: usize| (v.len() > min).then(|| v.iter().find(|x| x.1 != id).map(|x| x.0)).flatten()
        };
        let grenze = tempo_grenze(sport);
        let tempo = move |z: &Zeile| grenze.filter(|g| z.m >= g.1 && z.s > 0.0).map_or(0.0, |_| z.m / z.s);
        let (t, m, s, h, p) = (spitzen(&tempo), spitzen(&|z| z.m), spitzen(&|z| z.s), spitzen(&|z| z.hm), spitzen(&|z| z.max));
        for z in liste {
            let mut dazu = |art, wert, auffaellig, vergleich| out.push(Fund { id: z.id, art, satz: 0, wert, auffaellig, vergleich });
            // Im Wettkampf darf alles aus dem Rahmen fallen.
            if !z.frei {
                let v = tempo(z);
                let bisher = t(z.id, EINHEITEN_MIN);
                if v > 0.0 && grenze.is_some_and(|g| v > g.0) {
                    dazu("tempo", z.m, v, bisher.filter(|b| v > *b));
                } else if let Some(b) = bisher.filter(|b| v > b * 1.4) {
                    dazu("tempo", z.m, v, Some(b));
                } else if let Some(b) = m(z.id, EINHEITEN_MIN).filter(|b| z.m > b * 2.5 && z.m >= 10_000.0) {
                    dazu("strecke", z.m, z.m, Some(b));
                }
                if let Some(b) = s(z.id, EINHEITEN_MIN).filter(|b| z.s > b * 2.5 && z.s >= 10_800.0) {
                    dazu("dauer", z.roh_s, z.s, Some(b));
                }
                if let Some(b) = h(z.id, EINHEITEN_MIN).filter(|b| z.hm > b * 2.5 && z.hm >= 1000.0) {
                    dazu("hoehenmeter", z.hm, z.hm, Some(b));
                }
            }
            if z.puls > 215.0 || (z.puls > 0.0 && z.puls < 35.0) {
                dazu("puls", z.puls, z.puls, None);
            }
            let hoch = p(z.id, 20).filter(|b| z.max > b + 15.0);
            if z.max > 230.0 || hoch.is_some() {
                dazu("puls_max", z.max, z.max, hoch);
            }
        }
    }
    Ok(out)
}

/// Offene Fragen, die neuesten zuerst. Mit `id` alles zu einer Aktivitaet, auch
/// was schon beantwortet ist.
pub fn liste(conn: &Connection, id: Option<i64>) -> Result<Vec<Value>, Error> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.activity_id, p.art, p.wert, p.auffaellig, p.vergleich, p.antwort, p.neu, a.start_time, a.sport_type, a.source_sport, a.source_master, s.reps, s.weight_kg,
                (SELECT canonical_name FROM exercise e WHERE e.id = s.exercise_id), a.distance_m, a.zeit_s
           FROM plausibel p JOIN einheit a ON a.id = p.activity_id
           LEFT JOIN strength_set s ON s.activity_id = p.activity_id AND s.set_number = p.satz AND p.satz > 0
          WHERE (?1 IS NULL AND p.antwort IS NULL) OR p.activity_id = ?1
          GROUP BY p.id ORDER BY a.start_time DESC, p.satz, p.id",
    )?;
    let zeilen = stmt.query_map([id], |r| {
        let sport: String = r.get(9)?;
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "activity_id": r.get::<_, i64>(1)?, "art": r.get::<_, String>(2)?, "wert": r.get::<_, f64>(3)?, "auffaellig": r.get::<_, f64>(4)?,
            "vergleich": r.get::<_, Option<f64>>(5)?, "antwort": r.get::<_, Option<String>>(6)?, "neu": r.get::<_, Option<f64>>(7)?, "start": r.get::<_, String>(8)?,
            "sport": sport, "sport_name": bezeichnung(&sport, r.get::<_, Option<String>>(10)?.as_deref()), "quelle": r.get::<_, String>(11)?,
            "wdh": r.get::<_, Option<i64>>(12)?, "kg": r.get::<_, Option<f64>>(13)?, "uebung": r.get::<_, Option<String>>(14)?,
            "distanz_m": r.get::<_, Option<f64>>(15)?, "zeit_s": r.get::<_, Option<f64>>(16)?,
        }))
    })?;
    zeilen.collect()
}

/// `antwort`: "stimmt", "nicht" (zaehlt nicht mit), "korrigiert" mit `neu`, oder
/// "offen" zum Zuruecknehmen. Liefert die betroffenen Aktivitaeten.
pub fn antworten(conn: &Connection, ids: &[i64], antwort: &str, neu: Option<f64>) -> Result<Vec<i64>, ZielFehler> {
    let tx = conn.unchecked_transaction()?;
    let mut anders = BTreeSet::new();
    for nr in ids {
        let da: Option<(i64, String, i64, f64, Option<f64>)> =
            tx.query_row("SELECT activity_id, art, satz, wert, neu FROM plausibel WHERE id = ?1", [nr], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
        let Some((id, art, satz, wert, vorher)) = da else { continue };
        anders.insert(id);
        if vorher.is_some() {
            setzen(&tx, id, &art, satz, wert)?;
        }
        let neu = match antwort {
            "korrigiert" => {
                let bis = match art.as_str() {
                    "gewicht" => 1000.0,
                    "wiederholungen" => 1000.0,
                    "puls" | "puls_max" => 250.0,
                    "dauer" => 864_000.0,
                    "hoehenmeter" => 50_000.0,
                    _ => 1_000_000.0,
                };
                Some(neu.filter(|n| n.is_finite() && *n > 0.0 && *n <= bis).ok_or_else(|| ZielFehler::Eingabe("Bitte einen gültigen Wert eintragen.".into()))?)
            }
            "stimmt" | "nicht" | "offen" => None,
            _ => return Err(ZielFehler::Eingabe("Unbekannte Antwort".into())),
        };
        // Gerundet wie im Feld, sonst gilt die Korrektur gleich wieder als ueberholt.
        let neu = neu.map(|n| if matches!(art.as_str(), "wiederholungen" | "puls" | "puls_max") { n.round() } else { n });
        if let Some(n) = neu {
            setzen(&tx, id, &art, satz, n)?;
        }
        tx.execute("UPDATE plausibel SET antwort = NULLIF(?2, 'offen'), neu = ?3 WHERE id = ?1", params![nr, antwort, neu])?;
    }
    tx.commit()?;
    anders.extend(pruefen(conn)?);
    Ok(anders.into_iter().collect())
}

/// Bewertete Einheiten, die neu zu schreiben sind, wenn sich `ids` geaendert
/// haben: sie selbst und spaetere derselben Sportart, die mit ihnen verglichen wurden.
pub fn betroffen(conn: &Connection, ids: &[i64]) -> Result<Vec<i64>, Error> {
    let mut stmt = conn.prepare(
        "SELECT b.id FROM activity a JOIN activity b ON b.id = a.id OR (b.sport_type = a.sport_type AND b.start_time > a.start_time AND julianday(b.start_time) - julianday(a.start_time) <= 366)
          WHERE a.id = ?1 AND EXISTS (SELECT 1 FROM activity_analysis x WHERE x.activity_id = b.id)",
    )?;
    let mut out = BTreeSet::new();
    for id in ids {
        for b in stmt.query_map([id], |r| r.get(0))? {
            out.insert(b?);
        }
    }
    Ok(out.into_iter().collect())
}
