//! Garmin-Connector: liest Aktivitaeten von connectapi.garmin.com. Nur lesend.
//!
//! Anmeldung: Der Nutzer meldet sich selbst auf der echten Garmin-Seite an
//! (Browserfenster der App, inkl. MFA). Die App sieht das Passwort nie, sie
//! faengt nur das Service-Ticket der Weiterleitung ab (`ticket_aus_url`) und
//! tauscht es gegen ein Zugriffs- und ein Refresh-Token (`ticket_einloesen`).
//! Das ist keine offizielle Garmin-Schnittstelle und kann jederzeit brechen.
//!
//! - Aktivitaeten ueber /activitylist-service/activities/search/activities
//!   (Paging). Die Liste enthaelt alle Felder, die wir speichern; ein eigener
//!   Detailabruf je Aktivitaet entfaellt damit (weniger Anfragen, weniger 429).
//! - 429-Rate-Limit: Backoff mit mindestens 1 Sekunde Pause.

use std::cell::RefCell;
use std::collections::HashMap;
use std::thread::sleep;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
use sportpult_core::rusqlite::{Connection, params};
use sportpult_sync::{ActivityRef, Connector, Detail, NewActivity, RotatedTokens, StrengthSetData, SyncError, Window};

use crate::http::{HttpClient, HttpError, HttpResponse};

const SSO_SIGNIN: &str = "https://sso.garmin.com/portal/sso/de-DE/sign-in";
const SSO_CLIENT_ID: &str = "GarminConnect";
/// Ziel der Weiterleitung nach der Anmeldung. Muss beim Tausch des Tickets
/// exakt gleich angegeben werden, sonst lehnt Garmin das Ticket ab.
const SSO_SERVICE: &str = "https://connect.garmin.com/app";
const DIAUTH_TOKEN: &str = "https://diauth.garmin.com/di-oauth2-service/oauth/token";
/// Garmin wechselt diese IDs gelegentlich; die erste akzeptierte gilt.
/// Referenz: python-garminconnect 0.3.23, client/constants.py.
const DI_CLIENT_IDS: &[&str] = &[
    "GARMIN_CONNECT_MOBILE_ANDROID_DI_2025Q2",
    "GARMIN_CONNECT_MOBILE_ANDROID_DI_2024Q4",
    "GARMIN_CONNECT_MOBILE_ANDROID_DI",
];
const DI_GRANT_TYPE: &str =
    "https://connectapi.garmin.com/di-oauth2-service/oauth/grant/service_ticket";
const USER_AGENT: &str = "sportpult/0.1 (lokal-first Desktop-App)";
const API: &str = "https://connectapi.garmin.com";
const LIST_ACTIVITIES: &str = "/activitylist-service/activities/search/activities";
const ACTIVITY_DETAIL: &str = "/activity-service/activity";
const DOWNLOAD: &str = "/download-service/files/activity";
const SOCIAL_PROFILE: &str = "/userprofile-service/socialProfile";
const DAILY_SUMMARY: &str = "/usersummary-service/usersummary/daily";
const STRESS_DAILY: &str = "/stress-service/stress/daily";
const WEIGHT_RANGE: &str = "/weight-service/weight/dateranges";

/// Zugang nach der Anmeldung. Liegt nur im SecretStore.
#[derive(Clone)]
pub struct GarminTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Client-ID, mit der das Ticket getauscht wurde (fuer den Refresh noetig).
    pub client_id: String,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Adresse der Garmin-Anmeldeseite fuer das Browserfenster.
pub fn login_url() -> String {
    format!(
        "{}?clientId={}&service={}",
        SSO_SIGNIN,
        SSO_CLIENT_ID,
        urlencode(SSO_SERVICE)
    )
}

/// Service-Ticket aus der Weiterleitung nach connect.garmin.com. None bei
/// jeder anderen Adresse, damit nur Garmins eigene Antwort zaehlt.
pub fn ticket_aus_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://connect.garmin.com/")?;
    let query = rest.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or("");
    let ticket = query.split('&').find_map(|p| p.strip_prefix("ticket="))?;
    ticket.starts_with("ST-").then(|| ticket.to_string())
}

/// Tauscht das Service-Ticket gegen Tokens.
pub fn ticket_einloesen(http: &dyn HttpClient, ticket: &str) -> Result<GarminTokens, SyncError> {
    let mut letzter = SyncError::connector("garmin", "Ticket-Tausch fehlgeschlagen");
    for client_id in DI_CLIENT_IDS {
        match token_anfrage(
            http,
            client_id,
            &[
                ("client_id", client_id),
                ("service_ticket", ticket),
                ("grant_type", DI_GRANT_TYPE),
                ("service_url", SSO_SERVICE),
            ],
        ) {
            Ok(t) => return Ok(t),
            Err(e) => letzter = e,
        }
    }
    Err(letzter)
}

fn token_anfrage(
    http: &dyn HttpClient,
    client_id: &str,
    form: &[(&str, &str)],
) -> Result<GarminTokens, SyncError> {
    const PFAD: &str = "/di-oauth2-service/oauth/token";
    let basic = format!("Basic {}", STANDARD.encode(format!("{}:", client_id)));
    let resp = http
        .post_form(
            DIAUTH_TOKEN,
            &[
                ("Authorization", basic.as_str()),
                ("Accept", "application/json"),
                ("User-Agent", USER_AGENT),
            ],
            form,
        )
        .map_err(|e| crate::sanitize::err_http("garmin", PFAD, &e, true))?;
    if resp.status != 200 {
        return Err(crate::sanitize::err_status("garmin", PFAD, resp.status, "", true));
    }
    // Fehlertext ohne Inhalt: die Antwort enthaelt Tokens.
    let v: Value = serde_json::from_str(&resp.body)
        .map_err(|_| SyncError::connector("garmin", "Token-Antwort unlesbar"))?;
    let access = v["access_token"]
        .as_str()
        .ok_or_else(|| SyncError::connector("garmin", "access_token fehlt"))?;
    let expires_in = v["expires_in"].as_i64().unwrap_or(24 * 3600);
    Ok(GarminTokens {
        access_token: access.to_string(),
        refresh_token: v["refresh_token"].as_str().map(str::to_string),
        client_id: client_id.to_string(),
        expires_at: Some(Utc::now() + ChronoDuration::seconds(expires_in)),
    })
}

pub struct GarminConnector {
    http: Box<dyn HttpClient>,
    tokens: RefCell<GarminTokens>,
    rotated: RefCell<Option<RotatedTokens>>,
    /// Listeneintraege des Laufs, aus denen fetch_detail das Detail baut.
    eintraege: RefCell<HashMap<String, Value>>,
    user_id: RefCell<Option<i64>>,
    max_retries: u32,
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
    /// Fehlgeschlagene Abrufe (Datum + sanitizierter Fehler), nicht geschluckt.
    pub errors: Vec<String>,
}

impl GarminConnector {
    pub fn new(http: Box<dyn HttpClient>, tokens: GarminTokens) -> Self {
        Self {
            http,
            tokens: RefCell::new(tokens),
            rotated: RefCell::new(None),
            eintraege: RefCell::new(HashMap::new()),
            user_id: RefCell::new(None),
            max_retries: 3,
        }
    }

    /// Gueltiges Access-Token; laeuft es in den naechsten 5 Minuten ab, wird
    /// es vorher erneuert.
    fn access_token(&self) -> Result<String, SyncError> {
        let bald = Utc::now() + ChronoDuration::minutes(5);
        let abgelaufen = self.tokens.borrow().expires_at.map(|e| e <= bald).unwrap_or(false);
        if abgelaufen {
            self.erneuern()?;
        }
        Ok(self.tokens.borrow().access_token.clone())
    }

    fn erneuern(&self) -> Result<(), SyncError> {
        let alt = self.tokens.borrow().clone();
        let neu_anmelden = || {
            SyncError::connector("garmin", "Anmeldung abgelaufen: bitte Garmin neu verbinden")
        };
        let refresh = alt.refresh_token.ok_or_else(neu_anmelden)?;
        let mut neu = token_anfrage(
            self.http.as_ref(),
            &alt.client_id,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", alt.client_id.as_str()),
                ("refresh_token", refresh.as_str()),
            ],
        )
        .map_err(|e| {
            // Nur eine echte Ablehnung heisst "neu anmelden"; ein Netzfehler nicht.
            let t = e.to_string();
            if ["HTTP 400", "HTTP 401", "HTTP 403"].iter().any(|c| t.contains(c)) {
                neu_anmelden()
            } else {
                e
            }
        })?;
        let refresh_neu = neu.refresh_token.take().unwrap_or(refresh);
        neu.refresh_token = Some(refresh_neu.clone());
        *self.rotated.borrow_mut() = Some(RotatedTokens {
            access_token: neu.access_token.clone(),
            refresh_token: refresh_neu,
            expires_at: neu.expires_at,
        });
        *self.tokens.borrow_mut() = neu;
        Ok(())
    }

    fn api_get(&self, path_and_query: &str) -> Result<Value, SyncError> {
        let url = format!("{}{}", API, path_and_query);
        let mut resp = self.request_with_backoff(&url, &self.access_token()?)?;
        if resp.status == 401 {
            // Token serverseitig ungueltig: einmal erneuern und wiederholen.
            self.erneuern()?;
            resp = self.request_with_backoff(&url, &self.access_token()?)?;
        }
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
            let result = self.http.get(
                url,
                &[
                    ("Authorization", &format!("Bearer {}", jwt)),
                    ("User-Agent", USER_AGENT),
                ],
            );
            match result {
                Ok(resp) if resp.status == 429 => {
                    if attempt > self.max_retries {
                        let endpoint = url.strip_prefix(API).unwrap_or(url);
                        return Err(crate::sanitize::err_status(
                            "garmin",
                            endpoint,
                            429,
                            "",
                            false,
                        ));
                    }
                    sleep(crate::http::backoff_dauer(attempt, Some(&resp)));
                }
                Ok(resp) => return Ok(resp),
                Err(HttpError::Status { status: 429, .. }) => {
                    if attempt > self.max_retries {
                        return Err(SyncError::connector("garmin", "429-Limit erreicht"));
                    }
                    sleep(crate::http::backoff_dauer(attempt, None));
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

    /// Originaldatei der Aufzeichnung (ZIP mit FIT, GPX oder TCX). None, wenn
    /// Garmin keine hat, z. B. bei von Hand eingetragenen Aktivitaeten.
    pub fn originaldatei(&self, external_id: &str) -> Result<Option<Vec<u8>>, SyncError> {
        let pfad = format!("{}/{}", DOWNLOAD, external_id);
        let url = format!("{}{}", API, pfad);
        let mut erneuert = false;
        loop {
            let auth = format!("Bearer {}", self.access_token()?);
            let (status, daten) = self
                .http
                .get_bytes(&url, &[("Authorization", auth.as_str()), ("User-Agent", USER_AGENT)])
                .map_err(|e| crate::sanitize::err_http("garmin", DOWNLOAD, &e, false))?;
            match status {
                200 if !daten.is_empty() => return Ok(Some(daten)),
                200 | 204 | 404 => return Ok(None),
                401 if !erneuert => {
                    erneuert = true;
                    self.erneuern()?;
                }
                _ => return Err(crate::sanitize::err_status("garmin", DOWNLOAD, status, "", false)),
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
        let tx = conn.unchecked_transaction()?;
        let mut report = HealthReport {
            days: 0,
            weight_entries: 0,
            errors: Vec::new(),
        };
        let mut day = from.date_naive();
        let to_day = to.date_naive();
        while day <= to_day {
            let date = day.format("%Y-%m-%d").to_string();
            // Dailies: kompletter Bereich wird abgerufen (auch aeltere Nachtraege),
            // Rohantwort landet in raw_payload.
            match self.api_get(&format!("{}/{}/{}", DAILY_SUMMARY, uid, date)) {
                Ok(v) => {
                    store_raw(&tx, "garmin", &format!("daily:{}", date), &v.to_string())?;
                    upsert_daily(&tx, &date, &v, None)?;
                    report.days += 1;
                }
                Err(e) => report.errors.push(format!("daily {}: {}", date, e)),
            }
            // Stress: API liefert hoechstens 28 Tage zurueck
            let stress_from = to_day - ChronoDuration::days(28);
            if day >= stress_from {
                match self.api_get(&format!("{}/{}/{}", STRESS_DAILY, uid, date)) {
                    Ok(v) => {
                        store_raw(&tx, "garmin", &format!("stress:{}", date), &v.to_string())?;
                        upsert_daily(&tx, &date, &Value::Null, Some(&v))?;
                    }
                    Err(e) => report.errors.push(format!("stress {}: {}", date, e)),
                }
            }
            day += ChronoDuration::days(1);
        }
        // Gewicht in Gramm ueber Datumsbereich
        let start_ms = from.timestamp_millis();
        let end_ms = to.timestamp_millis();
        match self.api_get(&format!(
            "{}?startDate={}&endDate={}",
            WEIGHT_RANGE, start_ms, end_ms
        )) {
            Ok(v) => {
                store_raw(
                    &tx,
                    "garmin",
                    &format!("weight:{}-{}", from.format("%Y-%m-%d"), to.format("%Y-%m-%d")),
                    &v.to_string(),
                )?;
                if let Some(entries) = v["dateWeightList"].as_array() {
                    for e in entries {
                        if let (Some(cal), Some(w)) = (
                            e["calendarDate"].as_str(),
                            e["weight"].as_i64().or(e["weight"].as_f64().map(|f| f as i64)),
                        ) {
                            upsert_weight(&tx, cal, w)?;
                            report.weight_entries += 1;
                        }
                    }
                }
            }
            Err(e) => report.errors.push(format!("weight: {}", e)),
        }
        tx.commit()?;
        Ok(report)
    }
}

impl Connector for GarminConnector {
    fn source(&self) -> &'static str {
        "garmin"
    }

    fn rotated_tokens(&self) -> Option<RotatedTokens> {
        self.rotated.borrow().clone()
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
            // Liste ist absteigend nach Startzeit sortiert: sobald ein Eintrag
            // vor `from` liegt, gibt es keine Treffer mehr auf spaeteren Seiten.
            let page_has_older = entries.iter().any(|e| {
                let st = e["startTimeGMT"].as_str().or(e["startTimeLocal"].as_str()).unwrap_or("");
                sportpult_sync::sport::parse_time(st).map(|t| t < from).unwrap_or(false)
            });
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
                // Ohne Kontofelder: ein neues Profilbild ist keine Aenderung
                // der Aktivitaet.
                let e = ohne_konto(e);
                self.eintraege.borrow_mut().insert(id.clone(), e.clone());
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
            if (entries.len() as u32) < limit || page_has_older {
                break;
            }
            start += limit;
        }
        Ok(out)
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        let bekannt = self.eintraege.borrow().get(external_id).cloned();
        let v = match bekannt {
            Some(v) => v,
            None => self.api_get(&format!("{}/{}", ACTIVITY_DETAIL, external_id))?,
        };
        let mut v = v;
        if sportpult_sync::canonical_sport(typ(&v)) == "strength" {
            let pfad = format!("{}/{}/exerciseSets", ACTIVITY_DETAIL, external_id);
            match self.api_get(&pfad) {
                Ok(s) => v["exerciseSets"] = s["exerciseSets"].clone(),
                // Aktivitaet ohne aufgezeichnete Saetze
                Err(e) if e.to_string().contains("HTTP 404") => {}
                Err(e) => return Err(e),
            }
        }
        detail_aus(external_id, &v)
    }
}

fn typ(v: &Value) -> &str {
    v["activityType"]["typeKey"].as_str().or(v["activityTypeDTO"]["typeKey"].as_str()).unwrap_or("")
}

/// Listeneintrag ohne Angaben zum Konto (Name, Profilbild, Rollen).
fn ohne_konto(e: &Value) -> Value {
    let mut e = e.clone();
    if let Some(o) = e.as_object_mut() {
        o.retain(|k, _| !(k.starts_with("owner") || k.starts_with("user")));
    }
    e
}

/// Arbeitssaetze (ohne Pausen). Garmin liefert das Gewicht in Gramm, 0 oder -1
/// heisst ohne Zusatzgewicht. Je Satz gilt die wahrscheinlichste Uebung.
fn saetze(v: &Value, start: &str) -> Vec<StrengthSetData> {
    let Some(liste) = v["exerciseSets"].as_array() else { return Vec::new() };
    liste
        .iter()
        .filter(|s| s["setType"].as_str() == Some("ACTIVE"))
        .enumerate()
        .map(|(i, s)| {
            let p = |x: &Value| x["probability"].as_f64().unwrap_or(0.0);
            let uebung = s["exercises"].as_array().and_then(|e| e.iter().max_by(|a, b| p(a).total_cmp(&p(b))));
            StrengthSetData {
                exercise_raw: uebung
                    .and_then(|u| u["name"].as_str().or(u["category"].as_str()))
                    .filter(|n| !n.is_empty() && *n != "UNKNOWN")
                    .map(uebungsname),
                set_number: i as i64 + 1,
                reps: s["repetitionCount"].as_i64(),
                weight_kg: s["weight"].as_f64().filter(|g| *g > 0.0).map(|g| g / 1000.0),
                rpe: None,
                duration_s: s["duration"].as_f64(),
                performed_at: s["startTime"]
                    .as_str()
                    .and_then(sportpult_sync::sport::parse_time)
                    .map(iso)
                    .unwrap_or_else(|| start.to_string()),
            }
        })
        .collect()
}

/// Deutsche Namen der gaengigen Uebungen, sonst Garmins Name lesbar gemacht.
fn uebungsname(roh: &str) -> String {
    match roh {
        "BENCH_PRESS" => "Bankdrücken",
        "BARBELL_BENCH_PRESS" => "Bankdrücken Langhantel",
        "DUMBBELL_BENCH_PRESS" => "Bankdrücken Kurzhantel",
        "SQUAT" => "Kniebeuge",
        "BARBELL_BACK_SQUAT" => "Kniebeuge Langhantel",
        "BARBELL_FRONT_SQUAT" => "Frontkniebeuge",
        "GOBLET_SQUAT" => "Goblet Squat",
        "DEADLIFT" => "Kreuzheben",
        "BARBELL_DEADLIFT" => "Kreuzheben Langhantel",
        "ROMANIAN_DEADLIFT" => "Rumänisches Kreuzheben",
        "PULL_UP" => "Klimmzug",
        "LAT_PULLDOWN" => "Latzug",
        "PUSH_UP" => "Liegestütz",
        "PLANK" => "Unterarmstütz",
        "LUNGE" => "Ausfallschritt",
        "ROW" => "Rudern (Kraft)",
        "SHOULDER_PRESS" => "Schulterdrücken",
        "BARBELL_SHOULDER_PRESS" => "Schulterdrücken Langhantel",
        "DUMBBELL_SHOULDER_PRESS" => "Schulterdrücken Kurzhantel",
        "CURL" => "Bizepscurl",
        "TRICEPS_EXTENSION" => "Trizepsstrecken",
        "CALF_RAISE" => "Wadenheben",
        "HIP_RAISE" => "Hüftheben",
        "LATERAL_RAISE" => "Seitheben",
        _ => return sportpult_core::sportart::lesbar(roh),
    }
    .to_string()
}

/// Normiert einen Listeneintrag (flach) oder ein Einzelergebnis. Letzteres
/// traegt die Messwerte unter summaryDTO und die Sportart unter activityTypeDTO.
fn detail_aus(external_id: &str, v: &Value) -> Result<Detail, SyncError> {
    let feld = |k: &str| if v[k].is_null() { &v["summaryDTO"][k] } else { &v[k] };
    let zahl = |k: &str| feld(k).as_f64();
    let raw = v.to_string();
    let start_gmt = feld("startTimeGMT").as_str().unwrap_or("");
    // Unlesbare Zeit ist ein Datenfehler, kein Grund fuer Utc::now().
    let t = sportpult_sync::sport::parse_time(start_gmt).ok_or_else(|| SyncError::InvalidData {
        src: "garmin".to_string(),
        msg: format!("unlesbare startTimeGMT: '{}'", start_gmt),
    })?;
    let typ = typ(v);
    Ok(Detail {
        external_id: external_id.to_string(),
        hash: sha256_hex(raw.as_bytes()),
        raw_payload: raw,
        erg: None,
        strength_sets: saetze(v, &iso(t)),
        samples: vec![],
        activity: NewActivity {
            start_time: iso(t),
            duration_s: zahl("elapsedDuration").or(zahl("duration")).unwrap_or(0.0),
            sport_type: sportpult_sync::canonical_sport(typ).to_string(),
            source_sport: Some(typ.to_lowercase()).filter(|s| !s.is_empty()),
            distance_m: zahl("distance"),
            calories_kcal: zahl("calories"),
            training_effect: zahl("aerobicTrainingEffect").or(zahl("trainingEffect")),
            name: v["activityName"].as_str().map(str::to_string),
            // Garmin liefert den Puls als Kommazahl (z. B. 142.0).
            avg_heart_rate: zahl("averageHR").map(|x| x.round() as i64),
            max_heart_rate: zahl("maxHR").map(|x| x.round() as i64),
            elevation_gain_m: zahl("elevationGain"),
        },
    })
}

/// Rohantwort der Gesundheits-Endpunkte in raw_payload (immer mitspeichern).
fn store_raw(
    tx: &sportpult_core::rusqlite::Transaction,
    source: &str,
    external_id: &str,
    payload: &str,
) -> Result<(), SyncError> {
    let hash = sha256_hex(payload.as_bytes());
    tx.execute(
        "INSERT INTO raw_payload (source, external_id, hash, list_hash, detail_hash, payload, format, byte_size)
         VALUES (?1, ?2, ?3, ?3, ?3, ?4, 'json', ?5)
         ON CONFLICT(source, external_id) DO UPDATE SET
           hash = excluded.hash, list_hash = excluded.list_hash, detail_hash = excluded.detail_hash,
           payload = excluded.payload, format = 'json', byte_size = excluded.byte_size,
           fetched_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![source, external_id, hash, payload, payload.len() as i64],
    )?;
    Ok(())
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
