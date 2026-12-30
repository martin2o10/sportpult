//! Der ganze Weg eines Garmin-Zugangs: Anmeldung, Neustart der App, Abgleich.
//! Der Neustart ist ein eigener Prozess, die Oberflaeche liest nebenher mit.
//! Auf Windows laeuft das gegen den echten Schluesselbund. Garmin ist nachgestellt.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Duration, Utc};
use sportpult_connectors::garmin::{ticket_einloesen, GarminConnector};
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::zugang;
use sportpult_core::{db, secrets::default_store};
use sportpult_sync::{SyncEngine, SyncOptions};

const DB: &str = "SPORTPULT_TEST_DB";
const KEYS: [&str; 4] = ["garmin_client_id", "garmin_refresh_token", "garmin_token_expires_at", "garmin_access_token"];

/// Garmin-Tokens sind lang und werden im Schluesselbund geteilt.
fn token(anfang: &str) -> String {
    format!("{anfang}-{}", "x".repeat(2000))
}

/// Nimmt nur an, was die echte Schnittstelle auch annaehme.
struct Garmin;

impl HttpClient for Garmin {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        let erlaubt = headers.contains(&("Authorization", format!("Bearer {}", token("neu")).as_str()));
        let body = if !erlaubt {
            return Ok(HttpResponse { status: 401, body: String::new(), headers: vec![] });
        } else if url.contains("start=0&") {
            let tag = (Utc::now() - Duration::days(2)).format("%Y-%m-%d");
            format!(
                r#"[{{"activityId":1001,"activityName":"Fixture","startTimeGMT":"{tag} 07:00:00","duration":3600.0,"distance":10000.0,"activityType":{{"typeKey":"running"}}}}]"#
            )
        } else {
            "[]".into()
        };
        Ok(HttpResponse { status: 200, body, headers: vec![] })
    }

    fn post_form(&self, _: &str, _: &[(&str, &str)], form: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        let hat = |k: &str, v: &str| form.contains(&(k, v));
        // Die Anmeldung laeuft sofort ab, der Abgleich muss also erneuern.
        let (name, sekunden) = if hat("service_ticket", "ST-1") {
            ("alt", 0)
        } else if hat("refresh_token", &token("r-alt")) && form.iter().any(|(k, _)| *k == "client_id") {
            ("neu", 3600)
        } else {
            return Ok(HttpResponse { status: 400, body: String::new(), headers: vec![] });
        };
        let body = format!(
            r#"{{"access_token":"{}","refresh_token":"{}","expires_in":{sekunden}}}"#,
            token(name),
            token(&format!("r-{name}"))
        );
        Ok(HttpResponse { status: 200, body, headers: vec![] })
    }
}

#[test]
fn anmeldung_neustart_abgleich() {
    let datei = std::env::temp_dir().join(format!("sportpult-zugang-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&datei);
    let conn = db::open(&datei).unwrap();
    zugang::garmin_speichern(&conn, ticket_einloesen(&Garmin, "ST-1").unwrap()).unwrap();
    drop(conn);

    // Zweimal neu starten: der zweite Lauf braucht die im ersten erneuerten Tokens.
    let laeufe: Vec<bool> = (0..2)
        .map(|_| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "nach_dem_neustart", "--nocapture"])
                .env(DB, &datei)
                .status()
                .unwrap()
                .success()
        })
        .collect();

    let conn = db::open(&datei).unwrap();
    let access = zugang::lesen(&conn, "garmin_access_token").unwrap();
    for k in KEYS {
        default_store(&conn).delete(k).unwrap();
    }
    let ohne = zugang::garmin_laden(&conn).map(|_| ()).unwrap_err();
    let anzahl: i64 = conn.query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0)).unwrap();
    drop(conn);
    let _ = std::fs::remove_file(&datei);
    assert_eq!(laeufe, [true, true]);
    assert_eq!(anzahl, 1);
    assert!(access == Some(token("neu")), "erneuerte Tokens muessen gespeichert sein");
    assert_eq!(ohne, "Garmin ist noch nicht verbunden");
}

/// Laeuft nur als Kindprozess von `anmeldung_neustart_abgleich`.
#[test]
fn nach_dem_neustart() {
    let Some(datei) = std::env::var_os(DB) else { return };
    let datei = Path::new(&datei);
    let fertig = AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                let conn = db::open(datei).unwrap();
                while !fertig.load(Ordering::Relaxed) {
                    assert!(zugang::lesen(&conn, "garmin_access_token").unwrap().is_some(), "Anzeige: verbunden");
                }
            });
        }
        let ergebnis = std::panic::catch_unwind(|| {
            let conn = db::open(datei).unwrap();
            for _ in 0..20 {
                zugang::garmin_laden(&conn).unwrap();
            }
            let c = GarminConnector::new(Box::new(Garmin), zugang::garmin_laden(&conn).unwrap());
            let r = SyncEngine::new(&conn).sync_source(&c, &SyncOptions::default());
            zugang::rotierte_sichern(&conn, &c);
            assert_eq!(r.unwrap().listed, 1);
        });
        fertig.store(true, Ordering::Relaxed);
        ergebnis.unwrap();
    });
}

#[test]
fn halbe_anmeldung_sagt_was_zu_tun_ist() {
    // Nur mit der Datenbank-Ablage pruefbar, ohne den Schluesselbund zu beruehren.
    if cfg!(windows) {
        return;
    }
    let conn = db::open_in_memory().unwrap();
    default_store(&conn).set("garmin_access_token", &sportpult_core::secrets::Secret::new("a")).unwrap();
    let e = zugang::garmin_laden(&conn).map(|_| ()).unwrap_err();
    assert!(e.contains("neu bei Garmin anmelden") && !e.contains("client_id"), "{e}");
}
