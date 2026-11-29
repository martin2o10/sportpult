//! Connector-Vertrag (Plug-in-Muster). Jede Quelle implementiert dieses Trait.
//! Secrets bekommt der Connector uebergeben, sie verlassen nie diesen Prozess.

use serde::{Deserialize, Serialize};

/// Zeitfenster fuer einen Sync-Lauf (ISO 8601 UTC, inklusive from, exklusive to).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window {
    pub from: String,
    pub to: String,
}

/// Eintrag der Aktivitaetsliste (Stufe 1). `hash` ist der SHA-256 des Roh-Payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityRef {
    pub external_id: String,
    pub hash: String,
    pub start_time: String,
    pub sport_type: String,
    pub duration_s: f64,
}

/// Normierte Felder einer Aktivitaet, wie sie in `activity` landen.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewActivity {
    pub start_time: String,
    pub duration_s: f64,
    pub sport_type: String,
    pub distance_m: Option<f64>,
    pub calories_kcal: Option<f64>,
    pub training_effect: Option<f64>,
    pub name: Option<String>,
    pub avg_heart_rate: Option<i64>,
    pub max_heart_rate: Option<i64>,
    pub elevation_gain_m: Option<f64>,
}

/// Detail einer Aktivitaet (Stufe 2): Roh-Payload plus Normierung.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    pub external_id: String,
    pub raw_payload: String,
    pub hash: String,
    pub activity: NewActivity,
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("Datenbankfehler: {0}")]
    Db(#[from] sportpult_core::db::DbError),
    #[error("SQLite-Fehler: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
    #[error("Connector-Fehler ({src}): {msg}")]
    Connector { src: String, msg: String },
    #[error("Ungueltige Daten vom Connector ({src}): {msg}")]
    InvalidData { src: String, msg: String },
}

impl SyncError {
    pub fn connector(source: &str, message: impl Into<String>) -> Self {
        SyncError::Connector {
            src: source.to_string(),
            msg: message.into(),
        }
    }
}

/// Plug-in-Schnittstelle fuer eine Quelle. Liefert Roh-Payload + Hash + Normierung.
pub trait Connector {
    /// Kurzname der Quelle, z. B. "garmin", "strava", "concept2".
    fn source(&self) -> &'static str;

    /// Stufe 1: Aktivitaetsliste im Fenster, jeweils mit Hash des Roh-Payloads.
    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError>;

    /// Stufe 2: Detail zu einer Aktivitaet (Roh-Payload + Normierung).
    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError>;
}
