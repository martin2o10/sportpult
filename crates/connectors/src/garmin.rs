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

use sportpult_core::uebungen;
use std::cell::RefCell;
use std::collections::HashMap;
use std::thread::sleep;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::Value;
use sportpult_core::hash::sha256_hex;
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
    name: RefCell<Option<String>>,
    max_retries: u32,
    bei_erneuerung: Option<Box<dyn Fn(&GarminTokens)>>,
}

/// Debug zeigt niemals Secrets (Review P7).
impl std::fmt::Debug for GarminConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GarminConnector")
            .field("source", &"garmin")
            .finish_non_exhaustive()
    }
}

/// Antwort auf die Frage nach einer Originaldatei.
#[derive(Debug, PartialEq)]
pub enum Datei {
    Da(Vec<u8>),
    /// Garmin hat keine, z. B. bei von Hand eingetragenen Aktivitaeten.
    Keine,
    /// Nur diese Datei gibt Garmin gerade nicht heraus (HTTP-Status).
    Abgelehnt(u16),
}

impl GarminConnector {
    pub fn new(http: Box<dyn HttpClient>, tokens: GarminTokens) -> Self {
        Self {
            http,
            tokens: RefCell::new(tokens),
            rotated: RefCell::new(None),
            eintraege: RefCell::new(HashMap::new()),
            name: RefCell::new(None),
            max_retries: 3,
            bei_erneuerung: None,
        }
    }

    /// `f` bekommt neue Tokens sofort. Das alte Refresh-Token ist dann schon
    /// ungueltig: Endet die App mitten im Lauf, waere die Anmeldung sonst weg.
    pub fn bei_erneuerung(mut self, f: impl Fn(&GarminTokens) + 'static) -> Self {
        self.bei_erneuerung = Some(Box::new(f));
        self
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
        if let Some(f) = &self.bei_erneuerung {
            f(&neu);
        }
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

    /// Originaldatei der Aufzeichnung (ZIP mit FIT, GPX oder TCX). Err heisst,
    /// dass gerade gar nichts zu holen ist (Netz, Anmeldung, Ratenlimit).
    pub fn originaldatei(&self, external_id: &str) -> Result<Datei, SyncError> {
        self.roh(&format!("{}/{}", DOWNLOAD, external_id))
    }

    /// Unveraenderte Antwort auf einen Abruf. Eine Absage ist kein Abbruch.
    pub(crate) fn roh(&self, pfad: &str) -> Result<Datei, SyncError> {
        let url = format!("{API}{pfad}");
        let mut erneuert = false;
        loop {
            let auth = format!("Bearer {}", self.access_token()?);
            let (status, daten) = self
                .http
                .get_bytes(&url, &[("Authorization", auth.as_str()), ("User-Agent", USER_AGENT), ("Accept", "*/*")])
                .map_err(|_| SyncError::connector("garmin", "Garmin ist gerade nicht erreichbar"))?;
            return match status {
                200 if !daten.is_empty() => Ok(Datei::Da(daten)),
                200 | 204 | 404 => Ok(Datei::Keine),
                401 if !erneuert => {
                    erneuert = true;
                    self.erneuern()?;
                    continue;
                }
                401 => Err(SyncError::connector("garmin", "Garmin lehnt die Anmeldung ab. Bitte neu anmelden")),
                429 => Err(SyncError::connector("garmin", "Garmin hat zu viele Anfragen gezählt und macht eine Pause (429)")),
                _ => Ok(Datei::Abgelehnt(status)),
            };
        }
    }

    /// Garmins Anzeigename, Teil der Adresse vieler Gesundheitswerte. Das Profil
    /// ist zeitweise gestoert (HTTP 5xx), waehrend die Aktivitaeten laden. Dann
    /// kommt der Name aus der Aktivitaetsliste.
    pub(crate) fn anzeigename(&self) -> Result<String, SyncError> {
        if let Some(n) = self.name.borrow().clone() {
            return Ok(n);
        }
        let name = |v: &Value, feld: &str| v[feld].as_str().filter(|n| !n.trim().is_empty()).map(urlencode);
        let profil = self.api_get(SOCIAL_PROFILE).and_then(|v| {
            name(&v, "displayName").ok_or_else(|| SyncError::connector("garmin", "Im Garmin-Profil fehlt der Anzeigename"))
        });
        let n = match profil {
            Ok(n) => n,
            Err(e) => self
                .api_get(&format!("{LIST_ACTIVITIES}?start=0&limit=1"))
                .ok()
                .and_then(|v| name(&v[0], "ownerDisplayName"))
                .ok_or(e)?,
        };
        *self.name.borrow_mut() = Some(n.clone());
        Ok(n)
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
                exercise_raw: uebung.and_then(|u| {
                    let feld = |k: &str| u[k].as_str().filter(|n| !n.is_empty() && *n != "UNKNOWN");
                    let kategorie = feld("category");
                    Some(uebungen::name(feld("name").or(kategorie)?, kategorie))
                }),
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
