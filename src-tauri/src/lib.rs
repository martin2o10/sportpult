//! Sportpult Desktop-App (Tauri 2). Commands verdrahten die Fach-Crates:
//! Sync, Vereinigung, Insights, Digest, Chat. Secrets kommen aus dem lokalen
//! SecretStore und werden nie geloggt.

use sportpult_core::{db, rusqlite, secrets};
use sportpult_core::secrets::Secret;
use tauri::{AppHandle, Manager};

fn db_connection(app: &AppHandle) -> Result<rusqlite::Connection, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    db::open(&db::default_db_path(&dir)).map_err(|e| e.to_string())
}

fn secret_value(app: &AppHandle, key: &str) -> Result<String, String> {
    let conn = db_connection(app)?;
    let store = secrets::default_store(&conn);
    store
        .get(key)
        .map_err(|e| e.to_string())?
        .map(|s| s.expose().to_string())
        .ok_or_else(|| format!("Secret '{}' ist nicht gesetzt", key))
}

/// Oeffnet die lokale SQLite-Datenbank im Benutzerprofil und gibt den Pfad zurueck.
#[tauri::command]
fn db_init(app: AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let path = db::default_db_path(&dir);
    db::open(&path).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Speichert ein Secret lokal (SQLite-Tabelle secret_store). Wird nie geloggt.
#[tauri::command]
fn secret_set(app: AppHandle, key: String, value: String) -> Result<(), String> {
    let conn = db_connection(&app)?;
    let store = secrets::default_store(&conn);
    store.set(&key, &Secret::new(value)).map_err(|e| e.to_string())
}

/// Liefert ein Secret an das Frontend. Wird nie geloggt.
#[tauri::command]
fn secret_get(app: AppHandle, key: String) -> Result<Option<String>, String> {
    let conn = db_connection(&app)?;
    let store = secrets::default_store(&conn);
    Ok(store
        .get(&key)
        .map_err(|e| e.to_string())?
        .map(|s| s.expose().to_string()))
}

/// Automatischer Sync einer Quelle (30d Lookback) plus Vereinigung.
/// Credentials kommen aus dem SecretStore, z. B. garmin_email/garmin_password.
#[tauri::command]
fn sync_run(app: AppHandle, source: String) -> Result<serde_json::Value, String> {
    use sportpult_connectors::garmin::GarminConnector;
    use sportpult_connectors::http::UreqClient;
    use sportpult_connectors::strava::StravaConnector;
    use sportpult_connectors::concept2::Concept2Connector;
    use sportpult_sync::{Connector, MergeEngine, SyncEngine};

    let conn = db_connection(&app)?;
    let connector: Box<dyn Connector> = match source.as_str() {
        "garmin" => Box::new(GarminConnector::new(
            Box::new(UreqClient::new()),
            secret_value(&app, "garmin_email")?,
            Secret::new(secret_value(&app, "garmin_password")?),
        )),
        "strava" => Box::new(StravaConnector::new(
            Box::new(UreqClient::new()),
            secret_value(&app, "strava_client_id")?,
            Secret::new(secret_value(&app, "strava_client_secret")?),
            None,
            Some(secret_value(&app, "strava_refresh_token")?),
        )),
        "concept2" => Box::new(Concept2Connector::new(
            Box::new(UreqClient::new()),
            secret_value(&app, "concept2_client_id")?,
            Secret::new(secret_value(&app, "concept2_client_secret")?),
            None,
            Some(secret_value(&app, "concept2_refresh_token")?),
            None,
        )),
        other => return Err(format!("unbekannte Quelle: {}", other)),
    };
    let report = SyncEngine::new(&conn)
        .sync_source(connector.as_ref(), &Default::default())
        .map_err(|e| e.to_string())?;
    let merge = MergeEngine::new(&conn).run().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "sync": {
            "source": report.source, "listed": report.listed, "new": report.new,
            "changed": report.changed, "unchanged": report.unchanged,
            "details_fetched": report.details_fetched, "upserted": report.upserted,
            "window_from": report.window_from, "window_to": report.window_to,
        },
        "merge": {
            "groups": merge.groups, "merged": merge.merged,
            "master_changed": merge.master_changed, "reviews": merge.reviews,
        }
    }))
}

/// Vereinigung manuell ausfuehren.
#[tauri::command]
fn merge_run(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = db_connection(&app)?;
    let r = sportpult_sync::MergeEngine::new(&conn).run().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({"groups": r.groups, "merged": r.merged, "master_changed": r.master_changed, "reviews": r.reviews}))
}

/// Insight-Engine laufen lassen (Stagnations-Detektor).
#[tauri::command]
fn insights_run(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = db_connection(&app)?;
    let engine = sportpult_insights::InsightEngine::new(&conn);
    let report = engine
        .run(None, chrono::Utc::now())
        .map_err(|e| e.to_string())?;
    let pending = engine.pending().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "scanned_exercises": report.scanned_exercises,
        "created": report.created,
        "skipped_duplicate": report.skipped_duplicate,
        "pending": pending.into_iter().map(|(id, msg, snap)| serde_json::json!({"id": id, "message": msg, "snapshot": snap})).collect::<Vec<_>>(),
    }))
}

/// Insight annehmen.
#[tauri::command]
fn insight_accept(app: AppHandle, id: i64) -> Result<bool, String> {
    let conn = db_connection(&app)?;
    sportpult_insights::InsightEngine::new(&conn)
        .accept(id)
        .map_err(|e| e.to_string())
}

/// Insight verwerfen.
#[tauri::command]
fn insight_dismiss(app: AppHandle, id: i64) -> Result<bool, String> {
    let conn = db_connection(&app)?;
    sportpult_insights::InsightEngine::new(&conn)
        .dismiss(id)
        .map_err(|e| e.to_string())
}

/// Wochen-Digest der letzten Woche rendern.
#[tauri::command]
fn digest_render(app: AppHandle) -> Result<String, String> {
    use chrono::Datelike;
    let conn = db_connection(&app)?;
    let now = chrono::Utc::now();
    let monday = now.date_naive()
        - chrono::Duration::days(now.weekday().num_days_from_monday() as i64 + 7);
    let week_start = monday.and_hms_opt(0, 0, 0).unwrap().and_utc();
    sportpult_digest::render_week(&conn, week_start)
        .map(|d| d.to_text())
        .map_err(|e| e.to_string())
}

/// Chat: ohne Mistral-Key regelbasiert, sonst KI. Persistiert in chat_message.
#[tauri::command]
fn chat_ask(app: AppHandle, input: String) -> Result<String, String> {
    let conn = db_connection(&app)?;
    let mistral = match secret_value(&app, "mistral_api_key") {
        Ok(key) => Some(Box::new(sportpult_chat::MistralHttpClient::new(
            Secret::new(key),
            "mistral-small-latest",
        )) as Box<dyn sportpult_chat::MistralClient>),
        Err(_) => None,
    };
    sportpult_chat::ChatService::new(&conn, mistral)
        .ask(&input, "app")
        .map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            db_init,
            secret_set,
            secret_get,
            sync_run,
            merge_run,
            insights_run,
            insight_accept,
            insight_dismiss,
            digest_render,
            chat_ask
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start von Sportpult");
}
