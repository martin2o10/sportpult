//! P8: OAuth-Token-Rotation wird gemeldet und persistiert, 401 fuehrt zu
//! einmaligem Refresh + Retry. MockHttp, keine echten Calls.

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{Duration, Utc};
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
}

// Arc-Wrapper, damit zwei Connectoren (zwei Laeufe) dasselbe Mock teilen.
struct MockHttp2(std::sync::Arc<MockHttp>);
impl HttpClient for MockHttp2 {
    fn get(&self, url: &str, h: &[(&str, &str)]) -> Result<HttpResponse, HttpError> { self.0.get(url, h) }
    fn post_form(&self, url: &str, h: &[(&str, &str)], f: &[(&str, &str)]) -> Result<HttpResponse, HttpError> { self.0.post_form(url, h, f) }
}

impl HttpClient for MockHttp {
    fn get(&self, url: &str, _h: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        let mut routes = self.routes.lock().unwrap();
        for (prefix, queue) in routes.iter_mut() {
            if url.starts_with(prefix.as_str()) {
                let (status, body) = queue.pop_front().unwrap_or((404, String::new()));
                return Ok(HttpResponse { status, body, headers: vec![] });
            }
        }
        Err(HttpError::Status {
            status: 404,
            body: String::new(),
        })
    }
    fn post_form(&self, url: &str, _h: &[(&str, &str)], _f: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        self.get(url, _h)
    }
}

fn window() -> Window {
    Window {
        from: "2026-02-01T00:00:00Z".to_string(),
        to: "2026-03-01T00:00:00Z".to_string(),
    }
}

#[test]
fn strava_refresh_rotiert_und_meldet_neue_tokens_zur_persistierung() {
    let mock = std::sync::Arc::new(MockHttp::new());
    // jeder Refresh liefert ein NEUES Paar (Rotation)
    mock.route(
        "https://www.strava.com/oauth/token",
        vec![
            (200, "{\"access_token\":\"at-1\",\"refresh_token\":\"rt-1\",\"expires_in\":21600}"),
            (200, "{\"access_token\":\"at-2\",\"refresh_token\":\"rt-2\",\"expires_in\":21600}"),
        ],
    );
    mock.route(
        "https://api-v3.strava.com/athlete/activities",
        vec![(200, "[]"), (200, "[]")],
    );
    // Lauf 1: abgelaufener Access-Token -> Refresh mit rt-0
    let c1 = StravaConnector::new(
        Box::new(MockHttp2(std::sync::Arc::clone(&mock))),
        "1",
        Secret::new("s"),
        Some("at-alt".to_string()),
        Some("rt-0".to_string()),
        Some(Utc::now() - Duration::hours(1)),
    )
        .with_api_base(sportpult_connectors::strava::API_NEU);
    c1.list(window()).unwrap();
    let rot1 = c1.rotated_tokens().expect("Rotation meldet Tokens");
    assert_eq!(rot1.access_token, "at-1");
    assert_eq!(rot1.refresh_token, "rt-1");

    // Lauf 2 (neuer Prozess): persistierte Tokens laden, abgelaufen -> Refresh mit rt-1
    let c2 = StravaConnector::new(
        Box::new(MockHttp2(std::sync::Arc::clone(&mock))),
        "1",
        Secret::new("s"),
        Some(rot1.access_token.clone()),
        Some(rot1.refresh_token.clone()),
        Some(Utc::now() - Duration::hours(1)),
    )
        .with_api_base(sportpult_connectors::strava::API_NEU);
    c2.list(window()).unwrap();
    let rot2 = c2.rotated_tokens().unwrap();
    assert_eq!(rot2.access_token, "at-2", "zweiter Refresh nutzt rotiertes rt-1");
    assert_eq!(rot2.refresh_token, "rt-2", "neuestes Refresh-Token wird gemeldet");
}

#[test]
fn strava_401_wird_einmalig_refresht_und_wiederholt() {
    let mock = std::sync::Arc::new(MockHttp::new());
    mock.route(
        "https://www.strava.com/oauth/token",
        vec![
            (200, "{\"access_token\":\"at-neu\",\"refresh_token\":\"rt-neu\",\"expires_in\":21600}"),
            (200, "{\"access_token\":\"at-neu2\",\"refresh_token\":\"rt-neu2\",\"expires_in\":21600}"),
        ],
    );
    mock.route(
        "https://api-v3.strava.com/athlete/activities",
        vec![
            (401, "{\"message\":\"Authorization Error\"}"),
            (200, "[{\"id\": 1, \"start_date\": \"2026-02-25T07:00:00Z\", \"elapsed_time\": 3600.0, \"sport_type\": \"Run\"}]"),
        ],
    );
    // Access-Token vorhanden aber abgelaufen -> erst refresh, dann 401-Retry nutzt at-neu
    let c = StravaConnector::new(
        Box::new(MockHttp2(std::sync::Arc::clone(&mock))),
        "1",
        Secret::new("s"),
        Some("at-abgelaufen".to_string()),
        Some("rt-0".to_string()),
        Some(Utc::now() - Duration::hours(7)),
    )
        .with_api_base(sportpult_connectors::strava::API_NEU);
    let refs = c.list(window()).unwrap();
    assert_eq!(refs.len(), 1, "401 fuehrte zu Refresh + erfolgreichem Retry");
    assert_eq!(refs[0].external_id, "1");
}
