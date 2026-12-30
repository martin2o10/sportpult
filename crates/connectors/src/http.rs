//! Duennes HTTP-Abstraktions-Trait. Produktion: ureq (rustls). Tests: Mock.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    /// Antwort-Header (kleingeschriebene Namen), z. B. retry-after, x-ratelimit-usage.
    pub headers: Vec<(String, String)>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("Transportfehler: {0}")]
    Transport(String),
}

pub trait HttpClient {
    /// Dateiabruf. Status ausserhalb von 200 kommt mit leerem Inhalt zurueck.
    fn get_bytes(&self, url: &str, headers: &[(&str, &str)]) -> Result<(u16, Vec<u8>), HttpError> {
        self.get(url, headers).map(|r| (r.status, r.body.into_bytes()))
    }
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, HttpError>;
    fn post_form(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<HttpResponse, HttpError>;
}

/// Produktions-Client auf Basis von ureq mit rustls.
pub struct UreqClient {
    agent: ureq::Agent,
}

impl Default for UreqClient {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqClient {
    pub fn new() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(30))
                .build(),
        }
    }
}

/// Exponentieller Backoff mit mindestens 1 Sekunde (Sync-Vertrag), Retry-After
/// wird respektiert, Deckel 60 s (Review P10a).
pub fn backoff_dauer(attempt: u32, resp: Option<&HttpResponse>) -> Duration {
    let basis = Duration::from_secs(1);
    let exp = basis * 2u32.saturating_pow(attempt.saturating_sub(1)).min(60);
    let mut wait = exp.max(basis);
    if let Some(ra) = resp.and_then(|r| r.header("retry-after")) {
        if let Ok(secs) = ra.trim().parse::<u64>() {
            wait = wait.max(Duration::from_secs(secs));
        }
    }
    wait
}

/// Kuerzt einen Antwort-Body fuer Fehlermeldungen (Review P7c): nie ungekuerzt
/// in sync_state oder ans Frontend.
pub fn sanitize_body(body: &str) -> String {
    let trimmed: String = body.chars().take(200).collect();
    trimmed.replace('\n', " ")
}

fn map_call(result: Result<ureq::Response, ureq::Error>) -> Result<HttpResponse, HttpError> {
    match result {
        // Auch 4xx/5xx ist eine Antwort: die Connectors entscheiden am Status
        // (401 -> Token erneuern, 429 -> warten, inkl. retry-after-Header).
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
            let status = resp.status();
            let mut headers: Vec<(String, String)> = Vec::new();
            for name in resp.headers_names() {
                if let Some(v) = resp.header(&name) {
                    headers.push((name.to_lowercase(), v.to_string()));
                }
            }
            let body = resp
                .into_string()
                .map_err(|e| HttpError::Transport(e.to_string()))?;
            Ok(HttpResponse {
                status,
                body,
                headers,
            })
        }
        Err(other) => Err(HttpError::Transport(other.to_string())),
    }
}

/// Obergrenze fuer eine Originaldatei.
const MAX_DATEI: u64 = 100 * 1024 * 1024;

impl HttpClient for UreqClient {
    fn get_bytes(&self, url: &str, headers: &[(&str, &str)]) -> Result<(u16, Vec<u8>), HttpError> {
        use std::io::Read;
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        match req.call() {
            Ok(resp) => {
                let status = resp.status();
                let mut daten = Vec::new();
                resp.into_reader()
                    .take(MAX_DATEI)
                    .read_to_end(&mut daten)
                    .map_err(|e| HttpError::Transport(e.to_string()))?;
                Ok((status, daten))
            }
            Err(ureq::Error::Status(status, _)) => Ok((status, Vec::new())),
            Err(e) => Err(HttpError::Transport(e.to_string())),
        }
    }

    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, HttpError> {
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_call(req.call())
    }

    fn post_form(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<HttpResponse, HttpError> {
        let mut req = self.agent.post(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_call(req.send_form(form))
    }
}
