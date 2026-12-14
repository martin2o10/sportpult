//! Fixture-Tests fuer Strava- und Concept2-Connector (MockHttpClient).

use std::collections::VecDeque;
use std::sync::Mutex;

use sportpult_connectors::concept2::Concept2Connector;
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::strava::StravaConnector;
use sportpult_core::secrets::Secret;
use sportpult_sync::{Connector, Window};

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
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        Ok(self.take(url))
    }
    fn post_form(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
        _form: &[(&str, &str)],
    ) -> Result<HttpResponse, HttpError> {
        Ok(self.take(url))
    }
}

fn window() -> Window {
    Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    }
}

#[test]
fn strava_refresh_then_list_and_detail() {
    let mock = MockHttp::new();
    mock.route(
        "https://www.strava.com/oauth/token",
        vec![(200, "{\"access_token\":\"at-1\",\"refresh_token\":\"rt-1\"}")],
    );
    mock.route(
        "https://api-v3.strava.com/athlete/activities",
        vec![(
            200,
            r#"[{"id": 555, "start_date": "2026-02-25T07:00:00Z", "moving_time": 3600.0, "sport_type": "TrailRun"}]"#,
        )],
    );
    mock.route(
        "https://api-v3.strava.com/activities/555",
        vec![(
            200,
            r#"{"id": 555, "name": "Trail Fixture", "start_date": "2026-02-25T07:00:00Z", "moving_time": 3600.0, "elapsed_time": 3700.0, "distance": 10500.0, "calories": 700.0, "average_heartrate": 145.0, "max_heartrate": 170.0, "total_elevation_gain": 300.0, "sport_type": "TrailRun"}"#,
        )],
    );
    let c = StravaConnector::new(
        Box::new(mock),
        "12345",
        Secret::new("cs"),
        None,
        Some("rt-0".to_string()),
    None,
    )
        .with_api_base(sportpult_connectors::strava::API_NEU);
    let refs = c.list(window()).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].external_id, "555");
    assert_eq!(refs[0].sport_type, "running", "TrailRun wird kanonisch running");
    let d = c.fetch_detail("555").unwrap();
    assert_eq!(d.activity.distance_m, Some(10500.0));
    assert_eq!(d.activity.calories_kcal, Some(700.0));
    assert_eq!(d.activity.avg_heart_rate, Some(145));
    assert_eq!(d.activity.max_heart_rate, Some(170));
    assert_eq!(d.activity.elevation_gain_m, Some(300.0));
    assert_eq!(d.activity.start_time, "2026-02-25T07:00:00Z");
}

#[test]
fn concept2_refresh_then_results_and_erg_detail() {
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/oauth/token",
        vec![(200, "{\"access_token\":\"c2-at\",\"refresh_token\":\"c2-rt\",\"expires_in\":604800}")],
    );
    mock.route(
        "https://log.concept2.com/api/users/me/results",
        vec![(
            200,
            r#"{"data": [{"id": 9001, "date": "2026-02-25T08:00:00.000Z", "distance": 5000, "time": "0:19:30.5"}]}"#,
        )],
    );
    mock.route(
        "https://log.concept2.com/api/results/9001",
        vec![(
            200,
            r#"{"id": 9001, "date": "2026-02-25T08:00:00.000Z", "distance": 5000, "time": "0:19:30.5", "calories": 95, "stroke_count": 234, "stroke_rate": 20, "drag_factor": 130, "average_power": 210, "pace": "0:01:57.6"}"#,
        )],
    );
    let c = Concept2Connector::new(
        Box::new(mock),
        "cid",
        Secret::new("cs"),
        None,
        Some("c2-rt-0".to_string()),
        None,
    );
    let refs = c.list(window()).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].sport_type, "rowing");
    assert!((refs[0].duration_s - 1170.5).abs() < 0.01, "0:19:30.5 = 1170.5s");
    let d = c.fetch_detail("9001").unwrap();
    assert_eq!(d.activity.sport_type, "rowing");
    let erg = d.erg.unwrap();
    assert_eq!(erg.stroke_count, Some(234));
    assert_eq!(erg.stroke_rate_avg, Some(20.0));
    assert_eq!(erg.drag_factor, Some(130.0));
    assert_eq!(erg.avg_power_w, Some(210.0));
    assert!((erg.split_500m_s.unwrap() - 117.6).abs() < 0.01);
}
