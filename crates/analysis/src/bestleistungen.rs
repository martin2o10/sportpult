//! Persoenliche Bestleistungen. Werden bei jeder Abfrage aus dem aktuellen
//! Datenstand berechnet: eine Korrektur in der Quelle wirkt damit sofort. Neben
//! dem Bestwert aller Zeiten steht immer der des letzten Jahres.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sportpult_core::rusqlite::{Connection, Error};
use sportpult_core::sportart;

use crate::evaluators::{e1rm_epley, ts, BEST_TAGE};
use crate::text::{km, kurz};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Wert {
    pub wert: f64,
    pub zusatz: String,
    pub activity_id: i64,
    pub start_time: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bestleistung {
    pub gruppe: String,
    pub name: String,
    /// "s" (Zeit), "m" (Strecke), "hm" (Hoehenmeter) oder "kg"
    pub einheit: &'static str,
    /// Bestwert aller Zeiten.
    #[serde(flatten)]
    pub immer: Wert,
    /// Bestwert der letzten zwoelf Monate: der Massstab fuer heute.
    pub jahr: Option<Wert>,
}

pub(crate) const LAUF: &[(&str, f64, &str)] = &[
    ("5 km", 5000.0, "$.fastestSplit_5000"),
    ("10 km", 10000.0, "$.fastestSplit_10000"),
    ("Halbmarathon", 21097.5, "$.fastestSplit_21098"),
    ("Marathon", 42195.0, "$.fastestSplit_42195"),
];
/// Ohne gemessenen Abschnitt zaehlt eine ganze Einheit, wenn sie hoechstens
/// so viel laenger ist als die Distanz (GPS-Abweichung im Wettkampf).
const LAUF_TOLERANZ: f64 = 1.03;
/// So weit darf eine eingetragene Wettkampfstrecke gerundet sein (42,2 km).
const OFFIZIELL_TOLERANZ: f64 = 0.005;

/// Alle Bestleistungen. `heute` bestimmt, was "letzte zwoelf Monate" heisst.
pub fn berechnen(conn: &Connection, heute: DateTime<Utc>) -> Result<Vec<Bestleistung>, Error> {
    let mut s = Sammler { ab: ts(heute - Duration::days(BEST_TAGE)), liste: Vec::new() };
    laufen(conn, &mut s)?;
    rad(conn, &mut s)?;
    ergo(conn, &mut s)?;
    kraft(conn, &mut s)?;
    Ok(s.liste)
}

/// Fuehrt je Gruppe und Name den besten Wert, einmal immer und einmal im Jahr.
struct Sammler {
    ab: String,
    liste: Vec<Bestleistung>,
}

impl Sammler {
    fn dazu(&mut self, gruppe: &str, name: &str, einheit: &'static str, neu: Wert) {
        let klein_ist_gut = einheit == "s";
        // Bei Gleichstand gilt der fruehere.
        let besser = |alt: &Wert| if neu.wert == alt.wert { neu.start_time < alt.start_time } else { (neu.wert < alt.wert) == klein_ist_gut };
        let im_jahr = neu.start_time >= self.ab;
        match self.liste.iter_mut().find(|b| b.gruppe == gruppe && b.name == name) {
            Some(b) => {
                if im_jahr && b.jahr.as_ref().map_or(true, besser) {
                    b.jahr = Some(neu.clone());
                }
                if besser(&b.immer) {
                    b.immer = neu;
                }
            }
            None => self.liste.push(Bestleistung {
                gruppe: gruppe.into(),
                name: name.into(),
                einheit,
                jahr: im_jahr.then(|| neu.clone()),
                immer: neu,
            }),
        }
    }
}

struct Einheit {
    id: i64,
    start: String,
    distanz: f64,
    hoehe: f64,
    art: String,
}

fn einheiten(conn: &Connection, sport: &str) -> Result<Vec<Einheit>, Error> {
    let mut stmt = conn.prepare(
        "SELECT id, start_time, COALESCE(distance_m, 0), COALESCE(elevation_gain_m, 0), source_sport
         FROM activity WHERE sport_type = ?1 AND fraglich = 0",
    )?;
    let rows = stmt.query_map([sport], |r| {
        Ok(Einheit {
            id: r.get(0)?,
            start: r.get(1)?,
            distanz: r.get(2)?,
            hoehe: r.get(3)?,
            art: sportart::bezeichnung(sport, r.get::<_, Option<String>>(4)?.as_deref()),
        })
    })?;
    rows.collect()
}

/// Laengste Einheit und meiste Hoehenmeter einer Gruppe.
fn weiteste(s: &mut Sammler, gruppe: &str, lang: &str, liste: &[&Einheit]) {
    for e in liste {
        let neu = |wert, zusatz| Wert { wert, zusatz, activity_id: e.id, start_time: e.start.clone() };
        if e.distanz > 0.0 {
            s.dazu(gruppe, lang, "m", neu(e.distanz, String::new()));
        }
    }
    for e in liste.iter().filter(|e| e.hoehe > 0.0) {
        s.dazu(gruppe, "Meiste Höhenmeter", "hm", Wert { wert: e.hoehe, zusatz: km(e.distanz), activity_id: e.id, start_time: e.start.clone() });
    }
}

/// Zeit ueber eine Wettkampfdistanz.
pub(crate) struct Laufzeit {
    /// Index in LAUF
    pub strecke: usize,
    pub wert: Wert,
}

/// Alle Zeiten ueber die Distanzen aus LAUF zwischen `ab` und `bis`. Je Lauf und
/// Distanz zaehlt nur die beste Quelle: das offizielle Ergebnis, sonst der selbst
/// berechnete Abschnitt, ohne Datei der von Garmin, sonst der ganze Lauf.
pub(crate) fn laufzeiten(conn: &Connection, ab: &str, bis: &str) -> Result<Vec<Laufzeit>, Error> {
    let mut stmt = conn.prepare_cached(
        "SELECT a.id, a.start_time, COALESCE(a.distance_m, 0), a.duration_s, p.s5, p.s10, p.s21, p.s42,
                (SELECT d.bestzeiten FROM activity_source_link l
                   JOIN datei_auswertung d ON d.source = l.source AND d.external_id = l.external_id
                  WHERE l.activity_id = a.id AND ABS(COALESCE(d.distanz_m, 0) - a.distance_m) <= 0.02 * a.distance_m
                  ORDER BY l.neben LIMIT 1),
                w.wettkampf, w.offiziell_m, w.offiziell_s
         FROM activity a
         LEFT JOIN (SELECT l.activity_id, MIN(json_extract(r.payload, '$.fastestSplit_5000')) s5, MIN(json_extract(r.payload, '$.fastestSplit_10000')) s10,
                           MIN(json_extract(r.payload, '$.fastestSplit_21098')) s21, MIN(json_extract(r.payload, '$.fastestSplit_42195')) s42
                      FROM activity_source_link l JOIN activity x ON x.id = l.activity_id
                      JOIN raw_payload r ON r.source = l.source AND r.external_id = l.external_id
                     WHERE l.source = 'garmin' AND x.sport_type = 'running' AND x.start_time >= ?1 AND x.start_time < ?2 AND json_valid(r.payload)
                       -- Abschnitte einer falschen Strecke sind auch falsch.
                       AND NOT EXISTS (SELECT 1 FROM plausibel k WHERE k.activity_id = x.id AND k.antwort = 'korrigiert' AND k.art IN ('tempo', 'strecke', 'dauer'))
                     GROUP BY l.activity_id) p ON p.activity_id = a.id
         LEFT JOIN aktivitaet_eigen w ON w.activity_id = a.id
         WHERE a.sport_type = 'running' AND a.fraglich = 0 AND a.start_time >= ?1 AND a.start_time < ?2",
    )?;
    let mut out = Vec::new();
    let mut rows = stmt.query([ab, bis])?;
    while let Some(r) = rows.next()? {
        let (id, start, distanz, dauer): (i64, String, f64, f64) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        let eigene: Vec<(f64, f64)> =
            r.get::<_, Option<String>>(8)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        let wettkampf = r.get::<_, Option<bool>>(9)?.unwrap_or(false);
        let offiziell_m: Option<f64> = r.get::<_, Option<f64>>(10)?.filter(|_| wettkampf);
        let offiziell_s: Option<f64> = r.get(11)?;
        for (i, (_, m, _)) in LAUF.iter().enumerate() {
            let garmin: Option<f64> = r.get::<_, Option<f64>>(4 + i)?.filter(|s| *s > 0.0);
            let berechnet = eigene.iter().find(|e| e.0 == *m).map(|e| e.1);
            let offiziell = match (offiziell_m, offiziell_s) {
                (Some(o), _) => (o - m).abs() <= m * OFFIZIELL_TOLERANZ,
                // Nur die Zeit eingetragen: die Uhr misst die Strecke auf etwa 2 % genau.
                (None, Some(_)) => wettkampf && (distanz - m).abs() <= m * 0.02,
                _ => false,
            };
            let treffer = if offiziell {
                Some((offiziell_s.unwrap_or(dauer), if offiziell_s.is_some() { "Wettkampf, offizielle Zeit".to_string() } else { "Wettkampf".to_string() }))
            } else if let Some(s) = berechnet.or(garmin) {
                Some((s, if distanz > m * LAUF_TOLERANZ { format!("schnellster Abschnitt in {}", km(distanz)) } else { String::new() }))
            } else if dauer > 0.0 && distanz >= *m && distanz <= m * LAUF_TOLERANZ {
                Some((dauer, format!("ganzer Lauf, {}", km(distanz))))
            } else {
                None
            };
            if let Some((wert, zusatz)) = treffer {
                out.push(Laufzeit { strecke: i, wert: Wert { wert, zusatz, activity_id: id, start_time: start.clone() } });
            }
        }
    }
    Ok(out)
}

/// Zeiten eines Laufs neben der besten Zeit frueherer Laeufe seit `ab`:
/// (Distanz, Zeit, bisher beste).
pub(crate) fn vergleich_lauf(conn: &Connection, id: i64, start: &str, ab: &str) -> Result<Vec<(&'static str, f64, Option<f64>)>, Error> {
    let alle = laufzeiten(conn, ab, &format!("{start}~"))?;
    let mut out = Vec::new();
    for (i, (name, ..)) in LAUF.iter().enumerate() {
        let Some(heute) = alle.iter().find(|z| z.strecke == i && z.wert.activity_id == id) else { continue };
        let vorher = alle
            .iter()
            .filter(|z| z.strecke == i && z.wert.activity_id != id)
            .map(|z| z.wert.wert)
            .min_by(f64::total_cmp);
        out.push((*name, heute.wert.wert, vorher));
    }
    Ok(out)
}

fn laufen(conn: &Connection, s: &mut Sammler) -> Result<(), Error> {
    let mut zeiten = laufzeiten(conn, "", "~")?;
    zeiten.sort_by_key(|z| z.strecke);
    for z in zeiten {
        s.dazu("Laufen", LAUF[z.strecke].0, "s", z.wert);
    }
    let laeufe = einheiten(conn, "running")?;
    weiteste(s, "Laufen", "Längster Lauf", &laeufe.iter().collect::<Vec<_>>());
    Ok(())
}

fn rad(conn: &Connection, s: &mut Sammler) -> Result<(), Error> {
    let fahrten = einheiten(conn, "cycling")?;
    // "Radfahren" steht fuer Fahrten, bei denen die Quelle keinen Radtyp nennt.
    for typ in ["Gravel", "Rennrad", "Mountainbike", "Radfahren"] {
        let liste: Vec<&Einheit> = fahrten.iter().filter(|e| e.art == typ).collect();
        weiteste(s, if typ == "Radfahren" { "Rad ohne Typ" } else { typ }, "Längste Fahrt", &liste);
    }
    Ok(())
}

/// Nur durchgehende Ruder-Ergebnisse aus dem Concept2 Logbook, keine Intervalle.
fn ergo(conn: &Connection, s: &mut Sammler) -> Result<(), Error> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.start_time, a.duration_s, json_extract(p.payload, '$.distance')
         FROM activity a
         JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'concept2'
         JOIN raw_payload p ON p.source = l.source AND p.external_id = l.external_id
         WHERE COALESCE(json_extract(p.payload, '$.type'), 'rower') = 'rower' AND a.fraglich = 0
           AND NOT EXISTS (SELECT 1 FROM plausibel k WHERE k.activity_id = a.id AND k.antwort = 'korrigiert' AND k.art IN ('tempo', 'strecke', 'dauer'))
           AND COALESCE(json_extract(p.payload, '$.workout_type'), '') NOT LIKE '%Interval%'
           AND a.duration_s > 0 AND json_extract(p.payload, '$.distance') > 0",
    )?;
    let rows: Vec<(i64, String, f64, f64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let mut je = |name: &str, einheit, passt: &dyn Fn(f64, f64) -> bool| {
        for (id, start, dauer, distanz) in rows.iter().filter(|r| passt(r.2, r.3)) {
            let split = dauer / (distanz / 500.0);
            s.dazu(
                "Ergometer",
                name,
                einheit,
                Wert {
                    wert: if einheit == "s" { *dauer } else { *distanz },
                    zusatz: format!("{}:{:04.1} pro 500 m", (split / 60.0) as i64, split % 60.0).replace('.', ","),
                    activity_id: *id,
                    start_time: start.clone(),
                },
            );
        }
    };
    je("2.000 m", "s", &|_, m| m == 2000.0);
    je("5.000 m", "s", &|_, m| m == 5000.0);
    je("10.000 m", "s", &|_, m| m == 10000.0);
    je("30 Minuten", "m", &|s, _| (s - 1800.0).abs() < 1.0);
    je("60 Minuten", "m", &|s, _| (s - 3600.0).abs() < 1.0);
    Ok(())
}

/// Hoechstes Gewicht je Uebung, bei gleichem Gewicht mit mehr Wiederholungen.
fn kraft(conn: &Connection, s: &mut Sammler) -> Result<(), Error> {
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, s.weight_kg, MAX(COALESCE(s.reps, 0)), a.id, a.start_time
         FROM strength_set s JOIN exercise e ON e.id = s.exercise_id JOIN activity a ON a.id = s.activity_id
         WHERE s.weight_kg > 0 AND s.fraglich = 0 GROUP BY e.id, s.weight_kg, a.id
         ORDER BY e.canonical_name, s.weight_kg DESC, 3 DESC, a.start_time",
    )?;
    let mut rows = stmt.query([])?;
    let mut gesehen: Vec<(String, bool)> = Vec::new();
    while let Some(r) = rows.next()? {
        let (uebung, kg, wdh, id, start): (String, f64, i64, i64, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
        // Beste Zeile zuerst: je Uebung zaehlt die erste, einmal immer, einmal im Jahr.
        let im_jahr = start >= s.ab;
        let kennung = |j| (uebung.clone(), j);
        if gesehen.contains(&kennung(true)) || (gesehen.contains(&kennung(false)) && !im_jahr) {
            continue;
        }
        gesehen.push(kennung(im_jahr));
        let mut zusatz = match wdh {
            0 => String::new(),
            1 => "1 Wiederholung".to_string(),
            n => format!("{n} Wiederholungen"),
        };
        if let Some(e) = e1rm_epley(kg, wdh).filter(|_| wdh > 1) {
            zusatz += &format!(", geschätzte Maximalkraft {} kg", kurz(e.round()));
        }
        s.dazu("Kraft", &uebung, "kg", Wert { wert: kg, zusatz, activity_id: id, start_time: start });
    }
    Ok(())
}
