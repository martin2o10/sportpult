//! Alle Werte sind erfunden.

use sportpult_rechenkern::belastung::{belastung, Eingabe};
use sportpult_rechenkern::katalog::{moeglich, Daten, KATALOG};
use sportpult_rechenkern::{ausdauer, energie, hoehe, leistung, puls, Guete, Koerper, Punkt, Sport, Verlauf};

const K: Koerper = Koerper { hfmax: Some(190.0), ruhepuls: Some(50.0), gewicht_kg: Some(70.0) };

fn nah(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} statt {b}");
}

fn mit_puls(min: f64, p: f64) -> f64 {
    belastung(&Eingabe { dauer_s: min * 60.0, puls: Some(&[(p, min * 60.0)]), ..Default::default() }, Sport::Laufen, &K).zahl
}

/// Ein Punkt je Sekunde: Tempo in m/min, Puls, Hoehe aus der Strecke.
fn lauf(min: usize, tempo: f64, p: f64, h: impl Fn(f64) -> f64) -> Verlauf {
    let punkte = (0..=min * 60)
        .map(|s| {
            let m = s as f64 * tempo / 60.0;
            Punkt { t: s as f64, m: Some(m), hoehe: Some(h(m)), puls: Some(p), ..Default::default() }
        })
        .collect();
    Verlauf { punkte, runden: vec![] }
}

#[test]
fn hfmax_ohne_messfehler() {
    let mut w: Vec<f64> = (0..9).map(|i| 160.0 + i as f64).collect();
    assert_eq!(puls::hfmax(&w), None);
    w.extend([212.0, 230.0, 20.0]);
    assert_eq!(puls::hfmax(&w), Some(167.0));
    assert_eq!(puls::hfmax(&[120.0; 20]), None, "nie angestrengt heisst unbekannt");
}

#[test]
fn belastung_waechst_mit_dauer_und_haerte() {
    assert!(mit_puls(60.0, 140.0) > mit_puls(30.0, 140.0));
    assert!(mit_puls(120.0, 140.0) < 2.0 * mit_puls(60.0, 140.0));
    assert!(mit_puls(30.0, 175.0) > mit_puls(60.0, 125.0), "kurz und hart gegen lang und locker");
    nah(mit_puls(60.0, 141.0), 103.0, 2.0);
    // Auf dem Rad ist derselbe Puls haerter.
    let rad = belastung(&Eingabe { dauer_s: 3600.0, puls_mittel: Some(140.0), ..Default::default() }, Sport::Rad, &K);
    assert!(rad.zahl > mit_puls(60.0, 140.0));
}

#[test]
fn belastung_nimmt_das_beste_was_da_ist() {
    let verlauf = [(120.0, 1800.0), (170.0, 1800.0)];
    let voll = Eingabe { dauer_s: 3600.0, puls: Some(&verlauf), puls_mittel: Some(145.0), anstrengung: Some(5.0), ..Default::default() };
    let b = |e: &Eingabe, k: &Koerper| belastung(e, Sport::Laufen, k);
    let genau = b(&voll, &K);
    assert_eq!(genau.guete, Guete::Genau);
    let mittel = b(&Eingabe { puls: None, ..voll }, &K);
    assert_eq!(mittel.guete, Guete::Mittel);
    assert!(mittel.zahl < genau.zahl, "der Durchschnitt verdeckt harte Abschnitte");
    // Ein Verlauf ueber weniger als die halbe Zeit taugt nicht.
    assert_eq!(b(&Eingabe { puls: Some(&verlauf[..1]), dauer_s: 5400.0, ..voll }, &K).guete, Guete::Mittel);
    // Ohne maximale Herzfrequenz sagt der Puls nichts.
    let gefuehl = b(&voll, &Koerper::default());
    assert_eq!(gefuehl, b(&Eingabe { dauer_s: 3600.0, anstrengung: Some(5.0), ..Default::default() }, &K));
    let dauer = b(&Eingabe { dauer_s: 3600.0, ..Default::default() }, &Koerper::default());
    assert_eq!(dauer.guete, Guete::Grob);
    // Alle Wege liegen in derselben Groessenordnung, sonst passen Wochen nicht zusammen.
    for w in [mittel.zahl, gefuehl.zahl, dauer.zahl] {
        assert!((0.4..2.5).contains(&(w / genau.zahl)), "{w} gegen {}", genau.zahl);
    }
}

#[test]
fn kraft_zaehlt_nach_anstrengung() {
    let e = Eingabe { dauer_s: 3600.0, puls_mittel: Some(100.0), anstrengung: Some(8.0), ..Default::default() };
    assert_eq!(belastung(&e, Sport::Kraft, &K).zahl, 240.0);
    assert_eq!(belastung(&Eingabe { anstrengung: None, kraft_ueblich: Some(6.0), ..e }, Sport::Kraft, &K).zahl, 180.0);
}

#[test]
fn vo2max_aus_ruhigem_lauf() {
    // 180 m/min kosten 36 ml ueber Ruhe, 134 Schlaege sind 60 % der Reserve.
    let v = lauf(40, 180.0, 134.0, |_| 100.0);
    nah(ausdauer::vo2max_lauf(&v, &K).unwrap(), 63.5, 0.1);
    // Bergauf ist dasselbe Tempo mehr wert.
    assert!(ausdauer::vo2max_lauf(&lauf(40, 120.0, 134.0, |m| m * 0.05), &K).unwrap() > 63.5 * 120.0 / 180.0);
    assert!(ausdauer::vo2max_lauf(&v, &Koerper::default()).is_none());
    assert!(ausdauer::vo2max_lauf(&lauf(12, 180.0, 134.0, |_| 100.0), &K).is_none(), "zu kurz");
    assert!(ausdauer::vo2max_lauf(&lauf(40, 180.0, 110.0, |_| 100.0), &K).is_none(), "zu locker");
    assert!(ausdauer::ausdauer(&[50.0; 3]).is_none());
    let a = ausdauer::ausdauer(&[48.0, 50.0, 90.0, 50.0, 52.0]).unwrap();
    assert_eq!(a.vo2max, 50.0);
    nah(a.schwelle_s_km, 300.0, 1.0);
}

#[test]
fn schwellen_liegen_zwischen_ruhe_und_maximum() {
    let (eins, zwei) = puls::schwellen(&K, Sport::Laufen).unwrap();
    nah(eins, 152.2, 0.1);
    nah(zwei, 171.8, 0.1);
}

#[test]
fn hoehenmeter_mit_und_ohne_luftdruckmesser() {
    // Vier Wellen zu 50 m ueber 8 km
    let welle = |m: f64| 25.0 - 25.0 * (m / 2000.0 * std::f64::consts::TAU).cos();
    let h = hoehe::hoehenmeter(&lauf(40, 200.0, 140.0, |m| welle(m) + if (m as i64) % 2 == 0 { 0.2 } else { -0.2 })).unwrap();
    assert_eq!(h.guete, Guete::Genau);
    nah(h.auf_m, 200.0, 8.0);
    // GPS-Hoehe, die von Punkt zu Punkt um bis zu 8 m springt
    let springt = |m: f64| welle(m) + ((m * 12.9898).sin() * 43758.5453).fract() * 4.0;
    let h = hoehe::hoehenmeter(&lauf(40, 200.0, 140.0, springt)).unwrap();
    assert_eq!(h.guete, Guete::Grob);
    nah(h.auf_m, 200.0, 50.0);
    assert!(hoehe::hoehenmeter(&Verlauf::default()).is_none());
}

#[test]
fn leistungskurve() {
    let punkte = (0..3600).map(|s| Punkt { t: s as f64, watt: Some(if (600..900).contains(&s) { 300.0 } else { 150.0 }), ..Default::default() }).collect();
    let w = leistung::sekundenwerte(&Verlauf { punkte, runden: vec![] });
    assert_eq!(leistung::beste(&w, 300), Some(300.0));
    nah(leistung::beste(&w, 1200).unwrap(), 187.5, 0.1);
    assert!(leistung::beste(&w, 7200).is_none());
    assert!(leistung::normalisiert(&w).unwrap() > 162.5, "mehr als der Durchschnitt");
    // Eine lange Pause zaehlt als null, eine kurze Luecke nicht.
    let luecke = |t: f64| Verlauf { punkte: [0.0, t].map(|t| Punkt { t, watt: Some(200.0), ..Default::default() }).to_vec(), runden: vec![] };
    nah(leistung::sekundenwerte(&luecke(10.0)).iter().sum::<f64>(), 2200.0, 0.1);
    nah(leistung::sekundenwerte(&luecke(100.0)).iter().sum::<f64>(), 32.0 * 200.0, 0.1);
}

#[test]
fn energie_nach_bestem_weg() {
    let e = energie::Eingabe { dauer_s: 3600.0, distanz_m: Some(10_000.0), watt_mittel: Some(200.0), puls: Some(&[(140.0, 3600.0)]), vo2max: Some(50.0) };
    assert_eq!(energie::kcal(&e, Sport::Rad, &K).unwrap().zahl, 720.0);
    assert_eq!(energie::kcal(&e, Sport::Laufen, &K).unwrap().zahl, 700.0);
    assert_eq!(energie::kcal(&e, Sport::Andere, &K).unwrap().guete, Guete::Grob);
    assert!(energie::kcal(&e, Sport::Kraft, &K).is_none());
    assert!(energie::kcal(&e, Sport::Laufen, &Koerper::default()).is_none());
}

#[test]
fn katalog_sagt_was_geht() {
    // Nur Sportart, Datum und Dauer
    assert_eq!(moeglich(&[]), vec![("Umfang und Häufigkeit", 0), ("Belastung", 3)]);
    let alle = moeglich(&[Daten::Strecke, Daten::Streckenverlauf, Daten::Hoehenverlauf, Daten::PulsMittel, Daten::Pulsverlauf, Daten::Watt, Daten::Anstrengung, Daten::Kraftsaetze, Daten::HfMax, Daten::Ruhepuls, Daten::Hrv, Daten::Schlaf, Daten::Gewicht]);
    assert_eq!(alle.len(), KATALOG.len());
    assert!(alle.iter().all(|a| a.1 == 0));
}
