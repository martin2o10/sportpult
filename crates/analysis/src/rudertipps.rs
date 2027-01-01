//! Tipps aus den Daten genau einer Rudereinheit: Einteilung, Schlagzahl, Puls
//! und Drag-Faktor. Regeln, Grenzen und Quellen: docs/sportwissen.md,
//! Abschnitt "Rudertipps". Kraftkurve und Zuglaenge liefert das Logbook nicht,
//! deshalb gibt es keine Aussage zur Technik im einzelnen Zug.

use sportpult_verlauf::Punkt;

use crate::text::{de, mmss};
use crate::tipps::{self, Tipp};

/// Mehr Beobachtungen zeigt die App nicht, dazu kommen Drag-Faktor und Vorschlag.
const BEOBACHTUNGEN: usize = 2;
/// Kuerzere Einheiten lassen sich nicht sinnvoll in Viertel teilen.
const MIN_EINTEILUNG_S: f64 = 480.0;
const LANG_S: f64 = 1200.0;
/// Ab diesem Unterschied im Tempo gilt eine Einheit als ungleich eingeteilt.
const TEMPO_ANDERS: f64 = 0.02;
/// Solche Spruenge am Anfang oder Ende sind eher Ein- oder Ausrudern.
const EIN_AUSRUDERN: f64 = 0.08;
/// So viele Einheiten lang gibt es den Aufbau fuer Einsteiger.
const EINSTEIGER: i64 = 24;
/// Wie bei "aehnliche Einheiten" (E6).
const DRAG_ANDERS: f64 = 10.0;
const DRAG_HOCH: f64 = 140.0;
const DRAG_NIEDRIG: f64 = 90.0;

/// Ein Intervall aus dem Logbook, Pausen nicht mitgezaehlt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intervall {
    pub zeit_s: f64,
    pub distanz_m: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Einheit<'a> {
    /// Rudereinheiten der letzten zwoelf Monate.
    pub anzahl: i64,
    pub dauer_s: f64,
    /// Sekunden pro 500 m.
    pub split_s: Option<f64>,
    pub schlagzahl: Option<f64>,
    pub drag: Option<f64>,
    /// Mittlerer Drag-Faktor der letzten Einheiten davor.
    pub drag_ueblich: Option<f64>,
    /// Schlagdaten oder Teilstuecke; jeder Punkt gilt fuer die Zeit seit dem vorigen.
    pub punkte: &'a [Punkt],
    pub intervalle: &'a [Intervall],
    /// Anteil der Zeit im lockeren Pulsbereich.
    pub anteil_locker: Option<f64>,
}

/// Meter zur Zeit `t`, linear zwischen den Punkten.
fn meter_bei(p: &[Punkt], t: f64) -> Option<f64> {
    let i = p.partition_point(|x| x.t < t);
    let b = p.get(i).or(p.last())?;
    if i == 0 || b.t <= p[i - 1].t {
        return b.m;
    }
    let a = &p[i - 1];
    Some(a.m? + (b.m? - a.m?) * ((t - a.t) / (b.t - a.t)).min(1.0))
}

/// Sekunden pro 500 m zwischen zwei Zeitpunkten.
fn tempo(p: &[Punkt], von: f64, bis: f64) -> Option<f64> {
    let m = meter_bei(p, bis)? - meter_bei(p, von)?;
    (m > 0.0 && bis > von).then(|| (bis - von) / m * 500.0)
}

/// Zeitlich gewichtetes Mittel. None, wenn mehr als die Haelfte fehlt.
fn mittel(p: &[Punkt], von: f64, bis: f64, feld: fn(&Punkt) -> Option<f64>) -> Option<f64> {
    let (mut summe, mut zeit) = (0.0, 0.0);
    for w in p.windows(2) {
        let dt = w[1].t.min(bis) - w[0].t.max(von);
        if let Some(x) = feld(&w[1]).filter(|x| dt > 0.0 && *x > 0.0) {
            summe += x * dt;
            zeit += dt;
        }
    }
    (zeit > 0.0 && zeit >= (bis - von) * 0.5).then(|| summe / zeit)
}

/// Selbst gesteuerte Wechsel (eine Minute schnell, eine locker) sind keine
/// schlechte Einteilung: dann springt das Tempo von Block zu Block.
fn wechselnd(p: &[Punkt], ende: f64) -> bool {
    let n = (ende / 30.0) as usize;
    let t: Vec<f64> = (0..n).filter_map(|i| tempo(p, i as f64 * 30.0, (i + 1) as f64 * 30.0)).collect();
    t.len() > 1 && t.windows(2).map(|w| (w[1] / w[0] - 1.0).abs()).sum::<f64>() / (t.len() - 1) as f64 > 0.04
}

fn tipp(titel: &'static str, text: String, begriffe: &'static [&'static str], quelle: Option<&'static str>) -> Tipp {
    Tipp { titel, text, begriffe, quelle }
}

/// Einteilung in Vierteln. Der zweite Wert sagt, ob es etwas zu verbessern gibt.
fn einteilung(p: &[Punkt], ende: f64, schnitt: f64) -> Option<(Tipp, bool)> {
    let v: Vec<f64> = (0..4).map(|i| tempo(p, ende * i as f64 / 4.0, ende * (i + 1) as f64 / 4.0)).collect::<Option<_>>()?;
    let sprung = |a: f64, b: f64| b / a - 1.0;
    let ausrudern = sprung(v[2], v[3]) > EIN_AUSRUDERN && sprung(v[0], v[2]).abs() < 0.03;
    let einrudern = sprung(v[1], v[0]) > EIN_AUSRUDERN;
    if ausrudern || einrudern {
        return None;
    }
    let (erstes, letztes, im_schnitt) = (mmss(v[0]), mmss(v[3]), mmss(schnitt));
    let d = sprung(v[0], v[3]);
    Some(if d >= TEMPO_ANDERS {
        (tipp(
            "Ruhiger beginnen",
            format!("Im ersten Viertel hast du {erstes} pro 500 m gerudert, im letzten nur noch {letztes}. Das spricht dafür, dass du zu schnell gestartet bist. Beginne eine ähnliche Einheit beim nächsten Mal mit etwa {im_schnitt} und werde erst am Ende schneller, wenn noch Kraft da ist."),
            &["tempo500"],
            Some("C2-Einteilung"),
        ), true)
    } else if d <= -TEMPO_ANDERS {
        (tipp(
            "Gut eingeteilt",
            format!("Du bist ruhig gestartet und wurdest schneller: von {erstes} pro 500 m im ersten Viertel auf {letztes} im letzten. Soll die nächste ähnliche Einheit fordernder werden, beginne gleich mit etwa {im_schnitt}."),
            &["tempo500"],
            Some("C2-Einteilung"),
        ), false)
    } else {
        (tipp(
            "Gleichmäßig gerudert",
            format!("Dein Tempo blieb vom ersten bis zum letzten Viertel fast gleich, im Schnitt {im_schnitt} pro 500 m. So teilst du dir die Kraft gut ein. Soll die nächste ähnliche Einheit fordernder werden, rudere sie eine Sekunde schneller, also mit {}.", mmss(schnitt.round() - 1.0)),
            &["tempo500"],
            Some("C2-Einteilung"),
        ), false)
    })
}

/// Nur gleich lange Intervalle lassen sich vergleichen.
fn intervalle(i: &[Intervall]) -> Option<(Tipp, bool)> {
    let gleich = |f: fn(&Intervall) -> f64| i.iter().all(|x| (f(x) / f(&i[0]) - 1.0).abs() <= 0.02);
    if i.len() < 3 || !(gleich(|x| x.zeit_s) || gleich(|x| x.distanz_m)) {
        return None;
    }
    let split = |x: &Intervall| x.zeit_s / x.distanz_m * 500.0;
    let (erstes, letztes) = (split(&i[0]), split(&i[i.len() - 1]));
    let schnitt = mmss(i.iter().map(|x| x.zeit_s).sum::<f64>() / i.iter().map(|x| x.distanz_m).sum::<f64>() * 500.0);
    Some(if letztes / erstes - 1.0 >= TEMPO_ANDERS {
        (tipp(
            "Erstes Intervall bremsen",
            format!("Dein erstes Intervall war mit {} pro 500 m schneller als dein letztes mit {}. Rudere beim nächsten Mal alle {} von Anfang an mit etwa {schnitt}, dann reicht die Kraft bis zum Schluss.", mmss(erstes), mmss(letztes), i.len()),
            &["tempo500"],
            Some("C2-Einteilung"),
        ), true)
    } else {
        (tipp(
            "Intervalle gut eingeteilt",
            format!("Du hast bis zum letzten Intervall nicht nachgelassen: {} pro 500 m im ersten, {} im letzten. Soll es beim nächsten Mal fordernder werden, rudere jedes Intervall eine Sekunde schneller oder mach eines mehr.", mmss(erstes), mmss(letztes)),
            &["tempo500"],
            Some("C2-Einteilung"),
        ), false)
    })
}

/// Mehr Schlaege ohne mehr Tempo: jeder Schlag bringt weniger.
fn mehr_schlaege(p: &[Punkt], ende: f64) -> Option<Tipp> {
    let h = ende / 2.0;
    let (s1, s2) = (mittel(p, 0.0, h, |x| x.takt)?, mittel(p, h, ende, |x| x.takt)?);
    let (t1, t2) = (tempo(p, 0.0, h)?, tempo(p, h, ende)?);
    (s2 - s1 >= 1.5 && t2 >= t1 * 0.995).then(|| tipp(
        "Mehr Kraft statt mehr Schläge",
        format!("In der zweiten Hälfte hast du {} statt {} Schläge pro Minute gemacht und warst trotzdem nicht schneller. Jeder Schlag hat dich also weniger weit gebracht. Wenn dir das wieder auffällt, geh um zwei Schläge herunter und drück dafür die Beine kräftiger weg.", de(s2, 0), de(s1, 0)),
        &["schlagzahl", "zug"],
        Some("C2-Schlagzahl"),
    ))
}

/// Puls steigt, obwohl das Tempo nicht steigt. Die ersten fuenf Minuten zaehlen
/// nicht, da klettert der Puls immer.
fn puls_steigt(p: &[Punkt], ende: f64) -> Option<Tipp> {
    let ab = 300.0;
    if ende < LANG_S {
        return None;
    }
    let h = (ab + ende) / 2.0;
    let (p1, p2) = (mittel(p, ab, h, |x| x.puls)?, mittel(p, h, ende, |x| x.puls)?);
    let (t1, t2) = (tempo(p, ab, h)?, tempo(p, h, ende)?);
    (p2 / p1 >= 1.05 && t2 >= t1 * 0.995).then(|| tipp(
        "Dein Puls ist gestiegen",
        format!("Dein Puls stieg von {} auf {}, obwohl du nicht schneller wurdest. Bei langen Einheiten ist das normal, Wärme und zu wenig Trinken verstärken es. Sollte die Einheit locker sein, rudere beim nächsten Mal von Anfang an etwa fünf Sekunden pro 500 m langsamer.", de(p1, 0), de(p2, 0)),
        &["drift", "locker"],
        None,
    ))
}

fn unruhige_schlagzahl(p: &[Punkt], ende: f64) -> Option<Tipp> {
    let mut b: Vec<f64> = (0..(ende / 30.0) as usize).filter_map(|i| mittel(p, i as f64 * 30.0, (i + 1) as f64 * 30.0, |x| x.takt)).collect();
    if b.len() < 10 {
        return None;
    }
    b.sort_by(f64::total_cmp);
    let (tief, hoch) = (b[b.len() / 10], b[b.len() - 1 - b.len() / 10]);
    (hoch - tief >= 4.0).then(|| tipp(
        "Einen Rhythmus halten",
        format!("Deine Schlagzahl lag mal bei {}, mal bei {} pro Minute. War das nicht so geplant, such dir beim nächsten Mal eine feste Zahl aus und halte sie zehn Minuten lang. Die aktuelle Schlagzahl steht oben auf dem Monitor.", de(tief, 0), de(hoch, 0)),
        &["schlagzahl"],
        Some("C2-Langsam"),
    ))
}

fn drag(e: &Einheit, nachgelassen: bool) -> Option<Tipp> {
    let d = e.drag?;
    let wert = de(d, 0);
    let ueblich = e.drag_ueblich.map(|u| de(u, 0));
    let anders = e.drag_ueblich.map_or(0.0, |u| d - u);
    let (titel, text) = if d > DRAG_HOCH && e.dauer_s >= LANG_S {
        let folge = if nachgelassen { " Das kann dazu beigetragen haben, dass dein Tempo nachließ." } else { "" };
        ("Hebel etwas niedriger stellen", format!("Dein Drag-Faktor lag bei {wert}. Für eine so lange Einheit ist das ein hoher Widerstand, er ermüdet die Muskeln schneller.{folge} Stell den Hebel am Schwungrad eine Stufe niedriger und probiere, ob du das Tempo damit leichter hältst."))
    } else if let Some(u) = ueblich.as_ref().filter(|_| anders >= DRAG_ANDERS) {
        ("Widerstand war höher als sonst", format!("Dein Drag-Faktor lag bei {wert}, sonst meist bei {u}. Jeder Schlag fühlte sich dadurch schwerer an. War das keine Absicht, stell den Hebel vor dem nächsten Start niedriger, bis der Monitor wieder etwa {u} zeigt."))
    } else if let Some(u) = ueblich.as_ref().filter(|_| anders <= -DRAG_ANDERS) {
        ("Widerstand war niedriger als sonst", format!("Dein Drag-Faktor lag bei {wert}, sonst meist bei {u}. Bei weniger Widerstand macht man für dasselbe Tempo meist mehr Schläge, und der Puls liegt etwas höher. War das keine Absicht, stell den Hebel vor dem nächsten Start höher, bis der Monitor wieder etwa {u} zeigt."))
    } else if d < DRAG_NIEDRIG {
        ("Wenig Widerstand", format!("Dein Drag-Faktor lag bei {wert}, das ist wenig Widerstand. Dafür musst du am Anfang des Zugs sehr schnell zutreten. Fühlt sich der Zug dort leer an, stell den Hebel eine Stufe höher."))
    } else {
        let wie = ueblich.map_or(String::new(), |_| " und damit wie gewohnt".into());
        ("Hebel so lassen", format!("Dein Drag-Faktor lag bei {wert}{wie}. Daran musst du nichts ändern. Mit gleichem Widerstand kannst du deine Einheiten gut vergleichen."))
    };
    let quelle = if titel == "Widerstand war niedriger als sonst" { "Kane 2008" } else { "C2-Damper" };
    Some(tipp(titel, text, &["drag", "damper"], Some(quelle)))
}

/// Dasselbe Tempo mit zwei Schlaegen weniger, nicht unter 20.
fn weniger_schlaege(e: &Einheit) -> Option<Tipp> {
    let (s, t) = (e.schlagzahl?.round(), e.split_s?);
    (s >= 22.0).then(|| tipp(
        "Übung für das nächste Mal",
        format!("Du hast {} pro 500 m mit {} Schlägen pro Minute gerudert. Versuch, dasselbe Tempo zehn Minuten lang mit {} Schlägen zu halten. So lernst du, mehr Kraft in jeden einzelnen Schlag zu legen.", mmss(t), de(s, 0), de(s - 2.0, 0)),
        &["schlagzahl", "tempo500"],
        Some("C2-Langsam"),
    ))
}

/// Erst was besser geht, dann Lob, dann Drag-Faktor und Vorschlag. Mindestens
/// einen Tipp gibt es immer.
pub fn tipps(e: &Einheit) -> Vec<Tipp> {
    let ende = e.punkte.last().map_or(0.0, |p| p.t);
    let stetig = e.intervalle.is_empty() && e.punkte.len() >= 4 && ende >= MIN_EINTEILUNG_S && !wechselnd(e.punkte, ende);
    let teilung = if !e.intervalle.is_empty() {
        intervalle(e.intervalle)
    } else if stetig {
        e.split_s.or_else(|| tempo(e.punkte, 0.0, ende)).and_then(|s| einteilung(e.punkte, ende, s))
    } else {
        None
    };
    let nachgelassen = teilung.as_ref().is_some_and(|t| t.1);
    let (besser, lob) = match teilung {
        Some((t, true)) => (Some(t), None),
        Some((t, false)) => (None, Some(t)),
        None => (None, None),
    };
    let mut t: Vec<Tipp> = Vec::new();
    t.extend(besser);
    if stetig {
        t.extend(mehr_schlaege(e.punkte, ende));
        t.extend(puls_steigt(e.punkte, ende));
    }
    if let Some(s) = e.schlagzahl.filter(|s| *s > 28.5 && e.dauer_s >= LANG_S && e.intervalle.is_empty()) {
        t.push(tipp(
            "Ruhiger rudern",
            format!("Du hattest im Schnitt {} Schläge pro Minute. Für längere Einheiten nennt Concept2 24 bis 28 als angenehm. Drück die Beine kräftig weg und lass dir beim Vorrollen Zeit, das bringt mehr als schnelle Schläge.", de(s, 0)),
            &["schlagzahl"],
            Some("C2-Schlagzahl"),
        ));
    }
    // Die steigende Schlagzahl ist schon gesagt.
    if stetig && !t.iter().any(|x| x.begriffe.contains(&"schlagzahl")) {
        t.extend(unruhige_schlagzahl(e.punkte, ende));
    }
    let hart = tipps::harte_einheit(e.anteil_locker);
    let war_hart = hart.is_some();
    t.extend(hart);
    t.extend(lob);
    t.truncate(BEOBACHTUNGEN);
    let beobachtet = t.len();
    t.extend(drag(e, nachgelassen));
    if e.anzahl <= EINSTEIGER {
        if beobachtet == 0 {
            t.push(tipps::ablauf());
        }
        // Nach einer harten Einheit soll die naechste ruhig sein.
        if !war_hart {
            t.push(tipps::rudern_naechste(e.anzahl));
        }
    } else if beobachtet < BEOBACHTUNGEN {
        t.extend(weniger_schlaege(e));
    }
    if t.is_empty() {
        t.push(tipps::ablauf());
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein Punkt alle 3 Sekunden; `f` liefert Tempo, Schlagzahl und Puls zum Anteil 0 bis 1.
    fn fahrt(dauer: f64, f: impl Fn(f64) -> (f64, f64, f64)) -> Vec<Punkt> {
        let mut m = 0.0;
        (0..=(dauer / 3.0) as usize)
            .map(|i| {
                let t = i as f64 * 3.0;
                let (split, takt, puls) = f(t / dauer);
                if i > 0 {
                    m += 1500.0 / split;
                }
                Punkt { t, m: Some(m), takt: Some(takt), puls: Some(puls), ..Default::default() }
            })
            .collect()
    }

    fn geuebt(p: &[Punkt]) -> Einheit<'_> {
        Einheit { anzahl: 100, dauer_s: p.last().unwrap().t, schlagzahl: Some(24.0), punkte: p, ..Default::default() }
    }

    fn titel(e: &Einheit) -> Vec<&'static str> {
        tipps(e).iter().map(|t| t.titel).collect()
    }

    #[test]
    fn zu_schnell_begonnen() {
        let p = fahrt(1800.0, |x| (130.0 + 13.0 * x, 24.0, 150.0));
        let e = Einheit { split_s: Some(136.0), ..geuebt(&p) };
        let t = tipps(&e);
        assert_eq!(t[0].titel, "Ruhiger beginnen");
        // Viertelmittel rund 131,6 und 141,4; Start mit dem Schnitt
        assert!(t[0].text.contains("2:12") && t[0].text.contains("2:21") && t[0].text.contains("etwa 2:16"), "{}", t[0].text);
        // Mit hohem Widerstand nennt der Tipp beides zusammen
        let t = tipps(&Einheit { drag: Some(160.0), ..e });
        let d = t.iter().find(|t| t.titel == "Hebel etwas niedriger stellen").unwrap();
        assert!(d.text.contains("dein Tempo nachließ"));
    }

    #[test]
    fn gleichmaessig_und_schneller_werdend() {
        let p = fahrt(1800.0, |_| (135.0, 24.0, 140.0));
        let t = tipps(&Einheit { split_s: Some(135.0), ..geuebt(&p) });
        assert_eq!(t[0].titel, "Gleichmäßig gerudert");
        assert!(t[0].text.contains("mit 2:14"), "{}", t[0].text);
        assert_eq!(t[1].titel, "Übung für das nächste Mal");
        assert!(t[1].text.contains("mit 22 Schlägen"));
        let p = fahrt(1800.0, |x| (140.0 - 8.0 * x, 24.0, 140.0));
        assert_eq!(titel(&geuebt(&p))[0], "Gut eingeteilt");
    }

    #[test]
    fn ein_und_ausrudern_und_wechsel_sind_keine_schlechte_einteilung() {
        let aus = fahrt(1800.0, |x| (if x > 0.8 { 165.0 } else { 130.0 }, 24.0, 140.0));
        let ein = fahrt(1800.0, |x| (if x < 0.2 { 165.0 } else { 130.0 }, 24.0, 140.0));
        let wechsel = fahrt(1800.0, |x| (if (x * 30.0) as i64 % 2 == 0 { 115.0 + 8.0 * x } else { 150.0 + 8.0 * x }, 24.0, 140.0));
        for p in [&aus, &ein, &wechsel] {
            let t = titel(&geuebt(p));
            assert!(!t.iter().any(|t| ["Ruhiger beginnen", "Gut eingeteilt", "Gleichmäßig gerudert"].contains(t)), "{t:?}");
        }
    }

    #[test]
    fn schlagzahl_und_puls() {
        let p = fahrt(1800.0, |x| (135.0, if x < 0.5 { 22.0 } else { 25.0 }, 130.0 + 22.0 * x));
        assert_eq!(titel(&geuebt(&p)), ["Mehr Kraft statt mehr Schläge", "Dein Puls ist gestiegen"]);
        // Mehr Schlaege und dabei schneller: kein Tipp
        let p = fahrt(1800.0, |x| (if x < 0.5 { 135.0 } else { 131.0 }, if x < 0.5 { 22.0 } else { 25.0 }, 140.0));
        assert!(!titel(&geuebt(&p)).contains(&"Mehr Kraft statt mehr Schläge"));
        // Am Anfang klettert der Puls immer
        let p = fahrt(1800.0, |x| (135.0, 24.0, if x < 0.15 { 100.0 } else { 140.0 }));
        assert!(!titel(&geuebt(&p)).contains(&"Dein Puls ist gestiegen"));
        let p = fahrt(1800.0, |x| (135.0, if (x * 10.0) as i64 % 2 == 0 { 21.0 } else { 27.0 }, 140.0));
        assert!(titel(&geuebt(&p)).contains(&"Einen Rhythmus halten"));
        assert!(titel(&Einheit { schlagzahl: Some(30.0), ..geuebt(&p) }).contains(&"Ruhiger rudern"));
    }

    #[test]
    fn gleich_lange_intervalle() {
        let i = |splits: &[f64]| splits.iter().map(|s| Intervall { zeit_s: *s, distanz_m: 500.0 }).collect::<Vec<_>>();
        let e = |i: &[Intervall]| tipps(&Einheit { anzahl: 100, dauer_s: 500.0, intervalle: i, ..Default::default() });
        let t = e(&i(&[115.0, 120.0, 122.0, 123.0]));
        assert_eq!(t[0].titel, "Erstes Intervall bremsen");
        assert!(t[0].text.contains("alle 4") && t[0].text.contains("etwa 2:00"), "{}", t[0].text);
        assert_eq!(e(&i(&[120.0, 120.0, 119.0]))[0].titel, "Intervalle gut eingeteilt");
        // Pyramide: nicht vergleichbar
        let pyramide = [Intervall { zeit_s: 60.0, distanz_m: 270.0 }, Intervall { zeit_s: 120.0, distanz_m: 500.0 }, Intervall { zeit_s: 180.0, distanz_m: 700.0 }];
        assert_eq!(e(&pyramide)[0].titel, "Der Ablauf");
    }

    #[test]
    fn drag_gegen_den_ueblichen_wert() {
        let e = |d: f64, u: Option<f64>, dauer_s: f64| {
            tipps(&Einheit { anzahl: 100, dauer_s, drag: Some(d), drag_ueblich: u, ..Default::default() })[0].clone()
        };
        assert_eq!(e(130.0, Some(118.0), 1800.0).titel, "Widerstand war höher als sonst");
        assert_eq!(e(105.0, Some(118.0), 1800.0).titel, "Widerstand war niedriger als sonst");
        assert_eq!(e(160.0, Some(160.0), 1800.0).titel, "Hebel etwas niedriger stellen");
        // Kurze Einheiten vertragen mehr Widerstand
        assert_eq!(e(160.0, Some(160.0), 600.0).titel, "Hebel so lassen");
        assert_eq!(e(80.0, None, 1800.0).titel, "Wenig Widerstand");
        assert!(e(118.0, Some(120.0), 1800.0).text.contains("wie gewohnt"));
        assert!(!e(118.0, None, 1800.0).text.contains("gewohnt"));
    }

    #[test]
    fn immer_ein_tipp_und_nie_zu_viele() {
        assert_eq!(titel(&Einheit { anzahl: 100, dauer_s: 600.0, ..Default::default() }), ["Der Ablauf"]);
        let p = fahrt(1800.0, |x| (130.0 + 12.0 * x, if x < 0.5 { 22.0 } else { 25.0 }, 130.0 + 22.0 * x));
        let e = Einheit { anzahl: 5, drag: Some(118.0), ..geuebt(&p) };
        assert_eq!(titel(&e), ["Ruhiger beginnen", "Mehr Kraft statt mehr Schläge", "Hebel so lassen", "Vorschlag für die nächste Rudereinheit"]);
        let p = fahrt(1800.0, |_| (135.0, 24.0, 175.0));
        let e = Einheit { anzahl: 5, anteil_locker: Some(0.1), ..geuebt(&p) };
        assert_eq!(titel(&e), ["Nach harten Einheiten locker weitermachen", "Gleichmäßig gerudert"]);
    }
}
