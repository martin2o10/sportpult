//! Einlesen von FIT, GPX und TCX. Garmin liefert die Originaldatei als ZIP.

use std::io::{Cursor, Read};

use chrono::DateTime;
use fitparser::profile::MesgNum;
use fitparser::{FitDataRecord, Value};

use crate::{entfernung, Punkt, Runde, Verlauf};

/// Obergrenze fuer entpackte Dateien; eine 24-Stunden-Aufzeichnung hat wenige MB.
const MAX_BYTES: u64 = 200_000_000;

#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("Die Datei lässt sich nicht lesen: {0}")]
    Lesen(String),
    #[error("In der Datei sind keine Messpunkte")]
    Leer,
    #[error("Dieses Dateiformat kennt Sportpult nicht")]
    Format,
}

fn lesefehler(e: impl std::fmt::Display) -> Fehler {
    Fehler::Lesen(e.to_string())
}

/// Liest die erste Datei mit bekanntem Format aus einem ZIP.
pub fn aus_zip(daten: &[u8]) -> Result<Verlauf, Fehler> {
    let mut zip = zip::ZipArchive::new(Cursor::new(daten)).map_err(lesefehler)?;
    for i in 0..zip.len() {
        let datei = zip.by_index(i).map_err(lesefehler)?;
        if !datei.is_file() {
            continue;
        }
        let mut inhalt = Vec::new();
        datei.take(MAX_BYTES).read_to_end(&mut inhalt).map_err(lesefehler)?;
        match aus_datei(&inhalt) {
            Err(Fehler::Format) => continue,
            r => return r,
        }
    }
    Err(Fehler::Format)
}

/// Erkennt das Format am Inhalt, nicht am Namen.
pub fn aus_datei(inhalt: &[u8]) -> Result<Verlauf, Fehler> {
    if inhalt.get(8..12) == Some(b".FIT") {
        return aus_fit(inhalt);
    }
    let Ok(text) = std::str::from_utf8(inhalt) else { return Err(Fehler::Format) };
    let anfang = &text[..text.char_indices().nth(2000).map_or(text.len(), |(i, _)| i)];
    if anfang.contains("<gpx") {
        aus_gpx(text)
    } else if anfang.contains("<TrainingCenterDatabase") {
        aus_tcx(text)
    } else {
        Err(Fehler::Format)
    }
}

/// Macht aus Rohpunkten einen Verlauf: Zeit ab 0, Strecke fehlt sie aus GPS.
fn fertig(mut roh: Vec<Punkt>, runden: Vec<Runde>) -> Result<Verlauf, Fehler> {
    roh.retain(|p| p.t.is_finite());
    roh.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Zwei Punkte zur selben Sekunde: der spaetere ergaenzt nur.
    let mut punkte: Vec<Punkt> = Vec::with_capacity(roh.len());
    for p in roh {
        match punkte.last_mut() {
            Some(l) if l.t == p.t => {
                l.m = l.m.or(p.m);
                l.lat = l.lat.or(p.lat);
                l.lon = l.lon.or(p.lon);
                l.hoehe = l.hoehe.or(p.hoehe);
                l.puls = l.puls.or(p.puls);
                l.watt = l.watt.or(p.watt);
                l.takt = l.takt.or(p.takt);
            }
            _ => punkte.push(p),
        }
    }
    if punkte.len() < 2 {
        return Err(Fehler::Leer);
    }
    let start = punkte[0].t;
    let hat_strecke = punkte.iter().any(|p| p.m.is_some_and(|m| m > 0.0));
    let mut summe = 0.0;
    let mut ort: Option<(f64, f64)> = None;
    for p in &mut punkte {
        p.t -= start;
        if hat_strecke {
            if let Some(m) = p.m {
                summe = f64::max(summe, m);
                p.m = Some(summe);
            }
        } else if let (Some(la), Some(lo)) = (p.lat, p.lon) {
            if let Some(o) = ort {
                summe += entfernung(o, (la, lo));
            }
            ort = Some((la, lo));
            p.m = Some(summe);
        } else {
            p.m = None;
        }
    }
    Ok(Verlauf { punkte, runden })
}

fn feld(r: &FitDataRecord, namen: &[&str]) -> Option<f64> {
    namen.iter().find_map(|n| {
        let v: Value = r.fields().iter().find(|f| f.name() == *n)?.value().clone();
        TryInto::<f64>::try_into(v).ok().filter(|x| x.is_finite())
    })
}

pub fn aus_fit(inhalt: &[u8]) -> Result<Verlauf, Fehler> {
    let saetze = fitparser::from_bytes(inhalt).map_err(lesefehler)?;
    // FIT speichert Orte als Bruchteil eines Halbkreises.
    let grad = |x: f64| x * 180.0 / 2_147_483_648.0;
    let mut punkte = Vec::new();
    let mut runden = Vec::new();
    for r in &saetze {
        match r.kind() {
            MesgNum::Record => {
                let Some(t) = feld(r, &["timestamp"]) else { continue };
                punkte.push(Punkt {
                    t,
                    m: feld(r, &["distance"]).filter(|m| *m >= 0.0),
                    lat: feld(r, &["position_lat"]).map(grad),
                    lon: feld(r, &["position_long"]).map(grad),
                    hoehe: feld(r, &["enhanced_altitude", "altitude"]),
                    puls: feld(r, &["heart_rate"]).filter(|p| *p > 0.0),
                    watt: feld(r, &["power"]),
                    takt: feld(r, &["cadence"]).map(|c| c + feld(r, &["fractional_cadence"]).unwrap_or(0.0)),
                });
            }
            MesgNum::Lap => {
                if let Some(dauer_s) = feld(r, &["total_timer_time", "total_elapsed_time"]).filter(|d| *d > 0.0) {
                    runden.push(Runde { dauer_s, distanz_m: feld(r, &["total_distance"]), puls: feld(r, &["avg_heart_rate"]) });
                }
            }
            _ => {}
        }
    }
    fertig(punkte, runden)
}

fn zeit(s: &str) -> Option<f64> {
    DateTime::parse_from_rfc3339(s.trim()).ok().map(|t| t.timestamp_millis() as f64 / 1000.0)
}

fn kind<'a>(n: roxmltree::Node<'a, 'a>, name: &str) -> Option<roxmltree::Node<'a, 'a>> {
    n.descendants().find(|k| k.tag_name().name() == name)
}

fn wert(n: roxmltree::Node, name: &str) -> Option<f64> {
    kind(n, name)?.text()?.trim().parse().ok().filter(|x: &f64| x.is_finite())
}

fn grad_attr(n: roxmltree::Node, name: &str, max: f64) -> Option<f64> {
    n.attribute(name)?.trim().parse().ok().filter(|x: &f64| x.abs() <= max)
}

pub fn aus_gpx(text: &str) -> Result<Verlauf, Fehler> {
    let xml = roxmltree::Document::parse(text).map_err(lesefehler)?;
    let punkte = xml
        .descendants()
        .filter(|n| n.tag_name().name() == "trkpt")
        .filter_map(|n| {
            Some(Punkt {
                t: zeit(kind(n, "time")?.text()?)?,
                lat: grad_attr(n, "lat", 90.0),
                lon: grad_attr(n, "lon", 180.0),
                hoehe: wert(n, "ele"),
                puls: wert(n, "hr"),
                takt: wert(n, "cad"),
                watt: wert(n, "power"),
                m: None,
            })
        })
        .collect();
    fertig(punkte, Vec::new())
}

pub fn aus_tcx(text: &str) -> Result<Verlauf, Fehler> {
    let xml = roxmltree::Document::parse(text).map_err(lesefehler)?;
    let punkte = xml
        .descendants()
        .filter(|n| n.tag_name().name() == "Trackpoint")
        .filter_map(|n| {
            Some(Punkt {
                t: zeit(kind(n, "Time")?.text()?)?,
                m: wert(n, "DistanceMeters"),
                lat: wert(n, "LatitudeDegrees"),
                lon: wert(n, "LongitudeDegrees"),
                hoehe: wert(n, "AltitudeMeters"),
                puls: kind(n, "HeartRateBpm").and_then(|h| wert(h, "Value")),
                takt: wert(n, "Cadence").or(wert(n, "RunCadence")),
                watt: wert(n, "Watts"),
            })
        })
        .collect();
    let runden = xml
        .descendants()
        .filter(|n| n.tag_name().name() == "Lap")
        .filter_map(|n| {
            let direkt = |name: &str| n.children().find(|k| k.tag_name().name() == name);
            let zahl = |name: &str| direkt(name)?.text()?.trim().parse::<f64>().ok();
            Some(Runde {
                dauer_s: zahl("TotalTimeSeconds").filter(|d| *d > 0.0)?,
                distanz_m: zahl("DistanceMeters"),
                puls: direkt("AverageHeartRateBpm").and_then(|h| wert(h, "Value")),
            })
        })
        .collect();
    fertig(punkte, runden)
}
