//! Datenbankzugriff: Oeffnen, Migrationen, Standardpfad im Benutzerprofil.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::migrations;

pub const DB_FILE_NAME: &str = "sportpult.db";

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("Dateisystemfehler: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite-Fehler: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Migrationsfehler: {0}")]
    Migration(#[from] rusqlite_migration::Error),
}

/// Standardpfad der SQLite-Datei innerhalb des App-data-Verzeichnisses (Benutzerprofil).
pub fn default_db_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(DB_FILE_NAME)
}

/// Ordner fuer Kopien der Datenbank, die Sportpult selbst anlegt.
pub const KOPIEN: &str = "kopien";
const KOPIEN_MAX: usize = 5;

/// Kopie der Datenbank im Ordner `kopien`; die aelteste faellt weg.
pub fn kopie_anlegen(path: &Path, anlass: &str) -> Result<PathBuf, DbError> {
    let ordner = path.parent().unwrap_or(Path::new(".")).join(KOPIEN);
    std::fs::create_dir_all(&ordner)?;
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    let zeit: String = conn.query_row("SELECT strftime('%Y-%m-%d_%H%M%S', 'now', 'localtime')", [], |r| r.get(0))?;
    let ziel = ordner.join(format!("{zeit}_{anlass}.db"));
    let teil = ordner.join("kopie.teil");
    let _ = std::fs::remove_file(&teil);
    conn.execute("VACUUM INTO ?1", [teil.to_string_lossy()])?;
    std::fs::rename(&teil, &ziel)?;
    let mut alle: Vec<PathBuf> =
        std::fs::read_dir(&ordner)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "db")).collect();
    alle.sort();
    for alt in alle.iter().rev().skip(KOPIEN_MAX) {
        let _ = std::fs::remove_file(alt);
    }
    Ok(ziel)
}

/// Vor dem ersten Start einer neuen Version: Hat die Datenbank noch ein aelteres
/// Schema, wird sie kopiert, bevor `open` sie umbaut.
pub fn vor_update_sichern(path: &Path) -> Result<Option<PathBuf>, DbError> {
    if !path.exists() {
        return Ok(None);
    }
    let stand: usize = Connection::open(path)?.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if stand == 0 || stand >= migrations::ANZAHL {
        return Ok(None);
    }
    kopie_anlegen(path, "vor-update").map(Some)
}

/// Oeffnet die Datenbank (legt Datei und Verzeichnis an) und spielt alle Migrationen ein.
pub fn open(path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // WAL + busy_timeout: mehrere Verbindungen (z. B. gleichzeitige Tauri-Commands)
    // erzeugen kein SQLITE_BUSY.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    migrations::apply(&mut conn)?;
    Ok(conn)
}

/// In-Memory-Datenbank mit eingespieltem Schema, fuer Tests.
pub fn open_in_memory() -> Result<Connection, DbError> {
    let mut conn = Connection::open_in_memory()?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrations::apply(&mut conn)?;
    Ok(conn)
}
