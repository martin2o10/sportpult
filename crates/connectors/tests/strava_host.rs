//! W13: Strava-API-Basis vor und ab dem Stichtag 04.01.2027. Keine echten Daten.

use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};
use sportpult_connectors::http::{HttpClient, HttpError, HttpResponse};
use sportpult_connectors::strava::{api_basis, StravaConnector, API_ALT, API_NEU};
use sportpult_core::secrets::Secret;
use sportpult_sync::{Connector, Window};

#[test]
fn vor_dem_stichtag_gilt_der_bisherige_host() {
    assert_eq!(api_basis(Utc.with_ymd_and_hms(2026, 12, 14, 12, 0, 0).unwrap()), API_ALT);
    assert_eq!(api_basis(Utc.with_ymd_and_hms(2027, 1, 3, 23, 59, 59).unwrap()), API_ALT);
}

#[test]
fn ab_dem_stichtag_gilt_der_neue_host() {
    assert_eq!(api_basis(Utc.with_ymd_and_hms(2027, 1, 4, 0, 0, 0).unwrap()), API_NEU);
    assert_eq!(api_basis(Utc.with_ymd_and_hms(2027, 6, 1, 8, 0, 0).unwrap()), API_NEU);
}

#[test]
fn hosts_sind_die_erwarteten() {
    assert_eq!(API_ALT, "https://www.strava.com/api/v3");
    assert_eq!(API_NEU, "https://api-v3.strava.com");
}

/// Merkt sich die aufgerufenen URLs; Liste leer, Token-Refresh erfolgreich.
struct Aufzeichner(Arc<Mutex<Vec<String>>>);
impl HttpClient for Aufzeichner {
    fn get(&self, url: &str, _h: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        self.0.lock().unwrap().push(url.to_string());
        Ok(HttpResponse { status: 200, body: "[]".into(), headers: vec![] })
    }
    fn post_form(&self, url: &str, _h: &[(&str, &str)], _f: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        self.0.lock().unwrap().push(url.to_string());
        Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"a-test","refresh_token":"r-test","expires_in":21600}"#.into(),
            headers: vec![],
        })
    }
}

fn liste_mit(c: StravaConnector) {
    c.list(Window { from: "2026-11-01T00:00:00Z".into(), to: "2026-12-01T00:00:00Z".into() })
        .unwrap();
}

#[test]
fn connector_nutzt_heute_den_datumsabhaengigen_host() {
    let urls = Arc::new(Mutex::new(Vec::new()));
    let c = StravaConnector::new(Box::new(Aufzeichner(urls.clone())), "1", Secret::new("s"), None, Some("r0".into()), None);
    let erwartet = api_basis(Utc::now());
    assert_eq!(c.api_base(), erwartet);
    liste_mit(c);
    let urls = urls.lock().unwrap();
    assert!(urls.iter().any(|u| u.starts_with(&format!("{}/athlete/activities", erwartet))), "{urls:?}");
    assert!(urls.iter().any(|u| u == "https://www.strava.com/oauth/token"), "OAuth bleibt unveraendert");
}

#[test]
fn host_ist_ueberschreibbar() {
    let urls = Arc::new(Mutex::new(Vec::new()));
    let c = StravaConnector::new(Box::new(Aufzeichner(urls.clone())), "1", Secret::new("s"), None, Some("r0".into()), None)
        .with_api_base("https://strava.example.invalid/api/v3/");
    liste_mit(c);
    let urls = urls.lock().unwrap();
    assert!(urls.iter().any(|u| u.starts_with("https://strava.example.invalid/api/v3/athlete/activities?")), "{urls:?}");
}
