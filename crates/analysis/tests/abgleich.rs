//! Abgleich mit Garmin. Alle Werte sind erfunden.

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use sportpult_analysis::abgleich;
use sportpult_core::{db, rusqlite::{params, Connection}};
use sportpult_verlauf::{Punkt, Verlauf};

fn jetzt() -> DateTime<Utc> {
    "2026-06-01T12:00:00Z".parse().unwrap()
}

/// 40 Minuten mit 3 m/s
fn verlauf() -> Verlauf {
    Verlauf { punkte: (0..=2400).map(|t| Punkt { t: t as f64, m: Some(t as f64 * 3.0), puls: Some(150.0), ..Default::default() }).collect(), runden: vec![] }
}

fn lauf(conn: &Connection, id: i64, vor_tagen: i64, garmin: serde_json::Value) {
    conn.execute("INSERT INTO activity (id, start_time, duration_s, sport_type, source_master, distance_m, max_heart_rate) VALUES (?1, ?2, 2400, 'running', 'garmin', 7200, 190)", params![id, (jetzt() - Duration::days(vor_tagen)).format("%Y-%m-%dT%H:%M:%SZ").to_string()]).unwrap();
    conn.execute("INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (?1, 'garmin', ?1)", [id]).unwrap();
    conn.execute("INSERT INTO raw_payload (source, external_id, hash, payload) VALUES ('garmin', ?1, 'x', ?2)", params![id, garmin.to_string()]).unwrap();
    conn.execute("INSERT INTO original_file (source, external_id, path) VALUES ('garmin', ?1, ?1 || '.zip')", [id]).unwrap();
}

#[test]
fn vergleicht_und_urteilt() {
    let conn = db::open_in_memory().unwrap();
    for id in 1..=20 {
        // Garmins Belastung: andere Skala, sonst gleich. Bestzeit 5 % daneben.
        lauf(&conn, id, 21 - id, json!({"duration": 2400.0, "distance": 7200.0, "fastestSplit_5000": 5000.0 / 3.0 / 1.05, "activityTrainingLoad": 300.0}));
    }
    // Zu alt und ohne lesbare Datei: zaehlen nicht.
    lauf(&conn, 30, 900, json!({"distance": 1.0}));
    lauf(&conn, 31, 1, json!({"distance": 1.0}));
    let r = abgleich::berechnen(&conn, jetzt(), |p| (p != "31.zip").then(verlauf)).unwrap();
    assert_eq!(r.einheiten, 20);
    let z = |n: &str| r.zeilen.iter().find(|z| z.name == n);
    assert_eq!((z("Strecke").unwrap().anzahl, z("Strecke").unwrap().urteil), (20, "Fast gleich"));
    let b = z("Bestzeit über 5 km").unwrap();
    assert!((b.typisch - 5.0).abs() < 0.1, "{b:?}");
    assert_eq!(b.urteil, "Nah dran");
    assert!(z("Belastung").unwrap().typisch < 0.1, "andere Skala ist keine Abweichung");
    assert!(z("VO2max").is_none(), "ohne Garmins Wert kein Vergleich");
}

#[test]
fn ohne_garmin_bleibt_es_leer() {
    let r = abgleich::berechnen(&db::open_in_memory().unwrap(), jetzt(), |_| None).unwrap();
    assert!(r.einheiten == 0 && r.zeilen.is_empty());
}
