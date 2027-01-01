//! Zugaenge der Quellen speichern und laden, immer ueber den SecretStore.

use chrono::{DateTime, Utc};
use sportpult_core::rusqlite::Connection;
use sportpult_core::secrets::{default_store, Secret, SecretError};
use sportpult_sync::Connector;

use crate::garmin::GarminTokens;

const UNVOLLSTAENDIG: &str =
    "Die Garmin-Anmeldung ist nicht vollständig gespeichert. Bitte unter „Ich“, „Einstellungen“ neu bei Garmin anmelden.";

/// Liest einen gespeicherten Zugang. None heisst "nicht gesetzt", ein Fehler
/// heisst "nicht lesbar"; beides darf in der Oberflaeche nicht gleich aussehen.
pub fn lesen(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    let wert = default_store(conn).get(key).map_err(nicht_lesbar)?;
    Ok(wert.map(|s| s.expose().to_string()))
}

fn nicht_lesbar(e: SecretError) -> String {
    format!("Der gespeicherte Zugang lässt sich gerade nicht lesen. Bitte Sportpult neu starten. ({e})")
}

/// Speichert die Garmin-Anmeldung. Das Access-Token kommt zuletzt: erst damit
/// gilt Garmin als verbunden.
pub fn garmin_speichern(conn: &Connection, t: GarminTokens) -> Result<(), String> {
    let store = default_store(conn);
    for (key, wert) in [
        ("garmin_client_id", Some(t.client_id)),
        ("garmin_refresh_token", t.refresh_token),
        ("garmin_token_expires_at", t.expires_at.map(|e| e.to_rfc3339())),
        ("garmin_access_token", Some(t.access_token)),
    ] {
        match wert {
            Some(w) => store.set(key, &Secret::new(w)),
            None => store.delete(key),
        }
        .map_err(|e| format!("Die Garmin-Anmeldung ließ sich nicht speichern: {e}"))?;
    }
    Ok(())
}

pub fn garmin_laden(conn: &Connection) -> Result<GarminTokens, String> {
    Ok(GarminTokens {
        access_token: lesen(conn, "garmin_access_token")?.ok_or("Garmin ist noch nicht verbunden")?,
        refresh_token: lesen(conn, "garmin_refresh_token")?,
        client_id: lesen(conn, "garmin_client_id")?.ok_or(UNVOLLSTAENDIG)?,
        expires_at: lesen(conn, "garmin_token_expires_at")?
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
            .map(|d| d.with_timezone(&Utc)),
    })
}

/// Rotierte OAuth-Tokens sofort lokal sichern (P8), nie loggen.
pub fn rotierte_sichern(conn: &Connection, connector: &dyn Connector) {
    if let Some(rot) = connector.rotated_tokens() {
        let store = default_store(conn);
        let prefix = connector.source();
        let _ = store.set(&format!("{}_access_token", prefix), &Secret::new(rot.access_token));
        let _ = store.set(&format!("{}_refresh_token", prefix), &Secret::new(rot.refresh_token));
        if let Some(exp) = rot.expires_at {
            let _ = store.set(&format!("{}_token_expires_at", prefix), &Secret::new(exp.to_rfc3339()));
        }
    }
}
