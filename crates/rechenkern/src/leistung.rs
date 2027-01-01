//! Kennwerte aus einem Leistungsmesser. Zeiten und Tempo beim Laufen rechnet
//! `sportpult_verlauf::rechnen`.

use sportpult_verlauf::rechnen::PAUSE_S;

use crate::Verlauf;

/// Watt je Sekunde. Luecken bis `PAUSE_S` behalten den letzten Wert, laengere
/// zaehlen als null.
pub fn sekundenwerte(v: &Verlauf) -> Vec<f64> {
    let p: Vec<(f64, f64)> = v.punkte.iter().filter_map(|p| Some((p.t, p.watt?))).collect();
    let (Some(erster), Some(letzter)) = (p.first(), p.last()) else { return Vec::new() };
    let mut i = 0;
    (0..=(letzter.0 - erster.0) as usize)
        .map(|s| {
            let t = erster.0 + s as f64;
            while i + 1 < p.len() && p[i + 1].0 <= t {
                i += 1;
            }
            if t - p[i].0 <= PAUSE_S { p[i].1 } else { 0.0 }
        })
        .collect()
}

fn gleitend(w: &[f64], n: usize) -> Vec<f64> {
    if n == 0 || w.len() < n {
        return Vec::new();
    }
    let mut summe: f64 = w[..n].iter().sum();
    let mut out = vec![summe / n as f64];
    for i in n..w.len() {
        summe += w[i] - w[i - n];
        out.push(summe / n as f64);
    }
    out
}

/// Hoechste Durchschnittsleistung ueber `sekunden`.
pub fn beste(watt: &[f64], sekunden: usize) -> Option<f64> {
    gleitend(watt, sekunden).into_iter().max_by(f64::total_cmp)
}

/// Normalisierte Leistung nach Coggan: gewichtet Spitzen staerker.
pub fn normalisiert(watt: &[f64]) -> Option<f64> {
    let g = gleitend(watt, 30);
    (!g.is_empty()).then(|| (g.iter().map(|x| x.powi(4)).sum::<f64>() / g.len() as f64).powf(0.25))
}

/// Schwellenleistung nach der 20-Minuten-Regel. Nur brauchbar, wenn darin eine
/// wirklich harte Fahrt steckt, sonst zu niedrig.
pub fn schwelle_aus_20_min(beste_20_min: f64) -> f64 {
    0.95 * beste_20_min
}
