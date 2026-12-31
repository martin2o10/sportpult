//! Sync-Engine und Vereinigung (M1, M3).
//!
//! Die Sync-Engine ist quellenunabhaengig: Ein Connector liefert Roh-Payload,
//! SHA-256-Hash und Normierung, die Engine macht Lookback, gestufte Pruefung,
//! Upsert ueber (source, external_id) und Versionshistorie.

pub mod connector;
pub mod eigene;
pub mod engine;
pub mod merge;
pub mod sport;

pub use connector::{
    ActivityRef, Connector, Detail, ErgDetail, NewActivity, RotatedTokens, SampleData,
    StrengthSetData, SyncError, Window,
};
pub use engine::{SyncEngine, SyncOptions, SyncReport};
pub use merge::{MergeEngine, MergeReport};
pub use sport::canonical_sport;
