//! Versionierte Schema-Migrationen. Die SQL-Dateien liegen unter `migrations/`.

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

/// Schema-Version, die diese Fassung erwartet (PRAGMA user_version).
pub const ANZAHL: usize = 17;

/// Alle Migrationen in Reihenfolge.
pub fn all() -> Migrations<'static> {
    Migrations::from_iter(vec![
        M::up(include_str!("../migrations/0001_init.sql")),
        M::up(include_str!("../migrations/0002_merge_and_priorities.sql")),
        M::up(include_str!("../migrations/0003_raw_payload_history.sql")),
        M::up(include_str!("../migrations/0004_merge_review_unique_rowing_ranks.sql")),
        M::up(include_str!("../migrations/0005_app_meta.sql")),
        M::up(include_str!("../migrations/0006_activity_analysis.sql")),
        M::up(include_str!("../migrations/0007_erg_technique.sql")),
        M::up(include_str!("../migrations/0008_training_plan.sql")),
        M::up(include_str!("../migrations/0009_sportart_und_sicherung.sql")),
        M::up(include_str!("../migrations/0010_nebenquelle.sql")),
        M::up(include_str!("../migrations/0011_verlaeufe_und_eigene_angaben.sql")),
        // 0013 kam mit 0.4.0 zuerst heraus. Es zaehlt die Reihenfolge hier, nicht die Dateinummer.
        M::up(include_str!("../migrations/0013_gesundheit.sql")),
        M::up(include_str!("../migrations/0012_plan_einheiten_und_feedback.sql")),
        M::up(include_str!("../migrations/0014_selbst_eingetragen.sql")),
        M::up(include_str!("../migrations/0015_mitreden_und_schwachstellen.sql")),
        M::up(include_str!("../migrations/0016_wettkampf_aus_garmin.sql")),
        M::up(include_str!("../migrations/0017_plausibel.sql")),
    ])
}

/// Spielt alle ausstehenden Migrationen ein.
pub fn apply(conn: &mut Connection) -> Result<(), rusqlite_migration::Error> {
    all().to_latest(conn)
}
