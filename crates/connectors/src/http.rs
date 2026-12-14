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
        Ok(resp) => {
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
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Err(HttpError::Status {
                status: code,
                body,
            })
        }
        Err(other) => Err(HttpError::Transport(other.to_string())),
    }
}

impl HttpClient for UreqClient {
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
