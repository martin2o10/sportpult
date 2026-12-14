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
