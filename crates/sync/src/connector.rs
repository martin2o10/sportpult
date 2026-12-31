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
    /// Sportart, wie die Quelle sie nennt (z. B. gravel_cycling).
    #[serde(default)]
    pub source_sport: Option<String>,
    pub distance_m: Option<f64>,
    pub calories_kcal: Option<f64>,
    pub training_effect: Option<f64>,
    pub name: Option<String>,
    pub avg_heart_rate: Option<i64>,
    pub max_heart_rate: Option<i64>,
    pub elevation_gain_m: Option<f64>,
}

/// Erg-Details (Concept2) zu einer Aktivitaet.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ErgDetail {
    pub stroke_count: Option<i64>,
    pub stroke_rate_avg: Option<f64>,
    pub drag_factor: Option<f64>,
    pub split_500m_s: Option<f64>,
    pub avg_power_w: Option<f64>,
    pub energy_j: Option<f64>,
    pub calories_kcal: Option<f64>,
    /// Technikwerte aus dem Schlagdaten-Endpunkt /results/{id}/strokes
    /// (Mittelwerte ueber alle Schlaege, Issue #4 3.4). Alle optional.
    #[serde(default)]
    pub stroke_length_cm: Option<f64>,
    #[serde(default)]
    pub peak_force_n: Option<f64>,
    #[serde(default)]
    pub peak_force_position_pct: Option<f64>,
}

/// Eine Messwert-Zeile fuer activity_samples (z. B. ein Erg-Schlag).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleData {
    pub seq: i64,
    pub ts: Option<String>,
    pub field: String,
    pub value: f64,
    pub unit: Option<String>,
}

/// Ein Kraft-Satz (M4), roher Uebungsname wird ueber exercise_alias normalisiert.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrengthSetData {
    pub exercise_raw: Option<String>,
    pub set_number: i64,
    pub reps: Option<i64>,
    pub weight_kg: Option<f64>,
    pub rpe: Option<f64>,
    pub duration_s: Option<f64>,
    pub performed_at: String,
}

/// Detail einer Aktivitaet (Stufe 2): Roh-Payload plus Normierung.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    pub external_id: String,
    pub raw_payload: String,
    pub hash: String,
    pub activity: NewActivity,
    #[serde(default)]
    pub erg: Option<ErgDetail>,
    #[serde(default)]
    pub strength_sets: Vec<StrengthSetData>,
    /// Optionale Messwert-Zeitreihe (activity_samples), z. B. Erg-Schlagdaten.
    #[serde(default)]
    pub samples: Vec<SampleData>,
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
    /// Falsche Angabe im Formular, der Text geht so an den Nutzer.
    #[error("{0}")]
    Eingabe(String),
}

impl SyncError {
    pub fn connector(source: &str, message: impl Into<String>) -> Self {
        SyncError::Connector {
            src: source.to_string(),
            msg: message.into(),
        }
    }
}

/// Bei Refresh rotierte Tokens (Review P8): werden nach dem Lauf sofort im
/// SecretStore gesichert, damit sie den Prozess ueberleben.
#[derive(Debug, Clone)]
pub struct RotatedTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Plug-in-Schnittstelle fuer eine Quelle. Liefert Roh-Payload + Hash + Normierung.
pub trait Connector {
    /// Kurzname der Quelle, z. B. "garmin", "strava", "concept2".
    fn source(&self) -> &'static str;

    /// Stufe 1: Aktivitaetsliste im Fenster, jeweils mit Hash des Roh-Payloads.
    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError>;

    /// Stufe 2: Detail zu einer Aktivitaet (Roh-Payload + Normierung).
    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError>;

    /// Zuletzt rotierte Tokens (Default: keine Rotation, z. B. Garmin-JWT pro Lauf).
    fn rotated_tokens(&self) -> Option<RotatedTokens> {
        None
    }
}
