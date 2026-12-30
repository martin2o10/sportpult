//! P7: Secrets duerfen weder in Fehlermeldungen (sync_state.last_error, Tauri-Fehler)
//! noch im Debug eines Connectors auftauchen.

use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use sportpult_connectors::garmin::{GarminConnector, GarminTokens};
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_core::db;
use sportpult_sync::{SyncEngine, SyncOptions};

fn tokens() -> GarminTokens {
    GarminTokens {
        access_token: "GEHEIM-TOKEN-123".to_string(),
        refresh_token: None,
        client_id: "test-client".to_string(),
        expires_at: None,
    }
}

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

#[test]
fn fehlermeldung_enthaelt_weder_email_noch_token_nor_body() {
    let mock = MockHttp::new();
    // Liste antwortet 401 mit einem Body, der E-Mail und Passwort "leaken" wuerde
    mock.route(
        "https://connectapi.garmin.com/activitylist-service",
        vec![(
            401,
            "<html>Login fehlgeschlagen fuer geheim@example.com password=GEHEIM-PW-456 ticket=GEHEIM-TOKEN-123</html>",
        )],
    );
    let c = GarminConnector::new(Box::new(mock), tokens());
    let conn = db::open_in_memory().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
    let opts = SyncOptions {
        now,
        ..Default::default()
    };
    let err = SyncEngine::new(&conn)
        .sync_source(&c, &opts)
        .unwrap_err()
        .to_string();
    assert!(!err.contains("geheim@example.com"), "Fehler: {}", err);
    assert!(!err.contains("GEHEIM-PW-456"), "Fehler: {}", err);
    assert!(!err.contains("GEHEIM-TOKEN-123"), "Fehler: {}", err);
    assert!(!err.contains("<html>"), "kein HTML-Body im Fehler: {}", err);

    let state_err: String = conn
        .query_row(
            "SELECT last_error FROM sync_state WHERE source = 'garmin'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!state_err.contains("geheim@example.com"), "sync_state: {}", state_err);
    assert!(!state_err.contains("GEHEIM-PW-456"), "sync_state: {}", state_err);
    assert!(!state_err.contains("GEHEIM-TOKEN-123"), "sync_state: {}", state_err);
}

#[test]
fn debug_des_connectors_zeigt_keine_secrets() {
    let mock = MockHttp::new();
    let c = GarminConnector::new(Box::new(mock), tokens());
    let dbg = format!("{:?}", c);
    assert!(!dbg.contains("GEHEIM-TOKEN-123"), "Debug: {}", dbg);
}
