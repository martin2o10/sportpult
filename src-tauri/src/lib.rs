//! Sportpult Desktop-App (Tauri 2). Eine gemeinsame SQLite-Verbindung lebt im
//! App-State (Mutex), Migrationen laufen einmal beim Start (setup). Schwere
//! Commands laufen per spawn_blocking, damit der UI-Thread nicht blockiert.
//! Secrets kommen aus dem lokalen SecretStore und werden nie geloggt.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use sportpult_core::{db, rusqlite, secrets};
use sportpult_core::secrets::Secret;
use sportpult_connectors::zugang;
use tauri::{AppHandle, Emitter, Manager};

mod ansichten;
mod benachrichtigung;
mod benutzer;
mod blaetter;
mod gesundheit;
mod mitreden;
mod scheduler;
mod automatik;
mod sicherung;
mod wetter;

/// Gemeinsamer App-State: eine Datenbankverbindung, serialisiert ueber Mutex.
struct AppState {
    conn: Mutex<rusqlite::Connection>,
    db_path: String,
    /// Wem dieses laufende Sportpult gehoert, und sein Datenordner.
    benutzer: u32,
    ordner: std::path::PathBuf,
    scheduler_stop: Mutex<Option<Arc<AtomicBool>>>,
    telegram_stop: Mutex<Option<Arc<AtomicBool>>>,
    /// Nur ein Abgleich zur Zeit. Er nutzt eine eigene Datenbankverbindung,
    /// damit die Oberflaeche waehrend langer Laeufe bedienbar bleibt.
    sync_lock: Mutex<()>,
    /// Laeuft gerade die Sicherung der Garmin-Originaldateien?
    originale_aktiv: AtomicBool,
    gesundheit_aktiv: AtomicBool,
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
    zugang::lesen(conn, key)?.ok_or_else(|| {
        let name = match key.split('_').next() {
            Some("telegram") => "Telegram",
            Some("strava") => "Strava",
            Some("anthropic") => "Die KI",
            Some("concept2") => "Concept2",
            _ => "Der Zugang",
        };
        format!("{name} ist noch nicht verbunden")
    })
}

/// Secret lesen, wenn noch KEIN Verbindungs-Guard gehalten wird.
fn secret_value(app: &AppHandle, key: &str) -> Result<String, String> {
    secret_in(&*state_conn(app)?, key)
}

/// Eigene Verbindung fuer lange Laeufe (WAL, Leser werden nicht blockiert).
fn eigene_verbindung(app: &AppHandle) -> Result<rusqlite::Connection, String> {
    db::open(std::path::Path::new(&app.state::<AppState>().db_path)).map_err(|e| e.to_string())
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
    "strava_client_id",
    "strava_client_secret",
    "strava_refresh_token",
    "strava_access_token",
    "strava_token_expires_at",
    "concept2_personal_token",
    "telegram_bot_token",
    "telegram_chat_id",
    "mistral_api_key",
    "anthropic_api_key",
];

/// Wie weit ein Abgleich zurueckreicht.
#[derive(Clone, Copy, PartialEq)]
enum Zeitraum {
    Tage30,
    /// Garmin: die letzten 10 Jahre, sonst die gesamte Historie. Die Liste
    /// kostet je 100 Aktivitaeten eine Anfrage, Details nur bei Aenderungen.
    Alles,
}

const GARMIN_JAHRE: u32 = 10;

/// Abgleich einer Quelle plus Vereinigung und Analyse. Von Hand immer ueber den
/// ganzen Zeitraum, damit auch Korrekturen an alten Aktivitaeten ankommen.
/// Fortschritt per Event "sync-progress".
#[tauri::command]
async fn sync_run(app: AppHandle, source: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app, &source, Zeitraum::Alles))
        .await
        .map_err(|e| e.to_string())?
}

/// Holt eine einzelne Aktivitaet sofort neu von Garmin. Liefert, ob sich dort
/// etwas geaendert hatte.
#[tauri::command]
async fn activity_reload(app: AppHandle, id: i64) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = eigene_verbindung(&app)?;
        // Start laut Garmin: nach einer Vereinigung kann der gespeicherte abweichen.
        let start: String = conn
            .query_row(
                "SELECT COALESCE(CASE WHEN json_valid(r.payload) THEN COALESCE(json_extract(r.payload, '$.startTimeGMT'), json_extract(r.payload, '$.summaryDTO.startTimeGMT')) END, a.start_time)
                 FROM activity a JOIN activity_source_link l ON l.activity_id = a.id AND l.source = 'garmin'
                 LEFT JOIN raw_payload r ON r.source = l.source AND r.external_id = l.external_id
                 WHERE a.id = ?1 ORDER BY l.neben LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .map_err(|_| "Diese Aktivität kommt nicht von Garmin.".to_string())?;
        let start = sportpult_sync::engine::parse_iso(&start).ok_or("Die Startzeit dieser Aktivität ist nicht lesbar.")?;
        let connector = build_connector(&app, &conn, "garmin")?;
        let jetzt = chrono::Utc::now();
        let r = sportpult_sync::SyncEngine::new(&conn).neu_laden(connector.as_ref(), start, jetzt);
        zugang::rotierte_sichern(&conn, connector.as_ref());
        let r = r.map_err(|e| e.to_string())?;
        if !r.failed.is_empty() {
            return Err("Garmin hat gerade nicht geantwortet. Bitte versuche es in ein paar Minuten noch einmal.".into());
        }
        if r.listed == 0 {
            return Err("Diese Aktivität gibt es in Garmin nicht mehr. In Sportpult bleibt sie erhalten.".into());
        }
        sportpult_sync::engine::wettkaempfe_uebernehmen(&conn).map_err(|e| e.to_string())?;
        let mut ids = sportpult_analysis::plausibel::pruefen(&conn).map_err(|e| e.to_string())?;
        ids.extend(&r.changed_ids);
        let ids = sportpult_analysis::plausibel::betroffen(&conn, &ids).map_err(|e| e.to_string())?;
        sportpult_analysis::AnalysisEngine::new(&conn).analyze_still(&ids, jetzt).map_err(|e| e.to_string())?;
        Ok(r.changed > 0)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Gemeinsamer Ablauf fuer manuellen Sync (sync_run) und Zeitplaner:
/// Sync, rotierte OAuth-Tokens sichern, Vereinigung,
/// Aktivitaets-Analyse der neuen Einheiten und Telegram-Push (Issue #4).
/// Der allererste Sync einer Quelle holt alles und bewertet still nur die
/// letzten 30 Tage: der Rest ist Altbestand (Laermschutz).
fn sync_pipeline(
    app: &AppHandle,
    conn: &rusqlite::Connection,
    src: &str,
    zeitraum: Zeitraum,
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
    let connector = build_connector(app, conn, src)?;
    let engine = sportpult_sync::SyncEngine::new(conn);
    let opts = sportpult_sync::SyncOptions::default();
    let zeitraum = if first_sync { Zeitraum::Alles } else { zeitraum };
    let sync_result = match zeitraum {
        Zeitraum::Tage30 => engine.sync_source(connector.as_ref(), &opts),
        Zeitraum::Alles => {
            let anfang = if src == "garmin" {
                opts.now - chrono::Months::new(12 * GARMIN_JAHRE)
            } else {
                chrono::DateTime::from_timestamp(946_684_800, 0).unwrap() // 2000-01-01
            };
            engine.resync_range(connector.as_ref(), anfang, opts.now, &opts)
        }
    };
    // Rotierte Tokens auch dann sichern, wenn der Lauf danach scheitert:
    // das alte Refresh-Token ist nach der Rotation ungueltig.
    zugang::rotierte_sichern(conn, connector.as_ref());
    let report = sync_result.map_err(|e| e.to_string())?;
    let _ = app.emit("sync-progress", serde_json::json!({"source": src, "phase": "merge"}));
    let merge = sportpult_sync::MergeEngine::new(conn).run().map_err(|e| e.to_string())?;
    // Analyse nach der Vereinigung, damit durch Merge geloeschte IDs
    // uebersprungen werden.
    let analyse = sportpult_analysis::AnalysisEngine::new(conn);
    // In der Quelle geaenderte Aktivitaeten neu bewerten, sofern es schon eine
    // Bewertung gab. Die alte Fassung bleibt verkettet.
    let rennen = sportpult_sync::engine::wettkaempfe_uebernehmen(conn).map_err(|e| e.to_string())?;
    let mut anders = report.changed_ids.clone();
    anders.extend(rennen.iter().filter(|id| !report.changed_ids.contains(id)));
    let fraglich = sportpult_analysis::plausibel::pruefen(conn).map_err(|e| e.to_string())?;
    let mut geaendert = ids_mit(conn, &anders, "SELECT 1 FROM activity_analysis WHERE activity_id = ?1")?;
    // Auch spaetere Einheiten wurden mit einem geaenderten Wert verglichen.
    if !first_sync {
        let quellen: Vec<i64> = report.changed_ids.iter().copied().chain(fraglich).collect();
        for id in sportpult_analysis::plausibel::betroffen(conn, &quellen).map_err(|e| e.to_string())? {
            if !geaendert.contains(&id) {
                geaendert.push(id);
            }
        }
    }
    analyse.analyze_still(&geaendert, opts.now).map_err(|e| e.to_string())?;
    // Nachtraeglich gefundene alte Aktivitaeten sind Altbestand wie beim ersten Lauf.
    let neu = ids_mit(
        conn,
        &report.new_ids,
        "SELECT 1 FROM activity WHERE id = ?1 AND start_time >= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-30 days')",
    )?;
    let (analysis_json, backlog) = if first_sync {
        let n = analyse.analyze_still(&neu, opts.now).map_err(|e| e.to_string())?;
        (serde_json::json!({"analyzed": n, "skipped": [], "pushed": 0, "overflow": 0}), report.new_ids.len() - n)
    } else {
        let analysis = analyse.analyze_new(&neu, opts.now).map_err(|e| e.to_string())?;
        let pushed = push_analyses(conn, &analysis);
        (
            serde_json::json!({
                "analyzed": analysis.results.len(),
                "skipped": analysis.skipped,
                "pushed": pushed,
                "overflow": analysis.overflow,
            }),
            report.new_ids.len() - neu.len(),
        )
    };
    Ok(serde_json::json!({
        "sync": {
            "source": report.source, "listed": report.listed, "new": report.new,
            "changed": report.changed, "unchanged": report.unchanged,
            "details_fetched": report.details_fetched, "upserted": report.upserted,
            "invalid": report.invalid, "failed": report.failed, "missing": report.missing,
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

/// Die IDs, fuer die `sql` (ein Parameter: die ID) eine Zeile liefert.
fn ids_mit(conn: &rusqlite::Connection, ids: &[i64], sql: &str) -> Result<Vec<i64>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for id in ids {
        if stmt.exists([id]).map_err(|e| e.to_string())? {
            out.push(*id);
        }
    }
    Ok(out)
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

fn garmin_connector(app: &AppHandle, conn: &rusqlite::Connection) -> Result<sportpult_connectors::garmin::GarminConnector, String> {
    let app = app.clone();
    Ok(sportpult_connectors::garmin::GarminConnector::new(
        Box::new(sportpult_connectors::http::UreqClient::new()),
        zugang::garmin_laden(conn)?,
    )
    .bei_erneuerung(move |t| {
        // Scheitert das, sichert rotierte_sichern sie am Ende des Laufs.
        if let Ok(conn) = eigene_verbindung(&app) {
            let _ = zugang::garmin_speichern(&conn, t.clone());
        }
    }))
}

/// Baut den Connector zur Quelle inkl. Credentials aus dem SecretStore.
fn build_connector(app: &AppHandle, conn: &rusqlite::Connection, source: &str) -> Result<Box<dyn sportpult_sync::Connector>, String> {
    use sportpult_connectors::concept2::Concept2Connector;
    use sportpult_connectors::http::UreqClient;
    use sportpult_connectors::strava::StravaConnector;
    match source {
        "garmin" => Ok(Box::new(garmin_connector(app, conn)?)),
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
        "concept2" => Ok(Box::new(Concept2Connector::mit_token(
            Box::new(UreqClient::new()),
            zugang::lesen(conn, "concept2_personal_token")?.ok_or("Concept2 ist noch nicht verbunden")?,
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

/// Aktivitaeten mit Suche und Filtern, dazu Anzahl und Summen aller Treffer.
#[tauri::command]
async fn activities_list(app: AppHandle, filter: sportpult_analysis::liste::Filter) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        sportpult_analysis::liste::suche(&eigene_verbindung(&app)?, &filter).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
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

/// Paare, die vielleicht dieselbe Einheit sind. Zuerst die, die bleibt.
#[tauri::command]
fn reviews_list(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.id, a.start_time, a.sport_type, a.source_sport, a.duration_s, a.distance_m, a.source_master,
                    b.start_time, b.sport_type, b.source_sport, b.duration_s, b.distance_m, b.source_master, a.ohne_uhrzeit, b.ohne_uhrzeit
             FROM merge_review r
             JOIN activity a ON a.id = r.activity_id
             JOIN activity_source_link l ON l.source = r.candidate_source AND l.external_id = r.candidate_external_id
             JOIN activity b ON b.id = l.activity_id
             WHERE r.status = 'pending' AND a.id <> b.id
             ORDER BY a.start_time DESC",
        )
        .map_err(|e| e.to_string())?;
    let einheit = |r: &rusqlite::Row, i: usize, ohne: usize| -> rusqlite::Result<serde_json::Value> {
        Ok(serde_json::json!({
            "start_time": r.get::<_, String>(i)?,
            "sport_name": sportpult_core::sportart::bezeichnung(
                &r.get::<_, String>(i + 1)?,
                r.get::<_, Option<String>>(i + 2)?.as_deref(),
            ),
            "duration_s": r.get::<_, f64>(i + 3)?,
            "distance_m": r.get::<_, Option<f64>>(i + 4)?,
            "source": r.get::<_, String>(i + 5)?,
            "ohne_uhrzeit": r.get::<_, bool>(ohne)?,
        }))
    };
    let rows: Vec<serde_json::Value> = stmt
        .query_map([], |r| {
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "bleibt": einheit(r, 1, 13)?, "geht": einheit(r, 7, 14)?}))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!(rows))
}

/// Antwort auf ein Paar: 'merged' legt zusammen, 'ignored' heisst zwei Einheiten.
#[tauri::command]
async fn review_resolve(app: AppHandle, id: i64, action: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = eigene_verbindung(&app)?;
        match action.as_str() {
            "merged" => sportpult_sync::merge::pruefung_zusammenlegen(&conn, id).map_err(|e| e.to_string()),
            "ignored" => conn
                .execute(
                    "UPDATE merge_review SET status = 'ignored', resolved_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?1 AND status = 'pending'",
                    [id],
                )
                .map(|n| n > 0)
                .map_err(|e| e.to_string()),
            _ => Err("action muss 'merged' oder 'ignored' sein".to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Fuehrt schon geladene Doppelte zusammen, z. B. nach einem Update mit
/// besseren Regeln. Braucht kein Netz.
fn doppelte_aufraeumen(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(conn) = eigene_verbindung(app) else { return };
    if let Ok(r) = sportpult_sync::MergeEngine::new(&conn).run() {
        if r.merged + r.reviews > 0 {
            let _ = app.emit("zusammengefuehrt", ());
        }
    }
}

/// Startet den Hintergrund-Scheduler (automatischer Pull als Default:
/// taeglich 30 Tage + Insights, woechentlich alles + Digest).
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
        doppelte_aufraeumen(&app2);
        ansichten::nach_update(&app2);
        ansichten::dateien_auswerten(&app2);
        while !stop.load(Ordering::Relaxed) {
            run_scheduler_tick(&app2);
            automatik::pruefen(&app2);
            gesundheit::starten(&app2);
            originale_starten(&app2);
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
    // Eine Quelle, deren erster Abgleich nie zu Ende kam, z. B. weil jemand den
    // Benutzer gewechselt hat, ist sofort wieder dran und nicht erst morgen.
    let nie_geladen = |source: &str| {
        source_configured(app, source)
            && state_conn(app).is_ok_and(|c| {
                !c.prepare("SELECT 1 FROM sync_state WHERE source = ?1 AND last_success_at IS NOT NULL")
                    .and_then(|mut s| s.exists([source]))
                    .unwrap_or(true)
            })
    };
    let quellen: Vec<&str> = ["garmin", "strava", "concept2"].into_iter().filter(|s| nie_geladen(s)).collect();
    if jobs.is_empty() && quellen.is_empty() {
        return;
    }
    let _ = app.emit("scheduler", serde_json::json!({"jobs": format!("{:?}", jobs)}));
    let daily = jobs.contains(&scheduler::Job::DailySync);
    let weekly = jobs.contains(&scheduler::Job::WeeklyExtended);
    let mut fehler = false;
    if daily || weekly || !quellen.is_empty() {
        for source in ["garmin", "strava", "concept2"] {
            if quellen.contains(&source) || ((daily || weekly) && source_configured(app, source)) {
                let app2 = app.clone();
                let src = source.to_string();
                let ok = std::thread::spawn(move || {
                    let zeitraum = if weekly { Zeitraum::Alles } else { Zeitraum::Tage30 };
                    run_sync(&app2, &src, zeitraum).is_ok()
                })
                .join();
                fehler |= !matches!(ok, Ok(true));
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
                let dir = daten_ordner(app).map(|d| d.join("outbox")).ok();
                if let Some(dir) = dir {
                    let _ = sportpult_digest::FileSink::new(dir).send(&digest);
                }
            }
        }
    }
    // Nach einem Fehler (z. B. kein Internet) beim naechsten Tick noch einmal.
    if fehler {
        return;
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

/// Schluessel, an dem man erkennt, dass eine Quelle verbunden ist.
fn verbindungs_schluessel(source: &str) -> &'static str {
    match source {
        "garmin" => "garmin_access_token",
        "concept2" => "concept2_personal_token",
        "claude" => "anthropic_api_key",
        _ => "strava_refresh_token",
    }
}

/// Ein nicht lesbarer Zugang zaehlt als eingerichtet: der Abgleich meldet dann
/// den Fehler, statt die Quelle still zu ueberspringen.
fn source_configured(app: &AppHandle, source: &str) -> bool {
    let Ok(conn) = state_conn(app) else { return false };
    !matches!(zugang::lesen(&conn, verbindungs_schluessel(source)), Ok(None))
}

/// Ein Abgleich, von Hand oder vom Zeitplaner: Tokens sichern, Vereinigung,
/// Analyse, Push.
fn run_sync(app: &AppHandle, source: &str, zeitraum: Zeitraum) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let _ = app.emit("sync-progress", serde_json::json!({"source": source, "phase": "start"}));
    // Auch nach einem Absturz muss "done" kommen, sonst bleibt der Knopf
    // "Abgleichen" gesperrt.
    let ergebnis = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eigene_verbindung(app).and_then(|conn| sync_pipeline(app, &conn, source, zeitraum))
    }))
    .unwrap_or_else(|_| Err("Der Abgleich wurde unerwartet abgebrochen. Bitte noch einmal versuchen.".into()));
    let _ = app.emit(
        "sync-progress",
        serde_json::json!({"source": source, "phase": "done", "error": ergebnis.as_ref().err()}),
    );
    if source == "garmin" && ergebnis.is_ok() {
        gesundheit::starten(app);
        originale_starten(app);
    }
    ergebnis
}

/// Datenordner des laufenden Benutzers.
fn daten_ordner(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app.state::<AppState>().ordner.clone())
}

/// Gemeinsamer Ordner der App. Hier steht nur, welche Benutzer es gibt.
fn basis_ordner(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

#[tauri::command]
fn users_list(app: AppHandle) -> Result<serde_json::Value, String> {
    let l = benutzer::Liste::laden(&basis_ordner(&app)?);
    Ok(serde_json::json!({"active": app.state::<AppState>().benutzer, "users": l.benutzer}))
}

/// Legt einen Benutzer an und liefert seine Nummer. `own_name` ist noetig,
/// solange der erste Benutzer keinen Namen hat.
#[tauri::command]
fn user_add(app: AppHandle, name: String, own_name: Option<String>) -> Result<u32, String> {
    benutzer::anlegen(&basis_ordner(&app)?, &name, own_name.as_deref())
}

#[tauri::command]
fn user_rename(app: AppHandle, id: u32, name: String) -> Result<(), String> {
    benutzer::umbenennen(&basis_ordner(&app)?, id, &name)
}

/// Startet Sportpult fuer einen anderen Benutzer neu.
#[tauri::command]
fn user_switch(app: AppHandle, id: u32) -> Result<(), String> {
    benutzer::waehlen(&basis_ordner(&app)?, id)?;
    benachrichtigung::neustart_vorbereiten(&app);
    app.restart()
}

/// Loescht einen anderen Benutzer mit allen Daten und Zugaengen.
#[tauri::command]
async fn user_delete(app: AppHandle, id: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        benutzer::loeschen(&basis_ordner(&app)?, id, app.state::<AppState>().benutzer, || {
            let keys = [ALLOWED_SECRET_KEYS, GARMIN_KEYS].concat();
            secrets::zugaenge_loeschen(&id.to_string(), &keys).map_err(|e| format!("Die Zugänge ließen sich nicht löschen: {e}"))
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Sichert fehlende Garmin-Originaldateien im Hintergrund, neueste zuerst.
/// Laeuft in kleinen Paketen und gibt dazwischen den Abgleich frei. Nach einem
/// Abbruch (Netz, Ratenlimit, App beendet) geht es beim naechsten Start weiter.
fn originale_starten(app: &AppHandle) {
    if !source_configured(app, "garmin") || app.state::<AppState>().originale_aktiv.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let fehler = loop {
            match originale_paket(&app, 10) {
                Ok(0) => break None,
                Ok(_) => {
                    let _ = app.emit("originale", serde_json::json!({"phase": "laeuft"}));
                    ansichten::dateien_auswerten(&app);
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                Err(e) => break Some(e),
            }
        };
        ansichten::dateien_auswerten(&app);
        // Der Grund bleibt gespeichert, damit ihn die Oberflaeche auch spaeter zeigt.
        if let Ok(conn) = eigene_verbindung(&app) {
            app_meta_set(&conn, ORIGINALE_FEHLER, fehler.as_deref().unwrap_or(""));
        }
        app.state::<AppState>().originale_aktiv.store(false, Ordering::SeqCst);
        let _ = app.emit("originale", serde_json::json!({"phase": "fertig"}));
    });
}

const ORIGINALE_FEHLER: &str = "originale_fehler";

/// Holt bis zu `n` Originaldateien. Liefert, wie viele bearbeitet wurden.
fn originale_paket(app: &AppHandle, n: usize) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let conn = eigene_verbindung(app)?;
    let garmin = garmin_connector(app, &conn)?;
    let basis = daten_ordner(app)?.join(sicherung::ORIGINALE);
    let pause = std::time::Duration::from_millis(700);
    let ergebnis = sportpult_connectors::originale::paket(&conn, &garmin, &basis, n, pause);
    zugang::rotierte_sichern(&conn, &garmin);
    ergebnis
}

/// Stand der Originaldateien fuer die Oberflaeche.
#[tauri::command]
fn originals_status(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let (gesamt, erledigt, dateien, bytes, abgelehnt): (i64, i64, i64, i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COUNT(o.external_id), COUNT(o.path), COALESCE(SUM(o.byte_size), 0),
                    (SELECT COUNT(*) FROM original_fehler WHERE source = 'garmin')
             FROM activity_source_link l
             LEFT JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id
             WHERE l.source = 'garmin'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "refused": abgelehnt,
        "error": app_meta_get(&conn, ORIGINALE_FEHLER).filter(|e| !e.is_empty()),
        "total": gesamt, "done": erledigt, "files": dateien, "bytes": bytes,
        "running": app.state::<AppState>().originale_aktiv.load(Ordering::SeqCst),
        "folder": daten_ordner(&app)?.display().to_string(),
    }))
}

/// Wie nah die eigene Rechnung an Garmins Werten liegt. Liest nur.
#[tauri::command]
async fn garmin_compare(app: AppHandle) -> Result<sportpult_analysis::abgleich::Abgleich, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (conn, basis) = (eigene_verbindung(&app)?, daten_ordner(&app)?.join(sicherung::ORIGINALE));
        sportpult_analysis::abgleich::berechnen(&conn, chrono::Utc::now(), |pfad| sportpult_verlauf::aus_zip(&std::fs::read(basis.join(pfad)).ok()?).ok()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_data_folder(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = daten_ordner(&app)?.display().to_string();
    app.opener().open_path(dir, None::<&str>).map_err(|e| e.to_string())
}

/// Sichert alles in eine Datei an einem selbst gewaehlten Ort. Liefert Pfad und
/// Groesse oder null, wenn der Nutzer abbricht.
#[tauri::command]
async fn backup_create(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let wer = benutzer::Liste::laden(&basis_ordner(&app)?).name(app.state::<AppState>().benutzer).to_string();
        let name = sicherung::dateiname(&wer, chrono::Local::now().date_naive());
        let Some(ziel) = app
            .dialog()
            .file()
            .set_title("Sicherung speichern")
            .set_file_name(name)
            .add_filter("ZIP-Datei", &["zip"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let ziel = ziel.into_path().map_err(|e| e.to_string())?;
        // Waehrend der Sicherung kein Abgleich, damit Datenbank und Dateien passen.
        let state = app.state::<AppState>();
        let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = eigene_verbindung(&app)?;
        let bytes = sicherung::schreiben(&conn, &daten_ordner(&app)?, &ziel, &sicherung::Arten::default())?;
        app_meta_set(&conn, "last_backup", &chrono::Utc::now().to_rfc3339());
        Ok(Some(serde_json::json!({"path": ziel.display().to_string(), "bytes": bytes})))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Laesst eine Sicherung waehlen, packt sie aus und prueft sie. Ersetzt noch nichts.
#[tauri::command]
async fn backup_choose(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(pfad) = app.dialog().file().set_title("Sicherung auswählen").add_filter("Sicherung", &["zip"]).blocking_pick_file() else {
            return Ok(None);
        };
        sicherung::auspacken(&daten_ordner(&app)?, &pfad.into_path().map_err(|e| e.to_string())?).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Startet neu und setzt dabei die gewaehlte Sicherung ein.
#[tauri::command]
fn backup_restore(app: AppHandle) -> Result<(), String> {
    sicherung::freigeben(&daten_ordner(&app)?)?;
    benachrichtigung::neustart_vorbereiten(&app);
    app.restart()
}

#[tauri::command]
fn backup_last(app: AppHandle) -> Result<Option<String>, String> {
    Ok(app_meta_get(&*state_conn(&app)?, "last_backup"))
}

/// Persoenliche Bestleistungen aus dem aktuellen Datenstand.
#[tauri::command]
fn records_list(app: AppHandle) -> Result<Vec<sportpult_analysis::bestleistungen::Bestleistung>, String> {
    sportpult_analysis::bestleistungen::berechnen(&*state_conn(&app)?, chrono::Utc::now()).map_err(|e| e.to_string())
}

/// Tageswerte fuer ein teilbares Bild, beide Tage eingeschlossen.
#[tauri::command]
fn share_period(app: AppHandle, from: chrono::NaiveDate, to: chrono::NaiveDate) -> Result<Vec<sportpult_analysis::teilen::Tageswert>, String> {
    sportpult_analysis::teilen::zeitraum(&*state_conn(&app)?, from, to).map_err(|e| e.to_string())
}

/// Zusatzwerte einer Einheit: Zeit ohne Pausen, Schlagfrequenz, Haeufigkeit, Kraftsaetze.
#[tauri::command]
fn share_activity(app: AppHandle, id: i64) -> Result<Option<sportpult_analysis::teilen::Einheit>, String> {
    sportpult_analysis::teilen::einheit(&*state_conn(&app)?, id).map_err(|e| e.to_string())
}

/// Speichert ein in der Oberflaeche gezeichnetes PNG an einem selbst gewaehlten
/// Ort. Liefert den Pfad oder null, wenn der Nutzer abbricht.
#[tauri::command]
async fn image_save(app: AppHandle, name: String, png_base64: String) -> Result<Option<String>, String> {
    use base64::Engine;
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let bild = base64::engine::general_purpose::STANDARD.decode(png_base64).map_err(|e| e.to_string())?;
        if !bild.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Das Bild ist keine PNG-Datei".into());
        }
        let Some(ziel) = app
            .dialog()
            .file()
            .set_title("Bild speichern")
            .set_file_name(name)
            .add_filter("PNG-Bild", &["png"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let ziel = ziel.into_path().map_err(|e| e.to_string())?;
        std::fs::write(&ziel, bild).map_err(|e| e.to_string())?;
        Ok(Some(ziel.display().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Entfernt eine Aktivitaet, die es in der Quelle nicht mehr gibt.
#[tauri::command]
async fn activity_remove(app: AppHandle, id: i64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
        let conn = eigene_verbindung(&app)?;
        let basis = daten_ordner(&app)?.join(sicherung::ORIGINALE);
        for datei in sportpult_sync::engine::entfernen(&conn, id).map_err(|e| e.to_string())? {
            let _ = std::fs::remove_file(basis.join(datei));
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

const GARMIN_KEYS: &[&str] = &["garmin_access_token", "garmin_refresh_token", "garmin_token_expires_at", "garmin_client_id"];

const GARMIN_FENSTER: &str = "garmin-login";

/// Oeffnet Garmins eigene Anmeldeseite in einem Fenster. Die App sieht weder
/// E-Mail noch Passwort, nur das Ticket der Weiterleitung danach. Ergebnis per
/// Event "garmin-connected" mit {ok, error}.
#[tauri::command]
async fn garmin_connect(app: AppHandle) -> Result<(), String> {
    use sportpult_connectors::garmin;
    if let Some(w) = app.get_webview_window(GARMIN_FENSTER) {
        return w.set_focus().map_err(|e| e.to_string());
    }
    let url: tauri::Url = garmin::login_url().parse().map_err(|_| "Adresse ungueltig".to_string())?;
    let app2 = app.clone();
    let erledigt = AtomicBool::new(false);
    let mut fenster = tauri::WebviewWindowBuilder::new(&app, GARMIN_FENSTER, tauri::WebviewUrl::External(url));
    if app.state::<AppState>().benutzer != benutzer::ERSTER {
        // Eigene Cookies je Benutzer, sonst meldet Garmin still das Konto an,
        // das zuletzt benutzt wurde. macOS kennt keinen eigenen Ordner dafuer.
        fenster = fenster.data_directory(daten_ordner(&app)?.join("garmin-anmeldung")).incognito(cfg!(target_os = "macos"));
    }
    fenster
        .title("Bei Garmin anmelden")
        .inner_size(560.0, 780.0)
        .on_navigation(move |url| {
            let Some(ticket) = garmin::ticket_aus_url(url.as_str()) else { return true };
            // Ein Ticket gilt nur einmal: nicht laden, sondern selbst einloesen.
            if !erledigt.swap(true, Ordering::Relaxed) {
                let app = app2.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let r = garmin_abschliessen(&app, &ticket);
                    if let Some(w) = app.get_webview_window(GARMIN_FENSTER) {
                        let _ = w.close();
                    }
                    let _ = app.emit(
                        "garmin-connected",
                        serde_json::json!({"ok": r.is_ok(), "error": r.err()}),
                    );
                });
            }
            false
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn garmin_abschliessen(app: &AppHandle, ticket: &str) -> Result<(), String> {
    let http = sportpult_connectors::http::UreqClient::new();
    let t = sportpult_connectors::garmin::ticket_einloesen(&http, ticket).map_err(|e| e.to_string())?;
    let conn = state_conn(app)?;
    zugang::garmin_speichern(&conn, t)?;
    sportpult_plan::profil::ohne_uhr_setzen(&conn, false).map_err(|e| e.to_string())
}

/// Prueft den persoenlichen Concept2-Token und speichert ihn nur, wenn er gilt.
#[tauri::command]
async fn concept2_connect(app: AppHandle, token: String) -> Result<(), String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("Bitte den Token einfügen".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        sportpult_connectors::concept2::Concept2Connector::mit_token(
            Box::new(sportpult_connectors::http::UreqClient::new()),
            token.clone(),
        )
        .pruefen()
        .map_err(|e| e.to_string())?;
        let conn = state_conn(&app)?;
        let store = secrets::default_store(&conn);
        store.set("concept2_personal_token", &Secret::new(token)).map_err(|e| e.to_string())?;
        sportpult_plan::profil::ohne_uhr_setzen(&conn, false).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Zugang loeschen. Bereits geholte Trainingsdaten bleiben erhalten.
#[tauri::command]
async fn disconnect(app: AppHandle, source: String) -> Result<(), String> {
    let keys: &[&str] = match source.as_str() {
        "garmin" => GARMIN_KEYS,
        "concept2" => &["concept2_personal_token"],
        "claude" => &["anthropic_api_key"],
        _ => return Err("unbekannte Verbindung".into()),
    };
    let conn = state_conn(&app)?;
    let store = secrets::default_store(&conn);
    for k in keys {
        store.delete(k).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Stand der Verbindungen fuer die Oberflaeche, ohne Secrets.
#[tauri::command]
async fn connections(app: AppHandle) -> Result<serde_json::Value, String> {
    let conn = state_conn(&app)?;
    let mut out = serde_json::Map::new();
    for source in ["garmin", "concept2", "claude"] {
        let verbunden = zugang::lesen(&conn, verbindungs_schluessel(source))?.is_some()
            && (source != "garmin" || zugang::lesen(&conn, "garmin_client_id")?.is_some());
        let (erfolg, fehler, anzahl) = conn
            .query_row(
                "SELECT (SELECT last_success_at FROM sync_state WHERE source = ?1),
                        (SELECT CASE WHEN last_success_at IS NULL OR last_error_at > last_success_at THEN last_error END
                         FROM sync_state WHERE source = ?1),
                        (SELECT COUNT(*) FROM activity_source_link WHERE source = ?1)",
                [source],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)),
            )
            .map_err(|e| e.to_string())?;
        out.insert(
            source.into(),
            serde_json::json!({"connected": verbunden, "last_success_at": erfolg, "last_error": fehler, "activities": anzahl}),
        );
    }
    Ok(out.into())
}

/// Oeffnet eine der fest hinterlegten Seiten im Standardbrowser.
#[tauri::command]
fn open_link(app: AppHandle, ziel: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = match ziel.as_str() {
        "concept2" => "https://log.concept2.com/profile",
        "claude-keys" => "https://platform.claude.com/settings/keys",
        "claude" => "https://claude.ai/new",
        "versionen" => "https://github.com/martin2o10/sportpult/releases",
        "quelltext" => "https://github.com/martin2o10/sportpult",
        "lizenz" => "https://github.com/martin2o10/sportpult/blob/main/LICENSE",
        "bausteine" => {
            // Liegt nur dem Installer bei, siehe installer.conf.json.
            let datei = app.path().resource_dir().map_err(|e| e.to_string())?.join("DRITTLIZENZEN.txt");
            if !datei.is_file() {
                return Err("Die Liste der Bausteine gehört zum Installer. In dieser selbst gebauten Version fehlt sie".into());
            }
            return app.opener().open_path(datei.to_string_lossy(), None::<&str>).map_err(|_| format!("Die Datei ließ sich nicht öffnen. Du findest sie hier: {}", datei.display()));
        }
        _ => return Err("unbekanntes Ziel".into()),
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| format!("Der Browser ließ sich nicht öffnen. Öffne diese Adresse bitte selbst: {url}"))
}

#[tauri::command]
fn profile_get(app: AppHandle) -> Result<sportpult_plan::Trainingsprofil, String> {
    sportpult_plan::profil::laden(&*state_conn(&app)?).map_err(|e| e.to_string())
}

/// Maximalpuls laut Garmin und hoechster glaubhafter Wert der Aufzeichnungen,
/// fuer den Hinweis neben dem Eingabefeld.
#[tauri::command]
fn max_pulse_hint(app: AppHandle) -> Result<serde_json::Value, String> {
    use sportpult_analysis::zonen;
    let conn = state_conn(&app)?;
    let gemessen = zonen::geschaetzt(&conn, chrono::Utc::now()).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({"garmin": zonen::garmin_hfmax(&conn), "gemessen": gemessen}))
}

#[tauri::command]
fn profile_save(app: AppHandle, profile: sportpult_plan::Trainingsprofil) -> Result<(), String> {
    sportpult_plan::profil::speichern(&*state_conn(&app)?, &profile).map_err(|e| e.to_string())
}

/// Umfang der letzten Wochen je Sportart.
#[tauri::command]
fn weeks_overview(app: AppHandle, weeks: i64) -> Result<Vec<sportpult_plan::wochen::Woche>, String> {
    let heute = chrono::Local::now().date_naive();
    sportpult_plan::wochen::uebersicht(&*state_conn(&app)?, heute, weeks.clamp(1, 104), false)
        .map_err(|e| e.to_string())
}

/// Alles zum Plan: geltende Fassung, Feedback, offener Schritt, Hinweise.
#[tauri::command]
fn plan_state(app: AppHandle) -> Result<serde_json::Value, String> {
    sportpult_plan::ablauf::stand(&*state_conn(&app)?, heute()).map_err(|e| e.to_string())
}

fn heute() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Feedback merken, auf Wunsch nur fuer eine Woche ("diese" oder "naechste").
#[tauri::command]
fn feedback_add(app: AppHandle, text: String, week: Option<String>) -> Result<i64, String> {
    let woche = match week.as_deref() {
        None => None,
        Some("diese") => Some(heute()),
        Some("naechste") => Some(heute() + chrono::Duration::weeks(1)),
        Some(_) => return Err("unbekannte Woche".into()),
    };
    sportpult_plan::feedback::speichern(&*state_conn(&app)?, &text, woche).map_err(|e| e.to_string())
}

#[tauri::command]
fn feedback_remove(app: AppHandle, id: i64) -> Result<(), String> {
    sportpult_plan::feedback::entfernen(&*state_conn(&app)?, id).map_err(|e| e.to_string())
}

/// Auftrag zum Kopieren nach claude.ai (ohne API-Key nutzbar). Er bleibt offen,
/// bis die Antwort eingefuegt oder der Auftrag verworfen ist.
#[tauri::command]
fn plan_prompt(app: AppHandle, kind: sportpult_plan::feedback::Art) -> Result<String, String> {
    sportpult_plan::ablauf::beginnen(&*state_conn(&app)?, heute(), kind)
        .map(|a| a.zum_kopieren())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn plan_request_cancel(app: AppHandle) -> Result<(), String> {
    sportpult_plan::feedback::offen_merken(&*state_conn(&app)?, None).map_err(|e| e.to_string())
}

type Ergebnis = sportpult_plan::ablauf::Ergebnis;

/// Prueft die eingefuegte Antwort und legt sie als Vorschlag hin.
#[tauri::command]
fn plan_answer(app: AppHandle, content: String, partial: bool) -> Result<Ergebnis, String> {
    sportpult_plan::ablauf::vorschlagen(&*state_conn(&app)?, &content, "eingefuegt", partial, heute()).map_err(|e| e.to_string())
}

/// Ein fertiger Plan von anderswo.
#[tauri::command]
fn plan_own(app: AppHandle, content: String) -> Result<Ergebnis, String> {
    sportpult_plan::ablauf::eigener(&*state_conn(&app)?, &content, heute()).map_err(|e| e.to_string())
}

/// Macht eine fruehere Fassung wieder zur geltenden.
#[tauri::command]
fn plan_reuse(app: AppHandle, id: i64) -> Result<Ergebnis, String> {
    sportpult_plan::ablauf::wiederverwenden(&*state_conn(&app)?, id, heute()).map_err(|e| e.to_string())
}

/// Erstellt den Plan direkt mit Claude oder passt ihn an das Feedback an.
/// Liefert zusaetzlich die Antwort, falls sie nicht ganz lesbar war.
#[tauri::command]
async fn plan_generate(app: AppHandle, kind: sportpult_plan::feedback::Art) -> Result<(Ergebnis, Option<String>), String> {
    // Verbindung vor dem Warten auf Claude wieder freigeben.
    let (key, auftrag) = {
        let conn = state_conn(&app)?;
        let key = secret_in(&conn, "anthropic_api_key").map_err(|_| "Kein API-Key für die KI hinterlegt".to_string())?;
        (key, sportpult_plan::ablauf::beginnen(&conn, heute(), kind).map_err(|e| e.to_string())?)
    };
    let client = anthropic::Client::new(key).map_err(|e| e.to_string())?;
    let plan = sportpult_plan::claude::plan_erstellen(&client, &auftrag).await;
    let conn = state_conn(&app)?;
    let plan = match plan {
        Ok(p) => p,
        Err(e) => {
            // Ohne Antwort gibt es nichts, worauf die Seite warten koennte.
            let _ = sportpult_plan::feedback::offen_merken(&conn, None);
            return Err(e.to_string());
        }
    };
    let r = sportpult_plan::ablauf::vorschlagen(&conn, &plan, "claude", false, heute()).map_err(|e| e.to_string())?;
    let text = (!r.vorschlag).then_some(plan);
    Ok((r, text))
}

/// Legt den aktuellen Plan als Textdatei im Download-Ordner ab.
#[tauri::command]
fn plan_export(app: AppHandle) -> Result<String, String> {
    let plan = sportpult_plan::fassungen::aktuelle(&*state_conn(&app)?)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Noch kein Plan vorhanden".to_string())?;
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let datei = dir.join(format!("Trainingsplan-Fassung-{}.txt", plan.id));
    // BOM und CRLF, damit auch aeltere Windows-Programme Umlaute richtig zeigen.
    std::fs::write(&datei, format!("\u{feff}{}\r\n", plan.als_text().replace("**", "").replace('\n', "\r\n")))
        .map_err(|e| e.to_string())?;
    Ok(datei.display().to_string())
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

#[tauri::command]
fn goal_delete(app: AppHandle, id: i64) -> Result<(), String> {
    sportpult_analysis::ziele::loeschen(&*state_conn(&app)?, id).map_err(|e| e.to_string())
}

pub fn run() {
    let bau = tauri::Builder::default();
    // Ein zweiter Start holt das vorhandene Fenster nach vorn. Muss zuerst kommen.
    #[cfg(windows)]
    let bau = bau.plugin(tauri_plugin_single_instance::init(|app, _, _| benachrichtigung::fenster_zeigen(app)));
    bau.plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![benachrichtigung::IM_HINTERGRUND])))
        .on_window_event(benachrichtigung::fenster_ereignis)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let basis = app.path().app_data_dir()?;
            benutzer::aufraeumen(&basis);
            let wer = benutzer::Liste::laden(&basis).aktiv;
            secrets::benutzer_festlegen(benutzer::kennung(wer).as_deref());
            let dir = benutzer::ordner(&basis, wer);
            let path = db::default_db_path(&dir);
            // Scheitert das Einsetzen, bleibt der bisherige Stand.
            if let Err(e) = sicherung::einsetzen(&dir) {
                eprintln!("Sicherung nicht eingespielt: {e}");
            }
            // Jede Migration laeuft ganz oder gar nicht; die Kopie ist ein zweites Netz.
            if let Err(e) = db::vor_update_sichern(&path) {
                eprintln!("Keine Kopie vor dem Update: {e}");
            }
            let conn = db::open(&path).map_err(|e| e.to_string())?;
            app.manage(AppState {
                conn: Mutex::new(conn),
                db_path: path.display().to_string(),
                benutzer: wer,
                ordner: dir,
                scheduler_stop: Mutex::new(None),
                telegram_stop: Mutex::new(None),
                sync_lock: Mutex::new(()),
                originale_aktiv: AtomicBool::new(false),
                gesundheit_aktiv: AtomicBool::new(false),
            });
            benachrichtigung::einrichten(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            db_init,
            users_list,
            user_add,
            user_rename,
            user_switch,
            user_delete,
            secret_set,
            secret_is_set,
            sync_run,
            garmin_connect,
            concept2_connect,
            disconnect,
            connections,
            open_link,
            profile_get,
            max_pulse_hint,
            profile_save,
            weeks_overview,
            plan_state,
            feedback_add,
            feedback_remove,
            plan_prompt,
            plan_request_cancel,
            plan_answer,
            plan_own,
            plan_reuse,
            plan_generate,
            plan_export,
            originals_status,
            garmin_compare,
            open_data_folder,
            backup_create,
            backup_last,
            backup_choose,
            backup_restore,
            activity_reload,
            ansichten::doubts_list,
            ansichten::doubt_answer,
            automatik::backup_auto_get,
            automatik::backup_auto_folder,
            automatik::backup_auto_set,
            automatik::backup_auto_now,
            records_list,
            share_period,
            share_activity,
            image_save,
            activity_remove,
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
            goal_set_status,
            gesundheit::health_overview,
            gesundheit::health_today,
            gesundheit::health_plan_set,
            goal_delete,
            mitreden::undo_mark,
            mitreden::undo,
            mitreden::exercise_options,
            mitreden::exercise_change,
            mitreden::exercise_dislike,
            mitreden::exercise_allow,
            mitreden::exercise_wishes,
            mitreden::exercise_wish_remove,
            mitreden::exercises_list,
            mitreden::exercise_week,
            mitreden::exercise_focus,
            mitreden::exercise_plan,
            mitreden::exercise_video,
            mitreden::proposal_change,
            mitreden::proposal_accept,
            mitreden::proposal_discard,
            mitreden::pause_done,
            mitreden::holiday_set,
            mitreden::now_options,
            mitreden::now_take,
            mitreden::weak_list,
            mitreden::weak_save,
            mitreden::weak_delete,
            mitreden::weak_end,
            mitreden::weak_question,
            mitreden::weak_answer,
            mitreden::weak_plan_set,
            wetter::weather_get,
            wetter::weather_search,
            wetter::weather_set,
            benachrichtigung::notify_get,
            benachrichtigung::notify_set,
            benachrichtigung::notify_autostart,
            benachrichtigung::notify_test,
            blaetter::plan_pdf,
            blaetter::sheet_prompt,
            blaetter::sheet_read,
            blaetter::sheet_photo,
            blaetter::sheet_save,
            blaetter::sheet_undo,
            blaetter::years_overview,
            ansichten::activity_detail,
            ansichten::activity_own_save,
            ansichten::activity_manual_get,
            ansichten::activity_manual_save,
            ansichten::activity_manual_delete,
            ansichten::watchless_get,
            ansichten::watchless_set,
            ansichten::analysis_overview,
            ansichten::goal_route,
            ansichten::goal_route_choose,
            ansichten::goal_route_remove,
            ansichten::calendar_range,
            ansichten::calendar_save,
            ansichten::calendar_delete,
            ansichten::calendar_move,
            ansichten::calendar_skip,
            ansichten::calendar_match,
            ansichten::app_info,
            ansichten::update_check,
            ansichten::update_install
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start von Sportpult");
}
