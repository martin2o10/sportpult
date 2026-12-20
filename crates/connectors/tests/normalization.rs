//! P4: Normierung in den Connectors. Fixtures im echten Format je Quelle
//! (anonymisiert, erfundene Werte).

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::TimeZone;

use sportpult_connectors::concept2::Concept2Connector;
use sportpult_connectors::garmin::GarminConnector;
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::strava::StravaConnector;
use sportpult_core::db;
use sportpult_core::secrets::Secret;
use sportpult_sync::{Connector, SyncEngine, SyncOptions, Window};

struct MockHttp {
    routes: Mutex<Vec<(String, VecDeque<(u16, String)>)>>,
}
impl MockHttp {
    fn new() -> Self {
        Self {
            routes: Mutex::new(Vec::new()),
        }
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
    fn take(&self, url: &str) -> HttpResponse {        let mut routes = self.routes.lock().unwrap();
        for (prefix, queue) in routes.iter_mut() {
            if url.starts_with(prefix.as_str()) {
                let (status, body) = queue.pop_front().unwrap_or((404, String::new()));
                return HttpResponse { status, body, headers: vec![] };
            }
        }
        HttpResponse {
            status: 404,
            body: "keine Route".to_string(),
            headers: vec![],
        }
    }
}
impl HttpClient for MockHttp {
    fn get(&self, url: &str, _h: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        Ok(self.take(url))
    }
    fn post_form(&self, url: &str, _h: &[(&str, &str)], _f: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        Ok(self.take(url))
    }
}

fn login_routes(mock: &MockHttp) {
    mock.route(
        "https://sso.garmin.com/sso/signin",
        vec![
            (200, "<input name=\"CSRF_TOKEN\" value=\"csrf-x\" />"),
            (200, "var response_url = 'https://connect.garmin.com/modern?ticket=ST-9';"),
        ],
    );
    mock.route(
        "https://diauth.garmin.com",
        vec![(200, "{\"access_token\":\"jwt-x\"}")],
    );
    mock.route(
        "https://personal.connectapi.garmin.com/userprofile-service/socialProfile",
        vec![(200, "{\"id\": 7}")],
    );
}

fn window() -> Window {
    Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    }
}

#[test]
fn garmin_detail_echte_felder_elapsed_duration_und_kanonische_sportart() {
    let mock = MockHttp::new();
    login_routes(&mock);
    // echtes Format: startTimeGMT "YYYY-MM-DD HH:MM:SS", elapsedDuration (Gesamtzeit) > duration (bewegt)
    mock.route(
        "https://personal.connectapi.garmin.com/activity-service/activity/1001",
        vec![(
            200,
            r#"{"activityId": 1001, "startTimeGMT": "2026-02-25 07:00:00", "duration": 3600.0, "elapsedDuration": 3700.0, "activityType": {"typeKey": "running"}, "distance": 10000.0}"#,
        )],
    );
    let c = GarminConnector::new(Box::new(mock), "f@example.com", Secret::new("pw"));
    let d = c.fetch_detail("1001").unwrap();
    assert_eq!(d.activity.start_time, "2026-02-25T07:00:00Z");
    assert_eq!(d.activity.duration_s, 3700.0, "Gesamtzeit elapsedDuration statt bewegter duration");
    assert_eq!(d.activity.sport_type, "running");
}

#[test]
fn garmin_unlesbare_zeit_ist_invalid_data_kein_fallback() {
    let mock = MockHttp::new();
    login_routes(&mock);
    mock.route(
        "https://personal.connectapi.garmin.com/activity-service/activity/77",
        vec![(200, r#"{"activityId": 77, "startTimeGMT": "garbage", "activityType": {"typeKey": "running"}}"#)],
    );
    let c = GarminConnector::new(Box::new(mock), "f@example.com", Secret::new("pw"));
    let err = c.fetch_detail("77").unwrap_err();
    assert!(err.to_string().contains("unlesbare startTimeGMT"), "{}", err);
}

#[test]
fn strava_run_wird_kanonisch_running_und_elapsed_zaehlt() {
    let mock = MockHttp::new();
    mock.route(
        "https://www.strava.com/oauth/token",
        vec![(200, "{\"access_token\":\"a\",\"refresh_token\":\"r\"}")],
    );
    mock.route(
        "https://api-v3.strava.com/athlete/activities",
        vec![(
            200,
            r#"[{"id": 555, "start_date": "2026-02-25T07:00:00Z", "moving_time": 3500.0, "elapsed_time": 3700.0, "sport_type": "Run"}]"#,
        )],
    );
    let c = StravaConnector::new(Box::new(mock), "1", Secret::new("s"), None, Some("r0".to_string()), None)
        .with_api_base(sportpult_connectors::strava::API_NEU);
    let refs = c.list(window()).unwrap();
    assert_eq!(refs[0].sport_type, "running", "Strava 'Run' -> kanonisch running");
    assert_eq!(refs[0].duration_s, 3700.0, "elapsed_time (Gesamtzeit) statt moving_time");
}

#[test]
fn concept2_datum_ortszeit_format_wird_nach_utc_geparst() {
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/oauth/token",
        vec![(200, "{\"access_token\":\"a\",\"refresh_token\":\"r\",\"expires_in\":604800}")],
    );
    mock.route(
        "https://log.concept2.com/api/users/me/results",
        vec![(
            200,
            r#"{"data": [{"id": 9001, "date": "2026-02-25 08:19:30", "distance": 5000, "time": "0:19:30.5"}]}"#,
        )],
    );
    let c = Concept2Connector::new(Box::new(mock), "cid", Secret::new("cs"), None, Some("r0".to_string()), None);
    let refs = c.list(window()).unwrap();
    // date ist das Ende der Einheit; Start = Ende - 1170,5 s (gerundet auf Sekunden)
    assert_eq!(refs[0].start_time, "2026-02-25T07:59:59Z");
    assert_eq!(refs[0].sport_type, "rowing");
}

#[test]
fn engine_zaehlt_unlesbare_zeiten_als_invalid_und_ueberspringt_sie() {
    use sportpult_core::hash::sha256_hex;
    use sportpult_sync::{ActivityRef, Detail, NewActivity, SyncError};
    struct Mock;
    impl Connector for Mock {
        fn source(&self) -> &'static str {
            "mock"
        }
        fn list(&self, _w: Window) -> Result<Vec<ActivityRef>, SyncError> {
            Ok(vec![ActivityRef {
                external_id: "bad-1".to_string(),
                hash: sha256_hex(b"x"),
                start_time: "kein datum".to_string(),
                sport_type: "running".to_string(),
                duration_s: 100.0,
            }])
        }
        fn fetch_detail(&self, _id: &str) -> Result<Detail, SyncError> {
            Ok(Detail {
                external_id: "bad-1".to_string(),
                raw_payload: "{}".to_string(),
                hash: sha256_hex(b"{}"),
                erg: None,
                strength_sets: vec![],
                samples: vec![],
                activity: NewActivity::default(),
            })
        }
    }
    let conn = db::open_in_memory().unwrap();
    let now = chrono::Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
    let opts = SyncOptions {
        now,
        ..Default::default()
    };
    let report = SyncEngine::new(&conn).sync_source(&Mock, &opts).unwrap();
    assert_eq!(report.invalid, 1, "unlesbare Zeit wird gezaehlt");
    assert_eq!(report.listed, 1);
    assert_eq!(report.upserted, 0, "Eintrag wird uebersprungen, kein Utc::now()-Fallback");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}
