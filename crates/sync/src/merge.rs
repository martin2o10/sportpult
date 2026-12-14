//! Vereinigung der Quellen (M3, gehärtet nach Review P5).
//!
//! Fingerprint: Startzeit ±180 s + kanonische Sportart + Dauer (symmetrische
//! Toleranz). Master-Regel: urspruengliche Quelle gewinnt ueber source_priority.
//! Automatischer Master-Wechsel, wenn die primaere Quelle spaeter auftaucht.
//! Mehrdeutige Matches landen in merge_review (UNIQUE, idempotent), nie blind gemergt.

use chrono::{DateTime, Utc};
use serde_json::json;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::connector::SyncError;
use crate::engine::activity_json;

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

/// Symmetrische Dauer-Toleranz: 5 % der kleineren Dauer, mindestens 60 s.
fn duration_tolerance(a: f64, b: f64) -> f64 {
    (a.min(b) * 0.05).max(60.0)
}

impl<'a> MergeEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Ein Lauf ueber alle Aktivitaeten: gruppieren, Master bestimmen, Dubletten
    /// aufloesen, Reviews anlegen. Idempotent.
    pub fn run(&self) -> Result<MergeReport, SyncError> {
        let mut report = MergeReport::default();
        let mut stmt = self.conn.prepare(
            "SELECT id, start_time, sport_type, duration_s, source_master FROM activity ORDER BY start_time",
        )?;
        let raw_rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, f64>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut rows = Vec::new();
        for row in raw_rows {
            let (id, start_s, sport, duration, master) = row?;
            match parse_iso(&start_s) {
                Some(start) => rows.push(ActRow {
                    id,
                    start,
                    sport: sport.to_lowercase(),
                    duration,
                    master,
                }),
                None => report.invalid += 1,
            }
        }

        // Union-Find ueber echte Kandidatenpaare: pro Aktivitaet alle anderen im
        // ±180s-Fenster per SQL suchen, gleiche kanonische Sportart, Dauer-Toleranz,
        // nur Paare aus verschiedenen Quellen.
        let n = rows.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut Vec<usize>, x: usize) -> usize {
            if parent[x] != x {
                parent[x] = find(parent, parent[x]);
            }
            parent[x]
        }
        for i in 0..n {
            let mut cand = self.conn.prepare(
                "SELECT id, start_time, sport_type, duration_s FROM activity
                 WHERE sport_type = ?1
                   AND julianday(start_time) BETWEEN julianday(?2) - ?3 AND julianday(?2) + ?3",
            )?;
            let tol_days = START_TOLERANCE_SECS as f64 / 86400.0;
            let cands: Vec<(i64, String, String, f64)> = cand
                .query_map(
                    params![rows[i].sport, rows[i].start.to_rfc3339(), tol_days],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?
                .collect::<Result<_, _>>()?;
            for (jid, jstart, jsport, jdur) in cands {
                if jid == rows[i].id {
                    continue;
                }
                let j = match rows.iter().find(|r| r.id == jid) {
                    Some(j) => j,
                    None => continue,
                };
                if jsport.to_lowercase() != rows[i].sport {
                    continue;
                }
                if let Some(jt) = parse_iso(&jstart) {
                    if (jt - rows[i].start).num_seconds().abs() > START_TOLERANCE_SECS {
                        continue;
                    }
                }
                if (jdur - rows[i].duration).abs() > duration_tolerance(rows[i].duration, jdur) {
                    continue;
                }
                // nur Paare aus verschiedenen Quellen
                let si = self.sources_of(rows[i].id)?;
                let sj = self.sources_of(jid)?;
                if si == sj || si.is_empty() || sj.is_empty() {
                    continue;
                }
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, rows.iter().position(|r| r.id == jid).unwrap());
                if ri != rj {
                    parent[ri] = rj;
                }
            }
        }

        // Gruppen sammeln
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in 0..n {
            let root = find(&mut parent, i);
            if let Some(g) = groups.iter_mut().find(|g| find(&mut parent, g[0]) == root) {
                g.push(i);
            } else {
                groups.push(vec![i]);
            }
        }

        for group in groups {
            if group.len() < 2 {
                continue;
            }
            report.groups += 1;
            let rows_group: Vec<ActRow> = group.iter().map(|&i| {
                ActRow {
                    id: rows[i].id,
                    start: rows[i].start,
                    sport: rows[i].sport.clone(),
                    duration: rows[i].duration,
                    master: rows[i].master.clone(),
                }
            }).collect();
            self.merge_group(&rows_group, &mut report)?;
        }
        Ok(report)
    }

    fn sources_of(&self, activity_id: i64) -> Result<Vec<String>, SyncError> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT source FROM activity_source_link WHERE activity_id = ?1")?;
        let mut sources: Vec<String> = stmt
            .query_map(params![activity_id], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        sources.sort();
        Ok(sources)
    }

    fn merge_group(&self, group: &[ActRow], report: &mut MergeReport) -> Result<(), SyncError> {
        // Pro Activity: beste Quelle (niedrigster Rang) ueber ihre Links
        let mut ranked: Vec<(i64, i64, String)> = Vec::new(); // (rank, activity_id, source)
        for row in group {
            let (rank, source) = self.best_source(row.id, &row.sport)?;
            ranked.push((rank, row.id, source));
        }
        ranked.sort_by_key(|(rank, id, _)| (*rank, *id));

        let best_rank = ranked[0].0;
        let best: Vec<&(i64, i64, String)> = ranked.iter().filter(|(r, _, _)| *r == best_rank).collect();
        let (_, master_id, master_source) = (best[0].0, best[0].1, best[0].2.clone());

        if best.len() > 1 {
            // Mehrdeutig: ALLE gleichrangigen Kandidaten in die Review-Ansicht.
            for cand in &best[1..] {
                let ext_id = self
                    .conn
                    .query_row(
                        "SELECT external_id FROM activity_source_link WHERE activity_id = ?1 AND source = ?2 LIMIT 1",
                        params![cand.1, cand.2],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| format!("activity:{}", cand.1));
                // 'ignored' respektieren: nicht wieder als pending anlegen
                let existing: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT status FROM merge_review WHERE activity_id = ?1 AND candidate_source = ?2 AND candidate_external_id = ?3",
                        params![master_id, cand.2, ext_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                match existing.as_deref() {
                    Some("ignored") => continue,
                    _ => {
                        self.conn.execute(
                            "INSERT OR IGNORE INTO merge_review (activity_id, candidate_source, candidate_external_id, reason)
                             VALUES (?1, ?2, ?3, 'ambiguous match: gleicher Rang')",
                            params![master_id, cand.2, ext_id],
                        )?;
                        report.reviews += 1;
                    }
                }
            }
            return Ok(());
        }

        // Dubletten auf den Master umbiegen; Historie, Reviews, geplante Einheiten
        // und Samples werden vorher umgehangen, erg_detail zusammengefuehrt.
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
                "activity_history",
                "merge_review",
                "planned_workouts",
                "activity_samples",
                "strength_set",
            ] {
                tx.execute(
                    &format!("UPDATE {} SET activity_id = ?1 WHERE activity_id = ?2", table),
                    params![master_id, row.id],
                )?;
            }
            // erg_detail zusammenfuehren statt umzubiegen (PK activity_id kollidiert sonst)
            let master_has_erg: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM erg_detail WHERE activity_id = ?1",
                    params![master_id],
                    |r| r.get(0),
                )
                .optional()?;
            let dup_has_erg: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM erg_detail WHERE activity_id = ?1",
                    params![row.id],
                    |r| r.get(0),
                )
                .optional()?;
            match (master_has_erg, dup_has_erg) {
                (Some(_), Some(_)) => {
                    tx.execute(
                        "UPDATE erg_detail SET
                           stroke_count = COALESCE(erg_detail.stroke_count, (SELECT stroke_count FROM erg_detail WHERE activity_id = ?2)),
                           stroke_rate_avg = COALESCE(erg_detail.stroke_rate_avg, (SELECT stroke_rate_avg FROM erg_detail WHERE activity_id = ?2)),
                           drag_factor = COALESCE(erg_detail.drag_factor, (SELECT drag_factor FROM erg_detail WHERE activity_id = ?2)),
                           split_500m_s = COALESCE(erg_detail.split_500m_s, (SELECT split_500m_s FROM erg_detail WHERE activity_id = ?2)),
                           avg_power_w = COALESCE(erg_detail.avg_power_w, (SELECT avg_power_w FROM erg_detail WHERE activity_id = ?2)),
                           energy_j = COALESCE(erg_detail.energy_j, (SELECT energy_j FROM erg_detail WHERE activity_id = ?2)),
                           calories_kcal = COALESCE(erg_detail.calories_kcal, (SELECT calories_kcal FROM erg_detail WHERE activity_id = ?2))
                         WHERE activity_id = ?1",
                        params![master_id, row.id],
                    )?;
                    tx.execute("DELETE FROM erg_detail WHERE activity_id = ?1", params![row.id])?;
                }
                (None, Some(_)) => {
                    tx.execute(
                        "UPDATE erg_detail SET activity_id = ?1 WHERE activity_id = ?2",
                        params![master_id, row.id],
                    )?;
                }
                _ => {}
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
        let sources = self.sources_of(activity_id)?;
        let mut best: Option<(i64, String)> = None;
        for s in sources {
            let rank = source_rank(self.conn, sport, &s)?;
            if best.as_ref().map(|(r, _)| rank < *r).unwrap_or(true) {
                best = Some((rank, s));
            }
        }
        Ok(best.unwrap_or((100, "unknown".to_string())))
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
