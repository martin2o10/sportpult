//! Strava-Connector (M3): OAuth 2.0. Basis-URL bis 03.01.2027 www.strava.com/api/v3,
//! ab 04.01.2027 api-v3.strava.com (W13, siehe `api_basis`).
//! Rate-Limits: 100 Requests pro 15 Minuten und 1000 pro Tag. Nur lesend.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::thread::sleep;
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
use sportpult_core::secrets::Secret;
use sportpult_sync::{ActivityRef, Connector, Detail, NewActivity, RotatedTokens, SyncError, Window};

use crate::http::{HttpClient, HttpError};

/// Bisherige API-Basis, gilt bis einschliesslich 03.01.2027.
pub const API_ALT: &str = "https://www.strava.com/api/v3";
/// Neue API-Basis laut Strava-Ankuendigung, gilt ab 04.01.2027 (W13).
pub const API_NEU: &str = "https://api-v3.strava.com";
/// Stichtag der Umstellung: 04.01.2027, 00:00 UTC. Die Uhrzeit nennt die
/// Ankuendigung nicht (soweit bekannt); vor dem Stichtag gegen die aktuelle
/// Strava-Doku pruefen und notfalls hier oder per `with_api_base` anpassen.
pub const API_NEU_AB: (i32, u32, u32) = (2027, 1, 4);

/// API-Basis fuer den Zeitpunkt `now`: vor dem Stichtag [`API_ALT`], ab dem
/// Stichtag [`API_NEU`]. Der OAuth-Endpunkt ist davon nicht betroffen.
pub fn api_basis(now: DateTime<Utc>) -> &'static str {
    let (j, m, t) = API_NEU_AB;
    let stichtag = chrono::NaiveDate::from_ymd_opt(j, m, t)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc());
    match stichtag {
        Some(s) if now >= s => API_NEU,
        _ => API_ALT,
    }
}
const OAUTH_TOKEN: &str = "https://www.strava.com/oauth/token";
const ACTIVITIES: &str = "/athlete/activities";
const ACTIVITY: &str = "/activities";
const MIN_BACKOFF: Duration = Duration::from_secs(1);

/// Rate-Limiter: 100/15min und 1000/Tag.
pub struct RateLimiter {
    quarter: RefCell<VecDeque<Instant>>,
    daily: RefCell<(u32, Option<NaiveDate>)>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            quarter: RefCell::new(VecDeque::new()),
            daily: RefCell::new((0, None)),
        }
    }

    /// Darf gerufen werden? Tageslimit (1000/Tag) bricht mit klarer Meldung ab
    /// statt bis Mitternacht zu schlafen (Review P6c).
    fn allow(&self) -> Result<(), SyncError> {
        let now = Instant::now();
        let mut q = self.quarter.borrow_mut();
        while q.front().map(|t| now.duration_since(*t) >= Duration::from_secs(900)).unwrap_or(false) {
            q.pop_front();
        }
        if q.len() >= 100 {
            let wait = q.front().map(|t| Duration::from_secs(900) - now.duration_since(*t)).unwrap_or(MIN_BACKOFF);
            sleep(wait.max(MIN_BACKOFF));
            while q.front().map(|t| Instant::now().duration_since(*t) >= Duration::from_secs(900)).unwrap_or(false) {
                q.pop_front();
            }
        }
        q.push_back(Instant::now());
        let mut d = self.daily.borrow_mut();
        let today = Utc::now().date_naive();
        if d.1 != Some(today) {
            *d = (0, Some(today));
        }
        if d.0 >= 1000 {
            return Err(SyncError::connector(
                "strava",
                "Tageslimit 1000 Requests erreicht, Sync abgebrochen (neuer Lauf morgen)",
            ));
        }
        d.0 += 1;
        Ok(())
    }
}

pub struct StravaConnector {
    http: Box<dyn HttpClient>,
    client_id: String,
    client_secret: Secret,
    access_token: RefCell<Option<String>>,
    refresh_token: RefCell<Option<String>>,
    expires_at: RefCell<Option<DateTime<Utc>>>,
    /// Zuletzt beim Refresh rotierte Tokens (werden nach dem Lauf persistiert).
    rotated: RefCell<Option<RotatedTokens>>,
    rate: RateLimiter,
    max_retries: u32,
    /// Feste API-Basis (Konfiguration/Tests). None = datumsabhaengig per `api_basis`.
    api_base: Option<String>,
}

/// Debug zeigt niemals Secrets (Review P7).
impl std::fmt::Debug for StravaConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StravaConnector")
            .field("source", &"strava")
            .finish_non_exhaustive()
    }
}

impl StravaConnector {
    pub fn new(
        http: Box<dyn HttpClient>,
        client_id: impl Into<String>,
        client_secret: Secret,
        access_token: Option<String>,
        refresh_token: Option<String>,
        expires_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            http,
            client_id: client_id.into(),
            client_secret,
            access_token: RefCell::new(access_token),
            refresh_token: RefCell::new(refresh_token),
            expires_at: RefCell::new(expires_at),
            rotated: RefCell::new(None),
            rate: RateLimiter::new(),
            max_retries: 3,
            api_base: None,
        }
    }

    /// API-Basis fest vorgeben statt sie aus dem Datum abzuleiten (z. B. wenn
    /// Strava den Stichtag verschiebt). Ohne abschliessenden Schraegstrich.
    pub fn with_api_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = Some(base.into().trim_end_matches('/').to_string());
        self
    }

    /// Basis, die dieser Connector jetzt verwendet.
    pub fn api_base(&self) -> String {
        self.api_base
            .clone()
            .unwrap_or_else(|| api_basis(Utc::now()).to_string())
    }

    /// Token sicherstellen: gueltiges Access-Token nutzen, sonst per Refresh erneuern.
    /// Ablauf wird geprueft (Access-Token lebt 6 h), bei 401 wird einmal erneuert.
    fn ensure_token(&self) -> Result<String, SyncError> {
        let expired = self
            .expires_at
            .borrow()
            .map(|e| Utc::now() >= e)
            .unwrap_or(true);
        if !expired {
            if let Some(t) = self.access_token.borrow().clone() {
                return Ok(t);
            }
        }
        let refresh = self
            .refresh_token
            .borrow()
            .clone()
            .ok_or_else(|| {
                SyncError::connector("strava", "kein Token: OAuth-Flow zuerst manuell ausfuehren")
            })?;
        let resp = self
            .http
            .post_form(
                OAUTH_TOKEN,
                &[],
                &[
                    ("client_id", self.client_id.as_str()),
                    ("client_secret", self.client_secret.expose()),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh.as_str()),
                ],
            )
            .map_err(|e| crate::sanitize::err_http("strava", "/oauth/token", &e, true))?;
        if resp.status != 200 {
            return Err(SyncError::connector(
                "strava",
                format!("Token-Refresh fehlgeschlagen: HTTP {}", resp.status),
            ));
        }
        let v: Value = serde_json::from_str(&resp.body)
            .map_err(|e| SyncError::connector("strava", format!("Token-JSON kaputt: {}", e)))?;
        let access = v["access_token"]
            .as_str()
            .ok_or_else(|| SyncError::connector("strava", "access_token fehlt"))?
            .to_string();
        let new_refresh = v["refresh_token"]
            .as_str()
            .unwrap_or(&refresh)
            .to_string();
        let expires_in = v["expires_in"].as_i64().unwrap_or(6 * 3600);
        let expires = Utc::now() + chrono::Duration::seconds(expires_in);
        // Strava rotiert Refresh-Tokens (developers.strava.com/docs/getting-started
        // OAuth): neues Paar sofort merken und zur Persistierung melden.
        *self.refresh_token.borrow_mut() = Some(new_refresh.clone());
        *self.expires_at.borrow_mut() = Some(expires);
        *self.rotated.borrow_mut() = Some(RotatedTokens {
            access_token: access.clone(),
            refresh_token: new_refresh,
            expires_at: Some(expires),
        });
        *self.access_token.borrow_mut() = Some(access.clone());
        Ok(access)
    }

    fn api_get(&self, path_and_query: &str) -> Result<Value, SyncError> {
        let mut token = self.ensure_token()?;
        let url = format!("{}{}", self.api_base(), path_and_query);
        let mut attempt = 0;
        let mut did_refresh_on_401 = false;
        loop {
            attempt += 1;
            self.rate.allow()?;
            match self
                .http
                .get(&url, &[("Authorization", &format!("Bearer {}", token))])
            {
                // 401: Access-Token abgelaufen -> einmal refresh und wiederholen (P8)
                Ok(resp) if resp.status == 401 && !did_refresh_on_401 => {
                    did_refresh_on_401 = true;
                    *self.access_token.borrow_mut() = None;
                    *self.expires_at.borrow_mut() = None;
                    token = self.ensure_token()?;
                    continue;
                }
                Ok(resp) if resp.status == 429 => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("strava", "429-Limit erreicht"));
                    }
                    sleep(crate::http::backoff_dauer(attempt, Some(&resp)));
                }
                Ok(resp) if resp.status == 200 => {
                    return serde_json::from_str(&resp.body)
                        .map_err(|e| SyncError::connector("strava", e.to_string()));
                }
                Ok(resp) => {
                    return Err(crate::sanitize::err_status(
                        "strava",
                        path_and_query,
                        resp.status,
                        &resp.body,
                        false,
                    ))
                }
                Err(HttpError::Status { status: 429, .. }) => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("strava", "429-Limit erreicht"));
                    }
                    sleep(crate::http::backoff_dauer(attempt, None));
                }
                Err(e) => return Err(crate::sanitize::err_http("strava", path_and_query, &e, false)),
            }
        }
    }
}

impl Connector for StravaConnector {
    fn source(&self) -> &'static str {
        "strava"
    }

    fn rotated_tokens(&self) -> Option<RotatedTokens> {
        self.rotated.borrow().clone()
    }

    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError> {
        let after = DateTime::parse_from_rfc3339(&window.from)
            .map(|d| d.timestamp())
            .unwrap_or(0);
        let before = DateTime::parse_from_rfc3339(&window.to)
            .map(|d| d.timestamp())
            .unwrap_or(i64::MAX);
        let mut out = Vec::new();
        let mut page = 1u32;
        let per_page = 200u32;
        loop {
            let v = self.api_get(&format!(
                "{}?after={}&before={}&page={}&per_page={}",
                ACTIVITIES, after, before, page, per_page
            ))?;
            let entries = v
                .as_array()
                .ok_or_else(|| SyncError::connector("strava", "Liste ist kein Array"))?;
            if entries.is_empty() {
                break;
            }
            for e in entries {
                let id = e["id"]
                    .as_i64()
                    .map(|i| i.to_string())
                    .ok_or_else(|| SyncError::connector("strava", "id fehlt"))?;
                out.push(ActivityRef {
                    hash: sha256_hex(e.to_string().as_bytes()),
                    external_id: id,
                    start_time: e["start_date"].as_str().unwrap_or("").to_string(),
                    sport_type: sportpult_sync::canonical_sport(
                        e["sport_type"].as_str().or(e["type"].as_str()).unwrap_or(""),
                    )
                    .to_string(),
                    // Gesamtzeit fuer den Fingerprint: elapsed_time, sonst moving_time.
                    duration_s: e["elapsed_time"]
                        .as_f64()
                        .or(e["moving_time"].as_f64())
                        .unwrap_or(0.0),
                });
            }
            if (entries.len() as u32) < per_page {
                break;
            }
            page += 1;
        }
        Ok(out)
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        let v = self.api_get(&format!("{}/{}", ACTIVITY, external_id))?;
        let raw = v.to_string();
        let hash = sha256_hex(raw.as_bytes());
        Ok(Detail {
            external_id: external_id.to_string(),
            hash: hash.clone(),
            raw_payload: raw,
            erg: None,
            strength_sets: vec![],
            samples: vec![],
            activity: NewActivity {
                start_time: v["start_date"].as_str().unwrap_or("").to_string(),
                duration_s: v["elapsed_time"]
                    .as_f64()
                    .or(v["moving_time"].as_f64())
                    .unwrap_or(0.0),
                sport_type: sportpult_sync::canonical_sport(
                    v["sport_type"].as_str().or(v["type"].as_str()).unwrap_or(""),
                )
                .to_string(),
                source_sport: v["sport_type"].as_str().or(v["type"].as_str()).map(str::to_lowercase),
                distance_m: v["distance"].as_f64(),
                calories_kcal: v["calories"].as_f64(),
                training_effect: v["suffer_score"].as_f64(),
                name: v["name"].as_str().map(|s| s.to_string()),
                avg_heart_rate: v["average_heartrate"].as_f64().map(|f| f as i64),
                max_heart_rate: v["max_heartrate"].as_f64().map(|f| f as i64),
                elevation_gain_m: v["total_elevation_gain"].as_f64(),
            },
        })
    }
}
