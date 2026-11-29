//! Sportpult Desktop-App (Tauri 2). Duennes Geruest: Datenbank oeffnen und
//! Secret-Handling ueber Commands bereitstellen. Secrets werden nie geloggt.

use sportpult_core::{db, rusqlite, secrets};
use tauri::{AppHandle, Manager};

fn db_connection(app: &AppHandle) -> Result<rusqlite::Connection, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    db::open(&db::default_db_path(&dir)).map_err(|e| e.to_string())
}

/// Oeffnet die lokale SQLite-Datenbank im Benutzerprofil und gibt den Pfad zurueck.
#[tauri::command]
fn db_init(app: AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let path = db::default_db_path(&dir);
    db::open(&path).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Speichert ein Secret lokal (OS-Keychain, Fallback SQLite). Wird nie geloggt.
#[tauri::command]
fn secret_set(app: AppHandle, key: String, value: String) -> Result<(), String> {
    let conn = db_connection(&app)?;
    let store = secrets::default_store(&conn);
    store
        .set(&key, &secrets::Secret::new(value))
        .map_err(|e| e.to_string())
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

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![db_init, secret_set, secret_get])
        .run(tauri::generate_context!())
        .expect("Fehler beim Start von Sportpult");
}
