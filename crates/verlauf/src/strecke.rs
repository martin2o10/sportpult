//! Strecke eines Wettkampfs aus einer GPX-Datei: Hoehenprofil und
//! Renneinteilung mit gleichmaessiger Anstrengung.

use serde::{Deserialize, Serialize};

use crate::lesen::Fehler;
use crate::rechnen::{auf_ab, aufwand, steigungen};
use crate::{entfernung, Punkt};

/// Abstand der gespeicherten Punkte in Metern.
const RASTER_M: f64 = 50.0;

/// [Meter, Hoehe, Breite, Laenge] im Raster von 50 m.
pub type Rasterpunkt = (f64, Option<f64>, f64, f64);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Strecke {
    pub name: Option<String>,
    pub distanz_m: f64,
    pub auf_m: f64,
    pub ab_m: f64,
    pub punkte: Vec<Rasterpunkt>,
}

/// Liest Track, sonst Route. Zeiten sind nicht noetig.
pub fn aus_gpx(text: &str) -> Result<Strecke, Fehler> {
    let xml = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).map_err(|e| Fehler::Lesen(e.to_string()))?;
    if xml.root_element().tag_name().name() != "gpx" {
        return Err(Fehler::Format);
    }
    let lies = |tag: &str| -> Vec<Punkt> {
        xml.descendants()
            .filter(|n| n.tag_name().name() == tag)
            .filter_map(|n| {
                let grad = |a: &str, max: f64| n.attribute(a)?.trim().parse().ok().filter(|x: &f64| x.abs() <= max);
                let hoehe = n.children().find(|k| k.tag_name().name() == "ele").and_then(|k| k.text()?.trim().parse().ok());
                Some(Punkt { lat: Some(grad("lat", 90.0)?), lon: Some(grad("lon", 180.0)?), hoehe, ..Default::default() })
            })
            .collect()
    };
    let mut p = lies("trkpt");
    if p.len() < 2 {
        p = lies("rtept");
    }
    if p.len() < 2 {
        return Err(Fehler::Leer);
    }
    let mut m = 0.0;
    p[0].m = Some(0.0);
    for i in 1..p.len() {
        m += entfernung((p[i - 1].lat.unwrap(), p[i - 1].lon.unwrap()), (p[i].lat.unwrap(), p[i].lon.unwrap()));
        p[i].m = Some(m);
    }
    if m < 100.0 {
        return Err(Fehler::Leer);
    }
    // Raster mit linear berechneten Zwischenpunkten
    let n = (m / RASTER_M).ceil() as usize;
    let mut punkte: Vec<Rasterpunkt> = Vec::with_capacity(n + 1);
    let mut j = 0;
    for i in 0..=n {
        let ziel = f64::min(i as f64 * RASTER_M, m);
        while j + 2 < p.len() && p[j + 1].m.unwrap() < ziel {
            j += 1;
        }
        let (a, b) = (p[j], p[j + 1]);
        let (ma, mb) = (a.m.unwrap(), b.m.unwrap());
        let f = if mb > ma { ((ziel - ma) / (mb - ma)).clamp(0.0, 1.0) } else { 0.0 };
        let zw = |x: f64, y: f64| x + (y - x) * f;
        punkte.push((
            ziel,
            a.hoehe.zip(b.hoehe).map(|(x, y)| zw(x, y)),
            zw(a.lat.unwrap(), b.lat.unwrap()),
            zw(a.lon.unwrap(), b.lon.unwrap()),
        ));
    }
    let hoehen: Vec<f64> = punkte.iter().filter_map(|x| x.1).collect();
    let (auf_m, ab_m) = auf_ab(&hoehen, 2.0);
    let name = xml
        .descendants()
        .find(|n| n.tag_name().name() == "name" && n.parent().is_some_and(|e| ["trk", "rte", "metadata"].contains(&e.tag_name().name())))
        .and_then(|n| n.text())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(Strecke { name, distanz_m: m, auf_m, ab_m, punkte })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rennabschnitt {
    pub von_m: f64,
    pub bis_m: f64,
    pub auf_m: f64,
    pub ab_m: f64,
    pub s_km: f64,
    /// Uhrzeit des Rennens am Ende des Abschnitts.
    pub durchgang_s: f64,
}

/// Teilt die Zielzeit so auf, dass die Anstrengung gleich bleibt: bergauf
/// langsamer, bergab schneller [Minetti 2002]. `offiziell_m` ist die
/// ausgeschriebene Distanz; GPX-Dateien weichen davon meist etwas ab.
pub fn einteilung(s: &Strecke, zielzeit_s: f64, offiziell_m: Option<f64>, laenge: f64) -> Vec<Rennabschnitt> {
    let gesamt = offiziell_m.filter(|m| *m > 0.0).unwrap_or(s.distanz_m);
    let mass = gesamt / s.distanz_m;
    let punkte: Vec<Punkt> = s.punkte.iter().map(|p| Punkt { m: Some(p.0 * mass), hoehe: p.1, ..Default::default() }).collect();
    let grade = steigungen(&punkte);
    // (Ende, Aufwand) je Rasterstueck
    // Steiles Gefaelle laesst sich nicht so schnell laufen, wie es der
    // Energieverbrauch erlaubt: der Vorteil wird auf 15 % begrenzt (eigene Festlegung).
    let stuecke: Vec<(f64, f64, f64)> = (1..punkte.len())
        .map(|i| {
            let (a, b) = (punkte[i - 1].m.unwrap(), punkte[i].m.unwrap());
            (a, b, (b - a) * grade[i].map(aufwand).unwrap_or(1.0).max(0.85))
        })
        .collect();
    let summe: f64 = stuecke.iter().map(|x| x.2).sum();
    let mut out = Vec::new();
    let mut von = 0.0;
    let mut zeit = 0.0;
    while gesamt - von > 1.0 {
        let bis = f64::min(von + laenge, gesamt);
        let mut last = 0.0;
        for (a, b, w) in &stuecke {
            let teil = f64::min(*b, bis) - f64::max(*a, von);
            if teil > 0.0 && b > a {
                last += w * teil / (b - a);
            }
        }
        let dauer = zielzeit_s * last / summe;
        zeit += dauer;
        let hoehen: Vec<f64> = punkte.iter().filter(|p| p.m.unwrap() >= von - 1.0 && p.m.unwrap() <= bis + 1.0).filter_map(|p| p.hoehe).collect();
        let (auf_m, ab_m) = auf_ab(&hoehen, 2.0);
        out.push(Rennabschnitt { von_m: von, bis_m: bis, auf_m, ab_m, s_km: dauer / (bis - von) * 1000.0, durchgang_s: zeit });
        von = bis;
    }
    out
}
