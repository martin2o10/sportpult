//! VO2max und Schwellentempo aus ruhigen Laeufen, ohne Test.

use serde::Serialize;
use sportpult_verlauf::rechnen::{aufwand, steigungen, PAUSE_S};

use crate::puls::{grenzen, reserve};
use crate::{median, Koerper, Sport, Verlauf};

/// Sauerstoff in Ruhe (ml je kg und Minute).
const RUHE: f64 = 3.5;
/// Sauerstoff je Meter pro Minute beim Laufen in der Ebene [ACSM].
const JE_TEMPO: f64 = 0.2;
/// Die zweite Schwelle liegt im Mittel bei 86 % der Sauerstoffreserve [Schwellen 2025].
const SCHWELLE: f64 = 0.86;
const STUECK_S: f64 = 180.0;
/// Am Anfang steigt der Puls noch.
const ANLAUF_S: f64 = 600.0;
/// Der Puls folgt dem Tempo mit Verspaetung.
const VERZUG_S: f64 = 30.0;
/// Unter diesem Anteil der Reserve ist die Hochrechnung zu unsicher.
const RESERVE_MIN: f64 = 0.55;
/// So viele Laeufe braucht ein Wert.
pub const LAEUFE_MIN: usize = 4;

/// Schaetzung aus einem Lauf: gleichmaessige Stuecke von drei Minuten, Tempo
/// auf die Ebene umgerechnet, Puls als Anteil der Reserve hochgerechnet.
pub fn vo2max_lauf(v: &Verlauf, k: &Koerper) -> Option<f64> {
    let g = grenzen(k, Sport::Laufen)?;
    let p = &v.punkte;
    if p.len() < 2 {
        return None;
    }
    let steigung = steigungen(p);
    let ende = p[p.len() - 1].t;
    let mut werte = Vec::new();
    let mut von = ANLAUF_S;
    while von + STUECK_S <= ende {
        let (mut eben, mut zeit, mut laengste) = (0.0, 0.0, 0.0f64);
        let (mut n, mut summe, mut quadrat) = (0.0, 0.0, 0.0);
        let a = p.partition_point(|x| x.t <= von).max(1);
        for i in a..p.len() {
            let t = p[i].t;
            if t > von + STUECK_S + VERZUG_S {
                break;
            }
            let dt = t - p[i - 1].t;
            if t <= von + STUECK_S {
                laengste = laengste.max(dt);
                if let (Some(x), Some(y)) = (p[i - 1].m, p[i].m) {
                    eben += (y - x) * steigung[i].map_or(1.0, aufwand);
                    zeit += dt;
                }
            }
            if let Some(h) = p[i].puls.filter(|_| t > von + VERZUG_S && dt <= PAUSE_S) {
                n += dt;
                summe += h * dt;
                quadrat += h * h * dt;
            }
        }
        von += STUECK_S;
        if laengste > 15.0 || zeit < 0.8 * STUECK_S || n < 0.8 * STUECK_S {
            continue;
        }
        let (tempo, puls) = (eben / zeit * 60.0, summe / n);
        let streuung = (quadrat / n - puls * puls).max(0.0).sqrt();
        let x = reserve(puls, g);
        // Gehen und Sprints folgen einer anderen Formel, unruhige Stuecke taeuschen.
        if (100.0..350.0).contains(&tempo) && streuung < 8.0 && x >= RESERVE_MIN {
            werte.push(JE_TEMPO * tempo / x + RUHE);
        }
    }
    if werte.len() < 2 {
        return None;
    }
    median(&mut werte).filter(|w| (15.0..95.0).contains(w))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ausdauer {
    pub vo2max: f64,
    /// Tempo an der zweiten Schwelle in Sekunden je km.
    pub schwelle_s_km: f64,
    pub laeufe: usize,
}

/// Aus den Einzelwerten der letzten sechs Wochen. Ein Lauf allein schwankt zu stark.
pub fn ausdauer(einzelwerte: &[f64]) -> Option<Ausdauer> {
    let mut w = einzelwerte.to_vec();
    if w.len() < LAEUFE_MIN {
        return None;
    }
    let vo2max = median(&mut w)?;
    Some(Ausdauer { vo2max, schwelle_s_km: 60_000.0 / (SCHWELLE * (vo2max - RUHE) / JE_TEMPO), laeufe: w.len() })
}
