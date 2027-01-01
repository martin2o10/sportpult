//! Kennwerte aus einem Verlauf. Regeln und Quellen: docs/sportwissen.md.

use serde::Serialize;

use crate::{Punkt, Verlauf};

/// Laengere Luecken zwischen zwei Punkten sind Pausen. Uhren speichern im
/// sparsamen Modus nur alle paar Sekunden einen Punkt.
pub const PAUSE_S: f64 = 30.0;
/// Unter diesem Tempo (m/s) gilt eine Laeuferin oder ein Laeufer als stehend.
const STEHEN: f64 = 0.4;
/// Fenster in Metern, ueber das Steigungen gemittelt werden. GPS-Hoehen
/// rauschen, kuerzere Fenster ergaeben Steigungen, die es nicht gibt.
const STEIGUNG_FENSTER_M: f64 = 60.0;
/// Glaettung der Hoehe fuer Hoehenmeter.
pub const GLATT_M: f64 = STEIGUNG_FENSTER_M;

/// Energiekosten je Meter beim Laufen relativ zur Ebene [Minetti 2002],
/// gemessen fuer Steigungen von -45 bis +45 %.
pub fn aufwand(steigung: f64) -> f64 {
    let i = steigung.clamp(-0.45, 0.45);
    (((((155.4 * i - 30.4) * i - 43.3) * i + 46.3) * i + 19.5) * i + 3.6) / 3.6
}

/// Zeit, zu der die Strecke `m` erreicht war, linear zwischen den Punkten.
fn zeit_bei(p: &[(f64, f64)], m: f64) -> Option<f64> {
    let i = p.partition_point(|(d, _)| *d < m);
    let (d1, t1) = *p.get(i)?;
    if i == 0 {
        return (d1 <= m).then_some(t1);
    }
    let (d0, t0) = p[i - 1];
    Some(if d1 > d0 { t0 + (t1 - t0) * (m - d0) / (d1 - d0) } else { t1 })
}

/// (Strecke, Zeit) je Punkt mit Strecke.
fn weg(v: &Verlauf) -> Vec<(f64, f64)> {
    v.punkte.iter().filter_map(|p| Some((p.m?, p.t))).collect()
}

/// Schnellste Zeit ueber jede Strecke, Pausen zaehlen mit. Liefert (Sekunden,
/// Startmeter) oder None, wenn die Einheit kuerzer war.
pub fn schnellster(v: &Verlauf, strecke: f64) -> Option<(f64, f64)> {
    let p = weg(v);
    let ende = p.last()?.0;
    if ende < strecke || strecke <= 0.0 {
        return None;
    }
    let mut best: Option<(f64, f64)> = None;
    let mut pruefe = |von: f64| {
        if von < 0.0 || von + strecke > ende {
            return;
        }
        // Beim Start zaehlt die letzte Zeit an diesem Ort: Stehen davor nicht.
        let i = p.partition_point(|(d, _)| *d <= von);
        let t0 = match (i.checked_sub(1).map(|i| p[i]), p.get(i)) {
            (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (von - a.0) / (b.0 - a.0),
            (Some(a), _) => a.1,
            _ => return,
        };
        let Some(t1) = zeit_bei(&p, von + strecke) else { return };
        let s = t1 - t0;
        if s > 0.0 && best.map_or(true, |b| s < b.0) {
            best = Some((s, von));
        }
    };
    // Das Optimum liegt an einem Messpunkt: am Anfang oder am Ende des Abschnitts.
    for (d, _) in &p {
        pruefe(*d);
        pruefe(*d - strecke);
    }
    best
}

/// Weltbestzeiten in Sekunden, leicht gerundet. Schnelleres ist ein Messfehler.
fn unmoeglich(strecke: f64, s: f64) -> bool {
    const GRENZE: &[(f64, f64)] = &[(400.0, 43.0), (1000.0, 131.0), (5000.0, 755.0), (10000.0, 1571.0), (21097.5, 3400.0), (42195.0, 7200.0)];
    GRENZE.iter().rev().find(|(m, _)| strecke >= *m).is_some_and(|(m, t)| s / strecke < t / m)
}

/// Schnellste Abschnitte beim Laufen, ohne offensichtliche Messfehler.
pub fn bestzeiten(v: &Verlauf, strecken: &[f64]) -> Vec<(f64, f64)> {
    strecken
        .iter()
        .filter_map(|m| schnellster(v, *m).map(|(s, _)| (*m, s)))
        .filter(|(m, s)| !unmoeglich(*m, *s))
        .collect()
}

/// Sekunden je Pulsschlag-Wert, ohne Pausen. Grundlage fuer Zonen, deren
/// Grenzen sich spaeter aendern koennen.
pub fn pulsverteilung(punkte: &[Punkt]) -> Vec<(u16, f64)> {
    let mut je = [0.0f64; 256];
    for w in punkte.windows(2) {
        let dt = w[1].t - w[0].t;
        if let Some(p) = w[1].puls.or(w[0].puls) {
            if dt > 0.0 && dt <= PAUSE_S {
                je[(p.round() as usize).min(255)] += dt;
            }
        }
    }
    je.iter().enumerate().filter(|(_, s)| **s > 0.0).map(|(p, s)| (p as u16, *s)).collect()
}

/// Bewegte Strecke zwischen zwei Punkten: (Meter, Sekunden), None in Pausen.
fn schritt(a: &Punkt, b: &Punkt) -> Option<(f64, f64)> {
    let dt = b.t - a.t;
    let dm = b.m? - a.m?;
    (dt > 0.0 && dt <= PAUSE_S && dm / dt >= STEHEN).then_some((dm, dt))
}

fn hoehen(punkte: &[Punkt]) -> Vec<Option<f64>> {
    glaetten(punkte, STEIGUNG_FENSTER_M)
}

/// Geglaettete Hoehe je Punkt (Mittel ueber `fenster` Meter), damit einzelne
/// Ausreisser keine Steigung erzeugen.
pub fn glaetten(punkte: &[Punkt], fenster: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; punkte.len()];
    let (mut a, mut b, mut summe, mut n) = (0, 0, 0.0, 0u32);
    for i in 0..punkte.len() {
        let Some(m) = punkte[i].m else { continue };
        while b < punkte.len() && punkte[b].m.map_or(true, |x| x <= m + fenster / 2.0) {
            if let (Some(h), Some(_)) = (punkte[b].hoehe, punkte[b].m) {
                summe += h;
                n += 1;
            }
            b += 1;
        }
        while a < b && punkte[a].m.map_or(true, |x| x < m - fenster / 2.0) {
            if let (Some(h), Some(_)) = (punkte[a].hoehe, punkte[a].m) {
                summe -= h;
                n -= 1;
            }
            a += 1;
        }
        if n > 0 {
            out[i] = Some(summe / n as f64);
        }
    }
    out
}

/// Steigung je Punkt als Anteil (0,1 = 10 %), None ohne Hoehe.
pub fn steigungen(punkte: &[Punkt]) -> Vec<Option<f64>> {
    let h = hoehen(punkte);
    let mut a = 0;
    let mut b = 0;
    (0..punkte.len())
        .map(|i| {
            let m = punkte[i].m?;
            while b + 1 < punkte.len() && punkte[b].m.map_or(true, |x| x < m + STEIGUNG_FENSTER_M / 2.0) {
                b += 1;
            }
            while a < i && punkte[a].m.map_or(true, |x| x < m - STEIGUNG_FENSTER_M / 2.0) {
                a += 1;
            }
            let (von, bis) = (punkte[a].m?, punkte[b].m?);
            (bis - von >= STEIGUNG_FENSTER_M / 3.0).then(|| ((h[b]? - h[a]?) / (bis - von)).clamp(-0.6, 0.6).into())?
        })
        .collect()
}

/// Ein Kilometer (oder der Rest am Ende).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Abschnitt {
    pub von_m: f64,
    pub bis_m: f64,
    /// Sekunden mit Pausen, wie eine Stoppuhr.
    pub zeit_s: f64,
    /// Sekunden je km, auf die Ebene umgerechnet. None ohne Hoehenangabe.
    pub ebene_s_km: Option<f64>,
    pub puls: Option<f64>,
    pub auf_m: f64,
    pub ab_m: f64,
}

/// Zwischenzeiten im Abstand `laenge` Meter. Ein Rest unter 5 % entfaellt.
pub fn abschnitte(v: &Verlauf, laenge: f64) -> Vec<Abschnitt> {
    let w = weg(v);
    let Some(ende) = w.last().map(|x| x.0) else { return Vec::new() };
    let grade = steigungen(&v.punkte);
    let hoehe = hoehen(&v.punkte);
    let mut out = Vec::new();
    let mut von = 0.0;
    while ende - von > laenge * 0.05 {
        let bis = f64::min(von + laenge, ende);
        let (Some(t0), Some(t1)) = (zeit_bei(&w, von).or(w.first().map(|x| x.1)), zeit_bei(&w, bis)) else { break };
        let (mut puls, mut puls_s, mut zeit, mut eben) = (0.0, 0.0, 0.0, 0.0);
        let mut mit_hoehe = false;
        let mut profil = Vec::new();
        for i in 1..v.punkte.len() {
            let (a, b) = (&v.punkte[i - 1], &v.punkte[i]);
            let Some(m) = b.m else { continue };
            if m <= von || m > bis + 1e-6 {
                continue;
            }
            let dt = b.t - a.t;
            if let Some(p) = b.puls.filter(|_| dt <= PAUSE_S) {
                puls += p * dt;
                puls_s += dt;
            }
            if let Some((dm, dt)) = schritt(a, b) {
                zeit += dt;
                eben += dm * grade[i].map(aufwand).unwrap_or(1.0);
                mit_hoehe |= grade[i].is_some();
            }
            profil.extend(hoehe[i]);
        }
        let (auf_m, ab_m) = auf_ab(&profil, 1.0);
        out.push(Abschnitt {
            von_m: von,
            bis_m: bis,
            zeit_s: t1 - t0,
            ebene_s_km: (mit_hoehe && eben > 0.0).then(|| zeit / eben * 1000.0),
            puls: (puls_s > 0.0).then(|| puls / puls_s),
            auf_m,
            ab_m,
        });
        von += laenge;
    }
    out
}

/// Summe der An- und Abstiege. Schwankungen unter `schwelle` Metern zaehlen
/// nicht: 1 bei geglaetteten Hoehen, 2 bei rohen.
pub fn auf_ab(hoehen: &[f64], schwelle: f64) -> (f64, f64) {
    let (mut auf, mut ab) = (0.0, 0.0);
    let Some(mut fest) = hoehen.first().copied() else { return (0.0, 0.0) };
    for h in hoehen {
        let d = h - fest;
        if d.abs() >= schwelle {
            if d > 0.0 {
                auf += d;
            } else {
                ab -= d;
            }
            fest = *h;
        }
    }
    (auf, ab)
}

/// Gesamtwerte einer Einheit, wie sie in der Datenbank gespeichert werden.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Kennwerte {
    pub distanz_m: f64,
    /// Zeit in Bewegung.
    pub bewegt_s: f64,
    /// Tempo auf die Ebene umgerechnet, nur mit Hoehenangaben.
    pub ebene_s_km: Option<f64>,
    /// Ebene Meter je Herzschlag, ganze Einheit.
    pub m_je_schlag: Option<f64>,
    /// Verlust an Metern je Herzschlag von der ersten zur zweiten Haelfte, in Prozent.
    pub drift_pct: Option<f64>,
}

/// `laufen`: nur dort gilt die Umrechnung auf die Ebene.
pub fn kennwerte(v: &Verlauf, laufen: bool) -> Kennwerte {
    let grade = if laufen { steigungen(&v.punkte) } else { vec![None; v.punkte.len()] };
    let schritte: Vec<(f64, f64, f64, Option<f64>)> = (1..v.punkte.len())
        .filter_map(|i| {
            let (dm, dt) = schritt(&v.punkte[i - 1], &v.punkte[i])?;
            Some((dm, dt, dm * grade[i].map(aufwand).unwrap_or(1.0), v.punkte[i].puls))
        })
        .collect();
    let bewegt_s: f64 = schritte.iter().map(|s| s.1).sum();
    let eben: f64 = schritte.iter().map(|s| s.2).sum();
    // Meter je Schlag, nur ueber Schritte mit Puls.
    let je_schlag = |von: f64, bis: f64| {
        let (mut t, mut m, mut schlaege, mut mit) = (0.0, 0.0, 0.0, 0.0);
        for (_, dt, e, puls) in &schritte {
            t += dt;
            if t <= von || t > bis {
                continue;
            }
            if let Some(p) = puls {
                m += e;
                schlaege += p * dt / 60.0;
                mit += dt;
            }
        }
        // Mindestens drei Viertel der Zeit mit Puls, sonst keine Aussage.
        (schlaege > 0.0 && mit >= 0.75 * (bis - von)).then(|| m / schlaege)
    };
    let m_je_schlag = je_schlag(0.0, bewegt_s + 1.0);
    // Die ersten 10 Minuten zaehlen nicht: der Puls steigt dort erst an.
    let drift_pct = (bewegt_s >= 3000.0)
        .then(|| {
            let mitte = 600.0 + (bewegt_s - 600.0) / 2.0;
            let (a, b) = (je_schlag(600.0, mitte)?, je_schlag(mitte, bewegt_s)?);
            Some((1.0 - b / a) * 100.0)
        })
        .flatten();
    Kennwerte {
        distanz_m: v.distanz(),
        bewegt_s,
        ebene_s_km: (eben > 0.0 && grade.iter().any(Option::is_some)).then(|| bewegt_s / eben * 1000.0),
        m_je_schlag,
        drift_pct,
    }
}

/// Punkt fuer Diagramme und die gezeichnete Strecke.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bildpunkt {
    pub t: f64,
    pub m: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub hoehe: Option<f64>,
    pub puls: Option<f64>,
    /// m/s, None in Pausen
    pub tempo: Option<f64>,
    pub watt: Option<f64>,
    pub takt: Option<f64>,
}

const GLAETTEN: f64 = 12.0;

/// Verdichtet auf hoechstens `n` gleich lange Zeitstuecke, je Stueck gemittelt.
pub fn verdichten(punkte: &[Punkt], n: usize) -> Vec<Bildpunkt> {
    let Some(ende) = punkte.last().map(|p| p.t) else { return Vec::new() };
    let breite = (ende / n as f64).max(1.0);
    let mittel = |g: &[Punkt], f: fn(&Punkt) -> Option<f64>| {
        let w: Vec<f64> = g.iter().filter_map(f).collect();
        (!w.is_empty()).then(|| w.iter().sum::<f64>() / w.len() as f64)
    };
    let mut out = Vec::new();
    let mut a = 0;
    while a < punkte.len() {
        let fach = (punkte[a].t / breite).floor();
        let mut b = a + 1;
        while b < punkte.len() && (punkte[b].t / breite).floor() == fach {
            b += 1;
        }
        let g = &punkte[a..b];
        // Ein paar Sekunden mehr auf beiden Seiten, weil GPS-Tempo von Punkt zu
        // Punkt springt. Der Punkt davor schliesst die Luecke zum vorigen Stueck.
        let von = punkte[..a].partition_point(|p| p.t < punkte[a].t - GLAETTEN);
        let bis = b + punkte[b..].partition_point(|p| p.t <= g[g.len() - 1].t + GLAETTEN);
        let mit_vor = &punkte[von.min(a.saturating_sub(1))..bis];
        let (dm, dt) = mit_vor.windows(2).filter_map(|w| schritt(&w[0], &w[1])).fold((0.0, 0.0), |s, x| (s.0 + x.0, s.1 + x.1));
        let ort = g.iter().find(|p| p.lat.is_some() && p.lon.is_some());
        out.push(Bildpunkt {
            t: g[g.len() - 1].t,
            m: g.iter().rev().find_map(|p| p.m),
            lat: ort.and_then(|p| p.lat),
            lon: ort.and_then(|p| p.lon),
            hoehe: mittel(g, |p| p.hoehe),
            puls: mittel(g, |p| p.puls),
            tempo: (dt > 0.0).then(|| dm / dt),
            watt: mittel(g, |p| p.watt),
            takt: mittel(g, |p| p.takt),
        });
        a = b;
    }
    out
}

/// Grobe Form der Strecke: `n` Orte in gleichem Abstand. Damit erkennt die App
/// dieselbe Runde wieder.
pub fn umriss(v: &Verlauf, n: usize) -> Vec<(f64, f64)> {
    let orte: Vec<(f64, (f64, f64))> = v.punkte.iter().filter_map(|p| Some((p.m?, (p.lat?, p.lon?)))).collect();
    let Some(ende) = orte.last().map(|o| o.0).filter(|e| *e > 0.0) else { return Vec::new() };
    (0..n)
        .map(|i| {
            let m = ende * i as f64 / (n - 1) as f64;
            orte[orte.partition_point(|o| o.0 < m).min(orte.len() - 1)].1
        })
        .collect()
}

/// Dieselbe Strecke in derselben Richtung: im Mittel hoechstens 120 m daneben.
pub fn gleiche_strecke(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    if a.is_empty() || a.len() != b.len() || crate::entfernung(a[0], b[0]) > 400.0 {
        return false;
    }
    a.iter().zip(b).map(|(x, y)| crate::entfernung(*x, *y)).sum::<f64>() / a.len() as f64 <= 120.0
}
