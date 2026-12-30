//! Alle Verlaeufe sind erfunden. FIT-Dateien schreibt der Test selbst.

use std::io::Write;

use sportpult_verlauf::rechnen::*;
use sportpult_verlauf::strecke;
use sportpult_verlauf::{aus_zip, lesen, Fehler, Punkt, Verlauf};

/// Gleichmaessige Punkte jede Sekunde aus (Dauer, Tempo m/s, Puls, Steigung).
fn lauf(stuecke: &[(usize, f64, f64, f64)]) -> Verlauf {
    let (mut m, mut h, mut t) = (0.0, 500.0, 0.0);
    let mut punkte = vec![Punkt { t, m: Some(m), hoehe: Some(h), puls: Some(stuecke[0].2), ..Default::default() }];
    for (dauer, tempo, puls, steigung) in stuecke {
        for _ in 0..*dauer {
            t += 1.0;
            m += tempo;
            h += tempo * steigung;
            punkte.push(Punkt { t, m: Some(m), hoehe: Some(h), puls: Some(*puls), ..Default::default() });
        }
    }
    Verlauf { punkte, runden: vec![] }
}

fn nah(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} statt {b}");
}

#[test]
fn schnellster_abschnitt_liegt_mitten_im_lauf() {
    // 3 km in 5:00/km, 5 km in 4:00/km, 3 km in 5:00/km
    let v = lauf(&[(900, 1000.0 / 300.0, 140.0, 0.0), (1200, 1000.0 / 240.0, 165.0, 0.0), (900, 1000.0 / 300.0, 145.0, 0.0)]);
    let (s, von) = schnellster(&v, 5000.0).unwrap();
    nah(s, 1200.0, 1.0);
    nah(von, 3000.0, 5.0);
    // 10 km: die schnellen 5 plus 5 langsame
    nah(schnellster(&v, 10000.0).unwrap().0, 1200.0 + 1500.0, 1.0);
    assert!(schnellster(&v, 21097.5).is_none());
}

#[test]
fn pausen_zaehlen_im_abschnitt_mit_und_gps_spruenge_nicht() {
    let mut v = lauf(&[(1000, 3.0, 140.0, 0.0), (1000, 3.0, 140.0, 0.0)]);
    for p in v.punkte.iter_mut().skip(1001) {
        p.t += 120.0;
    }
    nah(schnellster(&v, 5000.0).unwrap().0, 5000.0 / 3.0 + 120.0, 1.0);
    nah(kennwerte(&v, true).bewegt_s, 1999.0, 1.0);
    // 5 km in 5 Minuten hat noch niemand geschafft (Auto, GPS-Sprung).
    let auto = lauf(&[(400, 16.0, 100.0, 0.0)]);
    assert!(bestzeiten(&auto, &[1000.0, 5000.0]).is_empty());
}

#[test]
fn steigung_wird_auf_die_ebene_umgerechnet() {
    nah(aufwand(0.0), 1.0, 1e-9);
    // Minetti 2002: +10 % kostet rund 1,65-mal so viel wie die Ebene
    nah(aufwand(0.10), 1.658, 0.01);
    assert!(aufwand(-0.10) < 0.65);
    let eben = kennwerte(&lauf(&[(1800, 2.5, 150.0, 0.0)]), true);
    let berg = kennwerte(&lauf(&[(1800, 2.5, 150.0, 0.10)]), true);
    nah(eben.ebene_s_km.unwrap(), 400.0, 1.0);
    nah(berg.ebene_s_km.unwrap(), 400.0 / 1.658, 3.0);
    assert!(kennwerte(&lauf(&[(1800, 7.0, 150.0, 0.0)]), false).ebene_s_km.is_none());
}

#[test]
fn drift_und_pulsverteilung() {
    // zweite Haelfte bei gleichem Tempo mit hoeherem Puls
    let v = lauf(&[(600, 3.0, 130.0, 0.0), (1800, 3.0, 140.0, 0.0), (1800, 3.0, 147.0, 0.0)]);
    let k = kennwerte(&v, true);
    nah(k.drift_pct.unwrap(), (1.0 - 140.0 / 147.0) * 100.0, 0.2);
    let p = pulsverteilung(&v.punkte);
    assert_eq!(p.iter().map(|x| x.0).collect::<Vec<_>>(), vec![130, 140, 147]);
    nah(p.iter().map(|x| x.1).sum::<f64>(), 4200.0, 0.1);
    // Unter 50 Minuten keine Aussage
    assert!(kennwerte(&lauf(&[(2400, 3.0, 140.0, 0.0)]), true).drift_pct.is_none());
}

#[test]
fn zwischenzeiten() {
    let v = lauf(&[(900, 1000.0 / 300.0, 140.0, 0.0), (750, 2.0, 160.0, 0.05)]);
    let a = abschnitte(&v, 1000.0);
    assert_eq!(a.len(), 5);
    nah(a[0].zeit_s, 300.0, 1.0);
    nah(a[3].zeit_s, 500.0, 1.0);
    nah(a[3].auf_m, 50.0, 6.0);
    nah(a[3].puls.unwrap(), 160.0, 0.5);
    assert!(a[3].ebene_s_km.unwrap() < 420.0);
    nah(a[4].bis_m - a[4].von_m, 500.0, 2.0);
}

#[test]
fn verdichten_haelt_dauer_und_strecke() {
    let v = lauf(&[(7200, 3.0, 140.0, 0.0)]);
    let b = verdichten(&v.punkte, 400);
    assert!(b.len() <= 401, "{}", b.len());
    nah(b.last().unwrap().m.unwrap(), 21600.0, 1.0);
    nah(b[100].tempo.unwrap(), 3.0, 0.01);
}

// --- Dateien ---------------------------------------------------------------

fn crc(daten: &[u8]) -> u16 {
    const T: [u16; 16] = [0x0, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800, 0xB401, 0x5000, 0x9C01, 0x8801, 0x4400];
    daten.iter().fold(0, |mut c, b| {
        for n in [b & 0xF, b >> 4] {
            c = (c >> 4) ^ T[(c & 0xF) as usize] ^ T[n as usize];
        }
        c
    })
}

/// Kleinste gueltige FIT-Datei mit `record`-Saetzen, wie eine Garmin-Uhr sie schreibt.
fn fit(punkte: &[(u32, f64, f64, f64, f64, u8)]) -> Vec<u8> {
    let mut d = vec![0x40, 0, 0];
    d.extend(20u16.to_le_bytes());
    d.push(6);
    // Zeit, Breite, Laenge, Hoehe, Strecke, Puls
    d.extend([253, 4, 0x86, 0, 4, 0x85, 1, 4, 0x85, 2, 2, 0x84, 5, 4, 0x86, 3, 1, 0x02]);
    let halbkreis = |g: f64| (g / 180.0 * 2_147_483_648.0) as i32;
    for (t, lat, lon, h, m, puls) in punkte {
        d.push(0);
        d.extend((1_100_000_000 + t).to_le_bytes());
        d.extend(halbkreis(*lat).to_le_bytes());
        d.extend(halbkreis(*lon).to_le_bytes());
        d.extend((((h + 500.0) * 5.0) as u16).to_le_bytes());
        d.extend(((m * 100.0) as u32).to_le_bytes());
        d.push(*puls);
    }
    let mut f = vec![14, 0x20];
    f.extend(2100u16.to_le_bytes());
    f.extend((d.len() as u32).to_le_bytes());
    f.extend(b".FIT");
    let k = crc(&f);
    f.extend(k.to_le_bytes());
    f.extend(d);
    let k = crc(&f);
    f.extend(k.to_le_bytes());
    f
}

fn zip(name: &str, inhalt: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(inhalt).unwrap();
    z.finish().unwrap().into_inner()
}

#[test]
fn garmin_zip_mit_fit() {
    let punkte: Vec<_> = (0..600u32).map(|i| (i, 48.0 + i as f64 * 0.00003, 13.0, 300.0 + i as f64 * 0.1, i as f64 * 3.0, 140)).collect();
    let v = aus_zip(&zip("123_ACTIVITY.fit", &fit(&punkte))).unwrap();
    assert_eq!(v.punkte.len(), 600);
    let p = v.punkte[100];
    nah(p.t, 100.0, 1e-6);
    nah(p.m.unwrap(), 300.0, 0.01);
    nah(p.lat.unwrap(), 48.003, 1e-5);
    nah(p.hoehe.unwrap(), 310.0, 0.3);
    assert_eq!(p.puls, Some(140.0));
}

#[test]
fn kaputte_dateien_ergeben_einen_fehler_statt_eines_absturzes() {
    assert!(aus_zip(b"kein zip").is_err());
    assert!(matches!(aus_zip(&zip("x.txt", b"hallo")), Err(Fehler::Format)));
    let mut f = fit(&[(0, 48.0, 13.0, 300.0, 0.0, 140), (1, 48.0, 13.0, 300.0, 3.0, 140)]);
    f.truncate(60);
    assert!(aus_zip(&zip("x.fit", &f)).is_err());
    assert!(lesen::aus_datei(b"<gpx></gpx>").is_err());
}

fn gpx(punkte: impl Iterator<Item = (f64, f64, f64, Option<u32>)>) -> String {
    let p: String = punkte
        .map(|(la, lo, h, t)| {
            let zeit = t.map(|t| format!("<time>2026-01-01T{:02}:{:02}:{:02}Z</time>", 8 + t / 3600, t / 60 % 60, t % 60)).unwrap_or_default();
            format!("<trkpt lat=\"{la}\" lon=\"{lo}\"><ele>{h}</ele>{zeit}</trkpt>")
        })
        .collect();
    format!("<?xml version=\"1.0\"?><gpx xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><name>Testlauf</name><trkseg>{p}</trkseg></trk></gpx>")
}

#[test]
fn gpx_mit_zeit_rechnet_die_strecke_aus_dem_ort() {
    let v = lesen::aus_datei(gpx((0..100).map(|i| (48.0 + i as f64 * 0.0001, 13.0, 300.0, Some(i * 4)))).as_bytes()).unwrap();
    // 0,0001 Grad Breite sind rund 11,1 m
    nah(v.distanz(), 99.0 * 11.12, 2.0);
}

#[test]
fn wettkampfstrecke_und_einteilung() {
    // 2 km eben, 2 km bergauf mit 5 %, 2 km bergab
    let hoehe = |i: u32| match i {
        0..=180 => 300.0,
        181..=360 => 300.0 + (i - 180) as f64 * 0.556,
        _ => 400.0 - (i - 360) as f64 * 0.556,
    };
    let s = strecke::aus_gpx(&gpx((0..=540).map(|i| (48.0 + i as f64 * 0.0001, 13.0, hoehe(i), None)))).unwrap();
    assert_eq!(s.name.as_deref(), Some("Testlauf"));
    nah(s.distanz_m, 6005.0, 10.0);
    nah(s.auf_m, 100.0, 5.0);
    let e = strecke::einteilung(&s, 1800.0, Some(6000.0), 1000.0);
    assert_eq!(e.len(), 6);
    nah(e[5].durchgang_s, 1800.0, 0.1);
    nah(e[5].bis_m, 6000.0, 0.1);
    assert!(e[2].s_km > e[0].s_km * 1.2, "bergauf langsamer: {e:?}");
    assert!(e[4].s_km < e[0].s_km, "bergab schneller: {e:?}");
    // hoechstens 15 % schneller als eben
    assert!(e[4].s_km >= e[0].s_km * 0.849);
    assert!(strecke::aus_gpx("<html></html>").is_err());
}

#[test]
fn gleiche_runde_wird_erkannt() {
    let runde = |versatz: f64| {
        let punkte = (0..=360)
            .map(|i| {
                let w = (i as f64).to_radians();
                Punkt { t: i as f64 * 5.0, m: Some(i as f64 * 15.0), lat: Some(48.0 + 0.008 * w.sin() + versatz), lon: Some(13.0 + 0.012 * w.cos()), ..Default::default() }
            })
            .collect();
        umriss(&Verlauf { punkte, runden: vec![] }, 24)
    };
    assert!(gleiche_strecke(&runde(0.0), &runde(0.0003)));
    assert!(!gleiche_strecke(&runde(0.0), &runde(0.01)));
    let mut andersrum = runde(0.0);
    andersrum.reverse();
    assert!(!gleiche_strecke(&runde(0.0), &andersrum));
}
