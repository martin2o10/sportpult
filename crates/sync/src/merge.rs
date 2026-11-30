//! Vereinigung der Quellen (M3).
//!
//! Fingerprint: Startzeit mit Toleranz + Sportart + Dauer. Master-Regel:
//! die urspruengliche Quelle gewinnt (Uhr/Erg vor Strava), Rankings ueber die
//! Konfigurationstabelle source_priority. Master-Wechsel automatisch, wenn die
//! primaere Quelle spaeter auftaucht. Mehrdeutige Matches landen in merge_review.

use chrono::{DateTime, Utc};
use serde_json::json;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::connector::SyncError;

/// Toleranz fuer die Startzeit beim Fingerprint-Matching.
pub const START_TOLERANCE_SECS: i64 = 180;

pub struct MergeEngine<'a> {
    conn: &'a Connection,
}

#[derive(Debug, Default, Clone)]
pub struct MergeReport {
    pub groups: usize,
    pub merged: usize,
    pub master_changed: usize,
    pub reviews: usize,
    /// Aktivitaeten mit unlesbarer Startzeit (uebersprungen und gezaehlt).
    pub invalid: usize,
}

struct ActRow {
    id: i64,
    start: DateTime<Utc>,
    sport: String,
    duration: f64,
    master: String,
}

fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    crate::sport::parse_time(s)
}

fn duration_tolerance(a: f64, b: f64) -> f64 {
    (a * 0.05).max(60.0).min(a.abs().max(b.abs()))
}

impl<'a> MergeEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Ein Lauf ueber alle Aktivitaeten: gruppieren, Master bestimmen, Dubletten
    /// aufloesen, Reviews anlegen.
    pub fn run(&self) -> Result<MergeReport, SyncError> {
        let mut report = MergeReport::default();
        let mut stmt = self.conn.prepare(
            "SELECT id, start_time, sport_type, duration_s, source_master FROM activity ORDER BY start_time",
        )?;
        let mut report_rows = Vec::new();
        let mut invalid = 0usize;
        let raw_rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, f64>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        for row in raw_rows {
            let (id, start_s, sport, duration, master) = row?;
            match parse_iso(&start_s) {
                Some(start) => report_rows.push(ActRow {
                    id,
                    start,
                    sport: sport.to_lowercase(),
                    duration,
                    master,
                }),
                None => invalid += 1,
            }
        }
        let rows = report_rows;

        // Cluster bilden (sortiert nach Startzeit, Vergleich mit dem Gruppeneintritt)
        let mut clusters: Vec<Vec<ActRow>> = Vec::new();
        for row in rows {
            let passt = match clusters.last() {
                None => false,
                Some(g) => {
                    let first = &g[0];
                    row.sport == first.sport
                        && (row.start - first.start).num_seconds().abs() <= START_TOLERANCE_SECS
                        && (row.duration - first.duration).abs()
                            <= duration_tolerance(first.duration, row.duration)
                }
            };
            if passt {
                clusters.last_mut().unwrap().push(row);
            } else {
                clusters.push(vec![row]);
            }
        }

        for group in clusters {
            if group.len() < 2 {
                continue;
            }
            report.groups += 1;
            self.merge_group(&group, &mut report)?;
        }
        report.invalid = invalid;
        Ok(report)
    }

    fn merge_group(&self, group: &[ActRow], report: &mut MergeReport) -> Result<(), SyncError> {
        // Pro Activity: beste Quelle (niedrigster Rang) ueber ihre Links
        let mut ranked: Vec<(i64, i64, String)> = Vec::new(); // (rank, activity_id, source)
        for row in group {
            let (rank, source) = self.best_source(row.id, &row.sport)?;
            ranked.push((rank, row.id, source));
        }
        ranked.sort_by_key(|(rank, id, _)| (*rank, *id));

        let (best_rank, master_id, master_source) = ranked[0].clone();
        if ranked.len() > 1 && ranked[1].0 == best_rank {
            // Mehrdeutig: gleiche Rangfolge, in die Review-Ansicht
            let cand = &ranked[1];
            self.conn.execute(
                "INSERT INTO merge_review (activity_id, candidate_source, candidate_external_id, reason)
                 VALUES (?1, ?2, ?3, 'ambiguous match: gleicher Rang')",
                params![
                    master_id,
                    cand.2,
                    format!("activity:{}", cand.1)
                ],
            )?;
            report.reviews += 1;
            return Ok(());
        }

        // Dubletten auf den Master umbiegen und loeschen (Snapshot in Historie)
        let tx = self.conn.unchecked_transaction()?;
        for row in group {
            if row.id == master_id {
                continue;
            }
            let snapshot = activity_json(&tx, row.id)?;
            let mut snap = snapshot;
            snap["merged_from_activity_id"] = json!(row.id);
            snap["merged_from_source"] = json!(row.master);
            let version: i64 = tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM activity_history WHERE activity_id = ?1",
                params![master_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO activity_history (activity_id, version, snapshot, source, reason)
                 VALUES (?1, ?2, ?3, ?4, 'merged')",
                params![master_id, version, snap.to_string(), row.master],
            )?;
            for table in [
                "activity_source_link",
                "erg_detail",
                "strength_set",
                "activity_samples",
            ] {
                tx.execute(
                    &format!("UPDATE {} SET activity_id = ?1 WHERE activity_id = ?2", table),
                    params![master_id, row.id],
                )?;
            }
            tx.execute("DELETE FROM activity WHERE id = ?1", params![row.id])?;
            report.merged += 1;
        }

        // Master-Quelle setzen, ggf. mit Historie (automatischer Master-Wechsel)
        let current_master: String = tx.query_row(
            "SELECT source_master FROM activity WHERE id = ?1",
            params![master_id],
            |r| r.get(0),
        )?;
        if current_master != master_source {
            let snapshot = activity_json(&tx, master_id)?;
            let version: i64 = tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM activity_history WHERE activity_id = ?1",
                params![master_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO activity_history (activity_id, version, snapshot, source, reason)
                 VALUES (?1, ?2, ?3, ?4, 'master-switch')",
                params![master_id, version, snapshot.to_string(), master_source],
            )?;
            tx.execute(
                "UPDATE activity SET source_master = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
                params![master_source, master_id],
            )?;
            report.master_changed += 1;
        }
        tx.commit()?;
        Ok(())
    }

    /// Niedrigster Rang unter den Quellen einer Activity samt Quellname.
    fn best_source(&self, activity_id: i64, sport: &str) -> Result<(i64, String), SyncError> {
        let mut stmt = self.conn.prepare(
            "SELECT source FROM activity_source_link WHERE activity_id = ?1",
        )?;
        let sources: Vec<String> = stmt
            .query_map(params![activity_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut best: Option<(i64, String)> = None;
        for s in sources {
            let rank = self.source_rank(sport, &s)?;
            if best.as_ref().map(|(r, _)| rank < *r).unwrap_or(true) {
                best = Some((rank, s));
            }
        }
        Ok(best.unwrap_or((100, "unknown".to_string())))
    }

    /// Rang einer Quelle: exakter sport_type-Eintrag, sonst '*', sonst 100.
    fn source_rank(&self, sport: &str, source: &str) -> Result<i64, SyncError> {
        source_rank(self.conn, sport, source)
    }
}

/// Rang einer Quelle in source_priority: exakter sport_type-Eintrag, sonst '*', sonst 100.
/// Wird von Engine (Upsert) und Merge gemeinsam genutzt.
pub fn source_rank(conn: &Connection, sport: &str, source: &str) -> Result<i64, SyncError> {
    if let Some(rank) = conn
        .query_row(
            "SELECT rank FROM source_priority WHERE sport_type = ?1 AND source = ?2",
            params![sport, source],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(rank);
    }
    if let Some(rank) = conn
        .query_row(
            "SELECT rank FROM source_priority WHERE sport_type = '*' AND source = ?1",
            params![source],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(rank);
    }
    Ok(100)
}

fn activity_json(conn: &Connection, id: i64) -> Result<serde_json::Value, SyncError> {
    let mut stmt = conn.prepare(
        "SELECT id, start_time, duration_s, sport_type, source_master, distance_m,
                calories_kcal, training_effect, name, avg_heart_rate, max_heart_rate,
                elevation_gain_m, created_at, updated_at
         FROM activity WHERE id = ?1",
    )?;
    let row = stmt.query_row(params![id], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "start_time": r.get::<_, String>(1)?,
            "duration_s": r.get::<_, f64>(2)?,
            "sport_type": r.get::<_, String>(3)?,
            "source_master": r.get::<_, String>(4)?,
            "distance_m": r.get::<_, Option<f64>>(5)?,
            "calories_kcal": r.get::<_, Option<f64>>(6)?,
            "training_effect": r.get::<_, Option<f64>>(7)?,
            "name": r.get::<_, Option<String>>(8)?,
            "avg_heart_rate": r.get::<_, Option<i64>>(9)?,
            "max_heart_rate": r.get::<_, Option<i64>>(10)?,
            "elevation_gain_m": r.get::<_, Option<f64>>(11)?,
            "created_at": r.get::<_, String>(12)?,
            "updated_at": r.get::<_, String>(13)?,
        }))
    })?;
    Ok(row)
}
