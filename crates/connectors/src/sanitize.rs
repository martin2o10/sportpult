//! Sanitizing von Fehlermeldungen (Review P7c): Fehler enthalten nur Quelle,
//! Endpunkt-Pfad (ohne Query) und HTTP-Status. Antwort-Bodies nur gekuerzt und
//! nie bei Auth-Endpunkten (400/401/403 dort koennen SSO-HTML mit E-Mail stecken).

use sportpult_sync::SyncError;

use crate::http::{HttpError, sanitize_body};

/// Baut eine SyncError aus einem HTTP-Fehler, ohne URL und ungekuerzten Body.
pub fn err_status(src: &str, endpoint: &str, status: u16, body: &str, is_auth: bool) -> SyncError {
    let path = endpoint.split('?').next().unwrap_or(endpoint);
    // Body nur bei Serverfehlern (5xx) und gekuerzt; bei 4xx (insb. Auth-Endpunkte
    // 400/401/403) nie, dort kann SSO-HTML mit E-Mail stecken.
    let suffix = if is_auth || status < 500 {
        String::new()
    } else {
        let s = sanitize_body(body);
        if s.is_empty() {
            String::new()
        } else {
            format!(": {}", s)
        }
    };
    SyncError::connector(src, format!("{} -> HTTP {}{}", path, status, suffix))
}

/// Mappt einen HttpError sicher: Transportfehler enthalten bei ureq die URL
/// (mit Token bei Telegram), die darf nie in Logs oder sync_state landen.
pub fn err_http(src: &str, endpoint: &str, e: &HttpError, is_auth: bool) -> SyncError {
    match e {
        HttpError::Status { status, body } => err_status(src, endpoint, *status, body, is_auth),
        HttpError::Transport(_) => SyncError::connector(
            src,
            format!("{} -> Transportfehler (URL wird nicht geloggt)", endpoint.split('?').next().unwrap_or(endpoint)),
        ),
    }
}
