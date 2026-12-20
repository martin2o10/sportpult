//! Sportpult Desktop-App (Tauri 2). Eine gemeinsame SQLite-Verbindung lebt im
//! App-State (Mutex), Migrationen laufen einmal beim Start (setup). Schwere
//! Commands laufen per spawn_blocking, damit der UI-Thread nicht blockiert.
//! Secrets kommen aus dem lokalen SecretStore und werden nie geloggt.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use sportpult_core::{db, rusqlite, secrets};
use sportpult_core::secrets::Secret;
use tauri::{AppHandle, Emitter, Manager};

mod scheduler;

/// Gemeinsamer App-State: eine Datenbankverbindung, serialisiert ueber Mutex.
struct AppState {
    conn: Mutex<rusqlite::Connection>,
    db_path: String,
    scheduler_stop: Mutex<Option<Arc<AtomicBool>>>,
    telegram_stop: Mutex<Option<Arc<AtomicBool>>>,
}

fn state_conn<'a>(
    app: &'a AppHandle,
) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, String> {
    let state = app.state::<AppState>();
    let inner: &'a AppState = state.inner();
    Ok(inner.conn.lock().map_err(|e| e.to_string())?)
}

/// Liest ein Secret ueber eine bereits gesperrte Verbindung. Wer schon einen
/// Guard aus state_conn haelt, MUSS diese Funktion nehmen: secret_value
/// sperrt den (nicht reentranten) Mutex erneut und blockiert sonst fuer immer.
fn secret_in(conn: &rusqlite::Connection, key: &str) -> Result<String, String> {
    let store = secrets::default_store(conn);
    store
        .get(key)
        .map_err(|e| e.to_string())?
        .map(|s| s.expose().to_string())
        .ok_or_else(|| format!("Secret '{}' ist nicht gesetzt", key))
}

/// Secret lesen, wenn noch KEIN Verbindungs-Guard gehalten wird.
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
            sync_pipeline(&app2, &conn, &src, false)
        })();
        let _ = app2.emit("sync-progress", serde_json::json!({"source": src, "phase": "done"}));
        result
    })
    .await
    .map_err(|e| e.to_string())?
}


/// Gemeinsamer Ablauf fuer manuellen Sync (sync_run) und Zeitplaner:
/// Sync (30 oder 90 Tage), rotierte OAuth-Tokens sichern, Vereinigung,
/// Aktivitaets-Analyse der neuen Einheiten und Telegram-Push (Issue #4).
/// Beim allerersten erfolgreichen Sync einer Quelle wird nicht analysiert:
/// das ist Altbestand und landet nur im Wochen-Digest (Laermschutz).
fn sync_pipeline(
    app: &AppHandle,
    conn: &rusqlite::Connection,
    src: &str,
    extended: bool,
) -> Result<serde_json::Value, String> {
    let first_sync: bool = conn
        .query_row(
            "SELECT last_success_at FROM sync_state WHERE source = ?1",
            rusqlite::params![src],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .is_none();
    let connector = build_connector(conn, src)?;
    let engine = sportpult_sync::SyncEngine::new(conn);
    let opts = sportpult_sync::SyncOptions::default();
    let sync_result = if extended {
        engine.sync_source_extended(connector.as_ref(), &opts)
    } else {
        engine.sync_source(connector.as_ref(), &opts)
    };
    // Rotierte Tokens auch dann sichern, wenn der Lauf danach scheitert:
    // das alte Refresh-Token ist nach der Rotation ungueltig.
    persist_rotated(conn, connector.as_ref());
    let report = sync_result.map_err(|e| e.to_string())?;
    let _ = app.emit("sync-progress", serde_json::json!({"source": src, "phase": "merge"}));
    let merge = sportpult_sync::MergeEngine::new(conn).run().map_err(|e| e.to_string())?;
    // Analyse nach der Vereinigung, damit durch Merge geloeschte IDs
    // uebersprungen werden.
    let (analysis_json, backlog) = if first_sync {
        (serde_json::json!({"analyzed": 0, "skipped": [], "pushed": 0, "overflow": 0}), report.new_ids.len())
    } else {
        let analysis = sportpult_analysis::AnalysisEngine::new(conn)
            .analyze_new(&report.new_ids, chrono::Utc::now())
            .map_err(|e| e.to_string())?;
        let pushed = push_analyses(conn, &analysis);
        (
            serde_json::json!({
                "analyzed": analysis.results.len(),
                "skipped": analysis.skipped,
                "pushed": pushed,
                "overflow": analysis.overflow,
            }),
            0,
        )
    };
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
        "analysis": analysis_json,
        "backlog_not_analyzed": backlog,
    }))
}

/// Rotierte OAuth-Tokens sofort lokal sichern (P8), nie loggen.
fn persist_rotated(conn: &rusqlite::Connection, connector: &dyn sportpult_sync::Connector) {
    if let Some(rot) = connector.rotated_tokens() {
        let store = secrets::default_store(conn);
        let prefix = connector.source();
        let _ = store.set(&format!("{}_access_token", prefix), &Secret::new(rot.access_token));
        let _ = store.set(&format!("{}_refresh_token", prefix), &Secret::new(rot.refresh_token));
        if let Some(exp) = rot.expires_at {
            let _ = store.set(&format!("{}_token_expires_at", prefix), &Secret::new(exp.to_rfc3339()));
        }
    }
}

/// Analysen per Telegram pushen, solange das Tages-Budget reicht; danach eine
/// Sammel-Meldung (Issue #4 3.6). Versandfehler sind nicht fatal.
fn push_analyses(conn: &rusqlite::Connection, analysis: &sportpult_analysis::AnalysisRunReport) -> usize {
    let pushed = analysis.results.iter().filter(|r| r.pushed).count();
    if pushed == 0 && analysis.overflow == 0 {
        return 0;
    }
    if let (Ok(token), Ok(chat_id)) = (secret_in(conn, "telegram_bot_token"), secret_in(conn, "telegram_chat_id")) {
        if let Ok(chat_id) = chat_id.parse::<i64>() {
            use sportpult_digest::telegram::TelegramApi;
            let api = sportpult_digest::telegram::TelegramHttpClient::new(token);
            for r in analysis.results.iter().filter(|r| r.pushed) {
                let art = match r.kind.as_str() {
                    "run" => "Lauf",
                    "strength" => "Kraft",
                    "erg" => "Erg",
                    _ => "Einheit",
                };
                let text = format!("Analyse {}:\n{}", art, r.verdict);
                let _ = api.send_message(chat_id, &text, None);
            }
            if analysis.overflow > 0 {
                let _ = api.send_message(
                    chat_id,
                    &format!(
                        "Heute schon {} Analyse-Pushs. {} weitere Einheiten wurden analysiert und sind in der App einsehbar.",
                        pushed, analysis.overflow
                    ),
                    None,
                );
            }
        }
    }
    pushed
}

/// Woechentlicher Erweiterungslauf (90 Tage) fuer eine Quelle.
#[tauri::command]
async fn sync_extended(app: AppHandle, source: String) -> Result<serde_json::Value, String> {
    let app2 = app.clone();
    let src = source.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app2)?;
        let connector = build_connector(&conn, &src)?;
        let result = sportpult_sync::SyncEngine::new(&conn)
            .sync_source_extended(connector.as_ref(), &Default::default());
        persist_rotated(&conn, connector.as_ref());
        let report = result.map_err(|e| e.to_string())?;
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
        let connector = build_connector(&conn, &src)?;
        let from = chrono::DateTime::parse_from_rfc3339(&from)
            .map_err(|e| format!("from ungueltig: {}", e))?
            .with_timezone(&chrono::Utc);
        let to = chrono::DateTime::parse_from_rfc3339(&to)
            .map_err(|e| format!("to ungueltig: {}", e))?
            .with_timezone(&chrono::Utc);
        let opts = sportpult_sync::SyncOptions::default();
        let result = sportpult_sync::SyncEngine::new(&conn)
            .resync_range(connector.as_ref(), from, to, &opts);
        persist_rotated(&conn, connector.as_ref());
        let report = result.map_err(|e| e.to_string())?;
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
            secret_in(&conn, "garmin_email")?,
            Secret::new(secret_in(&conn, "garmin_password")?),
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
fn build_connector(conn: &rusqlite::Connection, source: &str) -> Result<Box<dyn sportpult_sync::Connector>, String> {
    use sportpult_connectors::concept2::Concept2Connector;
    use sportpult_connectors::garmin::GarminConnector;
    use sportpult_connectors::http::UreqClient;
    use sportpult_connectors::strava::StravaConnector;
    match source {
        "garmin" => Ok(Box::new(GarminConnector::new(
            Box::new(UreqClient::new()),
            secret_in(conn, "garmin_email")?,
            Secret::new(secret_in(conn, "garmin_password")?),
        ))),
        "strava" => Ok(Box::new(StravaConnector::new(
            Box::new(UreqClient::new()),
            secret_in(conn, "strava_client_id")?,
            Secret::new(secret_in(conn, "strava_client_secret")?),
            secret_in(conn, "strava_access_token").ok(),
            Some(secret_in(conn, "strava_refresh_token")?),
            secret_in(conn, "strava_token_expires_at")
                .ok()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
                .map(|d| d.with_timezone(&chrono::Utc)),
        ))),
        "concept2" => Ok(Box::new(Concept2Connector::new(
            Box::new(UreqClient::new()),
            secret_in(conn, "concept2_client_id")?,
            Secret::new(secret_in(conn, "concept2_client_secret")?),
            secret_in(conn, "concept2_access_token").ok(),
            Some(secret_in(conn, "concept2_refresh_token")?),
            secret_in(conn, "concept2_token_expires_at")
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
        let mistral = match secret_in(&conn, "mistral_api_key") {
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

/// Aktivitaeten als Liste fürs Frontend.
#[tauri::command]
fn activities_list(app: AppHandle, limit: i64) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, start_time, sport_type, source_master, distance_m, duration_s, calories_kcal
             FROM activity ORDER BY start_time DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows: Vec<serde_json::Value> = stmt
        .query_map([limit], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "start_time": r.get::<_, String>(1)?,
                "sport_type": r.get::<_, String>(2)?,
                "source_master": r.get::<_, String>(3)?,
                "distance_m": r.get::<_, Option<f64>>(4)?,
                "duration_s": r.get::<_, f64>(5)?,
                "calories_kcal": r.get::<_, Option<f64>>(6)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!(rows))
}

/// Sync-Status aller Quellen (ohne Secrets).
#[tauri::command]
fn sync_states(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let mut stmt = conn
        .prepare("SELECT source, last_sync_at, last_success_at, last_error, window_start, window_end, stats FROM sync_state")
        .map_err(|e| e.to_string())?;
    let rows: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            Ok(serde_json::json!({
                "source": r.get::<_, String>(0)?,
                "last_sync_at": r.get::<_, Option<String>>(1)?,
                "last_success_at": r.get::<_, Option<String>>(2)?,
                "last_error": r.get::<_, Option<String>>(3)?,
                "window_start": r.get::<_, Option<String>>(4)?,
                "window_end": r.get::<_, Option<String>>(5)?,
                "stats": r.get::<_, Option<String>>(6)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!(rows))
}

/// Offene Review-Eintraege (mehrdeutige Matches).
#[tauri::command]
fn reviews_list(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let mut stmt = conn
        .prepare("SELECT id, activity_id, candidate_source, candidate_external_id, reason, status, created_at FROM merge_review WHERE status = 'pending' ORDER BY created_at")
        .map_err(|e| e.to_string())?;
    let rows: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "activity_id": r.get::<_, i64>(1)?,
                "candidate_source": r.get::<_, String>(2)?,
                "candidate_external_id": r.get::<_, String>(3)?,
                "reason": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "created_at": r.get::<_, String>(6)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!(rows))
}

/// Review-Eintrag erledigen: 'merged' oder 'ignored'.
#[tauri::command]
fn review_resolve(app: AppHandle, id: i64, action: String) -> Result<bool, String> {
    if action != "merged" && action != "ignored" {
        return Err("action muss 'merged' oder 'ignored' sein".to_string());
    }
    let conn = state_conn(&app)?;
    let n = conn
        .execute(
            "UPDATE merge_review SET status = ?1, resolved_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2 AND status = 'pending'",
            rusqlite::params![action, id],
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// Startet den Hintergrund-Scheduler (automatischer Pull als Default:
/// taeglich 30d-Sync + Insights, woechentlich 90d + Digest).
#[tauri::command]
fn scheduler_start(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let mut slot = state.scheduler_stop.lock().map_err(|e| e.to_string())?;
    if slot.is_some() {
        return Ok(false);
    }
    let stop = Arc::new(AtomicBool::new(false));
    *slot = Some(stop.clone());
    let app2 = app.clone();
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            run_scheduler_tick(&app2);
            // alle 60 Minuten pruefen
            for _ in 0..60 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
    });
    Ok(true)
}

/// Stoppt den Hintergrund-Scheduler.
#[tauri::command]
fn scheduler_stop(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let mut slot = state.scheduler_stop.lock().map_err(|e| e.to_string())?;
    if let Some(stop) = slot.take() {
        stop.store(true, Ordering::Relaxed);
        return Ok(true);
    }
    Ok(false)
}

fn app_meta_get(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| r.get(0))
        .ok()
        .flatten()
}

fn app_meta_set(conn: &rusqlite::Connection, key: &str, value: &str) {
    let _ = conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        rusqlite::params![key, value],
    );
}

fn parse_meta(s: Option<String>) -> Option<chrono::DateTime<chrono::Utc>> {
    s.and_then(|v| chrono::DateTime::parse_from_rfc3339(&v).ok().map(|d| d.with_timezone(&chrono::Utc)))
}

fn run_scheduler_tick(app: &AppHandle) {
    let now = chrono::Utc::now();
    let (last_daily, last_weekly) = {
        let conn = match state_conn(app) {
            Ok(c) => c,
            Err(_) => return,
        };
        (
            parse_meta(app_meta_get(&conn, "scheduler_last_daily")),
            parse_meta(app_meta_get(&conn, "scheduler_last_weekly")),
        )
    };
    let jobs = scheduler::plan(now, last_daily, last_weekly);
    if jobs.is_empty() {
        return;
    }
    let _ = app.emit("scheduler", serde_json::json!({"jobs": format!("{:?}", jobs)}));
    let daily = jobs.contains(&scheduler::Job::DailySync);
    let weekly = jobs.contains(&scheduler::Job::WeeklyExtended);
    if daily || weekly {
        for source in ["garmin", "strava", "concept2"] {
            if source_configured(app, source) {
                let app2 = app.clone();
                let src = source.to_string();
                let _ = std::thread::spawn(move || {
                    let _ = run_sync(&app2, &src, weekly);
                })
                .join();
            }
        }
    }
    if jobs.contains(&scheduler::Job::DailyInsights) {
        if let Ok(conn) = state_conn(app) {
            let _ = sportpult_insights::InsightEngine::new(&conn).run(None, now);
        }
    }
    if jobs.contains(&scheduler::Job::WeeklyDigest) {
        if let Ok(conn) = state_conn(app) {
            use chrono::Datelike;
            let monday = now.date_naive() - chrono::Duration::days(now.weekday().num_days_from_monday() as i64 + 7);
            let week_start = monday.and_hms_opt(0, 0, 0).unwrap().and_utc();
            if let Ok(digest) = sportpult_digest::render_week(&conn, week_start) {
                use sportpult_digest::DigestSink;
                let dir = app.path().app_data_dir().map(|d| d.join("outbox")).ok();
                if let Some(dir) = dir {
                    let _ = sportpult_digest::FileSink::new(dir).send(&digest);
                }
            }
        }
    }
    if let Ok(conn) = state_conn(app) {
        if daily {
            app_meta_set(&conn, "scheduler_last_daily", &now.to_rfc3339());
        }
        if weekly {
            app_meta_set(&conn, "scheduler_last_weekly", &now.to_rfc3339());
        }
    }
}

/// Ist eine Quelle eingerichtet? Garmin ueber Passwort, Strava/Concept2
/// ueber ihr Refresh-Token (vorher galt "Garmin-Passwort gesetzt" fuer alle).
fn source_configured(app: &AppHandle, source: &str) -> bool {
    match source {
        "garmin" => secret_value(app, "garmin_password").is_ok(),
        other => secret_value(app, &format!("{}_refresh_token", other)).is_ok(),
    }
}

/// Zeitplaner-Lauf einer Quelle: derselbe Ablauf wie sync_run (Tokens
/// sichern, Vereinigung, Analyse, Push).
fn run_sync(app: &AppHandle, source: &str, extended: bool) -> Result<(), String> {
    let conn = state_conn(app)?;
    sync_pipeline(app, &conn, source, extended).map(|_| ())
}

/// Startet den Telegram-Bot (Long-Polling) im Hintergrund.
#[tauri::command]
fn telegram_start(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let mut slot = state.telegram_stop.lock().map_err(|e| e.to_string())?;
    if slot.is_some() {
        return Ok(false);
    }
    let token = secret_value(&app, "telegram_bot_token")?;
    let chat_id: i64 = secret_value(&app, "telegram_chat_id")?
        .parse()
        .map_err(|_| "telegram_chat_id ist keine Zahl".to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    *slot = Some(stop.clone());
    let db_path = app.state::<AppState>().db_path.clone();
    std::thread::spawn(move || {
        let conn = match db::open(std::path::Path::new(&db_path)) {
            Ok(c) => c,
            Err(_) => return,
        };
        let api = sportpult_digest::telegram::TelegramHttpClient::new(token);
        sportpult_digest::telegram::poll_loop(&api, &conn, chat_id, &stop, 0);
    });
    Ok(true)
}

/// Stoppt den Telegram-Bot.
#[tauri::command]
fn telegram_stop(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let mut slot = state.telegram_stop.lock().map_err(|e| e.to_string())?;
    if let Some(stop) = slot.take() {
        stop.store(true, Ordering::Relaxed);
        return Ok(true);
    }
    Ok(false)
}

/// Liste der Aktivitaets-Analysen (neueste aktive Version pro Aktivitaet,
/// neueste zuerst) fuer die UI (Issue #4 3.7).
#[tauri::command]
async fn activities_analyses_list(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
        let mut stmt = conn
            .prepare(
                "SELECT aa.id, aa.activity_id, aa.kind, aa.verdict, aa.basis, aa.suggestions, aa.created_at,
                        a.sport_type, a.start_time
                 FROM activity_analysis aa JOIN activity a ON a.id = aa.activity_id
                 WHERE aa.superseded_by IS NULL
                 ORDER BY aa.created_at DESC, aa.id DESC LIMIT 200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, i64>(0)?,
                    "activity_id": r.get::<_, i64>(1)?,
                    "kind": r.get::<_, String>(2)?,
                    "verdict": r.get::<_, String>(3)?,
                    "basis": r.get::<_, String>(4)?,
                    "suggestions": r.get::<_, Option<String>>(5)?,
                    "created_at": r.get::<_, String>(6)?,
                    "sport_type": r.get::<_, String>(7)?,
                    "start_time": r.get::<_, String>(8)?,
                }))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({"analyses": rows}))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Analyse einer Aktivitaet neu erzeugen (Issue #4 3.7). Die bisherige aktive
/// Version wird per superseded_by referenziert, nicht geloescht.
#[tauri::command]
async fn analysis_regenerate(app: AppHandle, activity_id: i64) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = state_conn(&app)?;
        let engine = sportpult_analysis::AnalysisEngine::new(&conn);
        let res = engine
            .analyze(activity_id, chrono::Utc::now())
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Aktivitaet {} nicht gefunden", activity_id))?;
        Ok(serde_json::json!({
            "activity_id": res.activity_id,
            "analysis_id": res.analysis_id,
            "kind": res.kind,
            "verdict": res.verdict,
            "basis": res.basis,
            "pushed": res.pushed,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Alle Ziele (Saisonziele und dauerhafte Richtungen) fuer die UI.
#[tauri::command]
fn goals_list(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    sportpult_analysis::ziele::list(&conn)
        .map(|v| serde_json::json!(v))
        .map_err(|e| e.to_string())
}

/// Ziel anlegen oder aendern. Persoenliche Ziele bleiben in der lokalen DB.
#[tauri::command]
fn goal_save(app: AppHandle, goal: sportpult_analysis::ZielEingabe) -> Result<i64, String> {
    let conn = state_conn(&app)?;
    sportpult_analysis::ziele::save(&conn, &goal).map_err(|e| e.to_string())
}

/// Ziel-Status setzen: active, reached oder abandoned.
#[tauri::command]
fn goal_set_status(app: AppHandle, id: i64, status: String) -> Result<bool, String> {
    let conn = state_conn(&app)?;
    sportpult_analysis::ziele::set_status(&conn, id, &status).map_err(|e| e.to_string())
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
                scheduler_stop: Mutex::new(None),
                telegram_stop: Mutex::new(None),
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
            chat_ask,
            activities_list,
            sync_states,
            reviews_list,
            review_resolve,
            scheduler_start,
            scheduler_stop,
            telegram_start,
            telegram_stop,
            activities_analyses_list,
            analysis_regenerate,
            goals_list,
            goal_save,
            goal_set_status
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start von Sportpult");
}
