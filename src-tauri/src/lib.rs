//! Sportpult Desktop-App (Tauri 2). Eine gemeinsame SQLite-Verbindung lebt im
//! App-State (Mutex), Migrationen laufen einmal beim Start (setup). Schwere
//! Commands laufen per spawn_blocking, damit der UI-Thread nicht blockiert.
//! Secrets kommen aus dem lokalen SecretStore und werden nie geloggt.

use std::sync::Mutex;

use sportpult_core::{db, rusqlite, secrets};
use sportpult_core::secrets::Secret;
use tauri::{AppHandle, Emitter, Manager};

/// Gemeinsamer App-State: eine Datenbankverbindung, serialisiert ueber Mutex.
struct AppState {
    conn: Mutex<rusqlite::Connection>,
    db_path: String,
}

fn state_conn<'a>(
    app: &'a AppHandle,
) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, String> {
    let state = app.state::<AppState>();
    let inner: &'a AppState = state.inner();
    Ok(inner.conn.lock().map_err(|e| e.to_string())?)
}

fn secret_value(app: &AppHandle, key: &str) -> Result<String, String> {
    let conn = state_conn(app)?;
    let store = secrets::default_store(&conn);
    store
        .get(key)
        .map_err(|e| e.to_string())?
        .map(|s| s.expose().to_string())
        .ok_or_else(|| format!("Secret '{}' ist nicht gesetzt", key))
}

/// Oeffnet die lokale SQLite-Datenbank im Benutzerprofil (legt sie beim ersten
/// Start an) und gibt den Pfad zurueck.
#[tauri::command]
fn db_init(app: AppHandle) -> Result<String, String> {
    Ok(app.state::<AppState>().db_path.clone())
}

/// Speichert ein Secret lokal (SQLite-Tabelle secret_store). Nur erlaubte
/// Schluessel siehe ALLOWED_SECRET_KEYS. Wird nie geloggt.
#[tauri::command]
fn secret_set(app: AppHandle, key: String, value: String) -> Result<(), String> {
    if !ALLOWED_SECRET_KEYS.contains(&key.as_str()) {
        return Err(format!("Secret-Schluessel nicht erlaubt: {}", key));
    }
    let conn = state_conn(&app)?;
    let store = secrets::default_store(&conn);
    store.set(&key, &Secret::new(value)).map_err(|e| e.to_string())
}

/// Prueft, ob ein Secret gesetzt ist, ohne den Wert ans Frontend zu geben.
#[tauri::command]
fn secret_is_set(app: AppHandle, key: String) -> Result<bool, String> {
    let conn = state_conn(&app)?;
    let store = secrets::default_store(&conn);
    Ok(store.get(&key).map_err(|e| e.to_string())?.is_some())
}

/// Erlaubte Secret-Schluessel (Allowlist, Review P7a).
pub const ALLOWED_SECRET_KEYS: &[&str] = &[
    "garmin_email",
    "garmin_password",
    "strava_client_id",
    "strava_client_secret",
    "strava_refresh_token",
    "strava_access_token",
    "strava_token_expires_at",
    "concept2_client_id",
    "concept2_client_secret",
    "concept2_refresh_token",
    "concept2_access_token",
    "concept2_token_expires_at",
    "telegram_bot_token",
    "telegram_chat_id",
    "mistral_api_key",
];

/// Automatischer Sync einer Quelle (30d Lookback) plus Vereinigung.
/// Laeuft in spawn_blocking, Fortschritt per Event "sync-progress".
#[tauri::command]
async fn sync_run(app: AppHandle, source: String) -> Result<serde_json::Value, String> {
    let app2 = app.clone();
    let src = source.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = app2.emit("sync-progress", serde_json::json!({"source": src, "phase": "start"}));
        let result = (|| -> Result<serde_json::Value, String> {
            let conn = state_conn(&app2)?;
            let connector = build_connector(&app2, &src)?;
            let report = sportpult_sync::SyncEngine::new(&conn)
                .sync_source(connector.as_ref(), &Default::default())
                .map_err(|e| e.to_string())?;
            // Rotierte OAuth-Tokens sofort lokal sichern (P8), nie loggen.
            if let Some(rot) = connector.rotated_tokens() {
                let store = secrets::default_store(&conn);
                let prefix = connector.source();
                let _ = store.set(&format!("{}_access_token", prefix), &Secret::new(rot.access_token));
                let _ = store.set(&format!("{}_refresh_token", prefix), &Secret::new(rot.refresh_token));
                if let Some(exp) = rot.expires_at {
                    let _ = store.set(
                        &format!("{}_token_expires_at", prefix),
                        &Secret::new(exp.to_rfc3339()),
                    );
                }
            }
            let _ = app2.emit("sync-progress", serde_json::json!({"source": src, "phase": "merge"}));
            let merge = sportpult_sync::MergeEngine::new(&conn).run().map_err(|e| e.to_string())?;
            // Aktivitaets-Analyse nach jeder neuen Einheit (Issue #4), nach der
            // Vereinigung, damit durch Merge geloeschte IDs uebersprungen werden.
            let analysis = sportpult_analysis::AnalysisEngine::new(&conn)
                .analyze_new(&report.new_ids, chrono::Utc::now())
                .map_err(|e| e.to_string())?;
            let pushed = analysis.results.iter().filter(|r| r.pushed).count();
            // Push-Benachrichtigung per Telegram, nur wenn Token gesetzt und
            // Tages-Budget nicht erschoepft. Fehler beim Versand sind nicht fatal.
            if pushed > 0 {
                if let (Ok(token), Ok(chat_id)) = (
                    secret_value(&app2, "telegram_bot_token"),
                    secret_value(&app2, "telegram_chat_id"),
                ) {
                    if let Ok(chat_id) = chat_id.parse::<i64>() {
                        use sportpult_digest::telegram::TelegramApi;
                        let api = sportpult_digest::telegram::TelegramHttpClient::new(token);
                        for r in analysis.results.iter().filter(|r| r.pushed) {
                            let text = format!("Neue Einheit analysiert ({}):\n{}", r.kind, r.verdict);
                            let _ = api.send_message(chat_id, &text, None);
                        }
                    }
                }
            }
            Ok(serde_json::json!({
                "sync": {
                    "source": report.source, "listed": report.listed, "new": report.new,
                    "changed": report.changed, "unchanged": report.unchanged,
                    "details_fetched": report.details_fetched, "upserted": report.upserted,
                    "invalid": report.invalid, "failed": report.failed,
                    "window_from": report.window_from, "window_to": report.window_to,
                },
                "merge": {
                    "groups": merge.groups, "merged": merge.merged,
                    "master_changed": merge.master_changed, "reviews": merge.reviews,
                },
                "analysis": {
                    "analyzed": analysis.results.len(),
                    "skipped": analysis.skipped,
                    "pushed": pushed,
                }
            }))
        })();
        let _ = app2.emit("sync-progress", serde_json::json!({"source": src, "phase": "done"}));
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Woechentlicher Erweiterungslauf (90 Tage) fuer eine Quelle.
#[tauri::command]
async fn sync_extended(app: AppHandle, source: String) -> Result<serde_json::Value, String> {
    let app2 = app.clone();
    let src = source.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app2)?;
        let connector = build_connector(&app2, &src)?;
        let report = sportpult_sync::SyncEngine::new(&conn)
            .sync_source_extended(connector.as_ref(), &Default::default())
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "source": report.source, "listed": report.listed, "new": report.new,
            "changed": report.changed, "unchanged": report.unchanged,
            "details_fetched": report.details_fetched, "upserted": report.upserted,
            "invalid": report.invalid, "failed": report.failed,
            "window_from": report.window_from, "window_to": report.window_to,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Manueller Neuabgleich eines Zeitraums ("Zeitraum neu abgleichen").
/// from/to als RFC 3339; Pruefung: from < to, to nicht in der Zukunft.
#[tauri::command]
async fn resync_range(app: AppHandle, source: String, from: String, to: String) -> Result<serde_json::Value, String> {
    let app2 = app.clone();
    let (src, from, to) = (source.clone(), from.clone(), to.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app2)?;
        let connector = build_connector(&app2, &src)?;
        let from = chrono::DateTime::parse_from_rfc3339(&from)
            .map_err(|e| format!("from ungueltig: {}", e))?
            .with_timezone(&chrono::Utc);
        let to = chrono::DateTime::parse_from_rfc3339(&to)
            .map_err(|e| format!("to ungueltig: {}", e))?
            .with_timezone(&chrono::Utc);
        let opts = sportpult_sync::SyncOptions::default();
        let report = sportpult_sync::SyncEngine::new(&conn)
            .resync_range(connector.as_ref(), from, to, &opts)
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "source": report.source, "listed": report.listed, "new": report.new,
            "changed": report.changed, "unchanged": report.unchanged,
            "details_fetched": report.details_fetched, "upserted": report.upserted,
            "invalid": report.invalid, "failed": report.failed,
            "window_from": report.window_from, "window_to": report.window_to,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Garmin-Gesundheitsdaten (Dailies/Stress/Gewicht) fuer 30 Tage syncen.
#[tauri::command]
async fn garmin_health_sync(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
        let c = sportpult_connectors::garmin::GarminConnector::new(
            Box::new(sportpult_connectors::http::UreqClient::new()),
            secret_value(&app, "garmin_email")?,
            Secret::new(secret_value(&app, "garmin_password")?),
        );
        let now = chrono::Utc::now();
        let from = now - chrono::Duration::days(30);
        let report = c.sync_health(&conn, from, now).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "days": report.days, "weight_entries": report.weight_entries,
            "errors": report.errors,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Baut den Connector zur Quelle inkl. Credentials aus dem SecretStore.
fn build_connector(app: &AppHandle, source: &str) -> Result<Box<dyn sportpult_sync::Connector>, String> {
    use sportpult_connectors::concept2::Concept2Connector;
    use sportpult_connectors::garmin::GarminConnector;
    use sportpult_connectors::http::UreqClient;
    use sportpult_connectors::strava::StravaConnector;
    match source {
        "garmin" => Ok(Box::new(GarminConnector::new(
            Box::new(UreqClient::new()),
            secret_value(app, "garmin_email")?,
            Secret::new(secret_value(app, "garmin_password")?),
        ))),
        "strava" => Ok(Box::new(StravaConnector::new(
            Box::new(UreqClient::new()),
            secret_value(app, "strava_client_id")?,
            Secret::new(secret_value(app, "strava_client_secret")?),
            secret_value(app, "strava_access_token").ok(),
            Some(secret_value(app, "strava_refresh_token")?),
            secret_value(app, "strava_token_expires_at")
                .ok()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
                .map(|d| d.with_timezone(&chrono::Utc)),
        ))),
        "concept2" => Ok(Box::new(Concept2Connector::new(
            Box::new(UreqClient::new()),
            secret_value(app, "concept2_client_id")?,
            Secret::new(secret_value(app, "concept2_client_secret")?),
            secret_value(app, "concept2_access_token").ok(),
            Some(secret_value(app, "concept2_refresh_token")?),
            secret_value(app, "concept2_token_expires_at")
                .ok()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
                .map(|d| d.with_timezone(&chrono::Utc)),
        ))),
        other => Err(format!("unbekannte Quelle: {}", other)),
    }
}

/// Vereinigung manuell ausfuehren (serialisiert ueber denselben Mutex).
#[tauri::command]
async fn merge_run(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
        let r = sportpult_sync::MergeEngine::new(&conn).run().map_err(|e| e.to_string())?;
        Ok(serde_json::json!({"groups": r.groups, "merged": r.merged, "master_changed": r.master_changed, "reviews": r.reviews, "invalid": r.invalid}))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Insight-Engine laufen lassen (Stagnations-Detektor).
#[tauri::command]
async fn insights_run(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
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
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Insight annehmen.
#[tauri::command]
fn insight_accept(app: AppHandle, id: i64) -> Result<bool, String> {
    let conn = state_conn(&app)?;
    sportpult_insights::InsightEngine::new(&conn)
        .accept(id)
        .map_err(|e| e.to_string())
}

/// Insight verwerfen.
#[tauri::command]
fn insight_dismiss(app: AppHandle, id: i64) -> Result<bool, String> {
    let conn = state_conn(&app)?;
    sportpult_insights::InsightEngine::new(&conn)
        .dismiss(id)
        .map_err(|e| e.to_string())
}

/// Wochen-Digest der letzten Woche rendern.
#[tauri::command]
async fn digest_render(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use chrono::Datelike;
        let conn = state_conn(&app)?;
        let now = chrono::Utc::now();
        let monday = now.date_naive()
            - chrono::Duration::days(now.weekday().num_days_from_monday() as i64 + 7);
        let week_start = monday.and_hms_opt(0, 0, 0).unwrap().and_utc();
        sportpult_digest::render_week(&conn, week_start)
            .map(|d| d.to_text())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Chat: ohne Mistral-Key regelbasiert, sonst KI mit Fallback auf regelbasiert.
/// Persistiert in chat_message.
#[tauri::command]
async fn chat_ask(app: AppHandle, input: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
        let mistral = match secret_value(&app, "mistral_api_key") {
            Ok(key) => Some(Box::new(sportpult_chat::MistralHttpClient::new(
                Secret::new(key),
                "mistral-small-latest",
            )) as Box<dyn sportpult_chat::MistralClient>),
            Err(_) => None,
        };
        let svc = sportpult_chat::ChatService::new(&conn, mistral);
        // Fallback bei KI-Ausfall steckt im ChatService (W12); Fehler hier sind
        // nur noch Datenbankfehler.
        svc.ask(&input, "app").map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let path = db::default_db_path(&dir);
            let conn = db::open(&path).map_err(|e| e.to_string())?;
            app.manage(AppState {
                conn: Mutex::new(conn),
                db_path: path.display().to_string(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            db_init,
            secret_set,
            secret_is_set,
            sync_run,
            sync_extended,
            resync_range,
            garmin_health_sync,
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
