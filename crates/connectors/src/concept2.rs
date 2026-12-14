//! Concept2-Connector (M3): Online Logbook, OAuth 2.0. Access-Token 7 Tage
//! gueltig, Refresh-Token bis zu 1 Jahr. Nur lesend.

use std::cell::RefCell;
use std::thread::sleep;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
use sportpult_core::secrets::Secret;
use sportpult_sync::{ActivityRef, Connector, Detail, ErgDetail, NewActivity, RotatedTokens, SampleData, SyncError, Window};

use crate::http::{HttpClient, HttpError};

const API: &str = "https://log.concept2.com/api";
const OAUTH_TOKEN: &str = "https://log.concept2.com/oauth/token";
const RESULTS: &str = "/users/me/results";
const RESULT: &str = "/results";
const MIN_BACKOFF: Duration = Duration::from_secs(1);

pub struct Concept2Connector {
    http: Box<dyn HttpClient>,
    client_id: String,
    client_secret: Secret,
    access_token: RefCell<Option<String>>,
    refresh_token: RefCell<Option<String>>,
    /// Ablauf des Access-Tokens (7 Tage). None = unbekannt, dann refresh.
    expires_at: RefCell<Option<DateTime<Utc>>>,
    /// Zuletzt rotierte Tokens (werden nach dem Lauf persistiert).
    rotated: RefCell<Option<RotatedTokens>>,
    max_retries: u32,
}

/// Debug zeigt niemals Secrets (Review P7).
impl std::fmt::Debug for Concept2Connector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Concept2Connector")
            .field("source", &"concept2")
            .finish_non_exhaustive()
    }
}

impl Concept2Connector {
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
            max_retries: 3,
        }
    }

    /// 7-Tage-Token: bei Ablauf gegen das 1-Jahres-Refresh-Token erneuern.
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
                SyncError::connector("concept2", "kein Token: OAuth-Flow zuerst manuell ausfuehren")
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
            .map_err(|e| crate::sanitize::err_http("concept2", "/oauth/token", &e, true))?;
        if resp.status != 200 {
            return Err(SyncError::connector(
                "concept2",
                format!("Token-Refresh fehlgeschlagen: HTTP {}", resp.status),
            ));
        }
        let v: Value = serde_json::from_str(&resp.body)
            .map_err(|e| SyncError::connector("concept2", format!("Token-JSON kaputt: {}", e)))?;
        let access = v["access_token"]
            .as_str()
            .ok_or_else(|| SyncError::connector("concept2", "access_token fehlt"))?
            .to_string();
        if let Some(r) = v["refresh_token"].as_str() {
            *self.refresh_token.borrow_mut() = Some(r.to_string());
        }
        let expires_in = v["expires_in"].as_i64().unwrap_or(7 * 24 * 3600);
        let expires = Utc::now() + chrono::Duration::seconds(expires_in);
        let new_refresh = v["refresh_token"]
            .as_str()
            .unwrap_or(&refresh)
            .to_string();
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
        let url = format!("{}{}", API, path_and_query);
        let mut attempt = 0;
        let mut did_refresh_on_401 = false;
        loop {
            attempt += 1;
            match self
                .http
                .get(&url, &[("Authorization", &format!("Bearer {}", token))])
            {
                // 401: einmal refresh und wiederholen (P8)
                Ok(resp) if resp.status == 401 && !did_refresh_on_401 => {
                    did_refresh_on_401 = true;
                    *self.access_token.borrow_mut() = None;
                    *self.expires_at.borrow_mut() = None;
                    token = self.ensure_token()?;
                    continue;
                }
                Ok(resp) if resp.status == 429 => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("concept2", "429-Limit erreicht"));
                    }
                    sleep(crate::http::backoff_dauer(attempt, Some(&resp)));
                }
                Ok(resp) if resp.status == 200 => {
                    return serde_json::from_str(&resp.body)
                        .map_err(|e| SyncError::connector("concept2", e.to_string()));
                }
                Ok(resp) => {
                    return Err(crate::sanitize::err_status(
                        "concept2",
                        path_and_query,
                        resp.status,
                        &resp.body,
                        false,
                    ))
                }
                Err(HttpError::Status { status: 429, .. }) => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("concept2", "429-Limit erreicht"));
                    }
                    sleep(crate::http::backoff_dauer(attempt, None));
                }
                Err(e) => return Err(crate::sanitize::err_http("concept2", path_and_query, &e, false)),
            }
        }
    }

    /// Schlagdaten-Endpunkt GET /api/users/me/results/{id}/strokes (Issue #4 3.4).
    /// Liefert pro Schlag u. a. strokeLength, peakForce, peakForcePosition,
    /// forceCurve (geprueft gegen oeffentliche Referenzen am 2026-12-14, Doku:
    /// log.concept2.com/developers/documentation). Paginiert, bis 500 pro Seite.
    /// Fehler (z. B. 404 wenn keine Schlagdaten vorliegen) sind kein Fehler.
    fn fetch_strokes(&self, external_id: &str) -> Vec<Value> {
        let mut out = Vec::new();
        // max. 20 Seiten a 500 Schlaege = 10000 Schlaege, danach abbrechen
        for page in 1..=20 {
            let path = format!("{}/{}/strokes?page={}", RESULT, external_id, page);
            match self.api_get(&path) {
                Ok(v) => {
                    let page_data = v["data"]
                        .as_array()
                        .or_else(|| v["strokes"].as_array())
                        .or_else(|| v.as_array());
                    match page_data {
                        Some(arr) if !arr.is_empty() => {
                            let n = arr.len();
                            out.extend(arr.iter().cloned());
                            if n < 500 {
                                break;
                            }
                        }
                        _ => break,
                    }
                }
                Err(_) => break, // keine Schlagdaten fuer diese Aufnahme
            }
        }
        out
    }
}

impl Connector for Concept2Connector {
    fn source(&self) -> &'static str {
        "concept2"
    }

    fn rotated_tokens(&self) -> Option<RotatedTokens> {
        self.rotated.borrow().clone()
    }

    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError> {
        let from = window.from[..10].to_string();
        let to = window.to[..10].to_string();
        let v = self.api_get(&format!("{}?from={}&to={}", RESULTS, from, to))?;
        let entries = v["data"]
            .as_array()
            .or_else(|| v.as_array())
            .ok_or_else(|| SyncError::connector("concept2", "Ergebnisliste fehlt"))?;
        let mut out = Vec::new();
        for e in entries {
            let id = e["id"]
                .as_i64()
                .map(|i| i.to_string())
                .or_else(|| e["id"].as_str().map(|s| s.to_string()))
                .ok_or_else(|| SyncError::connector("concept2", "id fehlt"))?;
            let date_raw = e["date"].as_str().unwrap_or("").to_string();
            // Unlesbares Datum ist ein Datenfehler, kein Grund fuer Utc::now().
            let parsed = sportpult_sync::sport::parse_time(&date_raw).ok_or_else(|| {
                SyncError::InvalidData {
                    src: "concept2".to_string(),
                    msg: format!("unlesbares date: '{}'", date_raw),
                }
            })?;
            out.push(ActivityRef {
                hash: sha256_hex(e.to_string().as_bytes()),
                external_id: id,
                start_time: parsed.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                sport_type: sportpult_sync::canonical_sport("rowing").to_string(),
                duration_s: parse_duration(e["time"].as_str().unwrap_or(""))
                    .or(e["time"].as_f64())
                    .unwrap_or(0.0),
            });
        }
        Ok(out)
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        let v = self.api_get(&format!("{}/{}", RESULT, external_id))?;
        let raw = v.to_string();
        let hash = sha256_hex(raw.as_bytes());
        let time_s = parse_duration(v["time"].as_str().unwrap_or(""))
            .or(v["time"].as_f64())
            .unwrap_or(0.0);
        let date_raw = v["date"].as_str().unwrap_or("").to_string();
        // TODO(PRUEFEN): Concept2 liefert date als "YYYY-MM-DD HH:MM:SS" in
        // Ortszeit; ein verlaessliches Zeitzonenfeld ist in der Doku nicht
        // auffindbar. Bis dahin wird die Ortszeit als UTC interpretiert.
        // Quelle geprueft: log.concept2.com Hilfe/Developer-Portal (kein Doku-Eintrag zur Zeitzone).
        let start = sportpult_sync::sport::parse_time(&date_raw).ok_or_else(|| {
            SyncError::InvalidData {
                src: "concept2".to_string(),
                msg: format!("unlesbares date: '{}'", date_raw),
            }
        })?;
        let strokes = self.fetch_strokes(external_id);
        let (agg, samples) = aggregate_strokes(&strokes);
        Ok(Detail {
            external_id: external_id.to_string(),
            hash: hash.clone(),
            raw_payload: raw,
            activity: NewActivity {
                start_time: start.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                duration_s: time_s,
                sport_type: sportpult_sync::canonical_sport("rowing").to_string(),
                distance_m: v["distance"].as_f64(),
                calories_kcal: v["calories"].as_f64(),
                training_effect: None,
                name: v["name"].as_str().map(|s| s.to_string()),
                avg_heart_rate: v["average_heart_rate"].as_f64().map(|f| f as i64),
                max_heart_rate: v["max_heart_rate"].as_f64().map(|f| f as i64),
                elevation_gain_m: None,
            },
            erg: Some(ErgDetail {
                stroke_count: v["stroke_count"].as_i64().or(v["strokeCount"].as_i64()),
                stroke_rate_avg: v["stroke_rate"].as_f64().or(v["average_stroke_rate"].as_f64()),
                drag_factor: v["drag_factor"].as_f64(),
                split_500m_s: v["split_500m"].as_f64().or_else(|| parse_duration(v["pace"].as_str().unwrap_or(""))),
                avg_power_w: v["average_power"].as_f64().or(v["power"].as_f64()),
                energy_j: v["energy"].as_f64(),
                calories_kcal: v["calories"].as_f64(),
                stroke_length_cm: agg.0,
                peak_force_n: agg.1,
                peak_force_position_pct: agg.2,
            }),
            strength_sets: vec![],
            samples,
        })
    }
}

/// Aggregiert Schlagdaten zu Mittelwerten und baut activity_samples-Zeilen.
/// Annahmen zu Einheiten (laut API-Referenzen): strokeLength in m, peakForce
/// in N, peakForcePosition in Prozent der Drive-Phase, p = Pace in ms/500m.
/// Rueckgabe: ((avg_stroke_length_cm, avg_peak_force_n, avg_peak_pos_pct), samples).
fn aggregate_strokes(strokes: &[Value]) -> ((Option<f64>, Option<f64>, Option<f64>), Vec<SampleData>) {
    let mut samples = Vec::new();
    let (mut len_sum, mut len_n) = (0.0, 0usize);
    let (mut force_sum, mut force_n) = (0.0, 0usize);
    let (mut pos_sum, mut pos_n) = (0.0, 0usize);
    for (i, s) in strokes.iter().enumerate() {
        let seq = i as i64 + 1;
        let ts = s["ts"]
            .as_i64()
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|d| d.to_rfc3339());
        let mut push = |field: &str, value: Option<f64>, unit: &str| {
            if let Some(v) = value {
                samples.push(SampleData {
                    seq,
                    ts: ts.clone(),
                    field: field.to_string(),
                    value: v,
                    unit: Some(unit.to_string()),
                });
            }
        };
        let pace = s["p"].as_f64().map(|ms| ms / 1000.0);
        let watts = s["watts"].as_f64();
        let spm = s["spm"].as_f64();
        let hr = s["hr"].as_f64();
        let len_cm = s["strokeLength"].as_f64().map(|m| m * 100.0);
        let force = s["peakForce"].as_f64();
        let pos = s["peakForcePosition"].as_f64();
        if let Some(l) = len_cm { len_sum += l; len_n += 1; }
        if let Some(f) = force { force_sum += f; force_n += 1; }
        if let Some(p) = pos { pos_sum += p; pos_n += 1; }
        push("erg_pace_s500", pace, "s/500m");
        push("erg_power_w", watts, "W");
        push("erg_spm", spm, "1/min");
        push("erg_hr", hr, "1/min");
        push("erg_stroke_len_cm", len_cm, "cm");
        push("erg_peak_force_n", force, "N");
        push("erg_peak_pos_pct", pos, "%");
    }
    let agg = (
        if len_n > 0 { Some(len_sum / len_n as f64) } else { None },
        if force_n > 0 { Some(force_sum / force_n as f64) } else { None },
        if pos_n > 0 { Some(pos_sum / pos_n as f64) } else { None },
    );
    (agg, samples)
}

/// Concept2-Dauer "H:MM:SS.s" oder "MM:SS.s" in Sekunden.
fn parse_duration(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let sec: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let sec: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + sec)
        }
        _ => None,
    }
}
