//! Hoehenmeter aus einer Aufzeichnung.

use sportpult_verlauf::rechnen::{auf_ab, glaetten, GLATT_M};

use crate::{Guete, Verlauf};

/// Springt die Hoehe zwischen zwei Punkten so oft so weit, stammt sie aus GPS
/// oder einer Karte und nicht aus einem Luftdruckmesser.
const SPRUNG_M: f64 = 2.5;
/// Dann muss viel staerker geglaettet werden.
const GLATT_GROB_M: f64 = 500.0;
const SCHWELLE_GROB_M: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hoehenmeter {
    pub auf_m: f64,
    pub ab_m: f64,
    pub guete: Guete,
}

pub fn hoehenmeter(v: &Verlauf) -> Option<Hoehenmeter> {
    let roh: Vec<f64> = v.punkte.iter().filter(|p| p.m.is_some()).filter_map(|p| p.hoehe).collect();
    if roh.len() < 10 {
        return None;
    }
    let mut spruenge: Vec<f64> = roh.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    spruenge.sort_by(f64::total_cmp);
    let grob = spruenge[(spruenge.len() - 1) * 95 / 100] > SPRUNG_M;
    let glatt = |fenster: f64| glaetten(&v.punkte, fenster).into_iter().flatten().collect::<Vec<_>>();
    let ((auf_m, ab_m), guete) =
        if grob { (auf_ab(&glatt(GLATT_GROB_M), SCHWELLE_GROB_M), Guete::Grob) } else { (auf_ab(&glatt(GLATT_M), 1.0), Guete::Genau) };
    Some(Hoehenmeter { auf_m, ab_m, guete })
}
