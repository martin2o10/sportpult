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
    // Fixture nach log.concept2.com/developers/documentation (geprueft
    // 2026-12-20): time in Zehntelsekunden, date = Ende der Einheit,
    // heart_rate als Objekt, keine Pace/Watt auf Ergebnisebene.
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/oauth/access_token",
        vec![(200, "{\"access_token\":\"c2-at\",\"refresh_token\":\"c2-rt\",\"expires_in\":604800}")],
    );
    // spezifischere Routen zuerst: starts_with-Matching in Reihenfolge
    mock.route("https://log.concept2.com/api/users/me/results/9001/strokes", vec![(404, "")]);
    mock.route(
        "https://log.concept2.com/api/users/me/results/9001",
        vec![(
            200,
            r#"{"data": {"id": 9001, "type": "rower", "date": "2026-02-25 08:19:30", "date_utc": "2026-02-25 07:19:30", "timezone": "Europe/Berlin", "distance": 5000, "time": 11700, "time_formatted": "19:30.0", "workout_type": "FixedDistanceSplits", "stroke_data": true, "stroke_rate": 20, "stroke_count": 390, "drag_factor": 125, "calories_total": 300, "heart_rate": {"average": 140, "max": 158}}}"#,
        )],
    );
    mock.route(
        "https://log.concept2.com/api/users/me/results?",
        vec![(
            200,
            r#"{"data": [{"id": 9001, "type": "rower", "date": "2026-02-25 08:19:30", "date_utc": "2026-02-25 07:19:30", "distance": 5000, "time": 11700}], "meta": {"pagination": {"total": 1, "count": 1, "per_page": 250, "current_page": 1, "total_pages": 1}}}"#,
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
    assert!((refs[0].duration_s - 1170.0).abs() < 0.01, "11700 Zehntelsekunden = 1170 s");
    assert_eq!(refs[0].start_time, "2026-02-25T07:00:00Z", "Start = date_utc (Ende) - Dauer");
    let d = c.fetch_detail("9001").unwrap();
    assert_eq!(d.activity.sport_type, "rowing");
    assert_eq!(d.activity.start_time, "2026-02-25T07:00:00Z");
    assert!((d.activity.duration_s - 1170.0).abs() < 0.01);
    assert_eq!(d.activity.avg_heart_rate, Some(140));
    assert_eq!(d.activity.max_heart_rate, Some(158));
    assert_eq!(d.activity.calories_kcal, Some(300.0));
    let erg = d.erg.unwrap();
    assert_eq!(erg.stroke_count, Some(390));
    assert_eq!(erg.stroke_rate_avg, Some(20.0));
    assert_eq!(erg.drag_factor, Some(125.0));
    // 1170 s / 10 x 500 m = 117,0 s pro 500 m; Watt = 2,80 / (0,234 s/m)^3
    assert!((erg.split_500m_s.unwrap() - 117.0).abs() < 0.01);
    assert!((erg.avg_power_w.unwrap() - 218.5).abs() < 0.5);
    assert!(erg.stroke_length_cm.is_none() && erg.peak_force_n.is_none() && erg.peak_force_position_pct.is_none(),
        "Kraftwerte liefert das Logbook nicht");
    assert!(d.samples.is_empty(), "404 auf /strokes = keine Schlagdaten, kein Fehler");
}

#[test]
fn concept2_liste_blaettert_ueber_alle_seiten() {
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/oauth/access_token",
        vec![(200, "{\"access_token\":\"a\",\"refresh_token\":\"r\",\"expires_in\":604800}")],
    );
    mock.route(
        "https://log.concept2.com/api/users/me/results?",
        vec![
            (200, r#"{"data": [{"id": 1, "date": "2026-02-24 10:00:00", "distance": 2000, "time": 4800}], "meta": {"pagination": {"total_pages": 2}}}"#),
            (200, r#"{"data": [{"id": 2, "date": "2026-02-25 10:00:00", "distance": 2000, "time": 4700}], "meta": {"pagination": {"total_pages": 2}}}"#),
        ],
    );
    let c = Concept2Connector::new(Box::new(mock), "cid", Secret::new("cs"), None, Some("r0".to_string()), None);
    let refs = c.list(window()).unwrap();
    assert_eq!(refs.len(), 2, "beide Seiten gelesen");
}

#[test]
fn concept2_schlagdaten_nach_doku_ergeben_pace_spm_puls() {
    // Logbook-Schlagdaten: t (Zehntelsek.), d (dm), p (Zehntelsek./500 m),
    // spm, hr. Keine Kraftwerte.
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/api/users/me/results/9002/strokes",
        vec![(
            200,
            r#"{"data": [
                {"t": 23, "d": 85, "p": 1480, "spm": 19, "hr": 140},
                {"t": 54, "d": 170, "p": 1500, "spm": 20, "hr": 142}
            ]}"#,
        )],
    );
    mock.route(
        "https://log.concept2.com/api/users/me/results/9002",
        vec![(
            200,
            r#"{"id": 9002, "type": "rower", "date": "2026-02-25 08:09:49", "distance": 2000, "time": 4890, "stroke_count": 40, "stroke_rate": 20, "drag_factor": 130, "stroke_data": true}"#,
        )],
    );
    let c = Concept2Connector::new(
        Box::new(mock),
        "cid",
        Secret::new("cs"),
        Some("c2-at".to_string()),
        Some("c2-rt".to_string()),
        Some(chrono::Utc::now() + chrono::Duration::days(6)),
    );
    let d = c.fetch_detail("9002").unwrap();
    let erg = d.erg.unwrap();
    assert!(erg.stroke_length_cm.is_none() && erg.peak_force_n.is_none(), "nur per PM5-Bluetooth");
    // 2 Schlaege x 4 Felder (Pace, Watt, Schlagzahl, Puls)
    assert_eq!(d.samples.len(), 8);
    assert!(d.samples.iter().all(|s| s.field.starts_with("erg_")));
    let pace = d.samples.iter().find(|s| s.field == "erg_pace_s500").unwrap();
    assert!((pace.value - 148.0).abs() < 0.01, "p=1480 Zehntelsekunden = 2:28,0 pro 500 m");
    let watt = d.samples.iter().find(|s| s.field == "erg_power_w").unwrap();
    assert!((watt.value - 107.9).abs() < 0.5, "2,80 / (148/500)^3");
    assert_eq!(pace.ts.as_deref(), Some("2026-02-25T08:01:42.300+00:00"), "Start + t");
}

#[test]
fn concept2_persoenlicher_token_braucht_keinen_oauth_ablauf() {
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/api/users/me/results",
        vec![(200, r#"{"data": []}"#), (401, "")],
    );
    let c = Concept2Connector::mit_token(Box::new(mock), "GEHEIM");
    c.pruefen().unwrap();
    let e = c.pruefen().unwrap_err().to_string();
    assert!(e.contains("neuen Token eintragen"), "{e}");
    assert!(!e.contains("GEHEIM"));
}

#[test]
fn concept2_start_liegt_vor_den_pausen() {
    let mock = MockHttp::new();
    mock.route(
        "https://log.concept2.com/api/users/me/results?",
        vec![(200, r#"{"data": [{"id": 1, "date_utc": "2026-02-25 07:30:00", "distance": 5000, "time": 12000, "rest_time": 6000}]}"#)],
    );
    let refs = Concept2Connector::mit_token(Box::new(mock), "t").list(window()).unwrap();
    assert_eq!((refs[0].start_time.as_str(), refs[0].duration_s), ("2026-02-25T07:00:00Z", 1200.0));
}
