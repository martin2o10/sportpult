//! Fixture-Tests fuer den Garmin-Connector. Keine echten Daten, keine echten
//! API-Calls: MockHttpClient liefert Antworten aus Fixtures.

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use sportpult_connectors::garmin::GarminConnector;
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::http::UreqClient;
use sportpult_core::db;
use sportpult_core::hash::sha256_hex;
use sportpult_core::secrets::Secret;
use sportpult_sync::{Connector, Window};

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
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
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
        "https://sso.garmin.com/sso/signin",
        vec![(
            200,
            "<input type=\"hidden\" name=\"CSRF_TOKEN\" value=\"csrf-abc\" />",
        )],
    );
    // zweiter Aufruf ist der POST mit den Zugangsdaten
    mock.routes.lock().unwrap().last_mut().unwrap().1.push_back((
        200,
        "var response_url = 'https://connect.garmin.com/modern?ticket=ST-123-xyz';".to_string(),
    ));
    mock.route(
        "https://diauth.garmin.com",
        vec![(200, "{\"access_token\":\"jwt-24h-test\",\"refresh_token\":\"r\",\"expires_in\":86400}")],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/userprofile-service/socialProfile",
        vec![(200, "{\"id\": 4242, \"displayName\": \"fixture\"}")],
    );
}

#[test]
fn login_holt_frischen_jwt_und_list_liefert_refs_im_fenster() {
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(
            200,
            r#"[
              {"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "duration": 3600.0, "activityType": {"typeKey": "running"}},
              {"activityId": 1002, "startTimeGMT": "2026-01-05 07:00:00", "duration": 1800.0, "activityType": {"typeKey": "cycling"}}
            ]"#,
        )],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=100",
        vec![(200, "[]")],
    );
    let c = GarminConnector::new(
        Box::new(mock),
        "fixture@example.com",
        Secret::new("fixture-passwort"),
    );
    // Mock ist verschoben; wir bauen neu mit frischem Mock, damit Routen passen
    let mock2 = MockHttp::new();
    login_routes(&mock2);
    mock2.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(
            200,
            r#"[
              {"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "duration": 3600.0, "activityType": {"typeKey": "running"}},
              {"activityId": 1002, "startTimeGMT": "2026-01-05 07:00:00", "duration": 1800.0, "activityType": {"typeKey": "cycling"}}
            ]"#,
        )],
    );
    mock2.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=100",
        vec![(200, "[]")],
    );
    let c = GarminConnector::new(
        Box::new(mock2),
        "fixture@example.com",
        Secret::new("fixture-passwort"),
    );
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
    let _ = c; // Connector-Instanz hat internen JWT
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
        "https://personal.connectapi.garmin.com/activity-service/activity/1001",
        vec![(200, detail_json)],
    );
    let c = GarminConnector::new(
        Box::new(mock),
        "fixture@example.com",
        Secret::new("fixture-passwort"),
    );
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
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(429, "too many"), (200, "[]")],
    );
    let c = GarminConnector::new(
        Box::new(mock),
        "fixture@example.com",
        Secret::new("fixture-passwort"),
    );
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
fn sync_health_schreibt_daily_health_inklusive_gewicht_in_gramm() {
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route(
        "https://personal.connectapi.garmin.com/usersummary-service/usersummary/daily/4242/2026-02-25",
        vec![(
            200,
            r#"{"sleepTimeSeconds": 28800, "sleepScore": 82, "restingHeartRate": 52, "steps": 9000, "activeKilocalories": 700, "lastNightHrv": 42.5}"#,
        )],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/stress-service/stress/daily/4242/2026-02-25",
        vec![(200, r#"{"averageStressLevel": 28, "maxStressLevel": 75}"#)],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/weight-service/weight/dateranges",
        vec![(
            200,
            r#"{"dateWeightList": [{"calendarDate": "2026-02-25", "weight": 74200}]}"#,
        )],
    );
    let c = GarminConnector::new(
        Box::new(mock),
        "fixture@example.com",
        Secret::new("fixture-passwort"),
    );
    let conn = db::open_in_memory().unwrap();
    let from = Utc.with_ymd_and_hms(2026, 2, 25, 0, 0, 0).unwrap();
    let to = Utc.with_ymd_and_hms(2026, 2, 26, 0, 0, 0).unwrap();
    let report = c.sync_health(&conn, from, to).unwrap();
    assert_eq!(report.days, 1);
    assert_eq!(report.weight_entries, 1);
    let (weight_g, sleep_s, stress_max, resting): (i64, i64, i64, i64) = conn
        .query_row(
            "SELECT weight_g, sleep_s, stress_max, resting_hr FROM daily_health WHERE date = '2026-02-25' AND source = 'garmin'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(weight_g, 74200, "Gewicht in Gramm");
    assert_eq!(sleep_s, 28800);
    assert_eq!(stress_max, 75);
    assert_eq!(resting, 52);
}

#[test]
fn list_bricht_ab_sobald_eine_seite_vor_dem_fenster_liegt() {
    let mock = MockHttp::new();
    let calls = mock.calls_handle();
    login_routes(&mock);
    // Seite 1 (absteigend): ein Eintrag im Fenster, einer vor `from`
    mock.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=0",
        vec![(
            200,
            r#"[
              {"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "elapsedDuration": 3600.0, "activityType": {"typeKey": "running"}},
              {"activityId": 999, "startTimeGMT": "2026-01-15 07:00:00", "elapsedDuration": 1800.0, "activityType": {"typeKey": "running"}}
            ]"#,
        )],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/activitylist-service/activities/search/activities?start=100",
        vec![(200, r#"[{"activityId": 998, "startTimeGMT": "2026-01-10 07:00:00", "elapsedDuration": 1800.0, "activityType": {"typeKey": "running"}}]"#)],
    );
    let c = GarminConnector::new(Box::new(mock), "f@example.com", Secret::new("pw"));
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
fn sync_health_zaehlt_429_statt_es_zu_schlucken_und_speichert_rohdaten() {
    let mock = MockHttp::new();
    login_routes(&mock);
    // daily 2026-02-25: 429, stress: 200, weight: 200
    mock.route(
        "https://personal.connectapi.garmin.com/usersummary-service/usersummary/daily/4242/2026-02-25",
        vec![(429, "rate limited")],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/stress-service/stress/daily/4242/2026-02-25",
        vec![(200, r#"{"averageStressLevel": 28, "maxStressLevel": 75}"#)],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/weight-service/weight/dateranges",
        vec![(200, r#"{"dateWeightList": [{"calendarDate": "2026-02-25", "weight": 74200}]}"#)],
    );
    let c = GarminConnector::new(Box::new(mock), "f@example.com", Secret::new("pw"));
    let conn = db::open_in_memory().unwrap();
    let from = Utc.with_ymd_and_hms(2026, 2, 25, 0, 0, 0).unwrap();
    let to = Utc.with_ymd_and_hms(2026, 2, 25, 12, 0, 0).unwrap();
    let report = c.sync_health(&conn, from, to).unwrap();
    assert_eq!(report.days, 0, "429-Tag zaehlt nicht als day");
    assert_eq!(report.errors.len(), 1, "429 wird als Fehler gezaehlt, nicht geschluckt");
    assert!(report.errors[0].contains("429") || report.errors[0].contains("daily 2026-02-25"));
    assert_eq!(report.weight_entries, 1);
    // Rohdaten der Stress- und Weight-Antworten sind gespeichert
    let raw: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM raw_payload WHERE source = 'garmin' AND external_id LIKE 'stress:%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(raw, 1, "Stress-Rohdaten in raw_payload");
    let raw_w: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM raw_payload WHERE source = 'garmin' AND external_id LIKE 'weight:%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(raw_w, 1);
}

#[test]
fn ureq_client_ist_lieferbar() {
    // nur Typsicherheit: Produktions-Client kompiliert und ist konstruierbar
    let _ = UreqClient::new();
}
