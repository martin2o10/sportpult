//! Garmin-Connector (M2): Personal API auf personal.connectapi.garmin.com.
//!
//! - 24h-JWT wird pro Sync-Lauf frisch geholt (SSO-Ticket gegen DI-OAuth-Token
//!   bei diauth.garmin.com tauschen).
//! - Aktivitaeten ueber /activitylist-service/activities/search/activities (Paging).
//! - Dailies in 30-Tage-Fenstern, Stress max. 28 Tage zurueck, Gewicht in Gramm.
//! - 429-Rate-Limit: Backoff mit mindestens 1 Sekunde Pause.
//! - Nur lesend, schreibt nie zurueck.

use std::cell::RefCell;
use std::thread::sleep;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
use sportpult_core::rusqlite::{Connection, params};
use sportpult_core::secrets::Secret;
use sportpult_sync::{ActivityRef, Connector, Detail, NewActivity, SyncError, Window};

use crate::http::{HttpClient, HttpError, HttpResponse};

const SSO_SIGNIN: &str = "https://sso.garmin.com/sso/signin";
const SSO_SERVICE: &str = "https://connect.garmin.com/modern";
const MODERN_TICKET: &str = "https://connect.garmin.com/modern?ticket=";
const DIAUTH_TOKEN: &str = "https://diauth.garmin.com/diauth/token";
const API: &str = "https://personal.connectapi.garmin.com";
const LIST_ACTIVITIES: &str = "/activitylist-service/activities/search/activities";
const ACTIVITY_DETAIL: &str = "/activity-service/activity";
const SOCIAL_PROFILE: &str = "/userprofile-service/socialProfile";
const DAILY_SUMMARY: &str = "/usersummary-service/usersummary/daily";
const STRESS_DAILY: &str = "/stress-service/stress/daily";
const WEIGHT_RANGE: &str = "/weight-service/weight/dateranges";

/// Minimale Pause bei HTTP 429 laut Sync-Vertrag.
const MIN_BACKOFF: Duration = Duration::from_secs(1);

pub struct GarminConnector {
    http: Box<dyn HttpClient>,
    email: String,
    password: Secret,
    jwt: RefCell<Option<String>>,
    user_id: RefCell<Option<i64>>,
    max_retries: u32,
    backoff: Duration,
}

/// Debug zeigt niemals Secrets (Review P7).
impl std::fmt::Debug for GarminConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GarminConnector")
            .field("source", &"garmin")
            .finish_non_exhaustive()
    }
}

pub struct HealthReport {
    pub days: usize,
    pub weight_entries: usize,
}

impl GarminConnector {
    pub fn new(http: Box<dyn HttpClient>, email: impl Into<String>, password: Secret) -> Self {
        Self {
            http,
            email: email.into(),
            password,
            jwt: RefCell::new(None),
            user_id: RefCell::new(None),
            max_retries: 3,
            backoff: MIN_BACKOFF,
        }
    }

    /// Holt bei Bedarf einen frischen 24h-JWT (SSO -> Ticket -> DI-OAuth-Token).
    fn ensure_jwt(&self) -> Result<(), SyncError> {
        if self.jwt.borrow().is_some() {
            return Ok(());
        }
        let signin_url = format!("{}?service={}", SSO_SIGNIN, urlencode(SSO_SERVICE));
        let page = self
            .http
            .get(&signin_url, &[])
            .map_err(|e| crate::sanitize::err_http("garmin", "/sso/signin", &e, true))?;
        let csrf = extract_attr(&page.body, "name=\"CSRF_TOKEN\"", "value")
            .ok_or_else(|| SyncError::connector("garmin", "CSRF_TOKEN nicht gefunden"))?;
        let resp = self
            .http
            .post_form(
                &signin_url,
                &[("Content-Type", "application/x-www-form-urlencoded")],
                &[
                    ("_csrf", csrf.as_str()),
                    ("username", self.email.as_str()),
                    ("password", self.password.expose()),
                    ("embed", "true"),
                ],
            )
            .map_err(|e| crate::sanitize::err_http("garmin", "/sso/signin", &e, true))?;
        if resp.status != 200 {
            return Err(crate::sanitize::err_status(
                "garmin",
                "/sso/signin",
                resp.status,
                &resp.body,
                true,
            ));
        }
        let ticket = extract_ticket(&resp.body)
            .ok_or_else(|| SyncError::connector("garmin", "SSO-Ticket nicht gefunden"))?;
        let _ = self.http.get(&format!("{}{}", MODERN_TICKET, ticket), &[]);
        let token_resp = self
            .http
            .post_form(DIAUTH_TOKEN, &[], &[("ticket", ticket.as_str())])
            .map_err(|e| crate::sanitize::err_http("garmin", "/di-oauth2-service/oauth/token", &e, true))?;
        if token_resp.status != 200 {
            return Err(crate::sanitize::err_status(
                "garmin",
                "/di-oauth2-service/oauth/token",
                token_resp.status,
                &token_resp.body,
                true,
            ));
        }
        let v: Value = serde_json::from_str(&token_resp.body)
            .map_err(|e| SyncError::connector("garmin", format!("Token-JSON kaputt: {}", e)))?;
        let access = v["access_token"]
            .as_str()
            .ok_or_else(|| SyncError::connector("garmin", "access_token fehlt"))?
            .to_string();
        *self.jwt.borrow_mut() = Some(access);
        Ok(())
    }

    fn api_get(&self, path_and_query: &str) -> Result<Value, SyncError> {
        self.ensure_jwt()?;
        let jwt = self.jwt.borrow().clone().unwrap();
        let url = format!("{}{}", API, path_and_query);
        let resp = self.request_with_backoff(&url, &jwt)?;
        if resp.status != 200 {
            return Err(crate::sanitize::err_status(
                "garmin",
                path_and_query,
                resp.status,
                &resp.body,
                false,
            ));
        }
        serde_json::from_str(&resp.body)
            .map_err(|e| SyncError::connector("garmin", format!("JSON kaputt: {}", e)))
    }

    /// GET mit 429-Backoff (mindestens 1 Sekunde Pause, max. max_retries Versuche).
    fn request_with_backoff(&self, url: &str, jwt: &str) -> Result<HttpResponse, SyncError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let result = self.http.get(url, &[("Authorization", &format!("Bearer {}", jwt))]);
            match result {
                Ok(resp) if resp.status == 429 => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector(
                            "garmin",
                            format!("429 nach {} Versuchen bei {}", attempt - 1, url),
                        ));
                    }
                    sleep(self.backoff.max(MIN_BACKOFF));
                }
                Ok(resp) => return Ok(resp),
                Err(HttpError::Status { status: 429, .. }) => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("garmin", "429-Limit erreicht"));
                    }
                    sleep(self.backoff.max(MIN_BACKOFF));
                }
                Err(e @ HttpError::Status { .. }) => {
                    let endpoint = url.strip_prefix(API).unwrap_or(url);
                    return Err(crate::sanitize::err_http("garmin", endpoint, &e, false));
                }
                Err(e) => {
                    let endpoint = url.strip_prefix(API).unwrap_or(url);
                    return Err(crate::sanitize::err_http("garmin", endpoint, &e, false));
                }
            }
        }
    }

    fn garmin_user_id(&self) -> Result<i64, SyncError> {
        if let Some(id) = *self.user_id.borrow() {
            return Ok(id);
        }
        let v = self.api_get(SOCIAL_PROFILE)?;
        let id = v["id"]
            .as_i64()
            .ok_or_else(|| SyncError::connector("garmin", "user id fehlt im Profil"))?;
        *self.user_id.borrow_mut() = Some(id);
        Ok(id)
    }

    /// Gesundheitsdaten (Dailies, Stress, Gewicht) in daily_health schreiben.
    /// Dailies in 30-Tage-Fenstern, Stress max. 28 Tage, Gewicht in Gramm.
    pub fn sync_health(
        &self,
        conn: &Connection,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<HealthReport, SyncError> {
        let uid = self.garmin_user_id()?;
        let mut report = HealthReport {
            days: 0,
            weight_entries: 0,
        };
        let mut day = from.date_naive();
        let to_day = to.date_naive();
        // Dailies: Fenster auf 30 Tage begrenzen
        let daily_from = if to_day.signed_duration_since(day).num_days() > 30 {
            to_day - ChronoDuration::days(30)
        } else {
            day
        };
        while day <= to_day {
            let date = day.format("%Y-%m-%d").to_string();
            if day >= daily_from {
                if let Ok(v) = self.api_get(&format!("{}/{}/{}", DAILY_SUMMARY, uid, date)) {
                    upsert_daily(conn, &date, &v, None)?;
                    report.days += 1;
                }
            }
            // Stress: hoechstens 28 Tage zurueck
            let stress_from = to_day - ChronoDuration::days(28);
            if day >= stress_from {
                if let Ok(v) = self.api_get(&format!("{}/{}/{}", STRESS_DAILY, uid, date)) {
                    upsert_daily(conn, &date, &Value::Null, Some(&v))?;
                }
            }
            day += ChronoDuration::days(1);
        }
        // Gewicht in Gramm ueber Datumsbereich
        let start_ms = from.timestamp_millis();
        let end_ms = to.timestamp_millis();
        let v = self.api_get(&format!(
            "{}?startDate={}&endDate={}",
            WEIGHT_RANGE, start_ms, end_ms
        ))?;
        if let Some(entries) = v["dateWeightList"].as_array() {
            for e in entries {
                if let (Some(cal), Some(w)) = (
                    e["calendarDate"].as_str(),
                    e["weight"].as_i64().or(e["weight"].as_f64().map(|f| f as i64)),
                ) {
                    upsert_weight(conn, cal, w)?;
                    report.weight_entries += 1;
                }
            }
        }
        Ok(report)
    }
}

impl Connector for GarminConnector {
    fn source(&self) -> &'static str {
        "garmin"
    }

    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError> {
        let from = parse_iso(&window.from).unwrap_or_else(|| Utc::now());
        let to = parse_iso(&window.to).unwrap_or_else(|| Utc::now());
        let mut out = Vec::new();
        let mut start = 0u32;
        let limit = 100u32;
        loop {
            let v = self.api_get(&format!(
                "{}?start={}&limit={}",
                LIST_ACTIVITIES, start, limit
            ))?;
            let entries = v
                .as_array()
                .ok_or_else(|| SyncError::connector("garmin", "Aktivitaetsliste ist kein Array"))?;
            if entries.is_empty() {
                break;
            }
            for e in entries {
                let start_time = e["startTimeGMT"]
                    .as_str()
                    .or(e["startTimeLocal"].as_str())
                    .unwrap_or("")
                    .to_string();
                // Fenster-Filter: unlesbare Zeit wird durchgereicht, die Engine zaehlt sie als invalid.
                let in_window = sportpult_sync::sport::parse_time(&start_time)
                    .map(|t| t >= from && t < to)
                    .unwrap_or(true);
                if !in_window {
                    continue;
                }
                let id = e["activityId"]
                    .as_i64()
                    .map(|i| i.to_string())
                    .or_else(|| e["activityId"].as_str().map(|s| s.to_string()))
                    .ok_or_else(|| SyncError::connector("garmin", "activityId fehlt"))?;
                out.push(ActivityRef {
                    hash: sha256_hex(e.to_string().as_bytes()),
                    external_id: id,
                    start_time,
                    sport_type: sportpult_sync::canonical_sport(
                        e["activityType"]["typeKey"].as_str().unwrap_or(""),
                    )
                    .to_string(),
                    // Gesamtzeit fuer den Fingerprint: elapsedDuration, sonst duration.
                    duration_s: e["elapsedDuration"]
                        .as_f64()
                        .or(e["duration"].as_f64())
                        .unwrap_or(0.0),
                });
            }
            if (entries.len() as u32) < limit {
                break;
            }
            start += limit;
        }
        Ok(out)
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        let v = self.api_get(&format!("{}/{}", ACTIVITY_DETAIL, external_id))?;
        let raw = v.to_string();
        let hash = sha256_hex(raw.as_bytes());
        let start_gmt = v["startTimeGMT"].as_str().unwrap_or("").to_string();
        // Unlesbare Zeit ist ein Datenfehler, kein Grund fuer Utc::now().
        let t = sportpult_sync::sport::parse_time(&start_gmt).ok_or_else(|| SyncError::InvalidData {
            src: "garmin".to_string(),
            msg: format!("unlesbare startTimeGMT: '{}'", start_gmt),
        })?;
        Ok(Detail {
            external_id: external_id.to_string(),
            hash: hash.clone(),
            raw_payload: raw,
            erg: None,
            strength_sets: vec![],
            activity: NewActivity {
                start_time: iso(t),
                duration_s: v["elapsedDuration"]
                    .as_f64()
                    .or(v["duration"].as_f64())
                    .unwrap_or(0.0),
                sport_type: sportpult_sync::canonical_sport(
                    v["activityType"]["typeKey"].as_str().unwrap_or(""),
                )
                .to_string(),
                distance_m: v["distance"].as_f64(),
                calories_kcal: v["calories"].as_f64(),
                training_effect: v["aerobicTrainingEffect"].as_f64(),
                name: v["activityName"].as_str().map(|s| s.to_string()),
                avg_heart_rate: v["averageHR"].as_i64(),
                max_heart_rate: v["maxHR"].as_i64(),
                elevation_gain_m: v["elevationGain"].as_f64(),
            },
        })
    }
}

fn upsert_daily(
    conn: &Connection,
    date: &str,
    daily: &Value,
    stress: Option<&Value>,
) -> Result<(), SyncError> {
    let get = |v: &Value, keys: &[&str]| -> Option<f64> {
        keys.iter().find_map(|k| v[*k].as_f64())
    };
    let sleep_s = get(daily, &["sleepTimeSeconds", "sleepSeconds"]).map(|f| f as i64);
    let sleep_score = get(daily, &["sleepScore", "sleepScores"]).map(|f| f as i64);
    let stress_avg = stress.and_then(|s| get(s, &["averageStressLevel", "avgStressLevel"])).map(|f| f as i64);
    let stress_max = stress.and_then(|s| get(s, &["maxStressLevel"])).map(|f| f as i64);
    let hrv = get(daily, &["hrv"]).or_else(|| daily["lastNightHrv"].as_f64());
    let resting_hr = get(daily, &["restingHeartRate"]).map(|f| f as i64);
    let steps = get(daily, &["steps"]).map(|f| f as i64);
    let active_cal = get(daily, &["activeKilocalories", "activeCalories"]).map(|f| f as i64);
    let weight_g = get(daily, &["weight"]).map(|f| f as i64);
    conn.execute(
        "INSERT INTO daily_health (date, source, weight_g, sleep_s, sleep_score, stress_avg, stress_max, hrv_rmss_ms, resting_hr, steps, active_calories)
         VALUES (?1, 'garmin', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(date, source) DO UPDATE SET
           weight_g = COALESCE(excluded.weight_g, daily_health.weight_g),
           sleep_s = COALESCE(excluded.sleep_s, daily_health.sleep_s),
           sleep_score = COALESCE(excluded.sleep_score, daily_health.sleep_score),
           stress_avg = COALESCE(excluded.stress_avg, daily_health.stress_avg),
           stress_max = COALESCE(excluded.stress_max, daily_health.stress_max),
           hrv_rmss_ms = COALESCE(excluded.hrv_rmss_ms, daily_health.hrv_rmss_ms),
           resting_hr = COALESCE(excluded.resting_hr, daily_health.resting_hr),
           steps = COALESCE(excluded.steps, daily_health.steps),
           active_calories = COALESCE(excluded.active_calories, daily_health.active_calories),
           updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![date, weight_g, sleep_s, sleep_score, stress_avg, stress_max, hrv, resting_hr, steps, active_cal],
    )?;
    Ok(())
}

fn upsert_weight(conn: &Connection, date: &str, weight_g: i64) -> Result<(), SyncError> {
    conn.execute(
        "INSERT INTO daily_health (date, source, weight_g) VALUES (?1, 'garmin', ?2)
         ON CONFLICT(date, source) DO UPDATE SET
           weight_g = excluded.weight_g,
           updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![date, weight_g],
    )?;
    Ok(())
}

fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

fn iso(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}



fn extract_attr(body: &str, marker: &str, attr: &str) -> Option<String> {
    let pos = body.find(marker)?;
    let rest = &body[pos..];
    let key = format!("{}=\"", attr);
    let start = rest.find(&key)? + key.len();
    let end = rest[start..].find('"')? + start;
    Some(rest[start..end].to_string())
}

fn extract_ticket(body: &str) -> Option<String> {
    let pos = body.find("ticket=")?;
    let rest = &body[pos + 7..];
    let end = rest.find(|c: char| c == '"' || c == '&' || c == '\'').unwrap_or(rest.len());
    let ticket = &rest[..end];
    if ticket.starts_with("ST-") {
        Some(ticket.to_string())
    } else {
        None
    }
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
