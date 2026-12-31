//! Bereich "Gesundheit": Abruf im Hintergrund und Ansichten.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{json, Value};
use sportpult_analysis::gesundheit;
use sportpult_connectors::{gesundheit as abruf, zugang};
use tauri::{AppHandle, Emitter, Manager};

use crate::{app_meta_get, app_meta_set, daten_ordner, eigene_verbindung, garmin_connector, sicherung, source_configured, state_conn, AppState};

const FEHLER: &str = "gesundheit_fehler";

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Holt fehlende Werte in kleinen Paketen, neueste zuerst. Nach einem Abbruch
/// (Netz, Ratenlimit, App beendet) geht es spaeter an derselben Stelle weiter.
pub fn starten(app: &AppHandle) {
    if !source_configured(app, "garmin") || app.state::<AppState>().gesundheit_aktiv.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut geholt = false;
        let fehler = loop {
            match paket(&app) {
                Ok(0) => break None,
                Ok(_) => {
                    geholt = true;
                    let _ = app.emit("gesundheit", json!({"phase": "laeuft"}));
                    std::thread::sleep(Duration::from_secs(1));
                }
                Err(e) => break Some(e),
            }
        };
        if let Ok(conn) = eigene_verbindung(&app) {
            app_meta_set(&conn, FEHLER, fehler.as_deref().unwrap_or(""));
        }
        app.state::<AppState>().gesundheit_aktiv.store(false, Ordering::SeqCst);
        if geholt || fehler.is_some() {
            let _ = app.emit("gesundheit", json!({"phase": "fertig"}));
        }
    });
}

fn paket(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let conn = eigene_verbindung(app)?;
    let garmin = garmin_connector(app, &conn)?;
    let basis = daten_ordner(app)?.join(sicherung::ORIGINALE);
    let ergebnis = abruf::paket(&conn, &garmin, &basis, chrono::Local::now().date_naive(), chrono::Utc::now(), 10, Duration::from_millis(1200));
    zugang::rotierte_sichern(&conn, &garmin);
    ergebnis
}

/// Die ganze Seite. `days`: Zeitraum der Verlaeufe, leer fuer alles.
#[tauri::command]
pub async fn health_overview(app: AppHandle, days: Option<i64>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = eigene_verbindung(&app)?;
        let jetzt = chrono::Utc::now();
        let mut v = gesundheit::ansicht(&conn, jetzt, days.map(|d| d.clamp(7, 3660))).map_err(e2s)?;
        let verbunden = source_configured(&app, "garmin");
        let (geholt, gesamt) = abruf::stand(&conn, chrono::Local::now().date_naive(), jetzt).map_err(e2s)?;
        v["abruf"] = json!({
            "verbunden": verbunden, "geholt": geholt, "gesamt": gesamt, "laeuft": app.state::<AppState>().gesundheit_aktiv.load(Ordering::SeqCst),
            "fehler": app_meta_get(&conn, FEHLER).filter(|e| !e.is_empty()),
        });
        v["im_plan"] = json!(gesundheit::im_plan(&conn));
        Ok(v)
    })
    .await
    .map_err(e2s)?
}

/// Tagesform von heute oder nichts.
#[tauri::command]
pub fn health_today(app: AppHandle) -> Result<Option<gesundheit::Tagesform>, String> {
    gesundheit::heute(&*state_conn(&app)?, chrono::Utc::now()).map_err(e2s)
}

/// Schalter: Gesundheitswerte im Auftrag an die KI. Anfangs aus.
#[tauri::command]
pub fn health_plan_set(app: AppHandle, on: bool) -> Result<(), String> {
    gesundheit::im_plan_setzen(&*state_conn(&app)?, on).map_err(e2s)
}
