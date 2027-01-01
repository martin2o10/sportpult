//! Vergleicht den Rechenkern mit den fertigen Werten, die Garmin mitliefert.
//! Liest nur und gibt nur Abweichungen aus, keine persoenlichen Werte.
//!
//! cargo run --release -p sportpult-rechenkern --example abgleich -- <sportpult.db> <Ordner originale>

use std::collections::HashMap;

use serde_json::Value;
use sportpult_core::rusqlite::{Connection, OpenFlags};
use sportpult_rechenkern::{ausdauer, belastung, energie, hoehe, leistung, puls, Koerper, Sport};
use sportpult_verlauf::{aus_zip, rechnen};

struct Einheit {
    tag: i64,
    sport: Sport,
    art: String,
    garmin: Value,
    pfad: Option<String>,
}

/// Eigener Wert, Garmins Wert
#[derive(Default)]
struct Paare(Vec<(f64, f64)>);

fn mittig(w: &mut [f64]) -> f64 {
    w.sort_by(f64::total_cmp);
    w.get(w.len() / 2).copied().unwrap_or(f64::NAN)
}

impl Paare {
    fn dazu(&mut self, eigen: Option<f64>, garmin: Option<f64>) {
        if let (Some(e), Some(g)) = (eigen, garmin) {
            self.0.push((e, g));
        }
    }

    fn zeile(&self, name: &str) {
        let ab: Vec<f64> = self.0.iter().map(|(e, g)| (e / g - 1.0) * 100.0).collect();
        let mut betrag: Vec<f64> = ab.iter().map(|x| x.abs()).collect();
        if ab.len() < 5 {
            return println!("{name:<44} zu wenige Werte");
        }
        let typisch = mittig(&mut betrag);
        println!("{name:<44} n={:<4} im Mittel {:+5.1} %  typisch {typisch:4.1} %  90 % unter {:5.1} %", ab.len(), mittig(&mut ab.clone()), betrag[betrag.len() * 9 / 10]);
    }

    /// Rangkorrelation: ordnet der Rechenkern die Einheiten wie Garmin?
    fn rang(&self) -> f64 {
        let raenge = |f: fn(&(f64, f64)) -> f64| {
            let mut i: Vec<usize> = (0..self.0.len()).collect();
            i.sort_by(|a, b| f(&self.0[*a]).total_cmp(&f(&self.0[*b])));
            let mut r = vec![0.0; i.len()];
            i.iter().enumerate().for_each(|(n, k)| r[*k] = n as f64);
            r
        };
        let (a, b) = (raenge(|x| x.0), raenge(|x| x.1));
        let m = (a.len() as f64 - 1.0) / 2.0;
        let q: f64 = a.iter().map(|x| (x - m).powi(2)).sum();
        a.iter().zip(&b).map(|(x, y)| (x - m) * (y - m)).sum::<f64>() / q
    }

    /// Auf dieselbe Skala gebracht, damit nur die Form zaehlt.
    fn skaliert(&self, faktor: f64) -> Self {
        Self(self.0.iter().map(|(e, g)| (e * faktor, *g)).collect())
    }
}

fn tag(t: &str) -> i64 {
    t.get(..10).and_then(|d| d.parse::<chrono::NaiveDate>().ok()).map_or(0, |d| (d - chrono::NaiveDate::default()).num_days())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let [_, db, originale] = a.as_slice() else { return Err("Aufruf: abgleich <sportpult.db> <Ordner originale>".into()) };
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let einheiten: Vec<Einheit> = conn
        .prepare(
            "SELECT a.start_time, a.sport_type, r.payload, o.path FROM activity a JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'garmin'
             JOIN raw_payload r ON r.source = l.source AND r.external_id = l.external_id
             LEFT JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id WHERE json_valid(r.payload) ORDER BY a.start_time",
        )?
        .query_map([], |r| {
            let garmin: Value = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default();
            let art = garmin["activityType"]["typeKey"].as_str().unwrap_or_default().to_string();
            Ok(Einheit { tag: tag(&r.get::<_, String>(0)?), sport: Sport::aus(&r.get::<_, String>(1)?), art, garmin, pfad: r.get(3)? })
        })?
        .collect::<Result<_, _>>()?;
    let reihe = |wert: &str| -> Result<Vec<(i64, f64)>, Box<dyn std::error::Error>> {
        Ok(conn.prepare("SELECT datum, zahl FROM gesundheit_tag WHERE wert = ?1")?.query_map([wert], |r| Ok((tag(&r.get::<_, String>(0)?), r.get(1)?)))?.collect::<Result<_, _>>()?)
    };
    let (ruhe, gewicht) = (reihe("ruhepuls")?, reihe("gewicht_kg")?);
    let hoechst: Vec<(i64, f64)> = einheiten.iter().filter_map(|e| Some((e.tag, e.garmin["maxHR"].as_f64()?))).collect();
    let koerper = |t: i64| {
        let im = |von: i64| hoechst.iter().filter(|x| x.0 > t - von && x.0 <= t).map(|x| x.1).collect::<Vec<_>>();
        let mut r: Vec<f64> = ruhe.iter().filter(|x| x.0 > t - 60 && x.0 <= t).map(|x| x.1).collect();
        Koerper {
            hfmax: puls::hfmax(&im(365)).or_else(|| puls::hfmax(&im(730))),
            ruhepuls: (r.len() > 5).then(|| mittig(&mut r)),
            gewicht_kg: gewicht.iter().min_by_key(|x| (x.0 - t).abs()).map(|x| x.1),
        }
    };

    let mut p: HashMap<&str, Paare> = HashMap::new();
    let mut last: Vec<(Sport, i64, f64, f64, f64)> = Vec::new();
    let mut vo2: Vec<(i64, f64)> = Vec::new();
    for e in &einheiten {
        let g = |k: &str| e.garmin[k].as_f64().filter(|x| *x > 0.0);
        let Some(v) = e.pfad.as_ref().and_then(|d| std::fs::read(std::path::Path::new(originale).join(d)).ok()).and_then(|d| aus_zip(&d).ok()) else { continue };
        let k = koerper(e.tag);
        let dauer_s = g("duration").unwrap_or_default();
        let mut dazu = |name: &'static str, eigen: Option<f64>, garmin: Option<f64>| p.entry(name).or_default().dazu(eigen, garmin);
        let kw = rechnen::kennwerte(&v, e.sport == Sport::Laufen);
        dazu("Strecke", Some(kw.distanz_m).filter(|m| *m > 0.0), g("distance"));
        for (name, feld, m) in [("Bestzeit 1 km", "fastestSplit_1000", 1000.0), ("Bestzeit 5 km", "fastestSplit_5000", 5000.0), ("Bestzeit 10 km", "fastestSplit_10000", 10000.0)] {
            dazu(name, rechnen::schnellster(&v, m).map(|x| x.0), g(feld));
        }
        dazu("Tempo auf der Ebene", kw.ebene_s_km.map(|s| 1000.0 / s), g("avgGradeAdjustedSpeed"));
        if e.art != "virtual_ride" {
            let h = hoehe::hoehenmeter(&v);
            let name = if h.is_some_and(|h| h.guete == sportpult_rechenkern::Guete::Genau) { "Höhenmeter, Luftdruckmesser" } else { "Höhenmeter, Höhe springt (grob)" };
            dazu(name, h.map(|h| h.auf_m), g("elevationGain").filter(|m| *m >= 30.0));
        }
        let watt = leistung::sekundenwerte(&v);
        if e.sport == Sport::Rad {
            dazu("Beste 5 Minuten (Watt)", leistung::beste(&watt, 300), g("maxAvgPower_300"));
            dazu("Beste 20 Minuten (Watt)", leistung::beste(&watt, 1200), g("maxAvgPower_1200"));
        }
        dazu("Normalisierte Leistung", leistung::normalisiert(&watt).filter(|w| *w > 0.0), g("normPower"));
        let puls: Vec<(f64, f64)> = rechnen::pulsverteilung(&v.punkte).into_iter().map(|(a, b)| (a as f64, b)).collect();
        if let Some(l) = g("activityTrainingLoad").filter(|l| *l >= 5.0 && !puls.is_empty() && e.sport != Sport::Kraft) {
            let voll = belastung::Eingabe { dauer_s, puls: Some(&puls), ..Default::default() };
            let mittel = belastung::Eingabe { dauer_s, puls_mittel: g("averageHR"), ..Default::default() };
            last.push((e.sport, e.tag, belastung::belastung(&voll, e.sport, &k).zahl, belastung::belastung(&mittel, e.sport, &k).zahl, l));
        }
        if e.sport == Sport::Laufen {
            vo2.extend(ausdauer::vo2max_lauf(&v, &k).map(|w| (e.tag, w)));
            let form = ausdauer::ausdauer(&vo2.iter().filter(|x| x.0 > e.tag - 42).map(|x| x.1).collect::<Vec<_>>());
            dazu("VO2max", form.map(|f| f.vo2max), g("vO2MaxValue"));
            // Garmin nennt das Schwellentempo in Zehnteln eines m/s.
            dazu("Schwellentempo", form.map(|f| 1000.0 / f.schwelle_s_km), g("lactateThresholdSpeed").map(|s| if s < 1.0 { s * 10.0 } else { s }));
            dazu("Schwellenpuls", puls::schwellen(&k, Sport::Laufen).map(|s| s.1), g("lactateThresholdBpm"));
        }
        let e_kcal = energie::Eingabe { dauer_s, distanz_m: g("distance"), watt_mittel: g("avgPower"), puls: Some(&puls), vo2max: None };
        let name = match e.sport {
            Sport::Laufen => "Kilokalorien beim Laufen",
            _ => "Kilokalorien auf dem Rad mit Watt",
        };
        dazu(name, energie::kcal(&e_kcal, e.sport, &k).map(|w| w.zahl), g("calories"));
    }
    let mut namen: Vec<_> = p.keys().copied().collect();
    namen.sort();
    for n in namen {
        p[n].zeile(n);
    }
    println!("\nBelastung, auf Garmins Skala gebracht:");
    for (name, mit_verlauf) in [("mit Pulsverlauf", true), ("nur mit Durchschnittspuls", false)] {
        let paare = |sport: Option<Sport>| Paare(last.iter().filter(|l| sport.map_or(true, |s| s == l.0)).map(|l| (if mit_verlauf { l.2 } else { l.3 }, l.4)).collect());
        let alle = paare(None);
        let faktor = 1.0 / mittig(&mut alle.0.iter().map(|(e, g)| e / g).collect::<Vec<_>>());
        alle.skaliert(faktor).zeile(&format!("{name}, Rang {:.2}", alle.rang()));
        for (n, s) in [("  Laufen", Sport::Laufen), ("  Rad", Sport::Rad), ("  Andere", Sport::Andere)] {
            paare(Some(s)).skaliert(faktor).zeile(n);
        }
    }
    Ok(())
}
