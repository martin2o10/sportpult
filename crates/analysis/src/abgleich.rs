//! Vergleicht den Rechenkern mit den fertigen Werten, die Garmin mitliefert.
//! Liest nur. Das Ergebnis enthaelt Abweichungen, keine persoenlichen Werte.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sportpult_core::rusqlite::{Connection, Error};
use sportpult_rechenkern::{ausdauer, belastung, energie, hoehe, leistung, puls, Guete, Koerper, Sport};
use sportpult_verlauf::{rechnen, Verlauf};

use crate::evaluators::{median, ts};

/// So weit zurueck reicht der Vergleich. Mehr dauert nur laenger.
const TAGE: i64 = 730;
/// Darunter sagt eine typische Abweichung nichts.
const MINDESTENS: usize = 5;

/// Reihenfolge der Anzeige.
const NAMEN: [&str; 11] = [
    "Strecke", "Bestzeit über 1 km", "Bestzeit über 5 km", "Bestzeit über 10 km", "Tempo auf der Ebene", "Höhenmeter",
    "Beste 20 Minuten in Watt", "Kalorien beim Laufen", "Schwellenpuls", "VO2max", "Belastung",
];
const BELASTUNG: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Zeile {
    pub name: &'static str,
    /// Verglichene Einheiten.
    pub anzahl: usize,
    /// Die Haelfte der Einheiten liegt naeher an Garmin, in Prozent.
    pub typisch: f64,
    /// Neun von zehn Einheiten liegen naeher an Garmin, in Prozent.
    pub meist: f64,
    pub urteil: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Abgleich {
    /// Gelesene Originaldateien.
    pub einheiten: usize,
    pub zeilen: Vec<Zeile>,
}

struct Einheit {
    zeit: DateTime<Utc>,
    sport: Sport,
    garmin: Value,
    pfad: String,
}

/// (eigener Wert, Garmins Wert)
type Paare = Vec<(f64, f64)>;

fn zeile(i: usize, paare: &Paare) -> Option<Zeile> {
    if paare.len() < MINDESTENS {
        return None;
    }
    // Garmins Belastung hat eine andere Skala. Erst auf dieselbe gebracht zeigt
    // sich, ob beide die Einheiten gleich gewichten.
    let faktor = if i == BELASTUNG { median(&paare.iter().map(|(e, g)| g / e).collect::<Vec<_>>())? } else { 1.0 };
    let mut ab: Vec<f64> = paare.iter().map(|(e, g)| ((e * faktor / g - 1.0) * 100.0).abs()).collect();
    ab.sort_by(f64::total_cmp);
    let typisch = median(&ab)?;
    let urteil = match typisch {
        t if t < 2.0 => "Fast gleich",
        t if t < 8.0 => "Nah dran",
        t if t < 25.0 => "Grob ähnlich",
        _ => "Weicht ab",
    };
    Some(Zeile { name: NAMEN[i], anzahl: ab.len(), typisch, meist: ab[(ab.len() * 9 / 10).min(ab.len() - 1)], urteil })
}

/// `lesen` oeffnet die Originaldatei zu einem gespeicherten Pfad.
pub fn berechnen(conn: &Connection, heute: DateTime<Utc>, lesen: impl Fn(&str) -> Option<Verlauf>) -> Result<Abgleich, Error> {
    let zeit = |t: &str| DateTime::parse_from_rfc3339(t).ok().map(|t| t.with_timezone(&Utc));
    let einheiten: Vec<Einheit> = conn
        .prepare(
            "SELECT a.start_time, a.sport_type, r.payload, o.path FROM activity a
             JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'garmin'
             JOIN raw_payload r ON r.source = l.source AND r.external_id = l.external_id
             JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id
             WHERE o.path IS NOT NULL AND json_valid(r.payload) AND a.start_time >= ?1 ORDER BY a.start_time",
        )?
        .query_map([ts(heute - Duration::days(TAGE))], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(t, s, p, pfad)| Some(Einheit { zeit: zeit(&t)?, sport: Sport::aus(&s), garmin: serde_json::from_str(&p).ok()?, pfad }))
        .collect();
    let hoechst: Vec<(DateTime<Utc>, f64)> = conn
        .prepare("SELECT start_time, max_heart_rate FROM activity WHERE max_heart_rate IS NOT NULL")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(t, p)| Some((zeit(&t)?, p)))
        .collect();
    let reihe = |wert: &str| -> Result<Vec<(DateTime<Utc>, f64)>, Error> {
        Ok(conn
            .prepare("SELECT datum, zahl FROM gesundheit_tag WHERE wert = ?1 AND zahl IS NOT NULL")?
            .query_map([wert], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter_map(|(t, z)| Some((zeit(&format!("{t}T12:00:00Z"))?, z)))
            .collect())
    };
    let (ruhe, gewicht) = (reihe("ruhepuls")?, reihe("gewicht_kg")?);
    // Nur, was am Tag der Einheit schon bekannt war, und nichts von Garmins Zonen.
    let koerper = |t: DateTime<Utc>| {
        let seit = |w: &[(DateTime<Utc>, f64)], tage: i64| w.iter().filter(|x| x.0 > t - Duration::days(tage) && x.0 <= t).map(|x| x.1).collect::<Vec<_>>();
        Koerper {
            hfmax: puls::hfmax(&seit(&hoechst, 365)).or_else(|| puls::hfmax(&seit(&hoechst, 730))),
            ruhepuls: median(&seit(&ruhe, 60)),
            gewicht_kg: gewicht.iter().min_by_key(|x| (x.0 - t).num_seconds().abs()).map(|x| x.1),
        }
    };

    let mut paare: BTreeMap<usize, Paare> = BTreeMap::new();
    let mut vo2: Vec<(DateTime<Utc>, f64)> = Vec::new();
    let mut gelesen = 0;
    for e in &einheiten {
        let Some(v) = lesen(&e.pfad) else { continue };
        gelesen += 1;
        let g = |feld: &str| e.garmin[feld].as_f64().filter(|x| *x > 0.0);
        let mut dazu = |i: usize, eigen: Option<f64>, garmin: Option<f64>| {
            if let (Some(e), Some(g)) = (eigen.filter(|x| *x > 0.0), garmin) {
                paare.entry(i).or_default().push((e, g));
            }
        };
        let k = koerper(e.zeit);
        let dauer_s = g("duration").unwrap_or_default();
        let laufen = e.sport == Sport::Laufen;
        let kw = rechnen::kennwerte(&v, laufen);
        dazu(0, Some(kw.distanz_m), g("distance"));
        // Hoehe auf der Rolle ist erfunden, springende GPS-Hoehe nicht vergleichbar.
        if e.garmin["activityType"]["typeKey"] != "virtual_ride" {
            dazu(5, hoehe::hoehenmeter(&v).filter(|h| h.guete == Guete::Genau).map(|h| h.auf_m), g("elevationGain").filter(|m| *m >= 30.0));
        }
        let puls: Vec<(f64, f64)> = rechnen::pulsverteilung(&v.punkte).into_iter().map(|(a, b)| (a as f64, b)).collect();
        if e.sport != Sport::Kraft && !puls.is_empty() && k.hfmax.is_some() {
            let eingabe = belastung::Eingabe { dauer_s, puls: Some(&puls), ..Default::default() };
            dazu(BELASTUNG, Some(belastung::belastung(&eingabe, e.sport, &k).zahl), g("activityTrainingLoad").filter(|l| *l >= 5.0));
        }
        if e.sport == Sport::Rad {
            dazu(6, leistung::beste(&leistung::sekundenwerte(&v), 1200), g("maxAvgPower_1200"));
        }
        if laufen {
            for (i, feld, m) in [(1, "fastestSplit_1000", 1000.0), (2, "fastestSplit_5000", 5000.0), (3, "fastestSplit_10000", 10000.0)] {
                dazu(i, rechnen::schnellster(&v, m).map(|x| x.0), g(feld));
            }
            dazu(4, kw.ebene_s_km.map(|s| 1000.0 / s), g("avgGradeAdjustedSpeed"));
            let kcal = energie::Eingabe { dauer_s, distanz_m: g("distance"), ..Default::default() };
            dazu(7, energie::kcal(&kcal, e.sport, &k).map(|w| w.zahl), g("calories"));
            dazu(8, puls::schwellen(&k, e.sport).map(|s| s.1), g("lactateThresholdBpm"));
            vo2.extend(ausdauer::vo2max_lauf(&v, &k).map(|w| (e.zeit, w)));
            let sechs_wochen: Vec<f64> = vo2.iter().filter(|x| x.0 > e.zeit - Duration::days(42)).map(|x| x.1).collect();
            dazu(9, ausdauer::ausdauer(&sechs_wochen).map(|f| f.vo2max), g("vO2MaxValue"));
        }
    }
    Ok(Abgleich { einheiten: gelesen, zeilen: paare.iter().filter_map(|(i, p)| zeile(*i, p)).collect() })
}
