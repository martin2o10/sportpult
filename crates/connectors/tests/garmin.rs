//! Fixture-Tests fuer den Garmin-Connector. Keine echten Daten, keine echten
//! API-Calls: MockHttpClient liefert Antworten aus Fixtures.

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use sportpult_connectors::garmin::{Datei, GarminConnector, GarminTokens};
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::http::UreqClient;
use sportpult_core::db;
use sportpult_core::hash::sha256_hex;
use sportpult_sync::{Connector, Window};

fn tokens() -> GarminTokens {
    GarminTokens {
        access_token: "GEHEIM-TOKEN-123".to_string(),
        refresh_token: None,
        client_id: "test-client".to_string(),
        expires_at: None,
    }
}

struct MockHttp {
    /// (url-Praefix, Warteschlange von Antworten)
    routes: std::sync::Arc<Mutex<Vec<(String, VecDeque<(u16, String)>)>>>,
    calls: std::sync::Arc<Mutex<Vec<String>>>,
}

impl MockHttp {
    fn new() -> Self {
        Self {
            routes: std::sync::Arc::new(Mutex::new(Vec::new())),
            calls: std::sync::Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn calls_handle(&self) -> std::sync::Arc<Mutex<Vec<String>>> {
        self.calls.clone()
    }
    fn route(&self, prefix: &str, responses: Vec<(u16, &str)>) {
        self.routes.lock().unwrap().push((
            prefix.to_string(),
            responses
                .into_iter()
                .map(|(s, b)| (s, b.to_string()))
                .collect(),
        ));
    }
}

impl HttpClient for MockHttp {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        self.calls.lock().unwrap().push(format!("GET {}", url));
        let mut routes = self.routes.lock().unwrap();
        for (prefix, queue) in routes.iter_mut() {
            if url.starts_with(prefix.as_str()) {
                let (status, body) = queue.pop_front().unwrap_or((404, String::new()));
                return Ok(HttpResponse { status, body, headers: vec![] });
            }
        }
        Err(HttpError::Status {
            status: 404,
            body: "keine Route".to_string(),
        })
    }
    fn post_form(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
        _form: &[(&str, &str)],
    ) -> Result<HttpResponse, HttpError> {
        self.calls.lock().unwrap().push(format!("POST {}", url));
        let mut routes = self.routes.lock().unwrap();
        for (prefix, queue) in routes.iter_mut() {
            if url.starts_with(prefix.as_str()) {
                let (status, body) = queue.pop_front().unwrap_or((404, String::new()));
                return Ok(HttpResponse { status, body, headers: vec![] });
            }
        }
        Err(HttpError::Status {
            status: 404,
            body: "keine Route".to_string(),
        })
    }
}

fn login_routes(mock: &MockHttp) {
    mock.route(
        "https://connectapi.garmin.com/userprofile-service/socialProfile",
        vec![(200, "{\"id\": 4242, \"displayName\": \"fixture\"}")],
    );
}

#[test]
fn list_liefert_refs_im_fenster() {
    let mock2 = MockHttp::new();
    login_routes(&mock2);
    mock2.route(
        "https://connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(
            200,
            r#"[
              {"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "duration": 3600.0, "activityType": {"typeKey": "running"}},
              {"activityId": 1002, "startTimeGMT": "2026-01-05 07:00:00", "duration": 1800.0, "activityType": {"typeKey": "cycling"}}
            ]"#,
        )],
    );
    mock2.route(
        "https://connectapi.garmin.com/activitylist-service/activities/search/activities?start=100",
        vec![(200, "[]")],
    );
    let c = GarminConnector::new(Box::new(mock2), tokens());
    let window = Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    };
    let refs = c.list(window).unwrap();
    assert_eq!(refs.len(), 1, "nur die Aktivitaet im Fenster");
    assert_eq!(refs[0].external_id, "1001");
    assert_eq!(refs[0].sport_type, "running");
    assert_eq!(refs[0].start_time, "2026-02-25 07:00:00", "Rohformat bleibt in der Liste, Engine parst");
    assert_eq!(refs[0].duration_s, 3600.0);
    assert_eq!(refs[0].hash.len(), 64, "SHA-256 Hex");
}

#[test]
fn fetch_detail_normalisiert_und_hasht_raw_payload() {
    let mock = MockHttp::new();
    login_routes(&mock);
    let detail_json = r#"{
        "activityId": 1001,
        "activityName": "Fixture Lauf",
        "startTimeGMT": "2026-02-25 07:00:00",
        "duration": 3600.5,
        "distance": 10000.0,
        "calories": 512.0,
        "aerobicTrainingEffect": 3.2,
        "averageHR": 140,
        "maxHR": 165,
        "elevationGain": 120.0,
        "activityType": {"typeKey": "running"}
    }"#;
    mock.route(
        "https://connectapi.garmin.com/activity-service/activity/1001",
        vec![(200, detail_json)],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    let d = c.fetch_detail("1001").unwrap();
    assert_eq!(d.external_id, "1001");
    assert_eq!(d.hash, sha256_hex(d.raw_payload.as_bytes()));
    assert_eq!(d.activity.start_time, "2026-02-25T07:00:00Z");
    assert_eq!(d.activity.sport_type, "running");
    assert_eq!(d.activity.distance_m, Some(10000.0));
    assert_eq!(d.activity.calories_kcal, Some(512.0));
    assert_eq!(d.activity.training_effect, Some(3.2));
    assert_eq!(d.activity.avg_heart_rate, Some(140));
    assert_eq!(d.activity.max_heart_rate, Some(165));
    assert_eq!(d.activity.elevation_gain_m, Some(120.0));
    assert_eq!(d.activity.name.as_deref(), Some("Fixture Lauf"));
}

#[test]
fn rate_limit_429_backoff_mit_mindestens_einer_sekunde() {
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route(
        "https://connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(429, "too many"), (200, "[]")],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    let start = std::time::Instant::now();
    let window = Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    };
    let refs = c.list(window).unwrap();
    assert!(refs.is_empty());
    assert!(
        start.elapsed() >= std::time::Duration::from_secs(1),
        "Backoff respektiert die minimale Pause von 1s"
    );
}

#[test]
fn list_bricht_ab_sobald_eine_seite_vor_dem_fenster_liegt() {
    let mock = MockHttp::new();
    let calls = mock.calls_handle();
    login_routes(&mock);
    // Seite 1 (absteigend): ein Eintrag im Fenster, einer vor `from`
    mock.route(
        "https://connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(
            200,
            r#"[
              {"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "elapsedDuration": 3600.0, "activityType": {"typeKey": "running"}},
              {"activityId": 999, "startTimeGMT": "2026-01-15 07:00:00", "elapsedDuration": 1800.0, "activityType": {"typeKey": "running"}}
            ]"#,
        )],
    );
    mock.route(
        "https://connectapi.garmin.com/activitylist-service/activities/search/activities?start=100",
        vec![(200, r#"[{"activityId": 998, "startTimeGMT": "2026-01-10 07:00:00", "elapsedDuration": 1800.0, "activityType": {"typeKey": "running"}}]"#)],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    let window = Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    };
    let refs = c.list(window).unwrap();
    assert_eq!(refs.len(), 1, "nur der Eintrag im Fenster");
    let list_calls = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|u| u.contains("activitylist-service"))
        .count();
    assert_eq!(list_calls, 1, "Seite 2 wird nicht mehr abgerufen: {} Aufrufe", list_calls);
}

#[test]
fn ureq_client_ist_lieferbar() {
    // nur Typsicherheit: Produktions-Client kompiliert und ist konstruierbar
    let _ = UreqClient::new();
}

#[test]
fn ticket_kommt_nur_aus_garmins_weiterleitung() {
    use sportpult_connectors::garmin::{login_url, ticket_aus_url};
    assert_eq!(
        ticket_aus_url("https://connect.garmin.com/app?ticket=ST-1-abc-sso").as_deref(),
        Some("ST-1-abc-sso")
    );
    assert_eq!(
        ticket_aus_url("https://connect.garmin.com/app?x=1&ticket=ST-2#top").as_deref(),
        Some("ST-2")
    );
    assert!(ticket_aus_url("https://boese.example/app?ticket=ST-1").is_none());
    assert!(ticket_aus_url("https://connect.garmin.com.boese.example/?ticket=ST-1").is_none());
    assert!(ticket_aus_url("https://connect.garmin.com/app").is_none());
    assert!(ticket_aus_url(&login_url()).is_none(), "die Anmeldeseite selbst ist kein Ticket");
    assert!(login_url().contains("service=https%3A%2F%2Fconnect.garmin.com%2Fapp"));
}

#[test]
fn ticket_tausch_probiert_die_naechste_client_id() {
    let mock = MockHttp::new();
    mock.route(
        "https://diauth.garmin.com",
        vec![
            (400, "abgelehnt"),
            (200, r#"{"access_token":"a1","refresh_token":"r1","expires_in":3600}"#),
        ],
    );
    let t = sportpult_connectors::garmin::ticket_einloesen(&mock, "ST-1").unwrap();
    assert_eq!(t.access_token, "a1");
    assert_eq!(t.refresh_token.as_deref(), Some("r1"));
    assert_eq!(t.client_id, "GARMIN_CONNECT_MOBILE_ANDROID_DI_2024Q4");
}

#[test]
fn abgelaufenes_token_wird_erneuert_und_zum_sichern_gemeldet() {
    let mock = MockHttp::new();
    mock.route(
        "https://diauth.garmin.com",
        vec![(200, r#"{"access_token":"neu","refresh_token":"r2","expires_in":3600}"#)],
    );
    mock.route("https://connectapi.garmin.com/activitylist-service", vec![(200, "[]")]);
    let c = GarminConnector::new(
        Box::new(mock),
        GarminTokens {
            refresh_token: Some("r1".into()),
            expires_at: Some(Utc::now() - chrono::Duration::hours(1)),
            ..tokens()
        },
    );
    let sofort = std::rc::Rc::new(std::cell::RefCell::new(None));
    let merken = sofort.clone();
    let c = c.bei_erneuerung(move |t| *merken.borrow_mut() = t.refresh_token.clone());
    let w = Window { from: "2026-02-01T00:00:00Z".into(), to: "2026-03-01T00:00:00Z".into() };
    c.list(w).unwrap();
    let r = c.rotated_tokens().expect("neue Tokens muessen gesichert werden");
    assert_eq!((r.access_token.as_str(), r.refresh_token.as_str()), ("neu", "r2"));
    assert_eq!(sofort.borrow().as_deref(), Some("r2"), "sofort gemeldet, nicht erst nach dem Lauf");
}

#[test]
fn abgelehnter_refresh_sagt_neu_verbinden_ohne_tokens_im_text() {
    let mock = MockHttp::new();
    mock.route("https://connectapi.garmin.com/activitylist-service", vec![(401, "")]);
    mock.route("https://diauth.garmin.com", vec![(401, "GEHEIM")]);
    let c = GarminConnector::new(
        Box::new(mock),
        GarminTokens { refresh_token: Some("GEHEIM-R".into()), ..tokens() },
    );
    let w = Window { from: "2026-02-01T00:00:00Z".into(), to: "2026-03-01T00:00:00Z".into() };
    let e = c.list(w).unwrap_err().to_string();
    assert!(e.contains("neu verbinden"), "{e}");
    assert!(!e.contains("GEHEIM"), "{e}");
}

#[test]
fn detail_kommt_aus_der_liste_ohne_weitere_anfrage() {
    let mock = MockHttp::new();
    let calls = mock.calls_handle();
    mock.route(
        "https://connectapi.garmin.com/activitylist-service",
        vec![(200, r#"[{"activityId": 5, "activityName": "Test", "startTimeGMT": "2026-02-25 07:00:00", "duration": 1800.0, "distance": 5000.0, "averageHR": 141.6, "activityType": {"typeKey": "trail_running"}}]"#)],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    let w = Window { from: "2026-02-01T00:00:00Z".into(), to: "2026-03-01T00:00:00Z".into() };
    c.list(w).unwrap();
    let d = c.fetch_detail("5").unwrap();
    assert_eq!(d.activity.sport_type, "running");
    assert_eq!(d.activity.avg_heart_rate, Some(142), "Kommazahl wird gerundet");
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[test]
fn einzelergebnis_mit_summary_dto_wird_gelesen() {
    let mock = MockHttp::new();
    mock.route(
        "https://connectapi.garmin.com/activity-service/activity/6",
        vec![(200, r#"{"activityId": 6, "activityTypeDTO": {"typeKey": "road_biking"}, "summaryDTO": {"startTimeGMT": "2026-02-25T07:00:00.0", "duration": 3600.0, "distance": 30000.0, "averageHR": 130.0}}"#)],
    );
    let d = GarminConnector::new(Box::new(mock), tokens()).fetch_detail("6").unwrap();
    assert_eq!(d.activity.start_time, "2026-02-25T07:00:00Z");
    assert_eq!(d.activity.sport_type, "cycling");
    assert_eq!(d.activity.distance_m, Some(30000.0));
}

#[test]
fn kraftsaetze_ohne_pausen_und_gewicht_in_kilogramm() {
    let mock = MockHttp::new();
    mock.route(
        "https://connectapi.garmin.com/activity-service/activity/7/exerciseSets",
        vec![(200, r#"{"exerciseSets": [
            {"setType": "ACTIVE", "repetitionCount": 8, "weight": 42500.0, "duration": 30.0, "startTime": "2026-02-01T08:00:00.0",
             "exercises": [{"category": "ROW", "name": null, "probability": 10.0}, {"category": "BENCH_PRESS", "name": "BARBELL_BENCH_PRESS", "probability": 90.0}]},
            {"setType": "REST", "weight": -1.0, "exercises": []},
            {"setType": "ACTIVE", "repetitionCount": 12, "weight": 0.0, "exercises": [{"category": "PUSH_UP", "name": null}]}
        ]}"#)],
    );
    mock.route(
        "https://connectapi.garmin.com/activity-service/activity/7",
        vec![(200, r#"{"activityId": 7, "activityTypeDTO": {"typeKey": "strength_training"},
            "summaryDTO": {"startTimeGMT": "2026-02-01T08:00:00.0", "duration": 1800.0}}"#)],
    );
    let d = GarminConnector::new(Box::new(mock), tokens()).fetch_detail("7").unwrap();
    assert_eq!(d.strength_sets.len(), 2);
    assert_eq!(d.strength_sets[0].exercise_raw.as_deref(), Some("Bankdrücken Langhantel"));
    assert_eq!(d.strength_sets[0].weight_kg, Some(42.5));
    assert_eq!(d.strength_sets[1].weight_kg, None, "0 g heisst ohne Zusatzgewicht");
    assert_eq!(d.activity.source_sport.as_deref(), Some("strength_training"));
}

#[test]
fn neues_profilbild_ist_keine_aenderung_umbenennen_schon() {
    let liste = |bild: &str, name: &str| {
        let mock = MockHttp::new();
        let body = format!(
            r#"[{{"activityId": 1, "startTimeGMT": "2026-02-10 07:00:00", "duration": 60.0, "ownerProfileImageUrlSmall": "{bild}",
               "activityName": "{name}", "activityType": {{"typeKey": "stand_up_paddleboarding_v2"}}}}]"#
        );
        mock.route("https://connectapi.garmin.com/activitylist-service", vec![(200, body.as_str())]);
        let c = GarminConnector::new(Box::new(mock), tokens());
        let w = Window { from: "2026-02-01T00:00:00Z".into(), to: "2026-03-01T00:00:00Z".into() };
        c.list(w).unwrap().remove(0)
    };
    let a = liste("a.png", "Runde");
    assert_eq!(a.sport_type, "sup");
    assert_eq!(a.hash, liste("b.png", "Runde").hash);
    assert_ne!(a.hash, liste("a.png", "Andere Runde").hash);
}

#[test]
fn originaldatei_oder_keine() {
    let mock = MockHttp::new();
    mock.route(
        "https://connectapi.garmin.com/download-service/files/activity/5",
        vec![(200, "ZIPDATEN"), (404, ""), (500, ""), (429, "")],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    assert_eq!(c.originaldatei("5").unwrap(), Datei::Da(b"ZIPDATEN".to_vec()));
    assert_eq!(c.originaldatei("5").unwrap(), Datei::Keine);
    assert_eq!(c.originaldatei("5").unwrap(), Datei::Abgelehnt(500));
    assert!(c.originaldatei("5").is_err(), "Ratenlimit bricht ab, statt die Datei als fehlend zu merken");
}

#[test]
fn eine_kaputte_datei_haelt_die_uebrigen_nicht_auf() {
    use sportpult_connectors::originale::paket;
    let conn = db::open_in_memory().unwrap();
    for (id, tag) in [(1, "2026-02-03"), (2, "2026-02-02"), (3, "2026-02-01")] {
        conn.execute_batch(&format!(
            "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES ({id}, '{tag}T08:00:00Z', 600, 'running', 'garmin');
             INSERT INTO activity_source_link (activity_id, source, external_id) VALUES ({id}, 'garmin', '{id}');"
        ))
        .unwrap();
    }
    let lade = |antworten: [(u16, &str); 3]| {
        let mock = MockHttp::new();
        for (i, a) in antworten.into_iter().enumerate() {
            mock.route(&format!("https://connectapi.garmin.com/download-service/files/activity/{}", i + 1), vec![a]);
        }
        GarminConnector::new(Box::new(mock), tokens())
    };
    let basis = std::env::temp_dir().join(format!("sportpult-originale-{}", std::process::id()));
    let zahl = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    // Die neueste scheitert, die anderen kommen trotzdem.
    let c = lade([(500, ""), (200, "ZIP"), (404, "")]);
    assert_eq!(paket(&conn, &c, &basis, 10, Default::default()), Ok(3));
    assert_eq!(paket(&conn, &c, &basis, 10, Default::default()), Ok(0), "die kaputte wartet bis morgen");
    assert_eq!(std::fs::read(basis.join("2026/2026-02-02_2.zip")).unwrap(), b"ZIP");
    assert_eq!(zahl("SELECT COUNT(*) FROM original_file"), 2);
    // Am naechsten Tag klappt sie.
    conn.execute("UPDATE original_fehler SET zuletzt = '2020-01-01T00:00:00Z'", []).unwrap();
    assert_eq!(paket(&conn, &lade([(200, "ZIP"), (404, ""), (404, "")]), &basis, 10, Default::default()), Ok(1));
    assert_eq!(zahl("SELECT COUNT(*) FROM original_fehler"), 0);
    // Lehnt Garmin alles ab, nennt der Abbruch den Grund.
    conn.execute("DELETE FROM original_file", []).unwrap();
    let e = paket(&conn, &lade([(403, ""), (403, ""), (403, "")]), &basis, 10, Default::default()).unwrap_err();
    assert!(e.contains("403"), "{e}");
    let _ = std::fs::remove_dir_all(&basis);
}

#[test]
fn gesundheit_holt_neueste_zuerst_sichert_die_antwort_und_ueberspringt_absagen() {
    use sportpult_connectors::gesundheit::{paket, stand};
    const API: &str = "https://connectapi.garmin.com";
    let mock = MockHttp::new();
    let calls = mock.calls_handle();
    login_routes(&mock);
    let puls = r#"{"allMetrics":{"metricsMap":{"WELLNESS_RESTING_HEART_RATE":[{"value":50.0,"calendarDate":"2026-02-24"},{"value":51.0,"calendarDate":"2025-12-24"}]}}}"#;
    mock.route(&format!("{API}/userstats-service/wellness/daily/fixture"), vec![(200, puls)]);
    mock.route(&format!("{API}/usersummary-service/usersummary/daily/fixture"), vec![(200, r#"{"totalSteps": 9000, "averageStressLevel": -1}"#)]);
    // HRV lehnt Garmin ab, alles Uebrige gibt es nicht (404).
    mock.route(&format!("{API}/hrv-service"), vec![(403, ""); 9]);
    mock.route(API, vec![]);
    let c = GarminConnector::new(Box::new(mock), tokens());
    let conn = db::open_in_memory().unwrap();
    let dir = std::env::temp_dir().join(format!("sportpult-gesundheit-{}", std::process::id()));
    let jetzt = Utc.with_ymd_and_hms(2026, 2, 25, 8, 0, 0).unwrap();
    let laufe = |n, jetzt: chrono::DateTime<Utc>| paket(&conn, &c, &dir, jetzt.date_naive(), jetzt, n, std::time::Duration::ZERO);
    assert_eq!(laufe(14, jetzt).unwrap(), 14);
    let erste: Vec<String> = calls.lock().unwrap().iter().filter(|u| !u.contains("socialProfile")).cloned().collect();
    assert!(erste[0].contains("metricId=60") && erste[0].contains("untilDate=2026-02-25"), "nicht in die Zukunft fragen: {}", erste[0]);
    assert!(erste[..11].iter().all(|u| u.contains("metricId=60")), "zuerst zeigt der Ruhepuls, wann die Uhr getragen wurde");
    assert!(erste[11].contains("dailySleepData") && erste[11].contains("date=2026-02-25"));

    while laufe(200, jetzt).unwrap() > 0 {}
    let alle = calls.lock().unwrap().clone();
    let tage: Vec<&String> = alle.iter().filter(|u| u.contains("usersummary/daily")).collect();
    assert_eq!(tage.len(), 31, "30 Tage und der eine aeltere Tag mit Uhr");
    assert_eq!(alle.iter().filter(|u| u.contains("/hrv-service")).count(), 3, "nach drei Absagen ruht die Art");
    let zahl = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(zahl("SELECT CAST(zahl AS INTEGER) FROM gesundheit_tag WHERE wert = 'schritte'"), 9000);
    assert_eq!(zahl("SELECT COUNT(*) FROM gesundheit_tag WHERE wert = 'stress'"), 0);
    let datei: String = conn.query_row("SELECT path FROM gesundheit_abruf WHERE art = 'tag' AND path IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(datei, "gesundheit-2026/2026-02-25_tag.json.gz");
    assert!(dir.join(&datei).exists());
    assert_eq!(stand(&conn, jetzt.date_naive(), jetzt).map(|s| s.0 == s.1), Ok(true));

    // Drei Stunden spaeter kommen nur die juengsten Abschnitte noch einmal.
    let vorher = calls.lock().unwrap().len();
    laufe(500, jetzt + chrono::Duration::hours(3)).unwrap();
    let neu = calls.lock().unwrap()[vorher..].to_vec();
    assert!(neu.len() < 30 && neu.iter().all(|u| !u.contains("date=2026-02-20")), "{} Abrufe", neu.len());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn gesundheit_haelt_bei_ratenlimit_an() {
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route("https://connectapi.garmin.com/userstats-service", vec![(429, "")]);
    let c = GarminConnector::new(Box::new(mock), tokens());
    let conn = db::open_in_memory().unwrap();
    let jetzt = Utc.with_ymd_and_hms(2026, 2, 25, 8, 0, 0).unwrap();
    let e = sportpult_connectors::gesundheit::paket(&conn, &c, &std::env::temp_dir(), jetzt.date_naive(), jetzt, 5, std::time::Duration::ZERO).unwrap_err();
    assert!(e.contains("429"), "{e}");
}

#[test]
fn gesundheit_kommt_auch_bei_gestoertem_profil() {
    use sportpult_connectors::gesundheit::paket;
    const API: &str = "https://connectapi.garmin.com";
    let jetzt = Utc.with_ymd_and_hms(2026, 2, 25, 8, 0, 0).unwrap();
    let lauf = |liste: Vec<(u16, &str)>, n| {
        let mock = MockHttp::new();
        let calls = mock.calls_handle();
        mock.route(&format!("{API}/userprofile-service"), vec![(503, ""); 99]);
        mock.route(&format!("{API}/activitylist-service"), liste);
        mock.route(API, vec![]);
        let c = GarminConnector::new(Box::new(mock), tokens());
        let conn = db::open_in_memory().unwrap();
        let mut ende = paket(&conn, &c, &std::env::temp_dir(), jetzt.date_naive(), jetzt, n, std::time::Duration::ZERO);
        while n > 50 && matches!(ende, Ok(x) if x > 0) {
            ende = paket(&conn, &c, &std::env::temp_dir(), jetzt.date_naive(), jetzt, n, std::time::Duration::ZERO);
        }
        let urls = calls.lock().unwrap().clone();
        (ende, urls)
    };
    // Der Name steht auch in der Aktivitaetsliste.
    let (ende, urls) = lauf(vec![(200, r#"[{"activityId": 1, "ownerDisplayName": "fixture"}]"#)], 12);
    assert_eq!(ende, Ok(12));
    assert!(urls.iter().any(|u| u.contains("dailySleepData/fixture")));
    // Fehlt er ganz, kommt alles, was ihn nicht braucht, und danach die Meldung.
    let (ende, urls) = lauf(vec![(503, ""); 99], 500);
    assert!(ende.unwrap_err().contains("socialProfile -> HTTP 503"));
    for da in ["/hrv-service", "/weight-service", "dailyStress"] {
        assert!(urls.iter().any(|u| u.contains(da)), "{da}");
    }
    assert!(!urls.iter().any(|u| u.contains("dailySleepData") || u.contains("metricId=60")));
}

#[test]
fn gesundheit_sperrt_nach_einer_stoerung_nichts() {
    use sportpult_connectors::gesundheit::paket;
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route("https://connectapi.garmin.com", vec![(503, ""); 8]);
    let c = GarminConnector::new(Box::new(mock), tokens());
    let conn = db::open_in_memory().unwrap();
    let jetzt = Utc.with_ymd_and_hms(2026, 2, 25, 8, 0, 0).unwrap();
    let lauf = |jetzt: chrono::DateTime<Utc>| paket(&conn, &c, &std::env::temp_dir(), jetzt.date_naive(), jetzt, 10, std::time::Duration::ZERO);
    assert!(lauf(jetzt).unwrap_err().contains("503"));
    let gesperrt: i64 = conn.query_row("SELECT COUNT(*) FROM gesundheit_abruf", [], |r| r.get(0)).unwrap();
    assert_eq!(gesperrt, 0);
    assert_eq!(lauf(jetzt + chrono::Duration::hours(1)), Ok(10));
}

#[test]
fn pulszonen_landen_in_der_datenbank_und_bleiben_bei_leerer_antwort() {
    use sportpult_connectors::gesundheit::paket;
    const API: &str = "https://connectapi.garmin.com";
    let conn = db::open_in_memory().unwrap();
    let dir = std::env::temp_dir().join(format!("sportpult-pulszonen-{}", std::process::id()));
    let jetzt = Utc.with_ymd_and_hms(2026, 2, 25, 8, 0, 0).unwrap();
    let lauf = |antwort: &str, jetzt: chrono::DateTime<Utc>| {
        let mock = MockHttp::new();
        login_routes(&mock);
        mock.route(&format!("{API}/biometric-service/heartRateZones/v2"), vec![(200, antwort)]);
        mock.route(API, vec![]);
        let c = GarminConnector::new(Box::new(mock), tokens());
        paket(&conn, &c, &dir, jetzt.date_naive(), jetzt, 60, std::time::Duration::ZERO).unwrap();
        conn.query_row("SELECT value FROM app_meta WHERE key = 'garmin_pulszonen'", [], |r| r.get::<_, String>(0)).unwrap()
    };
    let erst = lauf(r#"[{"sport": "RUNNING", "trainingMethod": "HR_MAX", "maxHeartRateUsed": 190, "zone1Floor": 95, "zone2Floor": 114, "zone3Floor": 133, "zone4Floor": 152, "zone5Floor": 171}]"#, jetzt);
    assert!(erst.contains("RUNNING") && erst.contains("133"), "{erst}");
    assert_eq!(lauf("[]", jetzt + chrono::Duration::hours(3)), erst);
    std::fs::remove_dir_all(&dir).unwrap();
}
