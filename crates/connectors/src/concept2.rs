//! Concept2-Connector (M3): Online Logbook, OAuth 2.0. Access-Token 7 Tage
//! gueltig, Refresh-Token bis zu 1 Jahr. Nur lesend.

use std::cell::RefCell;
use std::thread::sleep;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
use sportpult_core::secrets::Secret;
use sportpult_sync::{ActivityRef, Connector, Detail, ErgDetail, NewActivity, RotatedTokens, SampleData, SyncError, Window};

use crate::http::{HttpClient, HttpError};

const API: &str = "https://log.concept2.com/api";
const OAUTH_TOKEN: &str = "https://log.concept2.com/oauth/access_token";
/// Liste und Einzelergebnis liegen beide unter /users/{user}/results
/// (log.concept2.com/developers/documentation, geprueft 2026-12-20).
const RESULTS: &str = "/users/me/results";
/// Seitengroesse der Ergebnisliste (API-Maximum 250, Vorgabe 50).
const PAGE_SIZE: usize = 250;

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
    /// Persoenlicher Langzeit-Token statt OAuth: kein Refresh moeglich.
    persoenlich: bool,
    /// Datum ohne Zeitzone als Ortszeit dieses Rechners lesen (sonst UTC).
    ortszeit: bool,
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
            persoenlich: false,
            ortszeit: false,
        }
    }

    /// Zugang mit dem persoenlichen Token aus dem Logbook-Profil (Applications,
    /// "Concept2 Logbook API"). Concept2 empfiehlt ihn fuer die eigenen Daten.
    pub fn mit_token(http: Box<dyn HttpClient>, token: impl Into<String>) -> Self {
        let mut c = Self::new(http, "", Secret::new(""), Some(token.into()), None, None);
        c.persoenlich = true;
        c.ortszeit = true;
        c
    }

    /// Prueft den Token mit einer kleinen Leseanfrage.
    pub fn pruefen(&self) -> Result<(), SyncError> {
        self.api_get(&format!("{}?number=1", RESULTS)).map(|_| ())
    }

    /// 7-Tage-Token: bei Ablauf gegen das 1-Jahres-Refresh-Token erneuern.
    fn ensure_token(&self) -> Result<String, SyncError> {
        if self.persoenlich {
            return self.access_token.borrow().clone().ok_or_else(|| {
                SyncError::connector("concept2", "Token ungueltig oder abgelaufen: bitte neuen Token eintragen")
            });
        }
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
            .map_err(|e| crate::sanitize::err_http("concept2", "/oauth/access_token", &e, true))?;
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

    /// Schlagdaten: GET /users/me/results/{id}/strokes. Laut API-Doku
    /// (geprueft 2026-12-20) liefert jeder Schlag nur t (Zehntelsekunden,
    /// kumuliert), d (Dezimeter, kumuliert), p (Pace in Zehntelsekunden pro
    /// 500 m bzw. 1000 m beim BikeErg), spm und hr. Kraftkurve, Zuglaenge,
    /// Peak-Kraft und Peak-Position liefert das Logbook NICHT; die kommen nur
    /// ueber eine spaetere PM5-Bluetooth-Anbindung. 404 = keine Schlagdaten.
    fn fetch_strokes(&self, external_id: &str) -> Vec<Value> {
        let path = format!("{}/{}/strokes", RESULTS, external_id);
        match self.api_get(&path) {
            Ok(v) => v["data"]
                .as_array()
                .or_else(|| v.as_array())
                .cloned()
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }
}

/// Dauer eines Ergebnisses in Sekunden. Die API liefert time als Ganzzahl in
/// Zehntelsekunden (152350 = 4:13:55,0); aeltere/abweichende Antworten als
/// String "H:MM:SS.s", dazu time_formatted als Rueckfall.
fn result_time_s(v: &Value) -> Option<f64> {
    if let Some(t) = v["time"].as_f64() {
        return Some(t / 10.0);
    }
    v["time"]
        .as_str()
        .and_then(parse_duration)
        .or_else(|| v["time_formatted"].as_str().and_then(parse_duration))
}

/// Startzeit eines Ergebnisses. Laut Doku ist date das ENDE der Einheit
/// (Ortszeit des Monitors); date_utc (falls vorhanden) ist dasselbe in UTC.
/// Start = Ende - Dauer - Pausen: time ist bei Intervallen nur die Arbeitszeit,
/// die Pausen stehen in rest_time (Zehntelsekunden). Ohne date_utc wird die Ortszeit weiter als UTC
/// gelesen, ausser `ortszeit` ist gesetzt: dann gilt die Zeitzone des Rechners.
fn result_start(v: &Value, duration_s: f64, ortszeit: bool) -> Result<DateTime<Utc>, SyncError> {
    let utc = v["date_utc"].as_str().filter(|s| !s.is_empty());
    let raw = utc.or_else(|| v["date"].as_str()).unwrap_or("");
    let end = sportpult_sync::sport::parse_time(raw)
        .map(|t| {
            if utc.is_some() || !ortszeit {
                return t;
            }
            chrono::Local
                .from_local_datetime(&t.naive_utc())
                .earliest()
                .map(|l| l.with_timezone(&Utc))
                .unwrap_or(t)
        }).ok_or_else(|| SyncError::InvalidData {
        src: "concept2".to_string(),
        msg: format!("unlesbares date: '{}'", raw),
    })?;
    let pausen_s = v["rest_time"].as_f64().unwrap_or(0.0).max(0.0) / 10.0;
    Ok(end - chrono::Duration::milliseconds(((duration_s + pausen_s) * 1000.0).round() as i64))
}

/// Concept2-Geraetetyp auf kanonische Sportart (rower/water = rowing,
/// bike = cycling, Rest = other). Fehlt type, ist es ein Ruderergebnis.
fn result_sport(v: &Value) -> &'static str {
    match v["type"].as_str().unwrap_or("rower") {
        "rower" | "water" => sportpult_sync::canonical_sport("rowing"),
        "bike" => sportpult_sync::canonical_sport("cycling"),
        _ => "other",
    }
}

/// Pace pro 500 m in Sekunden aus Zeit und Strecke (Rudern/SkiErg).
fn split_500(time_s: f64, distance_m: Option<f64>) -> Option<f64> {
    match distance_m {
        Some(d) if d > 0.0 && time_s > 0.0 => Some(time_s / (d / 500.0)),
        _ => None,
    }
}

/// Concept2-Formel: Watt = 2,80 / (Sekunden pro Meter)^3.
pub fn watts_from_split_500(split_s: f64) -> Option<f64> {
    if split_s <= 0.0 {
        return None;
    }
    let per_m = split_s / 500.0;
    Some(2.80 / (per_m * per_m * per_m))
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
        // Ein reines Datum meint 0 Uhr; ein Tag mehr, damit heute dabei ist.
        let to = sportpult_sync::sport::parse_time(&window.to)
            .map(|t| (t + chrono::Duration::days(1)).format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| window.to[..10].to_string());
        let mut out = Vec::new();
        // Paginierung ueber meta.pagination (Vorgabe 50 pro Seite, max. 250).
        for page in 1..=40 {
            let v = self.api_get(&format!(
                "{}?from={}&to={}&number={}&page={}",
                RESULTS, from, to, PAGE_SIZE, page
            ))?;
            let entries = v["data"]
                .as_array()
                .or_else(|| v.as_array())
                .ok_or_else(|| SyncError::connector("concept2", "Ergebnisliste fehlt"))?;
            for e in entries {
                let id = e["id"]
                    .as_i64()
                    .map(|i| i.to_string())
                    .or_else(|| e["id"].as_str().map(|s| s.to_string()))
                    .ok_or_else(|| SyncError::connector("concept2", "id fehlt"))?;
                let duration_s = result_time_s(e).unwrap_or(0.0);
                // Unlesbares Datum ist ein Datenfehler, kein Grund fuer Utc::now().
                let start = result_start(e, duration_s, self.ortszeit)?;
                out.push(ActivityRef {
                    hash: sha256_hex(e.to_string().as_bytes()),
                    external_id: id,
                    start_time: start.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    sport_type: result_sport(e).to_string(),
                    duration_s,
                });
            }
            let total_pages = v["meta"]["pagination"]["total_pages"].as_u64().unwrap_or(1);
            if entries.is_empty() || page as u64 >= total_pages {
                break;
            }
        }
        Ok(out)
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        let v = self.api_get(&format!("{}/{}", RESULTS, external_id))?;
        let v = if v["data"].is_object() { v["data"].clone() } else { v };
        let raw = v.to_string();
        let hash = sha256_hex(raw.as_bytes());
        let time_s = result_time_s(&v).unwrap_or(0.0);
        let start = result_start(&v, time_s, self.ortszeit)?;
        let sport = result_sport(&v);
        let distance_m = v["distance"].as_f64();
        let calories = v["calories_total"].as_f64().or(v["calories"].as_f64());
        let hr = &v["heart_rate"];
        let avg_hr = hr["average"].as_f64().or(v["average_heart_rate"].as_f64());
        let max_hr = hr["max"].as_f64().or(v["max_heart_rate"].as_f64());
        // Pace/Watt gibt es auf Ergebnisebene nicht, sie werden aus Zeit und
        // Strecke berechnet (nur Rudern; BikeErg-Pace gilt pro 1000 m).
        let split = if sport == "rowing" { split_500(time_s, distance_m) } else { None };
        let power = split.and_then(watts_from_split_500);
        let strokes = if v["stroke_data"].as_bool() == Some(false) {
            Vec::new()
        } else {
            self.fetch_strokes(external_id)
        };
        let samples = stroke_samples(&strokes, start, sport == "rowing");
        Ok(Detail {
            external_id: external_id.to_string(),
            hash: hash.clone(),
            raw_payload: raw,
            activity: NewActivity {
                start_time: start.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                duration_s: time_s,
                sport_type: sport.to_string(),
                source_sport: Some(
                    match v["type"].as_str().unwrap_or("rower") {
                        "rower" => "indoor_rowing",
                        "water" => "rowing",
                        "bike" => "bikeerg",
                        andere => andere,
                    }
                    .to_string(),
                ),
                distance_m,
                calories_kcal: calories,
                training_effect: None,
                name: v["name"].as_str().map(|s| s.to_string()),
                avg_heart_rate: avg_hr.map(|f| f as i64),
                max_heart_rate: max_hr.map(|f| f as i64),
                elevation_gain_m: None,
            },
            erg: Some(ErgDetail {
                stroke_count: v["stroke_count"].as_i64(),
                stroke_rate_avg: v["stroke_rate"].as_f64(),
                drag_factor: v["drag_factor"].as_f64(),
                split_500m_s: split,
                avg_power_w: power,
                energy_j: v["wattminutes_total"].as_f64().map(|wm| wm * 60.0),
                calories_kcal: calories,
                // Nur per PM5-Bluetooth verfuegbar, nicht ueber das Logbook.
                stroke_length_cm: None,
                peak_force_n: None,
                peak_force_position_pct: None,
            }),
            strength_sets: vec![],
            samples,
        })
    }
}

/// Baut activity_samples-Zeilen aus den Logbook-Schlagdaten: Pace (s/500 m),
/// Watt (berechnet, nur Rudern), Schlagzahl und Puls je Schlag. Zeitstempel =
/// Start + t. Felder ohne Wert werden ausgelassen.
fn stroke_samples(strokes: &[Value], start: DateTime<Utc>, rowing: bool) -> Vec<SampleData> {
    let mut samples = Vec::new();
    for (i, s) in strokes.iter().enumerate() {
        let seq = i as i64 + 1;
        let ts = s["t"]
            .as_f64()
            .map(|t| (start + chrono::Duration::milliseconds((t * 100.0).round() as i64)).to_rfc3339());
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
        // p in Zehntelsekunden (971 = 1:37,1 pro 500 m)
        let pace = s["p"].as_f64().map(|tenths| tenths / 10.0).filter(|p| *p > 0.0);
        let watts = if rowing { pace.and_then(watts_from_split_500) } else { None };
        push("erg_pace_s500", if rowing { pace } else { None }, "s/500m");
        push("erg_power_w", watts, "W");
        push("erg_spm", s["spm"].as_f64(), "1/min");
        push("erg_hr", s["hr"].as_f64().filter(|h| *h > 0.0), "1/min");
    }
    samples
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
